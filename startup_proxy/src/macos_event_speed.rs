//! Animations that hold up a turn played faster under macOS (`event_speed=1..32`, 1 by default: unchanged).
//!
//! A unit that moves or fights in sight holds its event (a counter in `event + 0x44`) until its animation ends, and with
//! it all events that depend on it. Meanwhile Game Core stands still: it gets the next player only once all events are
//! played. With `event_speed=N`, the time that the frame (`0x1011e3db4`) gives to the visuals runs N times faster in frames
//! that only wait for that: Game Core idle, an event held, no human's turn to wait for (the game's own test, entry
//! `+0x1b0` of its interface). The game has a factor for this already, 1 in normal play.
//!
//! What Game Core computes, and in which order, stays the same.
//!
//! Only arm64: the addresses are not known for x86_64. The function is checked whole (FNV-1a) at the start.

use super::journal::log;
use super::options::lire;
use super::patch;
use super::salon_texte::actif_off;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

/// The whole frame (application, times).
const FRAME: (usize, usize, u64) = (0x1_011e_3db4, 0x2a0, 0x79d5_f7b8_d004_107a);
/// The queue of messages to Game Core: the number in work is in `+0x40`.
const MESSAGES: usize = 0x1_0f09_b8b0;
/// The queue of its events.
const EVENTS: usize = 0x1_0d41_b740;
/// The game's interface, once used.
const INTERFACE: usize = 0x1_0e42_9158;
/// In the application: the factor of the visuals' time.
const TIME_FACTOR: usize = 0x67cc;

static SLIDE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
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

/// Some events are held: they stay in the main thread's half of the queue.
unsafe fn event_held() -> bool {
    let queue = image(EVENTS);
    let queue = queue + 0x20 + 0x90 * read::<u32>(queue + 4) as usize;
    let ours = (!read::<u32>(queue + 0x30) & 1) as usize;
    read::<u32>(queue + 0x18 * ours + 0x10) != 0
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

unsafe extern "C-unwind" fn frame(this: usize, times: usize) -> usize {
    let original: unsafe extern "C-unwind" fn(usize, usize) -> usize = std::mem::transmute(ORIGINAL.load(Relaxed));
    if !core_idle() || !event_held() || human_awaited() {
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

fn speed(cfg: &str) -> u32 {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("event_speed=")).last().and_then(|v| v.trim().parse().ok()).unwrap_or(1).clamp(1, 32)
}

pub unsafe fn install(slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    let speed = speed(&cfg);
    if speed == 1 {
        return Ok(());
    }
    if !cfg!(target_arch = "aarch64") {
        return Err("not installed (only for Apple silicon)".into());
    }
    SLIDE.store(slide as usize, Relaxed);
    SPEED.store(speed, Relaxed);
    let (address, size, print) = FRAME;
    if fnv(std::slice::from_raw_parts(image(address) as *const u8, size)) != print {
        return Err("not installed, unknown version of the game".into());
    }
    patch::hook_with_trampoline_publie(image(address), 16, frame as *const () as usize, &ORIGINAL)?;
    log(&format!("animations that hold up a turn: {speed} times faster"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting() {
        for (cfg, expected) in [("", 1), ("event_speed=8\n", 8), ("event_speed=0", 1), ("event_speed=999", 32), ("event_speed=fast", 1), ("event_speed=4\n event_speed= 2", 2)] {
            assert_eq!(speed(cfg), expected, "{cfg}");
        }
    }
}
