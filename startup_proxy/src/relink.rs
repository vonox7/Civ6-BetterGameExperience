//! Re-linking pairs relayed through the host: two players whose direct link failed when one of them
//! arrived go through the host for the rest of the game. BGE rebuilds the direct link during the
//! simultaneous turn start, without anyone leaving the game.
//!
//! What Civ6 does (Ghidra project `civ6-netcode`, DX12 exe of 2026-11-05):
//! - an arriving player receives from the host one `NetPeerInfoSteam(player, steamID)` per player
//!   already there, and opens a pending connection to each (the session's queue, one at a time). The
//!   other side accepts any connection carrying the session key, then each side sends its
//!   `NetIntroductionSteam` on the new link: the queue drops the pending connection, and
//!   `CreateNetPlayer` (`140812f90`) binds the player to the connection;
//! - with no answer for 20 s, the connection fails: `NetPeerFailure` to the host, which broadcasts
//!   `NetRelay(new, existing)` to everyone. Each machine records the pair in the relay manager
//!   (session + 0x60, table player → partners); messages between the two go through the host.
//!   Nothing retries the link. When the host leaves, each machine disconnects every player in its
//!   table (`14084f5d0`);
//! - Civ6's own path cannot link a pair that is already relayed: on the introduction of a relayed
//!   player it skips the queue, and `CreateNetPlayer` replaces the existing player ("Disconnecting
//!   the old connection"), which publishes `DelayedPlayerLeft`: the game would believe the player
//!   left and came back (pause, MPH's disconnect handling, desync).
//!
//! What BGE does (both players of the pair have BGE: the simultaneous turn start requires it):
//! - `start(partner, steamID)` opens a pending connection to the partner, as on arrival (the
//!   `NetPeerInfoSteam` handler is given a made-up message);
//! - the `NetIntroductionSteam` handler is hooked: an introduction from a player relayed with us,
//!   arriving on a connection that no player has yet, is the re-link. We bind the existing player
//!   to that connection in place (its connection at + 0x10, the connection → player table), drop
//!   our pending connection to it, and remove the pair from the relay table: Civ6 now sends to it
//!   directly. No departure is published;
//! - the `NetRelay` handler is hooked: a `NetRelay` for a pair already relayed is ignored. That is
//!   what the host sends back when our attempt fails; Civ6 would handle it by resending the
//!   introductions through the relay, and the partner would replace the player (departure published);
//! - a failed pending connection stays at the front of the queue (the host, which relays, does not
//!   answer `NetPeerFailure`): we pop it ourselves, otherwise it blocks the next attempt;
//! - `forget(a, b)` removes the pair from the local table, on every player with BGE, when the
//!   initiator announces the success (`partie.lua`): otherwise, when the host leaves, they would
//!   disconnect both players.
//!
//! The Lua side (`partie.lua`) picks the moment: the simultaneous turn start (orders held, nobody
//! plays, nothing in flight between the two). It says in the chat that it found a link through the
//! host and is fixing it, then the result, and holds the "ready" signal until the attempt is over.
//!
//! **A direct link lost during the game** (BGE-9AAB65, reverse on the DX12 1.0.12.72 exe, functions
//! found in the four exes by their bytes). Civ6 handles it in `ConnectionClosed`: the player leaves
//! our game at once (`140813940`, departure published), then we send `NetCloseConnection(player)`
//! to the host, which closes that player everywhere without checking its own link to it. One
//! machine with a bad link has every player it lost kicked out; in BGE-9AAB65, two clients lost the
//! same three players in the same second and the host, still linked to all of them, kicked them.
//! With the fixes on (`pol_actifs`: every machine has the same BGE):
//! - `ConnectionClosed` is detoured (inline: the transport reaches it by a path not found). A
//!   player other than the host, while our own link to the host is alive, is kept: its connection
//!   leaves the connection → player table, the player keeps none, the pair enters the relay table in
//!   both directions (`on_closed`, `keep_through_host`). Our messages to it now go through the host,
//!   which forwards any message carrying a final recipient without looking at its own table; the
//!   recipient takes the original sender from the message. No departure, nothing to the host;
//! - we send the partner `NetRelay(us, partner)` through the host (`tell_partner`): its own end of
//!   the link may not have closed yet. A `NetRelay` that does not come from the host is BGE's (Civ6
//!   sends it only from the host): the partner keeps us the same way, and Civ6's handling, which
//!   would resend the introductions, is never called (`partner_kept_us`);
//! - a player disconnected on purpose (closed by the host, left the game) goes through
//!   `disconnect` (session + 0xf0, hooked in both session vtables): marked for `DELIBERATE_MS`, its
//!   link is left to Civ6. So is a link to the host, the host's own links, and everything when our
//!   link to the host is gone (Civ6 then drops relayed players, as before);
//! - the pair stays relayed until the next simultaneous turn start, where the re-link above
//!   rebuilds the direct link.
//! Messages in flight on the lost link are lost, as before; a desync that follows is handled by the
//! resync.
//!
//! Addresses of both exes of 2026-11-05 (`EXES`), checked byte by byte at startup.

use crate::{log, win};

#[path = "relink_regle.rs"]
mod regle;
pub use regle::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

/// Base of the exe's Ghidra addresses.
const BASE: u64 = 0x1_4000_0000;

/// The "process" entry of message vtables (destructor, text, write, read, process).
const PROCESS: usize = 4;

/// Everything that depends on the exe (Ghidra addresses, base `0x140000000`).
struct Exe {
    name: &'static str,
    /// Vtables of `NetIntroductionSteam`, `NetRelay` and `NetPeerInfoSteam`, and their five entries.
    intro: (u64, [u64; 5]),
    relay: (u64, [u64; 5]),
    peer_info: (u64, [u64; 5]),
    /// Vtables of the messages a player sends on every new link, in the order of `REPEATED`.
    repeated: [(u64, [u64; 5]); 3],
    /// The network manager (a global pointer): connections at + 0x88, sessions at + 0x10.
    net_manager: u64,
    /// Offset, in the `NetIntroductionSteam` handler, of the `mov rcx,[rip+…]` that reads it.
    net_manager_read_at: u64,
    queue_front: u64,
    queue_pop: u64,
    connection: u64,
    connection_set_steam: u64,
    player_find: u64,
    map_slot: u64,
    relay_erase: u64,
    relay_contains: u64,
    /// Lost links (see "Keeping a pair through the host"): `ConnectionClosed`, the two session vtables
    /// (Steam and EOS: their + 0x108 is the `ConnectionClosed` thunk, their + 0xf0 `disconnect`),
    /// the relay table's insert (key → partner list) and the list's push, the erase of the
    /// connection → player table.
    closed: u64,
    sessions: [u64; 2],
    disconnect: u64,
    relay_insert: u64,
    relay_push: u64,
    map_erase: u64,
}

/// First bytes of the called functions, the same in both exes, in this order: queue_front,
/// queue_pop, connection, connection_set_steam, player_find, map_slot, relay_erase, relay_contains.
const PROLOGUES: [(&str, [u8; 12]); 8] = [
    ("queue front", [0x48, 0x8b, 0x41, 0x18, 0x48, 0x2b, 0x41, 0x10, 0x48, 0xa9, 0xf8, 0xff]),
    ("queue pop", [0x48, 0x89, 0x74, 0x24, 0x10, 0x57, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b]),
    ("connection", [0x4c, 0x8b, 0x01, 0x49, 0x8b, 0xc8, 0x49, 0x8b, 0x40, 0x08, 0x80, 0x78]),
    ("connection steamID", [0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x74, 0x24, 0x10, 0x57, 0x48]),
    ("player", [0x40, 0x53, 0x48, 0x83, 0xec, 0x10, 0x44, 0x8b, 0x59, 0x28, 0x44, 0x8b]),
    ("connection table slot", [0x48, 0x83, 0xec, 0x58, 0x44, 0x8b, 0x02, 0x33, 0xd2, 0x44, 0x8b, 0x49]),
    ("relayed player erase", [0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x6c, 0x24, 0x10, 0x48, 0x89]),
    ("relayed pair?", [0x48, 0x83, 0xec, 0x18, 0x44, 0x8b, 0x51, 0x10, 0x44, 0x8b, 0xca, 0x4c]),
];

