//! A LAN match survives a changed network address: the rule, shared by Windows (reseau.rs, which
//! says why) and macOS (macos_reseau.rs). No system call here: time, sockets, random bytes and "is
//! this address one of this machine" come from outside.
//!
//! Civ6 speaks ENet in a LAN match and drops, without a word, every packet of a known player that
//! comes from another IP address than before. ENet never gives such a player up either, so the match
//! waits forever. The rule sits between the game and its socket: ENet goes on seeing the old
//! address (`shown`), the packets travel to and from the new one (`actual`).
//!
//! - **Links** are opened by ENet's connection request and known by its session ID and address.
//! - **Key**: both sides send 32 random bytes in a datagram of BGE while the link is new. The key is
//!   the SHA-256 of both. ENet's session ID is 15 bits of `rand()`: it protects nothing.
//! - **Silence** of [`SILENT_MS`]: once a second "I am link X", authenticated and counted, to the
//!   known address, and to 127.0.0.1 if that address was one of this machine.
//! - **Move**: a valid one from another address is answered with a random challenge. Only the right
//!   answer from that same address proves it, and only while one of the two hears nothing. Packets are
//!   taken from every proven address and sent to the last one.
//! - **Again**: after an interruption, with a new address or the same, both sides send once more what
//!   they sent during it, as ENet's own repeats wait up to as long as the interruption was. ENet
//!   sorts out what arrives twice.
//!
//! A datagram of BGE names the peer 0x7ffe, which no game has: a player without BGE ignores it.
//! Whatever is not understood passes unchanged.

use hmac_sha256::{Hash, HMAC};
use std::collections::VecDeque;

pub const SILENT_MS: u64 = 3_000;
const HELLO_MS: u64 = 1_000;
/// The known address must have been silent this long before another one can take its place.
const MOVE_AFTER_MS: u64 = 2_000;
const TELL_MS: u64 = 20_000;
const CHALLENGE_MS: u64 = 3_000;
const MAX_PROVEN: usize = 5;
const MAX_CHALLENGES: usize = 4;
const TOKEN_TRIES: u8 = 10;
const TICK_MS: u64 = 100;
/// Between two portions sent again, and datagrams in one: the receiving socket holds 256 KB.
const AGAIN_TICK_MS: u64 = 5;
const AGAIN_AT_ONCE: usize = 16;
/// The game did not run at all (sleep, breakpoint): nobody was silent.
const PAUSE_MS: u64 = 1_000;
const IDLE_MS: u64 = 60_000;
const MAX_LINKS: usize = 40;
const KEPT_BYTES: usize = 256 * 1024;
const KEPT_COUNT: usize = 4096;

/// Peer number of ENet's connection request, and the one of BGE's datagrams.
const NO_PEER: u16 = 0x7fff;
const BGE_PEER: u16 = 0x7ffe;
const SENT_TIME: u16 = 0x8000;
const MARK: [u8; 4] = [b'B', b'G', b'E', 1];
/// Session ID, peer number, mark, kind.
const HEAD: usize = 11;

const TOKEN: u8 = 1;
const HELLO: u8 = 2;
const CHALLENGE: u8 = 3;
const ANSWER: u8 = 4;
const OVER: u8 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Addr {
    pub ip: [u8; 4],
    pub port: u16,
}

pub struct System {
    /// Bytes nobody can guess; `false` when there are none.
    pub random: fn(&mut [u8]) -> bool,
    pub is_local: fn([u8; 4]) -> bool,
}

/// A datagram to send from the game's own socket.
#[derive(Debug, PartialEq)]
pub struct Out {
    pub socket: usize,
    pub to: Addr,
    pub bytes: Vec<u8>,
}

/// By ENet's session ID, which is Civ6's connection ID.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Event {
    /// Keys exchanged: the link can survive a change.
    Ready(u32),
    /// Nothing for 20 s, said once per interruption.
    Silent(u32),
    /// Heard again after that long (ms), at its known address.
    Back(u32, u64),
    /// The other side has a new address; silent for that long.
    PeerMoved(u32, u64),
    /// The other side now takes this machine's new address.
    SelfMoved(u32, u64),
}

