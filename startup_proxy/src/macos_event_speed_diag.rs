//! DIAGNOSTIC, not for a release (`event_diag=on`): what `event_speed` sees. One line `evdiag held` for every stretch of frames that wait for
//! the same held event, one line `evdiag turn` for every turn (RolloverProxy.log), one line `evdiag phase` for every
//! stretch of frames that wait for the same kind of thing, with each frame as length/work of the main thread in ms.
//! Only reads the game.
//!
//! An event: size +0, type +4, number +8, five objects from +0x18 on, holders +0x44, flags +0x48, content from +0x50 on.
//! An object is {owner u16, kind u16, number i32}, owner 0xffff: none. Kind 1 is a unit.
//!
//! The flag of the turn exists twice: in Game Core's state (`live`) and in the copy for the interface (`copy`), which
//! `own_turn()` reads. The game renews the copy only while the queue of events is empty (`0x10138f850`).

use super::super::journal::log;
use super::{image, read, GAME};
use std::fmt::Write;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;

/// In GameCore_XP2: vtable of the exported Game, pointer to the live state.
const GAME_VTABLE: usize = 0x12c_06a8;
const STATE: usize = 0x139_0218;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Object {
    pub owner: u16,
    pub kind: u16,
    pub number: i32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub size: u32,
    pub kind: u32,
    pub number: u32,
    pub holders: u32,
    pub flags: u32,
    pub objects: [Object; 5],
    /// Up to 6 words of the content.
    pub content: Vec<u32>,
}

impl Event {
    /// The owner of the first object: the unit that moves, the first side of a combat.
    pub fn owner(&self) -> Option<i32> {
        Some(self.objects[0].owner as i32).filter(|o| *o < 64)
    }
}

#[derive(Default, Debug)]
pub struct Queue {
    /// Bytes in the main thread's half, 0: nothing is held.
    pub bytes: usize,
    pub events: usize,
    pub held: Vec<Event>,
    /// The first event, if none has a holder.
    pub first: Option<Event>,
    /// A size that cannot be: the rest was not read.
    pub broken: bool,
}

/// The events in `words`. Follows no pointer; stops at a size that does not fit.
pub fn parse(words: &[u32]) -> Queue {
    let mut q = Queue { bytes: words.len() * 4, ..Default::default() };
    let mut at = 0;
    while at < words.len() {
        let size = words[at] as usize;
        if size < 0x50 || size % 4 != 0 || size / 4 > words.len() - at {
            q.broken = true;
            break;
        }
        let e = &words[at..at + size / 4];
        if e[0x11] != 0 || q.events == 0 {
            let object = |i: usize| Object { owner: e[6 + 2 * i] as u16, kind: (e[6 + 2 * i] >> 16) as u16, number: e[7 + 2 * i] as i32 };
            let event = Event {
                size: e[0],
                kind: e[1],
                number: e[2],
                holders: e[0x11],
                flags: e[0x12],
                objects: std::array::from_fn(object),
                content: e[0x14..].iter().take(6).copied().collect(),
            };
            if event.holders != 0 {
                q.held.push(event);
            } else {
                q.first = Some(event);
            }
        }
        q.events += 1;
        at += size / 4;
    }
    q
}

/// A half of the queue. The main thread's changes only in this thread, Game Core's not while it is idle.
pub unsafe fn queue(half: usize) -> Queue {
    let (data, bytes) = (read::<usize>(half), read::<u32>(half + 0x10) as usize);
    if data == 0 || data % 4 != 0 || bytes % 4 != 0 {
        return Queue { bytes, broken: bytes != 0, ..Default::default() };
    }
    parse(std::slice::from_raw_parts(data as *const u32, bytes / 4))
}

/// Players with an active turn, a bit each, and the local player.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Players {
    pub local: i32,
    pub active: u64,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct State {
    pub turn: i32,
    pub live: Players,
    pub copy: Players,
    /// The exported Game reads the live state itself, not the copy.
    pub direct: bool,
    /// The local player's turn is active in the live state.
    pub own: bool,
}

