//! The queue of events and the players' turns, as `slow_log` reads them. Only reads the game.
//!
//! An event: size +0, type +4, number +8, five objects from +0x18 on, holders +0x44, flags +0x48, content from +0x50 on.
//! An object is {owner u16, kind u16, number i32}, owner 0xffff: none. Kind 1 is a unit.

use super::super::{dladdr, DlInfo};
use super::{image, read, GAME};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

/// In GameCore_XP2: vtable of the exported Game, pointer to the live state.
const GAME_VTABLE: usize = 0x12c_06a8;
const STATE: usize = 0x139_0218;
/// In the live state: the number of the turn.
const GAME_TURN: usize = 0xc8;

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
    pub events: usize,
    pub held: Vec<Event>,
    /// The first event, if none has a holder.
    pub first: Option<Event>,
    /// A size that cannot be: the rest was not read.
    pub broken: bool,
}

/// The events in `words`. Follows no pointer; stops at a size that does not fit.
pub fn parse(words: &[u32]) -> Queue {
    let mut q = Queue::default();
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
        return Queue { broken: bytes != 0, ..Default::default() };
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
    let mut info: DlInfo = std::mem::zeroed();
    if dladdr(vtable as *const _, &mut info) == 0 || info.dli_fbase as usize + GAME_VTABLE != vtable {
        return 0;
    }
    info.dli_fbase as usize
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
    let live: usize = read(known.1 + STATE);
    if live == 0 {
        return None;
    }
    let all: usize = read(live + 0x248);
    let mut s = State { turn: read(live + GAME_TURN), ..Default::default() };
    if all != 0 {
        let (local, objects): (i32, usize) = (read(all + 0x2da8), read(all + 0x20));
        let player: usize = if objects != 0 && (0..64).contains(&local) { read(objects + 8 * local as usize) } else { 0 };
        s.own = player == 0 || read::<u8>(player + 0x290) != 0;
    }
    if all != 0 && with_players {
        s.live = Players { local: read(all + 0x2da8), active: players(all + 0x2b48, all + 0x20, 0x290) };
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

/// Length of the main thread's work in the last frame, in microseconds.
static WORK: AtomicU64 = AtomicU64::new(0);

/// The same, in ms.
pub fn work() -> f64 {
    WORK.load(Relaxed) as f64 / 1e3
}

pub fn worked(since: Instant) {
    WORK.store(since.elapsed().as_micros() as u64, Relaxed);
}

#[cfg(test)]
pub mod tests {
    use super::*;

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
}
