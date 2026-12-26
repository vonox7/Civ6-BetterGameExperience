//! Règles de `relink` qui ne dépendent pas de l'exe : choix de la session, décision à la fermeture
//! d'une liaison directe, suivi d'une tentative, réglages. Communes au module Windows (`relink.rs`)
//! et au chargeur macOS (`macos_relink.rs`) : Civ6 gère les paires relayées de la même façon dans
//! les deux jeux, seuls les adresses et les décalages changent.

/// An attempt is given up after this delay, answer or not (the transport gives up at 20 s).
pub const ATTEMPT_MAX_MS: u64 = 45_000;

/// État d'une connexion en attente que le transport a abandonnée (20 s sans réponse) : la même
/// valeur sous Windows et sous macOS (`mov w8, #0xb` dans le gestionnaire d'échec du Mac).
pub const STATE_FAILED: i32 = 0xb;

/// What each player sends on a link that opens, right after its introduction (seen in the log of
/// 2026-11-10, 20:33:06: introduction, `NetRegister`, `NetAppRegister`, `NetSnapshotProcessed`
/// infoOnly). On a re-link, the partner is already registered with us (the same network player, its
/// flags kept): these messages tell nothing new, and `NetRegister` would call the application back
/// ("player registered") for a player who never left. They are dropped when they arrive on the
/// re-linked connection, for `REPEATED_MS`.
pub const REPEATED: [&str; 3] = ["NetRegister", "NetAppRegister", "NetSnapshotProcessed"];
pub const REPEATED_MS: u64 = 30_000;

/// How long a player stays marked as disconnected on purpose: the link it closes is reported
/// closed a moment later, by the transport.
pub const DELIBERATE_MS: u64 = 60_000;

/// Among the listed sessions: the remembered one if it is still listed, otherwise the first valid one.
/// A session that is no longer listed was freed and is never read.
pub fn choose(remembered: usize, listed: &[usize], valid: impl Fn(usize) -> bool) -> Option<usize> {
    let known = listed.iter().copied().find(|&s| s == remembered && valid(s));
    known.or_else(|| listed.iter().copied().find(|&s| valid(s)))
}

/// Removes `v` from a partner list (vector of integers); returns how many are left.
pub fn remove_from(list: &mut Vec<i32>, v: i32) -> usize {
    list.retain(|&x| x != v);
    list.len()
}

/// The pairs as text for Lua: "a-b,c-d".
pub fn pairs_text(p: &[(i32, i32)]) -> String {
    p.iter().map(|(a, b)| format!("{a}-{b}")).collect::<Vec<_>>().join(",")
}