/// First bytes of `ConnectionClosed(session, player, notify)`, the same in the four exes: up to the
/// call of the player's ID getter, no relative operand. The detour copies the first
/// `CLOSED_PROLOGUE` bytes (`mov [rsp+18h],r8b ; push rbp/rsi/rdi/r13/r14/r15`) into its trampoline.
const CLOSED_BYTES: [u8; 74] = [
    0x44, 0x88, 0x44, 0x24, 0x18, 0x55, 0x56, 0x57, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0xac, 0x24, 0xf8, 0xfd, 0xff, 0xff,
    0x48, 0x81, 0xec, 0x08, 0x03, 0x00, 0x00, 0x33, 0xf6, 0x48, 0xc7, 0x44, 0x24, 0x68, 0x0f, 0x00, 0x00, 0x00, 0x40, 0x32, 0xff, 0x48,
    0x89, 0x74, 0x24, 0x60, 0x40, 0x88, 0xbd, 0x58, 0x02, 0x00, 0x00, 0x4c, 0x8b, 0xfa, 0x40, 0x88, 0x74, 0x24, 0x50, 0x4c, 0x8b, 0xf1,
    0x48, 0x85, 0xd2, 0x74, 0x0a, 0x48, 0x8b, 0xca,
];
const CLOSED_PROLOGUE: usize = 14;
/// `mov r8b,1 ; jmp ConnectionClosed`, 0x10 bytes before it: the entry + 0x108 of both session
/// vtables (`notify` = 1).
const CLOSED_THUNK: [u8; 4] = [0x41, 0xb0, 0x01, 0xe9];
/// `disconnect(session, player)` (session + 0xf0): its start, and at + 0x6a the tail call of
/// `ConnectionClosed` for a relayed player (`jmp [r8+108h]`) followed by the read of the transport
/// (`mov rcx,[r14+28h]`), which closes the link of a player linked directly.
const DISCONNECT_BYTES: [u8; 43] = [
    0x40, 0x55, 0x53, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0xac, 0x24, 0x48, 0xfe, 0xff, 0xff, 0x48, 0x81, 0xec, 0xb8, 0x02, 0x00, 0x00,
    0x48, 0x8b, 0x01, 0x44, 0x8b, 0xfa, 0x4c, 0x8b, 0xf1, 0xff, 0x90, 0x70, 0x02, 0x00, 0x00, 0x48, 0x8b, 0xc8, 0x41, 0x8b, 0xd7,
];
const DISCONNECT_TAIL: (u64, [u8; 11]) = (0x6a, [0x49, 0xff, 0xa0, 0x08, 0x01, 0x00, 0x00, 0x49, 0x8b, 0x4e, 0x28]);
/// Session entries used: send to a player (+ 0xa8, routed through the relay table) and "leaving"
/// (+ 0x2b8, `movzx eax,byte [rcx+81h] ; ret`).
const SESSION_SEND: usize = 0xa8;
const SEND_BYTES: [u8; 49] = [
    0x48, 0x89, 0x5c, 0x24, 0x18, 0x55, 0x56, 0x57, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0xac, 0x24, 0x70, 0xfe, 0xff, 0xff, 0x48, 0x81,
    0xec, 0x90, 0x02, 0x00, 0x00, 0x48, 0x8b, 0x01, 0x41, 0x0f, 0xb6, 0xf1, 0x45, 0x8b, 0xf0, 0x48, 0x8b, 0xfa, 0x48, 0x8b, 0xd9, 0xff,
    0x90, 0x70, 0x02, 0x00, 0x00,
];
const SESSION_LEAVING: usize = 0x2b8;
const SESSION_LEAVING_FLAG: usize = 0x81;
const LEAVING_BYTES: [u8; 8] = [0x0f, 0xb6, 0x81, 0x81, 0x00, 0x00, 0x00, 0xc3];
const SESSION_DISCONNECT: usize = 0xf0;
const SESSION_CLOSED: usize = 0x108;
/// Relay table insert, partner list push, erase of the connection → player table.
const RELAY_INSERT_BYTES: [u8; 16] = [0x40, 0x53, 0x48, 0x83, 0xec, 0x60, 0x44, 0x8b, 0x02, 0x48, 0x8b, 0xd9, 0x44, 0x8b, 0x49, 0x10];
const RELAY_PUSH_BYTES: [u8; 16] = [0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x41, 0x08, 0x48, 0x8b];
const MAP_ERASE_BYTES: [u8; 32] = [
    0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x74, 0x24, 0x10, 0x48, 0x89, 0x7c, 0x24, 0x18, 0x41, 0x56, 0x48, 0x83, 0xec, 0x20, 0x8b,
    0x71, 0x14, 0x48, 0x8b, 0xf9, 0x8b, 0x0a, 0x4c, 0x8b, 0xf2,
];

