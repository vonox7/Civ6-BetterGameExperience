//! What holds the end of a turn, in RolloverProxy.log (`slow_log=350`: from 350 ms on, `0` by default: nothing).
//!
//! From the end of the local player's turn until it is theirs again, each frame's time goes to the one thing that it
//! waited for. Frames in a row that wait for the same thing are one case. A line for each case above the limit, then one
//! line for the turn, with the sum of each cause:
//!
//! ```text
//! slow: turn 136 player 4 ms=412 animation type=0x18 unit=UNIT_APOSTLE owner=4 id=2d1d to=56,30 full=630 held=3
//! slow: turn 136 player 9 ms=800 unknown asked=1 finished=0 allowed=1 waiting=0 active=9
//! slow turn: turn 136 wait=4210 animation=2580 computing=1100 ... lines=2 more=0 slowest player=4:950 longest=...
//! ```
//!
//! The causes: a held event (`animation`, `event` for all that is no move or fight), Game Core `computing`, the `handover`
//! from one player to the next, `autosave` (known with `background_saves=on` only, else it is main thread), `main thread`
//! (one frame of it above 100 ms: scripts of the interface, loading), `screen` (an open talk with the player: it waits for a
//! person and is not slow), `other player` (a human in the same match). A pause that fits none of them is `unknown` once
//! it is above the limit; below, it counts as handover.
//!
//! No names of players. Outside of a wait, a frame costs a few reads. Runs on the main thread, called by the frame's hook.

use super::event_queue::{self, Event, Queue};
use super::{half, image, read};
use std::fmt::Write;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;

/// A frame of the main thread this long is a cause of its own.
const LONG_FRAME_MS: f64 = 100.0;
/// Lines for each turn, besides its summary.
const MOST_LINES: u32 = 20;
/// Events whose start is remembered.
const MOST_EVENTS: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    Animation,
    Event,
    Computing,
    Handover,
    Autosave,
    MainThread,
    Screen,
    OtherPlayer,
    Unknown,
}

const CAUSES: [(Cause, &str); 9] = [
    (Cause::Animation, "animation"),
    (Cause::Event, "event"),
    (Cause::Computing, "computing"),
    (Cause::Handover, "handover"),
    (Cause::Autosave, "autosave"),
    (Cause::MainThread, "main thread"),
    (Cause::Screen, "screen"),
    (Cause::OtherPlayer, "other player"),
    (Cause::Unknown, "unknown"),
];

/// What a frame knows before the game's own function runs.
#[derive(Default)]
pub struct Seen {
    pub idle: bool,
    /// The local player's turn is active; only known while Game Core is idle, as all below.
    pub own: bool,
    pub turn: i32,
    /// The other players with an active turn, and those of them that are human.
    pub active: u64,
    pub humans: u64,
    /// The local player has a talk open with this one.
    pub talk: Option<i32>,
    pub queue: Queue,
    /// Asked for the next player, Game Core has just finished, requests allowed, bytes of events not begun yet.
    pub state: [u32; 4],
}

struct Case {
    cause: Cause,
    /// The event's number, or the player.
    key: u32,
    /// The player whose turn it is; unknown right after the end of the own turn.
    player: Option<i32>,
    ms: f64,
    text: String,
}

#[derive(Default)]
struct Wait {
    sums: [f64; CAUSES.len()],
    players: Vec<(i32, f64)>,
    lines: u32,
    more: u32,
    longest: (f64, String),
}

#[derive(Default)]
pub struct Log {
    before: Option<Instant>,
    /// Began with the last idle frame of the own turn, or with the first one after it.
    wait: Option<Wait>,
    turn: i32,
    player: i32,
    case: Option<Case>,
    /// Since when an event is held, and what is known of it.
    events: Vec<(u32, u32, Instant, String)>,
}

fn first(mask: u64) -> Option<i32> {
    (mask != 0).then(|| mask.trailing_zeros() as i32)
}

fn list(mask: u64) -> String {
    let l: Vec<String> = (0..64).filter(|i| mask >> i & 1 != 0).map(|i| i.to_string()).collect();
    if l.is_empty() { "-".into() } else { l.join(",") }
}

