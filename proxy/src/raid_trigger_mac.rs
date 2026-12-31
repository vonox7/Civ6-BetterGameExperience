//! A barbarian raid (`BehaviorTree.m_trigger`) remembers by raw pointer the unit that started it. Once that
//! unit is gone, a running game still points at it, a loaded game has none, and no repair can change that.
//! Before the game writes a trigger (for a check, a save), a unit that is no longer in the game becomes none.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): writer `0x6b7820` / `0x6bf250` (stream, trigger),
//! unit by key `0x6c3874` / `0x6cb190`, as the reader of the trigger looks it up (`0x6b8e68` / `0x6c0892`).
//! Same layout on both. A fix with a bit (`POL_BIT_LOADED_GAME`): only when every player has it.
//! Windows: raid_trigger.rs.

use super::journal::log;
use super::version::POL_BIT_LOADED_GAME;
use super::{patch, pol};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

struct Game {
    writer: usize,
    unit_by_key: usize,
    /// Whole instructions copied into the trampoline, none relative.
    prologue: usize,
    /// Of both functions: size, FNV-1a 64 of the body.
    known: [(usize, u64); 2],
}
#[allow(dead_code)]
const ARM: Game = Game { writer: 0x6b_7820, unit_by_key: 0x6c_3874, prologue: 16, known: [(0x574, 0x4a43d30a8f38cc64), (0x84, 0x16a0cbf966cc9e37)] };
#[allow(dead_code)]
const X86: Game = Game { writer: 0x6b_f250, unit_by_key: 0x6c_b190, prologue: 18, known: [(0x4e8, 0x8223ceaf51b7bb77), (0x6b, 0xdbffa169682fce99)] };
const GAME: Game = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

fn fnv(body: &[u8]) -> u64 {
    body.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

const TRIGGER_UNIT: usize = 0x90;
const UNIT_OWNER: usize = 0x130;
const UNIT_ID: usize = 0xb8;
static BASE: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicUsize = AtomicUsize::new(0);
static GONE: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct Key(i16, i16, i32);

unsafe extern "C" fn on_write(stream: usize, trigger: usize) -> usize {
    let at = (trigger + TRIGGER_UNIT) as *mut usize;
    let unit = at.read_unaligned();
    if unit != 0 && pol::bit(POL_BIT_LOADED_GAME) {
        let key = Key(((unit + UNIT_OWNER) as *const i32).read_unaligned() as i16, 1, ((unit + UNIT_ID) as *const i32).read_unaligned());
        let find: unsafe extern "C" fn(&Key) -> usize = std::mem::transmute(BASE.load(Ordering::Relaxed) + GAME.unit_by_key);
        if find(&key) != unit {
            at.write_unaligned(0);
            let n = GONE.fetch_add(1, Ordering::Relaxed) + 1;
            log(&format!("trigger: unit {:x} of player {} is gone, none from now on ({n} so far)", key.2, key.0));
        }
    }
    let next: unsafe extern "C" fn(usize, usize) -> usize = std::mem::transmute(NEXT.load(Ordering::Acquire));
    next(stream, trigger)
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    for (at, (size, print)) in [GAME.writer, GAME.unit_by_key].into_iter().zip(GAME.known) {
        if fnv(std::slice::from_raw_parts((base + at) as *const u8, size)) != print {
            return Err(format!("unexpected GameCore ({at:#x}), not installed"));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    patch::hook_with_trampoline_publie(base + GAME.writer, GAME.prologue, on_write as *const () as usize, &NEXT).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both functions in both slices of the installed GameCore, and that the reader of the trigger uses this lookup.
    #[test]
    fn functions_in_both_slices() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        for (t, g) in [(arm, &ARM), (x86, &X86)] {
            for (at, (size, print)) in [g.writer, g.unit_by_key].into_iter().zip(g.known) {
                assert_eq!(fnv(&t[at..at + size]), print, "{at:#x}");
            }
        }
        let word = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        assert_eq!(patch::cible_branche(0x6b8e68, word(0x6b8e68)), Some(ARM.unit_by_key));
        assert_eq!(patch::cible_rel32_x86(0x6c0892, &x86[0x6c0892..0x6c0897]), Some(X86.unit_by_key));
        // movq %rax, 0x90(%r14): the unit found goes into the trigger.
        assert_eq!(x86[0x6c0897..0x6c089e], [0x49, 0x89, 0x86, 0x90, 0, 0, 0]);
        // The copied prologue ends before `movq %rdi, %rbx`, whole instructions, none relative.
        assert_eq!(x86[X86.writer..X86.writer + 18], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x20, 0x49, 0x89, 0xf6]);
    }
}
