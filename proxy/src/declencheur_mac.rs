//! A barbarian raid (`BehaviorTree.m_trigger`) remembers by raw pointer the unit that started it. Once that
//! unit is gone, a running game still points at it, a loaded game has none, and no repair can change that.
//! Before the game writes a trigger (for a check, a save), a unit that is no longer in the game becomes none.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6, arm64: writer `0x6b7820(stream, trigger)`, unit by key `0x6c3874`.

use super::journal::log;
use super::{patch, pol};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const WRITER: usize = 0x6b_7820;
const UNIT_BY_KEY: usize = 0x6c_3874;
/// (address, size, FNV-1a 64 of the body)
const KNOWN: [(usize, usize, u64); 2] = [(WRITER, 0x574, 0x4a43d30a8f38cc64), (UNIT_BY_KEY, 0x84, 0x16a0cbf966cc9e37)];
const TRIGGER_UNIT: usize = 0x90;
const UNIT_OWNER: usize = 0x130;
const UNIT_ID: usize = 0xb8;
static BASE: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicUsize = AtomicUsize::new(0);
static GONE: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct Key(i16, i16, i32);

unsafe extern "C" fn on_write(stream: usize, trigger: usize) -> usize {
    let at = (trigger + TRIGGER_UNIT) as *mut usize;
    let unit = at.read_unaligned();
    if unit != 0 && pol::actifs() {
        let key = Key(((unit + UNIT_OWNER) as *const i32).read_unaligned() as i16, 1, ((unit + UNIT_ID) as *const i32).read_unaligned());
        let find: unsafe extern "C" fn(&Key) -> usize = std::mem::transmute(BASE.load(Ordering::Relaxed) + UNIT_BY_KEY);
        if find(&key) != unit {
            at.write_unaligned(0);
            let n = GONE.fetch_add(1, Ordering::Relaxed) + 1;
            log(&format!("trigger: unit {:x} of player {} is gone, none from now on ({n} so far)", key.2, key.0));
        }
    }
    let next: unsafe extern "C" fn(usize, usize) -> usize = std::mem::transmute(NEXT.load(Ordering::Acquire));
    next(stream, trigger)
}

pub unsafe fn installer(base: usize) -> Result<String, String> {
    if cfg!(not(target_arch = "aarch64")) {
        return Err("Apple silicon only for now".into());
    }
    for (at, size, print) in KNOWN {
        let body = std::slice::from_raw_parts((base + at) as *const u8, size);
        if body.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)) != print {
            return Err(format!("unexpected GameCore ({at:#x}), not installed"));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    patch::hook_with_trampoline_publie(base + WRITER, 16, on_write as *const () as usize, &NEXT).map(str::to_string)
}
