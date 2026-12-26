//! Rejoining during the turn change: no reload every two turns.
//!
//! The snapshot a player loads when joining at a turn end (or on any resync) is an end-of-turn save.
//! After loading it, the game controller enters its turn barrier and sends a sync check for that
//! turn. The host has already left that turn: it keeps the check and compares it at the end of the
//! next turn, against a game that has played one more turn. Its answer rewrites hundreds of values
//! and lists objects to create and delete, which a client cannot do; one turn later the client
//! really differs, asks for a snapshot, loads it, and sends a late check again.
//!
//! The fix: after loading, a client leaves the barrier without a check when the host is not waiting
//! for it: the load was not a saved-game launch (request reason 2, snapshot flag 0x10), and either
//! no sync round was running when the host sent the snapshot (flag 0x80) or our acknowledgement of
//! that round went out with it. It then checks normally at the next turn end. After a launch, or a
//! rejoin during the host's round, the check is sent as usual: the host's round waits for it. The
//! host, and every barrier entered at a turn end, are untouched. The snapshot's flags come from the
//! snapshot guard's hook (`snapshots.rs`); without it, nothing is skipped.
//!
//! A sync round that ends while a machine is loading posts its "round complete" event, which the game
//! hands out after the load: it ends the barrier that load has just entered, before that barrier's
//! check starts. After the host reloads everyone, the host then starts the next turn without the
//! clients' checks, and compares them one turn late. On host and clients, that event is ignored in a
//! barrier entered by a load whose check has not started: no round of that barrier has run yet.
//!
//! `reload_all.rs` uses the session found here, and is told when a round is over.
//!
//! Settings in `rollover_proxy.cfg`: `actif=off` installs nothing; `rejoin_barrier=off` turns off
//! both fixes, `stale_round_guard=off` the second one alone (`on` by default). Addresses of both
//! exes of 2026-11-05, checked at startup.

use crate::{log, patch, win};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

#[path = "rejoin_regle.rs"]
mod regle;
pub use regle::*;

const BASE: u64 = 0x1_4000_0000;

struct Exe {
    name: &'static str,
    /// The controller's barrier update: starts the sync check once.
    update: u64,
    /// The controller's "game turn ended": enters the barrier.
    turn_end: u64,
    /// The controller's handler of the "sync round complete" event: leaves the barrier.
    round_complete: u64,
    /// The sync manager's "start check", read only to confirm `net_manager` and `lookup`.
    start_check: u64,
    /// Network manager method: session of an ID.
    lookup: u64,
    /// Globals: background jobs, sync manager, network manager.
    jobs: u64,
    sync: u64,
    net_manager: u64,
    /// `NetSnapshot::Process`, which ends by passing the sync manager to `ack_on_receipt`.
    snapshot_process: u64,
    /// Sync manager: sends our acknowledgement of the round if one is owed (+ 0x38).
    ack_on_receipt: u64,
    /// "Set waiting for a snapshot" (network player, waiting, reason): the reason goes to + 0x28.
    set_waiting: u64,
}