/// An event in a few words. `unit` names the type of a player's unit.
fn describe(e: &Event, unit: &mut dyn FnMut(i32, i32) -> Option<String>) -> String {
    let mut l = format!("type={:#x}", e.kind);
    for o in e.objects.iter().filter(|o| o.owner != 0xffff && o.number != -1) {
        if o.kind == 1 {
            let _ = write!(l, " unit={} owner={} id={:x}", unit(o.owner as i32, o.number).unwrap_or("?".into()), o.owner, o.number);
        } else {
            let _ = write!(l, " object={}:{}:{:x}", o.owner, o.kind, o.number);
        }
    }
    // The end of a move has its tile.
    if let (0x18, [_, _, _, _, x, y, ..]) = (e.kind, &e.content[..]) {
        let _ = write!(l, " to={x},{y}");
    }
    l
}

impl Log {
    /// Books the time since the frame before on what that one waited for. `work`: of the main thread in it, `saved`: on
    /// an autosave in it, both in ms. Returns the lines of finished cases.
    pub fn step(&mut self, now: Instant, work: f64, saved: f64, limit: f64, s: &Seen, unit: &mut dyn FnMut(i32, i32) -> Option<String>) -> Vec<String> {
        let mut lines = Vec::new();
        let ms = self.before.replace(now).map_or(0.0, |b| now.duration_since(b).as_secs_f64() * 1e3);
        if self.wait.is_none() && s.idle && s.own {
            // The usual frame of the player's own turn.
            self.case = None;
            self.events.clear();
            self.turn = s.turn;
            self.player = -1;
            return lines;
        }
        self.book(ms, work, saved, limit, &mut lines);
        if s.idle {
            self.turn = if self.wait.is_some() { self.turn } else { s.turn };
            self.player = first(s.active).unwrap_or(-1);
            if s.own {
                self.finish(limit, &mut lines);
                self.player = -1;
                return lines;
            }
            self.wait.get_or_insert_with(Default::default);
        }
        self.remember(now, s, unit);
        let (cause, key, text) = self.cause(now, s);
        if self.case.as_ref().is_none_or(|c| (c.cause, c.key) != (cause, key)) {
            self.close(limit, &mut lines);
            // Game Core has already activated the next player when the events of the last one play: those have their owner.
            // The active player is the one that computes next.
            let owner = s.queue.held.first().filter(|_| s.idle).and_then(Event::owner);
            let player = owner.or(Some(self.player).filter(|p| *p >= 0));
            self.case = Some(Case { cause, key, player, ms: 0.0, text: String::new() });
        }
        if let Some(c) = &mut self.case {
            c.text = text;
        }
        lines
    }

    fn remember(&mut self, now: Instant, s: &Seen, unit: &mut dyn FnMut(i32, i32) -> Option<String>) {
        let same = |e: &Event, o: &(u32, u32, Instant, String)| (e.kind, e.number) == (o.0, o.1);
        self.events.retain(|o| s.queue.held.iter().any(|e| same(e, o)));
        for e in &s.queue.held {
            // Units are asked for in Game Core's state, which is only at rest while it is idle.
            if s.idle && self.events.len() < MOST_EVENTS && !self.events.iter().any(|o| same(e, o)) {
                self.events.push((e.kind, e.number, now, describe(e, unit)));
            }
        }
    }

    fn cause(&self, now: Instant, s: &Seen) -> (Cause, u32, String) {
        if !s.idle {
            return (Cause::Computing, 0, String::new());
        }
        if let Some(e) = s.queue.held.first() {
            let known = self.events.iter().find(|o| (e.kind, e.number) == (o.0, o.1));
            let full = known.map_or(0.0, |o| now.duration_since(o.2).as_secs_f64() * 1e3);
            let text = format!("{} full={full:.0} held={}", known.map_or_else(|| format!("type={:#x}", e.kind), |o| o.3.clone()), s.queue.held.len());
            return (if matches!(e.kind, 0x18 | 0xf8) { Cause::Animation } else { Cause::Event }, e.number, text);
        }
        if let Some(with) = s.talk {
            return (Cause::Screen, with as u32, format!("talk with player {with}, waits for a person"));
        }
        if s.active & s.humans != 0 {
            return (Cause::OtherPlayer, 0, format!("waits for player {}", list(s.active & s.humans)));
        }
        let [asked, finished, allowed, waiting] = s.state;
        let event = s.queue.first.as_ref().map_or("-".into(), |e| format!("{:#x}", e.kind));
        (Cause::Unknown, 0, format!("asked={asked} finished={finished} allowed={allowed} waiting={waiting} event={event} active={}", list(s.active)))
    }

