//! Moves and fights that hold up a turn played faster under macOS (`event_speed=1..1000`, 1 by default: unchanged).
//!
//! A unit that moves or fights in sight holds its event (a counter in `event + 0x44`) until its animation ends, and with
//! it all events that depend on it. Meanwhile Game Core stands still: it gets the next player only once all events are
//! played. With `event_speed=N`, moves and fights run N times faster in the frames (`0x1011e3db4`) that only wait for
//! that: Game Core idle, an event held, and the local player's turn not active (it has ended, or not begun).
//! `event_speed_moves=N` and `event_speed_fights=N` set one of the two apart.
//!
//! `event_limit=350` (ms, 0 by default: off) keeps the normal speed at first: only what holds a player's end of turn for
//! more than half of this runs faster, 8 times or as set above, so that it ends within the limit in almost all turns. The
//! time counts anew after each time Game Core has computed with nothing held: a unit's moves of one turn come one after the
//! other, so that a limit for a single move would not do.
//!
//! **Only these two get more time**, where the frame hands it on. Scenery, water, icons, leaders, interface and sound keep
//! the game's own time:
//! - moves: `0x101471394` (path, seconds) moves a unit, or one of its figures, along its path. The seconds only go into
//!   the way covered, which is limited to the whole path. The end of the path ends the move.
//! - fights: `0x1014532e0` (view) updates each fight and projectile. They read the seconds from `view + 0x18`, which is
//!   larger during this call only. The game limits the step of a fight to 0.2 s, and itself multiplies it by 15 with quick
//!   combat and in the strategic view.
//!
//! Whether the turn is active is asked of Game Core's own state, not of the interface's copy, which may be older. The
//! difference counts for the player's queued moves at the end of the turn: Game Core first ends the turn, then moves the
//! units. If one of them has movement left afterwards, it gives the turn back; un-readying does too. The turn is then
//! active again, and nothing is sped up.
//!
//! The game's own factor of the visuals' time (application + `0x67cc`) is only read: `wmd_accel` changes it during a
//! strike, and then nothing is added.
//!
//! What Game Core computes, and in which order, stays the same. Measurement and limits: startup_proxy/README.md,
//! "Faster animations between the player's turns" (still describes the version that sped up the whole frame).
//!
//! Only arm64: the addresses are not known for x86_64. The functions are checked whole (FNV-1a) at the start.

#[path = "macos_event_speed_diag.rs"]
mod diag;
#[path = "macos_slow_log.rs"]
pub mod slow_log;

use super::journal::log;
use super::options::lire;
use super::patch;
use super::salon_texte::actif_off;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

/// The whole frame (application, times).
const FRAME: (usize, usize, u64) = (0x1_011e_3db4, 0x2a0, 0x79d5_f7b8_d004_107a);
/// A step along a path (path, figure, three results, seconds): true at its end.
const MOVE: (usize, usize, u64) = (0x1_0147_1394, 0x3f4, 0xa688_4169_515b_d4e3);
/// The step of all fights and projectiles (view, heap).
const FIGHTS: (usize, usize, u64) = (0x1_0145_32e0, 0x140, 0xe5e8_5c65_98f2_d011);
/// Game Core's manager, and in it: asked already, Game Core has just finished.
const MANAGER: usize = 0x1_0e42_9150;
const ASKED: usize = 0x6;
const FINISHED: usize = 0xa;
const ALLOWED: usize = 0xb;
/// In the view: its clock (f64) and the seconds since the last frame (f32).
const VIEW_CLOCK: usize = 0x10;
const VIEW_SECONDS: usize = 0x18;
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
const MAX_SPEED: u32 = 1000;

static SLIDE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_MOVE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_FIGHTS: AtomicUsize = AtomicUsize::new(0);
/// The settings.
static MOVES: AtomicU32 = AtomicU32::new(1);
static FIGHTS_SPEED: AtomicU32 = AtomicU32::new(1);
/// This frame only waits for the visuals: the settings hold.
static NOW: AtomicBool = AtomicBool::new(false);
/// `event_limit`, and since when this player's events hold the game.
static LIMIT_MS: AtomicU32 = AtomicU32::new(0);
static HELD_SINCE: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
/// The factor that `event_limit` uses if no other is set.
const LIMIT_SPEED: u32 = 8;
/// `event_diag=on`.
static DIAG: AtomicBool = AtomicBool::new(false);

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
    read::<u32>(half(true) + 0x10) != 0
}