unsafe fn players(table: usize, objects: usize, active: usize) -> u64 {
    let (table, objects): (usize, usize) = (read(table), read(objects));
    if table == 0 || objects == 0 {
        return 0;
    }
    (0..64).filter(|i| read::<i32>(table + 4 * i) != -1).filter(|i| {
        let p: usize = read(objects + 8 * i);
        p != 0 && read::<u8>(p + active) != 0
    }).fold(0, |m, i| m | 1 << i)
}

/// Base of the GameCore_XP2 that this vtable is from, 0 if it is another library or class.
unsafe fn game_core(vtable: usize) -> usize {
    let mut info: libc_dl::Info = std::mem::zeroed();
    if libc_dl::dladdr(vtable as *const _, &mut info) == 0 || info.base + GAME_VTABLE != vtable {
        return 0;
    }
    info.base
}

mod libc_dl {
    use std::ffi::{c_char, c_int, c_void};
    #[repr(C)]
    pub struct Info {
        pub name: *const c_char,
        pub base: usize,
        pub symbol: *const c_char,
        pub address: usize,
    }
    extern "C" {
        pub fn dladdr(address: *const c_void, info: *mut Info) -> c_int;
    }
}

/// Only while Game Core is idle: it writes the live state.
/// The players only if `with_players`: other frames only need the turn, and also run while a game is loaded or left.
pub unsafe fn state(known: &mut (usize, usize), with_players: bool) -> Option<State> {
    let game: usize = read(image(GAME));
    if game == 0 {
        return None;
    }
    let vtable: usize = read(game);
    if known.0 != vtable {
        *known = (vtable, game_core(vtable));
    }
    if known.1 == 0 {
        return None;
    }
    let (direct, copy, live): (usize, usize, usize) = (read(game + 8), read(game + 0x10), read(known.1 + STATE));
    if live == 0 {
        return None;
    }
    let all: usize = read(live + 0x248);
    let elapsed: i32 = read(live + 0xe0);
    let mut s = State { turn: elapsed, direct: direct != 0, ..Default::default() };
    if all != 0 {
        let (local, objects): (i32, usize) = (read(all + 0x2da8), read(all + 0x20));
        let player: usize = if objects != 0 && (0..64).contains(&local) { read(objects + 8 * local as usize) } else { 0 };
        s.own = player == 0 || read::<u8>(player + 0x290) != 0;
    }
    if all != 0 && with_players {
        s.live = Players { local: read(all + 0x2da8), active: players(all + 0x2b48, all + 0x20, 0x290) };
    }
    if copy != 0 {
        // The copy knows the turn's number and the turns since the start.
        s.turn += read::<i32>(copy + 0x30) - read::<i32>(copy + 0x2c);
        if with_players {
            s.copy = Players { local: read(copy + 0x16f8), active: players(copy + 0x1498, copy + 0x58, 0x20) };
        }
    }
    Some(s)
}