const EXES: [Exe; 6] = [
    Exe {
        name: "DX12 1.0.12.74",
        update: 0x1_400f_8130,
        turn_end: 0x1_400f_64a0,
        round_complete: 0x1_400f_5e30,
        start_check: 0x1_407f_8c40,
        lookup: 0x1_407f_b770,
        jobs: 0x1_4230_e728,
        sync: 0x1_4239_2ee8,
        net_manager: 0x1_4239_2ef8,
        snapshot_process: 0x1_4081_0fe0,
        ack_on_receipt: 0x1_407f_8bb0,
        set_waiting: 0x1_4081_7a20,
    },
    Exe {
        name: "DX11 1.0.12.74",
        update: 0x1_400f_73f0,
        turn_end: 0x1_400f_5760,
        round_complete: 0x1_400f_50f0,
        start_check: 0x1_407f_7a30,
        lookup: 0x1_407f_a670,
        jobs: 0x1_422d_70a8,
        sync: 0x1_4235_b868,
        net_manager: 0x1_4235_b878,
        snapshot_process: 0x1_4080_ff60,
        ack_on_receipt: 0x1_407f_79a0,
        set_waiting: 0x1_4081_6e70,
    },
    Exe {
        name: "DX12 1.0.12.58",
        update: 0x1_400f_3930,
        turn_end: 0x1_400f_1ca0,
        round_complete: 0x1_400f_1630,
        start_check: 0x1_407f_31d0,
        lookup: 0x1_407f_5e30,
        jobs: 0x1_4230_9628,
        sync: 0x1_4238_dde8,
        net_manager: 0x1_4238_ddf8,
        snapshot_process: 0x1_4080_b7d0,
        ack_on_receipt: 0x1_407f_3140,
        set_waiting: 0x1_4081_23b0,
    },
    Exe {
        name: "DX11 1.0.12.58",
        update: 0x1_400f_2060,
        turn_end: 0x1_400f_03d0,
        round_complete: 0x1_400e_fd60,
        start_check: 0x1_407f_2c90,
        lookup: 0x1_407f_57c0,
        jobs: 0x1_422d_1028,
        sync: 0x1_4235_57e8,
        net_manager: 0x1_4235_57f8,
        snapshot_process: 0x1_4080_af70,
        ack_on_receipt: 0x1_407f_2c00,
        set_waiting: 0x1_4081_1e40,
    },
    Exe {
        name: "DX12 1.0.12.54",
        update: 0x1_400d_91e0,
        turn_end: 0x1_400d_7550,
        round_complete: 0x1_400d_6ee0,
        start_check: 0x1_407c_bb70,
        lookup: 0x1_407c_e570,
        jobs: 0x1_422b_e728,
        sync: 0x1_4234_3460,
        net_manager: 0x1_4234_3470,
        snapshot_process: 0x1_407d_b000,
        ack_on_receipt: 0x1_407c_bae0,
        set_waiting: 0x1_407e_1e40,
    },
    Exe {
        name: "DX11 1.0.12.54",
        update: 0x1_400d_6860,
        turn_end: 0x1_400d_4bd0,
        round_complete: 0x1_400d_4560,
        start_check: 0x1_407c_8e00,
        lookup: 0x1_407c_b690,
        jobs: 0x1_4228_70a8,
        sync: 0x1_4230_bde0,
        net_manager: 0x1_4230_bdf0,
        snapshot_process: 0x1_407d_8340,
        ack_on_receipt: 0x1_407c_8d70,
        set_waiting: 0x1_407d_f240,
    },
];

/// The whole barrier update, replaced by `update`. `X` marks the two RIP displacements (jobs, sync):
/// `cmp byte [rcx+4],0 ; je ; mov rax,[jobs] ; test rax,rax ; je ; cmp dword [rax+40h],0 ; seta al ;
/// test al,al ; jne ret ; cmp byte [rcx+9],0 ; jne ret ; mov byte [rcx+9],1 ; mov rcx,[sync] ;
/// mov rax,[rcx] ; jmp [rax+18h] ; ret`
const X: u8 = 0;
const UPDATE: [u8; 0x36] = [
    0x80, 0x79, 0x04, 0x00, 0x74, 0x17, 0x48, 0x8b, 0x05, X, X, X, X, 0x48, 0x85, 0xc0, 0x74, 0x0b, 0x83, 0x78, 0x40, 0x00, 0x0f, 0x97,
    0xc0, 0x84, 0xc0, 0x75, 0x18, 0x80, 0x79, 0x09, 0x00, 0x75, 0x12, 0xc6, 0x41, 0x09, 0x01, 0x48, 0x8b, 0x0d, X, X, X, X, 0x48, 0x8b,
    0x01, 0x48, 0xff, 0x60, 0x18, 0xc3,
];
const UPDATE_JOBS_AT: usize = 9;
const UPDATE_SYNC_AT: usize = 0x2a;
/// `sub rsp,28h ; mov byte [rcx+8],1 ; mov word [rcx+0Eh],100h`: moved to the trampoline as is.
const TURN_END: [u8; 14] = [0x48, 0x83, 0xec, 0x28, 0xc6, 0x41, 0x08, 0x01, 0x66, 0xc7, 0x41, 0x0e, 0x00, 0x01];
/// The whole "sync round complete" handler, replaced by `round_complete`: `cmp byte [rcx+8],0 ; je ;
/// mov word [rcx+7],1 ; mov byte [rcx+9],0 ; ret ; mov word [rcx+8],0 ; ret`.
const ROUND_COMPLETE: [u8; 24] = [
    0x80, 0x79, 0x08, 0x00, 0x74, 0x0b, 0x66, 0xc7, 0x41, 0x07, 0x01, 0x00, 0xc6, 0x41, 0x09, 0x00, 0xc3, 0x66, 0xc7, 0x41, 0x08, 0x00,
    0x00, 0xc3,
];
const LOOKUP: [u8; 16] = [0x44, 0x8b, 0x49, 0x18, 0x44, 0x8b, 0xc2, 0x4c, 0x8b, 0x51, 0x10, 0x33, 0xd2, 0x41, 0x8b, 0xc0];
/// In "start check": `mov rcx,[net_manager]` at + 0x11, `call lookup` at + 0x18.
const START_CHECK_MANAGER_AT: usize = 0x11;
const START_CHECK_CALL_AT: usize = 0x18;
/// Start of `ack_on_receipt`: `push rbx ; sub rsp,60h ; cmp byte [rcx+38h],0`.
const ACK_ON_RECEIPT: [u8; 10] = [0x40, 0x53, 0x48, 0x83, 0xec, 0x60, 0x80, 0x79, 0x38, 0x00];
/// In `NetSnapshot::Process`: `mov rcx,[sync]` at + 0x67, `jmp ack_on_receipt` at + 0x78.
const PROCESS_SYNC_AT: usize = 0x67;
const PROCESS_JMP_AT: usize = 0x78;
/// `set_waiting`: `mov [rcx+1ah],dl ; test dl,dl ; jne ; mov byte [rcx+1ch],1 ; ret ;
/// mov [rcx+28h],r8d ; ret`.
const SET_WAITING: [u8; 17] = [0x88, 0x51, 0x1a, 0x84, 0xd2, 0x75, 0x05, 0xc6, 0x41, 0x1c, 0x01, 0xc3, 0x44, 0x89, 0x41, 0x28, 0xc3];

