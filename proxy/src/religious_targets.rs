//! The rating of missionaries, Windows: see religious_targets_rules.rs. macOS: religious_targets_mac.rs.
//!
//! 1.0.12.74: `180480360` takes the share of religious targets into the rating (`rdx`: about what).

use crate::version::POL_BIT_RELIGIOUS_TARGETS;
use crate::{analyse_villes_regle, detours, pe, pol, religious_targets_rules as rules};
use std::sync::atomic::{AtomicUsize, Ordering};

const SHARE: &str = "40 57 48 81 EC 90 00 00 00 48 83 BA 90 00 00 00 00 48 8B FA 75 06 83 7A 5C FF 74 0C 48 8B 8A 80 00 00 00 48 85 C9 75 0B 32 C0 \
                     48 81 C4 90 00 00 00 5F C3 48 89 B4 24 B0 00 00 00 E8 ?? ?? ?? ?? 8B B0 E0 00 00 00 83 FE FF";
/// `push rdi`, `sub rsp,90h`, `cmp qword [rdx+90h],0`.
const PROLOGUE: usize = 17;

type Share = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
static GAME: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn share(a: usize, about: usize, c: usize, d: usize) -> usize {
    let game: Share = std::mem::transmute(GAME.load(Ordering::Acquire));
    if pol::bit(POL_BIT_RELIGIOUS_TARGETS) && analyse_villes_regle::in_a_job() {
        return rules::rate(about, || game(a, about, c, d));
    }
    game(a, about, c, d)
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("rating of missionaries", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let at = base + detours::unique(&image, "share of religious targets", SHARE)? as usize;
    detours::install_whole("share of religious targets", at, PROLOGUE, share as *const () as usize, &GAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_installed_gamecore() {
        let Ok(bytes) = std::fs::read(crate::patch::test_gamecore()) else {
            eprintln!("GameCore missing, test skipped");
            return;
        };
        let image = pe::Image::file(&bytes).unwrap();
        assert_eq!(detours::unique(&image, "share", SHARE), Ok(0x48_0360));
        // The lists: `lea rax,[rcx+270h]` and, in the function, `add rcx,240h` after the player's `+698h`.
        let cities = image.rel32_target(0x48_03c7).unwrap();
        assert_eq!(image.at(cities, 8), Some(&[0x48, 0x8d, 0x81, 0x70, 0x02, 0, 0, 0xc3][..]));
        assert_eq!(image.at(0x48_040c, 14), Some(&[0x48, 0x8b, 0x88, 0x98, 0x06, 0, 0, 0x48, 0x81, 0xc1, 0x40, 0x02, 0, 0][..]));
    }
}
