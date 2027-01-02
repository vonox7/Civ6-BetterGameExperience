//! Arithmetic, Apple silicon: the results of a PC. POL fix with its own bit (`POL_BIT_ARITHMETIC`,
//! version.rs), so only when every player has it. Two things come out differently in the last digit:
//!
//! - **`a * b + c`** is two instructions on a PC, and the product is rounded before the sum. On Apple silicon
//!   the compiler makes it one instruction that rounds once, at the end. The game has 115 of these, among them
//!   in the noise that makes maps, in war weariness and in the strength of units.
//! - **`powf`, `expf`, `logf`** of Windows give the exact result, rounded. Those of macOS miss it at times:
//!   `0.97 ^ 10`, from the AI's rating of a military operation. The game calls them in 12 places.
//!
//! The game often cuts a result down to a whole number, and then the last digit can decide.
//!
//! And one comes out quite differently: **a division by zero, cut down to a whole number**. On a PC that is the
//! smallest number there is, on Apple silicon the largest (or 0, for 0 / 0). Seen: once every city an AI knows
//! has its religion, it divides its religious targets by 0 other cities, and only on the Mac missionaries, gurus
//! and holy sites got up to 21 points more: another order in a city, and repairs.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6, arm64: each of the 115 instructions becomes a jump to a short piece of
//! code that multiplies, then adds, and jumps back; the three functions are replaced where the game jumps to
//! them, and the same for the 30 places that make a whole number of a division. The active fixes are read from the loader (`BgdPolBitsAddress`); without the bit all is as before.
//! Windows needs nothing and announces the bit. Not on Intel Macs: with one in the game it is off for everyone.

use super::patch;
use super::version::POL_BIT_ARITHMETIC;
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// Where these instructions are, and FNV-1a 64 of their places and words. A list and no search: in memory the
/// other fixes have put addresses into the code, and a part of an address can look like one.
const COUNT: usize = 115;
#[rustfmt::skip]
const PLACES: [u32; COUNT] = [
    0xfcd24, 0x2aba74, 0x2abbb0, 0x2ac014, 0x2ac504, 0x2ac780, 0x34b000, 0x50a6b4, 0x55f7b8, 0x57c628,
    0x5beb00, 0x5e0718, 0x699d28, 0x6a193c, 0x6a1978, 0x6b39f0, 0x6b3e80, 0x6b3ebc, 0x71a384, 0x839f54,
    0x83a0ec, 0x83a0fc, 0x83a108, 0x83a5c8, 0x83a5d8, 0x83a5e4, 0x83b5ac, 0x83b5c4, 0x83b5d0, 0x83b5e0,
    0x83b5f0, 0x83b600, 0x83b610, 0x83b620, 0x83b63c, 0x83b648, 0x83b65c, 0x83b670, 0x83b684, 0x83bbb8,
    0x83bbc8, 0x83bed8, 0x83befc, 0x83bf00, 0x83bf08, 0x83bf34, 0x83bf3c, 0x83bf88, 0x83bf90, 0x83c004,
    0x83c014, 0x83c088, 0x83c0b4, 0x83c0c4, 0x83c148, 0x83c178, 0x83c188, 0x83ce58, 0x83ce60, 0x83ce6c,
    0x83cf98, 0x83cfc4, 0x83cff0, 0x83d104, 0x83d138, 0x83d1f4, 0x83d204, 0x83d22c, 0x83d23c, 0x83d254,
    0x83d25c, 0x83d2ac, 0x83d2c4, 0x83d388, 0x83d38c, 0x83d39c, 0x83d4c8, 0x83d4f4, 0x83d520, 0x83d634,
    0x83d668, 0x83d724, 0x83d734, 0x83d75c, 0x83d76c, 0x83d784, 0x83d78c, 0x83d7dc, 0x83d7f4, 0x83dd90,
    0x83dda0, 0x83e2f8, 0x83e330, 0x83e360, 0x83e3bc, 0x83e410, 0x83e470, 0x884d5c, 0x884d70, 0x884e64,
    0x884e74, 0x884f10, 0x884f20, 0x95d080, 0x95d140, 0xc003cc, 0xc003e4, 0xc045e8, 0xc0b1d0, 0xc0ce80,
    0xc14330, 0xc14414, 0xc1467c, 0xc147ec, 0xc147f4,
];
const HASH: u64 = 0x42aa_7677_363b_459d;
/// Where a whole number with a sign is made of a division, and the hash as above.
const DIVIDED: usize = 30;
#[rustfmt::skip]
const DIVISIONS: [u32; DIVIDED] = [
    0x296c50, 0x2d0068, 0x4a42f4, 0x4f6300, 0x57c640, 0x58271c, 0x5ad804, 0x5f6794, 0x5f76cc, 0x66790c,
    0x6a429c, 0x6a70c8, 0x6ae6f0, 0x6b3290, 0x6f29d8, 0x71aa84, 0x884f5c, 0x884f70, 0xa2d6d8, 0xaa2b88,
    0xae1078, 0xae4bc4, 0xaf3f28, 0xaf3f88, 0xb298b8, 0xbf225c, 0xbf957c, 0xbf95ac, 0xc0cbe0, 0xc769e4,
];
const DIVISIONS_HASH: u64 = 0xa3ea_6de2_8bd2_f7f0;
/// Words of a piece.
const PIECE: usize = 12;

