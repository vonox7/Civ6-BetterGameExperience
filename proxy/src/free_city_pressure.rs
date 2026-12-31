//! The loyalty pressure from a Free City onto a city-state's city. POL fix with its own bit
//! (`POL_BIT_FREE_CITY_PRESSURE`, version.rs).
//!
//! For each nearby city the game notes how hard it presses. A Free City does not press on a city-state,
//! and there GameCore_XP2 for Windows writes nothing: it goes on with what is left in that place of the
//! stack, mostly the pressure of the city it looked at just before. So the loyalty of that city-state,
//! and with it the places where the AI wants to settle, are chance, and differ between machines. The game
//! for macOS (arm64 and x86_64) clears the place first: the pressure is 0 there. With this fix it is 0 on
//! Windows too; the Mac announces the bit and has nothing to do.
//!
//! 1.0.12.74: function `180113990`, the place that reads what is left `180113c26`, the pressure `[rsp+44h]`.

use crate::version::POL_BIT_FREE_CITY_PRESSURE;
use crate::{detours, log, patch, pe, pol};
use std::sync::atomic::{AtomicBool, Ordering};

/// `mov r9d, [rsp+44h]` and a jump past `mov [rsp+44h], r9d`, then the ordinary case up to that store.
const LEFTOVER: &str = "44 8B 4C 24 44 EB 32 8B 47 04 4C 8D 4C 24 28 44 8B 07 48 8D 94 24 C8 00 00 00 89 44 24 28 \
     49 8D 8E 30 16 00 00 8B 47 08 89 44 24 2C E8 ?? ?? ?? ?? 44 8B 08 44 89 4C 24 44 8B 0F";
/// From there to the store, where the stub goes on.
const STORE: usize = 0x34;

static SEEN: AtomicBool = AtomicBool::new(false);

extern "system" fn pressure(leftover: i32) -> i32 {
    if !pol::bit(POL_BIT_FREE_CITY_PRESSURE) {
        return leftover;
    }
    if leftover != 0 && !SEEN.swap(true, Ordering::Relaxed) {
        log(&format!("free city pressure: none on a city-state, the game had {leftover} left over (first time)"));
    }
    0
}

/// `mov ecx, [rsp+44h]`, `call pressure`, `mov r9d, eax`, `jmp store`. Only `r9d` is used afterwards, the
/// stack is aligned there, and its lowest 32 bytes are free for the function called, as for the calls around.
fn stub(at: usize, store: usize, hook: usize) -> Option<Vec<u8>> {
    let mut code = vec![0x8B, 0x4C, 0x24, 0x44, 0xFF, 0x15, 8, 0, 0, 0, 0x44, 0x8B, 0xC8, 0xE9];
    code.extend(patch::rel32(at + 13, store)?.to_le_bytes());
    code.extend((hook as u64).to_le_bytes());
    Some(code)
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("free city pressure", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let at = base + detours::unique(&image, "pressure of a Free City on a city-state", LEFTOVER)? as usize;
    let page = patch::alloc_near(base).ok_or("no memory near GameCore")?;
    let code = stub(page, at + STORE, pressure as *const () as usize).ok_or("stub out of reach")?;
    std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
    let mut jump = vec![0xE9];
    jump.extend(patch::rel32(at, page).ok_or("stub out of reach")?.to_le_bytes());
    detours::replace(at, &jump)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_bytes() {
        let (at, store, hook) = (0x1_0000, 0x2_0000, 0x1122_3344_5566_7788);
        let code = stub(at, store, hook).unwrap();
        assert_eq!(u64::from_le_bytes(code[10 + code[6] as usize..].try_into().unwrap()), hook as u64);
        assert_eq!(at + 18 + i32::from_le_bytes(code[14..18].try_into().unwrap()) as usize, store);
    }

    #[test]
    fn place_in_installed_gamecore() {
        let Ok(bytes) = std::fs::read(patch::test_gamecore()) else {
            eprintln!("GameCore missing, test skipped");
            return;
        };
        let image = pe::Image::file(&bytes).unwrap();
        let at = detours::unique(&image, "pressure of a Free City on a city-state", LEFTOVER).unwrap();
        assert_eq!(&image.data(&image.section(".text").unwrap())[(at - image.section(".text").unwrap().rva) as usize + STORE..][..5], &[0x44, 0x89, 0x4C, 0x24, 0x44]);
    }
}
