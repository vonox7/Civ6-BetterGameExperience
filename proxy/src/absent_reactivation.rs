//! The turn of a player who left, ended by another machine, stays ended: GameCore no longer makes it
//! active again. It changes the simulation, so it only applies when every machine does it, like
//! `drop_slot` (`pol::departs`: the POL fixes, or the same drop protection level everywhere; a
//! change of what this module does needs a new `version::NIVEAU_DEPARTS`), and only in a live
//! network game (`pol::partie_reseau`).
//!
//! **The bug (BGE-4EB5B0).** A player who drops keeps a human slot (`drop_slot`), and the host ends
//! its turn with the game's own `PlayerTurnComplete` (the startup proxy's `absent_turn`, called by
//! `partie.lua`). Executing that message, GameCore runs the end-of-turn automation of the player's
//! units (`Player_Processor.cpp`). A unit left with movement after it ("Player %i Unit %i has
//! movement remaining after completing automation. Attempting to turn active player.") makes the
//! game call `AppRequestTurnUnready` (request `0x5006dda`): the absent player is active again, and
//! nobody is there to end the turn. The host ends it only once per turn, so the rollover never ends.
//!
//! **The marker.** The decision must be the same on every machine, a player who rejoins or reloads
//! included, so it can only rest on the message being executed: drop_slot's `AWAY` is per-process
//! memory and a machine that rejoins does not have it. Here the marker is "the `PlayerTurnComplete`
//! of player P was sent by another player": GameCore's receive function gets the sender with the
//! message, the same on every machine. `partie.lua` only sends one for a player who is not
//! connected. That the game itself never sends one for a connected player is an observation, not a
//! reversed fact: in the 15 reports read for this fix, the 23 such messages out of about 13,000 all
//! came from BGE ending the turn of a player who was not connected (host migration included: the
//! new host ends the absent players' turns, BGE-141E15 20:34:32). A paused game is left out by the
//! game: `PlayerTurnComplete` is ignored while paused.
//!
//! **The other reactivations.** In the same reports, the 4,266 `AppRequestTurnUnready` are either
//! the player's own `PlayerTurnUnready` (3,144, request `0xa99d06c`, which an absent player cannot
//! send) or the two requests of the call redirected here (764 `0x5006dda`, automation; 358
//! `0xd60b7e54`). The gate's two other callers were never seen reactivating a player.
//!
//! **The fix.** For the duration of such a message only, on the thread that executes it, the gate
//! that `Player_Processor` calls just before `AppRequestTurnUnready` answers "no" for that player.
//! This is the game's own path when that gate is closed: the turn stays complete, the player's
//! "automation done" flag is set, and the following update steps of the turn leave the player
//! alone. The gate is untouched for any other player, any other message, and the gate's two other
//! callers.
//!
//! **Sites** (reversed on 2026-11-23 on the 1.0.12.58 and 1.0.12.74 GameCores; the addresses are
//! written as those of the 1.0.12.72 GameCore, no longer supported, which has the 1.0.12.58 code
//! byte for byte):
//! - receive `180037b50`, the same in 1.0.12.74. Its two callers: the message queue's `call`
//!   (`180037353`) and the exe's API `jmp` (`180590825`, `180590865` in 1.0.12.74), as `executions`
//!   finds them;
//! - `PlayerTurnComplete::Execute` `180039920`, the same in 1.0.12.74, the only pointer to it in the
//!   message's table (`1809bec70`). Compiled differently from 2020: `push rbp ; push r14`, the
//!   pause read at `game+0x220`; the player is still at `+0x18`. Its strings: "PlayerTurnComplete
//!   ignored due to game paused." and "... because player %i is already turn complete.";
//! - the gate's call `18005c98a`, the same in 1.0.12.74, in the end-of-turn automation right after
//!   the "has movement remaining after completing automation" string. The gate is `18005b640`
//!   (`18005b650` in 1.0.12.74, already in `patch::MOVED`); its other two callers are `18005d885`
//!   and `18005d8e2`, as in 2020.
//!
//! The controller's "send turn complete" (`absent_turn`'s `send`) has three callers in each of the
//! four exes checked (DX12 and DX11, 1.0.12.58 and 1.0.12.74), none through a table: the player's
//! own end of turn (local player, `1400f62b0` in DX12 1.0.12.74), the interface's event dispatch
//! (local player, `1401b8d00`), and the turn timer (`1400f8170`, "Turn Timer Sending
//! TurnComplete"), whose player comes from the controller (`+0x450`, then two virtual calls): very
//! likely the local player, not proven. Were it another player, the marker would keep a turn ended
//! whose time is up, which is what the timer wants.
//!
//! **Limits.**
//! - `pol::partie_reseau` is per-machine state, set by `chargement.lua` at the load screen. A
//!   machine where that script is not added would make the player active again, alone, and stall
//!   the turn: the same dependency as POL's own "launch data" correction.
//! - Not yet tried in a game.
//!
//! 2020 addresses (reference only, they are not those of any supported build):
//! - receive (`180033080`, `Messages_Manager.cpp`): `(sender, stream)`, logs `GameCore RECV (%i): %s`,
//!   sets the byte `180b13958` around the message's `Execute`. Callers: the message queue
//!   (`180032820`) and the exe's API (`180570410`).
//! - `PlayerTurnComplete::Execute` (`180034de0`): the message's player at `+0x18`, its reason at
//!   `+0x1c`; ignores the message when the game is paused (`game+0x218`) or the turn already
//!   complete, else sets the turn complete (`180059680`) and runs an update step.
//! - the gate's call (`180057dc1`) in the end-of-turn automation (`1800578e0`), whose string is
//!   the one quoted above. The gate (`1800569c0`) ignores its argument; its other callers are
//!   `180058ce0` and `180058d30` (`RequestTurnUnready`).