/// The DX11 addresses were found function by function as for the network message guard (same bytes
/// except relative displacements, same size in `.pdata`); tool: `Tools\civ6-dx11-map\relais_map.py`.
const EXES: [Exe; 4] = [
    Exe {
        name: "DX12 1.0.12.74",
        intro: (0x1_4105_7510, [0x1_4085_17e0, 0x1_4085_19b0, 0x1_4085_1e80, 0x1_4085_1ee0, 0x1_4085_1a10]),
        relay: (0x1_4105_0c30, [0x1_4081_8ba0, 0x1_4080_f650, 0x1_4080_b000, 0x1_4080_b050, 0x1_4081_0ca0]),
        peer_info: (0x1_4105_74e8, [0x1_4085_17e0, 0x1_4085_19e0, 0x1_4085_1e80, 0x1_4085_1ee0, 0x1_4085_1d80]),
        repeated: [
            (0x1_4105_0c80, [0x1_4080_e500, 0x1_4080_f5f0, 0x1_4081_1550, 0x1_4081_1ec0, 0x1_4081_0970]),
            (0x1_4105_0ca8, [0x1_4081_8ba0, 0x1_4080_f1c0, 0x1_4081_1220, 0x1_4081_17a0, 0x1_4080_f890]),
            (0x1_4105_0d20, [0x1_4081_8ba0, 0x1_4080_f720, 0x1_4081_1220, 0x1_4081_17a0, 0x1_4081_1060]),
        ],
        net_manager: 0x1_4239_2ef8,
        net_manager_read_at: 0x52,
        queue_front: 0x1_4084_d860,
        queue_pop: 0x1_4084_d8b0,
        connection: 0x1_4083_8250,
        connection_set_steam: 0x1_4084_ef90,
        player_find: 0x1_4081_3610,
        map_slot: 0x1_4081_2930,
        relay_erase: 0x1_4084_fcb0,
        relay_contains: 0x1_4084_f6c0,
        closed: 0x1_4083_bda0,
        sessions: [0x1_4105_2598, 0x1_4105_50e8],
        disconnect: 0x1_4083_a4e0,
        relay_insert: 0x1_4084_f110,
        relay_push: 0x1_40b5_0400,
        map_erase: 0x1_4081_4160,
    },
    Exe {
        name: "DX11 1.0.12.74",
        intro: (0x1_4104_7f80, [0x1_4084_f3f0, 0x1_4084_f5c0, 0x1_4084_fa90, 0x1_4084_faf0, 0x1_4084_f620]),
        relay: (0x1_4104_16f0, [0x1_4080_d2a0, 0x1_4080_e5d0, 0x1_4081_0500, 0x1_4081_0e00, 0x1_4080_fc20]),
        peer_info: (0x1_4104_7f58, [0x1_4084_f3f0, 0x1_4084_f5f0, 0x1_4084_fa90, 0x1_4084_faf0, 0x1_4084_f990]),
        repeated: [
            (0x1_4104_1740, [0x1_4080_d480, 0x1_4080_e570, 0x1_4081_04d0, 0x1_4081_0dd0, 0x1_4080_f8f0]),
            (0x1_4104_1768, [0x1_4080_d2a0, 0x1_4080_e140, 0x1_4081_01a0, 0x1_4081_1040, 0x1_4080_e810]),
            (0x1_4104_17e0, [0x1_4080_d2a0, 0x1_4080_e6a0, 0x1_4081_01a0, 0x1_4081_1040, 0x1_4080_ffe0]),
        ],
        net_manager: 0x1_4235_b878,
        net_manager_read_at: 0x52,
        queue_front: 0x1_4084_b520,
        queue_pop: 0x1_4084_b570,
        connection: 0x1_4083_60b0,
        connection_set_steam: 0x1_4084_cbc0,
        player_find: 0x1_4081_27d0,
        map_slot: 0x1_4081_1950,
        relay_erase: 0x1_4084_d8e0,
        relay_contains: 0x1_4084_d2f0,
        closed: 0x1_4083_9c00,
        sessions: [0x1_4104_3038, 0x1_4104_5b88],
        disconnect: 0x1_4083_8340,
        relay_insert: 0x1_4084_cd40,
        relay_push: 0x1_40b4_1c00,
        map_erase: 0x1_4081_3320,
    },
    Exe {
        name: "DX12 1.0.12.58",
        intro: (0x1_4105_2220, [0x1_4084_ae60, 0x1_4084_b030, 0x1_4084_b500, 0x1_4084_b560, 0x1_4084_b090]),
        relay: (0x1_4104_b990, [0x1_4081_3490, 0x1_4080_9e40, 0x1_4080_ba00, 0x1_4080_c5f0, 0x1_4080_b490]),
        peer_info: (0x1_4105_21f8, [0x1_4084_ae60, 0x1_4084_b060, 0x1_4084_b500, 0x1_4084_b560, 0x1_4084_b400]),
        repeated: [
            (0x1_4104_b9e0, [0x1_4080_8cf0, 0x1_4080_9de0, 0x1_4080_bcf0, 0x1_4080_c5c0, 0x1_4080_b160]),
            (0x1_4104_ba08, [0x1_4081_3490, 0x1_4080_99b0, 0x1_4080_be10, 0x1_4080_c8a0, 0x1_4080_a080]),
            (0x1_4104_ba80, [0x1_4081_3490, 0x1_4080_9f10, 0x1_4080_be10, 0x1_4080_c8a0, 0x1_4080_b850]),
        ],
        net_manager: 0x1_4238_ddf8,
        net_manager_read_at: 0x52,
        queue_front: 0x1_4084_6e00,
        queue_pop: 0x1_4084_6e60,
        connection: 0x1_4083_1780,
        connection_set_steam: 0x1_4084_84b0,
        player_find: 0x1_4080_df00,
        map_slot: 0x1_4080_d1b0,
        relay_erase: 0x1_4084_9220,
        relay_contains: 0x1_4084_8c30,
        closed: 0x1_4083_54d0,
        sessions: [0x1_4104_d2d8, 0x1_4104_fe28],
        disconnect: 0x1_4083_3c10,
        relay_insert: 0x1_4084_8570,
        relay_push: 0x1_4084_9370,
        map_erase: 0x1_4080_ea50,
    },
    Exe {
        name: "DX11 1.0.12.58",
        intro: (0x1_4104_1d00, [0x1_4084_a980, 0x1_4084_ab50, 0x1_4084_b020, 0x1_4084_b080, 0x1_4084_abb0]),
        relay: (0x1_4103_b450, [0x1_4080_8500, 0x1_4080_95e0, 0x1_4080_5000, 0x1_4080_b840, 0x1_4080_ac30]),
        peer_info: (0x1_4104_1cd8, [0x1_4084_a980, 0x1_4084_ab80, 0x1_4084_b020, 0x1_4084_b080, 0x1_4084_af20]),
        repeated: [
            (0x1_4103_b4a0, [0x1_4080_8460, 0x1_4080_9580, 0x1_4080_b4f0, 0x1_4080_bf70, 0x1_4080_a900]),
            (0x1_4103_b4c8, [0x1_4080_8500, 0x1_4080_9150, 0x1_4080_b1c0, 0x1_4080_b780, 0x1_4080_9820]),
            (0x1_4103_b540, [0x1_4080_8500, 0x1_4080_96b0, 0x1_4080_b1c0, 0x1_4080_b780, 0x1_4080_aff0]),
        ],
        net_manager: 0x1_4235_57f8,
        net_manager_read_at: 0x52,
        queue_front: 0x1_4084_6970,
        queue_pop: 0x1_4084_69c0,
        connection: 0x1_4083_14a0,
        connection_set_steam: 0x1_4084_8130,
        player_find: 0x1_4080_d6c0,
        map_slot: 0x1_4080_c970,
        relay_erase: 0x1_4084_8e50,
        relay_contains: 0x1_4084_8860,
        closed: 0x1_4083_5040,
        sessions: [0x1_4103_cdb8, 0x1_4103_f908],
        disconnect: 0x1_4083_3780,
        relay_insert: 0x1_4084_82b0,
        relay_push: 0x1_4084_8fa0,
        map_erase: 0x1_4080_e210,
    },
];

// Layout of the network objects, the same in both exes (read from the session's getters:
// `mov rax,[rcx+48h] ; ret` etc., checked every time the session is used).
const SESSION_PLAYERS: usize = 0x40;
const SESSION_QUEUE: usize = 0x48;
const SESSION_RELAYS: usize = 0x60;
/// The session's getters (entries of its vtable) and their bytes: queue, players, relays.
const GETTERS: [(usize, [u8; 5]); 3] =
    [(0x268, [0x48, 0x8b, 0x41, 0x48, 0xc3]), (0x270, [0x48, 0x8b, 0x41, 0x40, 0xc3]), (0x288, [0x48, 0x8b, 0x41, 0x60, 0xc3])];
/// Player manager: our player ID, table connection → player (table object).
const PLAYERS_LOCAL: usize = 0x08;
const PLAYERS_CONNECTIONS: usize = 0x40;
/// Network player: its connection (0 while relayed).
const PLAYER_CONNECTION: usize = 0x10;
/// Pending connection: target player, state (0xb: failed).
const PENDING_PLAYER: usize = 0x50;
const PENDING_STATE: usize = 0x5c;
/// Network message: arrival connection; `NetIntroductionSteam` and `NetPeerInfoSteam`: player,
/// steamID; `NetRelay`: new, existing.
const MSG_CONNECTION: usize = 0x10;
const MSG_PLAYER: usize = 0x38;
const MSG_STEAM: usize = 0x3c;
const MSG_RELAY_EXISTING: usize = 0x3c;
/// Size of the made-up `NetPeerInfoSteam` message (its handler only reads + 0x38 to + 0x44).
const MSG_SIZE: usize = 0x80;
/// Player manager: the host's player ID. Network player: its ID (the getter `mov eax,[rcx+14h]`
/// called at the start of `ConnectionClosed`).
const PLAYERS_HOST: usize = 0x04;
const PLAYER_ID: usize = 0x14;
/// Network message: the original sender, set on arrival (`NetRelay` sent by a client and
/// forwarded by the host: the client).
const MSG_SENDER: usize = 0x24;
/// `NetRelay`: message type (the same in the four exes, read in the factory that sets its vtable)
/// and size (the factory allocates 0x40 bytes).
const RELAY_TYPE: u32 = 0x4b5;
const RELAY_SIZE: usize = 0x40;

type Process = unsafe extern "C-unwind" fn(*mut u8, *mut c_void);

static MODULE: AtomicUsize = AtomicUsize::new(0);
static TABLE: AtomicUsize = AtomicUsize::new(usize::MAX);
static SESSION: AtomicUsize = AtomicUsize::new(0);
static ORIG_INTRO: AtomicUsize = AtomicUsize::new(0);
static ORIG_RELAY: AtomicUsize = AtomicUsize::new(0);
static ORIG_REPEATED: [AtomicUsize; 3] = [AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)];
/// Recently re-linked connections, and until when their repeated messages are dropped.
static RECENT: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());

/// The attempt in progress: partner and start time (ms).
struct Attempt {
    partner: i32,
    start_ms: u64,
}
static ATTEMPT: Mutex<Option<Attempt>> = Mutex::new(None);
/// Bit n: player n was linked directly by BGE since the last attempt started (`state`).
static RELINKED: AtomicU64 = AtomicU64::new(0);

fn table() -> Option<&'static Exe> {
    EXES.get(TABLE.load(Ordering::Relaxed))
}

fn now_ms() -> u64 {
    win::qpc_ms(win::qpc()) as u64
}

unsafe fn image(address: u64) -> usize {
    MODULE.load(Ordering::Relaxed) + (address - BASE) as usize
}

