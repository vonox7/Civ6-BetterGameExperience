//! Plans an AI left behind in a seat that a human plays. POL fix with its own bit
//! (`POL_BIT_LEFTOVER_PLANS`, version.rs), so only when every player has it.
//!
//! When a human takes the seat of an AI, as after a drop or in a match that goes on from a game of AIs,
//! the plans the AI had begun ("settle a city") stay and go on at the end of each of the human's turns.
//! They ask the AI's planning which tiles the units can reach. That list is made when a turn starts and
//! is not in the save. So whoever joins or loads in the middle of the turn has none, and there the
//! plans choose other units or fail: units, operations and trees of that seat differ at the next check.
//!
//! The same with the influence map, how strong each side is on every tile. A unit of such a plan does not
//! move to a tile where the others are stronger. The running game has the map from the start of the turn,
//! a loaded one makes it from the units as they stand in the middle of the turn.
//!
//! With this fix every machine makes both again just before those plans go on. The running game
//! and the loaded one then ask the same map and the same list.
//!
//! The same with the groups of units in a plan. Each group counts how many units of every kind it has;
//! the count is not in the save either. So after loading a group seems empty and takes a unit it does
//! not need, which the running game leaves alone. The game counts again once a group took a unit; with
//! this fix it also does before it looks for one.

use std::sync::atomic::{AtomicBool, Ordering};

static SEEN: AtomicBool = AtomicBool::new(false);

/// Where the game keeps things, in bytes.
pub struct Offsets {
    /// Of a player's AI: the player.
    pub player: usize,
    /// Of the player: the AI's planning.
    pub planning: usize,
    /// Of the planning: the priority its two functions expect.
    pub priority: usize,
}

/// `priority` and a flag neither of the two looks at.
pub type Start = unsafe extern "C" fn(usize, i32, u32);
pub type End = unsafe extern "C" fn(usize, i32);

/// Makes the influence map of a player.
pub type Influence = unsafe extern "C" fn(usize);

/// Map and list of the player with this AI, made again, in the order of the start of a turn; a line for the log, once.
pub unsafe fn renew(at: &Offsets, ai: usize, influence: Influence, end: End, start: Start) -> Option<String> {
    let read = |address: usize| std::ptr::read_unaligned(address as *const usize);
    if ai == 0 || read(ai + at.player) == 0 {
        return None;
    }
    let player = read(ai + at.player);
    let planning = read(player + at.planning);
    if planning == 0 {
        return None;
    }
    let began = std::time::Instant::now();
    influence(player);
    let priority = std::ptr::read_unaligned((planning + at.priority) as *const i32);
    end(planning, priority);
    start(planning, priority, 0);
    (!SEEN.swap(true, Ordering::Relaxed)).then(|| format!("leftover plans: influence map and reach of the units made again before they go on, {} us (first time)", began.elapsed().as_micros()))
}

/// Group, operation (-1: drop no unit), strength wanted, target, looking for units, start over.
pub type Count = unsafe extern "system" fn(usize, i32, *const i32, usize, u32, u32) -> i32;

/// The units of the group counted again, as the game does after it took one.
pub unsafe fn count(group: usize, strength: *const i32, target: usize, game: Count) {
    // The second address is what the group needs; the game looks for no unit without it.
    if *(group as *const usize) != 0 && *((group + 8) as *const usize) != 0 {
        let strength = *strength;
        game(group, -1, &strength, target, 1, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static COUNTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    unsafe extern "system" fn counts(group: usize, operation: i32, strength: *const i32, target: usize, looking: u32, over: u32) -> i32 {
        assert_eq!((operation, *strength, target, looking, over), (-1, 7, 9, 1, 0));
        COUNTED.store(group, Ordering::Relaxed);
        0
    }

    #[test]
    fn only_a_group_with_needs_is_counted() {
        let (bare, group) = ([1usize, 0], [1usize, 2]);
        unsafe {
            count(bare.as_ptr() as usize, &7, 9, counts);
            assert_eq!(COUNTED.load(Ordering::Relaxed), 0);
            count(group.as_ptr() as usize, &7, 9, counts);
        }
        assert_eq!(COUNTED.load(Ordering::Relaxed), group.as_ptr() as usize);
    }

    static mut CALLS: Vec<(usize, i32)> = Vec::new();
    unsafe extern "C" fn start(p: usize, n: i32, _: u32) {
        (*std::ptr::addr_of_mut!(CALLS)).push((p, n));
    }
    unsafe extern "C" fn end(p: usize, n: i32) {
        (*std::ptr::addr_of_mut!(CALLS)).push((p, -n));
    }

    unsafe extern "C" fn influence(player: usize) {
        (*std::ptr::addr_of_mut!(CALLS)).push((player, 0));
    }

    #[test]
    fn ended_then_started() {
        let at = Offsets { player: 8, planning: 16, priority: 24 };
        let planning = [0usize, 0, 0, 3];
        let player = [0usize, 0, planning.as_ptr() as usize];
        let ai = [0usize, player.as_ptr() as usize];
        let none = [0usize, 0];
        unsafe {
            assert_eq!(renew(&at, 0, influence, end, start), None);
            assert_eq!(renew(&at, none.as_ptr() as usize, influence, end, start), None);
            assert!(renew(&at, ai.as_ptr() as usize, influence, end, start).is_some());
            assert_eq!(renew(&at, ai.as_ptr() as usize, influence, end, start), None);
            let (p, player) = (planning.as_ptr() as usize, player.as_ptr() as usize);
            assert_eq!(*std::ptr::addr_of!(CALLS), [(player, 0), (p, -3), (p, 3), (player, 0), (p, -3), (p, 3)]);
        }
    }
}
