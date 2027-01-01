//! Sight that a war leaves behind: see shared_sight_rules.rs. POL fix with its own bit
//! (`POL_BIT_SHARED_SIGHT`, version.rs). macOS: shared_sight_mac.rs.
//!
//! GameCore_XP2 1.0.12.74: block `180359d70`, free again `18035d180`, shares `180357450`, blocked `1803573f0`,
//! layer `180356d70`. The last two are read from the calls in the end of sharing, `18035cda0`.

use crate::version::POL_BIT_SHARED_SIGHT;
use crate::{detours, log, pe, pol};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

#[path = "shared_sight_rules.rs"]
mod rules;

const BLOCK: &str = "40 55 56 48 83 EC 68 49 63 F0 48 8B E9 4C 8B 41 08 4D 85 C0 0F 84 ?? ?? ?? ?? 83 FE 40 0F 83 ?? ?? ?? ?? \
     49 63 0C B0 83 F9 FF";
const FREE: &str = "4C 8B DC 41 55 41 56 48 81 EC B8 00 00 00 4C 8B E9 4D 63 F0 48 8B 49 08 48 85 C9 0F 84 ?? ?? ?? ?? \
     41 83 FE 40 0F 83 ?? ?? ?? ?? 4E 63 04 B1";
/// In `BLOCK`, the call that asks whether the sight is shared.
const SHARES: &str = "8B D6 49 8B CE E8 ?? ?? ?? ?? 84 C0 0F 84 ?? ?? ?? ?? 48 89 9C 24 80 00 00 00 48 89 BC 24 88 00 00 00";
/// In the end of sharing: the call that asks whether it is blocked, then the two that take the second layer.
const BLOCKED: &str = "8B D7 49 8B CE E8 ?? ?? ?? ?? 84 C0 0F 85 ?? ?? ?? ?? 48 89 B4 24 B0 00 00 00 B9 29 03 9A 5A";
const LAYER: &str = "41 8B 1E BA 01 00 00 00 44 8B C3 49 8B CD E8 ?? ?? ?? ?? 48 8B 4C 24 50 44 8B C3 33 D2 48 8B F8 E8";
/// Whole instructions copied into the trampolines, none relative.
const PROLOGUES: [usize; 2] = [17, 14];

static BLOCK_NEXT: AtomicUsize = AtomicUsize::new(0);
static FREE_NEXT: AtomicUsize = AtomicUsize::new(0);
static GAME: OnceLock<rules::Game> = OnceLock::new();

type Change = unsafe extern "system-unwind" fn(usize, u32, u32) -> usize;

unsafe fn around(next: &AtomicUsize, manager: usize, from: u32, to: u32) -> usize {
    let next: Change = std::mem::transmute(next.load(Ordering::Acquire));
    let Some(game) = GAME.get() else { return next(manager, from, to) };
    let (answer, text) = rules::around(game, manager, from, to, pol::bit(POL_BIT_SHARED_SIGHT), || next(manager, from, to));
    if let Some(t) = text {
        log(&t);
    }
    answer
}

unsafe extern "system-unwind" fn on_block(manager: usize, from: u32, to: u32) -> usize {
    around(&BLOCK_NEXT, manager, from, to)
}

unsafe extern "system-unwind" fn on_free(manager: usize, from: u32, to: u32) -> usize {
    around(&FREE_NEXT, manager, from, to)
}

/// Target of the `call` whose opcode is at `at` in `.text`.
fn called(image: &pe::Image, at: u32) -> Option<u32> {
    let text = image.section(".text")?;
    let i = (at - text.rva) as usize;
    let bytes = image.data(&text).get(i..i + 5)?;
    (bytes[0] == 0xE8).then(|| (at + 5).wrapping_add_signed(i32::from_le_bytes(bytes[1..].try_into().unwrap())))
}

/// Block, free; shares, blocked, layer.
fn find(image: &pe::Image) -> Result<([u32; 2], [u32; 3]), String> {
    let block = detours::unique(image, "sharing of sight blocked", BLOCK)?;
    let free = detours::unique(image, "sharing of sight free again", FREE)?;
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
    Ok(([block, free], [call(shares + 5)?, call(blocked + 5)?, call(layer + 14)?]))
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("shared sight", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let ([block, free], [shares, blocked, layer]) = find(&image)?;
    let at = |rva: u32| base + rva as usize;
    let _ = GAME.set(rules::Game { shares: std::mem::transmute(at(shares)), blocked: std::mem::transmute(at(blocked)), layer: std::mem::transmute(at(layer)) });
    detours::install_whole("sharing of sight blocked", at(block), PROLOGUES[0], on_block as *const () as usize, &BLOCK_NEXT)?;
    detours::install_whole("sharing of sight free again", at(free), PROLOGUES[1], on_free as *const () as usize, &FREE_NEXT)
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