#[derive(Debug, PartialEq)]
pub enum Received {
    /// For the game, as coming from this address.
    Game(Addr),
    /// A datagram of BGE.
    Mine,
}

#[derive(Default)]
struct Kept {
    bytes: VecDeque<u8>,
    /// Sent at, length.
    list: VecDeque<(u64, usize)>,
    /// Number of the first one still there.
    first: u64,
}

impl Kept {
    fn push<'a>(&mut self, now: u64, parts: impl Iterator<Item = &'a [u8]> + Clone) {
        let len: usize = parts.clone().map(<[u8]>::len).sum();
        if len > KEPT_BYTES {
            return;
        }
        while self.bytes.len() + len > KEPT_BYTES || self.list.len() >= KEPT_COUNT {
            let Some((_, n)) = self.list.pop_front() else { break };
            self.bytes.drain(..n.min(self.bytes.len()));
            self.first += 1;
        }
        for p in parts {
            self.bytes.extend(p);
        }
        self.list.push_back((now, len));
    }

    /// The `n` ones from number `from` on, their sending time in the header moved to now.
    fn copies(&self, now: u64, from: u64, n: usize) -> Vec<Vec<u8>> {
        let skip = from.saturating_sub(self.first) as usize;
        let mut at: usize = self.list.iter().take(skip).map(|e| e.1).sum();
        let mut out = Vec::new();
        for &(t, len) in self.list.iter().skip(skip).take(n) {
            let mut b: Vec<u8> = self.bytes.range(at..at + len).copied().collect();
            at += len;
            if b.len() >= 8 && b[4] & 0x80 != 0 {
                let sent = u16::from_be_bytes([b[6], b[7]]).wrapping_add(now.saturating_sub(t) as u16);
                b[6..8].copy_from_slice(&sent.to_be_bytes());
            }
            out.push(b);
        }
        out
    }
}

struct Link {
    socket: usize,
    session: u32,
    shown: Addr,
    /// Where its packets are sent.
    actual: Addr,
    /// From where its packets are taken: the first address, and those it has answered a challenge at.
    /// With several adapters it may speak from another address than the one it listens at.
    proven: Vec<Addr>,
    heard: bool,
    /// Moved forward over pauses of the whole game, unlike `heard_at`.
    last_heard: u64,
    heard_at: u64,
    last_sent: u64,
    revived: bool,
    mine: Option<[u8; 32]>,
    theirs: Option<[u8; 32]>,
    key: Option<[u8; 32]>,
    /// The other side has our bytes; it was told that we have its own.
    known: bool,
    told_known: bool,
    tries: u8,
    next_token: u64,
    next_reply: u64,
    local: bool,
    next_hello: u64,
    next_move: u64,
    count: u64,
    seen_hello: u64,
    seen_over: u64,
    /// Asked where, what, until when: a greeting can arrive over several ways at once.
    challenges: VecDeque<(Addr, [u8; 16], u64)>,
    told: bool,
    /// "I hear you again after so long, send again what I missed": copies left, the datagram, when.
    over: Option<(u8, Vec<u8>, u64)>,
    kept: Kept,
    /// Sending again: next number, end.
    again: Option<(u64, u64)>,
}

impl Link {
    fn new(socket: usize, session: u32, addr: Addr, now: u64) -> Link {
        Link {
            socket,
            session,
            shown: addr,
            actual: addr,
            proven: vec![addr],
            heard: false,
            last_heard: now,
            heard_at: now,
            last_sent: now,
            revived: false,
            mine: None,
            theirs: None,
            key: None,
            known: false,
            told_known: false,
            tries: 0,
            next_token: 0,
            next_reply: 0,
            local: false,
            next_hello: 0,
            next_move: 0,
            count: 0,
            seen_hello: 0,
            seen_over: 0,
            challenges: VecDeque::new(),
            told: false,
            over: None,
            kept: Kept::default(),
            again: None,
        }
    }

    fn silence(&self, now: u64) -> u64 {
        now.saturating_sub(self.last_heard)
    }

    /// The game still wants this link: ENet sends at least twice a second, but in an interruption
    /// only its repeats, each after twice the time.
    fn wanted(&self, now: u64) -> bool {
        now.saturating_sub(self.last_sent) < 5_000 + 2 * self.last_sent.saturating_sub(self.last_heard)
    }