/// A half of the queue: the main thread's (events in play), or Game Core's (not begun yet). Data +0, bytes +0x10.
unsafe fn half(ours: bool) -> usize {
    let queue = image(EVENTS);
    let queue = queue + 0x20 + 0x90 * read::<u32>(queue + 4) as usize;
    queue + 0x18 * ((read::<u32>(queue + 0x30) & 1) ^ ours as u32) as usize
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
    with_game_of(context, |game| {
        let local_player: unsafe extern "C-unwind" fn(usize) -> i32 = std::mem::transmute(entry(game, LOCAL_PLAYER));
        let player: unsafe extern "C-unwind" fn(usize, i32) -> usize = std::mem::transmute(entry(game, PLAYER));
        let player = player(game, local_player(game));
        let mut active = true;
        if player != 0 {
            let turn_active: unsafe extern "C-unwind" fn(usize) -> u32 = std::mem::transmute(entry(player, TURN_ACTIVE));
            active = turn_active(player) & 0xff != 0;
            release(player);
        }
        active
    })
    .unwrap_or(true)
}

/// `f` on Game Core's own state, None without a game. Only while Game Core is idle.
unsafe fn with_game_of<T>(context: usize, f: impl FnOnce(usize) -> T) -> Option<T> {
    let live_game: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(entry(context, LIVE_GAME));
    let game = live_game(context);
    if game == 0 {
        return None;
    }
    let r = f(game);
    release(game);
    Some(r)
}

unsafe fn with_live_game<T>(f: impl FnOnce(usize) -> T) -> Option<T> {
    let (game, context): (usize, usize) = (read(image(GAME)), read(image(CONTEXT)));
    if game == 0 || context == 0 { None } else { with_game_of(context, f) }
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

/// Whether the events have held the game for more than half of the limit. `since`: when they began to, renewed here.
fn over_limit(since: &mut Option<Instant>, now: Instant, (idle, held): (bool, bool), waits: bool, limit: u32) -> bool {
    if !idle && !held {
        *since = None;
    }
    if limit == 0 {
        return waits;
    }
    waits && now.duration_since(*since.get_or_insert(now)).as_secs_f64() * 2e3 >= limit as f64
}

fn faster_now(idle: bool, held: bool, waits: bool) -> bool {
    HELD_SINCE.lock().is_ok_and(|mut since| over_limit(&mut since, Instant::now(), (idle, held), waits, LIMIT_MS.load(Relaxed)))
}

unsafe extern "C-unwind" fn frame(this: usize, times: usize) -> usize {
    let original: unsafe extern "C-unwind" fn(usize, usize) -> usize = std::mem::transmute(ORIGINAL.load(Relaxed));
    if slow_log::on() {
        slow_log::record(core_idle(), diag::work());
    }
    if DIAG.load(Relaxed) {
        return frame_with_diag(this, times, original);
    }
    // Only at the game's normal factor: a strike sped up by `wmd_accel` stays as it is.
    let (idle, held) = (core_idle(), event_held());
    let waits = read::<f32>(this + TIME_FACTOR) == 1.0 && only_visuals_awaited(|| idle, || held, || own_turn());
    NOW.store(faster_now(idle, held, waits), Relaxed);
    let since = slow_log::on().then(Instant::now);
    let result = original(this, times);
    NOW.store(false, Relaxed);
    since.into_iter().for_each(diag::worked);
    result
}

/// `frame`, with a record of what it waits for.
unsafe fn frame_with_diag(this: usize, times: usize, original: unsafe extern "C-unwind" fn(usize, usize) -> usize) -> usize {
    let (idle, held) = (core_idle(), event_held());
    let own = (idle && held).then(|| own_turn());
    let fast = faster_now(idle, held, own == Some(false) && read::<f32>(this + TIME_FACTOR) == 1.0);
    let queue = diag::queue(half(true));
    diag::lives(&queue.held);
    diag::record(diag::Frame { wait: diag::wait(idle, held), own, queue, sped: fast });
    NOW.store(fast, Relaxed);
    let since = Instant::now();
    let result = original(this, times);
    diag::worked(since);
    NOW.store(false, Relaxed);
    result
}

fn factor(setting: &AtomicU32) -> f32 {
    if NOW.load(Relaxed) { setting.load(Relaxed) as f32 } else { 1.0 }
}

unsafe extern "C-unwind" fn step_of_move(path: usize, figure: u32, place: usize, facing: usize, unused: usize, turn: usize, seconds: f32) -> u32 {
    let original: unsafe extern "C-unwind" fn(usize, u32, usize, usize, usize, usize, f32) -> u32 = std::mem::transmute(ORIGINAL_MOVE.load(Relaxed));
    let faster = seconds * factor(&MOVES);
    if DIAG.load(Relaxed) {
        diag::moved(faster);
    }
    original(path, figure, place, facing, unused, turn, faster)
}

unsafe extern "C-unwind" fn step_of_fights(view: usize, heap: usize) {
    let original: unsafe extern "C-unwind" fn(usize, usize) = std::mem::transmute(ORIGINAL_FIGHTS.load(Relaxed));
    if DIAG.load(Relaxed) {
        diag::view_clock(read(view + VIEW_CLOCK));
    }
    let factor = factor(&FIGHTS_SPEED);
    if factor == 1.0 {
        return original(view, heap);
    }
    let seconds = (view + VIEW_SECONDS) as *mut f32;
    let normal = seconds.read_volatile();
    seconds.write_volatile(normal * factor);
    original(view, heap);
    seconds.write_volatile(normal);
}

fn diag_on(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("event_diag=")).last().map(str::trim) == Some("on")
}

