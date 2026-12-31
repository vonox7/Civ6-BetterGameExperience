//! A loaded game forgets that a city was razed: the part Windows and macOS share.
//!
//! The opinion "you razed one of our cities" is a modifier whose subject has a triggered requirement:
//! met from the moment the city falls, and for good. The game drops a requirement that is always met,
//! so a save holds the modifier with its subject, but not the requirement. A load makes the missing one
//! new, and `SimpleRequirement::Initialize` takes every new triggered requirement for "not met" without
//! testing it: the opinion is lost. Whoever loads (a player who rejoins) then differs from the others,
//! and at the next razed city the effect is applied a second time, by that player only.
//!
//! While `DynamicModifier::LoadState` runs, a new triggered requirement is asked: one that is always met
//! is so from the start. Any other answer stays "not met", as in the game. The same holds for the other
//! requirements of this kind (a culture bomb, a liberated city).

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

/// Places in the virtual tables of the definition (is it triggered, is it inverted) and of the requirement (its test).
pub struct Slots {
    pub triggered: usize,
    pub inverse: usize,
    pub test: usize,
}

/// Of the requirement, the same in all versions of the game.
const ACTIVE: usize = 0x1c;
const DEFINITION: usize = 0x20;
const STATE: usize = 0x68;
const NOT_MET: i32 = 1;
const ALWAYS: i32 = 2;

thread_local!(static LOADING: Cell<u32> = const { Cell::new(0) });
static KEPT: AtomicU32 = AtomicU32::new(0);

/// `load` is `LoadState` of one modifier.
pub fn while_loading<T>(load: impl FnOnce() -> T) -> T {
    LOADING.set(LOADING.get() + 1);
    let result = load();
    LOADING.set(LOADING.get() - 1);
    result
}

unsafe fn ask(object: usize, slot: usize) -> i32 {
    let method: unsafe extern "C" fn(usize) -> i32 = std::mem::transmute(*((*(object as *const usize) + slot) as *const usize));
    method(object)
}

/// After `Initialize` of a requirement. The number of those kept so far if this one is always met.
pub unsafe fn after_initialize(requirement: usize, slots: &Slots) -> Option<u32> {
    let state = (requirement + STATE) as *mut i32;
    let active = || *((requirement + ACTIVE) as *const u8) != 0;
    if LOADING.get() == 0 || !active() || *state != NOT_MET {
        return None;
    }
    let definition = *((requirement + DEFINITION) as *const usize);
    // Both answer with a bool: only the low byte counts.
    if ask(definition, slots.triggered) as u8 == 0 || ask(definition, slots.inverse) as u8 != 0 {
        return None;
    }
    if ask(requirement, slots.test) != ALWAYS || !active() {
        return None;
    }
    *state = ALWAYS;
    Some(KEPT.fetch_add(1, Ordering::Relaxed) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLOTS: Slots = Slots { triggered: 0, inverse: 8, test: 16 };

    extern "C" fn no(_: usize) -> i32 {
        0x100 // a bool in the low byte, the rest left over
    }
    extern "C" fn yes(_: usize) -> i32 {
        1
    }
    extern "C" fn always(_: usize) -> i32 {
        ALWAYS
    }
    type Method = extern "C" fn(usize) -> i32;

    /// The state after `Initialize` of a requirement in this state, with these answers.
    fn state(loading: bool, before: i32, triggered: Method, inverse: Method, test: Method) -> i32 {
        let definition_table = [triggered as usize, inverse as usize];
        let requirement_table = [0, 0, test as usize];
        let definition = [definition_table.as_ptr() as usize];
        let mut requirement = [0usize; 14];
        requirement[0] = requirement_table.as_ptr() as usize;
        requirement[DEFINITION / 8] = definition.as_ptr() as usize;
        let at = requirement.as_mut_ptr() as usize;
        unsafe {
            *((at + ACTIVE) as *mut u8) = 1;
            *((at + STATE) as *mut i32) = before;
            if loading {
                while_loading(|| after_initialize(at, &SLOTS));
            } else {
                after_initialize(at, &SLOTS);
            }
            *((at + STATE) as *const i32)
        }
    }

    #[test]
    fn only_a_triggered_one_that_is_always_met_while_loading() {
        assert_eq!(state(true, NOT_MET, yes, no, always), ALWAYS);
        assert_eq!(state(false, NOT_MET, yes, no, always), NOT_MET, "not loading");
        assert_eq!(state(true, NOT_MET, no, no, always), NOT_MET, "not triggered");
        assert_eq!(state(true, NOT_MET, yes, yes, always), NOT_MET, "inverted");
        assert_eq!(state(true, NOT_MET, yes, no, yes), NOT_MET, "not met now");
        assert_eq!(state(true, 0, yes, no, always), 0, "met already");
    }
}