    /// The time of the frame before.
    fn book(&mut self, ms: f64, work: f64, saved: f64, limit: f64, lines: &mut Vec<String>) {
        let Some(case) = &mut self.case else { return };
        // What the main thread did is no wait for the case.
        let saved = saved.min(ms);
        let work = if case.cause != Cause::Computing && work - saved >= LONG_FRAME_MS { (work - saved).min(ms - saved) } else { 0.0 };
        case.ms += ms - saved - work;
        let player = case.player;
        for (cause, ms) in [(Cause::Autosave, saved), (Cause::MainThread, work)] {
            if ms > 0.0 {
                let text = format!("during {}", CAUSES[case.cause as usize].1);
                let c = Case { cause, key: 0, player, ms, text };
                if self.wait.is_none() {
                    continue;
                }
                self.count(c, limit, lines);
                return;
            }
        }
    }

    fn close(&mut self, limit: f64, lines: &mut Vec<String>) {
        if let Some(mut c) = self.case.take() {
            if c.cause == Cause::Unknown && c.ms < limit {
                c.cause = Cause::Handover;
            }
            self.count(c, limit, lines);
        }
    }

    fn count(&mut self, c: Case, limit: f64, lines: &mut Vec<String>) {
        let turn = self.turn;
        let player = c.player.unwrap_or(self.player);
        let Some(w) = &mut self.wait else { return };
        w.sums[c.cause as usize] += c.ms;
        // A person's time is no player's slowness.
        if !matches!(c.cause, Cause::Screen | Cause::OtherPlayer) {
            match w.players.iter_mut().find(|p| p.0 == player) {
                Some(p) => p.1 += c.ms,
                None => w.players.push((player, c.ms)),
            }
        }
        if c.ms < limit && c.ms <= w.longest.0 {
            return;
        }
        let name = CAUSES[c.cause as usize].1;
        let what = format!("{name}{}{}", if c.text.is_empty() { "" } else { " " }, c.text);
        if c.ms >= limit {
            if w.lines < MOST_LINES {
                w.lines += 1;
                lines.push(format!("slow: turn {turn} player {player} ms={:.0} {what}", c.ms));
            } else {
                w.more += 1;
            }
        }
        if c.ms > w.longest.0 && !matches!(c.cause, Cause::Screen | Cause::OtherPlayer) {
            w.longest = (c.ms, format!("player {player} ms={:.0} {what}", c.ms));
        }
    }

    /// The turn is the player's again.
    fn finish(&mut self, limit: f64, lines: &mut Vec<String>) {
        self.close(limit, lines);
        self.events.clear();
        let Some(w) = self.wait.take() else { return };
        let mut l = format!("slow turn: turn {} wait={:.0}", self.turn, w.sums.iter().sum::<f64>());
        for (cause, name) in CAUSES {
            if w.sums[cause as usize] >= 0.5 {
                let _ = write!(l, " {}={:.0}", name.replace(' ', "_"), w.sums[cause as usize]);
            }
        }
        let slowest = w.players.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((-1, 0.0));
        let _ = write!(l, " lines={} more={} slowest player={}:{:.0} longest={}", w.lines, w.more, slowest.0, slowest.1, w.longest.1);
        lines.push(l);
    }
}

// Reading the game.

/// In Game Core: the open talks (a list; in each node, +0x10 leads to the two players), and a function that goes through
/// them, to know the version. Entries of its interface: player (is human, units), units (by number), unit (type).
const TALKS: usize = 0x139_0360;
pub const TALKS_USER: (usize, usize, u64) = (0x48_52b4, 0x94, 0x337f_9abd_db07_e014);
pub const IS_HUMAN: (usize, usize) = (0x78, 0x53_ec0c);
pub const UNITS: (usize, usize) = (0x110, 0x53_f1fc);
pub const UNIT_BY_NUMBER: (usize, usize) = (0x10, 0x54_32e4);
pub const UNIT_TYPE: (usize, usize) = (0x30, 0x54_5754);
/// The live unit in the interface's object, and its definition.
pub const UNIT: usize = 0x10;
const DEFINITION: usize = 0xa0;

/// Game Core's manager in the exe, and in it: asked already, Game Core has just finished, requests allowed.
const MANAGER: usize = 0x1_0e42_9150;
const ASKED: usize = 0x6;
const FINISHED: usize = 0xa;
const ALLOWED: usize = 0xb;