unsafe fn read<T: Copy>(address: usize) -> T {
    std::ptr::read_unaligned(address as *const T)
}

/// A valid Civ6 session (its getters have the expected bytes)?
unsafe fn session_valid(s: usize) -> bool {
    if s == 0 {
        return false;
    }
    let vt: usize = read(s);
    if vt == 0 {
        return false;
    }
    GETTERS.iter().all(|(entry, bytes)| {
        let f: usize = read(vt + entry);
        f != 0 && std::slice::from_raw_parts(f as *const u8, bytes.len()) == bytes
    })
}

/// A new game (the in-game interface loads): forget what belongs to the previous one.
pub fn new_game() {
    SESSION.store(0, Ordering::Relaxed);
    *ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RELINKED.store(0, Ordering::Relaxed);
    RECENT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    KEPT.store(0, Ordering::Relaxed);
}

/// The sessions the network manager lists (table: buckets at + 0x10, their number at + 0x18; entry:
/// session at + 8, next at + 0x10). Civ6 removes a session from this table when it frees it.
unsafe fn listed_sessions() -> Vec<usize> {
    let mut out = Vec::new();
    let Some(t) = table() else { return out };
    let manager: usize = read(image(t.net_manager));
    if manager == 0 {
        return out;
    }
    let buckets: usize = read(manager + 0x10);
    let n: u32 = read(manager + 0x18);
    if buckets == 0 || n == 0 || n > 4096 {
        return out;
    }
    let end: usize = read(buckets + 8 * n as usize);
    for i in 0..n as usize {
        let mut e: usize = read(buckets + 8 * i);
        let mut guard = 0;
        while e != 0 && e != end && guard < 64 {
            let s: usize = read(e + 8);
            if s != 0 {
                out.push(s);
            }
            e = read(e + 0x10);
            guard += 1;
        }
    }
    out
}

/// The game's session: the one seen with the last handled message while Civ6 still lists it,
/// otherwise the first valid one of the network manager.
unsafe fn session() -> Option<usize> {
    let s = choose(SESSION.load(Ordering::Relaxed), &listed_sessions(), |s| session_valid(s));
    SESSION.store(s.unwrap_or(0), Ordering::Relaxed);
    s
}

unsafe fn object(s: usize, offset: usize) -> Option<usize> {
    let o: usize = read(s + offset);
    (o != 0).then_some(o)
}

unsafe fn local(s: usize) -> Option<i32> {
    Some(read(object(s, SESSION_PLAYERS)? + PLAYERS_LOCAL))
}

/// The player directly linked by this connection (reseau.rs). On the game's main thread.
pub(crate) fn player_of(conn: u32) -> Option<i32> {
    unsafe {
        let t = table()?;
        let pm = object(session()?, SESSION_PLAYERS)?;
        let find: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(image(t.player_find));
        (0..64u32).find(|&p| {
            let np = find(pm, p);
            np != 0 && read::<u32>(np + PLAYER_CONNECTION) == conn
        }).map(|p| p as i32)
    }
}

unsafe fn relayed(s: usize, a: i32, b: i32) -> bool {
    let (Some(t), Some(r)) = (table(), object(s, SESSION_RELAYS)) else { return false };
    let f: unsafe extern "C-unwind" fn(usize, u32, i32) -> u8 = std::mem::transmute(image(t.relay_contains));
    f(r, a as u32, b) != 0
}

/// Does a Civ6 integer → value table (buckets at + 8, number of buckets at + 0x10; entry: key + 0,
/// value + 8, next + 0x10) contain the key?
unsafe fn map_contains(t: usize, key: u32) -> bool {
    let buckets: usize = read(t + 8);
    let n: u32 = read(t + 0x10);
    if buckets == 0 || n == 0 {
        return false;
    }
    let end: usize = read(buckets + 8 * n as usize);
    let mut e: usize = read(buckets + 8 * (key % n) as usize);
    let mut guard = 0;
    while e != 0 && e != end && guard < 4096 {
        if read::<u32>(e) == key {
            return true;
        }
        e = read(e + 0x10);
        guard += 1;
    }
    false
}

/// Removes `b` from the partners of `a` in the relay table (entry: key + 0, vector + 8 / + 0x10,
/// next + 0x20; buckets at + 8, count at + 0x10); erases the entry of `a` if it becomes empty.
unsafe fn remove_partner(r: usize, a: i32, b: i32) {
    let Some(t) = table() else { return };
    let buckets: usize = read(r + 8);
    let n: u32 = read(r + 0x10);
    if buckets == 0 || n == 0 {
        return;
    }
    let mut e: usize = read(buckets + 8 * (a as u32 % n) as usize);
    let mut guard = 0;
    while e != 0 && guard < 4096 {
        if read::<i32>(e) == a {
            let begin: usize = read(e + 8);
            let end: usize = read(e + 0x10);
            if begin != 0 && end >= begin {
                let mut list: Vec<i32> = std::slice::from_raw_parts(begin as *const i32, (end - begin) / 4).to_vec();
                let left = remove_from(&mut list, b);
                if left < (end - begin) / 4 {
                    std::ptr::copy_nonoverlapping(list.as_ptr(), begin as *mut i32, left);
                    *((e + 0x10) as *mut usize) = begin + 4 * left;
                }
                if left == 0 {
                    let erase: unsafe extern "C-unwind" fn(usize, *const u32) -> i32 = std::mem::transmute(image(t.relay_erase));
                    let key = a as u32;
                    erase(r, &key);
                }
            }
            return;
        }
        e = read(e + 0x20);
        guard += 1;
    }
}

/// Removes the pair on both sides; true if it was in the table.
unsafe fn remove_pair(s: usize, a: i32, b: i32) -> bool {
    let Some(r) = object(s, SESSION_RELAYS) else { return false };
    let before = relayed(s, a, b) || relayed(s, b, a);
    remove_partner(r, a, b);
    remove_partner(r, b, a);
    before
}

/// The pairs of the relay table, each once (a < b).
unsafe fn pairs(s: usize) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let Some(r) = object(s, SESSION_RELAYS) else { return out };
    let buckets: usize = read(r + 8);
    let n: u32 = read(r + 0x10);
    if buckets == 0 || n == 0 || n > 4096 {
        return out;
    }
    let end: usize = read(buckets + 8 * n as usize);
    for i in 0..n as usize {
        let mut e: usize = read(buckets + 8 * i);
        let mut guard = 0;
        while e != 0 && e != end && guard < 4096 {
            let a: i32 = read(e);
            let begin: usize = read(e + 8);
            let end_v: usize = read(e + 0x10);
            if begin != 0 && end_v >= begin && end_v - begin < 4 * 64 {
                for &b in std::slice::from_raw_parts(begin as *const i32, (end_v - begin) / 4) {
                    let p = (a.min(b), a.max(b));
                    if !out.contains(&p) {
                        out.push(p);
                    }
                }
            }
            e = read(e + 0x20);
            guard += 1;
        }
    }
    out.sort();
    out
}

/// The pending connection at the front of the queue: (address, player, state).
unsafe fn queue_front(s: usize) -> Option<(usize, i32, i32)> {
    let t = table()?;
    let q = object(s, SESSION_QUEUE)?;
    let f: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(image(t.queue_front));
    let p = f(q);
    (p != 0).then(|| (p, read(p + PENDING_PLAYER), read(p + PENDING_STATE)))
}

unsafe fn pop_front(s: usize, succeeded: bool) {
    let (Some(t), Some(q)) = (table(), object(s, SESSION_QUEUE)) else { return };
    let f: unsafe extern "C-unwind" fn(usize, u8) = std::mem::transmute(image(t.queue_pop));
    f(q, succeeded as u8);
}

/// Hooked introduction. Re-link: a player relayed with us introduces itself on a connection that no
/// player has, and its network player has no connection. Otherwise, the original handler.
unsafe extern "C-unwind" fn intro(msg: *mut u8, s: *mut c_void) {
    let s = s as usize;
    if session_valid(s) {
        SESSION.store(s, Ordering::Relaxed);
        if !msg.is_null() && relink(msg as usize, s) {
            return;
        }
    }
    let orig: Process = std::mem::transmute(ORIG_INTRO.load(Ordering::Relaxed));
    orig(msg, s as *mut c_void)
}