use crate::patch::{alloc_near, rel32, write_rel32, Site};
use crate::{log, pol};
#[path = "absent_reactivation_regle.rs"]
mod regle;
use regle::keeps_ended;
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// 1.0.12.72 addresses of the three sites (1.0.12.58 has the same code at the same addresses;
/// 1.0.12.74 through `patch::MOVED`). `None`: not reversed, nothing is installed.
struct Sites {
    receive: u64,
    turn_complete: u64,
    /// The `call` to the gate (the `e8` byte).
    gate_call: u64,
}
const SITES: Option<Sites> = Some(Sites { receive: 0x1_8003_7b50, turn_complete: 0x1_8003_9920, gate_call: 0x1_8005_c98a });

/// `push rbp ; push rbx ; push r12 ; push r13 ; push r14 ; lea rbp,[rsp-5B0h]`, no relative address.
const RECEIVE_PROLOGUE: [u8; 17] = [0x40, 0x55, 0x53, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x48, 0x8d, 0xac, 0x24, 0x50, 0xfa, 0xff, 0xff];
/// `push rbp ; push r14 ; lea rbp,[rsp-1A8h] ; sub rsp,2A8h`, no relative address.
const TURN_COMPLETE_PROLOGUE: [u8; 19] = [0x40, 0x55, 0x41, 0x56, 0x48, 0x8d, 0xac, 0x24, 0x58, 0xfe, 0xff, 0xff, 0x48, 0x81, 0xec, 0xa8, 0x02, 0x00, 0x00];

