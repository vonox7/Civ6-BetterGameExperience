//! Tests of reseau_regle.rs: two or three players over a made-up network that can move them.

use super::*;
use std::cell::Cell;

const A: Addr = Addr { ip: [192, 168, 0, 10], port: 62056 };
const B: Addr = Addr { ip: [192, 168, 0, 20], port: 62056 };
const A2: Addr = Addr { ip: [10, 9, 9, 1], port: 62056 };
const B2: Addr = Addr { ip: [10, 9, 9, 2], port: 62056 };
const STRANGER: Addr = Addr { ip: [10, 6, 6, 6], port: 62056 };
const S: u32 = 0x1234;

thread_local!(static SEED: Cell<u64> = const { Cell::new(1) });

fn random(out: &mut [u8]) -> bool {
    for b in out {
        SEED.with(|s| s.set(s.get().wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)));
        *b = (SEED.with(Cell::get) >> 33) as u8;
    }
    true
}

fn rule() -> Rule {
    Rule::new(System { random, is_local: |_| false })
}

fn local_rule() -> Rule {
    Rule::new(System { random, is_local: |_| true })
}

/// An ENet datagram: a number as its content.
fn packet(session: u32, now: u64, n: u32) -> Vec<u8> {
    let mut b = session.to_le_bytes().to_vec();
    b.extend((SENT_TIME | 1).to_be_bytes());
    b.extend((now as u16).to_be_bytes());
    b.extend(n.to_le_bytes());
    b
}

fn request(session: u32) -> Vec<u8> {
    let mut b = session.to_le_bytes().to_vec();
    b.extend((SENT_TIME | NO_PEER).to_be_bytes());
    b.extend([0, 0, 0x82, 0xff, 0, 1]);
    b
}

struct Player {
    rule: Option<Rule>,
    /// Where its packets come from.
    at: Addr,
    /// Addresses at which it is reached.
    reached: Vec<Addr>,
    /// What its ENet believes of the other side.
    peer: Addr,
    got: Vec<u32>,
    dropped: usize,
    events: Vec<Event>,
    sent: u32,
}

struct Net {
    now: u64,
    p: [Player; 2],
    /// Everything that travelled: from, to, bytes.
    seen: Vec<(Addr, Addr, Vec<u8>)>,
    /// Datagrams of BGE of this kind get lost.
    lost: u8,
    /// Travel time, and what is on its way: when, to whom, from, bytes.
    delay: u64,
    way: Vec<(u64, usize, Addr, Vec<u8>)>,
}

impl Net {
    fn new(a: Option<Rule>, b: Option<Rule>) -> Net {
        let player = |rule, at, peer| Player { rule, at, reached: vec![at], peer, got: vec![], dropped: 0, events: vec![], sent: 0 };
        let mut net = Net { now: 100_000, p: [player(a, A, B), player(b, B, A)], seen: vec![], lost: 0, delay: 0, way: vec![] };
        net.game(1, request(S));
        net
    }

    /// The game of player i sends.
    fn game(&mut self, i: usize, bytes: Vec<u8>) {
        let to = self.p[i].peer;
        let to = match &mut self.p[i].rule {
            Some(r) => r.send(self.now, 7, to, [&bytes[..8], &bytes[8..]].into_iter()),
            None => to,
        };
        self.travel(i, to, bytes);
        self.flush(i);
    }

    fn travel(&mut self, i: usize, to: Addr, bytes: Vec<u8>) {
        let from = if to.ip == [127, 0, 0, 1] { Addr { ip: to.ip, port: self.p[i].at.port } } else { self.p[i].at };
        self.seen.push((from, to, bytes.clone()));
        let lost = bytes[4..6] == [0x7f, 0xfe] && bytes[10] == self.lost;
        if !lost && self.p[1 - i].reached.contains(&to) {
            if self.delay == 0 {
                self.arrive(1 - i, from, bytes);
            } else {
                self.way.push((self.now + self.delay, 1 - i, from, bytes));
            }
        }
    }