// Sync manager: session ID, "start check" entry of its vtable, our acknowledgement of the round owed.
const SYNC_SESSION: usize = 8;
const SYNC_START_CHECK: usize = 0x18;
const SYNC_ACK_OWED: usize = 0x38;
// Session: "is host", local player ID, network player by ID. Network player: last request reason.
const SESSION_IS_HOST: usize = 0x1c0;
const SESSION_LOCAL: usize = 0x148;
const SESSION_PLAYER: usize = 0x158;
const PLAYER_REASON: usize = 0x28;
// NetSnapshot: flags.
const SNAPSHOT_FLAGS: usize = 0x38;

static MODULE: AtomicUsize = AtomicUsize::new(0);
static TABLE: AtomicUsize = AtomicUsize::new(usize::MAX);
static TURN_END_ORIG: AtomicUsize = AtomicUsize::new(0);
/// The last snapshot handed to the game (`pack`), until a barrier entered by a load reads it.
static LAST_SNAPSHOT: AtomicU64 = AtomicU64::new(0);
/// The reload hooks are missing: a host that reloads everyone cannot be told from a lone resync, so
/// no check after a load is skipped.
static NEVER_SKIP: AtomicBool = AtomicBool::new(false);

/// Replaces the controller's "sync round complete" handler.
unsafe extern "C-unwind" fn round_complete(ctl: *mut u8) {
    let after_turn_end = AFTER_TURN_END.load(Ordering::Relaxed);
    if !complete_round(ctl, after_turn_end) {
        log("rejoin: a sync round that ended before this load did not end its turn barrier");
        return;
    }
    if let Some((_, _, host)) = network() {
        crate::reload_all::round_done(host);
    }
}

/// From now on every check after a load is sent (`reload_all.rs` could not install its hooks).
pub fn never_skip() {
    NEVER_SKIP.store(true, Ordering::Relaxed);
}

/// Are the barrier hooks in place?
pub fn installed() -> bool {
    TABLE.load(Ordering::Relaxed) != usize::MAX
}

/// The session the sync manager belongs to, the sync manager, and whether this machine hosts.
pub(crate) unsafe fn network() -> Option<(usize, usize, bool)> {
    let t = EXES.get(TABLE.load(Ordering::Relaxed))?;
    let session = session(t)?;
    Some((session, read(image(t.sync)), is_host(t)?))
}

/// `Civ6Proxy_RejoinKeepCheck()`: the host reloads everyone; the next load keeps its sync check.
pub(crate) unsafe extern "C-unwind" fn lua_keep_check(_l: *mut std::ffi::c_void) -> i32 {
    keep_next_check();
    log("rejoin: the host reloads everyone; the check after the next load is kept");
    0
}

