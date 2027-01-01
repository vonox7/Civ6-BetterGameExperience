//! Arithmetic, Apple silicon: the results of a PC. POL fix with its own bit (`POL_BIT_ARITHMETIC`,
//! version.rs), so only when every player has it. Two things come out differently, in the last digit:
//!
//! - **`a * b + c`** is two instructions on a PC, and the product is rounded before the sum. On Apple silicon
//!   the compiler makes it one instruction that rounds once, at the end. The game has 115 of these, among them
//!   in the noise that makes maps, in war weariness and in the strength of units.
//! - **`powf`, `expf`, `logf`** of Windows give the exact result, rounded. Those of macOS miss it at times:
//!   `0.97 ^ 10`, from the AI's rating of a military operation. The game calls them in 12 places.
//!
//! The game often cuts a result down to a whole number, and then the last digit can decide.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6, arm64: each of the 115 instructions becomes a jump to a short piece of
//! code that multiplies, then adds, and jumps back; the three functions are replaced where the game jumps to
//! them. The active fixes are read from the loader (`BgdPolBitsAddress`); without the bit all is as before.
//! Windows needs nothing and announces the bit. Not on Intel Macs: with one in the game it is off for everyone.

use super::patch;
use super::version::POL_BIT_ARITHMETIC;
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// Where the code is, as address in the image, and its size. The number of these instructions, and FNV-1a 64
/// of their places and words.
const CODE: (usize, usize) = (0xcb8, 0xfc_86f0);
const COUNT: usize = 115;
const HASH: u64 = 0x42aa_7677_363b_459d;
/// Words of a piece.
const PIECE: usize = 12;

/// `fmadd`, `fmsub`, `fnmadd`, `fnmsub`, of one or two words' width.
fn fused(word: u32) -> bool {
    word & 0xff80_0000 == 0x1f00_0000
}

fn places(code: &[u32]) -> Vec<(usize, u32)> {
    code.iter().enumerate().filter(|(_, w)| fused(**w)).map(|(i, w)| (CODE.0 + 4 * i, *w)).collect()
}

