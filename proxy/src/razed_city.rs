//! A loaded game forgets that a city was razed: see razed_city_rules.rs. POL fix with its own bit
//! (`POL_BIT_RAZED_CITY`, version.rs). macOS: razed_city_mac.rs.
//!
//! GameCore_XP2 1.0.12.74: `SimpleRequirement::Initialize` `1808ef2a0`, `DynamicModifier::LoadState`
//! `18095cc00` (the modifier, three lists, two booleans; entry `+0x80` of the virtual table `180aa3ec8`).

use crate::version::POL_BIT_RAZED_CITY;
use crate::{detours, log, pe, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "razed_city_rules.rs"]
mod rules;

/// Up to the question whether the definition is triggered, and "not met" (1) if so.
const INITIALIZE: &str = "48 89 5C 24 08 48 89 74 24 10 57 48 83 EC 20 48 8B DA 48 8B F9 48 83 C2 08 48 83 C1 20 E8 ?? ?? ?? ?? \
     48 8D 53 18 48 8D 4F 30 E8 ?? ?? ?? ?? 48 8D 53 28 48 8D 4F 40 E8 ?? ?? ?? ?? 48 8B 07 48 8B D3 48 8B CF FF 90 A8 00 00 00 \
     84 C0 0F 84 ?? ?? ?? ?? 48 8B 4F 20 C6 47 1C 01 48 8B 01 FF 50 58 84 C0 74 1B BB 01 00 00 00 89 5F 68";
/// Later in the same function: the test of the requirement, and whether the definition is inverted.
const TEST: &str = "FF 90 B0 00 00 00 80 7F 1C 00 8B D8 74 47 48 8B 4F 20 48 8B 11 FF 52 40";
const LOAD_STATE: &str = "4C 89 4C 24 20 48 89 54 24 10 55 53 56 57 41 55 41 56 41 57 48 8D AC 24 70 FF FF FF 48 81 EC 90 01 00 00 \
     4C 8B F2 4D 8B E8 48 8B 52 08 4C 8D 44 24 30 4C 8B F9 49 8B F1 49 8B 0E E8";
const SLOTS: rules::Slots = rules::Slots { triggered: 0x58, inverse: 0x40, test: 0xb0 };
/// Whole instructions copied into the trampolines, none relative.
const PROLOGUES: [usize; 2] = [15, 16];

static INITIALIZE_NEXT: AtomicUsize = AtomicUsize::new(0);
static LOAD_NEXT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system-unwind" fn on_initialize(requirement: usize, parameters: usize) -> usize {
    let next: unsafe extern "system-unwind" fn(usize, usize) -> usize = std::mem::transmute(INITIALIZE_NEXT.load(Ordering::Acquire));
    let result = next(requirement, parameters);
    if pol::bit(POL_BIT_RAZED_CITY) {
        if let Some(n) = rules::after_initialize(requirement, &SLOTS) {
            log(&format!("razed city: requirement met for good kept while loading ({n} so far)"));
        }
    }
    result
}

unsafe extern "system-unwind" fn on_load(modifier: usize, a: usize, b: usize, c: usize, d: usize, e: usize) -> usize {
    let next: unsafe extern "system-unwind" fn(usize, usize, usize, usize, usize, usize) -> usize = std::mem::transmute(LOAD_NEXT.load(Ordering::Acquire));
    rules::while_loading(|| next(modifier, a, b, c, d, e))
}

/// `Initialize`, `LoadState`.
fn find(image: &pe::Image) -> Result<[u32; 2], String> {
    let initialize = detours::unique(image, "start of a requirement", INITIALIZE)?;
    let test = detours::unique(image, "test of a requirement", TEST)?;
    if !(initialize..initialize + 0x100).contains(&test) {
        return Err("the test of a requirement is elsewhere".into());
    }
    Ok([initialize, detours::unique(image, "load of a modifier", LOAD_STATE)?])
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("razed city", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let [initialize, load] = find(&image)?;
    detours::install_whole("start of a requirement", base + initialize as usize, PROLOGUES[0], on_initialize as *const () as usize, &INITIALIZE_NEXT)?;
    detours::install_whole("load of a modifier", base + load as usize, PROLOGUES[1], on_load as *const () as usize, &LOAD_NEXT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_in_installed_gamecore() {
        let Ok(bytes) = std::fs::read(crate::patch::test_gamecore()) else {
            eprintln!("GameCore missing, test skipped");
            return;
        };
        find(&pe::Image::file(&bytes).unwrap()).unwrap();
    }
}
