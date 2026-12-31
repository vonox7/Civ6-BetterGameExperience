//! The unit that started a barbarian raid, once it is gone: the same fix as raid_trigger_mac.rs, which
//! explains it. POL fix with its own bit (`POL_BIT_LOADED_GAME`, version.rs).
//!
//! GameCore_XP2 1.0.12.74: writer `18048df00` (stream, trigger), unit by key `180066b80`, as the reader
//! of the trigger looks it up (`18048de93`, then stored in `+0x90`).

use crate::version::POL_BIT_LOADED_GAME;
use crate::{detours, log, pe, pol};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// The start, with the version of the format (0x11) that only this writer has.
const WRITER: &str = "48 89 5C 24 20 55 56 57 41 56 41 57 48 8B EC 48 83 EC 20 48 8B 01 48 8B FA 41 B8 04 00 00 00 C7 45 38 11 00 00 00 48 8D 55 38 48 8B D9 FF 50 28";
const PROLOGUE: usize = 15;
/// The end of the reader: the unit looked up goes into the trigger. The call is 4 bytes in.
const LOOKUP: &str = "48 8D 4D 50 E8 ?? ?? ?? ?? 48 89 ?? 90 00 00 00";
/// The end of the writer: unit, its id and owner.
const FIELDS: &str = "48 8B 87 90 00 00 00 48 85 C0 74 24 8B 88 B0 00 00 00 48 8D 55 30 0F B7 80 28 01 00 00";

const TRIGGER_UNIT: usize = 0x90;
const UNIT_OWNER: usize = 0x128;
const UNIT_ID: usize = 0xb0;

static NEXT: AtomicUsize = AtomicUsize::new(0);
static UNIT_BY_KEY: AtomicUsize = AtomicUsize::new(0);
static GONE: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct Key(i16, i16, i32);

unsafe extern "system-unwind" fn on_write(stream: usize, trigger: usize) -> usize {
    let at = (trigger + TRIGGER_UNIT) as *mut usize;
    let unit = at.read_unaligned();
    if unit != 0 && pol::bit(POL_BIT_LOADED_GAME) {
        let key = Key(((unit + UNIT_OWNER) as *const i16).read_unaligned(), 1, ((unit + UNIT_ID) as *const i32).read_unaligned());
        let find: unsafe extern "system-unwind" fn(&Key) -> usize = std::mem::transmute(UNIT_BY_KEY.load(Ordering::Relaxed));
        if find(&key) != unit {
            at.write_unaligned(0);
            let n = GONE.fetch_add(1, Ordering::Relaxed) + 1;
            log(&format!("trigger: unit {:x} of player {} is gone, none from now on ({n} so far)", key.2, key.0));
        }
    }
    let next: unsafe extern "system-unwind" fn(usize, usize) -> usize = std::mem::transmute(NEXT.load(Ordering::Acquire));
    next(stream, trigger)
}

/// Writer, unit by key.
fn find(image: &pe::Image) -> Result<[u32; 2], String> {
    let writer = detours::unique(image, "writer of the trigger", WRITER)?;
    detours::unique(image, "fields of the unit", FIELDS)?;
    let call = detours::unique(image, "unit of the trigger read", LOOKUP)? + 4;
    Ok([writer, image.rel32_target(call).ok_or("unit by key not found")?])
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("trigger of a raid", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let [writer, unit_by_key] = find(&image)?;
    UNIT_BY_KEY.store(base + unit_by_key as usize, Ordering::Relaxed);
    detours::install_whole("trigger of a raid", base + writer as usize, PROLOGUE, on_write as *const () as usize, &NEXT)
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
