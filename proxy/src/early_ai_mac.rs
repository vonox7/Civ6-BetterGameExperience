//! Testbed only, macOS arm64: the AIs take their turn while the human still plays (`early_ai=on`, off by default), and
//! a log of the turns to measure it (`turn_log=on`, off by default). Both off: nothing is checked or patched.
//!
//! **The hook.** `Game::Processor::Update` (`0x642e9c`) activates the next player (`0x641d28`) only when no player is
//! active: `0x6430f0 bl 0x9f6504` (number of active players), `cbnz`. This one call goes to `active_players`, which
//! answers 0 while a human in single player only has its turn open and another player still waits for its turn
//! (`decide`). Then the game's own code activates that player. Everywhere else the count stays the true one: the other
//! calls of `0x9f6504` are untouched, so the turn does not end before the human's. The game leaves
//! the pass after such an activation as after any other (`0x643118`, `0x643564`): one AI per pass.
//!
//! `coalesce_mac` checks the fingerprint of the whole of `Update` and then detours its first 16 bytes. This module comes
//! after it, and checks those 16 bytes (the game's or a detour) and the rest apart.
//!
//! Addresses of GameCore_XP2 (Civ6 Aspyr 1.4.6), relative to the image. State of the turns, one byte per player:
//! `0x1394150` start of turn still to do, `0x13941d0` still to be activated this turn, `0x1394250` has ended its turn,
//! `0x1394290` to be ended. Player: id `+0xe0`, alive `+0x260`, active `+0x290`.

#![cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]

use super::journal;
#[cfg(any(target_arch = "aarch64", test))]
use super::patch;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

pub(super) struct Function {
    pub(super) name: &'static str,
    pub(super) at: usize,
    pub(super) size: usize,
    fingerprint: u64,
}

pub(super) const fn f(name: &'static str, at: usize, size: usize, fingerprint: u64) -> Function {
    Function { name, at, size, fingerprint }
}

/// Without its first 16 bytes, which `coalesce_mac` may have detoured.
pub(super) const UPDATE: Function = f("Update", 0x642e9c + PROLOGUE, 0x914 - PROLOGUE, 0x4182_5e35_cd69_d5d9);
const UPDATE_START: Function = f("start of Update", 0x642e9c, PROLOGUE, 0xc5f6_4bf8_9289_3f8b);
pub(super) const COUNT: Function = f("number of active players", 0x9f6504, 0xc, 0x0075_a566_2a2b_2624);
pub(super) const ELIGIBLE: Function = f("may be activated", 0x9f5f34, 0x50, 0xcd7f_42d4_7e2b_8709);
const PENDING_LEFT: Function = f("a player still waits", 0x9f6754, 0x6c, 0xe36b_10d9_9c80_a0e3);
pub(super) const IS_HUMAN: Function = f("is human", 0x9bed74, 0x28, 0x9c90_d851_28b5_9cbf);
const NOT_SINGLE: Function = f("not single player", 0x382f7c, 0x78, 0x61b6_6851_59f4_5dfd);
pub(super) const PLAYERS: Function = f("player manager", 0x9ebaa8, 0xc, 0xa17b_1a8a_f825_0832);
const PROCESS: Function = f("process a player", 0x9f6578, 0x1dc, 0x3d50_9baa_d3a3_c23b);
const START_WORK: Function = f("start of a player's turn", 0xa5a1d8, 0x50c, 0xaa47_e4bc_5ad7_3745);
const SET_ACTIVE: Function = f("set active", 0x9f50dc, 0x3f0, 0x1c47_eede_7845_81bc);
const END_RECEIVED: Function = f("turn complete", 0x9f5ab0, 0x84, 0x45d1_9165_7624_a08a);
/// Read only, not called: what `active_players` relies on.
pub(super) const ACTIVATE_NEXT: Function = f("activate the next player", 0x641d28, 0x158, 0xd3ed_c40c_44fe_3254);
pub(super) const SIMULTANEOUS: Function = f("plays simultaneously", 0x9bf1e4, 0x6c, 0x74f7_eb40_f9e2_432d);
const TO_PROCESS: Function = f("players to process", 0x641e80, 0x234, 0x7b43_33b2_5b5e_6c48);
const FINISHED: Function = f("finished players", 0x6421b4, 0x14c, 0x60a1_f443_eb84_2339);
const SEGMENT_NOW: Function = f("segment", 0x8ae5c0, 0xc, 0xe23b_5d2a_aff0_6b60);

