//! Animations that hold up a turn played faster under macOS (`event_speed=1..8`, 1 by default: unchanged).
//!
//! A unit that moves or fights in sight holds its event (a counter in `event + 0x44`) until its animation ends, and with
//! it all events that depend on it. Meanwhile Game Core stands still: it gets the next player only once all events are
//! played. With `event_speed=N`, the frame (`0x1011e3db4`) is told that N times more time has passed, if it only waits
//! for that: Game Core idle, an event held, and the local player's turn not active (it has ended, or not begun).
//!
//! Whether the turn is active is asked of Game Core's own state, not of the interface's copy, which may be older. The
//! difference counts for the player's queued moves at the end of the turn: Game Core first ends the turn, then moves the
//! units. If one of them has movement left afterwards, it gives the turn back; un-readying does too. The turn is then
//! active again, and nothing is sped up.
//!
//! The frame gets a pointer to {seconds since the last one (f64), clock (u64)}. It reads both, writes neither and does
//! not keep the pointer: it is given a copy with other seconds. The game's own factor of that time (application +
//! `0x67cc`) is only read: `wmd_accel` changes it during a strike, and then nothing is added.
//!
//! All that the frame moves by this time runs faster, not only the animation. What Game Core computes, and in which
//! order, stays the same. Measurement and limits: startup_proxy/README.md, "Faster animations between the player's turns".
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
/// The interface's copy of the game, null outside a game: only tested. The game sets it once a game is loaded, and clears
/// it before Game Core's state is destroyed.
const GAME: usize = 0x1_0e42_9100;
/// Game Core's interface (`GameCore::Exports::Context`), null before its first use. Its entry: Game Core's own state, as a
/// new `GameCore::Exports::Game` to release, null if there is none. It holds the game's lock until its release.
const CONTEXT: usize = 0x1_0e42_9158;
const LIVE_GAME: usize = 0x90;
/// Entries of a game: number of the local player, player by number (a new object to release, null for an unknown number).
const LOCAL_PLAYER: usize = 0x128;
const PLAYER: usize = 0x98;
/// Entries of a player (`GameCore::Exports::Player`): release (a game's too), turn active.
const RELEASE: usize = 0x8;
const TURN_ACTIVE: usize = 0x38;
/// In the application: the factor of the visuals' time, 1 in normal play.
const TIME_FACTOR: usize = 0x67cc;
/// More was not measured, and larger steps could skip animations.
const MAX_SPEED: u32 = 8;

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

unsafe fn entry(object: usize, at: usize) -> usize {
    read(read::<usize>(object) + at)
}

/// The local player's turn is active in Game Core's own state, or unknown. Only while Game Core is idle: the main thread
/// alone starts it, inside the frame, so it cannot start meanwhile. The game reads this state the same way, in the same
/// thread: `0x10138fbf8`.
unsafe fn own_turn() -> bool {
    let (game, context): (usize, usize) = (read(image(GAME)), read(image(CONTEXT)));
    if game == 0 || context == 0 {
        return true;
    }
    turn_active_in(context)
}

unsafe fn turn_active_in(context: usize) -> bool {
    let live_game: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(entry(context, LIVE_GAME));
    let game = live_game(context);
    if game == 0 {
        return true;
    }
    let local_player: unsafe extern "C-unwind" fn(usize) -> i32 = std::mem::transmute(entry(game, LOCAL_PLAYER));
    let player: unsafe extern "C-unwind" fn(usize, i32) -> usize = std::mem::transmute(entry(game, PLAYER));
    let player = player(game, local_player(game));
    let mut active = true;
    if player != 0 {
        let turn_active: unsafe extern "C-unwind" fn(usize) -> u32 = std::mem::transmute(entry(player, TURN_ACTIVE));
        active = turn_active(player) & 0xff != 0;
        release(player);
    }
    release(game);
    active
}

unsafe fn release(object: usize) {
    let release: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(entry(object, RELEASE));
    release(object);
}

/// The frame only waits for the visuals. The tests run in this order, each only if the ones before allow a speed-up:
/// the last one calls the game.
fn only_visuals_awaited(core_idle: impl FnOnce() -> bool, event_held: impl FnOnce() -> bool, own_turn: impl FnOnce() -> bool) -> bool {
    core_idle() && event_held() && !own_turn()
}

/// What the frame gets: the time since the last one, and the clock.
#[repr(C)]
struct Times {
    seconds: f64,
    clock: u64,
}