fn hash(places: &[(usize, u32)]) -> u64 {
    let bytes = places.iter().flat_map(|(at, w)| (*at as u32).to_le_bytes().into_iter().chain(w.to_le_bytes()));
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Multiply, then add or subtract, with `spare` for the product.
fn two_steps(word: u32, spare: u32) -> [u32; 2] {
    let (d, n, a, m) = (word & 31, word >> 5 & 31, word >> 10 & 31, word >> 16 & 31);
    let width = word & 0x0040_0000;
    let (negative, minus) = (word >> 21 & 1 == 1, word >> 15 & 1 == 1);
    const MULTIPLY: u32 = 0x1e20_0800;
    const MULTIPLY_NEGATIVE: u32 = 0x1e20_8800;
    const ADD: u32 = 0x1e20_2800;
    const SUBTRACT: u32 = 0x1e20_3800;
    let two = |op: u32, d: u32, n: u32, m: u32| op | width | m << 16 | n << 5 | d;
    let (product, sum) = match (negative, minus) {
        (false, false) => (MULTIPLY, two(ADD, d, spare, a)),              // a + n * m
        (false, true) => (MULTIPLY, two(SUBTRACT, d, a, spare)),          // a - n * m
        (true, false) => (MULTIPLY_NEGATIVE, two(SUBTRACT, d, spare, a)), // -(n * m) - a
        (true, true) => (MULTIPLY, two(SUBTRACT, d, spare, a)),           // n * m - a
    };
    [two(product, spare, n, m), sum]
}

/// The code for the instruction `word` of `site`, to stand at `at`; the address of the active fixes is at `flags`.
fn piece(site: usize, word: u32, at: usize, flags: usize) -> Option<[u32; PIECE]> {
    let used = [word & 31, word >> 5 & 31, word >> 10 & 31, word >> 16 & 31];
    let spare = (0..32).find(|r| !used.contains(r))?;
    let load = 0x5800_0000 | ((((flags as i64 - (at + 8) as i64) >> 2) as u32 & 0x7_ffff) << 5) | 16;
    let [multiply, add] = two_steps(word, spare);
    Some([
        0x3c80_0c00 | (-160i32 as u32 & 0x1ff) << 12 | 31 << 5 | spare, // str q<spare>, [sp, #-160]!: below the 128 bytes a function may use there
        0xf900_0bf0,                                                    // str x16, [sp, #16]
        load,                                                           // ldr x16, flags
        0xb940_0210,                                                    // ldr w16, [x16]
        0x3600_0000 | POL_BIT_ARITHMETIC.trailing_zeros() << 19 | 4 << 5 | 16, // tbz w16, #bit, four instructions on
        multiply,
        add,
        0x1400_0002, // over the next
        word,
        0xf940_0bf0,                                 // ldr x16, [sp, #16]
        0x3cc0_0400 | 160 << 12 | 31 << 5 | spare,   // ldr q<spare>, [sp], #160
        u32::from_le_bytes(patch::branche(at + 4 * 11, site + 4)?),
    ])
}

/// Where the game jumps to the three functions, and the words there.
const FUNCTIONS: [(usize, [u32; 3], *const ()); 3] = [
    (0xfc_a740, [0xd000_1e10, 0xf946_7a10, 0xd61f_0200], power as *const ()),
    (0xfc_a68c, [0xd000_1e10, 0xf946_3e10, 0xd61f_0200], exponential as *const ()),
    (0xfc_a6c8, [0xd000_1e10, 0xf946_5210, 0xd61f_0200], logarithm as *const ()),
];
/// Words of the jump to one of them.
const FAR: usize = 4;

/// The address the loader gave.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

fn like_a_pc() -> bool {
    let at = ACTIVE.load(Ordering::Relaxed) as *const AtomicU32;
    !at.is_null() && unsafe { &*at }.load(Ordering::Relaxed) & POL_BIT_ARITHMETIC != 0
}

mod system {
    extern "C" {
        pub fn powf(x: f32, y: f32) -> f32;
        pub fn expf(x: f32) -> f32;
        pub fn logf(x: f32) -> f32;
    }
}

// With twice the digits, then rounded: compared with a PC (ucrtbase 10.0.20348) for the values of the game.
extern "C" fn power(x: f32, y: f32) -> f32 {
    if like_a_pc() { (x as f64).powf(y as f64) as f32 } else { unsafe { system::powf(x, y) } }
}
extern "C" fn exponential(x: f32) -> f32 {
    if like_a_pc() { (x as f64).exp() as f32 } else { unsafe { system::expf(x) } }
}
extern "C" fn logarithm(x: f32) -> f32 {
    if like_a_pc() { (x as f64).ln() as f32 } else { unsafe { system::logf(x) } }
}

/// After the other fixes: some of them compare the code of a function with what they know. Before the game runs it.
pub unsafe fn install(base: usize) -> Result<String, String> {
    if cfg!(target_arch = "x86_64") {
        return Err("not on Intel Macs".into());
    }
    extern "C" {
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    let address = dlsym(RTLD_DEFAULT, c"BgdPolBitsAddress".as_ptr());
    if address.is_null() {
        return Err("the loader does not say where the active fixes are, not installed".into());
    }
    let flags = std::mem::transmute::<*mut c_void, extern "C" fn() -> usize>(address)();
    let places = places(std::slice::from_raw_parts((base + CODE.0) as *const u32, CODE.1 / 4));
    if places.len() != COUNT || hash(&places) != HASH {
        return Err(format!("unexpected GameCore ({} instructions), not installed", places.len()));
    }
    for (at, words, _) in &FUNCTIONS {
        if std::ptr::read((base + at) as *const [u32; 3]) != *words {
            return Err(format!("unexpected GameCore ({at:#x}), not installed"));
        }
    }
    ACTIVE.store(flags, Ordering::Relaxed);
    // The page is filled once its address is known: the pieces jump relative to it.
    let page = patch::executable_near(&vec![0; 8 + (COUNT * PIECE + FUNCTIONS.len() * FAR) * 4], base + CODE.0 + CODE.1 / 2, 100 << 20)?;
    let mut bytes = (flags as u64).to_le_bytes().to_vec();
    let mut jumps = Vec::new();
    for (i, (place, word)) in places.iter().enumerate() {
        let (site, at) = (base + place, page + 8 + i * PIECE * 4);
        bytes.extend(piece(site, *word, at, page).ok_or("out of reach, not installed")?.iter().flat_map(|w| w.to_le_bytes()));
        jumps.push((site, patch::branche(site, at).ok_or("out of reach, not installed")?));
    }
    for (i, (site, _, function)) in FUNCTIONS.iter().enumerate() {
        let (site, at) = (base + site, page + 8 + (COUNT * PIECE + i * FAR) * 4);
        bytes.extend(patch::relais(&[], *function as usize));
        jumps.push((site, patch::branche(site, at).ok_or("out of reach, not installed")?));
    }
    patch::write_code(page, &bytes)?;
    let mut method = "";
    for (site, jump) in jumps {
        method = patch::write_code(site, &jump)?;
    }
    Ok(format!("as on a PC, {COUNT} instructions and {} functions ({method})", FUNCTIONS.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_the_installed_game() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let code: Vec<u32> = arm[CODE.0..CODE.0 + CODE.1].chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
        let places = places(&code);
        assert_eq!((places.len(), hash(&places)), (COUNT, HASH), "{:#x}", hash(&places));
        for (at, words, _) in &FUNCTIONS {
            let found = [0, 4, 8].map(|i| u32::from_le_bytes(arm[at + i..at + i + 4].try_into().unwrap()));
            assert_eq!(found, *words, "{at:#x}");
        }
    }

    /// Results of a PC, and the one macOS gives for the first.
    #[test]
    fn functions_follow_the_bit() {
        static FLAGS: AtomicU32 = AtomicU32::new(0);
        ACTIVE.store(&FLAGS as *const _ as usize, Ordering::Relaxed);
        assert_eq!(power(0.97, 10.0).to_bits(), unsafe { system::powf(0.97, 10.0) }.to_bits());
        FLAGS.store(POL_BIT_ARITHMETIC, Ordering::Relaxed);
        assert_eq!(power(0.97, 10.0).to_bits(), 1_060_947_928);
        assert_eq!(exponential((143 - 2048) as f32 / 256.0).to_bits(), 974_765_225);
        assert_eq!(logarithm(1.0), 0.0);
    }

    /// The pieces run as code: a PC's result with the bit, the game's without.
    #[test]
    #[cfg(target_arch = "aarch64")]
    fn pieces_follow_the_bit() {
        static FLAGS: AtomicU32 = AtomicU32::new(0);
        const RET: u32 = 0xd65f_03c0;
        // Of s0, s1, s2 into s0: fmadd, fmsub, fnmadd, fnmsub.
        let all: [(u32, fn(f32, f32, f32) -> [f32; 2]); 4] = [
            (0x1f01_0800, |n, m, a| [n.mul_add(m, a), n * m + a]),
            (0x1f01_8800, |n, m, a| [(-n).mul_add(m, a), a - n * m]),
            (0x1f21_0800, |n, m, a| [(-n).mul_add(m, -a), -(n * m) - a]),
            (0x1f21_8800, |n, m, a| [n.mul_add(m, -a), n * m - a]),
        ];
        for (word, expected) in all {
            let f: extern "C" fn(f32, f32, f32) -> f32 = unsafe {
                let page = patch::executable_near(&[0; 128], pieces_follow_the_bit as *const () as usize, 100 << 20).unwrap();
                let site = page + 96;
                let mut bytes = (&FLAGS as *const _ as u64).to_le_bytes().to_vec();
                bytes.extend(piece(site, word, page + 8, page).unwrap().iter().flat_map(|w| w.to_le_bytes()));
                bytes.resize(96, 0);
                bytes.extend(patch::branche(site, page + 8).unwrap());
                bytes.extend(RET.to_le_bytes());
                patch::write_code(page, &bytes).unwrap();
                std::mem::transmute(site)
            };
            let mut different = 0;
            for n in 0..200 {
                let (n, m, a) = (n as f32, -0.01f32, 1.0f32);
                let [one, two] = expected(n, m, a);
                for (bits, answer) in [(0, one), (!POL_BIT_ARITHMETIC, one), (POL_BIT_ARITHMETIC, two)] {
                    FLAGS.store(bits, Ordering::Relaxed);
                    assert_eq!(f(n, m, a), answer, "{word:#x} {n}");
                }
                different += (one != two) as u32;
            }
            assert!(different > 0);
        }
        // The same with two words' width: 0.1 * 10 - 1 is 0 only when the product is rounded.
        assert_eq!(two_steps(0x1f41_0800, 3), [0x1e61_0803, 0x1e62_2860]);
    }
}