const USED: [&Function; 16] = [
    &UPDATE, &COUNT, &ELIGIBLE, &PENDING_LEFT, &IS_HUMAN, &NOT_SINGLE, &PLAYERS, &PROCESS, &START_WORK, &SET_ACTIVE,
    &END_RECEIVED, &ACTIVATE_NEXT, &SIMULTANEOUS, &TO_PROCESS, &FINISHED, &SEGMENT_NOW,
];

const PROLOGUE: usize = 16;
/// `bl 0x9f6504` in `Update`, before the activation of the next player.
const SITE: usize = 0x6430f0;
pub(super) const START_TO_DO: usize = 0x1394150;
const PENDING: usize = 0x13941d0;
pub(super) const ENDED: usize = 0x1394250;
pub(super) const TO_END: usize = 0x1394290;
const SEGMENT: usize = 0x138e460;
pub(super) const ORDER: usize = 0x13935e4;
/// A new turn is due if the first two are set, or the third.
pub(super) const NEW_TURN: usize = 0x13936e4;
const GAME: usize = 0x1390218;
const CONFIGURATION: usize = 0x1390240;
const GAME_TURN: usize = 0xc8;

static BASE: AtomicUsize = AtomicUsize::new(0);
static T_PROCESS: AtomicUsize = AtomicUsize::new(0);
static T_START_WORK: AtomicUsize = AtomicUsize::new(0);
static T_SET_ACTIVE: AtomicUsize = AtomicUsize::new(0);
static T_END_RECEIVED: AtomicUsize = AtomicUsize::new(0);
static LOGGING: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    early: bool,
    log: bool,
}

/// `early_ai=on|off` and `turn_log=on|off` (last occurrence each), off by default.
pub fn settings(cfg: &str) -> Settings {
    let on = |key: &str| cfg.lines().filter_map(|l| l.trim().strip_prefix(key)).last().is_some_and(|v| v.trim() == "on");
    Settings { early: on("early_ai="), log: on("turn_log=") }
}

/// The state of the turns, players as bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Turns {
    single_player: bool,
    count: u32,
    segment: i32,
    new_turn: bool,
    alive: u64,
    active: u64,
    humans: u64,
    start_to_do: u64,
    ended: u64,
    pending_left: bool,
    /// The one that the game would activate.
    next: Option<u32>,
}

/// Whether the next player may start now, during the turn of the only active one.
fn decide(t: &Turns) -> Option<u32> {
    let own = t.active;
    let next = t.next?;
    (t.single_player
        && t.count == 1
        && own.count_ones() == 1
        && own & t.humans & t.alive == own
        && own & (t.start_to_do | t.ended) == 0
        && t.pending_left
        && t.segment == 0
        && !t.new_turn
        && next < 64
        && (1 << next) & (t.humans | t.active) == 0
        && (1 << next) & t.alive != 0)
        .then_some(next)
}

pub(super) unsafe fn read<T: Copy>(at: usize) -> T {
    *(at as *const T)
}

pub(super) unsafe fn call(base: usize, function: &Function, a: usize) -> usize {
    let f: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(base + function.at);
    f(a)
}

/// `call`, for a function that answers a bool in `w0`.
pub(super) unsafe fn ask(base: usize, function: &Function, a: usize) -> bool {
    call(base, function, a) & 0xff != 0
}