    fn hear(&mut self, now: u64, events: &mut Vec<Event>) {
        let silence = self.silence(now);
        let long = now.saturating_sub(self.heard_at);
        if silence >= SILENT_MS && self.heard {
            self.revive(now);
            events.push(Event::Back(self.session, long));
            self.over(now, long, false);
        }
        (self.heard, self.told, self.last_heard, self.heard_at) = (true, false, now, now);
    }

    /// ENet is quiet between its rare repeats: at the end of an interruption its last sending counts as
    /// now, else what follows would be taken for a closed link. Once, until the game sends again.
    fn revive(&mut self, now: u64) {
        if !self.revived && self.wanted(now) {
            self.last_sent = now;
        }
        self.revived = true;
    }

    fn out(&self, to: Addr, bytes: Vec<u8>) -> Out {
        Out { socket: self.socket, to, bytes }
    }

    fn plain(&self, kind: u8, body: &[u8]) -> Vec<u8> {
        let mut b = Vec::with_capacity(HEAD + body.len() + 32);
        b.extend(self.session.to_le_bytes());
        b.extend(BGE_PEER.to_be_bytes());
        b.extend(MARK);
        b.push(kind);
        b.extend(body);
        b
    }

    /// The datagram with its code. The sender's own random bytes are in it, so that a datagram thrown
    /// back at its sender is not valid there.
    fn signed(&self, kind: u8, body: &[u8]) -> Option<Vec<u8>> {
        let mut b = self.plain(kind, body);
        let code = HMAC::mac([&b[..], &self.mine?].concat(), self.key?);
        b.extend(code);
        Some(b)
    }

    /// The body, if the other side of this link wrote it.
    fn verified<'a>(&self, bytes: &'a [u8], body: usize) -> Option<&'a [u8]> {
        if bytes.len() != HEAD + body + 32 {
            return None;
        }
        let (content, code) = bytes.split_at(HEAD + body);
        let code: &[u8; 32] = code.try_into().ok()?;
        HMAC::verify([content, &self.theirs?].concat(), self.key?, code).then(|| &content[HEAD..])
    }

    fn token(&mut self, sys: &System) -> Option<Vec<u8>> {
        if self.mine.is_none() {
            let mut r = [0u8; 32];
            if !(sys.random)(&mut r) {
                return None;
            }
            self.mine = Some(r);
        }
        let mut body = self.mine?.to_vec();
        self.told_known = self.theirs.is_some();
        body.push(self.told_known as u8);
        Some(self.plain(TOKEN, &body))
    }

    /// Nothing has changed since the link was opened.
    fn unmoved(&self) -> bool {
        self.actual == self.shown && self.proven.len() == 1
    }

    fn prove(&mut self, addr: Addr) {
        if !self.proven.contains(&addr) {
            if self.proven.len() >= MAX_PROVEN {
                self.proven.remove(1); // never the first one
            }
            self.proven.push(addr);
        }
    }

    /// `silent`: "I hear nothing of you, say from where you speak now". `main`: this datagram goes the
    /// way of the game's own packets.
    fn hello(&mut self, silent: bool, main: bool) -> Option<Vec<u8>> {
        self.count += 1;
        let mut body = self.count.to_le_bytes().to_vec();
        body.push(silent as u8 | (main as u8) << 1);
        self.signed(HELLO, &body)
    }

    fn hellos(&mut self, now: u64, out: &mut Vec<Out>) {
        let silent = self.silence(now) >= SILENT_MS;
        let mut to = vec![self.actual];
        if self.shown != self.actual {
            to.push(self.shown);
        }
        let here = Addr { ip: [127, 0, 0, 1], port: self.shown.port };
        if self.local && !to.contains(&here) {
            to.push(here);
        }
        for a in to {
            if let Some(b) = self.hello(silent, a == self.actual) {
                out.push(self.out(a, b));
            }
        }
    }

    /// An interruption is over: both sides send again what may be lost.
    fn over(&mut self, now: u64, silence: u64, new_address: bool) {
        self.count += 1;
        let ms = silence.min(u32::MAX as u64) as u32;
        let body = [&self.count.to_le_bytes()[..], &ms.to_le_bytes(), &[new_address as u8]].concat();
        self.over = self.signed(OVER, &body).map(|b| (3, b, now));
        self.send_again(now, silence);
    }

    fn send_again(&mut self, now: u64, silence: u64) {
        let since = now.saturating_sub(silence + 1_000);
        let skip = self.kept.list.iter().take_while(|e| e.0 < since).count() as u64;
        let (from, end) = (self.kept.first + skip, self.kept.first + self.kept.list.len() as u64);
        self.again = (from < end).then_some((from, end));
    }
}

