//! The rules of `reload_all.rs` that do not depend on the exe: settings, who is reloading in a reload
//! of everyone, how a snapshot request is told apart, how many reloads a turn gets, and the kept
//! check. Shared by the Windows module (`reload_all.rs`) and the macOS loader (`macos_reload.rs`).

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Mutex;

/// Type of the message that carries a game order.
pub const TYPE_GAME_ORDER: u32 = 3;
/// The game order by which the host starts a turn (`GameUpdate`): the ID its constructor stores, the
/// same in every GameCore supported, Windows and macOS. It is what the log shows as `MsgHash`.
pub const ORDER_GAME_UPDATE: u32 = 0x5851_cc3b;
/// Reason of a request a player makes for itself, and the one used here.
pub const REASON_RESYNC: i32 = 0;
pub const MAX_PLAYERS: i32 = 64;
/// Reloads of everyone started for one turn before the game's own reload is left alone.
pub const MAX_PER_TURN: u32 = 2;

/// `start` and `state` results, for `partie.lua`.
pub const NOT_POSSIBLE: i32 = 0;
pub const CAN_START: i32 = 1;
pub const RUNNING: i32 = 2;
pub const GAVE_UP: i32 = 3;
pub const OTHERS_RELOADING: i32 = 4;
pub const MIXED_VERSIONS: i32 = 5;
pub const PLAYER_LEFT: i32 = 6;

/// Players reloading in a reload of everyone (one bit per player ID).
pub static RELOADING: AtomicU64 = AtomicU64::new(0);
/// Among them, those whose request this machine has processed: their "waits for the game" mark is
/// up until their load is over.
pub static MARKED: AtomicU64 = AtomicU64::new(0);
/// Players whose "my load is over" reached this client before the host's request for them
/// (`load_over`): that request, when it comes, is about a load already done.
pub static EARLY: AtomicU64 = AtomicU64::new(0);
/// This machine reloads because the host reloads everyone: the check of the game it loads is kept
/// (`rejoin.rs`), however long the load takes.
pub static KEEP: AtomicBool = AtomicBool::new(false);
/// The receive hook is in place: `host_starts_turn` is called when a turn starts.
pub static SEES_TURN_START: AtomicBool = AtomicBool::new(false);
/// The turn in which a player last left, as `partie.lua` gives it (-1: none).
pub static LEFT: AtomicI32 = AtomicI32::new(-1);
/// The turn of the last reload of everyone, and how many were started for it.
pub static LAST: Mutex<(i32, u32)> = Mutex::new((-1, 0));

/// The turn of the last reload of everyone, until the host has seen the next turn start (-1: none).
static TIMER: AtomicI32 = AtomicI32::new(-1);

/// Does `turn`, which starts on the host, follow a reload of everyone? The game ignores an elapsed
/// turn timer in the first turn after a load; everyone is already there after this one, so the host
/// asks each machine to enforce it (`ui_depart.lua`). True once per reload. The turn of the reload
/// itself, started again by the load, leaves the note; any later turn drops it.
pub fn take_timer(turn: i32) -> bool {
    let noted = TIMER.load(Ordering::Relaxed);
    if noted < 0 || turn <= noted {
        return false;
    }
    TIMER.store(-1, Ordering::Relaxed);
    turn == noted + 1
}

/// The `reload_all` setting (last occurrence wins; `on` by default).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("reload_all=")).last().map(str::trim) != Some("off")
}

/// The `reload_orders` setting: ignore the game orders of a reloading player (`on` by default).
pub fn orders_enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("reload_orders=")).last().map(str::trim) != Some("off")
}

/// Diagnostic builds: `reload_test=<turn>` (last occurrence wins) reloads everyone at the end of that
/// turn without any desync, once: not again for a turn that already had a reload.
#[cfg(any(feature = "diag", test))]
pub fn test_due(cfg: &str, turn: i32) -> bool {
    let wanted = cfg.lines().filter_map(|l| l.trim().strip_prefix("reload_test=")).last().and_then(|v| v.trim().parse::<i32>().ok());
    turn >= 0 && wanted == Some(turn) && LAST.lock().unwrap_or_else(|e| e.into_inner()).0 != turn
}

pub fn bit(player: i32) -> u64 {
    if (0..MAX_PLAYERS).contains(&player) {
        1 << player
    } else {
        0
    }
}