/// What `ConnectionClosed` sees, for `on_closed`.
#[derive(Clone, Copy, Debug)]
pub struct Closing {
    /// The fixes that require BGE on every machine are on (the host's verdict).
    pub pol: bool,
    /// Our session is closing (we leave the game).
    pub leaving: bool,
    pub notify: bool,
    pub me: i32,
    pub host: i32,
    pub player: i32,
    /// Our network player for the host has a connection.
    pub host_linked: bool,
    /// The player was disconnected on purpose (`disconnect`) less than `DELIBERATE_MS` ago.
    pub deliberate: bool,
    pub relayed: bool,
    /// The pair was relayed by BGE (`keep_through_host`), not by Civ6.
    pub kept: bool,
    /// The player has a connection (sous macOS, l'identifiant de connexion tient sur 64 bits : seul
    /// compte ici qu'il soit nul ou non).
    pub connected: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnClosed {
    /// Civ6's handling: the player leaves our game.
    Civ6(&'static str),
    /// The direct link failed: the pair goes through the host, the player stays.
    KeepThroughHost,
    /// The transport reports the old link of a player already kept through the host: nothing to do.
    Ignore,
}

/// Civ6 drops a player as soon as its direct link with us closes, then asks the host to close
/// that player everywhere (`NetCloseConnection`): one machine with a bad link has every player it
/// lost kicked out (BGE-9AAB65: two clients lost three players in the same second, the host, still
/// linked to them, kicked all three). Instead, while the host is still linked to us, the pair goes
/// through the host, as Civ6 itself does for a link that fails when a player arrives.
pub fn on_closed(c: Closing) -> OnClosed {
    if !c.pol {
        return OnClosed::Civ6("fixes off");
    }
    if c.leaving || !c.notify {
        return OnClosed::Civ6("leaving");
    }
    if c.player < 0 || c.player == c.me {
        return OnClosed::Civ6("not another player");
    }
    if c.me == c.host || c.player == c.host {
        return OnClosed::Civ6("host");
    }
    if c.deliberate {
        return OnClosed::Civ6("disconnected on purpose");
    }
    if !c.host_linked {
        return OnClosed::Civ6("no link to the host");
    }
    if c.relayed {
        return if c.kept { OnClosed::Ignore } else { OnClosed::Civ6("relayed") };
    }
    if !c.connected {
        return OnClosed::Civ6("no connection");
    }
    OnClosed::KeepThroughHost
}

/// Where an attempt stands, seen from the front of the queue and the relay table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    InProgress,
    Relinked,
    Failed,
}

/// `front`: player and state of the pending connection at the front of the queue; `still_relayed`:
/// the pair is still in the table; `relinked`: the introduction was handled by `relink`.
pub fn state(partner: i32, front: Option<(i32, i32)>, still_relayed: bool, relinked: bool, elapsed_ms: u64) -> State {
    if relinked {
        return State::Relinked;
    }
    if !still_relayed {
        // Out of the table without our re-link: the partner left.
        return State::Failed;
    }
    match front {
        Some((p, s)) if p == partner && s == STATE_FAILED => State::Failed,
        Some((p, _)) if p == partner && elapsed_ms < ATTEMPT_MAX_MS => State::InProgress,
        Some((p, _)) if p == partner => State::Failed,
        _ if elapsed_ms < 2_000 => State::InProgress,
        _ => State::Failed,
    }
}

/// The `relink` setting in `rollover_proxy.cfg` (last occurrence wins): `off` installs nothing.
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("relink=")).last().map(str::trim) != Some("off")
}

/// The `relink_test` setting (last occurrence wins): the player whose link must fail.
#[cfg_attr(not(feature = "diag"), allow(dead_code))]
pub fn test_target(cfg: &str) -> Option<i32> {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("relink_test=")).last().and_then(|v| v.trim().parse().ok()).filter(|&p| p >= 0)
}