    fn arrive(&mut self, i: usize, from: Addr, bytes: Vec<u8>) {
        let shown = match &mut self.p[i].rule {
            Some(r) => r.receive(self.now, 7, from, &bytes),
            None => Received::Game(from),
        };
        if let Received::Game(from) = shown {
            let p = &mut self.p[i];
            let n = u16::from_be_bytes([bytes[4], bytes[5]]) & 0x7fff;
            if n == 1 && from.ip == p.peer.ip {
                p.peer = from;
                p.got.push(u32::from_le_bytes(bytes[8..12].try_into().unwrap()));
            } else if n != NO_PEER {
                p.dropped += 1;
            }
        }
        self.flush(i);
    }

    fn flush(&mut self, i: usize) {
        let Some(r) = &mut self.p[i].rule else { return };
        self.p[i].events.extend(r.take_events());
        for o in r.take_out() {
            assert_eq!(o.socket, 7);
            self.travel(i, o.to, o.bytes);
        }
    }

    /// Both games send every 0.5 s and look for packets every 10 ms.
    fn run(&mut self, ms: u64) {
        let end = self.now + ms;
        while self.now < end {
            self.now += 10;
            let (there, still) = std::mem::take(&mut self.way).into_iter().partition(|w| w.0 <= self.now);
            self.way = still;
            let there: Vec<_> = there;
            there.into_iter().for_each(|(_, i, from, b)| self.arrive(i, from, b));
            for i in 0..2 {
                if self.now % 500 == 0 {
                    self.p[i].sent += 1;
                    let b = packet(S, self.now, self.p[i].sent);
                    self.game(i, b);
                }
                if let Some(r) = &mut self.p[i].rule {
                    r.tick(self.now);
                }
                self.flush(i);
            }
        }
    }

    fn moves(&mut self, i: usize, to: Addr, old_works: bool) {
        let old = self.p[i].at;
        self.p[i].at = to;
        self.p[i].reached = if old_works { vec![to, old] } else { vec![to] };
    }

    /// Both have everything the other ever sent.
    fn complete(&self) -> bool {
        (0..2).all(|i| (1..=self.p[1 - i].sent).all(|n| self.p[i].got.contains(&n)))
    }

    fn moved(&self, i: usize) -> usize {
        self.p[i].events.iter().filter(|e| matches!(e, Event::PeerMoved(..))).count()
    }
}

#[test]
fn healthy_match_is_left_alone() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(120_000);
    assert!(n.complete());
    assert_eq!((n.p[0].dropped, n.p[1].dropped), (0, 0));
    for p in &n.p {
        assert_eq!(p.events, [Event::Ready(S)]);
        assert_eq!(p.got.len(), 240, "nothing twice");
    }
    let mine = n.seen.iter().filter(|(_, _, b)| b[4..6] == [0x7f, 0xfe]).count();
    assert!(mine <= 6, "{mine} datagrams of BGE");
}

#[test]
fn one_side_moves() {
    for (i, new) in [(0, A2), (1, B2)] {
        for old_works in [false, true] {
            let mut n = Net::new(Some(rule()), Some(rule()));
            n.run(10_000);
            n.moves(i, new, old_works);
            n.run(5_500);
            assert!(n.complete(), "player {i}, old address works: {old_works}");
            assert_eq!((n.moved(1 - i), n.moved(i)), (1, 0));
            assert!(n.p[i].events.iter().any(|e| matches!(e, Event::SelfMoved(..))));
            n.run(60_000);
            assert!(n.complete());
            // And back again.
            n.moves(i, [A, B][i], false);
            n.run(5_500);
            assert!(n.complete());
            assert!(!n.p.iter().any(|p| p.events.iter().any(|e| matches!(e, Event::Silent(_)))));
        }
    }
}

/// Both games on one machine that changes its address: only 127.0.0.1 is left.
#[test]
fn the_machine_of_both_moves() {
    let here = |a: Addr| Addr { ip: [127, 0, 0, 1], port: a.port };
    let mut n = Net::new(Some(local_rule()), Some(local_rule()));
    // Two ports, as two games of one machine have.
    let (a, b) = (A, Addr { port: 62057, ..A });
    (n.p[1].at, n.p[1].reached, n.p[0].peer) = (b, vec![b, here(b)], b);
    n.p[1].peer = a;
    n.p[0].reached = vec![a, here(a)];
    n.game(1, request(S));
    n.run(10_000);
    assert!(n.complete());
    n.p[0].reached = vec![here(a)];
    n.p[1].reached = vec![here(b)];
    n.run(5_500);
    assert!(n.complete());
    assert_eq!((n.moved(0), n.moved(1)), (1, 1));
}