/// `speed` times more seconds, but only at the game's normal factor: a strike sped up by `wmd_accel` stays as it is.
fn faster(times: &Times, factor: f32, speed: u32) -> Times {
    let seconds = if factor == 1.0 { times.seconds * speed as f64 } else { times.seconds };
    Times { seconds, clock: times.clock }
}

unsafe extern "C-unwind" fn frame(this: usize, times: *const Times) -> usize {
    let original: unsafe extern "C-unwind" fn(usize, *const Times) -> usize = std::mem::transmute(ORIGINAL.load(Relaxed));
    if !only_visuals_awaited(|| core_idle(), || event_held(), || own_turn()) {
        return original(this, times);
    }
    let times = faster(&*times, read(this + TIME_FACTOR), SPEED.load(Relaxed));
    original(this, &times)
}

fn speed(cfg: &str) -> u32 {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("event_speed=")).last().and_then(|v| v.trim().parse().ok()).unwrap_or(1).clamp(1, MAX_SPEED)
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
    use super::super::cibles;
    use super::*;

    #[test]
    fn setting() {
        for (cfg, expected) in [("", 1), ("event_speed=8\n", 8), ("event_speed=0", 1), ("event_speed=9", 8), ("event_speed=999", 8), ("event_speed=fast", 1), ("event_speed=4\n event_speed= 2", 2)] {
            assert_eq!(speed(cfg), expected, "{cfg}");
        }
    }

    #[test]
    fn only_while_nothing_but_visuals_is_awaited() {
        for n in 0..8 {
            let (idle, held, own) = (n & 1 != 0, n & 2 != 0, n & 4 != 0);
            assert_eq!(only_visuals_awaited(|| idle, || held, || own), idle && held && !own, "{idle} {held} {own}");
        }
        // The game's own test is not called for nothing.
        assert!(!only_visuals_awaited(|| false, || unreachable!(), || unreachable!()));
        assert!(!only_visuals_awaited(|| true, || false, || unreachable!()));
    }

    /// A context, a game and a player that only have the entries used, and count what is held.
    #[test]
    fn asks_the_live_state_and_releases_all() {
        use std::sync::atomic::{AtomicI32, AtomicUsize};
        static HELD: AtomicI32 = AtomicI32::new(0);
        static GAME_: AtomicUsize = AtomicUsize::new(0);
        static PLAYER_: AtomicUsize = AtomicUsize::new(0);
        static ACTIVE: AtomicU32 = AtomicU32::new(0);
        fn held(object: usize) -> usize {
            HELD.fetch_add((object != 0) as i32, Relaxed);
            object
        }
        unsafe extern "C-unwind" fn live(_: usize) -> usize {
            held(GAME_.load(Relaxed))
        }
        unsafe extern "C-unwind" fn local(_: usize) -> i32 {
            3
        }
        unsafe extern "C-unwind" fn player(_: usize, number: i32) -> usize {
            assert_eq!(number, 3);
            held(PLAYER_.load(Relaxed))
        }
        // Only the lowest byte counts.
        unsafe extern "C-unwind" fn active(_: usize) -> u32 {
            0x100 | ACTIVE.load(Relaxed)
        }
        unsafe extern "C-unwind" fn free(_: usize) {
            HELD.fetch_sub(1, Relaxed);
        }
        let mut table = [0usize; 0x130 / 8];
        table[LIVE_GAME / 8] = live as *const () as usize;
        table[LOCAL_PLAYER / 8] = local as *const () as usize;
        table[PLAYER / 8] = player as *const () as usize;
        table[TURN_ACTIVE / 8] = active as *const () as usize;
        table[RELEASE / 8] = free as *const () as usize;
        let object = [table.as_ptr() as usize];
        let object = object.as_ptr() as usize;
        for (game, player, active, expected) in [(0, 0, 0, true), (object, 0, 0, true), (object, object, 1, true), (object, object, 0, false)] {
            GAME_.store(game, Relaxed);
            PLAYER_.store(player, Relaxed);
            ACTIVE.store(active, Relaxed);
            assert_eq!(unsafe { turn_active_in(object) }, expected, "{game:#x} {player:#x} {active}");
            assert_eq!(HELD.load(Relaxed), 0, "all released");
        }
    }

    #[test]
    fn only_the_normal_factor_is_sped_up() {
        for (factor, seconds) in [(1.0, 0.125), (20.0, 0.015625), (0.0, 0.015625)] {
            let t = faster(&Times { seconds: 0.015625, clock: 42 }, factor, 8);
            assert_eq!((t.seconds, t.clock), (seconds, 42), "factor {factor}");
        }
    }

    /// arm64 slice of a file of the installed game.
    fn slice(b: &[u8]) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        (0..be(4)).map(|i| 8 + 20 * i).find(|&e| be(e) == 0x0100_000c).map(|e| &b[be(e + 8)..be(e + 8) + be(e + 12)]).unwrap()
    }

    /// The bytes from an address on, by the segments.
    fn at(t: &[u8], a: usize) -> &[u8] {
        let u32_ = |o: usize| u32::from_le_bytes(t[o..o + 4].try_into().unwrap()) as usize;
        let u64_ = |o: usize| u64::from_le_bytes(t[o..o + 8].try_into().unwrap()) as usize;
        let mut o = 32;
        for _ in 0..u32_(16) {
            if u32_(o) == 0x19 {
                let (vm, fo, fs) = (u64_(o + 24), u64_(o + 40), u64_(o + 48));
                if (vm..vm + fs).contains(&a) {
                    return &t[fo + a - vm..fo + fs];
                }
            }
            o += u32_(o + 4);
        }
        panic!("{a:#x} outside the segments");
    }

    fn word(t: &[u8], a: usize) -> u32 {
        u32::from_le_bytes(at(t, a)[..4].try_into().unwrap())
    }

    /// A pointer, without the mark that Apple puts in the highest bit of a type's name.
    fn pointer(t: &[u8], a: usize) -> usize {
        u64::from_le_bytes(at(t, a)[..8].try_into().unwrap()) as usize & (usize::MAX >> 1)
    }

    /// Name of the class that a vtable belongs to.
    fn class(t: &[u8], vtable: usize) -> String {
        let name = at(t, pointer(t, pointer(t, vtable - 8) + 8));
        String::from_utf8_lossy(&name[..name.iter().position(|&b| b == 0).unwrap()]).into_owned()
    }

    /// `ldr xt, [xn, #offset]`
    fn ldr(xt: u32, xn: u32, offset: usize) -> u32 {
        0xf940_0000 | (offset as u32 / 8) << 10 | xn << 5 | xt
    }

    /// Page of an `adrp` plus the offset of the instruction after it (`scale`: 1 for `add`, 8 for `ldr`).
    fn page(t: &[u8], a: usize, scale: usize) -> usize {
        let (adrp, next) = (word(t, a), word(t, a + 4));
        assert_eq!(adrp & 0x9f00_0000, 0x9000_0000, "adrp at {a:#x}");
        let pages = ((adrp >> 5 & 0x7_ffff) << 2 | adrp >> 29 & 3) as usize;
        (a & !0xfff) + (pages << 12) + (next >> 10 & 0xfff) as usize * scale
    }

    #[test]
    fn installed_exe() {
        let Some(exe) = cibles::binaire("Civ6_Exe_Child") else { return };
        let t = slice(&exe);
        let (address, size, print) = FRAME;
        assert_eq!(fnv(&at(t, address)[..size]), print);
        assert_eq!((class(t, 0x1_01b1_a858).as_str(), pointer(t, 0x1_01b1_a858 + 0x30)), ("7Civ6App", address));
        // The frame keeps `times` in x20 and reads the seconds once, the clock twice.
        assert_eq!(word(t, 0x1_011e_3dd4), 0xaa01_03f4, "mov x20, x1");
        assert_eq!(word(t, 0x1_011e_3e38), 0xfd40_0280, "ldr d0, [x20]");
        assert_eq!((word(t, 0x1_011e_3e74), word(t, 0x1_011e_3f04)), (ldr(8, 20, 8), ldr(9, 20, 8)));
        // The factor: ldr s1, [x21, #…], x21 = application + 0x2c40.
        assert_eq!(word(t, 0x1_011e_3e40), 0xbd40_0000 | ((TIME_FACTOR - 0x2c40) as u32 / 4) << 10 | 21 << 5 | 1);
        // The game's own functions for the local player and a player by number: the same object, the same entries.
        let (local, player) = (0x1_0137_8a7c, 0x1_0137_8af8);
        assert_eq!((page(t, local, 8), page(t, player + 0x14, 8)), (GAME, GAME));
        assert_eq!((word(t, local + 0x10), word(t, player + 0x24)), (ldr(1, 8, LOCAL_PLAYER), ldr(8, 8, PLAYER)));
        // Where the game asks whether a player's turn is active, and releases the player.
        assert_eq!((word(t, 0x1_0136_15c0), word(t, 0x1_0136_1854)), (ldr(8, 8, TURN_ACTIVE), ldr(8, 8, RELEASE)));
        // Game Core's interface, kept at CONTEXT, and the main thread's update asking it for the live state.
        assert_eq!(page(t, 0x1_0138_131c, 8), CONTEXT);
        assert_eq!(patch::cible_branche(0x1_0138_f9c0, word(t, 0x1_0138_f9c0)), Some(0x1_0138_130c));
        assert_eq!((word(t, 0x1_0138_fbfc), word(t, 0x1_0138_fc00), word(t, 0x1_0138_fc04)), (ldr(8, 0, 0), ldr(8, 8, LIVE_GAME), 0xd63f_0100), "blr x8");
        // The one start of Game Core (`0x10137fa74`) is reached from inside the frame: this is called after our test.
        assert_eq!(patch::cible_branche(0x1_011e_3f40, word(t, 0x1_011e_3f40)), Some(0x1_011e_42dc));
        assert_eq!(patch::cible_branche(0x1_011e_4cd8, word(t, 0x1_011e_4cd8)), Some(0x1_0137_fa74));
    }

    #[test]
    fn installed_game_core() {
        let Some(gc) = cibles::binaire("GameCore_XP2.dll") else { return };
        let t = slice(&gc);
        let (context, game, player) = (0x12b_fb60, 0x12c_06a8, 0x12c_1d88);
        let names = [context, game, player].map(|v| class(t, v));
        assert_eq!(names, ["N8GameCore7Exports7ContextE", "N8GameCore7Exports4GameE", "N8GameCore7Exports6PlayerE"]);
        // The live state: a new `Game` with the state in +8; null without a state.
        assert_eq!(pointer(t, context + LIVE_GAME), 0x52_230c);
        assert_eq!((word(t, 0x52_231c), word(t, 0x52_2320) & 0xff00_001f), (ldr(19, 8, 0x28), 0xb400_0013), "cbz x19");
        assert_eq!(patch::cible_branche(0x52_2340, word(t, 0x52_2340)), Some(0x52_e618));
        // Its local player and its player by number: `ldr x, [x0, #8]` first, the live side; a new live `Player`.
        assert_eq!(word(t, pointer(t, game + LOCAL_PLAYER) + 4), ldr(0, 0, 8));
        let by_number = pointer(t, game + PLAYER);
        assert_eq!((word(t, by_number + 0x14), word(t, by_number + 0x24)), (ldr(8, 0, 8), ldr(21, 8, 0x248)));
        assert_eq!(patch::cible_branche(by_number + 0x4c, word(t, by_number + 0x4c)), Some(0x53_e780));
        assert_eq!((page(t, 0x53_e790, 1), word(t, 0x53_e7a0)), (player, 0x5280_0028), "mov w8, #1");
        // Turn active, on the live side: ldr x8, [x0, #8]; add x8, x8, #0x290; ldrb w0, [x8].
        let active = pointer(t, player + TURN_ACTIVE);
        assert_eq!((word(t, active), word(t, active + 8), word(t, active + 12)), (ldr(8, 0, 8), 0x9100_0000 | 0x290 << 10 | 8 << 5 | 8, 0x3940_0100));
        // The byte that ending the turn, giving it back and un-readying set: strb w20, [x19, #0x290].
        assert_eq!(word(t, 0x9f_51c8), 0x3900_0000 | 0x290 << 10 | 19 << 5 | 20);
        for call in [0x9f_5078, 0x9f_56e4, 0x84_bb14] {
            assert_eq!(patch::cible_branche(call, word(t, call)), Some(0x9f_50dc), "{call:#x}");
        }
        // Releases of a game and a player: at the last reference, the lock (host +0x38, taken by the constructor's +0x40).
        assert_eq!((word(t, pointer(t, game + RELEASE) + 0x3c), word(t, pointer(t, player + RELEASE) + 0x3c)), (ldr(8, 8, 0x38), ldr(8, 8, 0x38)));
        assert_eq!(word(t, 0x53_e7c0), ldr(8, 8, 0x40));
    }
}
