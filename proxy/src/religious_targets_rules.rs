//! How an AI rates missionaries and gurus no longer depends on which thread is faster (POL_BIT_RELIGIOUS_TARGETS).
//!
//! An AI lists its targets and the cities it knows (`AI::Targets`). For a unit that cannot attack, the rating
//! takes the share of religious targets among the cities of other religions. The cities of an AI are rated on
//! worker threads, while the main thread empties and refills both lists: two computers read different ones.
//! Seen between a PC and a Mac: 90 and 111, then also the price of an order, and repairs until it was built.
//!
//! As for the buildings (analyse_villes_regle.rs), the ratings read a copy from the start of the turn.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

struct Offsets {
    /// Player: its number, its `AI::Targets`.
    id: usize,
    targets: usize,
    /// `AI::Targets`: (data, count) of the targets and of the cities.
    lists: [(usize, usize); 2],
}
const AT: Offsets = if cfg!(windows) {
    Offsets { id: 0xd8, targets: 0x698, lists: [(0x248, 0x258), (0x270, 0x280)] }
} else {
    Offsets { id: 0xe0, targets: 0x6a0, lists: [(0x258, 0x268), (0x280, 0x290)] }
};
/// Size of one target and of one city.
const SIZES: [usize; 2] = [0x28, 0xe0];
/// `AI::Targets` up to behind the lists.
const OBJECT: usize = 0x2a0;
/// What the game hands to the rating: the player.
const PLAYER: usize = 0x80;

/// A player with nothing but its number and the copied lists, all the rating reads of it.
struct Copy {
    player: Vec<u64>,
    _targets: Vec<u64>,
    _lists: [Vec<u64>; 2],
}

static COPIES: Mutex<BTreeMap<usize, Arc<Copy>>> = Mutex::new(BTreeMap::new());

unsafe fn rd<T: std::marker::Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

/// `bytes` from `at`, in words.
unsafe fn words(at: usize, bytes: usize) -> Vec<u64> {
    (0..bytes / 8).map(|k| rd::<u64>(at + 8 * k)).collect()
}

/// Start of the turn, on the main thread, before any city is rated.
pub(crate) unsafe fn turn_start(player: usize) {
    let object = if player == 0 { 0 } else { rd::<usize>(player + AT.targets) };
    if object == 0 {
        return;
    }
    let mut targets = words(object, OBJECT);
    let lists = [0, 1].map(|k| {
        let (data, count) = AT.lists[k];
        let (from, n) = (rd::<usize>(object + data), rd::<u32>(object + count) as usize);
        let list = if from == 0 { Vec::new() } else { words(from, n * SIZES[k]) };
        targets[data / 8] = list.as_ptr() as u64;
        list
    });
    let mut copy = vec![0u64; AT.targets / 8 + 1];
    copy[AT.id / 8] = rd::<u32>(player + AT.id) as u64;
    copy[AT.targets / 8] = targets.as_ptr() as u64;
    let copy = Arc::new(Copy { player: copy, _targets: targets, _lists: lists });
    COPIES.lock().unwrap_or_else(|e| e.into_inner()).insert(player, copy);
}

/// Another game, or the fix is off.
pub(crate) fn forget() {
    COPIES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The rating `game` of what stands in `about`, on a worker thread: with the copy of its player, if there is one.
pub(crate) unsafe fn rate(about: usize, game: impl FnOnce() -> usize) -> usize {
    let player = rd::<usize>(about + PLAYER);
    let copy = COPIES.lock().unwrap_or_else(|e| e.into_inner()).get(&player).cloned();
    let Some(copy) = copy else { return game() };
    let place = (about + PLAYER) as *mut usize;
    place.write_unaligned(copy.player.as_ptr() as usize);
    let r = game();
    place.write_unaligned(player);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_read_the_lists_of_the_turn_start() {
        let [(data, count), (data2, count2)] = AT.lists;
        let (targets, cities) = (vec![7u64; 2 * 0x28 / 8], vec![9u64; 0xe0 / 8]);
        let mut object = vec![0u64; OBJECT / 8];
        (object[data / 8], object[count / 8]) = (targets.as_ptr() as u64, 2);
        (object[data2 / 8], object[count2 / 8]) = (cities.as_ptr() as u64, 1);
        let mut player = vec![0u64; AT.targets / 8 + 1];
        (player[AT.id / 8], player[AT.targets / 8]) = (5, object.as_ptr() as u64);
        let player = player.as_ptr() as usize;
        let mut about = [0u64; 0x100 / 8];
        about[PLAYER / 8] = player as u64;
        let about = about.as_mut_ptr() as usize;
        unsafe {
            // number, targets, first target, cities, first city
            let read = || {
                let p = rd::<usize>(about + PLAYER);
                let o = rd::<usize>(p + AT.targets);
                [rd::<u32>(p + AT.id) as u64, rd::<u32>(o + count) as u64, rd(rd(o + data)), rd::<u32>(o + count2) as u64, rd(rd(o + data2))]
            };
            turn_start(player);
            // The main thread empties the list of targets.
            *((object.as_ptr() as usize + count) as *mut u32) = 0;
            let mut seen = [0; 5];
            rate(about, || {
                seen = read();
                1
            });
            assert_eq!((seen, rd::<usize>(about + PLAYER)), ([5, 2, 7, 1, 9], player));
            forget();
            rate(about, || {
                seen = read();
                1
            });
            assert_eq!(seen, [5, 0, 7, 1, 9]);
        }
    }
}