/// The greeting arrives over two ways, and the way back works on one only (run 1227-202908: 127.0.0.1
/// and the new address): the challenge of one must not replace the other's.
#[test]
fn two_ways_there_one_back() {
    let here = Addr { ip: [127, 0, 0, 1], port: B.port };
    let mut n = Net::new(Some(local_rule()), Some(local_rule()));
    n.p[0].reached = vec![A, Addr { ip: here.ip, port: A.port }];
    n.run(10_000);
    n.moves(1, B2, false);
    n.delay = 20;
    n.run(5_500);
    assert_eq!(n.moved(0), 1);
    n.delay = 0;
    n.run(100);
    assert!(n.complete());
}

/// Run 1227-202908: both games on one machine move to 127.0.0.1, then packets of a leave from another
/// address, its old one still works, and 127.0.0.1 works from a to b only. The greeting over that side
/// way must not count as hearing a, whose game speaks from elsewhere.
#[test]
fn a_side_way_is_not_the_way_of_the_game() {
    let here = |a: Addr| Addr { ip: [127, 0, 0, 1], port: a.port };
    let (a, b) = (A, Addr { port: 62057, ..A });
    let mut n = Net::new(Some(local_rule()), Some(local_rule()));
    (n.p[1].at, n.p[1].reached, n.p[0].peer) = (b, vec![b, here(b)], b);
    n.p[0].reached = vec![a, here(a)];
    n.game(1, request(S));
    n.run(10_000);
    n.p[0].reached = vec![here(a)];
    n.p[1].reached = vec![here(b)];
    n.run(6_000);
    assert!(n.complete());
    n.delay = 20;
    n.p[0].at = A2;
    n.p[0].reached = vec![a, A2];
    n.p[1].reached = vec![b, here(b)];
    n.run(6_500);
    n.delay = 0;
    n.run(100);
    assert!(n.complete());
    // And the old address is back, 127.0.0.1 stays dead.
    n.p[0].at = a;
    n.p[0].reached = vec![a];
    n.run(6_500);
    assert!(n.complete());
}

#[test]
fn both_move_at_once_only_the_message() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    n.moves(0, A2, false);
    n.moves(1, B2, false);
    n.run(60_000);
    assert!(!n.complete());
    for i in 0..2 {
        assert_eq!(n.p[i].events, [Event::Ready(S), Event::Silent(S)], "said once");
    }
}

#[test]
fn a_player_without_bge() {
    for (without, i, new) in [(0, 0, A2), (0, 1, B2), (1, 0, A2), (1, 1, B2)] {
        let rules = [0, 1].map(|p| (p != without).then(rule));
        let [a, b] = rules;
        let mut n = Net::new(a, b);
        n.run(30_000);
        assert!(n.complete());
        let tokens = n.seen.iter().filter(|(_, _, b)| b[4..6] == [0x7f, 0xfe]).count();
        assert_eq!(tokens, TOKEN_TRIES as usize);
        n.moves(i, new, false);
        n.run(60_000);
        // As without BGE, with the message on the side that has it.
        assert_eq!(n.p[1 - without].events, [Event::Silent(S)]);
        let got = n.p[1 - without].got.len();
        n.moves(i, [A, B][i], false);
        n.run(1_000);
        assert!(n.p[1 - without].got.len() > got);
    }
}

/// The same content is sent again with a sending time that fits: ENet measures with it.
#[test]
fn sent_again_with_a_new_time() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    n.moves(0, A2, false);
    let from = n.seen.len();
    n.run(6_000);
    let mut first = std::collections::HashMap::new();
    let mut again = 0;
    for (_, to, b) in &n.seen[from..] {
        if b[4..6] == [0x80, 1] && to.ip == B.ip {
            let time = u16::from_be_bytes([b[6], b[7]]);
            if let Some(t) = first.insert(b[8..12].to_vec(), time) {
                assert!(time.wrapping_sub(t) > 0 && time.wrapping_sub(t) < 6_000);
                again += 1;
            }
        }
    }
    assert!(again > 0);
}

