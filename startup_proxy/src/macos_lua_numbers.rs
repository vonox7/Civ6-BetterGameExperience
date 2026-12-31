//! Numbers in the game's scripts, macOS: the answers of a PC. POL fix with its own bit
//! (`POL_BIT_LUA_NUMBERS`, version.rs), so only when every player has it.
//!
//! Two compilers built the same script engine, and two things came out differently:
//!
//! - **Comparisons with "not a number"**, the value of `0 / 0`. On Windows `<`, `<=` and `==` with it are
//!   true, on the Mac false. A script that divides by a count which is still 0 then goes two ways. Seen
//!   in a match: the maps of Better Balanced Map divide the tiles by the villages before there is one,
//!   their count is one tile ahead on the PC, and some tribal villages stand one tile apart.
//! - **`a % b`** is `a - floor(a / b) * b`. Windows rounds after the multiplication and after the
//!   subtraction, the Mac once at the end (one instruction does both). With fractions the last digits
//!   differ nearly always: `2.1277 % 0.7`.
//!
//! Civ6_Exe_Child of Civ6 Aspyr 1.4.6 (arm64), base `0x100000000`: the engine has three copies of its
//! interpreter, each with `fcmp` + `cset` for `<` and for `<=`, `fcmp` + `b.eq` or `b.ne` for `==`, and
//! `fmsub` for `%`; a fourth `%` is in a function for operands that are text. The first instruction of
//! each becomes a jump to a short piece of code that does the work and jumps back. The pieces read
//! `LIKE_WINDOWS`; ordered comparisons do not even get there. The library functions of the scripts are
//! left alone. Windows needs nothing and announces the bit. Not on Intel Macs, whose engine is built
//! differently: with one in the game it is off for everyone.

use super::{patch, pol, version};
use std::sync::atomic::{AtomicU32, Ordering};

/// 1: the answers of Windows. Read by the code of `piece`.
static LIKE_WINDOWS: AtomicU32 = AtomicU32::new(0);

/// The instruction replaced, and the one after it.
struct Site(usize, [u32; 2]);

const LESS: [u32; 2] = [0x1e60_2020, 0x1a9f_57e8]; // fcmp d1, d0 ; cset w8, mi
const LESS_EQUAL: [u32; 2] = [0x1e60_2020, 0x1a9f_87e8]; // fcmp d1, d0 ; cset w8, ls
const EQUAL: u32 = 0x1e61_2000; // fcmp d0, d1

const REMAINDER: u32 = 0x1f40_8440; // fmsub d0, d2, d0, d1
const REMAINDER_TEXT: u32 = 0x1f41_8800; // fmsub d0, d0, d1, d2

const SITES: [Site; 13] = [
    Site(0x1_0097_5340, LESS),
    Site(0x1_0097_5360, LESS_EQUAL),
    Site(0x1_0097_3e0c, [EQUAL, 0x5401_6380]),
    Site(0x1_0097_cbbc, LESS),
    Site(0x1_0097_cbd0, LESS_EQUAL),
    Site(0x1_0097_b2fc, [EQUAL, 0x5401_76c1]),
    Site(0x1_0098_167c, LESS),
    Site(0x1_0098_1650, LESS_EQUAL),
    Site(0x1_0097_fb80, [EQUAL, 0x5401_8181]),
    Site(0x1_0097_530c, [REMAINDER, 0x1400_0544]),
    Site(0x1_0097_af58, [REMAINDER, 0x8b1b_1388]),
    Site(0x1_0098_166c, [REMAINDER, 0x1400_0520]),
    Site(0x1_0096_a678, [REMAINDER_TEXT, 0x1e60_2000]),
];

/// After each change of the active fixes (macos_pol.rs).
pub fn update() {
    let on = pol::BgdPolBits() & version::POL_BIT_LUA_NUMBERS != 0;
    LIKE_WINDOWS.store(on as u32, Ordering::Relaxed);
}

/// Words of a piece, the longest of the three.
const PIECE: usize = 11;

/// The code for `site`, to stand at `at`; the address of `LIKE_WINDOWS` is at `flag`.
fn piece(site: usize, words: [u32; 2], at: usize, flag: usize) -> Option<[u32; PIECE]> {
    let back = |word: usize, to: usize| patch::branche(at + 4 * word, to).map(u32::from_le_bytes);
    // ldr x8, flag (relative to the instruction)
    let load = |word: usize| 0x5800_0000 | ((((flag as i64 - (at + 4 * word) as i64) >> 2) as u32 & 0x7_ffff) << 5) | 8;
    const UNORDERED: u32 = 0x5400_0046; // b.vs, over the next instruction
    const READ: u32 = 0xb940_0108; // ldr w8, [x8]
    const NOP: u32 = 0xd503_201f;
    const KEEP: u32 = 0xa9bf_27e8; // stp x8, x9, [sp, #-16]!
    const RESTORE: u32 = 0xa8c1_27e8; // ldp x8, x9, [sp], #16
    let two_steps = match words[0] {
        REMAINDER => Some([0x1e60_0840, 0x1e60_3820]),      // fmul d0, d2, d0 ; fsub d0, d1, d0
        REMAINDER_TEXT => Some([0x1e61_0800, 0x1e60_3840]), // fmul d0, d0, d1 ; fsub d0, d2, d0
        _ => None,
    };
    if let Some([multiply, subtract]) = two_steps {
        const SKIP: u32 = 0x3400_0088; // cbz w8, four instructions on
        // With 0 the instruction of the Mac.
        return Some([KEEP, load(1), READ, SKIP, multiply, subtract, 0x1400_0002, words[0], RESTORE, back(9, site + 4)?, NOP]);
    }
    Some(if words[0] == EQUAL {
        // The branch after the site reads the flags: "equal" if LIKE_WINDOWS is 1. x8 and x9 are kept.
        [
            words[0], UNORDERED, back(2, site + 4)?, KEEP, load(4), READ,
            0x7100_051f, // cmp w8, #1
            RESTORE, back(8, site + 4)?, NOP, NOP,
        ]
    } else {
        // The answer is in w8.
        [words[0], words[1], UNORDERED, back(3, site + 8)?, load(4), READ, back(6, site + 8)?, NOP, NOP, NOP, NOP]
    })
}

