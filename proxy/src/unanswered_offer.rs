//! An offer a player did not answer, Windows: see unanswered_offer_rules.rs. macOS: unanswered_offer_mac.rs.
//!
//! 1.0.12.74: the call `1802a93a5` of `1802a67a0` asks for an AI whether a notice stands in the way;
//! `1802a65d0` goes through the notices and takes the talk of each with the call `1802a66ab`.

use crate::version::POL_BIT_UNANSWERED_OFFER;
use crate::{detours, patch, pe, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "unanswered_offer_rules.rs"]
mod rules;

/// `cmp [rbp+7Fh],r12b` (an AI asks), then the arguments and the call.
const ASKS: &str = "44 38 65 7F 74 15 45 8B C7 8B D7 48 8B CE E8 ?? ?? ?? ?? 84 C0 0F 85";
const ASKS_CALL: u32 = 14;
/// The talk of a notice, then whether it is a trade.
const TAKES: &str = "48 8D 54 24 20 48 8B CF E8 ?? ?? ?? ?? 48 8B 4C 24 20 48 85 C9 0F 84 ?? ?? ?? ?? 48 8B 01 FF 50 48 3D 8A DC E9 84";
const TAKES_CALL: u32 = 8;
/// In the function that is asked: the call for the number of the action.
const ACTION_CALL: u32 = 0x19;
const OFFSETS: rules::Offsets = rules::Offsets { kind: 0x48, end: 0 };

static PENDING: AtomicUsize = AtomicUsize::new(0);
static ACTION: AtomicUsize = AtomicUsize::new(0);
static TALK: AtomicUsize = AtomicUsize::new(0);

/// In the game: the two calls, the function that is asked, the number of an action, the talk of a notice.
fn places(image: &pe::Image) -> Result<[u32; 5], String> {
    let asks = detours::unique(image, "an AI asks for notices", ASKS)? + ASKS_CALL;
    let takes = detours::unique(image, "talk of a notice", TAKES)? + TAKES_CALL;
    let to = |at| image.rel32_target(at).ok_or("call unreadable");
    let pending = to(asks)?;
    if image.at(pending + ACTION_CALL, 1) != Some(&[0xE8]) {
        return Err("number of an action not found".into());
    }
    Ok([asks, takes, pending, to(pending + ACTION_CALL)?, to(takes)?])
}

unsafe extern "system" fn asks(diplomacy: usize, action: u32, to: i32) -> usize {
    let game: unsafe extern "system" fn(usize, u32, i32) -> usize = std::mem::transmute(PENDING.load(Ordering::Acquire));
    if !pol::bit(POL_BIT_UNANSWERED_OFFER) {
        return game(diplomacy, action, to);
    }
    let hash: unsafe extern "system" fn(u32) -> u32 = std::mem::transmute(ACTION.load(Ordering::Acquire));
    rules::ask(hash(action), || game(diplomacy, action, to))
}

unsafe extern "system" fn takes(notice: usize, place: *mut usize) -> *mut usize {
    let game: unsafe extern "system" fn(usize, *mut usize) -> *mut usize = std::mem::transmute(TALK.load(Ordering::Acquire));
    game(notice, place);
    rules::talk(&OFFSETS, place);
    place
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
    detours::report("unanswered offers", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let [call, take, pending, action, talk] = places(&pe::Image::mapped(base).ok_or("GameCore unreadable")?)?;
    for (to, at) in [(&PENDING, pending), (&ACTION, action), (&TALK, talk)] {
        to.store(base + at as usize, Ordering::Release);
    }
    redirect(base, take, takes as *const () as usize)?;
    redirect(base, call, asks as *const () as usize)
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
        assert_eq!(places(&image), Ok([0x2a_93a5, 0x2a_66ab, 0x2a_67a0, 0x1a_ffd0, 0x65_2f90]));
    }
}
