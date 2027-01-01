//! Plans an AI left behind in a human's seat, Windows: see leftover_plans_rules.rs. macOS: leftover_plans_mac.rs.
//!
//! 1.0.12.74: the end of a human's turn `1803442c0` jumps at `1803442e4` to the AI's work `180401030`;
//! the planning's list is made by `18051ca00` and emptied by `18051cc70`; `1802fb540` makes the
//! influence map. The call `1804db3bf` lets a group
//! look for units (`1804db630`); `1804e1bf0` counts the units it has.

use crate::version::POL_BIT_LEFTOVER_PLANS;
use crate::{detours, log, patch, pe, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "leftover_plans_rules.rs"]
mod rules;

/// A human's turn ends: only if the player is no AI, `mov rcx, [rcx+6B0h]` (its AI), jump to its work.
const TURN_END: &str = "40 53 48 83 EC 20 48 8B D9 48 8B 09 E8 ?? ?? ?? ?? 84 C0 75 14 48 8B 0B 48 8B 89 B0 06 00 00 48 83 C4 20 5B E9";
const JUMP: usize = 0x24;
const START: &str = "4C 8B DC 49 89 4B 08 55 56 49 8D 6B A1 48 81 EC B8 00 00 00 48 8B F1 39 91 B0 00 00 00 0F 85";
const END: &str = "40 53 48 83 EC 20 48 8B D9 48 81 C1 D8 00 00 00 E8 ?? ?? ?? ?? 48 8B C8 E8 ?? ?? ?? ?? 48 8B 83 98 00 00 00 48 8B 80 C8 06 00 00";
/// `mov rcx, [rcx+6B8h]` (the player's influence map), jump to its work.
const INFLUENCE: &str = "48 8B 89 B8 06 00 00 E9";
/// The arguments of the call with which a group looks for units.
const LOOKS: &str = "4C 8D 45 6F C1 E0 08 48 8D 55 F7 48 89 4C 24 30 4D 8B CF 89 45 6F 49 8B CD 8B 45 7F 89 44 24 28 0F B6 45 77 88 44 24 20 E8";
const CALL: usize = 0x28;
const COUNT: &str = "4C 89 4C 24 20 4C 89 44 24 18 89 54 24 10 48 89 4C 24 08 55 48 8D AC 24 20 FF FF FF 48 81 EC E0 01 00 00 48 83 39 00";
const OFFSETS: rules::Offsets = rules::Offsets { player: 0x90, planning: 0x6A0, priority: 0xB0 };

static WORK: AtomicUsize = AtomicUsize::new(0);
static BEGIN: AtomicUsize = AtomicUsize::new(0);
static FINISH: AtomicUsize = AtomicUsize::new(0);
static MAP: AtomicUsize = AtomicUsize::new(0);
static LOOK: AtomicUsize = AtomicUsize::new(0);
static COUNTS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn work(ai: usize) {
    if pol::bit(POL_BIT_LEFTOVER_PLANS) {
        let (influence, end, start) = (MAP.load(Ordering::Acquire), FINISH.load(Ordering::Acquire), BEGIN.load(Ordering::Acquire));
        if let Some(t) = rules::renew(&OFFSETS, ai, std::mem::transmute(influence), std::mem::transmute(end), std::mem::transmute(start)) {
            log(&t);
        }
    }
    let game: unsafe extern "system" fn(usize) = std::mem::transmute(WORK.load(Ordering::Acquire));
    game(ai)
}

unsafe extern "system" fn look(group: usize, units: usize, strength: *const i32, target: usize, c: u32, d: u32, e: usize) -> u64 {
    if pol::bit(POL_BIT_LEFTOVER_PLANS) {
        rules::count(group, strength, target, std::mem::transmute(COUNTS.load(Ordering::Acquire)));
    }
    let game: unsafe extern "system" fn(usize, usize, *const i32, usize, u32, u32, usize) -> u64 = std::mem::transmute(LOOK.load(Ordering::Acquire));
    game(group, units, strength, target, c, d, e)
}

/// The jump (`E9`) or call (`E8`) at `at` leads to `to` instead.
unsafe fn redirect(base: usize, at: u32, opcode: u8, to: usize) -> Result<(), String> {
    let page = patch::alloc_near(base).ok_or("no memory near GameCore")?;
    // jmp [rip]; address
    let mut code = vec![0xFF, 0x25, 0, 0, 0, 0];
    code.extend((to as u64).to_le_bytes());
    std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
    let at = base + at as usize;
    let mut bytes = vec![opcode];
    bytes.extend(patch::rel32(at, page).ok_or("stub out of reach")?.to_le_bytes());
    detours::replace(at, &bytes)
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("leftover plans", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let jump = detours::unique(&image, "end of a human's turn", TURN_END)? + JUMP as u32;
    BEGIN.store(base + detours::unique(&image, "start of the planning", START)? as usize, Ordering::Release);
    FINISH.store(base + detours::unique(&image, "end of the planning", END)? as usize, Ordering::Release);
    MAP.store(base + detours::unique(&image, "influence map", INFLUENCE)? as usize, Ordering::Release);
    WORK.store(base + image.rel32_target(jump).ok_or("jump unreadable")? as usize, Ordering::Release);
    let call = detours::unique(&image, "a group looks for units", LOOKS)? + CALL as u32;
    LOOK.store(base + image.rel32_target(call).ok_or("call unreadable")? as usize, Ordering::Release);
    COUNTS.store(base + detours::unique(&image, "units of a group", COUNT)? as usize, Ordering::Release);
    redirect(base, jump, 0xE9, work as *const () as usize)?;
    redirect(base, call, 0xE8, look as *const () as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_installed_gamecore() {
        let Ok(bytes) = std::fs::read(patch::test_gamecore()) else {
            eprintln!("GameCore missing, test skipped");
            return;
        };
        let image = pe::Image::file(&bytes).unwrap();
        let end = detours::unique(&image, "end of a human's turn", TURN_END).unwrap();
        assert_eq!((end, image.rel32_target(end + JUMP as u32)), (0x34_42c0, Some(0x40_1030)));
        assert_eq!(detours::unique(&image, "start of the planning", START), Ok(0x51_ca00));
        assert_eq!(detours::unique(&image, "end of the planning", END), Ok(0x51_cc70));
        assert_eq!(detours::unique(&image, "influence map", INFLUENCE), Ok(0x2f_b540));
        let looks = detours::unique(&image, "a group looks for units", LOOKS).unwrap();
        assert_eq!((looks, image.rel32_target(looks + CALL as u32)), (0x4d_b397, Some(0x4d_b630)));
        assert_eq!(detours::unique(&image, "units of a group", COUNT), Ok(0x4e_1bf0));
    }
}