static LIMIT: AtomicU32 = AtomicU32::new(0);
/// Time of autosaves on the main thread since the last frame, in microseconds.
static SAVED: AtomicU64 = AtomicU64::new(0);

pub fn saved(since: Instant) {
    SAVED.fetch_add(since.elapsed().as_micros() as u64, Relaxed);
}

/// `slow_log=<ms>`, 0 by default: off.
pub fn limit(cfg: &str) -> u32 {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("slow_log=")).last().and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

pub fn set_limit(ms: u32) {
    LIMIT.store(ms, Relaxed);
}

pub fn on() -> bool {
    LIMIT.load(Relaxed) != 0
}

#[derive(Default)]
struct Reader {
    log: Log,
    /// Address of the exported Game's class and the base of its Game Core, with the talks where they are expected.
    known: (usize, usize),
    checked: (usize, bool),
    humans: u64,
    /// Names of the types of units, by number.
    names: Vec<(i32, Option<String>)>,
}

static READER: Mutex<Option<Reader>> = Mutex::new(None);

/// Memory that may not be there.
unsafe fn copy(at: usize, to: &mut [u8]) -> bool {
    extern "C" {
        static mach_task_self_: u32;
        fn mach_vm_read_overwrite(task: u32, addr: u64, size: u64, data: u64, outsize: *mut u64) -> i32;
    }
    let mut n = 0;
    at != 0 && mach_vm_read_overwrite(mach_task_self_, at as u64, to.len() as u64, to.as_mut_ptr() as u64, &mut n) == 0 && n == to.len() as u64
}

/// The first text `UNIT_...` that the definition points to.
unsafe fn name_in(definition: usize) -> Option<String> {
    let mut words = [0u8; 0x100];
    if !copy(definition, &mut words) {
        return None;
    }
    words.chunks_exact(8).find_map(|w| {
        let at = usize::from_le_bytes(w.try_into().ok()?);
        let mut text = [0u8; 64];
        if at < 0x1_0000 || !copy(at, &mut text) || !text.starts_with(b"UNIT_") {
            return None;
        }
        let end = text.iter().position(|&c| !(c.is_ascii_alphanumeric() || c == b'_'))?;
        String::from_utf8(text[..end].to_vec()).ok()
    })
}

/// An entry of an exported object, if it is the expected one.
unsafe fn method(object: usize, base: usize, (at, expected): (usize, usize)) -> Option<usize> {
    let f: usize = super::entry(object, at);
    (f == base + expected).then_some(f)
}

/// `f` on the exported player with this number, which it does not keep. Only while Game Core is idle.
unsafe fn with_player<T>(number: i32, f: impl FnOnce(usize) -> Option<T>) -> Option<T> {
    super::with_live_game(|game| {
        let player: unsafe extern "C-unwind" fn(usize, i32) -> usize = std::mem::transmute(super::entry(game, super::PLAYER));
        let player = player(game, number);
        if player == 0 {
            return None;
        }
        let r = f(player);
        super::release(player);
        r
    })?
}

unsafe fn is_human(base: usize, number: i32) -> bool {
    with_player(number, |p| {
        let f: unsafe extern "C-unwind" fn(usize) -> u32 = std::mem::transmute(method(p, base, IS_HUMAN)?);
        Some(f(p) & 0xff != 0)
    }) == Some(true)
}

unsafe fn unit_name(base: usize, names: &mut Vec<(i32, Option<String>)>, owner: i32, number: i32) -> Option<String> {
    with_player(owner, |p| {
        let units: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(method(p, base, UNITS)?);
        let units = units(p);
        if units == 0 {
            return None;
        }
        let unit = method(units, base, UNIT_BY_NUMBER).map_or(0, |f| std::mem::transmute::<usize, unsafe extern "C-unwind" fn(usize, i32) -> usize>(f)(units, number));
        let mut name = None;
        if unit != 0 {
            if let Some(f) = method(unit, base, UNIT_TYPE) {
                let kind = std::mem::transmute::<usize, unsafe extern "C-unwind" fn(usize) -> i32>(f)(unit);
                if !names.iter().any(|n| n.0 == kind) {
                    let live: usize = read(unit + UNIT);
                    names.push((kind, if live == 0 { None } else { name_in(read(live + DEFINITION)) }));
                }
                name = names.iter().find(|n| n.0 == kind).map(|n| n.1.clone().unwrap_or(format!("#{kind}")));
            }
            super::release(unit);
        }
        super::release(units);
        name
    })
}

