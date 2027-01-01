//! An offer a player did not answer no longer makes the AI differ (POL_BIT_UNANSWERED_OFFER). The rule.
//!
//! An AI that offers a trade leaves a notice. While it stands, the AI asks that player for nothing else, and
//! the other way round. Every computer has the notice. If the player then opens a talk with that AI, only the
//! player's own computer takes it away: from then on the AI may do things there that it may not do on the
//! others. Its wishes, its offers and its savings differed at every check, seen for 8 turns.
//!
//! So while an AI asks what it may do, notices of trades do not count. All others do, they are the same
//! everywhere. What people may do on the screen stays as it is.

use std::cell::Cell;

/// `MAKE_DEAL`, the kind of talk a trade is.
const TRADE: u32 = 0x84e9_dc8a;
/// The two actions that need such a notice.
const ANSWERS: [u32; 2] = [0xd6c8_e272, 0x4802_dde8];

/// Places in the functions of a talk: what kind it is, and its end.
pub(crate) struct Offsets {
    pub kind: usize,
    pub end: usize,
}

thread_local!(static AI_ASKS: Cell<bool> = const { Cell::new(false) });

/// An AI asks whether a notice forbids it the action (its hash).
pub(crate) fn ask(action: u32, game: impl FnOnce() -> usize) -> usize {
    let before = AI_ASKS.replace(!ANSWERS.contains(&action));
    let r = game();
    AI_ASKS.set(before);
    r
}

/// The game has put the talk of a notice into `place`: a trade is taken out again, as if the notice had none.
pub(crate) unsafe fn talk(at: &Offsets, place: *mut usize) {
    let talk = place.read();
    if !AI_ASKS.get() || talk == 0 {
        return;
    }
    let functions = *(talk as *const usize);
    let kind: extern "system" fn(usize) -> u32 = std::mem::transmute(*((functions + at.kind) as *const usize));
    if kind(talk) == TRADE {
        // The second argument, free the memory too, is read on Windows only.
        let end: extern "system" fn(usize, u32) = std::mem::transmute(*((functions + at.end) as *const usize));
        place.write(0);
        end(talk, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static ENDED: AtomicU32 = AtomicU32::new(0);
    extern "system" fn trade(_: usize) -> u32 {
        TRADE
    }
    extern "system" fn other(_: usize) -> u32 {
        7
    }
    extern "system" fn end(_: usize, _: u32) {
        ENDED.fetch_add(1, Ordering::Relaxed);
    }

    #[test]
    fn only_trades_and_only_for_an_ai() {
        const AT: Offsets = Offsets { kind: 0, end: 8 };
        let functions = [[trade as *const () as usize, end as *const () as usize], [other as *const () as usize, end as *const () as usize]];
        let talks = [functions[0].as_ptr() as usize, functions[1].as_ptr() as usize];
        let left = |k: usize| {
            let mut place = &talks[k] as *const usize as usize;
            unsafe { talk(&AT, &mut place) };
            (place != 0) as usize
        };
        assert_eq!((left(0), left(1)), (1, 1), "a screen asks");
        assert_eq!((ask(5, || left(0)), ask(5, || left(1))), (0, 1));
        assert_eq!(ask(ANSWERS[0], || left(0)), 1);
        assert_eq!((left(0), ENDED.load(Ordering::Relaxed)), (1, 1));
    }
}