/// Byte patterns, `??` for a relative address, and where the site is in each. Receive and the gate
/// call are those of the 2020 build, unchanged in 1.0.12.58 and 1.0.12.74; `PlayerTurnComplete`
/// was compiled differently (1.0.12.58). Checked at the site before anything is changed, and
/// searched by the test.
const RECEIVE_SIGNATURE: (&str, usize) = (
    // prologue ; sub rsp,6B0h ; mov rax,[rdx] ; lea r8,[rbp+5E8h] ; xor r13d,r13d ; mov qword [rsp+50h],-1
    "40 55 53 41 54 41 55 41 56 48 8d ac 24 50 fa ff ff 48 81 ec b0 06 00 00 48 8b 02 4c 8d 85 e8 05 00 00 45 33 ed 48 c7 44 24 50 ff ff ff ff",
    0,
);
const TURN_COMPLETE_SIGNATURE: (&str, usize) = (
    // prologue ; mov r14,rcx ; mov ecx,[rcx+18h] ; cmp ecx,40h ; jae ; mov [rsp+2D0h],rbx ;
    // call (the player) ; mov rbx,rax ; test rax,rax ; jz
    "40 55 41 56 48 8d ac 24 58 fe ff ff 48 81 ec a8 02 00 00 4c 8b f1 8b 49 18 83 f9 40 0f 83 ?? ?? ?? ?? 48 89 9c 24 d0 02 00 00 e8 ?? ?? ?? ?? 48 8b d8 48 85 c0 0f 84",
    0,
);
const GATE_CALL_SIGNATURE: (&str, usize) = (
    // mov ecx,[r15+0D8h] ; call gate ; test al,al ; jz ; mov rcx,[app] ; mov r8d,ebx ;
    // mov edx,[r15+0D8h] ; mov rax,[rcx] ; call [rax+68h] (AppRequestTurnUnready) ; test al,al ; jz
    "41 8b 8f d8 00 00 00 e8 ?? ?? ?? ?? 84 c0 74 34 48 8b 0d ?? ?? ?? ?? 44 8b c3 41 8b 97 d8 00 00 00 48 8b 01 ff 50 68 84 c0 74 19",
    7,
);
/// The gate: `mov eax,[rip+…] ; cmp eax,-1 ; jz`. `congres` rewrites the whole function (its
/// `ANNULABLE`, "turn cancellation allowed by the segment") and is installed first: the gate then
/// starts with that detour's `jmp [rip+0]`, and calling it runs the congress's version.
const GATE_SIGNATURE: (&str, usize) = ("8b 05 ?? ?? ?? ?? 83 f8 ff 74", 0);
const GATE_DETOURED: [u8; 6] = [0xff, 0x25, 0, 0, 0, 0];
/// 1.0.12.72 address of the gate, where the call must lead.
const GATE_ADDRESS: u64 = 0x1_8005_b640;

/// The message's player.
const MSG_PLAYER: usize = 0x18;

static BASE: AtomicUsize = AtomicUsize::new(0);
static T_RECEIVE: AtomicUsize = AtomicUsize::new(0);
static T_TURN_COMPLETE: AtomicUsize = AtomicUsize::new(0);
static GATE: AtomicUsize = AtomicUsize::new(0);
static GATE_SITE: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    /// Sender of the message this thread is receiving.
    static SENDER: Cell<Option<i32>> = const { Cell::new(None) };
    /// Player whose reactivation is refused while this thread executes its message.
    static REFUSED: Cell<Option<i32>> = const { Cell::new(None) };
}
static LOGGED: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 20;

type Receive = unsafe extern "system" fn(i32, usize) -> u64;
type TurnComplete = unsafe extern "system" fn(*const u8) -> u64;
type Gate = unsafe extern "system" fn(i32) -> u64;

unsafe extern "system" fn hook_receive(sender: i32, stream: usize) -> u64 {
    let original: Receive = std::mem::transmute(T_RECEIVE.load(Ordering::Relaxed));
    let previous = SENDER.replace(Some(sender));
    let r = original(sender, stream);
    SENDER.set(previous);
    r
}

unsafe extern "system" fn hook_turn_complete(msg: *const u8) -> u64 {
    let original: TurnComplete = std::mem::transmute(T_TURN_COMPLETE.load(Ordering::Relaxed));
    let player = std::ptr::read_unaligned(msg.add(MSG_PLAYER).cast::<i32>());
    if !keeps_ended(SENDER.get(), player, pol::departs(), pol::partie_reseau()) {
        return original(msg);
    }
    let previous = REFUSED.replace(Some(player));
    let r = original(msg);
    REFUSED.set(previous);
    r
}

unsafe extern "system" fn hook_gate(player: i32) -> u64 {
    if REFUSED.get() == Some(player) {
        let k = LOGGED.fetch_add(1, Ordering::Relaxed) + 1;
        if k <= MAX_LOGS {
            log(&format!("absent: player {player}'s turn was ended by another player; the game wanted to make it active again, it stays ended ({k})"));
        }
        return 0;
    }
    let gate: Gate = std::mem::transmute(GATE.load(Ordering::Relaxed));
    gate(player)
}

