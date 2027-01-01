//! An offer a player did not answer, macOS: see unanswered_offer_rules.rs. Windows: unanswered_offer.rs.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): the call `0x922384` / `0x90f536` of `0x922be0` /
//! `0x90fcb0` asks for an AI whether a notice stands in the way; `0x922c8c` / `0x90fd60` goes through the
//! notices and takes the talk of each with the call `0x922d7c` / `0x90fe54`.

use super::version::POL_BIT_UNANSWERED_OFFER;
use super::{patch, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "unanswered_offer_rules.rs"]
mod rules;

struct Function {
    at: usize,
    size: usize,
    /// FNV-1a 64 of these bytes.
    hash: u64,
}
struct Places {
    pending: Function,
    notices: Function,
    /// The number the game gives an action of the database.
    action: usize,
    talk: usize,
    asks: usize,
    takes: usize,
}
#[allow(dead_code)]
const ARM: Places = Places {
    pending: Function { at: 0x92_2be0, size: 0xac, hash: 0x2c93_cb63_9053_8e48 },
    notices: Function { at: 0x92_2c8c, size: 0x234, hash: 0xfc50_e951_bdc8_7b3d },
    action: 0x68_fa50,
    talk: 0x87_54c0,
    asks: 0x92_2384,
    takes: 0x92_2d7c,
};
#[allow(dead_code)]
const X86: Places = Places {
    pending: Function { at: 0x90_fcb0, size: 0xb0, hash: 0x2d49_99bd_73db_2b56 },
    notices: Function { at: 0x90_fd60, size: 0x200, hash: 0x55a4_c823_db49_c2d6 },
    action: 0x69_3940,
    talk: 0x85_4e20,
    asks: 0x90_f536,
    takes: 0x90_fe54,
};
const PLACES: Places = if cfg!(target_arch = "x86_64") { X86 } else { ARM };
const OFFSETS: rules::Offsets = rules::Offsets { kind: 0x50, end: 8 };

static BASE: AtomicUsize = AtomicUsize::new(0);
static TALK: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn asks(diplomacy: usize, action: u32, to: i32) -> usize {
    let base = BASE.load(Ordering::Acquire);
    let game: unsafe extern "C" fn(usize, u32, i32) -> usize = std::mem::transmute(base + PLACES.pending.at);
    if !pol::bit(POL_BIT_UNANSWERED_OFFER) {
        return game(diplomacy, action, to);
    }
    let hash: unsafe extern "C" fn(u32) -> u32 = std::mem::transmute(base + PLACES.action);
    rules::ask(hash(action), || game(diplomacy, action, to))
}

unsafe extern "C" fn taken(place: *mut usize) {
    rules::talk(&OFFSETS, place);
}

/// The game's function puts the talk where `x8` says.
#[cfg(target_arch = "aarch64")]
#[unsafe(naked)]
unsafe extern "C" fn takes() {
    core::arch::naked_asm!(
        "stp x29, x30, [sp, #-32]!",
        "mov x29, sp",
        "str x8, [sp, #16]",
        "adrp x9, {talk}@PAGE",
        "ldr x9, [x9, {talk}@PAGEOFF]",
        "blr x9",
        "ldr x0, [sp, #16]",
        "bl {taken}",
        "ldp x29, x30, [sp], #32",
        "ret",
        talk = sym TALK,
        taken = sym taken,
    );
}

#[cfg(target_arch = "x86_64")]
unsafe extern "C" fn takes(place: *mut usize, notice: usize) -> *mut usize {
    let game: unsafe extern "C" fn(*mut usize, usize) -> *mut usize = std::mem::transmute(TALK.load(Ordering::Acquire));
    game(place, notice);
    taken(place);
    place
}

/// The call at `at` leads to `to` instead.
unsafe fn redirect(at: usize, to: usize) -> Result<&'static str, String> {
    let code = patch::jump(to);
    if cfg!(target_arch = "x86_64") {
        let page = patch::executable_near(&code, at, 1 << 30)?;
        return patch::write_code(at, &patch::rel32_x86(0xe8, at, page).ok_or("out of reach, not installed")?);
    }
    let page = patch::executable_near(&code, at, 120 << 20)?;
    let mut call = patch::branche(at, page).ok_or("out of reach, not installed")?;
    call[3] |= 0x80; // b -> bl
    patch::write_code(at, &call)
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    for f in [&PLACES.pending, &PLACES.notices] {
        if fnv(std::slice::from_raw_parts((base + f.at) as *const u8, f.size)) != f.hash {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.at));
        }
    }
    BASE.store(base, Ordering::Release);
    TALK.store(base + PLACES.talk, Ordering::Release);
    redirect(base + PLACES.takes, takes as *const () as usize)?;
    redirect(base + PLACES.asks, asks as *const () as usize).map(str::to_string)
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_both_slices() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        for (slice, p) in [(arm, &ARM), (x86, &X86)] {
            for f in [&p.pending, &p.notices] {
                assert_eq!(fnv(&slice[f.at..f.at + f.size]), f.hash, "{:#x}", f.at);
            }
        }
        for (at, to) in [(ARM.asks, ARM.pending.at), (ARM.takes, ARM.talk), (ARM.pending.at + 0x20, ARM.action)] {
            let call = u32::from_le_bytes(arm[at..at + 4].try_into().unwrap());
            assert_eq!((call >> 26, patch::cible_branche(at, call)), (0b100101, Some(to)), "{at:#x}");
        }
        for (at, to) in [(X86.asks, X86.pending.at), (X86.takes, X86.talk), (X86.pending.at + 0x15, X86.action)] {
            assert_eq!((x86[at], patch::cible_rel32_x86(at, &x86[at..at + 5])), (0xe8, Some(to)), "{at:#x}");
        }
    }
}