/// This player lives. After `state`, which has found the live state.
pub unsafe fn alive(known: &(usize, usize), player: i32) -> bool {
    let live: usize = read(known.1 + STATE);
    let all: usize = if live == 0 { 0 } else { read(live + 0x248) };
    let objects: usize = if all == 0 { 0 } else { read(all + 0x20) };
    let player: usize = if objects == 0 { 0 } else { read(objects + 8 * player as usize) };
    player != 0 && read::<u8>(player + 0x260) != 0
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wait {
    /// Game Core computes.
    Busy,
    /// Game Core computes while an event is held.
    BusyHeld,
    Held,
    Other,
}

pub fn wait(idle: bool, held: bool) -> Wait {
    match (idle, held) {
        (false, false) => Wait::Busy,
        (false, true) => Wait::BusyHeld,
        (true, true) => Wait::Held,
        (true, false) => Wait::Other,
    }
}

/// What the hook knows about a frame, before the game's own function runs.
pub struct Frame {
    pub wait: Wait,
    /// `own_turn()`, only asked while held.
    pub own: Option<bool>,
    pub queue: Queue,
    pub sped: bool,
}

struct Stretch {
    key: (u32, u32),
    event: Option<Event>,
    first: Option<State>,
    last: Option<State>,
    own: (bool, bool),
    ms: f64,
    frames: u32,
    own_frames: u32,
    sped: u32,
    most_held: usize,
    owners: u64,
    events: usize,
    broken: bool,
}

#[derive(Default)]
struct Totals {
    ms: [f64; 4],
    frames: u32,
    sped_ms: f64,
    /// Time of the moves; the view's clock at the start.
    moves_ms: f64,
    clock: f64,
}

#[derive(Default)]
pub struct Diag {
    known: (usize, usize),
    before: Option<(Instant, Wait, bool)>,
    /// The frames of the wait that is on, and when it began.
    phase: Option<(Instant, Wait, Vec<(f32, f32)>)>,
    began: Option<Instant>,
    stretch: Option<Stretch>,
    turn: Option<i32>,
    totals: Totals,
}

const MOST_FRAMES: usize = 60;

fn phase_line(began: Instant, at: Instant, wait: Wait, frames: &[(f32, f32)]) -> String {
    let sum: f32 = frames.iter().map(|f| f.0).sum();
    let work: f32 = frames.iter().map(|f| f.1).sum();
    let each: Vec<String> = frames.iter().take(MOST_FRAMES).map(|(ms, work)| format!("{ms:.1}/{work:.1}")).collect();
    format!("evdiag phase t={:.1} wait={wait:?} ms={sum:.1} work={work:.1} n={} frames={}", at.duration_since(began).as_secs_f64() * 1e3, frames.len(), each.join(","))
}

fn list(mask: u64) -> String {
    let l: Vec<String> = (0..64).filter(|i| mask >> i & 1 != 0).map(|i| i.to_string()).collect();
    if l.is_empty() { "-".into() } else { l.join(",") }
}

fn held_line(s: &Stretch) -> String {
    let none = State { turn: -1, live: Players { local: -9, active: 0 }, copy: Players { local: -9, active: 0 }, direct: false, own: false };
    let (a, b) = (s.first.unwrap_or(none), s.last.unwrap_or(none));
    let mut l = format!(
        "evdiag held turn={} ms={:.1} frames={} own={}>{} own_frames={} sped={} local={}/{} copy={}>{} live={}>{} held={} owners={} events={} state={}{}",
        a.turn, s.ms, s.frames, s.own.0 as u8, s.own.1 as u8, s.own_frames, s.sped, a.copy.local, a.live.local,
        list(a.copy.active), list(b.copy.active), list(a.live.active), list(b.live.active), s.most_held, list(s.owners), s.events,
        if s.first.is_none() { "unknown" } else if a.direct { "direct" } else { "copy" }, if s.broken { " broken=1" } else { "" }
    );
    match &s.event {
        None => l.push_str(" type=none owner=?"),
        Some(e) => {
            let owner = e.owner().map_or("?".into(), |o| o.to_string());
            let _ = write!(l, " type={:#x} size={:#x} id={:#x} holders={} flags={:#x} owner={owner} objects=", e.kind, e.size, e.number, e.holders, e.flags);
            let o: Vec<String> = e.objects.iter().filter(|o| o.owner != 0xffff).map(|o| format!("{}:{}:{:#x}", o.owner, o.kind, o.number)).collect();
            l.push_str(&if o.is_empty() { "-".into() } else { o.join(",") });
            let c: Vec<String> = e.content.iter().map(|w| format!("{w:x}")).collect();
            let _ = write!(l, " content={}", if c.is_empty() { "-".into() } else { c.join(",") });
        }
    }
    l
}

impl Diag {
    /// Books the time since the frame before on what that one waited for, then begins this frame. Returns the finished lines.
    fn step(&mut self, now: Instant, work: f64, f: Frame, state: Option<State>) -> Vec<String> {
        let mut lines = Vec::new();
        let clock = f64::from_bits(CLOCK.load(Relaxed));
        self.totals.moves_ms += f32::from_bits(MOVED.swap(0, Relaxed)) as f64 * 1e3;
        if let Some((then, wait, sped)) = self.before {
            let ms = now.duration_since(then).as_secs_f64() * 1e3;
            self.totals.ms[wait as usize] += ms;
            self.totals.frames += 1;
            if let Some((_, _, frames)) = &mut self.phase {
                frames.push((ms as f32, work as f32));
            }
            self.totals.sped_ms += if sped { ms } else { 0.0 };
            if let (Wait::Held, Some(s)) = (wait, &mut self.stretch) {
                s.ms += ms;
            }
        }
        self.before = Some((now, f.wait, f.sped));
        let began = *self.began.get_or_insert(now);
        if self.phase.as_ref().is_none_or(|p| p.1 != f.wait) {
            let done = self.phase.replace((now, f.wait, Vec::new()));
            lines.extend(done.map(|(at, wait, frames)| phase_line(began, at, wait, &frames)));
        }
        let event = f.queue.held.first().or(f.queue.first.as_ref()).cloned();
        let key = event.as_ref().map_or((0, 0), |e| (e.kind, e.number));
        if f.wait != Wait::Held || self.stretch.as_ref().is_some_and(|s| s.key != key) {
            lines.extend(self.stretch.take().map(|s| held_line(&s)));
        }
        // While Game Core works, its state is not read: the turn stays the one before.
        if let Some(turn) = state.map(|s| s.turn) {
            if let Some(old) = self.turn.filter(|t| *t != turn) {
                let t = std::mem::replace(&mut self.totals, Totals { clock, ..Default::default() });
                lines.push(format!(
                    "evdiag turn turn={old} total={:.1} busy={:.1} busy_held={:.1} held={:.1} other={:.1} frames={} sped_ms={:.1} scenery_ms={:.1} moves_ms={:.1}",
                    t.ms.iter().sum::<f64>(), t.ms[0], t.ms[1], t.ms[2], t.ms[3], t.frames, t.sped_ms, (clock - t.clock) * 1e3, t.moves_ms
                ));
            }
            self.turn = Some(turn);
        }
        if f.wait == Wait::Held {
            let own = f.own.unwrap_or(true);
            let s = self.stretch.get_or_insert_with(|| Stretch {
                key, event, first: state, last: state, own: (own, own), ms: 0.0, frames: 0, own_frames: 0, sped: 0, most_held: 0, owners: 0, events: 0, broken: false,
            });
            s.last = state;
            s.own.1 = own;
            s.frames += 1;
            s.own_frames += own as u32;
            s.sped += f.sped as u32;
            s.most_held = s.most_held.max(f.queue.held.len());
            s.events = s.events.max(f.queue.events);
            s.owners |= f.queue.held.iter().filter_map(Event::owner).fold(0, |m, o| m | 1 << o);
            s.broken |= f.queue.broken;
        }
        lines
    }
}

/// Length of the main thread's work in the last frame, in microseconds.
static WORK: AtomicU64 = AtomicU64::new(0);

/// The view's clock, which the scenery follows (f64 as bits), and the most seconds that a move got this frame (f32 as bits).
static CLOCK: AtomicU64 = AtomicU64::new(0);
static MOVED: AtomicU32 = AtomicU32::new(0);

pub fn view_clock(clock: f64) {
    CLOCK.store(clock.to_bits(), Relaxed);
}

pub fn moved(seconds: f32) {
    if seconds > f32::from_bits(MOVED.load(Relaxed)) {
        MOVED.store(seconds.to_bits(), Relaxed);
    }
}

/// The same, in ms.
pub fn work() -> f64 {
    WORK.load(Relaxed) as f64 / 1e3
}

pub fn worked(since: Instant) {
    WORK.store(since.elapsed().as_micros() as u64, Relaxed);
}

/// After a try to ask for the next player while events are in play: whether it went out, what is in play and what waits.
/// One line for each request, and for each change of a wait.
pub fn asked(out: bool, ours: &Queue, waiting: &Queue) {
    static LAST: Mutex<String> = Mutex::new(String::new());
    let Ok(mut last) = LAST.try_lock() else { return };
    let brief = |e: &Event| {
        let units: Vec<String> = e.objects.iter().filter(|o| o.owner != 0xffff).map(|o| format!("{}:{}:{:x}", o.owner, o.kind, o.number)).collect();
        format!("{:#x}/{:#x}/{}", e.kind, e.flags, units.join("+"))
    };
    let held: Vec<String> = ours.held.iter().map(brief).collect();
    let l = format!("evdiag asked={} held={} waiting={}:{}", out as u8, held.join(","), waiting.events, waiting.held.first().or(waiting.first.as_ref()).map_or("-".into(), brief));
    if out || *last != l {
        log(&l);
    }
    *last = l;
}

/// Events in play: since when. One line for each at its end, with its whole length.
#[derive(Default)]
struct Lives(Vec<(Event, Instant)>);

impl Lives {
    fn step(&mut self, now: Instant, held: &[Event]) -> Vec<String> {
        let mut lines = Vec::new();
        self.0.retain(|(e, since)| {
            let on = held.iter().any(|h| (h.kind, h.number) == (e.kind, e.number));
            if !on {
                let objects: Vec<String> = e.objects.iter().filter(|o| o.owner != 0xffff).map(|o| format!("{}:{}:{:x}", o.owner, o.kind, o.number)).collect();
                lines.push(format!("evdiag life ms={:.1} type={:#x} flags={:#x} objects={}", now.duration_since(*since).as_secs_f64() * 1e3, e.kind, e.flags, objects.join(",")));
            }
            on
        });
        for h in held {
            if !self.0.iter().any(|(e, _)| (h.kind, h.number) == (e.kind, e.number)) {
                self.0.push((h.clone(), now));
            }
        }
        lines
    }
}

static LIVES: Mutex<Lives> = Mutex::new(Lives(Vec::new()));

/// Called in every frame, before the game's own function.
pub fn lives(held: &[Event]) {
    if let Ok(mut l) = LIVES.try_lock() {
        l.step(Instant::now(), held).iter().for_each(|l| log(l));
    }
}

static DIAG: Mutex<Option<Diag>> = Mutex::new(None);

/// Called by the hook in every frame, before the game's own function.
pub unsafe fn record(f: Frame) {
    let Ok(mut diag) = DIAG.try_lock() else { return };
    let d = diag.get_or_insert_with(Diag::default);
    let state = match f.wait {
        Wait::Held => state(&mut d.known, true),
        Wait::Other => state(&mut d.known, false),
        _ => None,
    };
    for l in d.step(Instant::now(), WORK.load(Relaxed) as f64 / 1e3, f, state) {
        log(&l);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::time::Duration;

    pub fn event(kind: u32, number: u32, holders: u32, owner: u32, size: usize) -> Vec<u32> {
        let mut e = vec![0; size / 4];
        (e[0], e[1], e[2], e[0x11]) = (size as u32, kind, number, holders);
        for i in 0..5 {
            (e[6 + 2 * i], e[7 + 2 * i]) = (0xffff, u32::MAX);
        }
        (e[6], e[7]) = (0x1_0000 | owner, 0x47001e);
        e
    }

    #[test]
    fn events_are_read_within_their_bounds() {
        let mut w = event(0x17, 1, 0, 3, 0x80);
        w.extend(event(0x18, 2, 1, 4, 0x70));
        w.extend(event(0x999, 3, 2, 0xffff, 0x50));
        let q = parse(&w);
        assert_eq!((q.events, q.held.len(), q.broken, q.first.as_ref().unwrap().kind), (3, 2, false, 0x17));
        assert_eq!((q.held[0].kind, q.held[0].owner(), q.held[0].objects[0].number), (0x18, Some(4), 0x47001e));
        assert_eq!((q.held[1].owner(), q.held[1].content.len()), (None, 0));
        // Sizes that cannot be.
        for size in [0, 4, 0x4c, 0x51, 0x74, u32::MAX] {
            let mut w = event(0x18, 2, 1, 4, 0x70);
            w[0] = size;
            let q = parse(&w);
            assert!(q.broken && q.held.is_empty(), "{size:#x}");
        }
        assert_eq!(parse(&[]).events, 0);
    }

    #[test]
    fn the_whole_length_of_an_event() {
        let (mut l, t) = (Lives::default(), Instant::now());
        let held = |numbers: &[u32]| parse(&numbers.iter().flat_map(|n| event(0x18, *n, 1, 4, 0x70)).collect::<Vec<_>>()).held;
        assert!(l.step(t, &held(&[1, 2])).is_empty());
        assert!(l.step(t + Duration::from_millis(100), &held(&[2, 1, 3])).is_empty());
        assert_eq!(l.step(t + Duration::from_millis(250), &held(&[3])), ["evdiag life ms=250.0 type=0x18 flags=0x0 objects=4:1:47001e"; 2]);
        assert_eq!(l.step(t + Duration::from_millis(300), &[]), ["evdiag life ms=200.0 type=0x18 flags=0x0 objects=4:1:47001e"]);
    }

    #[test]
    fn time_goes_to_what_was_awaited() {
        let mut d = Diag::default();
        // The lines of the phases apart: they come as well.
        let mut phases = Vec::new();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut step = |d: &mut Diag, ms, f, s| {
            let (p, l): (Vec<_>, Vec<_>) = d.step(at(ms), 2.0, f, s).into_iter().partition(|l| l.contains("evdiag phase"));
            phases.extend(p);
            l
        };
        let state = |turn| Some(State { turn, live: Players { local: 0, active: 0b10 }, copy: Players { local: 0, active: 1 }, direct: false, own: false });
        let held = |number, own| Frame { wait: Wait::Held, own: Some(own), queue: parse(&event(0x18, number, 1, 4, 0x70)), sped: !own };
        let other = || Frame { wait: Wait::Other, own: None, queue: Queue::default(), sped: false };
        assert!(step(&mut d, 0, held(7, true), state(5)).is_empty());
        assert!(step(&mut d, 16, held(7, false), state(5)).is_empty());
        let l = step(&mut d, 32, held(8, true), state(5));
        assert_eq!(l.len(), 1);
        for part in ["evdiag held turn=5 ms=32.0 frames=2 own=1>0 own_frames=1 sped=1 local=0/0 copy=0>0 live=1>1", " type=0x18 ", " owner=4 objects=4:1:0x47001e "] {
            assert!(l[0].contains(part), "{part} in {}", l[0]);
        }
        let busy = Frame { wait: Wait::Busy, own: None, queue: Queue::default(), sped: false };
        assert_eq!(step(&mut d, 42, busy, None).len(), 1);
        assert!(step(&mut d, 142, other(), state(5)).is_empty());
        assert_eq!(step(&mut d, 145, other(), state(6)), ["evdiag turn turn=5 total=145.0 busy=100.0 busy_held=0.0 held=42.0 other=3.0 frames=5 sped_ms=16.0 scenery_ms=0.0 moves_ms=0.0"]);
        assert_eq!(phases, ["evdiag phase t=0.0 wait=Held ms=42.0 work=6.0 n=3 frames=16.0/2.0,16.0/2.0,10.0/2.0", "evdiag phase t=42.0 wait=Busy ms=100.0 work=2.0 n=1 frames=100.0/2.0"]);
    }
}