/// `event_limit=<ms>`, 0 by default: off.
fn limit(cfg: &str) -> u32 {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("event_limit=")).last().and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// Speed of the moves and of the fights.
fn speeds(cfg: &str) -> (u32, u32) {
    let of = |key: &str| cfg.lines().filter_map(|l| l.trim().strip_prefix(key)).last().map(|v| v.trim().parse().unwrap_or(1).clamp(1, MAX_SPEED));
    let both = of("event_speed=").unwrap_or(if limit(cfg) == 0 { 1 } else { LIMIT_SPEED });
    (of("event_speed_moves=").unwrap_or(both), of("event_speed_fights=").unwrap_or(both))
}

pub unsafe fn install(slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    let (moves, fights) = speeds(&cfg);
    let slow = slow_log::limit(&cfg);
    if (moves, fights) == (1, 1) && slow == 0 && !diag_on(&cfg) {
        return Ok(());
    }
    if !cfg!(target_arch = "aarch64") {
        return Err("not installed (only for Apple silicon)".into());
    }
    SLIDE.store(slide as usize, Relaxed);
    MOVES.store(moves, Relaxed);
    FIGHTS_SPEED.store(fights, Relaxed);
    LIMIT_MS.store(limit(&cfg), Relaxed);
    DIAG.store(diag_on(&cfg), Relaxed);
    slow_log::set_limit(slow);
    for (address, size, print) in [FRAME, MOVE, FIGHTS] {
        if fnv(std::slice::from_raw_parts(image(address) as *const u8, size)) != print {
            return Err("not installed, unknown version of the game".into());
        }
    }
    // Without the frame's hook, the other two change nothing.
    patch::hook_with_trampoline_publie(image(MOVE.0), 16, step_of_move as *const () as usize, &ORIGINAL_MOVE)?;
    patch::hook_with_trampoline_publie(image(FIGHTS.0), 16, step_of_fights as *const () as usize, &ORIGINAL_FIGHTS)?;
    patch::hook_with_trampoline_publie(image(FRAME.0), 16, frame as *const () as usize, &ORIGINAL)?;
    if slow != 0 {
        log(&format!("slow_log: what holds the end of a turn for {slow} ms or more"));
    }
    let after = match limit(&cfg) {
        0 => String::new(),
        ms => format!(", once they hold a turn for {} ms", ms / 2),
    };
    log(&format!("between the player's turns: moves {moves} times faster, fights {fights} times{after}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::cibles;
    use super::*;

    #[test]
    fn setting() {
        for (cfg, expected) in [
            ("", (1, 1)),
            ("event_speed=8\n", (8, 8)),
            ("event_speed=0", (1, 1)),
            ("event_speed=9999", (1000, 1000)),
            ("event_speed=fast", (1, 1)),
            ("event_speed=4\n event_speed= 2", (2, 2)),
            ("event_speed=8\nevent_speed_fights=2", (8, 2)),
            ("event_speed_moves=1000\nevent_speed=3", (1000, 3)),
            ("event_speed_moves=5", (5, 1)),
            ("event_limit=350", (8, 8)),
            ("event_limit=350\nevent_speed=4\nevent_speed_fights=2", (4, 2)),
        ] {
            assert_eq!(speeds(cfg), expected, "{cfg}");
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
    fn faster_only_after_half_of_the_limit() {
        let t = Instant::now();
        let at = |ms| t + std::time::Duration::from_millis(ms);
        let (mut since, held, computes) = (None, (true, true), (false, false));
        assert!(over_limit(&mut since, at(0), held, true, 0), "no limit: at once");
        since = None;
        for (ms, core, waits, fast) in [
            (0, held, true, false), (170, held, true, false), (175, held, true, true),
            (200, (false, true), false, false), // Game Core computes beside a held event: the same player.
            (210, held, true, true), (220, held, false, false), // Not in the own turn.
            (230, computes, false, false), (240, held, true, false), (420, held, true, true),
        ] {
            assert_eq!(over_limit(&mut since, at(ms), core, waits, 350), fast, "{ms}");
        }
    }

    /// More seconds for moves and fights in a frame that only waits, and the view's own seconds are back afterwards.
    #[test]
    fn only_moves_and_fights_get_more_time() {
        use std::sync::Mutex;
        static SEEN: Mutex<Vec<f32>> = Mutex::new(Vec::new());
        unsafe extern "C-unwind" fn a_move(path: usize, figure: u32, place: usize, facing: usize, unused: usize, turn: usize, seconds: f32) -> u32 {
            assert_eq!((path, figure, place, facing, unused, turn), (1, 2, 3, 4, 5, 6));
            SEEN.lock().unwrap().push(seconds);
            1
        }
        unsafe extern "C-unwind" fn the_fights(view: usize, heap: usize) {
            assert_eq!(heap, 7);
            SEEN.lock().unwrap().push(read(view + VIEW_SECONDS));
        }
        ORIGINAL_MOVE.store(a_move as *const () as usize, Relaxed);
        ORIGINAL_FIGHTS.store(the_fights as *const () as usize, Relaxed);
        MOVES.store(8, Relaxed);
        FIGHTS_SPEED.store(2, Relaxed);
        let mut view = [0f64; 4];
        let at = view.as_mut_ptr() as usize;
        unsafe {
            ((at + VIEW_SECONDS) as *mut f32).write(0.25);
            for now in [false, true] {
                NOW.store(now, Relaxed);
                assert_eq!(step_of_move(1, 2, 3, 4, 5, 6, 0.25), 1);
                step_of_fights(at, 7);
                assert_eq!(read::<f32>(at + VIEW_SECONDS), 0.25);
            }
        }
        NOW.store(false, Relaxed);
        assert_eq!(*SEEN.lock().unwrap(), [0.25, 0.25, 2.0, 0.5]);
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
        for (address, size, print) in [FRAME, MOVE, FIGHTS] {
            assert_eq!(fnv(&at(t, address)[..size]), print, "{address:#x}");
        }
        let address = FRAME.0;
        assert_eq!((class(t, 0x1_01b1_a858).as_str(), pointer(t, 0x1_01b1_a858 + 0x30)), ("7Civ6App", address));
        // All callers of a step along a path: the unit, its figures. Both hand on the view's seconds.
        for (call, load) in [(0x1_0147_1230, (0x1_0147_1218, 19)), (0x1_0159_2d44, (0x1_0159_2d28, 8))] {
            assert_eq!(patch::cible_branche(call, word(t, call)), Some(MOVE.0), "{call:#x}");
            assert_eq!(word(t, load.0), 0xbd40_0000 | (VIEW_SECONDS as u32 / 4) << 10 | load.1 << 5, "ldr s0, [x, #0x18]");
        }
        // The one call of the fights, with the view that the units get next.
        assert_eq!(patch::cible_branche(0x1_0139_0504, word(t, 0x1_0139_0504)), Some(FIGHTS.0));
        // A fight reads clock and seconds from the view: ldr d0, [x20, #0x10]; ldr s1, [x20, #0x18].
        assert_eq!((word(t, 0x1_0145_3b58), word(t, 0x1_0145_3bdc)), (0xfd40_0000 | 2 << 10 | 20 << 5, 0xbd40_0000 | 6 << 10 | 20 << 5 | 1));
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
        // What `slow_log` calls: is human, units; unit by number; type. And the function that shows where the talks are.
        let (units, unit) = (0x12c_2880, 0x12c_2e50);
        assert_eq!([units, unit].map(|v| class(t, v)), ["N8GameCore7Exports11PlayerUnitsE", "N8GameCore7Exports4UnitE"]);
        for (table, (at, expected)) in [(player, slow_log::IS_HUMAN), (player, slow_log::UNITS), (units, slow_log::UNIT_BY_NUMBER), (unit, slow_log::UNIT_TYPE)] {
            assert_eq!(pointer(t, table + at), expected);
        }
        assert_eq!(word(t, slow_log::UNIT_TYPE.1), ldr(8, 0, slow_log::UNIT));
        assert_eq!(fnv(&t[slow_log::TALKS_USER.0..][..slow_log::TALKS_USER.1]), slow_log::TALKS_USER.2);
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