unsafe fn relink(msg: usize, s: usize) -> bool {
    let Some(t) = table() else { return false };
    let Some(me) = local(s) else { return false };
    let player: i32 = read(msg + MSG_PLAYER);
    let conn: u32 = read(msg + MSG_CONNECTION);
    if player < 0 || player == me || conn == 0 || !relayed(s, me, player) {
        return false;
    }
    let Some(pm) = object(s, SESSION_PLAYERS) else { return false };
    if map_contains(pm + PLAYERS_CONNECTIONS, conn) {
        return false; // arrived through the relay (the host's connection)
    }
    let find: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(image(t.player_find));
    let np = find(pm, player as u32);
    if np == 0 || read::<u32>(np + PLAYER_CONNECTION) != 0 {
        return false;
    }
    // As the original handler does: steamID on the connection, and our pending connection to the
    // player removed (succeeded).
    let steam: u64 = read(msg + MSG_STEAM);
    let manager: usize = read(image(t.net_manager));
    if manager != 0 {
        let connection: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(image(t.connection));
        let c = connection(manager + 0x88, conn);
        if c != 0 {
            let set_steam: unsafe extern "C-unwind" fn(usize, u64, u8) = std::mem::transmute(image(t.connection_set_steam));
            set_steam(c, steam, 0);
        }
    }
    if let Some((_, target, _)) = queue_front(s) {
        if target == player {
            pop_front(s, true);
        }
    }
    // The existing network player takes the connection: no replacement, no departure published.
    *((np + PLAYER_CONNECTION) as *mut u32) = conn;
    let slot: unsafe extern "C-unwind" fn(usize, *const u32) -> *mut usize = std::mem::transmute(image(t.map_slot));
    let v = slot(pm + PLAYERS_CONNECTIONS, &conn);
    if !v.is_null() {
        *v = np;
    }
    remove_pair(s, me, player);
    if (0..64).contains(&player) {
        RELINKED.fetch_or(1u64 << player, Ordering::Relaxed);
        KEPT.fetch_and(!(1u64 << player), Ordering::Relaxed);
    }
    {
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        let now = now_ms();
        recent.retain(|&(c, until)| c != conn && until > now);
        recent.push((conn, now + REPEATED_MS));
    }
    log(&format!("relink: player {player} linked directly (connection {conn}), pair {me}-{player} removed from the relay"));
    true
}

/// Hooked `NetRelay`: a pair already relayed is ignored (the host sends it back when an attempt
/// fails; handling it would resend the introductions and publish a departure).
unsafe extern "C-unwind" fn relay(msg: *mut u8, s: *mut c_void) {
    let s = s as usize;
    if session_valid(s) && !msg.is_null() {
        SESSION.store(s, Ordering::Relaxed);
        let a: i32 = read(msg as usize + MSG_PLAYER);
        let b: i32 = read(msg as usize + MSG_RELAY_EXISTING);
        if relayed(s, a, b) {
            log(&format!("relink: NetRelay {a}-{b} already known, ignored"));
            return;
        }
        if partner_kept_us(msg as usize, s, a, b) {
            return;
        }
        log(&format!("relink: NetRelay {a}-{b} (direct link failed, relayed through the host)"));
    }
    let orig: Process = std::mem::transmute(ORIG_RELAY.load(Ordering::Relaxed));
    orig(msg, s as *mut c_void)
}

// ---- Keeping a pair through the host when its direct link is lost (BGE-9AAB65) ----

/// Players disconnected on purpose (`disconnect`), and until when.
static DELIBERATE: Mutex<Vec<(i32, u64)>> = Mutex::new(Vec::new());
/// Bit n: player n was kept through the host by BGE (`keep_through_host`) and is still relayed.
static KEPT: AtomicU64 = AtomicU64::new(0);
static TRAMP_CLOSED: AtomicUsize = AtomicUsize::new(0);
static ORIG_DISCONNECT: AtomicUsize = AtomicUsize::new(0);

type Closed = unsafe extern "C-unwind" fn(usize, usize, u8);
type Disconnect = unsafe extern "C-unwind" fn(usize, i32);

/// Marks the player disconnected on purpose; true if it was (and the mark is consumed).
fn deliberate(player: i32, mark: bool) -> bool {
    let now = now_ms();
    let mut d = DELIBERATE.lock().unwrap_or_else(|e| e.into_inner());
    d.retain(|&(_, until)| until > now);
    if mark {
        d.retain(|&(p, _)| p != player);
        d.push((player, now + DELIBERATE_MS));
        return true;
    }
    let was = d.iter().any(|&(p, _)| p == player);
    d.retain(|&(p, _)| p != player);
    was
}

fn kept(player: i32) -> bool {
    (0..64).contains(&player) && KEPT.load(Ordering::Relaxed) & (1u64 << player) != 0
}

/// Adds `b` to the partners of `a` in the relay table, if it is not there.
unsafe fn add_partner(r: usize, a: i32, b: i32) {
    let Some(t) = table() else { return };
    let contains: unsafe extern "C-unwind" fn(usize, u32, i32) -> u8 = std::mem::transmute(image(t.relay_contains));
    if contains(r, a as u32, b) != 0 {
        return;
    }
    let insert: unsafe extern "C-unwind" fn(usize, *const u32) -> usize = std::mem::transmute(image(t.relay_insert));
    let push: unsafe extern "C-unwind" fn(usize, *const i32) = std::mem::transmute(image(t.relay_push));
    let key = a as u32;
    let list = insert(r, &key);
    if list != 0 {
        push(list, &b);
    }
}

/// The pair (us, `player`) goes through the host: the player's connection is dropped from the
/// connection → player table, the player keeps no connection (as a relayed player), the pair enters
/// the relay table in both directions. The network player stays: no departure is published.
unsafe fn keep_through_host(s: usize, me: i32, player: i32, np: usize) -> bool {
    let Some(t) = table() else { return false };
    let (Some(pm), Some(r)) = (object(s, SESSION_PLAYERS), object(s, SESSION_RELAYS)) else { return false };
    let conn: u32 = read(np + PLAYER_CONNECTION);
    if conn != 0 {
        let erase: unsafe extern "C-unwind" fn(usize, *const u32) -> i32 = std::mem::transmute(image(t.map_erase));
        erase(pm + PLAYERS_CONNECTIONS, &conn);
        *((np + PLAYER_CONNECTION) as *mut u32) = 0;
    }
    add_partner(r, me, player);
    add_partner(r, player, me);
    if (0..64).contains(&player) {
        KEPT.fetch_or(1u64 << player, Ordering::Relaxed);
    }
    relayed(s, me, player)
}

/// A `NetRelay(us, player)` to the player, through the host (the pair is relayed): it keeps us
/// through the host too, even if its own end of the link has not closed yet. Built like the host's
/// (`NetPeerFailure` handler): base fields, flags 0x0101, new peer, existing peer.
unsafe fn tell_partner(s: usize, me: i32, player: i32) {
    let Some(t) = table() else { return };
    #[repr(C, align(8))]
    struct Msg([u8; RELAY_SIZE]);
    let mut m = Msg([0; RELAY_SIZE]);
    let p = m.0.as_mut_ptr();
    let put32 = |o: usize, v: u32| std::ptr::write_unaligned(p.add(o) as *mut u32, v);
    std::ptr::write_unaligned(p as *mut usize, image(t.relay.0));
    std::ptr::write_unaligned(p.add(8) as *mut u16, 0x0101);
    put32(0x18, RELAY_TYPE);
    put32(0x1c, u32::MAX);
    put32(0x20, u32::MAX);
    put32(0x24, u32::MAX);
    put32(0x30, 1);
    put32(MSG_PLAYER, me as u32);
    put32(MSG_RELAY_EXISTING, player as u32);
    let vt: usize = read(s);
    let send: unsafe extern "C-unwind" fn(usize, *mut u8, i32, u8) = std::mem::transmute(read::<usize>(vt + SESSION_SEND));
    send(s, p, player, 1);
}

/// Hooked `ConnectionClosed(session, network player, notify)` (inline detour: the transport reaches
/// it by a path not found in Ghidra).
unsafe extern "C-unwind" fn closed(s: usize, np: usize, notify: u8) {
    if matches!(closed_here(s, np, notify), Some(OnClosed::KeepThroughHost | OnClosed::Ignore)) {
        return;
    }
    let orig: Closed = std::mem::transmute(TRAMP_CLOSED.load(Ordering::Relaxed));
    orig(s, np, notify)
}

