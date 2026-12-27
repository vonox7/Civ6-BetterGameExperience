//! What Windows (reseau.rs) and macOS (macos_reseau.rs) share around the rule: the one rule of the
//! process, its clock, the log, and the notes for `partie.lua`.

use super::regle::{Event, Out, Rule, System};
use super::{log, random};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// Both hooks are in place.
pub static ON: AtomicBool = AtomicBool::new(false);
static RULE: Mutex<Rule> = Mutex::new(Rule::new(System { random, is_local }));
/// Kind, link, when; read by `partie.lua`. Bounded: nobody reads them outside a match.
static NOTES: Mutex<Vec<(char, u32, u64)>> = Mutex::new(Vec::new());
const MAX_NOTES: usize = 16;
/// A note that no match has read by then belongs to an earlier one.
const NOTE_MS: u64 = 120_000;
/// New addresses of a link already told, and when: both sides of one change are one message.
static MOVES: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());
const SAME_MOVE_MS: u64 = 10_000;

pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// An address of this machine? Only such a one can be bound.
fn is_local(ip: [u8; 4]) -> bool {
    std::net::UdpSocket::bind((std::net::Ipv4Addr::from(ip), 0)).is_ok()
}

/// Runs the rule; what it wants to send is sent by the caller, without the lock.
pub fn with<T>(f: impl FnOnce(&mut Rule, u64) -> T) -> (T, Vec<Out>) {
    let mut r = RULE.lock().unwrap_or_else(|e| e.into_inner());
    let result = f(&mut r, now_ms());
    let (out, events) = (r.take_out(), r.take_events());
    drop(r);
    for e in events {
        note(e);
    }
    (result, out)
}

/// The time goes on without a packet too.
pub fn tick() -> Vec<Out> {
    with(|r, now| r.tick(now)).1
}

/// No address in the log: it goes into the bug reports.
fn note(e: Event) {
    let s = |ms: u64| ms as f64 / 1000.0;
    let (kind, link) = match e {
        Event::Ready(l) => return log(&format!("network change: link {l}: keys exchanged")),
        Event::Back(l, ms) => return log(&format!("network change: link {l}: heard again after {:.1} s, at the same address", s(ms))),
        Event::Silent(l) => {
            log(&format!("network change: link {l}: nothing has arrived for 20 s"));
            ('S', l)
        }
        Event::PeerMoved(l, ms) => {
            log(&format!("network change: link {l}: the other side has a new address, taken over after {:.1} s of silence", s(ms)));
            ('G', l)
        }
        Event::SelfMoved(l, ms) => {
            log(&format!("network change: link {l}: the other side takes our new address, after {:.1} s of silence", s(ms)));
            ('M', l)
        }
    };
    let now = now_ms();
    if kind != 'S' {
        let mut moves = MOVES.lock().unwrap_or_else(|e| e.into_inner());
        moves.retain(|m| now.saturating_sub(m.1) < SAME_MOVE_MS);
        if moves.iter().any(|m| m.0 == link) {
            return;
        }
        moves.push((link, now));
    }
    let mut notes = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    if notes.len() >= MAX_NOTES {
        notes.remove(0);
    }
    notes.push((kind, link, now));
}

/// The notes since the last call for `partie.lua`: "S|player" (nothing for 20 s), "G|player" (new
/// address of that player, the match goes on), "M|player" (that player takes our new address),
/// separated by ";". Player -1: not known. On the game's main thread, as `player_of` reads its tables.
pub fn notes(player_of: impl Fn(u32) -> Option<i32>) -> String {
    let taken = std::mem::take(&mut *NOTES.lock().unwrap_or_else(|e| e.into_inner()));
    let now = now_ms();
    let fresh = taken.iter().filter(|n| now.saturating_sub(n.2) < NOTE_MS);
    fresh.map(|&(kind, link, _)| format!("{kind}|{}", player_of(link).unwrap_or(-1))).collect::<Vec<_>>().join(";")
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_for_the_interface() {
        for e in [Event::Ready(5), Event::Silent(5), Event::PeerMoved(5, 1), Event::SelfMoved(5, 1), Event::SelfMoved(6, 1), Event::Back(5, 1)] {
            note(e);
        }
        let read = || notes(|c| (c == 5).then_some(2));
        assert_eq!(read(), "S|2;G|2;M|-1", "one message for one change");
        assert_eq!(read(), "");
        (0..100).for_each(|_| note(Event::Silent(5)));
        assert_eq!(read().split(';').count(), MAX_NOTES);
    }

    #[test]
    fn addresses_of_this_machine() {
        assert!(is_local([127, 0, 0, 1]));
        assert!(!is_local([192, 0, 2, 1]), "an address for documentation");
    }

    #[test]
    fn random_bytes() {
        let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
        assert!(random(&mut a) && random(&mut b) && a != b);
    }
}
