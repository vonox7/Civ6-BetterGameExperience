//! A loaded game forgets that a city was razed: see razed_city_rules.rs. POL fix with its own bit
//! (`POL_BIT_RAZED_CITY`, version.rs), so only when every player has it. Windows: razed_city.rs.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): `SimpleRequirement::Initialize` `0xc7b03c` / `0xc957c0`,
//! `DynamicModifier::LoadState` `0xc6f164` / `0xc89370` (the modifier, three lists, two booleans).

use super::journal::log;
use super::version::POL_BIT_RAZED_CITY;
use super::{patch, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "razed_city_rules.rs"]
mod rules;

struct Function {
    at: usize,
    /// Whole instructions copied into the trampoline, none relative.
    prologue: usize,
    size: usize,
    /// FNV-1a 64 of these bytes.
    hash: u64,
}
/// `Initialize`, `LoadState`.
type Game = [Function; 2];
#[allow(dead_code)]
const ARM: Game = [
    Function { at: 0xc7_b03c, prologue: 16, size: 0x1c0, hash: 0xd5d7_5511_0c9d_d10b },
    Function { at: 0xc6_f164, prologue: 16, size: 0x704, hash: 0x3226_d764_eb72_e157 },
];
#[allow(dead_code)]
const X86: Game = [
    Function { at: 0xc9_57c0, prologue: 16, size: 0x183, hash: 0x20d7_a0f2_eaf1_7d16 },
    Function { at: 0xc8_9370, prologue: 20, size: 0x700, hash: 0xde0c_4d9b_da75_67f8 },
];
const GAME: Game = if cfg!(target_arch = "x86_64") { X86 } else { ARM };
const SLOTS: rules::Slots = rules::Slots { triggered: 0x60, inverse: 0x48, test: 0xb8 };

static INITIALIZE_NEXT: AtomicUsize = AtomicUsize::new(0);
static LOAD_NEXT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn on_initialize(requirement: usize, parameters: usize) -> usize {
    let next: unsafe extern "C" fn(usize, usize) -> usize = std::mem::transmute(INITIALIZE_NEXT.load(Ordering::Acquire));
    let result = next(requirement, parameters);
    if pol::bit(POL_BIT_RAZED_CITY) {
        if let Some(n) = rules::after_initialize(requirement, &SLOTS) {
            log(&format!("razed city: requirement met for good kept while loading ({n} so far)"));
        }
    }
    result
}

unsafe extern "C" fn on_load(modifier: usize, a: usize, b: usize, c: usize, d: usize, e: usize) -> usize {
    let next: unsafe extern "C" fn(usize, usize, usize, usize, usize, usize) -> usize = std::mem::transmute(LOAD_NEXT.load(Ordering::Acquire));
    rules::while_loading(|| next(modifier, a, b, c, d, e))
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    for f in &GAME {
        if fnv(std::slice::from_raw_parts((base + f.at) as *const u8, f.size)) != f.hash {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.at));
        }
    }
    let [initialize, load] = &GAME;
    patch::hook_with_trampoline_publie(base + initialize.at, initialize.prologue, on_initialize as *const () as usize, &INITIALIZE_NEXT)?;
    patch::hook_with_trampoline_publie(base + load.at, load.prologue, on_load as *const () as usize, &LOAD_NEXT).map(str::to_string)
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both functions in both slices of the installed GameCore, and the calls through the virtual tables.
    #[test]
    fn functions_in_both_slices() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        for (slice, game) in [(arm, &ARM), (x86, &X86)] {
            for f in game {
                assert_eq!(fnv(&slice[f.at..f.at + f.size]), f.hash, "{:#x}", f.at);
            }
        }
        // ldr x8, [x8, #slot]: triggered, test, inverse.
        let word = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        for (at, slot) in [(0xc7b158, SLOTS.triggered), (0xc7b178, SLOTS.test), (0xc7b198, SLOTS.inverse)] {
            assert_eq!(word(at), 0xf940_0108 | (slot as u32 / 8) << 10, "{at:#x}");
        }
        assert_eq!(x86[0xc958c3..0xc958c6], [0xff, 0x50, SLOTS.triggered as u8]);
        assert_eq!(x86[0xc958df..0xc958e5], [0xff, 0x90, SLOTS.test as u8, 0, 0, 0]);
        assert_eq!(x86[0xc958f5..0xc958f8], [0xff, 0x50, SLOTS.inverse as u8]);
        // The copied prologues end before `movq 0x8(%rsi), %rcx` and `movl %r9d, -0x5c(%rbp)`.
        assert_eq!(x86[0xc957d0..0xc957d4], [0x48, 0x8b, 0x4e, 0x08]);
        assert_eq!(x86[0xc89384..0xc89388], [0x44, 0x89, 0x4d, 0xa4]);
    }
}