/// The decision for this `ConnectionClosed`, carried out when it is not Civ6's; None when the call is
/// not one we read (no session, no player).
unsafe fn closed_here(s: usize, np: usize, notify: u8) -> Option<OnClosed> {
    if np == 0 || !session_valid(s) {
        return None;
    }
    let t = table()?;
    let pm = object(s, SESSION_PLAYERS)?;
    let me: i32 = read(pm + PLAYERS_LOCAL);
    let host: i32 = read(pm + PLAYERS_HOST);
    let player: i32 = read(np + PLAYER_ID);
    let find: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(image(t.player_find));
    let hp = if host >= 0 { find(pm, host as u32) } else { 0 };
    let connection: u32 = read(np + PLAYER_CONNECTION);
    let c = Closing {
        pol: crate::salon::pol_actifs(),
        leaving: read::<u8>(s + SESSION_LEAVING_FLAG) != 0,
        notify: notify != 0,
        me,
        host,
        player,
        host_linked: hp != 0 && read::<u32>(hp + PLAYER_CONNECTION) != 0,
        deliberate: deliberate(player, false),
        relayed: relayed(s, me, player),
        kept: kept(player),
        connected: connection != 0,
    };
    let d = on_closed(c);
    match d {
        OnClosed::Civ6(why) => {
            if c.pol && player != me && player >= 0 {
                log(&format!("relink: link to player {player} closed, Civ6 drops it ({why})"));
            }
            KEPT.fetch_and(!(1u64 << (player & 63)), Ordering::Relaxed);
        }
        OnClosed::Ignore => log(&format!("relink: old link to player {player} closed, already through the host")),
        OnClosed::KeepThroughHost => {
            SESSION.store(s, Ordering::Relaxed);
            if keep_through_host(s, me, player, np) {
                tell_partner(s, me, player);
                log(&format!("relink: direct link to player {player} lost (connection {connection}): kept through the host, pair {me}-{player} relayed"));
            } else {
                log(&format!("relink: direct link to player {player} lost, could not relay the pair: Civ6 drops it"));
                return Some(OnClosed::Civ6("relay failed"));
            }
        }
    }
    Some(d)
}

/// Hooked `disconnect(session, player)`: the player is being disconnected on purpose (closed by the
/// host, left the game…); its link, closed by the transport a moment later, must not be kept.
unsafe extern "C-unwind" fn disconnect(s: usize, player: i32) {
    deliberate(player, true);
    let orig: Disconnect = std::mem::transmute(ORIG_DISCONNECT.load(Ordering::Relaxed));
    orig(s, player)
}

/// A `NetRelay` that does not come from the host is BGE's (Civ6 sends it only from the host, in
/// its `NetPeerFailure` handler): the player who lost its link to us (`tell_partner`). We keep that
/// player through the host too, if it is still linked directly with us. Never handed to Civ6: its
/// handling would resend our introductions, and the sender would replace our player (departure
/// published). True if it was BGE's.
unsafe fn partner_kept_us(msg: usize, s: usize, a: i32, b: i32) -> bool {
    let Some(t) = table() else { return false };
    let Some(pm) = object(s, SESSION_PLAYERS) else { return false };
    let me: i32 = read(pm + PLAYERS_LOCAL);
    let host: i32 = read(pm + PLAYERS_HOST);
    let sender: i32 = read(msg + MSG_SENDER);
    if sender < 0 || sender == host {
        return false;
    }
    if !crate::salon::pol_actifs() || b != me || sender != a {
        log(&format!("relink: NetRelay {a}-{b} from player {sender}, not for us: ignored"));
        return true;
    }
    let find: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(image(t.player_find));
    let np = find(pm, a as u32);
    if np == 0 || read::<u32>(np + PLAYER_CONNECTION) == 0 {
        log(&format!("relink: NetRelay from player {a}, who is not linked directly with us: ignored"));
        return true;
    }
    if keep_through_host(s, me, a, np) {
        log(&format!("relink: player {a} lost its direct link to us: kept through the host, pair {me}-{a} relayed"));
    }
    true
}

/// A repeated message (`REPEATED[i]`) that arrived on a re-linked connection less than
/// `REPEATED_MS` ago?
unsafe fn is_repeat(msg: *mut u8) -> bool {
    if msg.is_null() {
        return false;
    }
    let conn: u32 = read(msg as usize + MSG_CONNECTION);
    let now = now_ms();
    RECENT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|&(c, until)| c == conn && now < until)
}

unsafe fn process_repeated(i: usize, msg: *mut u8, s: *mut c_void) {
    if is_repeat(msg) {
        log(&format!("relink: {} repeated on the re-linked connection, dropped", REPEATED[i]));
        return;
    }
    let orig: Process = std::mem::transmute(ORIG_REPEATED[i].load(Ordering::Relaxed));
    orig(msg, s)
}
unsafe extern "C-unwind" fn repeated_register(msg: *mut u8, s: *mut c_void) {
    process_repeated(0, msg, s)
}
unsafe extern "C-unwind" fn repeated_app_register(msg: *mut u8, s: *mut c_void) {
    process_repeated(1, msg, s)
}
unsafe extern "C-unwind" fn repeated_snapshot(msg: *mut u8, s: *mut c_void) {
    process_repeated(2, msg, s)
}

/// What the hook on `NetSnapshotProcessed` calls (0 when not installed): `reload_all.rs`, installed
/// later, hooks the same entry and checks it.
pub(crate) fn snapshot_processed() -> usize {
    ORIG_REPEATED[2].load(Ordering::Relaxed)
}

/// Opens a pending connection to `partner`, as when a player arrives.
unsafe fn start(partner: i32, steam: u64) -> Result<(), String> {
    let t = table().ok_or("unknown exe")?;
    let s = session().ok_or("no session")?;
    let me = local(s).ok_or("no local player")?;
    if partner < 0 || partner == me {
        return Err(format!("invalid partner {partner}"));
    }
    if !relayed(s, me, partner) {
        return Err(format!("{me}-{partner} is not relayed"));
    }
    if steam == 0 {
        return Err("unknown steamID".into());
    }
    let mut attempt = ATTEMPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(current) = attempt.as_ref() {
        if now_ms().saturating_sub(current.start_ms) < ATTEMPT_MAX_MS {
            return Err(format!("attempt to {} in progress", current.partner));
        }
    }
    // A failed connection left at the front (when the player arrived, or our previous attempt)
    // would block the queue: pop it, like the answer the host does not send.
    if let Some((_, p, st)) = queue_front(s) {
        if st == STATE_FAILED {
            pop_front(s, false);
            log(&format!("relink: failed connection to {p} popped from the front of the queue"));
        } else {
            return Err(format!("queue busy (player {p}, state {st})"));
        }
    }
    let mut msg = [0u8; MSG_SIZE];
    std::ptr::write_unaligned(msg.as_mut_ptr().add(MSG_PLAYER) as *mut i32, partner);
    std::ptr::write_unaligned(msg.as_mut_ptr().add(MSG_STEAM) as *mut u64, steam);
    RELINKED.fetch_and(!(1u64 << (partner & 63)), Ordering::Relaxed);
    *attempt = Some(Attempt { partner, start_ms: now_ms() });
    drop(attempt);
    let f: Process = std::mem::transmute(image(t.peer_info.1[PROCESS]));
    f(msg.as_mut_ptr(), s as *mut c_void);
    log(&format!("relink: direct link attempt {me}-{partner} (steamID {steam})"));
    Ok(())
}

/// The state of the attempt to `partner`; a failed connection at the front is popped.
unsafe fn follow(partner: i32) -> State {
    let Some(s) = session() else { return State::Failed };
    let Some(me) = local(s) else { return State::Failed };
    let started = ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|a| a.partner == partner).map(|a| a.start_ms);
    let Some(started) = started else { return State::Failed };
    let front = queue_front(s);
    let relinked = RELINKED.load(Ordering::Relaxed) & (1u64 << (partner & 63)) != 0;
    let st = state(partner, front.map(|(_, p, st)| (p, st)), relayed(s, me, partner), relinked, now_ms().saturating_sub(started));
    if st != State::InProgress {
        if st == State::Failed {
            if let Some((_, p, _)) = front {
                if p == partner {
                    pop_front(s, false);
                }
            }
        }
        *ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        log(&format!("relink: attempt {me}-{partner}: {}", if st == State::Relinked { "direct link" } else { "failed, the pair stays relayed" }));
    }
    st
}

