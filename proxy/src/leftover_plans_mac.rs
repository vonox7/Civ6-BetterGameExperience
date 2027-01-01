//! Plans an AI left behind in a human's seat, macOS: see leftover_plans_rules.rs. Windows: leftover_plans.rs.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): the end of a human's turn `0xa5ac8c` / `0xa5bd90`
//! jumps to the AI's work `0x3dbcb8` / `0x3d00a0`; the planning's list is made by `0xbf566c` / `0xc0c0a0`
//! and emptied by `0xbf5924` / `0xc0c3c0`; `0x9bfcd0` / `0x9b6db0` makes the influence map. The call `0x889888` / `0x86a264` lets a group look for units
//! (`0x881eb0` / `0x861b90`); `0x880d4c` / `0x8606b0` counts the units it has.

use super::journal::log;
use super::version::POL_BIT_LEFTOVER_PLANS;
use super::{patch, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "leftover_plans_rules.rs"]
mod rules;

struct Function {
    at: usize,
    size: usize,
    /// FNV-1a 64 of these bytes.
    hash: u64,
}
struct Places {
    turn_end: Function,
    start: Function,
    end: Function,
    influence: Function,
    jump: usize,
    work: usize,
    look: Function,
    count: Function,
    call: usize,
}
#[allow(dead_code)]
const ARM: Places = Places {
    turn_end: Function { at: 0xa5_ac8c, size: 0x3c, hash: 0x759c_07c1_09ab_a38d },
    start: Function { at: 0xbf_566c, size: 0x2b8, hash: 0x2799_7faa_8d27_157c },
    end: Function { at: 0xbf_5924, size: 0x128, hash: 0x2acc_3b6c_a609_876e },
    influence: Function { at: 0x9b_fcd0, size: 0x8, hash: 0xeac8_0a78_8ece_224e },
    jump: 0xa5_acc4,
    work: 0x3d_bcb8,
    look: Function { at: 0x88_1eb0, size: 0x580, hash: 0x61e8_ac92_b1ef_ce94 },
    count: Function { at: 0x88_0d4c, size: 0x1164, hash: 0xdae1_5ad0_547e_758a },
    call: 0x88_9888,
};
#[allow(dead_code)]
const X86: Places = Places {
    turn_end: Function { at: 0xa5_bd90, size: 0x31, hash: 0x7c32_f164_9787_f06f },
    start: Function { at: 0xc0_c0a0, size: 0x320, hash: 0x3399_19da_c3d6_2216 },
    end: Function { at: 0xc0_c3c0, size: 0x160, hash: 0x7313_8f22_a896_1509 },
    influence: Function { at: 0x9b_6db0, size: 0x11, hash: 0xc492_adc5_5530_f978 },
    jump: 0xa5_bdbc,
    work: 0x3d_00a0,
    look: Function { at: 0x86_1b90, size: 0x620, hash: 0xb1d3_13b6_623c_28a5 },
    count: Function { at: 0x86_06b0, size: 0x14e0, hash: 0x7e37_2164_1399_785a },
    call: 0x86_a264,
};
const PLACES: Places = if cfg!(target_arch = "x86_64") { X86 } else { ARM };
const OFFSETS: rules::Offsets = rules::Offsets { player: 0x98, planning: 0x6a8, priority: 0xb8 };

static BASE: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn work(ai: usize) {
    let base = BASE.load(Ordering::Acquire);
    if pol::bit(POL_BIT_LEFTOVER_PLANS) {
        let (influence, end, start) = (base + PLACES.influence.at, base + PLACES.end.at, base + PLACES.start.at);
        if let Some(t) = rules::renew(&OFFSETS, ai, std::mem::transmute(influence), std::mem::transmute(end), std::mem::transmute(start)) {
            log(&t);
        }
    }
    let game: unsafe extern "C" fn(usize) = std::mem::transmute(base + PLACES.work);
    game(ai)
}

unsafe extern "C" fn look(group: usize, units: usize, strength: *const i32, target: usize, c: u32, d: u32, e: usize) -> u64 {
    let base = BASE.load(Ordering::Acquire);
    if pol::bit(POL_BIT_LEFTOVER_PLANS) {
        rules::count(group, strength, target, std::mem::transmute(base + PLACES.count.at));
    }
    let game: unsafe extern "C" fn(usize, usize, *const i32, usize, u32, u32, usize) -> u64 = std::mem::transmute(base + PLACES.look.at);
    game(group, units, strength, target, c, d, e)
}

/// The jump or call at `at` leads to `to` instead.
unsafe fn redirect(at: usize, to: usize, call: bool) -> Result<String, String> {
    let code = patch::jump(to);
    let how = if cfg!(target_arch = "x86_64") {
        let page = patch::executable_near(&code, at, 1 << 30)?;
        patch::write_code(at, &patch::rel32_x86(if call { 0xe8 } else { 0xe9 }, at, page).ok_or("out of reach, not installed")?)?
    } else {
        let page = patch::executable_near(&code, at, 120 << 20)?;
        let mut branch = patch::branche(at, page).ok_or("out of reach, not installed")?;
        if call {
            branch[3] |= 0x80; // b -> bl
        }
        patch::write_code(at, &branch)?
    };
    Ok(how.to_string())
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    for f in [&PLACES.turn_end, &PLACES.start, &PLACES.end, &PLACES.influence, &PLACES.look, &PLACES.count] {
        if fnv(std::slice::from_raw_parts((base + f.at) as *const u8, f.size)) != f.hash {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.at));
        }
    }
    BASE.store(base, Ordering::Release);
    redirect(base + PLACES.jump, work as *const () as usize, false)?;
    redirect(base + PLACES.call, look as *const () as usize, true)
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
            for f in [&p.turn_end, &p.start, &p.end, &p.influence, &p.look, &p.count] {
                assert_eq!(fnv(&slice[f.at..f.at + f.size]), f.hash, "{:#x}", f.at);
            }
        }
        let jump = u32::from_le_bytes(arm[ARM.jump..ARM.jump + 4].try_into().unwrap());
        assert_eq!((jump >> 26, patch::cible_branche(ARM.jump, jump)), (0b000101, Some(ARM.work)));
        let call = u32::from_le_bytes(arm[ARM.call..ARM.call + 4].try_into().unwrap());
        assert_eq!((call >> 26, patch::cible_branche(ARM.call, call)), (0b100101, Some(ARM.look.at)));
        assert_eq!(x86[X86.call], 0xe8);
        assert_eq!(patch::cible_rel32_x86(X86.call, &x86[X86.call..X86.call + 5]), Some(X86.look.at));
        assert_eq!(x86[X86.jump], 0xe9);
        assert_eq!(patch::cible_rel32_x86(X86.jump, &x86[X86.jump..X86.jump + 5]), Some(X86.work));
    }
}