/// The `relink_drop` setting (last occurrence wins).
#[cfg_attr(not(feature = "diag"), allow(dead_code))]
pub fn drop_target(cfg: &str) -> Option<i32> {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("relink_drop=")).last().and_then(|v| v.trim().parse().ok()).filter(|&p| p >= 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freed_session_is_never_chosen() {
        let valid = |s: usize| s != 30;
        assert_eq!(choose(10, &[20, 10], valid), Some(10));
        assert_eq!(choose(10, &[30, 20], valid), Some(20), "no longer listed: freed");
        assert_eq!(choose(30, &[30, 20], valid), Some(20));
        assert_eq!(choose(10, &[], valid), None);
        assert_eq!(choose(0, &[30], valid), None);
    }

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(!enabled("relink=off\r\n"));
        assert!(enabled("relink=off\nrelink=on\n"), "the last occurrence wins");
    }

    #[test]
    fn test_setting() {
        assert_eq!(test_target(""), None);
        assert_eq!(test_target("relink_test=8\r\n"), Some(8));
        assert_eq!(test_target("relink_test=8\nrelink_test=\n"), None, "emptied: no more test");
        assert_eq!(test_target("relink_test=-1\n"), None);
    }

    #[test]
    fn drop_setting() {
        assert_eq!(drop_target(""), None);
        assert_eq!(drop_target("relink_drop=2\n"), Some(2));
        assert_eq!(drop_target("relink_drop=2\nrelink_drop=\n"), None, "emptied: no more test");
    }

    #[test]
    fn pairs_as_text() {
        assert_eq!(pairs_text(&[]), "");
        assert_eq!(pairs_text(&[(6, 8), (7, 8)]), "6-8,7-8");
    }

    #[test]
    fn removing_a_partner() {
        let mut v = vec![8, 3, 8];
        assert_eq!(remove_from(&mut v, 8), 1);
        assert_eq!(v, vec![3]);
        assert_eq!(remove_from(&mut v, 5), 1, "missing: nothing changes");
        assert_eq!(remove_from(&mut v, 3), 0);
    }

    fn closing() -> Closing {
        Closing {
            pol: true,
            leaving: false,
            notify: true,
            me: 3,
            host: 7,
            player: 2,
            host_linked: true,
            deliberate: false,
            relayed: false,
            kept: false,
            connected: true,
        }
    }

    #[test]
    fn lost_link_goes_through_the_host() {
        // BGE-9AAB65: player 3 loses its link to player 2, still linked to the host.
        assert_eq!(on_closed(closing()), OnClosed::KeepThroughHost);
    }

    #[test]
    fn lost_link_left_to_civ6() {
        let c = closing();
        assert_eq!(on_closed(Closing { pol: false, ..c }), OnClosed::Civ6("fixes off"), "a machine without BGE would not follow");
        assert_eq!(on_closed(Closing { leaving: true, ..c }), OnClosed::Civ6("leaving"));
        assert_eq!(on_closed(Closing { notify: false, ..c }), OnClosed::Civ6("leaving"));
        assert_eq!(on_closed(Closing { player: 3, ..c }), OnClosed::Civ6("not another player"));
        assert_eq!(on_closed(Closing { player: -1, ..c }), OnClosed::Civ6("not another player"));
        // The host lost a player: it really left. We lost the host: Civ6's host migration.
        assert_eq!(on_closed(Closing { me: 7, ..c }), OnClosed::Civ6("host"));
        assert_eq!(on_closed(Closing { player: 7, ..c }), OnClosed::Civ6("host"));
        // Closed by the host, left the game: its link closes because of it.
        assert_eq!(on_closed(Closing { deliberate: true, ..c }), OnClosed::Civ6("disconnected on purpose"));
        assert_eq!(on_closed(Closing { deliberate: true, relayed: true, kept: true, ..c }), OnClosed::Civ6("disconnected on purpose"));
        // Nothing to go through: our own link to the host is gone too.
        assert_eq!(on_closed(Closing { host_linked: false, ..c }), OnClosed::Civ6("no link to the host"));
        // A pair relayed by Civ6 (arrival): `disconnect` of a relayed player calls ConnectionClosed itself.
        assert_eq!(on_closed(Closing { relayed: true, connected: false, ..c }), OnClosed::Civ6("relayed"));
        assert_eq!(on_closed(Closing { connected: false, ..c }), OnClosed::Civ6("no connection"));
    }

    #[test]
    fn old_link_of_a_kept_player_is_ignored() {
        let c = Closing { relayed: true, kept: true, connected: false, ..closing() };
        assert_eq!(on_closed(c), OnClosed::Ignore);
        assert_eq!(on_closed(Closing { host_linked: false, ..c }), OnClosed::Civ6("no link to the host"), "host gone: Civ6 drops relayed players");
    }

    #[test]
    fn following_an_attempt() {
        // Introduction handled by `relink`: linked.
        assert_eq!(state(8, Some((8, 2)), true, true, 1_000), State::Relinked);
        assert_eq!(state(8, None, false, true, 1_000), State::Relinked);
        // Pair out of the table without a re-link (partner left): failed, not "fixed".
        assert_eq!(state(8, None, false, false, 1_000), State::Failed);
        // At the front, in progress.
        assert_eq!(state(8, Some((8, 2)), true, false, 5_000), State::InProgress);
        // At the front, failed (transport: 20 s without an answer).
        assert_eq!(state(8, Some((8, STATE_FAILED)), true, false, 21_000), State::Failed);
        // Too long.
        assert_eq!(state(8, Some((8, 2)), true, false, ATTEMPT_MAX_MS), State::Failed);
        // No longer at the front and still relayed: removed without a link (the host's answer).
        assert_eq!(state(8, None, true, false, 3_000), State::Failed);
        // Just started: the queue may not have taken it yet.
        assert_eq!(state(8, None, true, false, 500), State::InProgress);
    }
}
