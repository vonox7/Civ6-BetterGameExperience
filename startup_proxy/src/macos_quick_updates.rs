//! The next player of a turn asked for one frame earlier, under macOS (`quick_updates=on|off`, on by default).
//!
//! Game Core computes one player, then stands still until the main thread asks for the next one (`0x10137fccc`,
//! request `0xb186b9fb`). The main thread asks from its update of every frame (`0x10138f850`), only once Game Core is
//! idle and all its events are played: one frame gives the queue free, the next one plays the events and closes the
//! playback, only the one after asks. Here the frame that closes the playback also asks, by a second run of the same
//! function, which checks everything again itself: one frame less for each of about 18 players a turn.
//!
//! What Game Core computes, and in which order, stays the same: only the moment of the request changes, which depends
//! on the frame rate anyway.
//!
//! Only arm64: the addresses are not known for x86_64. The function is checked whole (FNV-1a) at the start.

use super::journal::log;
use super::options::lire;
use super::patch;
use super::salon_texte::actif_off;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// The update of a frame (object, seconds): size, fingerprint.
const UPDATE: (usize, usize, u64) = (0x1_0138_f850, 0x610, 0x3bfb_92d5_73e4_0e42);
/// Returns the manager of Game Core.
const MANAGER: usize = 0x1_0138_0000;
/// Its queue of messages: the number in work is in `+0x40`.
const MESSAGES: usize = 0x1_0f09_b8b0;
/// The queue of events.
const EVENTS: usize = 0x1_0d41_b740;
/// In the object of the update: events to play, playback to close.
const TO_PLAY: usize = 0x11f7;
const TO_CLOSE: usize = 0x11f9;
/// In the manager: request sent, queue kept by the main thread, requests allowed.
const ASKED: usize = 6;
const LOCKED: usize = 10;
const ALLOWED: usize = 11;

static SLIDE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

fn image(a: usize) -> usize {
    a.wrapping_add(SLIDE.load(Relaxed))
}

unsafe fn read<T: Copy>(a: usize) -> T {
    std::ptr::read_volatile(a as *const T)
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Nothing sent to Game Core is still in work.
unsafe fn core_idle() -> bool {
    let messages: usize = read(image(MESSAGES));
    messages != 0 && read::<u32>(messages + 0x40) == 0
}

/// Bytes of events: held or being played by the main thread, and those Game Core wrote since.
unsafe fn events() -> (u32, u32) {
    let queue = image(EVENTS);
    let queue = queue + 0x20 + 0x90 * read::<u32>(queue + 4) as usize;
    let written = (read::<u32>(queue + 0x30) & 1) as usize;
    (read(queue + 0x18 * (written ^ 1) + 0x10), read(queue + 0x18 * written + 0x10))
}

unsafe extern "C-unwind" fn update(this: usize, seconds: f32) {
    let original: unsafe extern "C-unwind" fn(usize, f32) = std::mem::transmute(ORIGINAL.load(Relaxed));
    let closing = read::<u8>(this + TO_CLOSE) != 0;
    original(this, seconds);
    if !closing || read::<u8>(this + TO_CLOSE) != 0 || read::<u8>(this + TO_PLAY) == 0 || !core_idle() || events() != (0, 0) {
        return;
    }
    let manager: unsafe extern "C-unwind" fn() -> usize = std::mem::transmute(image(MANAGER));
    let manager = manager();
    if manager != 0 && read::<u8>(manager + ASKED) == 0 && read::<u8>(manager + LOCKED) == 0 && read::<u8>(manager + ALLOWED) != 0 {
        original(this, 0.0);
    }
}

fn off(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("quick_updates=")).last().map(str::trim) == Some("off")
}

pub unsafe fn install(slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    if off(&cfg) {
        log("next player: asked for a frame later, as the game does (quick_updates=off)");
        return Ok(());
    }
    if !cfg!(target_arch = "aarch64") {
        return Err("not installed (only for Apple silicon)".into());
    }
    SLIDE.store(slide as usize, Relaxed);
    let (address, size, print) = UPDATE;
    if fnv(std::slice::from_raw_parts(image(address) as *const u8, size)) != print {
        return Err("not installed, unknown version of the game".into());
    }
    patch::hook_with_trampoline_publie(image(address), 16, update as *const () as usize, &ORIGINAL)?;
    log("next player: asked for as soon as the events of the last one are played");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting() {
        assert!(!off(""));
        assert!(!off("quick_updates=off\nquick_updates=on"));
        assert!(off("quick_updates=on\n quick_updates= off\n"));
    }
}