#[test]
fn a_stranger_moves_nothing() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    let old: Vec<_> = n.seen.iter().filter(|(_, to, _)| *to == B).cloned().collect();
    // Player a is gone, the stranger sends whatever a ever sent, and what it can make up.
    n.p[0].rule = None;
    n.p[0].at = A2;
    n.p[0].reached = vec![];
    for round in 0..40 {
        n.now += 500;
        let now = n.now;
        n.game(1, packet(S, now, 99_999));
        for (_, _, b) in &old {
            n.arrive(1, STRANGER, b.clone());
        }
        for kind in 0..8u8 {
            for len in [0, 9, 12, 16, 33, 41, 44, 48, 200] {
                let mut b = S.to_le_bytes().to_vec();
                b.extend(BGE_PEER.to_be_bytes());
                b.extend(MARK);
                b.push(kind);
                b.extend(vec![round; len]);
                n.arrive(1, STRANGER, b);
            }
        }
    }
    assert_eq!(n.moved(1), 0);
    assert!(n.seen.iter().all(|(_, to, _)| *to != STRANGER), "nothing is ever sent to the stranger");
}

/// A true hello read on the way and sent again from elsewhere: a challenge, which only a can answer.
#[test]
fn a_repeated_hello_moves_nothing() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    n.p[1].reached = vec![]; // b hears nothing any more
    let from = n.seen.len();
    n.run(4_000);
    let hello = n.seen[from..].iter().find(|(f, _, b)| *f == A && b[4..6] == [0x7f, 0xfe]).unwrap().2.clone();
    n.p[0].reached = vec![];
    n.arrive(1, STRANGER, hello.clone());
    let challenge = n.seen.iter().rev().find(|(_, to, _)| *to == STRANGER).unwrap().2.clone();
    assert_eq!(challenge[10], CHALLENGE);
    n.arrive(1, STRANGER, challenge); // thrown back
    n.arrive(1, STRANGER, hello.clone());
    n.run(1_000);
    n.arrive(1, STRANGER, hello);
    assert_eq!(n.moved(1), 0);
    assert_eq!(n.seen.iter().filter(|(_, to, _)| *to == STRANGER).count(), 1, "a used hello is ignored");
}

/// The right answer from another address than the challenged one, or too late.
#[test]
fn a_late_answer_moves_nothing() {
    for late in [false, true] {
        let mut n = Net::new(Some(rule()), Some(rule()));
        n.run(10_000);
        n.moves(0, A2, false);
        n.lost = ANSWER;
        let from = n.seen.len();
        while !n.seen[from..].iter().any(|(_, _, b)| b[4..6] == [0x7f, 0xfe] && b[10] == ANSWER) {
            n.run(10);
        }
        n.lost = 0;
        let answer = n.seen.pop().unwrap().2;
        if late {
            n.p[0].rule = None;
            n.run(CHALLENGE_MS);
            n.arrive(1, A2, answer);
            assert_eq!(n.moved(1), 0);
        } else {
            n.arrive(1, STRANGER, answer.clone());
            assert_eq!(n.moved(1), 0);
            n.arrive(1, A2, answer.clone());
            assert_eq!(n.moved(1), 1);
            n.arrive(1, A2, answer);
            assert_eq!(n.moved(1), 1, "an answer counts once");
        }
    }
}

/// While the known address is heard, nobody takes its place, not even with the key.
#[test]
fn no_move_while_the_known_address_speaks() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    let hello = n.p[0].rule.as_mut().unwrap().links[0].hello(false, true).unwrap();
    n.arrive(1, A2, hello);
    n.run(1_000);
    assert_eq!(n.moved(1), 0);
    assert!(n.seen.iter().all(|(_, to, _)| *to != A2));
}

/// Any datagram of BGE can get lost for a while.
#[test]
fn lost_datagrams_only_delay() {
    for kind in [HELLO, CHALLENGE, ANSWER, OVER] {
        let mut n = Net::new(Some(rule()), Some(rule()));
        n.run(10_000);
        n.moves(1, B2, false);
        n.lost = kind;
        n.run(if kind == OVER { 3_200 } else { 9_000 });
        n.lost = 0;
        n.run(1_500);
        assert_eq!(n.moved(0), 1, "kind {kind}");
        assert!(n.complete(), "kind {kind}");
    }
}