pub(super) unsafe fn flags(at: usize) -> u64 {
    (0..64).filter(|&i| read::<u8>(at + i) != 0).fold(0, |m, i| m | 1 << i)
}

/// The players by id, as in the game's own passes: the list at `+0x50..+0x58` of the manager.
pub(super) unsafe fn players(base: usize) -> Option<[usize; 64]> {
    let manager = call(base, &PLAYERS, 0);
    if manager == 0 {
        return None;
    }
    let (from, to): (usize, usize) = (read(manager + 0x50), read(manager + 0x58));
    if from == 0 || to < from || (to - from) % 8 != 0 || to - from > 8 * 64 {
        return None;
    }
    let mut found = [0; 64];
    for at in (from..to).step_by(8) {
        let player: usize = read(at);
        if player == 0 {
            return None;
        }
        // Another id, or the same twice: not what this module knows.
        let slot = found.get_mut(usize::try_from(read::<i32>(player + 0xe0)).ok()?)?;
        if *slot != 0 {
            return None;
        }
        *slot = player;
    }
    Some(found)
}

pub(super) unsafe fn players_with(players: &[usize; 64], test: impl Fn(usize) -> bool) -> u64 {
    (0..64).filter(|&i| players[i] != 0 && test(players[i])).fold(0, |m, i| m | 1 << i)
}

/// None if something is not as expected.
unsafe fn turns(base: usize, count: u32) -> Option<Turns> {
    let configuration: usize = read(base + CONFIGURATION);
    if configuration == 0 || read::<usize>(configuration + 0x88) == 0 || read::<usize>(base + GAME) == 0 {
        return None;
    }
    let players = players(base)?;
    // The first one in the game's order that it would activate (`0x641dec`).
    let mut next = None;
    for i in 0..64 {
        let id: u32 = read(base + ORDER + 4 * i);
        let player = *players.get(id as usize)?;
        if player != 0 && ask(base, &ELIGIBLE, player) {
            next = Some(id);
            break;
        }
    }
    let new_turn: [u8; 3] = read(base + NEW_TURN);
    Some(Turns {
        single_player: !ask(base, &NOT_SINGLE, configuration),
        count,
        segment: read(base + SEGMENT),
        new_turn: new_turn[0] != 0 && new_turn[1] != 0 || new_turn[2] != 0,
        alive: players_with(&players, |p| read::<u8>(p + 0x260) != 0),
        active: players_with(&players, |p| read::<u8>(p + 0x290) != 0),
        humans: players_with(&players, |p| ask(base, &IS_HUMAN, p)),
        start_to_do: flags(base + START_TO_DO),
        ended: flags(base + ENDED) | flags(base + TO_END),
        pending_left: ask(base, &PENDING_LEFT, 0),
        next,
    })
}

/// In place of the number of active players, at `SITE` only.
unsafe extern "C" fn active_players() -> u32 {
    let base = BASE.load(Ordering::Relaxed);
    let count = call(base, &COUNT, 0) as u32;
    if count != 1 {
        return count;
    }
    let Some(turns) = turns(base, count) else { return count };
    let Some(next) = decide(&turns) else { return count };
    if logging() {
        let own = turns.active;
        line(base, |turn, t| format!("early_ai: turn {turn} t={t:.1} player {next} starts, active {}, {}", list(own), unsafe { waiting(base) }));
    }
    0
}

// The log.

const MOST_LINES: u32 = 6000;

/// Start-of-turn work per player in one turn.
struct Starts {
    turn: i32,
    game: usize,
    count: [u32; 64],
}

struct Log {
    lines: u32,
    starts: Starts,
    end_received: Option<f64>,
}

static LOG: Mutex<Log> =
    Mutex::new(Log { lines: 0, starts: Starts { turn: -1, game: 0, count: [0; 64] }, end_received: None });