/// The one with whom the local player has a talk open.
unsafe fn talk(base: usize, local: i32) -> Option<i32> {
    let head = base + TALKS;
    let mut node: usize = read(head + 8);
    for _ in 0..64 {
        if node == head || node == 0 {
            break;
        }
        let talk: usize = read(node + 0x10);
        if talk != 0 {
            match (read::<i32>(talk), read::<i32>(talk + 4)) {
                (a, b) if a == local => return Some(b),
                (a, b) if b == local => return Some(a),
                _ => {}
            }
        }
        node = read(node + 8);
    }
    None
}

/// Called in every frame, before the game's own function. `work`: of the main thread in the last frame, in ms.
pub unsafe fn record(idle: bool, work: f64) {
    let Ok(mut reader) = READER.try_lock() else { return };
    let r = reader.get_or_insert_with(Default::default);
    let saved = SAVED.swap(0, Relaxed) as f64 / 1e3;
    let mut seen = Seen { idle, ..Default::default() };
    if idle {
        // No game, or it is being loaded or left: nothing to wait for.
        let Some(state) = event_queue::state(&mut r.known, false) else {
            r.log = Default::default();
            return;
        };
        let base = r.known.1;
        if r.checked.0 != base {
            let (at, size, print) = TALKS_USER;
            r.checked = (base, super::fnv(std::slice::from_raw_parts((base + at) as *const u8, size)) == print);
            r.names.clear();
        }
        seen.turn = state.turn;
        seen.own = state.own;
        if seen.own && r.log.wait.is_none() {
            r.humans = 0;
        } else if !seen.own {
            let players = event_queue::state(&mut r.known, true).unwrap_or_default().live;
            seen.active = players.active & !(1u64 << (players.local & 63));
            seen.queue = event_queue::queue(half(true));
            let manager: usize = read(image(MANAGER));
            if manager != 0 {
                seen.state = [ASKED, FINISHED, ALLOWED].map(|a| read::<u8>(manager + a) as u32).into_iter().chain([read(half(false) + 0x10)]).collect::<Vec<_>>().try_into().unwrap_or_default();
            }
            if r.checked.1 {
                seen.talk = talk(base, players.local);
                if r.humans == 0 {
                    r.humans = 1 << 63 | (0..62).filter(|&i| i != players.local && event_queue::alive(&r.known, i) && is_human(base, i)).fold(0, |m, i| m | 1u64 << i);
                }
                seen.humans = r.humans & !(1 << 63);
            }
        }
    } else if r.log.wait.is_some() {
        seen.queue = event_queue::queue(half(true));
    }
    let (base, known, names) = (r.known.1, r.checked.1, &mut r.names);
    let mut unit = |owner, number| if known { unit_name(base, names, owner, number) } else { None };
    for l in r.log.step(Instant::now(), work, saved, LIMIT.load(Relaxed) as f64, &seen, &mut unit) {
        super::super::journal::log(&l);
    }
}

#[cfg(test)]
mod tests {
    use super::super::event_queue::tests::event;
    use super::*;
    use std::time::Duration;

    struct Play {
        log: Log,
        began: Instant,
        ms: u64,
        lines: Vec<String>,
    }

    impl Play {
        fn new() -> Play {
            Play { log: Log::default(), began: Instant::now(), ms: 0, lines: Vec::new() }
        }
        /// A frame that waits for this, and the time until the next one, with the work and the saving in it.
        fn frame(&mut self, seen: Seen, ms: u64, before: (f64, f64)) {
            let l = self.log.step(self.began + Duration::from_millis(self.ms), before.0, before.1, 350.0, &seen, &mut |owner, _| Some(format!("UNIT_{owner}")));
            self.lines.extend(l);
            self.ms += ms;
        }
    }

    fn own(turn: i32) -> Seen {
        Seen { idle: true, own: true, turn, ..Default::default() }
    }
    fn idle(player: i32) -> Seen {
        Seen { idle: true, turn: 5, active: 1 << player, state: [1, 0, 1, 0], ..Default::default() }
    }
    fn held(player: i32, kind: u32, number: u32) -> Seen {
        Seen { queue: event_queue::parse(&event(kind, number, 1, player as u32, 0x70)), ..idle(player) }
    }