#[test]
fn a_new_session_id_starts_anew() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    let old = n.p[0].rule.as_ref().unwrap().links[0].key;
    // The same session ID again (the game's `rand()` may repeat itself): the old key is gone.
    n.now += 10;
    n.game(1, request(S));
    assert_eq!(n.p[1].rule.as_ref().unwrap().links.len(), 1);
    assert!(n.p[1].rule.as_ref().unwrap().links[0].key.is_none());
    // Another one: another link, and the old one is forgotten once the game no longer uses it.
    n.game(1, request(77));
    for _ in 0..200 {
        n.now += 500;
        let now = n.now;
        for i in 0..2 {
            n.game(i, packet(77, now, 5));
        }
    }
    for p in &n.p {
        let links = &p.rule.as_ref().unwrap().links;
        assert_eq!(links.iter().map(|l| l.session).collect::<Vec<_>>(), [77]);
        assert!(links[0].key.is_some() && links[0].key != old);
    }
}

/// A closed link: the game stops sending. At most one short search, no message.
#[test]
fn a_closed_link_is_quiet() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    let from = n.seen.len();
    for _ in 0..9_000 {
        n.now += 10;
        let now = n.now;
        for i in 0..2 {
            n.p[i].rule.as_mut().unwrap().tick(now);
            n.flush(i);
        }
    }
    assert!(n.seen.len() - from <= 60, "{}", n.seen.len() - from);
    for p in &n.p {
        assert!(!p.events.iter().any(|e| matches!(e, Event::Silent(_))));
        assert!(p.rule.as_ref().unwrap().links.is_empty());
    }
}

/// ENet's repeats get rarer the longer it lasts: the link still counts as wanted.
#[test]
fn a_long_interruption_with_rare_repeats() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    n.moves(0, A2, false);
    n.p[1].reached = vec![]; // nothing arrives anywhere at first
    let start = n.now;
    let mut next = 300;
    while n.now < start + 600_000 {
        n.now += 10;
        let now = n.now;
        for i in 0..2 {
            if now - start == next / 10 * 10 {
                n.game(i, packet(S, now, 7));
            }
            n.p[i].rule.as_mut().unwrap().tick(now);
            n.flush(i);
        }
        if now - start == next / 10 * 10 {
            next *= 2;
        }
    }
    n.p[1].reached = vec![B];
    n.run(1_500);
    assert_eq!(n.moved(1), 1);
    assert_eq!(n.p[1].events.iter().filter(|e| matches!(e, Event::Silent(_))).count(), 1);
}

/// A cable pulled out and put back: same address, nothing moves, but what was lost comes at once,
/// also when only one direction was cut.
#[test]
fn the_same_address_comes_back() {
    for cut in [&[0usize][..], &[1], &[0, 1]] {
        let mut n = Net::new(Some(rule()), Some(rule()));
        n.run(10_000);
        cut.iter().for_each(|&i| n.p[i].reached.clear());
        n.run(30_000);
        assert!(!n.complete());
        cut.iter().for_each(|&i| n.p[i].reached = vec![[A, B][i]]);
        n.run(1_500);
        assert!(n.complete(), "{cut:?}");
        for p in &n.p {
            assert!(!p.events.iter().any(|e| matches!(e, Event::PeerMoved(..) | Event::SelfMoved(..))), "no new address");
        }
        let seen = n.seen.len();
        n.run(10_000);
        assert!(n.seen.len() - seen < 60, "quiet again");
    }
}

/// The game waits for an answer and is quiet itself between its rare repeats, as ENet is: what was lost
/// comes when the way is free, not at its next repeat.
#[test]
fn a_quiet_game_gets_what_was_lost() {
    for moves in [false, true] {
        let mut n = Net::new(Some(rule()), Some(rule()));
        n.run(10_000);
        n.p[0].reached.clear();
        n.p[1].reached.clear();
        let start = n.now;
        for ms in (10..=40_000).step_by(10) {
            n.now = start + ms;
            for i in 0..2 {
                if [500, 1_000, 2_000, 4_000, 8_000, 16_000].contains(&ms) {
                    let b = packet(S, start + ms, 1_000 + i as u32);
                    n.game(i, b);
                }
                n.p[i].rule.as_mut().unwrap().tick(start + ms);
                n.flush(i);
            }
            if ms == 30_000 {
                n.p[1].reached = vec![B];
                n.p[0].reached = vec![A];
                if moves {
                    n.moves(0, A2, false);
                }
            }
            if ms == 32_000 {
                assert!(n.p[0].got.contains(&1_001) && n.p[1].got.contains(&1_000), "moves: {moves}");
            }
        }
        // Then nothing more to say: no endless greetings.
        let seen = n.seen.len();
        for ms in (40_000..100_000).step_by(10) {
            n.now = start + ms;
            for i in 0..2 {
                n.p[i].rule.as_mut().unwrap().tick(start + ms);
                n.flush(i);
            }
        }
        assert!(n.seen.len() - seen < 20, "{}", n.seen.len() - seen);
    }
}