impl Starts {
    /// How often this player has now started this turn, and what the last turn was like if this is a new one.
    fn add(&mut self, turn: i32, game: usize, player: usize) -> (u32, Option<Starts>) {
        let last = (self.turn != turn || self.game != game).then(|| std::mem::replace(self, Starts { turn, game, count: [0; 64] }));
        let n = self.count.get_mut(player).map_or(0, |n| {
            *n += 1;
            *n
        });
        (n, last.filter(|l| l.turn >= 0))
    }

    fn summary(&self) -> String {
        let with = |test: fn(u32) -> bool| list((0..64).filter(|&i| test(self.count[i])).fold(0, |m, i| m | 1 << i));
        format!("turn {} start work once: {}, more than once: {}", self.turn, with(|n| n == 1), with(|n| n > 1))
    }
}

pub(super) fn logging() -> bool {
    LOGGING.load(Ordering::Relaxed) != 0
}

fn log_state() -> std::sync::MutexGuard<'static, Log> {
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}

/// Milliseconds since the first call.
fn now() -> f64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

fn list(players: u64) -> String {
    let ids: Vec<String> = (0..64).filter(|i| players >> i & 1 != 0).map(|i| i.to_string()).collect();
    format!("{} [{}]", ids.len(), ids.join(" "))
}

unsafe fn game(base: usize) -> (usize, i32) {
    let game: usize = read(base + GAME);
    (game, if game == 0 { -1 } else { read(game + GAME_TURN) })
}

/// The living players that have not been activated this turn.
unsafe fn waiting(base: usize) -> String {
    let alive = players(base).map(|p| players_with(&p, |p| read::<u8>(p + 0x260) != 0 && read::<u8>(p + 0x290) == 0));
    alive.map_or("pending unknown".into(), |alive| format!("pending {}", list(alive & flags(base + PENDING))))
}

/// `text` gets the turn and the time.
pub(super) unsafe fn line(base: usize, text: impl FnOnce(i32, f64) -> String) {
    let t = now();
    let n = {
        let mut log = log_state();
        log.lines = log.lines.saturating_add(1);
        log.lines
    };
    if n < MOST_LINES {
        journal::log(&text(game(base).1, t));
    } else if n == MOST_LINES {
        journal::log("turn_log: full, no more lines");
    }
}

unsafe fn id(player: usize) -> i32 {
    read(player + 0xe0)
}

unsafe extern "C" fn on_set_active(player: usize, active: usize) -> usize {
    let base = BASE.load(Ordering::Relaxed);
    let change = (read::<u8>(player + 0x290) != 0) != (active & 0xff != 0);
    if change && ask(base, &IS_HUMAN, player) {
        let what = if active & 0xff != 0 { "active" } else { "end of turn processed" };
        line(base, |turn, t| format!("turn_log: turn {turn} t={t:.1} human {} {what}, {}", unsafe { id(player) }, unsafe { waiting(base) }));
    }
    let f: unsafe extern "C" fn(usize, usize) -> usize = std::mem::transmute(T_SET_ACTIVE.load(Ordering::Relaxed));
    f(player, active)
}

unsafe extern "C" fn on_end_received(player: usize, ended: usize, reason: usize) -> usize {
    let base = BASE.load(Ordering::Relaxed);
    if ended & 0xff != 0 && ask(base, &IS_HUMAN, player) {
        log_state().end_received = Some(now());
        line(base, |turn, t| format!("turn_log: turn {turn} t={t:.1} human {} end of turn received, {}", unsafe { id(player) }, unsafe { waiting(base) }));
    }
    let f: unsafe extern "C" fn(usize, usize, usize) -> usize = std::mem::transmute(T_END_RECEIVED.load(Ordering::Relaxed));
    f(player, ended, reason)
}