/// Which reload of a turn this would be, or `None` after `MAX_PER_TURN`.
pub fn attempt(last: (i32, u32), turn: i32) -> Option<u32> {
    let n = if last.0 == turn { last.1 + 1 } else { 1 };
    (n <= MAX_PER_TURN).then_some(n)
}

/// Is this player still reloading? `waiting` is its "waits for the game" mark, `None` when it has
/// left. Forgets a player whose load is over.
pub fn still_reloading(player: i32, waiting: Option<bool>) -> bool {
    let b = bit(player);
    if RELOADING.load(Ordering::Relaxed) & b == 0 {
        return false;
    }
    let over = match waiting {
        None => true,
        Some(w) => !w && MARKED.load(Ordering::Relaxed) & b != 0,
    };
    if over {
        RELOADING.fetch_and(!b, Ordering::Relaxed);
        MARKED.fetch_and(!b, Ordering::Relaxed);
    }
    !over
}

/// A sync round is over on this machine (`rejoin.rs`). On the host every player has answered, so
/// nobody is reloading. On a client it says nothing of the others, who may still be loading, nor of
/// its own copy, which may still be on its way: `host_starts_turn` clears what is left there.
pub fn round_done(host: bool) {
    if host {
        forget_reload();
    }
}

fn forget_reload() {
    RELOADING.store(0, Ordering::Relaxed);
    MARKED.store(0, Ordering::Relaxed);
    EARLY.store(0, Ordering::Relaxed);
    KEEP.store(false, Ordering::Relaxed);
}

/// The host's `GameUpdate` reaches this client, which does not wait for a copy: the host starts a
/// turn once every player has loaded and been checked, so nobody reloads any more. Its requests came
/// before it, on the same link. Later signals (the interface's turn start) would be too late: the
/// other players' orders of the new turn may come first.
pub fn host_starts_turn() {
    forget_reload();
}

/// The game turn ended on this machine: what was seen before belongs to an earlier reload. Without
/// the receive hook, the only place that clears a client's marks.
pub fn turn_ended() {
    EARLY.store(0, Ordering::Relaxed);
    if !SEES_TURN_START.load(Ordering::Relaxed) {
        forget_reload();
    }
}

/// `player` says its load is over (`NetSnapshotProcessed`); called before the game handles it.
/// `waiting` is its "waits for the game" mark, `None` when it is unknown here. The mark is up from
/// the request on, so without it the request is still on its way: the player's own message comes on
/// its direct link, the host's request on the host's link, behind whatever the host sent before
/// (BGE-DA4955: 4.9 MB of repairs, 8 s late). `info_only`: sent on a new link, no load ended.
pub fn load_over(local: i32, host_id: i32, player: i32, info_only: bool, waiting: Option<bool>) {
    if local != host_id && player != local && player != host_id && !info_only && waiting == Some(false) {
        EARLY.fetch_or(bit(player), Ordering::Relaxed);
    }
}

/// Is the host's request for `player` about a load that player has already finished? Read once.
pub fn take_early(player: i32) -> bool {
    EARLY.fetch_and(!bit(player), Ordering::Relaxed) & bit(player) != 0
}

/// Is the check of the game this machine loads next owed to a host that reloads everyone? Read once.
pub fn take_keep() -> bool {
    KEEP.swap(false, Ordering::Relaxed)
}

/// Notes a reload of everyone started for `turn`; rends which one of that turn it is.
pub fn note_started(turn: i32) -> u32 {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    *last = (turn, attempt(*last, turn).unwrap_or(MAX_PER_TURN));
    TIMER.store(turn, Ordering::Relaxed);
    last.1
}

/// Can a reload of everyone start this turn (`attempt` on the last one)?
pub fn turn_allows(turn: i32) -> bool {
    attempt(*LAST.lock().unwrap_or_else(|e| e.into_inner()), turn).is_some()
}

/// A player left during `turn` (BGE-9AAB65). Each machine applies a departure when it sees it, not
/// at one point of the game's order: a client whose check left before it saw the departure differs
/// from the host on the departed player's units, formations and the game state, and that is no
/// desync. A reload of everyone at that moment also loads a copy while connections are still
/// changing (a player times out, the departed one comes back): in BGE-9AAB65, the lobby fell apart.
/// So no reload of everyone in a turn where a player left; the game repairs, or reloads one player.
pub fn note_left(turn: i32) {
    if turn >= 0 {
        LEFT.store(turn, Ordering::Relaxed);
    }
}

