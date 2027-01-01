//! The unit that started a barbarian raid, its city and its district, once they are gone: the same fix as raid_trigger_mac.rs, which
//! explains it. POL fix with its own bit (`POL_BIT_LOADED_GAME`, version.rs).
//!
//! GameCore_XP2 1.0.12.74: writer `18048df00` (stream, trigger); city, district and unit by key `180042e40`,
//! `180043030`, `180066b80`, as the reader of the trigger looks them up (`18048dcc7`, `18048dd33`, `18048de93`).

use crate::version::POL_BIT_LOADED_GAME;
use crate::{detours, log, pe, pol};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// The start, with the version of the format (0x11) that only this writer has.
const WRITER: &str = "48 89 5C 24 20 55 56 57 41 56 41 57 48 8B EC 48 83 EC 20 48 8B 01 48 8B FA 41 B8 04 00 00 00 C7 45 38 11 00 00 00 48 8D 55 38 48 8B D9 FF 50 28";
const PROLOGUE: usize = 15;
/// In the reader: the city, district and unit looked up go into the trigger. Each call is 4 bytes in.
const LOOKUPS: [(&str, &str); 3] = [
    ("city of the trigger read", "48 8D 4D 50 E8 ?? ?? ?? ?? 48 89 46 70 48 8B 07 4C 8D 45 40 41 B9 01 00 00 00"),
    ("district of the trigger read", "48 8D 4D 50 E8 ?? ?? ?? ?? 48 89 46 78 48 8B 07 4C 8D 45 40 41 B9 01 00 00 00"),
    ("unit of the trigger read", "48 8D 4D 50 E8 ?? ?? ?? ?? 48 89 ?? 90 00 00 00"),
];
/// In the writer: city, its id and owner.
const CITY_FIELDS: &str = "48 8B 47 70 48 85 C0 74 29 8B 88 A8 00 00 00 48 8D 55 30 0F B7 80 D8 00 00 00";
/// The key of a district, from its place on the map: its type and id.
const DISTRICT_FIELDS: &str = "44 0F BE 40 1C B8 03 00 00 00 66 89 47 02 8B 83 A0 00 00 00";
/// The end of the writer: unit, its id and owner.
const FIELDS: &str = "48 8B 87 90 00 00 00 48 85 C0 74 24 8B 88 B0 00 00 00 48 8D 55 30 0F B7 80 28 01 00 00";

/// What a trigger points at: name, place in the trigger, place of its id, type in a key.
const PARTS: [(&str, usize, usize, i16); 3] = [("city", 0x70, 0xa8, 2), ("district", 0x78, 0xa0, 3), ("unit", 0x90, 0xb0, 1)];
/// The lookups refuse a higher player.
const PLAYERS: i16 = 64;

static NEXT: AtomicUsize = AtomicUsize::new(0);
static BY_KEY: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
static GONE: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct Key(i16, i16, i32);

unsafe extern "system-unwind" fn on_write(stream: usize, trigger: usize) -> usize {
    if pol::bit(POL_BIT_LOADED_GAME) {
        for (k, (name, place, id, kind)) in PARTS.into_iter().enumerate() {
            let at = (trigger + place) as *mut usize;
            let object = at.read_unaligned();
            if object == 0 {
                continue;
            }
            // The memory of what is gone may say anything: no owner is read from it, every player is asked.
            let id = ((object + id) as *const i32).read_unaligned();
            let find: unsafe extern "system-unwind" fn(&Key) -> usize = std::mem::transmute(BY_KEY[k].load(Ordering::Relaxed));
            if !(0..PLAYERS).any(|player| find(&Key(player, kind, id)) == object) {
                at.write_unaligned(0);
                let n = GONE.fetch_add(1, Ordering::Relaxed) + 1;
                log(&format!("trigger: {name} {id:x} is gone, none from now on ({n} so far)"));
            }
        }
    }
    let next: unsafe extern "system-unwind" fn(usize, usize) -> usize = std::mem::transmute(NEXT.load(Ordering::Acquire));
    next(stream, trigger)
}

/// Writer; city, district and unit by key.
fn find(image: &pe::Image) -> Result<(u32, [u32; 3]), String> {
    let writer = detours::unique(image, "writer of the trigger", WRITER)?;
    detours::unique(image, "fields of the city", CITY_FIELDS)?;
    detours::unique(image, "key of a district", DISTRICT_FIELDS)?;
    detours::unique(image, "fields of the unit", FIELDS)?;
    let mut by_key = [0; 3];
    for (to, (name, pattern)) in by_key.iter_mut().zip(LOOKUPS) {
        let call = detours::unique(image, name, pattern)? + 4;
        *to = image.rel32_target(call).ok_or(format!("{name}: lookup not found"))?;
    }
    Ok((writer, by_key))
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("trigger of a raid", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let (writer, by_key) = find(&image)?;
    for (to, at) in BY_KEY.iter().zip(by_key) {
        to.store(base + at as usize, Ordering::Relaxed);
    }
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