/// `(pattern, site offset)` as bytes, `None` for `??`.
fn pattern(signature: (&str, usize)) -> Vec<Option<u8>> {
    signature.0.split_whitespace().map(|b| u8::from_str_radix(b, 16).ok()).collect()
}

fn matches(pattern: &[Option<u8>], bytes: &[u8]) -> bool {
    pattern.len() == bytes.len() && pattern.iter().zip(bytes).all(|(p, b)| p.is_none_or(|p| p == *b))
}

/// The signature is at `address` (a 1.0.12.72 address) in the loaded GameCore.
unsafe fn signature_at(base: usize, address: u64, signature: (&str, usize)) -> bool {
    let p = pattern(signature);
    // The site's own shift in 1.0.12.74 (`patch::MOVED`), not that of an address before it.
    let read = std::slice::from_raw_parts((base + crate::patch::rva(address) - signature.1) as *const u8, p.len());
    matches(&p, &crate::patch::as_known(address - signature.1 as u64, read))
}

fn site(name: &'static str, address: u64, prologue: &'static [u8]) -> Site {
    Site { name, address, expected: prologue, copy: (0, prologue.len()), resume: prologue.len() }
}

/// The two detoured functions: receive, then `PlayerTurnComplete::Execute`.
fn sites(s: &Sites) -> [Site; 2] {
    [site("receive", s.receive, &RECEIVE_PROLOGUE), site("player turn complete", s.turn_complete, &TURN_COMPLETE_PROLOGUE)]
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    let Some(s) = SITES else {
        log("absent: GameCore addresses not reversed for this build yet, a turn ended for an absent player can still be reactivated");
        return;
    };
    let call = base + crate::patch::rva(s.gate_call);
    let gate = call.wrapping_add(5).wrapping_add_signed(std::ptr::read_unaligned((call + 1) as *const i32) as isize);
    let gate_bytes = std::slice::from_raw_parts(gate as *const u8, pattern(GATE_SIGNATURE).len());
    let gate_ok = signature_at(base, s.gate_call, GATE_CALL_SIGNATURE)
        && gate == base + crate::patch::rva(GATE_ADDRESS)
        && (matches(&pattern(GATE_SIGNATURE), gate_bytes) || gate_bytes.starts_with(&GATE_DETOURED));
    if !signature_at(base, s.receive, RECEIVE_SIGNATURE) || !signature_at(base, s.turn_complete, TURN_COMPLETE_SIGNATURE) || !gate_ok {
        log("absent: unexpected GameCore bytes, nothing installed");
        return;
    }
    let [receive, turn_complete] = sites(&s);
    if let Err(e) = crate::patch::check(base, &[receive, turn_complete]) {
        log(&format!("absent: unexpected version, nothing installed: {e}"));
        return;
    }
    // Relay near GameCore for the gate's `call rel32`: jmp [rip+0] to `hook_gate`.
    let Some(page) = alloc_near(base) else {
        log("absent: no memory within 2 GB of GameCore, nothing installed");
        return;
    };
    let Some(rel) = rel32(call, page) else {
        log("absent: relay out of range, nothing installed");
        return;
    };
    let mut code = vec![0xff, 0x25, 0, 0, 0, 0];
    code.extend_from_slice(&(hook_gate as *const () as usize as u64).to_le_bytes());
    std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
    BASE.store(base, Ordering::Relaxed);
    GATE.store(gate, Ordering::Relaxed);
    let [receive, turn_complete] = sites(&s);
    // The receive detour first: the other one reads the sender it records.
    let done = crate::patch::install(base, &receive, hook_receive as *const () as usize)
        .map(|t| T_RECEIVE.store(t, Ordering::Relaxed))
        .and_then(|_| crate::patch::install(base, &turn_complete, hook_turn_complete as *const () as usize))
        .map(|t| T_TURN_COMPLETE.store(t, Ordering::Relaxed));
    if let Err(e) = done {
        log(&format!("absent: a detour could not be installed: {e}"));
        return;
    }
    write_rel32(call, rel);
    GATE_SITE.store(call, Ordering::Relaxed);
    log("absent: a turn that another player ended for an absent player stays ended (POL, network games)");
}