/// Did a player leave during `turn`?
pub fn left_in(turn: i32) -> bool {
    turn >= 0 && LEFT.load(Ordering::Relaxed) == turn
}

/// What a machine does with a request for `player`'s copy sent by `sender`.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// Not part of a reload of everyone.
    Plain,
    /// The host's request for a player: that player reloads; `keep` when it is this machine.
    Reload { keep: bool },
    /// A reloading player's own request, on the host: it would get a second copy.
    Drop,
}

pub fn classify(host: bool, local: i32, host_id: i32, sender: i32, player: i32, reason: i32, reloading: bool) -> Request {
    if host {
        return match (reloading, sender == local) {
            (true, true) => Request::Reload { keep: false },
            (true, false) if sender == player => Request::Drop,
            _ => Request::Plain,
        };
    }
    if sender == host_id && reason == REASON_RESYNC && (player != host_id || reloading) {
        return Request::Reload { keep: player == local };
    }
    Request::Plain
}

/// A Lua number passed as text (`3`, `3.0`), as an integer.
pub fn int_text(text: &str) -> Option<i32> {
    text.trim().parse::<f64>().ok().map(|t| t as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings() {
        assert!(enabled(""));
        assert!(!enabled("reload_all=off\r\n"));
        assert!(enabled("reload_all=off\nreload_all=on\n"), "the last occurrence wins");
        assert!(orders_enabled(""));
        assert!(!orders_enabled("reload_orders=off\n"));
        assert_eq!(int_text(" 3 "), Some(3));
        assert_eq!(int_text("90.0"), Some(90));
        assert_eq!(int_text("x"), None);
    }

    #[test]
    fn two_reloads_per_turn() {
        assert_eq!(attempt((-1, 0), 90), Some(1));
        assert_eq!(attempt((90, 1), 90), Some(2), "one more when the first did not hold");
        assert_eq!(attempt((90, 2), 90), None, "then the game's own reload");
        assert_eq!(attempt((90, 2), 91), Some(1), "a new turn starts over");
    }

    #[test]
    fn the_turn_after_a_reload_keeps_its_timer() {
        let _g = STATE.lock().unwrap_or_else(|e| e.into_inner());
        TIMER.store(-1, Ordering::Relaxed);
        assert!(!take_timer(46), "no reload");
        note_started(45);
        assert!(!take_timer(45), "the load itself");
        assert!(take_timer(46));
        assert!(!take_timer(46), "once");
        note_started(50);
        assert!(!take_timer(i32::MAX), "game left");
        assert!(!take_timer(51), "forgotten");
    }

    #[test]
    fn a_test_reload_starts_once_at_its_turn() {
        let _g = STATE.lock().unwrap_or_else(|e| e.into_inner());
        note_started(1);
        assert!(!test_due("actif=on\n", 45), "not asked for");
        assert!(!test_due("reload_test=45\n", 44));
        assert!(test_due("reload_test=45\r\n", 45));
        assert!(!test_due("reload_test=45\nreload_test=\n", 45), "emptied: no more test");
        assert!(!test_due("reload_test=-1\n", -1), "turn unknown");
        note_started(45);
        assert!(!test_due("reload_test=45\n", 45), "the check after the load goes through");
    }

    #[test]
    fn requests_on_the_host() {
        // Host 0. Its own broadcast for a reloading player marks that player.
        assert_eq!(classify(true, 0, 0, 0, 3, 0, true), Request::Reload { keep: false });
        assert_eq!(classify(true, 0, 0, 0, 0, 0, true), Request::Reload { keep: false }, "the host's own");
        // A reloading client's own request would send it a second copy.
        assert_eq!(classify(true, 0, 0, 3, 3, 0, true), Request::Drop);
        // Outside a reload of everyone: the game's own handling (desync, remap, launch).
        assert_eq!(classify(true, 0, 0, 3, 3, 0, false), Request::Plain);
        assert_eq!(classify(true, 0, 0, 0, 0, 0, false), Request::Plain, "the host's own load at a remap");
        assert_eq!(classify(true, 0, 0, 0, 3, 2, false), Request::Plain, "saved-game launch");
    }

    #[test]
    fn requests_on_a_client() {
        // Client 3, host 0. The host asks for a client's copy: a reload of everyone.
        assert_eq!(classify(false, 3, 0, 0, 3, 0, false), Request::Reload { keep: true });
        assert_eq!(classify(false, 3, 0, 0, 4, 0, false), Request::Reload { keep: false });
        assert_eq!(classify(false, 3, 0, 0, 0, 0, true), Request::Reload { keep: false }, "the host's own, after the clients'");
        // The host's own request alone (remap), a client's own, a launch: not one.
        assert_eq!(classify(false, 3, 0, 0, 0, 0, false), Request::Plain);
        assert_eq!(classify(false, 3, 0, 4, 4, 0, false), Request::Plain);
        assert_eq!(classify(false, 3, 0, 3, 3, 0, false), Request::Plain);
        assert_eq!(classify(false, 3, 0, 0, 3, 2, false), Request::Plain);
    }

    /// Serializes the tests that change the shared reload state.
    static STATE: Mutex<()> = Mutex::new(());

    #[test]
    fn a_player_reloads_until_its_load_is_over() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        round_done(true);
        assert!(!still_reloading(5, Some(true)), "not in a reload of everyone");
        RELOADING.fetch_or(bit(5) | bit(6), Ordering::Relaxed);
        assert!(still_reloading(5, Some(false)), "request not processed here yet: the mark is not up");
        MARKED.fetch_or(bit(5), Ordering::Relaxed);
        assert!(still_reloading(5, Some(true)), "waits for the game");
        assert!(!still_reloading(5, Some(false)), "its load is over");
        assert!(!still_reloading(5, Some(true)), "forgotten: a later wait is not this reload");
        assert!(!still_reloading(6, None), "left the game");
        assert_eq!(RELOADING.load(Ordering::Relaxed), 0);
        // The end of a round: on the host only; a client waits for the host to start the turn.
        RELOADING.store(bit(1), Ordering::Relaxed);
        round_done(false);
        assert_eq!(RELOADING.load(Ordering::Relaxed), bit(1), "others may still be loading");
        host_starts_turn();
        assert_eq!(RELOADING.load(Ordering::Relaxed), 0);
        RELOADING.store(bit(1), Ordering::Relaxed);
        round_done(true);
        assert_eq!(RELOADING.load(Ordering::Relaxed), 0);
        assert_eq!(bit(-1) | bit(64), 0, "no such players");
        // The kept check: read once, forgotten when the turn starts without a load.
        assert!(!take_keep());
        KEEP.store(true, Ordering::Relaxed);
        assert!(take_keep() && !take_keep(), "the next load only");
        KEEP.store(true, Ordering::Relaxed);
        host_starts_turn();
        assert!(!take_keep(), "the turn started first");
        // Turns: two reloads, then none.
        assert!(turn_allows(500));
        assert_eq!(note_started(500), 1);
        assert_eq!(note_started(500), 2);
        assert!(!turn_allows(500));
        assert!(turn_allows(501));
    }

    /// BGE-9AAB65: player 9 left 26 s after the end of turn 71, player 3's late check then differed
    /// on player 9's units: no reload of everyone that turn, one again the next.
    #[test]
    fn no_reload_in_a_turn_a_player_left() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        LEFT.store(-1, Ordering::Relaxed);
        assert!(!left_in(71));
        note_left(-1);
        assert!(!left_in(-1), "no turn known");
        note_left(71);
        assert!(left_in(71));
        assert!(!left_in(72), "the next turn");
        note_left(12);
        assert!(left_in(12) && !left_in(71), "another game, an older save: its own turn");
        LEFT.store(-1, Ordering::Relaxed);
    }

    /// What `on_request` does (`reload_all.rs`, `macos_reload.rs`) on client `local` of host 0.
    /// Returns whether the game handles the request, which puts up the player's "waits" mark.
    fn client_request(local: i32, player: i32) -> bool {
        let reloading = RELOADING.load(Ordering::Relaxed) & bit(player) != 0;
        let Request::Reload { keep } = classify(false, local, 0, 0, player, REASON_RESYNC, reloading) else { panic!("player {player}") };
        RELOADING.fetch_or(bit(0), Ordering::Relaxed);
        if take_early(player) {
            return false;
        }
        RELOADING.fetch_or(bit(player), Ordering::Relaxed);
        MARKED.fetch_or(bit(player), Ordering::Relaxed);
        if keep {
            KEEP.store(true, Ordering::Relaxed);
        }
        true
    }

    /// Is a game order from this player ignored (`on_waiting_test`, `on_receive`)?
    fn ignored(player: i32, waiting: &[bool; 10]) -> bool {
        MARKED.load(Ordering::Relaxed) & bit(player) != 0 && still_reloading(player, Some(waiting[player as usize]))
    }

    /// BGE-CC5EAE, client 3, host 0: the host's answer to the turn-end check held an object missing
    /// here, so the game asked for its own copy and its round stayed open. The host then reloaded
    /// everyone, and the copy's acknowledgement on receipt ended that round before the load.
    /// In BGE-DA4955 the round even ended before the copy arrived. Both keep the check.
    #[test]
    fn a_round_that_ends_before_the_load_keeps_the_check() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        host_starts_turn();
        turn_ended();
        assert!(client_request(3, 3));
        // `round_complete` (`rejoin.rs`), then `update` in the barrier after the load.
        round_done(false);
        assert!(take_keep(), "the host waits for the check after this load");
        assert!(!take_keep(), "that load only");
        host_starts_turn();
    }

    /// BGE-DA4955, client 3 of host 0, turn 47: the host's requests are held up behind the repairs it
    /// was sending this client. Player 7, already reloaded, says so 8 s before them. Its orders of
    /// turn 48 were all ignored, its turn end included, and the turn never ended on this machine.
    #[test]
    fn a_load_over_before_its_request_does_not_mute_the_player() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        host_starts_turn();
        turn_ended();
        let mut waiting = [false; 10];
        // 02:57:29, `NetSnapshotProcessed` of player 7.
        load_over(3, 0, 7, false, Some(waiting[7]));
        // 02:57:37, the host's requests, itself last.
        for player in (1..10).chain([0]) {
            waiting[player as usize] = client_request(3, player);
        }
        assert!(!waiting[7], "nothing would take player 7's mark down");
        assert!(waiting.iter().enumerate().all(|(p, w)| *w || p == 7));
        assert!(!ignored(7, &waiting) && ignored(1, &waiting));
        round_done(false);
        assert!(take_keep(), "the check after this machine's load");
        // The others' loads end, in the order of the log.
        for player in [1, 2, 0, 4, 3, 8, 5, 6, 9] {
            load_over(3, 0, player, false, Some(waiting[player as usize]));
            waiting[player as usize] = false;
        }
        assert_eq!(EARLY.load(Ordering::Relaxed), 0, "those came after their requests");
        assert!((0..10).all(|p| !ignored(p, &waiting)), "turn 48: every order is played");
        host_starts_turn();
    }

    /// The same, had player 7's message been missed: the host's turn start clears its mark.
    #[test]
    fn the_host_starting_a_turn_clears_the_marks_left() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        host_starts_turn();
        let mut waiting = [false; 10];
        let hooked = SEES_TURN_START.swap(true, Ordering::Relaxed);
        waiting[7] = client_request(3, 7);
        round_done(false);
        turn_ended();
        assert!(ignored(7, &waiting), "its load may still be running");
        host_starts_turn();
        assert!(waiting[7] && !ignored(7, &waiting));
        // Without the receive hook, the next turn end does it.
        SEES_TURN_START.store(false, Ordering::Relaxed);
        client_request(3, 7);
        turn_ended();
        assert!(!ignored(7, &waiting));
        SEES_TURN_START.store(hooked, Ordering::Relaxed);
    }

    #[test]
    fn what_counts_as_a_load_over_early() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        host_starts_turn();
        load_over(3, 0, 7, false, Some(true));
        load_over(3, 0, 7, true, Some(false));
        load_over(3, 0, 7, false, None);
        load_over(3, 0, 3, false, Some(false));
        load_over(3, 0, 0, false, Some(false));
        load_over(0, 0, 7, false, Some(false));
        assert_eq!(EARLY.load(Ordering::Relaxed), 0, "in order, a new link, unknown, itself, the host, on the host");
        load_over(3, 0, 7, false, Some(false));
        assert!(!take_early(6) && take_early(7) && !take_early(7), "read once");
        load_over(3, 0, 7, false, Some(false));
        turn_ended();
        assert!(!take_early(7), "a load of the turn before");
    }
}
