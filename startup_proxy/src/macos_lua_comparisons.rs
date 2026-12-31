//! Comparisons with "not a number" in the game's scripts, macOS: the answer of a PC. POL fix with its
//! own bit (`POL_BIT_LUA_COMPARISONS`, version.rs), so only when every player has it.
//!
//! In a script `0 / 0` is a value that is no number. On Windows every comparison with it (`<`, `<=`,
//! `==`) is true, on the Mac every one is false: that is how the two compilers built the same script
//! engine. A script that divides by a count which is still 0 then goes two ways. Seen in a match: the
//! maps of Better Balanced Map divide the tiles by the villages before there is one, their count is
//! one tile ahead on the PC, and some tribal villages stand one tile apart on the two machines.
//!
//! Civ6_Exe_Child of Civ6 Aspyr 1.4.6 (arm64), base `0x100000000`: the engine has three copies of its
//! interpreter, each with `fcmp` + `cset` for `<` and for `<=`, and `fcmp` + `b.eq` or `b.ne` for `==`.
//! Each `fcmp` becomes a jump to a short piece of code that repeats it and jumps back; only a
//! comparison with "not a number" takes the longer way, which reads `LIKE_WINDOWS`. The library
//! functions of the scripts are left alone. Windows needs nothing and announces the bit. Not on Intel
//! Macs, whose engine is built differently: with one in the game it is off for everyone.

use super::{patch, pol, version};
use std::sync::atomic::{AtomicU32, Ordering};

/// 1: a comparison with "not a number" is true. Read by the code of `piece`.
static LIKE_WINDOWS: AtomicU32 = AtomicU32::new(0);

/// `fcmp`, and the instruction after it.
struct Site(usize, [u32; 2]);

const LESS: [u32; 2] = [0x1e60_2020, 0x1a9f_57e8]; // fcmp d1, d0 ; cset w8, mi
const LESS_EQUAL: [u32; 2] = [0x1e60_2020, 0x1a9f_87e8]; // fcmp d1, d0 ; cset w8, ls
const EQUAL: u32 = 0x1e61_2000; // fcmp d0, d1

const SITES: [Site; 9] = [
    Site(0x1_0097_5340, LESS),
    Site(0x1_0097_5360, LESS_EQUAL),
    Site(0x1_0097_3e0c, [EQUAL, 0x5401_6380]),
    Site(0x1_0097_cbbc, LESS),
    Site(0x1_0097_cbd0, LESS_EQUAL),
    Site(0x1_0097_b2fc, [EQUAL, 0x5401_76c1]),
    Site(0x1_0098_167c, LESS),
    Site(0x1_0098_1650, LESS_EQUAL),
    Site(0x1_0097_fb80, [EQUAL, 0x5401_8181]),
];

/// After each change of the active fixes (macos_pol.rs).
pub fn update() {
    let on = pol::BgdPolBits() & version::POL_BIT_LUA_COMPARISONS != 0;
    LIKE_WINDOWS.store(on as u32, Ordering::Relaxed);
}

/// Words of a piece, the longer of the two.
const PIECE: usize = 10;

/// The code for `site`, to stand at `at`; the address of `LIKE_WINDOWS` is at `flag`.
fn piece(site: usize, words: [u32; 2], at: usize, flag: usize) -> Option<[u32; PIECE]> {
    let back = |word: usize, to: usize| patch::branche(at + 4 * word, to).map(u32::from_le_bytes);
    // ldr x8, flag (relative to the instruction)
    let load = |word: usize| 0x5800_0000 | ((((flag as i64 - (at + 4 * word) as i64) >> 2) as u32 & 0x7_ffff) << 5) | 8;
    const UNORDERED: u32 = 0x5400_0046; // b.vs, over the next instruction
    const READ: u32 = 0xb940_0108; // ldr w8, [x8]
    const NOP: u32 = 0xd503_201f;
    Some(if words[0] == EQUAL {
        // The branch after the site reads the flags: "equal" if LIKE_WINDOWS is 1. x8 and x9 are kept.
        [
            words[0], UNORDERED, back(2, site + 4)?, 0xa9bf_27e8, // stp x8, x9, [sp, #-16]!
            load(4), READ, 0x7100_051f, // cmp w8, #1
            0xa8c1_27e8, // ldp x8, x9, [sp], #16
            back(8, site + 4)?, NOP,
        ]
    } else {
        // The answer is in w8.
        [words[0], words[1], UNORDERED, back(3, site + 8)?, load(4), READ, back(6, site + 8)?, NOP, NOP, NOP]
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
    Ok(format!("installed, a comparison with \"not a number\" is true as on Windows ({method})"))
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

    /// The pieces run as code: ordered comparisons as before, the others as `LIKE_WINDOWS` says.
    #[test]
    #[cfg(target_arch = "aarch64")]
    fn pieces_answer_like_the_flag() {
        const RET: u32 = 0xd65f_03c0;
        for (words, after, less, equal) in [
            (LESS, vec![0x2a08_03e0, RET], true, false),       // mov w0, w8 ; ret
            (LESS_EQUAL, vec![0x2a08_03e0, RET], true, true),
            ([EQUAL, 0x1a9f_17e0], vec![RET], false, true),    // cset w0, eq ; ret
        ] {
            unsafe {
                let near = pieces_answer_like_the_flag as *const () as usize;
                let page = patch::executable_near(&[0; 256], near, 100 << 20).unwrap();
                let (site, at) = (page + 128, page + 8);
                let mut bytes = (&LIKE_WINDOWS as *const AtomicU32 as u64).to_le_bytes().to_vec();
                bytes.extend(piece(site, words, at, page).unwrap().iter().flat_map(|w| w.to_le_bytes()));
                bytes.resize(128, 0);
                bytes.extend(patch::branche(site, at).unwrap());
                bytes.extend(words[1].to_le_bytes());
                bytes.extend(after.iter().flat_map(|w| w.to_le_bytes()));
                patch::write_code(page, &bytes).unwrap();
                let f: extern "C" fn(f64, f64) -> u32 = std::mem::transmute(site);
                // `fcmp d1, d0` compares the second with the first.
                let ask = |a: f64, b: f64| if words[0] == EQUAL { f(a, b) & 1 == 1 } else { f(b, a) & 1 == 1 };
                for like_windows in [0, 1] {
                    LIKE_WINDOWS.store(like_windows, Ordering::Relaxed);
                    assert_eq!([ask(1.0, 2.0), ask(2.0, 2.0), ask(3.0, 2.0)], [less, equal, false]);
                    for (a, b) in [(f64::NAN, 2.0), (2.0, f64::NAN), (f64::NAN, f64::NAN)] {
                        assert_eq!(ask(a, b), like_windows == 1, "{words:x?} {a} {b}");
                    }
                }
            }
        }
        LIKE_WINDOWS.store(0, Ordering::Relaxed);
    }
}