/// The proxy is unloaded while the original stays in memory: its bytes are put back.
pub unsafe fn on_proxy_unload() {
    let base = BASE.swap(0, Ordering::Relaxed);
    if base == 0 {
        return;
    }
    let Some(s) = SITES else { return };
    let call = GATE_SITE.swap(0, Ordering::Relaxed);
    if call != 0 {
        if let Some(rel) = rel32(call, GATE.load(Ordering::Relaxed)) {
            write_rel32(call, rel);
        }
    }
    let [receive, turn_complete] = sites(&s);
    if T_TURN_COMPLETE.swap(0, Ordering::Relaxed) != 0 {
        crate::patch::restore(base, &turn_complete);
    }
    if T_RECEIVE.swap(0, Ordering::Relaxed) != 0 {
        crate::patch::restore(base, &receive);
    }
}

/// A new game: the log starts again.
pub fn reset() {
    LOGGED.store(0, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    // The rule's test is in absent_reactivation_regle.rs.
    #[test]
    fn signatures_are_well_formed() {
        for (sig, prologue) in [(RECEIVE_SIGNATURE, &RECEIVE_PROLOGUE[..]), (TURN_COMPLETE_SIGNATURE, &TURN_COMPLETE_PROLOGUE[..])] {
            let p = pattern(sig);
            assert!(matches(&p[..prologue.len()], prologue), "the prologue opens the signature");
            assert!(prologue.len() >= 14, "room for the jump");
        }
        let call = pattern(GATE_CALL_SIGNATURE);
        assert_eq!(call[GATE_CALL_SIGNATURE.1], Some(0xe8), "the site is the call");
        assert_eq!(pattern(("41 ?? zz", 0)), vec![Some(0x41), None, None]);
    }

    /// Windows, installed game: where each signature is in the installed GameCore. Each must be
    /// found exactly once; with `SITES` filled in, at its address.
    #[test]
    fn signatures_in_the_installed_game() {
        let path = &crate::patch::test_gamecore();
        let Ok(b) = std::fs::read(path) else { return };
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let pe = u32_at(0x3c);
        let n = u16::from_le_bytes(b[pe + 6..pe + 8].try_into().unwrap()) as usize;
        let opt = u16::from_le_bytes(b[pe + 20..pe + 22].try_into().unwrap()) as usize;
        let address = |offset: usize| {
            (0..n).find_map(|i| {
                let s = pe + 24 + opt + i * 40;
                let (va, size, raw) = (u32_at(s + 12), u32_at(s + 16), u32_at(s + 20));
                (raw..raw + size).contains(&offset).then(|| crate::patch::IMAGE_BASE + (offset - raw + va) as u64)
            })
        };
        let mut found = Vec::new();
        for (name, sig) in [("receive", RECEIVE_SIGNATURE), ("player turn complete", TURN_COMPLETE_SIGNATURE), ("gate call", GATE_CALL_SIGNATURE)] {
            let p = pattern(sig);
            let at: Vec<u64> = (0..b.len() - p.len()).filter(|&o| matches(&p, &b[o..o + p.len()])).filter_map(|o| address(o + sig.1)).collect();
            eprintln!("{name}: {at:#x?}");
            found.push((name, at));
        }
        for (name, at) in &found {
            assert_eq!(at.len(), 1, "{name}: the signature must be found exactly once, reverse the function again");
        }
        if let Some(s) = SITES {
            // The table's addresses are those of 1.0.12.72: compare in that build only.
            let wanted = [s.receive, s.turn_complete, s.gate_call].map(|a| crate::patch::IMAGE_BASE + crate::patch::rva(a) as u64);
            for ((name, at), w) in found.iter().zip(wanted) {
                assert_eq!(at[0], w, "{name}");
            }
        }
    }
}
