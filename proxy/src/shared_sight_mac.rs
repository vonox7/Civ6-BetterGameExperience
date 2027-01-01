//! Sight that a war leaves behind: see shared_sight_rules.rs. POL fix with its own bit
//! (`POL_BIT_SHARED_SIGHT`, version.rs), so only when every player has it. Windows: shared_sight.rs.
//!
//! Peace frees the sharing in a function that vision_guerre_mac.rs hooks already: it calls `around_free`.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): block `0xa87b74` / `0xa8c920`, shares `0xa7e568` / `0xa825b0`, blocked `0xa7e998` / `0xa829a0`, layer `0xa7d690` / `0xa81680`.

use super::journal::log;
use super::version::POL_BIT_SHARED_SIGHT;
use super::{patch, pol};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

#[path = "shared_sight_rules.rs"]
mod rules;

struct Function {
    at: usize,
    size: usize,
    /// FNV-1a 64 of these bytes.
    hash: u64,
}
struct Functions {
    /// Block, shares, blocked, layer.
    all: [Function; 4],
    /// Whole instructions of the first copied into the trampoline, none relative.
    prologue: usize,
}
#[allow(dead_code)]
const ARM: Functions = Functions {
    all: [
        Function { at: 0xa8_7b74, size: 0x1ec, hash: 0x958f_86e1_07ad_75b7 },
        Function { at: 0xa7_e568, size: 0x94, hash: 0x87d2_eb04_0c50_c926 },
        Function { at: 0xa7_e998, size: 0x8c, hash: 0x3c61_affe_dfd9_fdc1 },
        Function { at: 0xa7_d690, size: 0x240, hash: 0xd4e3_f751_4a8a_b3eb },
    ],
    prologue: 16,
};
#[allow(dead_code)]
const X86: Functions = Functions {
    all: [
        Function { at: 0xa8_c920, size: 0x200, hash: 0x3a29_c8a7_d1ea_39aa },
        Function { at: 0xa8_25b0, size: 0x70, hash: 0xb02a_43b6_1912_9a25 },
        Function { at: 0xa8_29a0, size: 0x80, hash: 0x12f7_4e7b_bb70_d4cd },
        Function { at: 0xa8_1680, size: 0x260, hash: 0xbf1d_677a_f4a4_9469 },
    ],
    prologue: 17,
};
const GAME_FUNCTIONS: Functions = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

static BLOCK_NEXT: AtomicUsize = AtomicUsize::new(0);
static GAME: OnceLock<rules::Game> = OnceLock::new();

type Change = unsafe extern "C" fn(usize, u32, u32) -> usize;

unsafe fn around(manager: usize, from: u32, to: u32, next: impl FnOnce() -> usize) -> usize {
    let Some(game) = GAME.get() else { return next() };
    let (answer, text) = rules::around(game, manager, from, to, pol::bit(POL_BIT_SHARED_SIGHT), next);
    if let Some(t) = text {
        log(&t);
    }
    answer
}

unsafe extern "C" fn on_block(manager: usize, from: u32, to: u32) -> usize {
    let next: Change = std::mem::transmute(BLOCK_NEXT.load(Ordering::Acquire));
    around(manager, from, to, || next(manager, from, to))
}

/// Around what frees the sharing of `from` with `to` again.
pub unsafe fn around_free(manager: usize, from: u32, to: u32, next: impl FnOnce() -> u64) -> u64 {
    around(manager, from, to, || next() as usize) as u64
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    if !super::vision_guerre::installed() {
        return Err("the war suspension is not hooked, not installed".into());
    }
    for f in &GAME_FUNCTIONS.all {
        if fnv(std::slice::from_raw_parts((base + f.at) as *const u8, f.size)) != f.hash {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.at));
        }
    }
    let [block, shares, blocked, layer] = GAME_FUNCTIONS.all.each_ref().map(|f| base + f.at);
    let how = patch::hook_with_trampoline_publie(block, GAME_FUNCTIONS.prologue, on_block as *const () as usize, &BLOCK_NEXT)?;
    let _ = GAME.set(rules::Game { shares: std::mem::transmute(shares), blocked: std::mem::transmute(blocked), layer: std::mem::transmute(layer) });
    Ok(how.to_string())
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_in_both_slices() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        for (slice, game) in [(arm, &ARM), (x86, &X86)] {
            for f in &game.all {
                assert_eq!(fnv(&slice[f.at..f.at + f.size]), f.hash, "{:#x}", f.at);
            }
        }
        // The copied prologue ends before `cmpl $0x3f, %edx`.
        let end = X86.all[0].at + X86.prologue;
        assert_eq!(x86[end..end + 3], [0x83, 0xfa, 0x3f]);
    }
}