/// Session ID, peer number, whether a sending time follows.
fn header(b: &[u8]) -> Option<(u32, u16, bool)> {
    let peer = u16::from_be_bytes([*b.get(4)?, *b.get(5)?]);
    Some((u32::from_le_bytes([b[0], b[1], b[2], b[3]]), peer & !SENT_TIME, peer & SENT_TIME != 0))
}

fn is_request(b: &[u8], timed: bool) -> bool {
    b.get(if timed { 8 } else { 6 }).is_some_and(|c| c & 0x0f == 2)
}

fn key(a: &[u8; 32], b: &[u8; 32], session: u32) -> [u8; 32] {
    let (low, high) = if a <= b { (a, b) } else { (b, a) };
    Hash::hash(&[b"BGE link 1", &low[..], high, &session.to_le_bytes()].concat())
}

pub struct Rule {
    sys: System,
    links: Vec<Link>,
    last_call: u64,
    next_tick: u64,
    out: Vec<Out>,
    events: Vec<Event>,
}

impl Rule {
    pub const fn new(sys: System) -> Rule {
        Rule { sys, links: Vec::new(), last_call: 0, next_tick: 0, out: Vec::new(), events: Vec::new() }
    }

    /// The game sends `parts` (one datagram) to `to`. Returns where it has to go.
    pub fn send<'a>(&mut self, now: u64, socket: usize, to: Addr, parts: impl Iterator<Item = &'a [u8]> + Clone) -> Addr {
        self.tick(now);
        let Some(first) = parts.clone().next() else { return to };
        let Some((session, peer, timed)) = header(first) else { return to };
        if peer == NO_PEER {
            // Its command can be in the second part (Windows).
            let mut start = [0u8; 9];
            parts.flatten().zip(&mut start).for_each(|(b, s)| *s = *b);
            if is_request(&start, timed) {
                self.open(now, socket, session, to, true);
            }
            return to;
        }
        let same = |l: &&mut Link| l.session == session && l.socket == socket;
        let l = match self.links.iter_mut().filter(same).find(|l| l.shown == to) {
            Some(l) => l,
            None => {
                // ENet follows another port at the same address by itself.
                let Some(l) = self.links.iter_mut().filter(same).find(|l| l.shown.ip == to.ip) else { return to };
                if l.actual == l.shown {
                    l.actual = to;
                }
                l.proven[0] = to;
                l.shown = to;
                l
            }
        };
        (l.last_sent, l.revived) = (now, false);
        if l.key.is_some() {
            l.kept.push(now, parts);
        }
        l.actual
    }

    /// A datagram has arrived.
    pub fn receive(&mut self, now: u64, socket: usize, from: Addr, bytes: &[u8]) -> Received {
        self.tick(now);
        let Some((session, peer, timed)) = header(bytes) else { return Received::Game(from) };
        if peer == BGE_PEER && bytes.get(6..10) == Some(&MARK[..]) {
            self.mine(now, socket, session, from, bytes);
            return Received::Mine;
        }
        if peer == NO_PEER {
            if is_request(bytes, timed) {
                self.open(now, socket, session, from, false);
            }
            return Received::Game(from);
        }
        let same = |l: &&mut Link| l.session == session && l.socket == socket;
        if let Some(l) = self.links.iter_mut().filter(same).find(|l| l.proven.contains(&from)) {
            l.hear(now, &mut self.events);
            return Received::Game(l.shown);
        }
        if let Some(l) = self.links.iter_mut().filter(same).find(|l| l.unmoved() && l.actual.ip == from.ip) {
            l.hear(now, &mut self.events);
        }
        Received::Game(from)
    }

    /// Datagrams to send now.
    pub fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn open(&mut self, now: u64, socket: usize, session: u32, addr: Addr, ours: bool) {
        let known = |l: &Link| l.session == session && l.socket == socket && (l.shown == addr || l.actual == addr);
        // A repeated request, or a forged one: ENet too keeps the link it has.
        if !ours && self.links.iter().any(|l| known(l) && l.heard && l.silence(now) < SILENT_MS) {
            return;
        }
        self.links.retain(|l| !known(l));
        if self.links.len() >= MAX_LINKS {
            let Some(i) = self.links.iter().position(|l| !l.heard || !l.wanted(now)) else { return };
            self.links.remove(i);
        }
        self.links.push(Link::new(socket, session, addr, now));
    }

    /// What time alone brings: greetings, repeats, messages.
    pub fn tick(&mut self, now: u64) {
        let gap = now.saturating_sub(self.last_call);
        self.last_call = now;
        if gap > PAUSE_MS {
            for l in &mut self.links {
                l.last_heard = (l.last_heard + gap).min(now);
                l.last_sent = (l.last_sent + gap).min(now);
            }
        }
        if now < self.next_tick || self.links.is_empty() {
            return;
        }
        self.next_tick = now + TICK_MS;
        self.links.retain(|l| l.wanted(now) || now.saturating_sub(l.last_sent) < IDLE_MS);
        for l in &mut self.links {
            if !l.heard || !l.wanted(now) {
                continue;
            }
            let silence = l.silence(now);
            if silence < SILENT_MS && !l.known && l.tries < TOKEN_TRIES && now >= l.next_token && l.unmoved() {
                l.next_token = now + 1_000;
                l.tries += 1;
                if let Some(b) = l.token(&self.sys) {
                    self.out.push(l.out(l.actual, b));
                }
            }
            if silence >= TELL_MS && !l.told {
                l.told = true;
                self.events.push(Event::Silent(l.session));
            }
            if silence >= SILENT_MS && now >= l.next_hello {
                l.next_hello = now + HELLO_MS;
                l.hellos(now, &mut self.out);
            }
            if let Some((left, b, at)) = l.over.take() {
                if now >= at {
                    self.out.push(l.out(l.actual, b.clone()));
                    l.over = (left > 1).then_some((left - 1, b, now + 300));
                } else {
                    l.over = Some((left, b, at));
                }
            }
            if let Some((from, end)) = l.again {
                let from = from.max(l.kept.first);
                let n = AGAIN_AT_ONCE.min(end.saturating_sub(from) as usize);
                for b in l.kept.copies(now, from, n) {
                    self.out.push(l.out(l.actual, b));
                }
                l.again = (from + (n as u64) < end).then_some((from + n as u64, end));
                self.next_tick = now + AGAIN_TICK_MS;
            }
        }
    }

    /// A datagram of BGE. Two links can have the same session ID: the code tells them apart.
    fn mine(&mut self, now: u64, socket: usize, session: u32, from: Addr, bytes: &[u8]) {
        let Some(&kind) = bytes.get(HEAD - 1) else { return };
        for l in self.links.iter_mut().filter(|l| l.session == session && l.socket == socket) {
            let (out, events) = (&mut self.out, &mut self.events);
            match kind {
                TOKEN if bytes.len() == HEAD + 33 => {
                    // Only while the link is at its first address, only once.
                    if from != l.actual || !l.unmoved() {
                        continue;
                    }
                    let mut theirs = [0u8; 32];
                    theirs.copy_from_slice(&bytes[HEAD..HEAD + 32]);
                    if *l.theirs.get_or_insert(theirs) != theirs {
                        continue;
                    }
                    let known = bytes[HEAD + 32] == 1 && l.mine.is_some();
                    l.known |= known;
                    if (!known || !l.told_known) && now >= l.next_reply {
                        l.next_reply = now + 200;
                        if let Some(b) = l.token(&self.sys) {
                            out.push(l.out(from, b));
                        }
                    }
                    if let (None, Some(mine)) = (l.key, l.mine) {
                        l.key = Some(key(&mine, &theirs, session));
                        l.local = (self.sys.is_local)(l.shown.ip);
                        events.push(Event::Ready(session));
                    }
                }
                HELLO => {
                    let Some(body) = l.verified(bytes, 9) else { continue };
                    let count = number(body);
                    if count <= l.seen_hello {
                        continue; // late, or sent again by somebody else
                    }
                    l.seen_hello = count;
                    let (deaf, main) = (body[8] & 1 != 0, body[8] & 2 != 0);
                    let silent = l.silence(now) >= MOVE_AFTER_MS;
                    if main && l.proven.contains(&from) {
                        l.hear(now, events);
                    }
                    if deaf && now >= l.next_reply {
                        l.next_reply = now + 200;
                        l.hellos(now, out);
                    }
                    // Ask only when something is wrong: one of the two hears nothing.
                    if from != l.actual && (silent || deaf) {
                        l.challenges.retain(|c| now < c.2);
                        let nonce = match l.challenges.iter().find(|c| c.0 == from) {
                            Some(c) => c.1,
                            None => {
                                let mut n = [0u8; 16];
                                if !(self.sys.random)(&mut n) {
                                    continue;
                                }
                                if l.challenges.len() >= MAX_CHALLENGES {
                                    l.challenges.pop_front();
                                }
                                l.challenges.push_back((from, n, now + CHALLENGE_MS));
                                n
                            }
                        };
                        if let Some(b) = l.signed(CHALLENGE, &nonce) {
                            out.push(l.out(from, b));
                        }
                    }
                }
                CHALLENGE => {
                    let Some(nonce) = l.verified(bytes, 16) else { continue };
                    if let Some(b) = l.signed(ANSWER, nonce) {
                        out.push(l.out(from, b));
                    }
                }
                ANSWER => {
                    let Some(&(_, nonce, until)) = l.challenges.iter().find(|c| c.0 == from) else { continue };
                    if now >= until || l.verified(bytes, 16) != Some(&nonce[..]) {
                        continue;
                    }
                    l.challenges.retain(|c| c.0 != from);
                    l.prove(from);
                    if from == l.actual {
                        continue;
                    }
                    l.actual = from;
                    let silence = now.saturating_sub(l.heard_at);
                    // Several ways answer in one interruption: said once.
                    if now >= l.next_move {
                        l.next_move = now + SILENT_MS;
                        events.push(Event::PeerMoved(session, silence));
                    }
                    l.revive(now);
                    (l.told, l.last_heard, l.heard_at) = (false, now, now);
                    l.over(now, silence.max(SILENT_MS), true);
                    self.next_tick = now;
                }
                OVER => {
                    let Some(body) = l.verified(bytes, 13) else { continue };
                    let count = number(body);
                    if count <= l.seen_over {
                        continue;
                    }
                    l.seen_over = count;
                    let silence = u32::from_le_bytes([body[8], body[9], body[10], body[11]]) as u64;
                    l.send_again(now, silence);
                    if body[12] == 1 {
                        events.push(Event::SelfMoved(session, silence));
                    }
                    self.next_tick = now;
                }
                _ => {}
            }
        }
    }
}

fn number(b: &[u8]) -> u64 {
    b.iter().take(8).rev().fold(0, |n, &x| n << 8 | x as u64)
}

/// Windows only: which "connection reset" errors of the socket come from datagrams of BGE. Each one
/// can cause one, within [`RESET_MS`]; all others are the game's.
#[cfg(any(windows, test))]
pub struct Resets(VecDeque<u64>);

#[cfg(any(windows, test))]
const RESET_MS: u64 = 1_000;

#[cfg(any(windows, test))]
impl Resets {
    pub const fn new() -> Resets {
        Resets(VecDeque::new())
    }

    pub fn sent(&mut self, now: u64) {
        if self.0.len() >= 64 {
            self.0.pop_front();
        }
        self.0.push_back(now);
    }

    pub fn is_mine(&mut self, now: u64) -> bool {
        self.0.retain(|&t| now.saturating_sub(t) < RESET_MS);
        self.0.pop_front().is_some()
    }
}

/// The setting `reseau_change` (last occurrence wins, on by default).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("reseau_change=")).last().map(str::trim) != Some("off")
}

#[cfg(test)]
#[path = "reseau_tests.rs"]
mod tests;