    #[test]
    fn setting() {
        for (cfg, expected) in [("", 0), ("slow_log=350\n", 350), ("slow_log=350\n slow_log= 0", 0), ("slow_log=on", 0)] {
            assert_eq!(limit(cfg), expected, "{cfg}");
        }
    }

    #[test]
    fn a_turn_line_by_line() {
        let mut p = Play::new();
        p.frame(own(5), 500, (3.0, 0.0));
        p.frame(Seen::default(), 100, (3.0, 0.0)); // The end of the turn: computed, player still unknown.
        p.frame(held(4, 0x18, 7), 349, (3.0, 0.0));
        p.frame(held(4, 0x18, 8), 200, (3.0, 0.0));
        p.frame(held(4, 0x18, 8), 150, (3.0, 0.0));
        p.frame(idle(6), 20, (3.0, 0.0));
        p.frame(Seen::default(), 900, (3.0, 0.0));
        p.frame(idle(7), 10, (3.0, 0.0));
        p.frame(own(6), 500, (3.0, 0.0));
        p.frame(own(6), 500, (3.0, 0.0));
        assert_eq!(p.lines, [
            "slow: turn 5 player 4 ms=350 animation type=0x18 unit=UNIT_4 owner=4 id=47001e to=0,0 full=200 held=1",
            "slow: turn 5 player 6 ms=900 computing",
            "slow turn: turn 5 wait=1729 animation=699 computing=1000 handover=30 lines=2 more=0 slowest player=6:920 longest=player 6 ms=900 computing",
        ]);
    }

    #[test]
    fn unknown_is_told() {
        let mut p = Play::new();
        p.frame(own(5), 16, (3.0, 0.0));
        p.frame(idle(9), 300, (3.0, 0.0));
        p.frame(idle(9), 200, (3.0, 0.0));
        // An event that no one has seen hold a turn.
        p.frame(held(9, 0x123, 3), 400, (3.0, 0.0));
        p.frame(own(6), 16, (3.0, 0.0));
        assert_eq!(p.lines[0], "slow: turn 5 player 9 ms=500 unknown asked=1 finished=0 allowed=1 waiting=0 event=- active=9");
        assert_eq!(p.lines[1], "slow: turn 5 player 9 ms=400 event type=0x123 unit=UNIT_9 owner=9 id=47001e full=0 held=1");
        assert!(p.lines[2].contains(" event=400 unknown=500 lines=2 "), "{}", p.lines[2]);
    }

    #[test]
    fn people_and_the_main_thread() {
        let mut p = Play::new();
        p.frame(own(5), 16, (3.0, 0.0));
        p.frame(Seen { talk: Some(3), ..idle(3) }, 5000, (3.0, 0.0));
        p.frame(Seen { humans: 1 << 2, ..idle(2) }, 4000, (3.0, 0.0));
        p.frame(held(2, 0x18, 1), 600, (3.0, 0.0));
        p.frame(idle(2), 500, (550.0, 0.0)); // The frame before worked for 550 ms.
        p.frame(own(6), 16, (450.0, 400.0));
        assert_eq!(p.lines, [
            "slow: turn 5 player 3 ms=5000 screen talk with player 3, waits for a person",
            "slow: turn 5 player 2 ms=4000 other player waits for player 2",
            "slow: turn 5 player 2 ms=550 main thread during animation",
            "slow: turn 5 player 2 ms=400 autosave during unknown",
            "slow turn: turn 5 wait=10100 animation=50 handover=100 autosave=400 main_thread=550 screen=5000 other_player=4000 lines=4 more=0 slowest player=2:1100 longest=player 2 ms=550 main thread during animation",
        ]);
    }

    /// Lines have a limit, and nothing outside a wait is written.
    #[test]
    fn no_more_than_the_most_lines() {
        let mut p = Play::new();
        p.frame(own(5), 9000, (3.0, 0.0));
        p.frame(Seen::default(), 9000, (3.0, 0.0));
        p.frame(own(5), 16, (3.0, 0.0));
        assert!(p.lines.is_empty());
        for n in 0..30 {
            p.frame(held(4, 0x18, n), 400, (3.0, 0.0));
        }
        p.frame(own(6), 16, (3.0, 0.0));
        assert_eq!(p.lines.len(), MOST_LINES as usize + 1);
        assert!(p.lines[20].contains("lines=20 more=10 "), "{}", p.lines[20]);
    }
}