unsafe extern "C" fn on_start_work(this: usize, first: usize) -> usize {
    if first & 0xff != 0 {
        let base = BASE.load(Ordering::Relaxed);
        let (game, turn) = game(base);
        let player = id(read(this));
        let (n, last) = log_state().starts.add(turn, game, player as usize);
        if let Some(last) = last {
            line(base, |_, _| format!("turn_log: {}", last.summary()));
        }
        if n != 1 {
            line(base, |turn, t| format!("early_ai: TWICE turn {turn} t={t:.1} player {player}, start work {n} times"));
        }
    }
    let f: unsafe extern "C" fn(usize, usize) -> usize = std::mem::transmute(T_START_WORK.load(Ordering::Relaxed));
    f(this, first)
}

/// Blocks without the start of a turn are worth a line only if they are long.
const LONG_MS: f64 = 20.0;

unsafe extern "C" fn on_process(player: usize) -> usize {
    let base = BASE.load(Ordering::Relaxed);
    let active = read::<u8>(player + 0x290) != 0;
    let player_id = id(player);
    let starts = active && (0..64).contains(&player_id) && read::<u8>(base + START_TO_DO + player_id as usize) != 0;
    let from = now();
    let f: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(T_PROCESS.load(Ordering::Relaxed));
    let r = f(player);
    let to = now();
    let ms = to - from;
    if starts && ask(base, &IS_HUMAN, player) {
        let since = log_state().end_received.take().map_or("unknown".into(), |end| format!("{:.1} ms", to - end));
        line(base, |turn, t| format!("turn_log: turn {turn} t={t:.1} human {player_id} can play, start work {ms:.1} ms, WAIT since end of turn {since}, {}", unsafe { waiting(base) }));
    } else if starts || ms >= LONG_MS {
        let kind = if starts { "turn" } else if active { "again" } else { "off turn" };
        line(base, |turn, t| format!("turn_log: turn {turn} t={t:.1} player {player_id} {kind}, block {ms:.1} ms, {}", unsafe { waiting(base) }));
    }
    r
}

// Installation.

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

pub(super) unsafe fn known(base: usize, f: &Function) -> bool {
    fnv(std::slice::from_raw_parts((base + f.at) as *const u8, f.size)) == f.fingerprint
}

/// `ldr x16, #8 ; br x16`: how `patch::jump` begins.
const DETOUR: [u8; 8] = [0x50, 0x00, 0x00, 0x58, 0x00, 0x02, 0x1f, 0xd6];

unsafe fn check(base: usize) -> Result<(), String> {
    for f in USED {
        if !known(base, f) {
            return Err(format!("unknown version of `{}` ({:#x}), nothing installed", f.name, f.at));
        }
    }
    if !known(base, &UPDATE_START) && read::<[u8; 8]>(base + UPDATE_START.at) != DETOUR {
        return Err("unknown start of Update, nothing installed".into());
    }
    Ok(())
}

/// After `coalesce_mac`, which checks all of `Update`.
#[cfg(target_arch = "aarch64")]
pub unsafe fn install(base: usize, cfg: &str) -> Result<String, String> {
    let settings = settings(cfg);
    if !settings.early && !settings.log {
        return Ok("off, nothing installed".into());
    }
    check(base)?;
    // Everything that can fail without a write comes first.
    let call_site = if settings.early {
        let site = base + SITE;
        let page = patch::executable_near(&patch::jump(active_players as *const () as usize), site, 120 << 20)?;
        let branch = u32::from_le_bytes(patch::branche(site, page).ok_or("hook out of reach")?);
        // `b` to `bl`.
        Some((site, (branch | 0x8000_0000).to_le_bytes()))
    } else {
        None
    };
    BASE.store(base, Ordering::Relaxed);
    now();
    if settings.log {
        for (f, hook, trampoline) in [
            (&PROCESS, on_process as *const () as usize, &T_PROCESS),
            (&START_WORK, on_start_work as *const () as usize, &T_START_WORK),
            (&SET_ACTIVE, on_set_active as *const () as usize, &T_SET_ACTIVE),
            (&END_RECEIVED, on_end_received as *const () as usize, &T_END_RECEIVED),
        ] {
            patch::hook_with_trampoline_publie(base + f.at, PROLOGUE, hook, trampoline)?;
        }
        LOGGING.store(1, Ordering::Relaxed);
    }
    if let Some((site, branch)) = call_site {
        patch::write_code(site, &branch)?;
    }
    let state = |on| if on { "on" } else { "off" };
    Ok(format!("early_ai={}, turn_log={}, installed", state(settings.early), state(settings.log)))
}

