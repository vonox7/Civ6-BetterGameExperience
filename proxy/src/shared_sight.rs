//! Sight that a war leaves behind: see shared_sight_rules.rs. POL fix with its own bit
//! (`POL_BIT_SHARED_SIGHT`, version.rs). macOS: shared_sight_mac.rs.
//!
//! Peace frees the sharing in a function that vision_guerre.rs hooks already: it calls `around_free`.
//!
//! GameCore_XP2 1.0.12.74: block `180359d70`, shares `180357450`, blocked `1803573f0`,
//! layer `180356d70`. The last two are read from the calls in the end of sharing, `18035cda0`.

use crate::version::POL_BIT_SHARED_SIGHT;
use crate::{detours, log, pe, pol};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

#[path = "shared_sight_rules.rs"]
mod rules;

const BLOCK: &str = "40 55 56 48 83 EC 68 49 63 F0 48 8B E9 4C 8B 41 08 4D 85 C0 0F 84 ?? ?? ?? ?? 83 FE 40 0F 83 ?? ?? ?? ?? \
     49 63 0C B0 83 F9 FF";
/// In `BLOCK`, the call that asks whether the sight is shared.
const SHARES: &str = "8B D6 49 8B CE E8 ?? ?? ?? ?? 84 C0 0F 84 ?? ?? ?? ?? 48 89 9C 24 80 00 00 00 48 89 BC 24 88 00 00 00";
/// In the end of sharing: the call that asks whether it is blocked, then the two that take the second layer.
const BLOCKED: &str = "8B D7 49 8B CE E8 ?? ?? ?? ?? 84 C0 0F 85 ?? ?? ?? ?? 48 89 B4 24 B0 00 00 00 B9 29 03 9A 5A";
const LAYER: &str = "41 8B 1E BA 01 00 00 00 44 8B C3 49 8B CD E8 ?? ?? ?? ?? 48 8B 4C 24 50 44 8B C3 33 D2 48 8B F8 E8";
/// Whole instructions copied into the trampoline, none relative.
const PROLOGUE: usize = 17;

static BLOCK_NEXT: AtomicUsize = AtomicUsize::new(0);
static GAME: OnceLock<rules::Game> = OnceLock::new();

type Change = unsafe extern "system-unwind" fn(usize, u32, u32) -> usize;

unsafe fn around(manager: usize, from: u32, to: u32, next: impl FnOnce() -> usize) -> usize {
    let Some(game) = GAME.get() else { return next() };
    let (answer, text) = rules::around(game, manager, from, to, pol::bit(POL_BIT_SHARED_SIGHT), next);
    if let Some(t) = text {
        log(&t);
    }
    answer
}

unsafe extern "system-unwind" fn on_block(manager: usize, from: u32, to: u32) -> usize {
    let next: Change = std::mem::transmute(BLOCK_NEXT.load(Ordering::Acquire));
    around(manager, from, to, || next(manager, from, to))
}

/// Around what frees the sharing of `from` with `to` again.
pub unsafe fn around_free(manager: usize, from: u32, to: u32, next: impl FnOnce() -> u64) -> u64 {
    around(manager, from, to, || next() as usize) as u64
}

/// Target of the `call` whose opcode is at `at` in `.text`.
fn called(image: &pe::Image, at: u32) -> Option<u32> {
    let text = image.section(".text")?;
    let i = (at - text.rva) as usize;
    let bytes = image.data(&text).get(i..i + 5)?;
    (bytes[0] == 0xE8).then(|| (at + 5).wrapping_add_signed(i32::from_le_bytes(bytes[1..].try_into().unwrap())))
}

/// Block; shares, blocked, layer.
fn find(image: &pe::Image) -> Result<(u32, [u32; 3]), String> {
    let block = detours::unique(image, "sharing of sight blocked", BLOCK)?;
    let shares = detours::unique(image, "sight shared?", SHARES)?;
    let blocked = detours::unique(image, "sharing blocked?", BLOCKED)?;
    let layer = detours::unique(image, "layer of sight", LAYER)?;
    if !(block..block + 0x200).contains(&shares) || !(blocked..blocked + 0x200).contains(&layer) {
        return Err("sharing of sight: a call is elsewhere".into());
    }
    let call = |at: u32| called(image, at).ok_or("sharing of sight: no call");
    if call(layer + 14)? != call(layer + 32)? {
        return Err("sharing of sight: two functions for a layer".into());
    }
    Ok((block, [call(shares + 5)?, call(blocked + 5)?, call(layer + 14)?]))
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("shared sight", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    if !crate::vision_guerre::installed() {
        return Err("the war suspension is not hooked".into());
    }
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let (block, [shares, blocked, layer]) = find(&image)?;
    let at = |rva: u32| base + rva as usize;
    detours::install_whole("sharing of sight blocked", at(block), PROLOGUE, on_block as *const () as usize, &BLOCK_NEXT)?;
    let _ = GAME.set(rules::Game { shares: std::mem::transmute(at(shares)), blocked: std::mem::transmute(at(blocked)), layer: std::mem::transmute(at(layer)) });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_in_installed_gamecore() {
        let Ok(bytes) = std::fs::read(crate::patch::test_gamecore()) else {
            eprintln!("GameCore missing, test skipped");
            return;
        };
        find(&pe::Image::file(&bytes).unwrap()).unwrap();
    }
}
