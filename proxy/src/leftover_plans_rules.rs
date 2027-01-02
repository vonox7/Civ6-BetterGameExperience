//! Plans an AI left behind in a seat that a human plays. POL fix with its own bit
//! (`POL_BIT_LEFTOVER_PLANS`, version.rs), so only when every player has it.
//!
//! The game begins no AI plan ("move this builder there", "attack that city") for a human, and ends those
//! of a seat when a human takes it during a match. But in a save where an AI had the seat, the plans stay
//! when a human takes it in the lobby: at the end of each of the human's turns they go on, give his units
//! orders and recruit more of them.
//!
//! They also use values which are not in the save, such as the tiles a unit can reach this turn. Whoever
//! joins in the middle of a turn does not have them, the plans fail there, and units, plans and contracts
//! of that seat differ at the next check.
//!
//! With this fix such plans rest while a human has the seat, and go on if it becomes an AI's again.

/// Where a plan holds its manager, and the manager its player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offsets {
    pub manager: usize,
    pub player: usize,
}

/// The game's own test: does a human play this player?
pub type Human = unsafe extern "system" fn(usize) -> bool;

/// Does this plan belong to a human's seat?
pub unsafe fn rests(plan: usize, at: Offsets, human: Human) -> bool {
    let manager = *((plan + at.manager) as *const usize);
    // The game leaves a plan without a manager alone.
    if manager == 0 {
        return false;
    }
    let player = *((manager + at.player) as *const usize);
    player != 0 && human(player)
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "system" fn human(player: usize) -> bool {
        *(player as *const u8) == 1
    }

    #[test]
    fn only_plans_in_a_humans_seat_rest() {
        let at = Offsets { manager: 8, player: 16 };
        let (person, ai) = (1u8, 0u8);
        let seat = |player: usize| [0usize, 0, player];
        let (persons, ais, nobodys) = (seat(&person as *const u8 as usize), seat(&ai as *const u8 as usize), seat(0));
        let rests = |manager: usize| unsafe { rests([0usize, manager].as_ptr() as usize, at, human) };
        assert!(rests(persons.as_ptr() as usize));
        assert!(!rests(ais.as_ptr() as usize));
        assert!(!rests(nobodys.as_ptr() as usize));
        assert!(!rests(0));
    }
}