/// The machine slept: nobody was silent.
#[test]
fn a_pause_is_no_silence() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(10_000);
    n.now += 3_600_000;
    n.run(2_000);
    for p in &n.p {
        assert_eq!(p.events, [Event::Ready(S)]);
    }
}

#[test]
fn memory_is_bounded() {
    let mut r = rule();
    for i in 0..10_000u32 {
        let from = Addr { ip: (i | 0x0a00_0000).to_be_bytes(), port: 1 };
        r.receive(1_000 + i as u64, 7, from, &request(i));
    }
    assert!(r.links.len() <= MAX_LINKS);
    let mut k = Kept::default();
    let big = [5u8; 1400];
    for i in 0..5_000 {
        k.push(i, [&big[..]].into_iter());
    }
    assert!(k.bytes.len() <= KEPT_BYTES && k.list.len() <= KEPT_COUNT);
    assert_eq!(k.copies(5_000, k.first + k.list.len() as u64 - 1, 16).len(), 1);
    assert_eq!(k.copies(5_000, 0, 16).len(), 16, "from the oldest one left");
    k.push(1, [&vec![0u8; KEPT_BYTES + 1][..]].into_iter());
    assert!(k.bytes.len() <= KEPT_BYTES);
}

/// What is not ENet, or not understood, passes unchanged.
#[test]
fn anything_else_passes_unchanged() {
    let mut r = rule();
    for len in 0..64usize {
        for fill in [0u8, 0x7f, 0x80, 0xff] {
            let b = vec![fill; len];
            assert_eq!(r.receive(5_000, 7, A2, &b), Received::Game(A2));
            assert_eq!(r.send(5_000, 7, A2, [&b[..]].into_iter()), A2);
        }
    }
    // A known link on another socket is another link.
    r.receive(5_000, 7, A, &request(S));
    assert_eq!(r.send(5_000, 8, A, [&packet(S, 5_000, 1)[..]].into_iter()), A);
    assert!(r.take_out().is_empty() && r.take_events().is_empty());
}

#[test]
fn only_resets_of_own_datagrams_are_hidden() {
    let mut r = Resets::new();
    assert!(!r.is_mine(1_000), "the game's own");
    r.sent(1_000);
    r.sent(1_100);
    assert!(r.is_mine(1_200) && r.is_mine(1_200));
    assert!(!r.is_mine(1_200), "one error for each datagram");
    r.sent(2_000);
    assert!(!r.is_mine(3_000), "too late to come from it");
    (0..1_000).for_each(|t| r.sent(t));
    assert!(r.0.len() <= 64);
}

#[test]
fn setting() {
    assert!(enabled("") && enabled("reseau_change=on\n"));
    assert!(!enabled("x=1\n reseau_change=off \r\n"));
    assert!(enabled("reseau_change=off\nreseau_change=on"));
}

/// What a healthy match pays for each packet (`cargo test --release -- --nocapture cost`).
#[test]
fn cost() {
    let mut n = Net::new(Some(rule()), Some(rule()));
    n.run(5_000);
    let r = n.p[0].rule.as_mut().unwrap();
    let b = [&packet(S, 1, 1)[..], &[0u8; 1300]].concat();
    let t = std::time::Instant::now();
    for i in 0..200_000u64 {
        r.send(n.now + i / 1000, 7, B, [&b[..]].into_iter());
        r.receive(n.now + i / 1000, 7, B, &b);
    }
    println!("{:.0} ns for a packet sent and one received", t.elapsed().as_nanos() as f64 / 200_000.0);
}