#[cfg(not(target_arch = "aarch64"))]
pub unsafe fn install(_base: usize, cfg: &str) -> Result<String, String> {
    let settings = settings(cfg);
    Ok(if settings.early || settings.log { "arm64 only, nothing installed" } else { "off, nothing installed" }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_settings_are_off_unless_on() {
        for (cfg, early, log) in [
            ("", false, false),
            ("early_ai=on", true, false),
            ("turn_log=on\n", false, true),
            ("early_ai=on\n turn_log=on \nearly_ai=off", false, true),
            ("early_ai=1\nturn_log=yes", false, false),
        ] {
            assert_eq!(settings(cfg), Settings { early, log }, "{cfg}");
        }
    }

    fn good() -> Turns {
        Turns {
            single_player: true,
            count: 1,
            segment: 0,
            new_turn: false,
            alive: 0b11111,
            active: 0b00001,
            humans: 0b00001,
            start_to_do: 0b11110,
            ended: 0,
            pending_left: true,
            next: Some(2),
        }
    }

    /// Every combination of the conditions: early only if all hold.
    #[test]
    fn every_combination_of_the_conditions() {
        type Break = fn(&mut Turns);
        let breaks: [Break; 13] = [
            |t| t.single_player = false,
            |t| t.count = 2,
            |t| t.active |= 0b01000,
            |t| t.humans &= !1,
            |t| t.alive &= !1,
            |t| t.start_to_do |= 1,
            |t| t.ended |= 1,
            |t| t.pending_left = false,
            |t| t.segment = 1,
            |t| t.new_turn = true,
            |t| t.next = None,
            |t| t.humans |= 0b00100,
            |t| t.alive &= !0b00100,
        ];
        for broken in 0..1u32 << breaks.len() {
            let mut t = good();
            for (i, b) in breaks.iter().enumerate() {
                if broken >> i & 1 != 0 {
                    b(&mut t);
                }
            }
            assert_eq!(decide(&t), (broken == 0).then_some(2), "{broken:#b} {t:?}");
        }
    }

    #[test]
    fn other_states_that_keep_the_count() {
        for (what, t) in [
            ("nobody active", Turns { active: 0, count: 0, ..good() }),
            ("no segment yet", Turns { segment: -1, ..good() }),
            ("an AI alone is active", Turns { active: 0b10, ..good() }),
            ("the next one is out of range", Turns { next: Some(64), ..good() }),
            ("the next one is active", Turns { next: Some(0), ..good() }),
        ] {
            assert_eq!(decide(&t), None, "{what}");
        }
        // The human need not be player 0, and other players' marks do not matter.
        let t = Turns { active: 0b100, humans: 0b100, start_to_do: 0b1000, ended: 0b11, next: Some(3), ..good() };
        assert_eq!(decide(&t), Some(3));
    }

    #[test]
    fn start_work_is_counted_per_turn() {
        let mut s = Starts { turn: -1, game: 0, count: [0; 64] };
        assert_eq!(s.add(5, 1, 0).0, 1);
        assert_eq!(s.add(5, 1, 3).0, 1);
        assert_eq!(s.add(5, 1, 3).0, 2);
        let (n, last) = s.add(6, 1, 3);
        assert_eq!((n, last.unwrap().summary().as_str()), (1, "turn 5 start work once: 1 [0], more than once: 1 [3]"));
        // Another game at the same turn.
        assert_eq!(s.add(6, 2, 3).0, 1);
    }

    /// The hook is installed after `coalesce`, which wants `Update` untouched.
    #[test]
    fn comes_after_coalesce() {
        let source = include_str!("macos.rs");
        let at = |call: &str| source.find(call).unwrap_or_else(|| panic!("{call}"));
        assert!(at("coalesce::installer(base") < at("early_ai::install(base"));
    }

    #[test]
    fn game_code() {
        let Some(b) = super::super::cibles::binaire("GameCore_XP2.dll") else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("arm64 slice");
        let word = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        for f in USED.into_iter().chain([&UPDATE_START]) {
            assert_eq!(fnv(&t[f.at..f.at + f.size]), f.fingerprint, "{} {:#x}", f.name, f.at);
        }
        assert_eq!(patch::cible_branche(SITE, word(SITE)), Some(COUNT.at));
        assert_eq!(patch::cible_branche(SITE + 8, word(SITE + 8)), Some(ACTIVATE_NEXT.at));
        // All callers of the count: only `SITE` is changed.
        let callers: Vec<usize> =
            (0xcb8..0xfc93a8).step_by(4).filter(|&a| patch::cible_branche(a, word(a)) == Some(COUNT.at)).collect();
        assert_eq!(callers, [0xe7370, SITE, 0x643118, 0x6431cc, 0x643290, 0x6434b0, 0x6434e8, 0x8adcc8]);
        for f in [&PROCESS, &START_WORK, &SET_ACTIVE, &END_RECEIVED] {
            for a in (f.at..f.at + PROLOGUE).step_by(4) {
                let m = word(a);
                let stp_or_sp = m & 0xffc0_0000 == 0xa980_0000 || m & 0xffc0_0000 == 0xa900_0000 || m & 0xff80_0000 == 0xd100_0000 || m & 0xff80_0000 == 0x9100_0000 || m & 0xfe40_0000 == 0x6c00_0000 || m & 0xffc0_0000 == 0x6d80_0000;
                assert!(stp_or_sp, "{} {a:#x}: {m:#x} cannot be copied", f.name);
            }
        }
    }

    /// The game's code in memory with a made-up state behind it: `coalesce` and this module both install, and the
    /// patched call answers. The functions that need the rest of the game are replaced after the checks.
    #[cfg(target_arch = "aarch64")]
    #[test]
    fn works_together_with_coalesce() {
        let Some(b) = super::super::cibles::binaire("GameCore_XP2.dll") else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("arm64 slice");
        const IMAGE: usize = 0x13a0000;
        const TEXT: usize = 0xfcc000;
        let code = |words: &[u32]| words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        unsafe {
            // Never freed: hooks stay in it.
            let image = || {
                let memory = std::alloc::alloc_zeroed(std::alloc::Layout::from_size_align(IMAGE, 0x4000).unwrap()) as usize;
                assert_ne!(memory, 0);
                patch::write_code(memory, &t[..TEXT]).unwrap();
                memory
            };
            let base = image();

            let cfg = "early_ai=on\nturn_log=off\nmode=coalesce\nportee=message\n";
            super::super::coalesce::installer(base, cfg, true).unwrap();
            assert!(!known(base, &UPDATE_START), "coalesce has detoured Update");
            install(base, cfg).unwrap();
            assert_eq!(read::<[u8; 8]>(base + UPDATE_START.at), DETOUR, "the detour is still there");
            for a in [0x643118, 0x8adcc8] {
                assert_eq!(patch::cible_branche(a, read(base + a)), Some(COUNT.at));
            }
            // A second time: the call is no longer the game's.
            assert!(install(base, cfg).is_err());

            // w0 = 1 for the human (id 0) only; never simultaneous; single player.
            patch::write_code(base + IS_HUMAN.at, &code(&[0xb940_e008, 0x7100_011f, 0x1a9f_17e0, 0xd65f_03c0])).unwrap();
            patch::write_code(base + SIMULTANEOUS.at, &code(&[0x5280_0000, 0xd65f_03c0])).unwrap();
            patch::write_code(base + NOT_SINGLE.at, &code(&[0x5280_0000, 0xd65f_03c0])).unwrap();
            // Call the site alone: keep lr, `bl`, back.
            patch::write_code(base + SITE - 4, &code(&[0xf81f_0ffe])).unwrap();
            patch::write_code(base + SITE + 4, &code(&[0xf841_07fe, 0xd65f_03c0])).unwrap();
            let asked = || {
                let f: unsafe extern "C" fn() -> u32 = std::mem::transmute(base + SITE - 4);
                f()
            };

            let players: Vec<Vec<u8>> = (0..4u8)
                .map(|i| {
                    let mut p = vec![0u8; 0x800];
                    p[0xe0] = i;
                    p[0x260] = 1;
                    p[0x290] = (i == 0) as u8;
                    p
                })
                .collect();
            let pointers: Vec<usize> = players.iter().map(|p| p.as_ptr() as usize).collect();
            let list = [pointers.as_ptr() as usize, pointers.as_ptr() as usize + 8 * pointers.len()];
            let mut manager = vec![0usize; 0x600];
            manager[0x50 / 8] = list[0];
            manager[0x58 / 8] = list[1];
            let object = vec![1usize; 0x100];
            let set = |at: usize, v: u8| ((base + at) as *mut u8).write_volatile(v);
            ((base + 0x1394118) as *mut usize).write(manager.as_ptr() as usize);
            ((base + CONFIGURATION) as *mut usize).write(object.as_ptr() as usize);
            ((base + GAME) as *mut usize).write(object.as_ptr() as usize);
            for i in 0..64u32 {
                ((base + ORDER) as *mut u32).add(i as usize).write(i);
            }
            set(0x13945d0, 1);
            for i in 1..4 {
                set(PENDING + i, 1);
            }
            assert_eq!(turns(base, 1).unwrap().next, Some(1));
            assert_eq!(asked(), 0, "the next player may start");
            for (what, at, bad) in [
                ("start work to do", START_TO_DO, 1),
                ("turn ended", ENDED, 1),
                ("to be ended", TO_END, 1),
                ("later segment", SEGMENT, 1),
                ("new turn", NEW_TURN + 2, 1),
                ("two active", 0x13945d0, 2),
                ("nobody", 0x13945d0, 0),
            ] {
                let old: u8 = read(base + at);
                set(at, bad);
                assert_eq!(asked(), if at == 0x13945d0 { bad as u32 } else { 1 }, "{what}");
                set(at, old);
            }
            assert_eq!(asked(), 0);
            for i in 1..4 {
                set(PENDING + i, 0);
            }
            assert_eq!(asked(), 1, "nobody waits any more");
            ((base + CONFIGURATION) as *mut usize).write(0);
            assert_eq!(asked(), 1, "no configuration");

            // The log alone: the call stays the game's, the detours reach the game's functions. The log is full, so the
            // test writes nothing.
            log_state().lines = MOST_LINES;
            let base = image();
            install(base, "turn_log=on").unwrap();
            assert_eq!(patch::cible_branche(SITE, read(base + SITE)), Some(COUNT.at));
            for f in [&PROCESS, &START_WORK, &SET_ACTIVE, &END_RECEIVED] {
                assert_eq!(read::<[u8; 8]>(base + f.at), DETOUR, "{}", f.name);
            }
            *((base + ENDED) as *mut u8) = 1;
            let end: unsafe extern "C" fn(usize, usize, usize) -> usize = std::mem::transmute(base + END_RECEIVED.at);
            assert_eq!(end(pointers[0], 0, 0), 1);
            assert_eq!(read::<u8>(base + ENDED), 0, "the game's function has run");
        }
    }
}