/// At the start, before the game runs a script (`poser_essais`, macos.rs).
pub unsafe fn install(slide: isize) -> Result<String, String> {
    if cfg!(target_arch = "x86_64") {
        return Err("not on Intel Macs".into());
    }
    let here = |a: usize| (a as isize + slide) as usize;
    for Site(a, words) in &SITES {
        if std::ptr::read(here(*a) as *const [u32; 2]) != *words {
            return Err(format!("unexpected game ({a:#x}), not installed"));
        }
    }
    // The page is filled once its address is known: the pieces jump relative to it.
    let size = 8 + SITES.len() * PIECE * 4;
    let page = patch::executable_near(&vec![0; size], here(SITES[0].0), 100 << 20)?;
    let mut bytes = (&LIKE_WINDOWS as *const AtomicU32 as u64).to_le_bytes().to_vec();
    let mut jumps = Vec::new();
    for (i, Site(a, words)) in SITES.iter().enumerate() {
        let at = page + 8 + i * PIECE * 4;
        let code = piece(here(*a), *words, at, page).ok_or("out of reach, not installed")?;
        bytes.extend(code.iter().flat_map(|w| w.to_le_bytes()));
        jumps.push((here(*a), patch::branche(here(*a), at).ok_or("out of reach, not installed")?));
    }
    patch::write_code(page, &bytes)?;
    let mut method = "";
    for (a, jump) in jumps {
        method = patch::write_code(a, &jump)?;
    }
    Ok(format!("installed, comparisons with \"not a number\" and a % b as on Windows ({method})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_in_the_installed_game() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        for Site(a, words) in &SITES {
            let o = a - 0x1_0000_0000;
            let found = [0, 4].map(|i| u32::from_le_bytes(arm[o + i..o + i + 4].try_into().unwrap()));
            assert_eq!(found, *words, "{a:#x}");
        }
    }

    /// A site with the instruction after it, then `after`, as a function of its own.
    #[cfg(target_arch = "aarch64")]
    unsafe fn site_as_code(words: [u32; 2], after: &[u32]) -> usize {
        let page = patch::executable_near(&[0; 256], site_as_code as *const () as usize, 100 << 20).unwrap();
        let (site, at) = (page + 128, page + 8);
        let mut bytes = (&LIKE_WINDOWS as *const AtomicU32 as u64).to_le_bytes().to_vec();
        bytes.extend(piece(site, words, at, page).unwrap().iter().flat_map(|w| w.to_le_bytes()));
        bytes.resize(128, 0);
        bytes.extend(patch::branche(site, at).unwrap());
        bytes.extend(words[1..].iter().chain(after).flat_map(|w| w.to_le_bytes()));
        patch::write_code(page, &bytes).unwrap();
        site
    }

    /// The pieces run as code: the answers of Windows with `LIKE_WINDOWS`, else those of the Mac.
    #[test]
    #[cfg(target_arch = "aarch64")]
    fn pieces_answer_like_the_flag() {
        const RET: u32 = 0xd65f_03c0;
        const ANSWER: [u32; 2] = [0x2a08_03e0, RET]; // mov w0, w8 ; ret
        const IS_EQUAL: u32 = 0x1a9f_17e0; // cset w0, eq
        for (words, after, less, equal) in
            [(LESS, &ANSWER[..], true, false), (LESS_EQUAL, &ANSWER[..], true, true), ([EQUAL, IS_EQUAL], &ANSWER[1..], false, true)]
        {
            let f: extern "C" fn(f64, f64) -> u32 = unsafe { std::mem::transmute(site_as_code(words, after)) };
            // `fcmp d1, d0` compares the second with the first.
            let ask = |a: f64, b: f64| (if words[0] == EQUAL { f(a, b) } else { f(b, a) }) & 1 == 1;
            for like_windows in [0, 1] {
                LIKE_WINDOWS.store(like_windows, Ordering::Relaxed);
                assert_eq!([ask(1.0, 2.0), ask(2.0, 2.0), ask(3.0, 2.0)], [less, equal, false]);
                for (a, b) in [(f64::NAN, 2.0), (2.0, f64::NAN), (f64::NAN, f64::NAN)] {
                    assert_eq!(ask(a, b), like_windows == 1, "{words:x?} {a} {b}");
                }
            }
        }
        // 2.1277 % 0.7 as both machines answered it in the game.
        let (a, b) = (2.1277f64, 0.7f64);
        let times = (a / b).floor();
        for (word, [x, y, z]) in [(REMAINDER, [b, a, times]), (REMAINDER_TEXT, [times, b, a])] {
            let f: extern "C" fn(f64, f64, f64) -> f64 = unsafe { std::mem::transmute(site_as_code([word, RET], &[])) };
            for (like_windows, answer) in [(0, 0.027700000000000058), (1, 0.02770000000000028)] {
                LIKE_WINDOWS.store(like_windows, Ordering::Relaxed);
                assert_eq!(f(x, y, z), answer);
            }
        }
        LIKE_WINDOWS.store(0, Ordering::Relaxed);
    }
}