/// Called by the snapshot guard (`snapshots.rs`) for each snapshot handed to the game, before the
/// game's own processing sends an owed acknowledgement.
pub unsafe fn snapshot_arrives(msg: *const u8) {
    let Some(t) = EXES.get(TABLE.load(Ordering::Relaxed)) else { return };
    let sync: usize = read(image(t.sync));
    let ack = sync != 0 && read::<u8>(sync + SYNC_ACK_OWED) != 0;
    LAST_SNAPSHOT.store(pack(read(msg as usize + SNAPSHOT_FLAGS), ack), Ordering::Relaxed);
}

unsafe fn image(address: u64) -> usize {
    MODULE.load(Ordering::Relaxed) + (address - BASE) as usize
}

unsafe fn read<T: Copy>(address: usize) -> T {
    std::ptr::read_unaligned(address as *const T)
}

/// The session the sync manager belongs to.
unsafe fn session(t: &Exe) -> Option<usize> {
    let sync: usize = read(image(t.sync));
    let manager: usize = read(image(t.net_manager));
    if sync == 0 || manager == 0 {
        return None;
    }
    let lookup: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(image(t.lookup));
    let session = lookup(manager, read(sync + SYNC_SESSION));
    (session != 0).then_some(session)
}

/// Is this machine the host of the session the sync manager belongs to? `None` without a session.
unsafe fn is_host(t: &Exe) -> Option<bool> {
    let session = session(t)?;
    let f: unsafe extern "C-unwind" fn(usize) -> u8 = std::mem::transmute(read::<usize>(read::<usize>(session) + SESSION_IS_HOST));
    Some(f(session) != 0)
}

/// Reason of the local player's last snapshot request.
unsafe fn local_reason(t: &Exe) -> Option<i32> {
    let session = session(t)?;
    let vt: usize = read(session);
    let local: unsafe extern "C-unwind" fn(usize) -> i32 = std::mem::transmute(read::<usize>(vt + SESSION_LOCAL));
    let player: unsafe extern "C-unwind" fn(usize, i32) -> usize = std::mem::transmute(read::<usize>(vt + SESSION_PLAYER));
    let p = player(session, local(session));
    (p != 0).then(|| read::<i32>(p + PLAYER_REASON))
}

/// Hooked "game turn ended": the barrier that follows is a real one, and any snapshot is history.
unsafe extern "C-unwind" fn turn_end(ctl: *mut u8) {
    AFTER_TURN_END.store(true, Ordering::Relaxed);
    LAST_SNAPSHOT.store(0, Ordering::Relaxed);
    crate::reload_all::turn_ended();
    let orig: unsafe extern "C-unwind" fn(*mut u8) = std::mem::transmute(TURN_END_ORIG.load(Ordering::Relaxed));
    orig(ctl)
}

/// Replaces the barrier update: the game's code, plus leaving a barrier entered by a load on a client
/// when the host is not waiting for its check.
unsafe extern "C-unwind" fn update(ctl: *mut u8) {
    let Some(t) = EXES.get(TABLE.load(Ordering::Relaxed)) else { return };
    if *ctl.add(CTL_CHECK_STARTED) != 0 {
        return;
    }
    let after_turn_end = AFTER_TURN_END.load(Ordering::Relaxed);
    let host = is_host(t);
    // A barrier entered by a load on a client: decided once, from the snapshot that was loaded.
    if !after_turn_end && host == Some(false) {
        let packed = LAST_SNAPSHOT.swap(0, Ordering::Relaxed);
        if packed != 0 {
            let load = local_reason(t).and_then(|reason| unpack(packed, reason));
            // Both are read: each is a request for this load only.
            let asked = take_keep();
            if crate::reload_all::take_keep() || asked {
                log(&describe("sync check after loading kept: the host reloaded everyone", load));
            } else if !NEVER_SKIP.load(Ordering::Relaxed) && skip(after_turn_end, host, load) {
                *ctl.add(CTL_IN_BARRIER) = 0;
                log(&describe("turn barrier after loading left without a sync check", load));
                return;
            } else {
                log(&describe("sync check after loading kept, the host waits for it", load));
            }
        }
    }
    if *ctl.add(CTL_JOBS) != 0 {
        let jobs: usize = read(image(t.jobs));
        if jobs != 0 && read::<u32>(jobs + JOBS_PENDING) != 0 {
            return;
        }
    }
    *ctl.add(CTL_CHECK_STARTED) = 1;
    AFTER_TURN_END.store(false, Ordering::Relaxed);
    let sync: usize = read(image(t.sync));
    let start: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(read::<usize>(read::<usize>(sync) + SYNC_START_CHECK));
    start(sync)
}