/// `fmadd`, `fmsub`, `fnmadd`, `fnmsub`, of one or two words' width.
#[cfg(test)]
fn fused(word: u32) -> bool {
    word & 0xff80_0000 == 0x1f00_0000
}

/// `fcvtns`, `fcvtps`, `fcvtms`, `fcvtzs`, `fcvtas`, of one or two words' width into a register of one.
#[cfg(test)]
fn whole(word: u32) -> bool {
    matches!(word & 0xffbf_fc00, 0x1e20_0000 | 0x1e28_0000 | 0x1e30_0000 | 0x1e38_0000 | 0x1e24_0000)
}

/// The places of `list`, with the words that stand there.
fn places(list: &[u32], read: impl Fn(usize) -> u32) -> Vec<(usize, u32)> {
    list.iter().map(|&at| (at as usize, read(at as usize))).collect()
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

/// The same for an instruction that makes a whole number: of infinity and of 0 / 0 the one of a PC.
fn whole_piece(site: usize, word: u32, at: usize, flags: usize) -> Option<[u32; PIECE]> {
    let (to, from, wide) = (word & 31, word >> 5 & 31, word & 0x0040_0000 != 0);
    let load = 0x5800_0000 | ((((flags as i64 - (at + 8) as i64) >> 2) as u32 & 0x7_ffff) << 5) | 16;
    // The exponent of the number; all ones: infinity or no number.
    let exponent = if wide {
        [0x9e66_0010 | from << 5, 0xd374_fa10, 0xd240_2a10] // fmov x16, d ; ubfx x16, x16, #52, #11 ; eor x16, x16, #0x7ff
    } else {
        [0x1e26_0010 | from << 5, 0x5317_7a10, 0x5200_1e10] // fmov w16, s ; ubfx w16, w16, #23, #8 ; eor w16, w16, #0xff
    };
    Some([
        0xf800_0c00 | (-160i32 as u32 & 0x1ff) << 12 | 31 << 5 | 16, // str x16, [sp, #-160]!
        word,
        load,                                                                  // ldr x16, flags
        0xb940_0210,                                                           // ldr w16, [x16]
        0x3600_0000 | POL_BIT_ARITHMETIC.trailing_zeros() << 19 | 6 << 5 | 16, // tbz w16, #bit, to the end
        exponent[0],
        exponent[1],
        exponent[2],
        0xb500_0000 | 2 << 5 | 16,                 // cbnz x16, over the next
        0x52b0_0000 | to,                          // mov w<to>, #0x80000000
        0xf840_0400 | 160 << 12 | 31 << 5 | 16,    // ldr x16, [sp], #160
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
    let read = |at| std::ptr::read((base + at) as *const u32);
    let (places, divisions) = (places(&PLACES, read), places(&DIVISIONS, read));
    if hash(&places) != HASH || hash(&divisions) != DIVISIONS_HASH {
        return Err("unexpected GameCore, not installed".into());
    }
    for (at, words, _) in &FUNCTIONS {
        if std::ptr::read((base + at) as *const [u32; 3]) != *words {
            return Err(format!("unexpected GameCore ({at:#x}), not installed"));
        }
    }
    ACTIVE.store(flags, Ordering::Relaxed);
    // The page is filled once its address is known: the pieces jump relative to it.
    let page = patch::executable_near(&vec![0; 8 + ((COUNT + DIVIDED) * PIECE + FUNCTIONS.len() * FAR) * 4], base + PLACES[COUNT / 2] as usize, 100 << 20)?;
    let mut bytes = (flags as u64).to_le_bytes().to_vec();
    let mut jumps = Vec::new();
    for (i, (place, word)) in places.iter().chain(&divisions).enumerate() {
        let (site, at) = (base + place, page + 8 + i * PIECE * 4);
        let piece = if i < COUNT { piece } else { whole_piece };
        bytes.extend(piece(site, *word, at, page).ok_or("out of reach, not installed")?.iter().flat_map(|w| w.to_le_bytes()));
        jumps.push((site, patch::branche(site, at).ok_or("out of reach, not installed")?));
    }
    for (i, (site, _, function)) in FUNCTIONS.iter().enumerate() {
        let (site, at) = (base + site, page + 8 + ((COUNT + DIVIDED) * PIECE + i * FAR) * 4);
        bytes.extend(patch::relais(&[], *function as usize));
        jumps.push((site, patch::branche(site, at).ok_or("out of reach, not installed")?));
    }
    patch::write_code(page, &bytes)?;
    let mut method = "";
    for (site, jump) in jumps {
        method = patch::write_code(site, &jump)?;
    }
    Ok(format!("as on a PC, {COUNT} sums, {DIVIDED} divisions and {} functions ({method})", FUNCTIONS.len()))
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
        let word = |at: usize| u32::from_le_bytes(arm[at..at + 4].try_into().unwrap());
        // All of them: the code of the image, searched.
        let found: Vec<_> = (0xcb8..0xfc_93a8).step_by(4).map(|at| (at, word(at))).filter(|(_, w)| fused(*w)).collect();
        assert_eq!(found, places(&PLACES, word));
        assert_eq!(hash(&found), HASH, "{:#x}", hash(&found));
        let divisions = places(&DIVISIONS, word);
        assert!(divisions.iter().all(|(_, w)| whole(*w)));
        assert_eq!(hash(&divisions), DIVISIONS_HASH, "{:#x}", hash(&divisions));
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

    /// A division by zero as a whole number: a PC's with the bit, the game's without. All others stay.
    #[test]
    #[cfg(target_arch = "aarch64")]
    fn whole_numbers_follow_the_bit() {
        static FLAGS: AtomicU32 = AtomicU32::new(0);
        const RET: u32 = 0xd65f_03c0;
        let code = |word: u32| unsafe {
            let page = patch::executable_near(&[0; 128], whole_numbers_follow_the_bit as *const () as usize, 100 << 20).unwrap();
            let site = page + 96;
            let mut bytes = (&FLAGS as *const _ as u64).to_le_bytes().to_vec();
            bytes.extend(whole_piece(site, word, page + 8, page).unwrap().iter().flat_map(|w| w.to_le_bytes()));
            bytes.resize(96, 0);
            bytes.extend(patch::branche(site, page + 8).unwrap());
            bytes.extend(RET.to_le_bytes());
            patch::write_code(page, &bytes).unwrap();
            site
        };
        // fcvtms w0, s0 ; fcvtzs w0, d0
        let short: extern "C" fn(f32) -> i32 = unsafe { std::mem::transmute(code(0x1e30_0000)) };
        let wide: extern "C" fn(f64) -> i32 = unsafe { std::mem::transmute(code(0x1e78_0000)) };
        let zero = std::hint::black_box(0.0f32);
        for (x, apple, pc) in [(10.0 / zero, i32::MAX, i32::MIN), (zero / zero, 0, i32::MIN), (-10.0 / zero, i32::MIN, i32::MIN), (-7.0, -7, -7), (0.0, 0, 0), (1e9, 1_000_000_000, 1_000_000_000)] {
            for (bits, answer) in [(0, apple), (!POL_BIT_ARITHMETIC, apple), (POL_BIT_ARITHMETIC, pc)] {
                FLAGS.store(bits, Ordering::Relaxed);
                assert_eq!((short(x), wide(x as f64)), (answer, answer), "{x} {bits:#x}");
            }
        }
    }
}
