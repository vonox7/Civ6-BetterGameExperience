//! Effects for a unit that stands on an improvement: "never" becomes "not now". POL fix with its own bit
//! (`POL_BIT_ON_IMPROVEMENT`, version.rs), so only when every player has it.
//!
//! The first time the game tests whether a unit stands on, say, an Alcazar, it also asks whether the
//! civilization of the unit's owner can ever build one. If not, the answer is "never", and the game
//! stops listening for that unit. But a city-state's improvement comes with being its suzerain: that
//! player can build it, and the unit then stands on it without the effect. A game that loads the save
//! tests again, finds the unit on the improvement and gives the effect (more sight, with the Better
//! Balanced Game). From there on the two games differ, in the unit's sight and in the map it sees.
//!
//! With this fix the answer is "not now", and the game tests again whenever the unit moves or the
//! improvement changes, as it does for the improvements the civilization can build.

use std::sync::atomic::{AtomicBool, Ordering};

static SEEN: AtomicBool = AtomicBool::new(false);

/// What the test gets to hear instead of `possible`, the game's own answer; and a line for the log, once.
pub fn answer(active: bool, possible: bool, improvement: i32, player: i32) -> (bool, Option<String>) {
    if possible || !active {
        return (possible, None);
    }
    let first = !SEEN.swap(true, Ordering::Relaxed);
    (true, first.then(|| format!("on improvement: {improvement} is not of the civilization of player {player}, tested again all the same (first time)")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_becomes_not_now() {
        assert_eq!(answer(false, false, 1, 2), (false, None));
        assert_eq!(answer(true, true, 1, 2), (true, None));
        assert!(matches!(answer(true, false, 1, 2), (true, Some(_))));
        assert_eq!(answer(true, false, 1, 2), (true, None));
    }
}