/// Are this exe's bytes and globals where the table says? `read(address, n)` returns n bytes.
fn fingerprint<'a>(t: &Exe, read: impl Fn(u64, usize) -> &'a [u8]) -> Result<(), String> {
    let rip = |b: &[u8], at: usize, next: u64| next.wrapping_add_signed(i64::from(i32::from_le_bytes(b[at..at + 4].try_into().unwrap())));
    let u = read(t.update, UPDATE.len());
    let masked = |i: usize| (UPDATE_JOBS_AT..UPDATE_JOBS_AT + 4).contains(&i) || (UPDATE_SYNC_AT..UPDATE_SYNC_AT + 4).contains(&i);
    if u.len() != UPDATE.len() || u.iter().zip(UPDATE).enumerate().any(|(i, (a, b))| !masked(i) && *a != b) {
        return Err(format!("barrier update: unexpected bytes at {:#x}", t.update));
    }
    if rip(u, UPDATE_JOBS_AT, t.update + UPDATE_JOBS_AT as u64 + 4) != t.jobs || rip(u, UPDATE_SYNC_AT, t.update + UPDATE_SYNC_AT as u64 + 4) != t.sync {
        return Err("barrier update: does not read the expected globals".into());
    }
    if read(t.turn_end, TURN_END.len()) != TURN_END {
        return Err(format!("turn end: unexpected bytes at {:#x}", t.turn_end));
    }
    if read(t.round_complete, ROUND_COMPLETE.len()) != ROUND_COMPLETE {
        return Err(format!("round complete: unexpected bytes at {:#x}", t.round_complete));
    }
    if read(t.lookup, LOOKUP.len()) != LOOKUP {
        return Err(format!("session lookup: unexpected bytes at {:#x}", t.lookup));
    }
    let s = read(t.start_check, START_CHECK_CALL_AT + 5);
    if s.len() != START_CHECK_CALL_AT + 5 || s[START_CHECK_MANAGER_AT..START_CHECK_MANAGER_AT + 3] != [0x48, 0x8b, 0x0d] || s[START_CHECK_CALL_AT] != 0xe8 {
        return Err(format!("start check: unexpected bytes at {:#x}", t.start_check));
    }
    if rip(s, START_CHECK_MANAGER_AT + 3, t.start_check + START_CHECK_MANAGER_AT as u64 + 7) != t.net_manager
        || rip(s, START_CHECK_CALL_AT + 1, t.start_check + START_CHECK_CALL_AT as u64 + 5) != t.lookup
    {
        return Err("start check: does not lead to the network manager and its lookup".into());
    }
    if read(t.ack_on_receipt, ACK_ON_RECEIPT.len()) != ACK_ON_RECEIPT {
        return Err(format!("acknowledgement on receipt: unexpected bytes at {:#x}", t.ack_on_receipt));
    }
    let p = read(t.snapshot_process, PROCESS_JMP_AT + 5);
    if p.len() != PROCESS_JMP_AT + 5
        || p[PROCESS_SYNC_AT..PROCESS_SYNC_AT + 3] != [0x48, 0x8b, 0x0d]
        || p[PROCESS_JMP_AT] != 0xe9
        || rip(p, PROCESS_SYNC_AT + 3, t.snapshot_process + PROCESS_SYNC_AT as u64 + 7) != t.sync
        || rip(p, PROCESS_JMP_AT + 1, t.snapshot_process + PROCESS_JMP_AT as u64 + 5) != t.ack_on_receipt
    {
        return Err(format!("NetSnapshot::Process: does not pass the sync manager to its acknowledgement at {:#x}", t.snapshot_process));
    }
    if read(t.set_waiting, SET_WAITING.len()) != SET_WAITING {
        return Err(format!("set waiting for a snapshot: unexpected bytes at {:#x}", t.set_waiting));
    }
    Ok(())
}

