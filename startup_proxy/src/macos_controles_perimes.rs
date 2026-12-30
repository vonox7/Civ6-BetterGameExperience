//! Host, macOS: the turn-end checks still queued when a match is left are not compared in the next
//! match. Counterpart of `controles_perimes.rs` (same setting `controles_perimes=on|off`, same
//! `stale sync checks:` log lines); its header describes the fault.
//!
//! Windows records the queue in the function that leaves the match. Here the count is noted when
//! StagingRoom.lua loads: the game does that once each time the main menu opens, when no match
//! runs. The host's handler (`macos_sync_notes.rs`) then answers "handled" that many times without
//! comparing, and the game's loop removes the check. The queue is in order of arrival, so the old
//! checks come first.
//!
//! Queue in the check manager, read in both of the handler's callers (1.4.6, `0x100bd7b2c` and
//! `0x100bdb868` on arm64, `0x100c8361a` and `0x100c87eea` on x86_64): count at `+0x50`.

use super::journal::log;
use super::options::lire;
use std::sync::atomic::{AtomicU32, Ordering};

const COUNT: usize = 0x50;

/// Checks of the last match still at the head of the queue.
static OLD: AtomicU32 = AtomicU32::new(0);

fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("controles_perimes=")).last().map(str::trim) != Some("off")
}

/// The main menu opens (StagingRoom.lua loads): every check in the queue is from a match that is over.
pub unsafe fn at_menu() {
    let sync = super::reload::check_manager();
    let n = if sync == 0 || !enabled(&lire().unwrap_or_default()) { 0 } else { std::ptr::read((sync + COUNT) as *const u32) };
    OLD.store(n, Ordering::Relaxed);
    if n > 0 {
        log(&format!("stale sync checks: {n} still queued from the match that was left, will not be compared"));
    }
}

/// Start of the host's handler: true if this check is from a match that was left.
pub fn is_old(player: i32) -> bool {
    // Only the game's loop comes here, on one thread.
    let old = OLD.load(Ordering::Relaxed) > 0;
    if old {
        OLD.fetch_sub(1, Ordering::Relaxed);
        log(&format!("stale sync checks: check of player {player} from a match that was left, removed without comparing it"));
    }
    old
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(enabled("controles_perimes=off\ncontroles_perimes=on"));
        assert!(!enabled("actif=on\n controles_perimes=off "));
    }

    #[test]
    fn each_old_check_is_skipped_once() {
        OLD.store(2, Ordering::Relaxed);
        assert_eq!([is_old(1), is_old(1), is_old(1), is_old(1)], [true, true, false, false]);
    }
}
