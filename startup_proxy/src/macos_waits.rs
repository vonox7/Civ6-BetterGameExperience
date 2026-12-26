//! Shorter waits between the players of a turn under macOS (`quick_updates=on|off`, on by default, and
//! `event_speed=1..32`, 1 by default: unchanged).
//!
//! Game Core computes one player, then stands still until the main thread asks for the next one (`0x10137fccc`,
//! request `0xb186b9fb`). The main thread asks from its update of every frame (`0x10138f850`), only once Game Core is
//! idle and all its events are played. At turn 107 with 17 players that was more than half of a turn:
//!
//! - one frame gives the queue free, the next one plays the events and closes the playback, only the one after asks.
//!   With `quick_updates` the frame that closes the playback also asks, by a second run of the same function, which
//!   checks everything again itself;
//! - a unit that moves or fights in sight holds its event (a counter in `event + 0x44`) until its animation ends, and
//!   with it all events that depend on it. With `event_speed=N`, the time that the frame gives to the visuals runs N
//!   times faster in frames that only wait for that: Game Core idle, an event held, no human's turn to wait for (the
//!   game's own test, entry `+0x1b0` of its interface). The game has a factor for this already, 1 in normal play.
//!
//! What Game Core computes, and in which order, stays the same: only the moment of the request changes, which depends
//! on the frame rate anyway.
//!
//! Only arm64: the addresses are not known for x86_64. Both functions are checked whole (FNV-1a) at the start.

use super::journal::log;
use super::options::lire;
use super::patch;
use super::salon_texte::actif_off;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

/// The update of a frame (object, seconds): size, fingerprint.
const UPDATE: (usize, usize, u64) = (0x1_0138_f850, 0x610, 0x3bfb_92d5_73e4_0e42);
/// The whole frame (application, times).
const FRAME: (usize, usize, u64) = (0x1_011e_3db4, 0x2a0, 0x79d5_f7b8_d004_107a);
/// Returns the manager of Game Core.
const MANAGER: usize = 0x1_0138_0000;
/// Its queue of messages: the number in work is in `+0x40`.
const MESSAGES: usize = 0x1_0f09_b8b0;
/// The queue of events.
const EVENTS: usize = 0x1_0d41_b740;
/// The game's interface, once used.
const INTERFACE: usize = 0x1_0e42_9158;
/// In the application: the factor of the visuals' time.
const TIME_FACTOR: usize = 0x67cc;
/// In the object of the update: events to play, playback to close.
const TO_PLAY: usize = 0x11f7;
const TO_CLOSE: usize = 0x11f9;
/// In the manager: request sent, queue kept by the main thread, requests allowed.
const ASKED: usize = 6;
const LOCKED: usize = 10;
const ALLOWED: usize = 11;

static SLIDE: AtomicUsize = AtomicUsize::new(0);
static UPDATE_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static FRAME_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static SPEED: AtomicU32 = AtomicU32::new(1);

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

/// The game waits for a human's turn: the test with which it decides to ask for the next player.
unsafe fn human_awaited() -> bool {
    let interface: usize = read(image(INTERFACE));
    if interface == 0 {
        return true;
    }
    let test: unsafe extern "C-unwind" fn(usize) -> u32 = std::mem::transmute(read::<usize>(read::<usize>(interface) + 0x1b0));
    test(interface) & 0xff != 0
}

unsafe extern "C-unwind" fn update(this: usize, seconds: f32) {
    let original: unsafe extern "C-unwind" fn(usize, f32) = std::mem::transmute(UPDATE_ORIGINAL.load(Relaxed));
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

unsafe extern "C-unwind" fn frame(this: usize, times: usize) -> usize {
    let original: unsafe extern "C-unwind" fn(usize, usize) -> usize = std::mem::transmute(FRAME_ORIGINAL.load(Relaxed));
    if !core_idle() || events().0 == 0 || human_awaited() {
        return original(this, times);
    }
    let factor = (this + TIME_FACTOR) as *mut f32;
    let normal = *factor;
    let fast = normal * SPEED.load(Relaxed) as f32;
    *factor = fast;
    let result = original(this, times);
    // Unless the game set another one meanwhile.
    if *factor == fast {
        *factor = normal;
    }
    result
}

fn value<'a>(cfg: &'a str, key: &str) -> Option<&'a str> {
    cfg.lines().filter_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=')).last().map(str::trim)
}

fn speed(cfg: &str) -> u32 {
    value(cfg, "event_speed").and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 32)
}

pub unsafe fn install(slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    let (quick, speed) = (value(&cfg, "quick_updates") != Some("off"), speed(&cfg));
    if !cfg!(target_arch = "aarch64") {
        return Err("not installed (only for Apple silicon)".into());
    }
    SLIDE.store(slide as usize, Relaxed);
    SPEED.store(speed, Relaxed);
    for (name, (address, size, print)) in [("update", UPDATE), ("frame", FRAME)] {
        if fnv(std::slice::from_raw_parts(image(address) as *const u8, size)) != print {
            return Err(format!("not installed, unknown version of the game ({name})"));
        }
    }
    if quick {
        patch::hook_with_trampoline_publie(image(UPDATE.0), 16, update as *const () as usize, &UPDATE_ORIGINAL)?;
    }
    if speed > 1 {
        patch::hook_with_trampoline_publie(image(FRAME.0), 16, frame as *const () as usize, &FRAME_ORIGINAL)?;
    }
    log(&format!("turn waits: quick_updates={}, event_speed={speed}", if quick { "on" } else { "off" }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings() {
        assert_eq!(speed(""), 1);
        assert_eq!(speed("event_speed=8\n"), 8);
        assert_eq!(speed("event_speed=0\n"), 1);
        assert_eq!(speed("event_speed=999\n"), 32);
        assert_eq!(speed("event_speed=fast\n"), 1);
        assert_eq!(value("quick_updates=on\n quick_updates = off\nquick_updates=off", "quick_updates"), Some("off"));
    }
}