/// Called by DllMain: no exe code has run yet.
pub unsafe fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("rejoin: not installed (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("rejoin: turned off (rejoin_barrier=off)");
        return;
    }
    let module = win::GetModuleHandleW(std::ptr::null()) as usize;
    let at = |address: u64| module + (address - BASE) as usize;
    let mut reasons = Vec::new();
    let Some(i) = EXES.iter().position(|t| {
        crate::exe::for_this_game(t.name) && fingerprint(t, |address, n| std::slice::from_raw_parts(at(address) as *const u8, n)).map_err(|e| reasons.push(format!("{}: {e}", t.name))).is_ok()
    }) else {
        log(&format!("rejoin: unknown exe ({}), fix not installed", crate::exe::no_table(&reasons)));
        return;
    };
    let t = &EXES[i];
    MODULE.store(module, Ordering::Relaxed);
    TABLE.store(i, Ordering::Relaxed);
    // The turn-end hook first: without it, the update would take every barrier for one after a load.
    let turn_end_at = at(t.turn_end);
    match patch::install_at("rejoin turn end", turn_end_at, &TURN_END, turn_end_at + TURN_END.len(), turn_end as *const () as usize) {
        Ok(tramp) => TURN_END_ORIG.store(tramp, Ordering::Relaxed),
        Err(e) => {
            log(&format!("rejoin: {e}, fix not installed"));
            return;
        }
    }
    let update_at = at(t.update);
    match patch::install_at("rejoin barrier update", update_at, &[], update_at, update as *const () as usize) {
        Ok(_) => log(&format!("rejoin: no turn barrier after loading on clients ({})", t.name)),
        Err(e) => {
            log(&format!("rejoin: {e}, fix not installed"));
            return;
        }
    }
    // Needs both hooks above: they tell a barrier entered by a load from one entered at a turn end.
    if !guard_enabled(&cfg) {
        log("rejoin: stale round guard turned off (stale_round_guard=off)");
        return;
    }
    let round_at = at(t.round_complete);
    match patch::install_at("rejoin round complete", round_at, &[], round_at, round_complete as *const () as usize) {
        Ok(_) => log(&format!("rejoin: a sync round that ended before a load no longer ends that load's barrier ({})", t.name)),
        Err(e) => log(&format!("rejoin: {e}, stale round guard not installed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE_DIR: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam";
    const FILES: [&str; 6] = ["CivilizationVI_DX12.exe", "CivilizationVI.exe", "CivilizationVI_DX12.exe", "CivilizationVI.exe", "CivilizationVI_DX12.exe", "CivilizationVI.exe"];

    /// File offset of a virtual address, from the PE section table.
    fn offset(file: &[u8], address: u64) -> Option<usize> {
        let rd32 = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap()) as usize;
        let rd16 = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap()) as usize;
        let nt = rd32(0x3c);
        let sections = nt + 24 + rd16(nt + 20);
        let rva = (address - BASE) as usize;
        (0..rd16(nt + 6)).map(|i| sections + 40 * i).find_map(|s| {
            let (va, size, raw) = (rd32(s + 12), rd32(s + 16), rd32(s + 20));
            (rva >= va && rva < va + size).then(|| rva - va + raw)
        })
    }

    /// Each table matches its own installed exe, and only that one.
    #[test]
    fn bytes_in_installed_exes() {
        for (i, name) in FILES.iter().enumerate() {
            let Ok(file) = std::fs::read(crate::test_exe(EXE_DIR, i, name)) else {
                eprintln!("{name} missing, test skipped");
                continue;
            };
            let read = |address: u64, n: usize| offset(&file, address).map_or(&[][..], |o| &file[o..][..n]);
            for (j, t) in EXES.iter().enumerate() {
                let r = fingerprint(t, read);
                if i == j {
                    assert_eq!(r, Ok(()), "{} on {name}", t.name);
                } else {
                    assert!(r.is_err(), "the {} table must not match {name}", t.name);
                }
            }
        }
    }

    /// The 14-byte jump fits in the replaced function and in the moved instructions.
    #[test]
    fn sites_hold_the_jump() {
        assert!(UPDATE.len() >= 14);
        assert_eq!(UPDATE[UPDATE.len() - 1], 0xc3, "the update ends at its ret");
        assert_eq!(TURN_END.len(), 14);
        assert!(ROUND_COMPLETE.len() >= 14);
        assert_eq!(ROUND_COMPLETE[ROUND_COMPLETE.len() - 1], 0xc3, "the handler ends at its ret");
    }
}