/// `Civ6Proxy_RelayedPairs()` → the game's relayed pairs, "a-b,c-d" (empty when none).
pub(crate) unsafe extern "C-unwind" fn lua_pairs(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    let text = session().map(|s| pairs_text(&pairs(s))).unwrap_or_default();
    crate::options::push_str(h, l, &text);
    1
}

fn arg_int(l: *mut c_void, i: i32) -> Option<i64> {
    // SAFETY: reads a Lua argument through the game's API.
    unsafe { crate::salon::arg_str(l, i) }.and_then(|v| v.trim().split('.').next().and_then(|x| x.parse().ok()))
}

/// `Civ6Proxy_RelinkStart(partner, steamID)` → 1 if the attempt started, otherwise 0.
pub(crate) unsafe extern "C-unwind" fn lua_start(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    let partner = arg_int(l, 1).unwrap_or(-1) as i32;
    let steam = crate::salon::arg_str(l, 2).and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
    let r = start(partner, steam);
    if let Err(e) = &r {
        log(&format!("relink: no attempt to {partner}: {e}"));
    }
    (h.push_integer)(l, r.is_ok() as i32);
    1
}

/// `Civ6Proxy_RelinkState(partner)` → 0 in progress, 1 linked directly, 2 failed.
pub(crate) unsafe extern "C-unwind" fn lua_state(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    let partner = arg_int(l, 1).unwrap_or(-1) as i32;
    let st = match follow(partner) {
        State::InProgress => 0,
        State::Relinked => 1,
        State::Failed => 2,
    };
    (h.push_integer)(l, st);
    1
}

/// `Civ6Proxy_RelayForgetPair(a, b)` → 1 if the pair was in the local table (removed), otherwise 0.
/// Never a pair we belong to: the announcement can arrive before the partner's introduction, and
/// `relink` would no longer recognise the re-link (Civ6's own path would publish a departure). Our
/// pair leaves the table when the introduction arrives.
pub(crate) unsafe extern "C-unwind" fn lua_forget(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    let (Some(a), Some(b)) = (arg_int(l, 1), arg_int(l, 2)) else { return 0 };
    let third_party = |s: usize| local(s).is_some_and(|me| me != a as i32 && me != b as i32);
    let removed = session().is_some_and(|s| third_party(s) && remove_pair(s, a as i32, b as i32));
    if removed {
        log(&format!("relink: pair {a}-{b} removed (announced as linked)"));
    }
    (h.push_integer)(l, removed as i32);
    1
}

/// Are all the table's bytes there? `read(address, n)` reads the image, `entry(address)` a vtable
/// entry brought back to base `0x140000000`. Shared by the loaded exe and the files (tests).
fn fingerprint<'a>(t: &Exe, read: impl Fn(u64, usize) -> &'a [u8], entry: impl Fn(u64) -> u64) -> Result<(), String> {
    let vtables = [
        ("NetIntroductionSteam", &t.intro),
        ("NetRelay", &t.relay),
        ("NetPeerInfoSteam", &t.peer_info),
        (REPEATED[0], &t.repeated[0]),
        (REPEATED[1], &t.repeated[1]),
        (REPEATED[2], &t.repeated[2]),
    ];
    for (name, (vtable, entries)) in vtables {
        for (k, expected) in entries.iter().enumerate() {
            if entry(vtable + 8 * k as u64) != *expected {
                return Err(format!("{name}: unexpected vtable at {vtable:#x}"));
            }
        }
    }
    let functions = [t.queue_front, t.queue_pop, t.connection, t.connection_set_steam, t.player_find, t.map_slot, t.relay_erase, t.relay_contains];
    for ((name, bytes), address) in PROLOGUES.iter().zip(functions) {
        if read(address, bytes.len()) != bytes {
            return Err(format!("{name}: unexpected bytes at {address:#x}"));
        }
    }
    // Lost links: `ConnectionClosed`, its thunk in both session vtables, `disconnect`, the session
    // entries called, the relay table and connection table functions.
    let checks: [(&str, u64, &[u8]); 6] = [
        ("ConnectionClosed", t.closed, &CLOSED_BYTES),
        ("disconnect", t.disconnect, &DISCONNECT_BYTES),
        ("disconnect (tail)", t.disconnect + DISCONNECT_TAIL.0, &DISCONNECT_TAIL.1),
        ("relay insert", t.relay_insert, &RELAY_INSERT_BYTES),
        ("relay list push", t.relay_push, &RELAY_PUSH_BYTES),
        ("connection table erase", t.map_erase, &MAP_ERASE_BYTES),
    ];
    for (name, address, bytes) in checks {
        if read(address, bytes.len()) != bytes {
            return Err(format!("{name}: unexpected bytes at {address:#x}"));
        }
    }
    let thunk = t.closed - 0x10;
    let tb = read(thunk, 8);
    if tb.len() < 8 || tb[..4] != CLOSED_THUNK || (thunk + 8).wrapping_add_signed(i64::from(i32::from_le_bytes(tb[4..8].try_into().unwrap()))) != t.closed {
        return Err(format!("ConnectionClosed thunk missing at {thunk:#x}"));
    }
    for vt in t.sessions {
        if entry(vt + SESSION_CLOSED as u64) != thunk || entry(vt + SESSION_DISCONNECT as u64) != t.disconnect {
            return Err(format!("session: unexpected vtable at {vt:#x}"));
        }
        if read(entry(vt + SESSION_SEND as u64), SEND_BYTES.len()) != SEND_BYTES {
            return Err(format!("session send: unexpected bytes ({vt:#x})"));
        }
        if read(entry(vt + SESSION_LEAVING as u64), LEAVING_BYTES.len()) != LEAVING_BYTES {
            return Err(format!("session leaving: unexpected bytes ({vt:#x})"));
        }
    }
    // `mov rcx,[rip+d]` in the introduction handler: it reads the network manager.
    let at = t.intro.1[PROCESS] + t.net_manager_read_at;
    let m = read(at, 7);
    if m.len() < 7 || m[..3] != [0x48, 0x8b, 0x0d] {
        return Err(format!("network manager read missing at {at:#x}"));
    }
    let d = i32::from_le_bytes(m[3..7].try_into().unwrap());
    if (at + 7).wrapping_add_signed(i64::from(d)) != t.net_manager {
        return Err(format!("network manager: does not lead to {:#x}", t.net_manager));
    }
    Ok(())
}

unsafe fn verify(module: usize, t: &Exe) -> Result<(), String> {
    let image = |address: u64| module + (address - BASE) as usize;
    fingerprint(
        t,
        |address, n| std::slice::from_raw_parts(image(address) as *const u8, n),
        |address| (*(image(address) as *const usize)).wrapping_sub(module) as u64 + BASE,
    )
}

/// Replaces the "process" entry of a message vtable with `hook`, keeping the original in `orig`.
unsafe fn hook_slot(module: usize, vtable: u64, hook: usize, orig: &AtomicUsize) -> Result<(), String> {
    hook_entry(module, vtable, 8 * PROCESS, hook, orig)
}

/// Replaces the vtable entry at `offset` with `hook`, keeping the original in `orig`.
unsafe fn hook_entry(module: usize, vtable: u64, offset: usize, hook: usize, orig: &AtomicUsize) -> Result<(), String> {
    let slot = (module + (vtable - BASE) as usize + offset) as *mut usize;
    let mut old = 0u32;
    if win::VirtualProtect(slot as *mut c_void, 8, win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return Err("VirtualProtect failed".into());
    }
    orig.store(*slot, Ordering::Relaxed);
    *slot = hook;
    win::VirtualProtect(slot as *mut c_void, 8, old, &mut old);
    Ok(())
}

