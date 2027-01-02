//! Plans an AI left behind in a human's seat, Windows: see leftover_plans_rules.rs. macOS: leftover_plans_mac.rs.
//!
//! 1.0.12.74: once per turn and kind of plan, `1805639f0` lets every plan of a player go on (call
//! `180563a25` of `1805443a0`). `1802f9830`: does a human play this player?

use crate::version::POL_BIT_LEFTOVER_PLANS;
use crate::{detours, patch, pe, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "leftover_plans_rules.rs"]
mod rules;

/// Every plan goes on, and the answers are put together.
const PASS: &str = "48 8B 0B 8B D6 E8 ?? ?? ?? ?? 48 8B 5B 10 40 22 E8 48 85 DB 75 EA";
const CALL: u32 = 5;
/// The start of a plan's turn. Its offsets of the manager and of the player are read from here.
const PLAN: &str = "89 54 24 10 53 41 55 48 83 EC 58 48 8B D9 44 8B EA 8B 89 A0 00 00 00 85 C9 0F 84 ?? ?? ?? ?? 48 8B 83 ?? ?? ?? ?? 48 85 C0 0F 84 ?? ?? ?? ?? 39 93 ?? ?? ?? ?? 0F 85 ?? ?? ?? ?? 80 BB ?? ?? ?? ?? 00 0F 85 ?? ?? ?? ?? 48 8B 80";
const MANAGER: usize = 0x22;
const PLAYER: usize = 0x4B;
/// Where the game begins no new plan in a human's seat; the call asks whether it is one.
const HUMAN: &str = "48 8B 89 30 03 00 00 48 89 5C 24 50 33 DB 48 89 5C 24 68 E8 ?? ?? ?? ?? 84 C0 0F 85";
const ASKS: u32 = 0x13;

static GAME: AtomicUsize = AtomicUsize::new(0);
static HUMANS: AtomicUsize = AtomicUsize::new(0);
static MANAGERS: AtomicUsize = AtomicUsize::new(0);
static PLAYERS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn plan_turn(plan: usize, kind: u32) -> u8 {
    if pol::bit(POL_BIT_LEFTOVER_PLANS) {
        let at = rules::Offsets { manager: MANAGERS.load(Ordering::Acquire), player: PLAYERS.load(Ordering::Acquire) };
        if rules::rests(plan, at, std::mem::transmute(HUMANS.load(Ordering::Acquire))) {
            return 1; // nothing left to do this turn
        }
    }
    let game: unsafe extern "system" fn(usize, u32) -> u8 = std::mem::transmute(GAME.load(Ordering::Acquire));
    game(plan, kind)
}

struct Places {
    call: u32,
    plan: u32,
    human: u32,
}

fn places(image: &pe::Image) -> Result<Places, String> {
    let call = detours::unique(image, "the plans of a player", PASS)? + CALL;
    let plan = detours::unique(image, "the turn of a plan", PLAN)?;
    if image.rel32_target(call) != Some(plan) {
        return Err("the call leads elsewhere".into());
    }
    let human = image.rel32_target(detours::unique(image, "a human's seat", HUMAN)? + ASKS).ok_or("call unreadable")?;
    Ok(Places { call, plan, human })
}

/// The call (`E8`) at `at` leads to `to` instead.
unsafe fn redirect(base: usize, at: u32, to: usize) -> Result<(), String> {
    let page = patch::alloc_near(base).ok_or("no memory near GameCore")?;
    // jmp [rip]; address
    let mut code = vec![0xFF, 0x25, 0, 0, 0, 0];
    code.extend((to as u64).to_le_bytes());
    std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
    let at = base + at as usize;
    let mut bytes = vec![0xE8];
    bytes.extend(patch::rel32(at, page).ok_or("stub out of reach")?.to_le_bytes());
    detours::replace(at, &bytes)
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("leftover plans", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let places = places(&image)?;
    let plan = base + places.plan as usize;
    MANAGERS.store(((plan + MANAGER) as *const u32).read_unaligned() as usize, Ordering::Release);
    PLAYERS.store(((plan + PLAYER) as *const u32).read_unaligned() as usize, Ordering::Release);
    GAME.store(plan, Ordering::Release);
    HUMANS.store(base + places.human as usize, Ordering::Release);
    redirect(base, places.call, plan_turn as *const () as usize)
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
        let p = places(&image).unwrap();
        assert_eq!((p.call, p.plan, p.human), (0x56_3a25, 0x54_43a0, 0x2f_9830));
        assert_eq!((image.at(p.plan + MANAGER as u32, 4), image.at(p.plan + PLAYER as u32, 4)), (Some(&[0x28, 2, 0, 0][..]), Some(&[0x30, 3, 0, 0][..])));
    }
}
