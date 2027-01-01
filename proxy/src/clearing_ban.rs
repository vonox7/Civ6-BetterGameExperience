//! World Congress ban on clearing a feature: the same fix as clearing_ban_mac.rs, which explains it.
//! POL fix with its own bit (`POL_BIT_CLEARING_BAN`, version.rs).
//!
//! GameCore_XP2 1.0.12.74: `1802f7580` (player, feature, ban, yield, amount) skips yield and amount for
//! a ban at `1802f7590` and always appends to the vector in `player+0x5c0` (end in `+0x5c8`); called by the
//! ban (`1808c6630`, yield -1, amount 0) and by the yield (`18088cd80`).

use crate::version::POL_BIT_CLEARING_BAN;
use crate::{detours, log, pe, pol};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// The whole start, up to the call that appends the entry.
const ADD: &str = "48 83 EC 38 89 54 24 20 44 88 44 24 24 45 84 C0 75 0D 8B 44 24 60 89 44 24 2C 44 89 4C 24 28 48 81 C1 B0 05 00 00 E8";
/// Up to the `jne`, which reads the flags of the last one copied: the jump back does not change them.
const PROLOGUE: usize = 16;

/// Of the player: end of the vector. Of an entry: size, ban, yield, amount.
const END: usize = 0x5c8;
const ENTRY: usize = 0x10;
const BANNED: usize = 4;
const YIELD: usize = 8;
const AMOUNT: usize = 12;

static NEXT: AtomicUsize = AtomicUsize::new(0);
/// Lines written, one per ban, at most `MAX_LINES`.
static LINES: AtomicU32 = AtomicU32::new(0);
const MAX_LINES: u32 = 12;

type Add = unsafe extern "system-unwind" fn(usize, i32, u32, i32, i32);

unsafe extern "system-unwind" fn on_add(player: usize, feature: i32, banned: u32, yield_type: i32, amount: i32) {
    let next: Add = std::mem::transmute(NEXT.load(Ordering::Acquire));
    next(player, feature, banned, yield_type, amount);
    if banned & 0xff == 0 || !pol::bit(POL_BIT_CLEARING_BAN) {
        return;
    }
    let e = std::ptr::read_unaligned((player + END) as *const usize) - ENTRY;
    if std::ptr::read((e + BANNED) as *const u8) == 0 {
        return;
    }
    let before = [YIELD, AMOUNT].map(|c| std::ptr::read_unaligned((e + c) as *const i32));
    std::ptr::write_unaligned((e + YIELD) as *mut i32, yield_type);
    std::ptr::write_unaligned((e + AMOUNT) as *mut i32, amount);
    if LINES.fetch_add(1, Ordering::Relaxed) < MAX_LINES {
        log(&format!("ban on clearing feature {feature}: yield {yield_type} and amount {amount} stored, the game had left {before:?}"));
    }
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("ban on clearing", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let at = base + detours::unique(&image, "entry of a feature", ADD)? as usize;
    detours::install_whole("ban on clearing", at, PROLOGUE, on_add as *const () as usize, &NEXT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_in_installed_gamecore() {
        let Ok(bytes) = std::fs::read(crate::patch::test_gamecore()) else {
            eprintln!("GameCore missing, test skipped");
            return;
        };
        detours::unique(&pe::Image::file(&bytes).unwrap(), "entry of a feature", ADD).unwrap();
    }
}
