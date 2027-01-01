//! Sight that a war leaves behind. POL fix with its own bit (`POL_BIT_SHARED_SIGHT`, version.rs).
//! Windows: shared_sight.rs, macOS: shared_sight_mac.rs.
//!
//! A player can share its sight with another (an ally, or a city-state with its suzerain). The game counts
//! for each player how often it sees a tile: its own sight plus what others share with it. It does so in two
//! layers, the ordinary one and a second one (its name is in the manager at `+0x24`). Sharing that starts or
//! ends, a unit that moves, and a loaded game handle both. A war only blocks the sharing, and there the game
//! takes back the ordinary layer and forgets the second one; peace gives back the ordinary one only. What the
//! other saw in the second layer on the day of the war then stays counted for the rest of the match, but not
//! in a game that was loaded: a player who rejoins differs from the others in `m_aCombinedLayers`.
//! With this fix a war takes back both layers, and peace gives back both.

use std::sync::atomic::{AtomicU32, Ordering};

/// The game's own functions. `extern "C"` is the convention of the game on each system.
pub struct Game {
    /// (sight of a player, other player): is it shared with the other?
    pub shares: unsafe extern "C" fn(usize, u32) -> bool,
    /// (sight of a player, other player): is that sharing blocked?
    pub blocked: unsafe extern "C" fn(usize, u32) -> bool,
    /// (sight of a player, 0 own or 1 with what is shared, name): the layer, made if it is missing.
    pub layer: unsafe extern "C" fn(usize, u32, u32) -> usize,
}

static COUNT: AtomicU32 = AtomicU32::new(0);

unsafe fn rd<T: Copy>(at: usize) -> T {
    (at as *const T).read_unaligned()
}

/// The sight of a player, as the game finds it: place by player at `+0x8`, sights at `+0x30`.
unsafe fn sight(manager: usize, player: u32) -> Option<usize> {
    let places: usize = rd(manager + 8);
    if player >= 64 || places == 0 {
        return None;
    }
    let place: i32 = rd(places + 4 * player as usize);
    (place != -1).then(|| rd(rd::<usize>(manager + 0x30) + 8 * place as usize))
}

/// A layer: number of tiles at `+0x8`, one count per tile at `+0x10`.
unsafe fn counts<'a>(layer: usize) -> &'a mut [i16] {
    let (n, at): (u32, *mut i16) = (rd(layer + 8), rd(layer + 0x10));
    if at.is_null() { &mut [] } else { std::slice::from_raw_parts_mut(at, n as usize) }
}

/// Around the game's function that blocks or frees the sharing of `from` with `to`. Returns its answer, and
/// what to log if the second layer had something.
pub unsafe fn around(game: &Game, manager: usize, from: u32, to: u32, on: bool, next: impl FnOnce() -> usize) -> (usize, Option<String>) {
    let (Some(source), Some(target), true) = (sight(manager, from), sight(manager, to), on) else {
        return (next(), None);
    };
    let before = (game.blocked)(source, to);
    let answer = next();
    let after = (game.blocked)(source, to);
    if before == after || source == target || !(game.shares)(source, to) {
        return (answer, None);
    }
    let name: u32 = rd(manager + 0x24);
    // Both first: making one may move the others.
    (game.layer)(target, 1, name);
    (game.layer)(source, 0, name);
    let tiles = apply(counts((game.layer)(source, 0, name)), counts((game.layer)(target, 1, name)), !after);
    let text = (tiles > 0).then(|| {
        let n = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        format!("shared sight: player {from} with {to} {}, second layer on {tiles} tiles too ({n} so far)", if after { "blocked" } else { "free again" })
    });
    (answer, text)
}

/// As the game does where sharing starts or ends: never below 0. Returns the number of tiles changed.
fn apply(own: &[i16], with_shared: &mut [i16], give: bool) -> usize {
    let mut tiles = 0;
    for (o, c) in own.iter().zip(with_shared).filter(|(o, _)| **o > 0) {
        *c = if give { c.wrapping_add(*o) } else { c.wrapping_sub(*o).max(0) };
        tiles += 1;
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taken_and_given_back() {
        let own = [0, 2, 1, -1];
        let mut c = [5, 3, 0, 4];
        assert_eq!(apply(&own, &mut c, false), 2);
        assert_eq!(c, [5, 1, 0, 4]);
        assert_eq!(apply(&own, &mut c, true), 2);
        assert_eq!(c, [5, 3, 1, 4]);
    }

    static BLOCKED: AtomicU32 = AtomicU32::new(0);
    unsafe extern "C" fn yes(_: usize, _: u32) -> bool {
        true
    }
    unsafe extern "C" fn blocked(_: usize, _: u32) -> bool {
        BLOCKED.load(Ordering::Relaxed) != 0
    }
    unsafe extern "C" fn layer(sight: usize, which: u32, name: u32) -> usize {
        assert_eq!(name, 77);
        rd(sight + 8 * which as usize)
    }

    /// A manager with two players: the second layer follows the block, and not when it was blocked already.
    #[test]
    fn around_the_block() {
        let (own, mut all) = ([0i16, 1, 2], [1i16, 1, 3]);
        let layer_of = |p: *const i16| [0u64, 3, p as u64];
        let (own, all_layer) = (layer_of(own.as_ptr()), layer_of(all.as_mut_ptr()));
        let (source, target) = ([own.as_ptr() as usize, 0], [0, all_layer.as_ptr() as usize]);
        let sights = [source.as_ptr() as usize, target.as_ptr() as usize];
        let mut places = [-1i32; 64];
        (places[3], places[7]) = (1, 0);
        let mut manager = [0usize; 7];
        manager[1] = places.as_ptr() as usize;
        manager[6] = sights.as_ptr() as usize;
        let at = manager.as_mut_ptr() as usize;
        let game = Game { shares: yes, blocked, layer };
        let counts_now = || unsafe { counts(all_layer.as_ptr() as usize).to_vec() };
        unsafe {
            ((at + 0x24) as *mut u32).write_unaligned(77);
            let set = |v: u32| move || { BLOCKED.store(v, Ordering::Relaxed); 9 };
            assert!(around(&game, at, 7, 3, false, || 5).1.is_none());
            let (answer, text) = around(&game, at, 7, 3, true, set(1));
            assert_eq!((answer, text.is_some(), counts_now()), (9, true, vec![1, 0, 1]));
            assert!(around(&game, at, 7, 3, true, set(1)).1.is_none());
            assert!(around(&game, at, 7, 3, true, set(0)).1.is_some());
            assert_eq!(counts_now(), [1, 1, 3]);
            assert!(around(&game, at, 7, 20, true, set(1)).1.is_none());
        }
    }
}