/// Lost links: `disconnect` in both session vtables (the same function, checked), then the detour
/// of `ConnectionClosed`.
unsafe fn install_lost_links(module: usize, t: &Exe) -> Result<(), String> {
    for vt in t.sessions {
        hook_entry(module, vt, SESSION_DISCONNECT, disconnect as Disconnect as usize, &ORIG_DISCONNECT)?;
    }
    let at = module + (t.closed - BASE) as usize;
    let tramp = crate::patch::install_at("ConnectionClosed", at, &CLOSED_BYTES[..CLOSED_PROLOGUE], at + CLOSED_PROLOGUE, closed as Closed as usize)?;
    TRAMP_CLOSED.store(tramp, Ordering::Relaxed);
    Ok(())
}

// Test mode (diagnostic builds only): `relink_test=<player>` in the rollover_proxy.cfg of the
// player who joins makes their link to that player fail, through Civ6's real failure path (the
// pending connection goes to state 10: the queue calls the failure, `NetPeerFailure`, the host
// relays the pair). A way to try the re-link without waiting for a real failure. Once per launch;
// never the link to the host (its failure would cancel the join).
#[cfg(feature = "diag")]
static TEST_TARGET: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
#[cfg(feature = "diag")]
static ORIG_PEER_INFO: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "diag")]
const STATE_ABANDONED: i32 = 10;
#[cfg(feature = "diag")]
const PENDING_IS_HOST: usize = 0x58;

/// `relink_drop=<player>` (diagnostic builds): at our next turn, our direct link to that player is
/// closed by the transport, as when it fails: the pair must go through the host. Once per launch.
#[cfg(feature = "diag")]
static DROP_TARGET: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
/// The session's transport (+ 0x28) and its "close link" entry (+ 0x10), as `disconnect` uses them.
#[cfg(feature = "diag")]
const SESSION_TRANSPORT: usize = 0x28;

/// `Civ6Proxy_RelinkDropTest()`: closes our direct link to the `relink_drop` player, once. Does
/// nothing outside diagnostic builds.
pub(crate) unsafe extern "C-unwind" fn lua_drop_test(_l: *mut c_void) -> i32 {
    #[cfg(feature = "diag")]
    {
        let target = DROP_TARGET.load(Ordering::Relaxed);
        if target < 0 {
            return 0;
        }
        let (Some(t), Some(s)) = (table(), session()) else { return 0 };
        let Some(pm) = object(s, SESSION_PLAYERS) else { return 0 };
        let find: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(image(t.player_find));
        let np = find(pm, target as u32);
        let conn: u32 = if np != 0 { read(np + PLAYER_CONNECTION) } else { 0 };
        let transport: usize = read(s + SESSION_TRANSPORT);
        if conn == 0 || transport == 0 {
            log(&format!("relink: test: no direct link to player {target} to close"));
            return 0;
        }
        DROP_TARGET.store(-1, Ordering::Relaxed);
        log(&format!("relink: test: closing the direct link to player {target} (connection {conn})"));
        let close: unsafe extern "C-unwind" fn(usize, u32, u8) = std::mem::transmute(read::<usize>(read::<usize>(transport) + 0x10));
        close(transport, conn, 0);
    }
    0
}

#[cfg(feature = "diag")]
unsafe extern "C-unwind" fn peer_info(msg: *mut u8, s: *mut c_void) {
    let orig: Process = std::mem::transmute(ORIG_PEER_INFO.load(Ordering::Relaxed));
    orig(msg, s);
    let target = TEST_TARGET.load(Ordering::Relaxed);
    let s = s as usize;
    if target < 0 || msg.is_null() || read::<i32>(msg as usize + MSG_PLAYER) != target || !session_valid(s) {
        return;
    }
    let Some(q) = object(s, SESSION_QUEUE) else { return };
    let (begin, end): (usize, usize) = (read(q + 0x10), read(q + 0x18));
    if end < begin + 8 {
        return;
    }
    let pending: usize = read(end - 8);
    if pending == 0 || read::<i32>(pending + PENDING_PLAYER) != target || read::<u8>(pending + PENDING_IS_HOST) != 0 {
        return;
    }
    *((pending + PENDING_STATE) as *mut i32) = STATE_ABANDONED;
    TEST_TARGET.store(-1, Ordering::Relaxed);
    log(&format!("relink: test: link to player {target} marked failed, the host will relay the pair"));
}

/// Called by DllMain: no exe code has run yet.
pub unsafe fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("relink: not installed (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("relink: turned off (relink=off)");
        return;
    }
    let module = win::GetModuleHandleW(std::ptr::null()) as usize;
    let mut reasons = Vec::new();
    let Some(i) = EXES.iter().position(|t| crate::exe::for_this_game(t.name) && verify(module, t).map_err(|e| reasons.push(format!("{}: {e}", t.name))).is_ok()) else {
        log(&format!("relink: unknown exe ({}), re-link not installed", crate::exe::no_table(&reasons)));
        return;
    };
    MODULE.store(module, Ordering::Relaxed);
    TABLE.store(i, Ordering::Relaxed);
    let t = &EXES[i];
    let repeated: [Process; 3] = [repeated_register, repeated_app_register, repeated_snapshot];
    let r = hook_slot(module, t.relay.0, relay as Process as usize, &ORIG_RELAY)
        .and_then(|_| (0..3).try_for_each(|i| hook_slot(module, t.repeated[i].0, repeated[i] as usize, &ORIG_REPEATED[i])))
        .and_then(|_| hook_slot(module, t.intro.0, intro as Process as usize, &ORIG_INTRO));
    match r {
        Ok(()) => log(&format!("relink: re-link of relayed pairs installed ({})", t.name)),
        Err(e) => {
            log(&format!("relink: {e}, re-link not installed"));
            return;
        }
    }
    match install_lost_links(module, t) {
        Ok(()) => log("relink: a lost direct link goes through the host (with the fixes on)"),
        Err(e) => log(&format!("relink: {e}, lost links not kept")),
    }
    #[cfg(feature = "diag")]
    if let Some(target) = drop_target(&cfg) {
        DROP_TARGET.store(target, Ordering::Relaxed);
        log(&format!("relink: test: the direct link to player {target} will be closed at our next turn"));
    }
    #[cfg(feature = "diag")]
    if let Some(target) = test_target(&cfg) {
        TEST_TARGET.store(target, Ordering::Relaxed);
        match hook_slot(module, t.peer_info.0, peer_info as Process as usize, &ORIG_PEER_INFO) {
            Ok(()) => log(&format!("relink: test: the link to player {target} will fail on arrival")),
            Err(e) => log(&format!("relink: test: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_game_forgets_the_previous_one() {
        SESSION.store(0x1234, Ordering::Relaxed);
        RELINKED.store(0b101, Ordering::Relaxed);
        *ATTEMPT.lock().unwrap() = Some(Attempt { partner: 3, start_ms: 1 });
        RECENT.lock().unwrap().push((7, u64::MAX));
        new_game();
        assert_eq!(SESSION.load(Ordering::Relaxed), 0);
        assert_eq!(RELINKED.load(Ordering::Relaxed), 0);
        assert!(ATTEMPT.lock().unwrap().is_none());
        assert!(RECENT.lock().unwrap().is_empty());
    }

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

    fn file_fingerprint(t: &Exe, file: &[u8]) -> Result<(), String> {
        let read = |address: u64, n: usize| offset(file, address).map_or(&[][..], |o| &file[o..][..n]);
        fingerprint(t, read, |address| u64::from_le_bytes(read(address, 8).try_into().unwrap_or_default()))
    }

    /// Each table matches its own installed exe, and only that one.
    #[test]
    fn bytes_in_installed_exes() {
        for (i, name) in FILES.iter().enumerate() {
            let Ok(file) = std::fs::read(crate::test_exe(EXE_DIR, i, name)) else {
                eprintln!("{name} missing, test skipped");
                continue;
            };
            for (j, t) in EXES.iter().enumerate() {
                let r = file_fingerprint(t, &file);
                if i == j {
                    assert_eq!(r, Ok(()), "table {} on {name}", t.name);
                } else {
                    assert!(r.is_err(), "the {} table must not match {name}", t.name);
                }
            }
        }
    }

    #[test]
    fn deliberate_marks_are_consumed() {
        assert!(!deliberate(40, false));
        deliberate(40, true);
        assert!(deliberate(40, false));
        assert!(!deliberate(40, false), "consumed");
    }
}
