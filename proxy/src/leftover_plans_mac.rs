//! Plans an AI left behind in a human's seat, macOS: see leftover_plans_rules.rs. Windows: leftover_plans.rs.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): the end of a human's turn `0xa5ac8c` / `0xa5bd90`
//! jumps to the AI's work `0x3dbcb8` / `0x3d00a0`; the planning's list is made by `0xbf566c` / `0xc0c0a0`
//! and emptied by `0xbf5924` / `0xc0c3c0`.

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
    jump: usize,
    work: usize,
}
#[allow(dead_code)]
const ARM: Places = Places {
    turn_end: Function { at: 0xa5_ac8c, size: 0x3c, hash: 0x759c_07c1_09ab_a38d },
    start: Function { at: 0xbf_566c, size: 0x2b8, hash: 0x2799_7faa_8d27_157c },
    end: Function { at: 0xbf_5924, size: 0x128, hash: 0x2acc_3b6c_a609_876e },
    jump: 0xa5_acc4,
    work: 0x3d_bcb8,
};
#[allow(dead_code)]
const X86: Places = Places {
    turn_end: Function { at: 0xa5_bd90, size: 0x31, hash: 0x7c32_f164_9787_f06f },
    start: Function { at: 0xc0_c0a0, size: 0x320, hash: 0x3399_19da_c3d6_2216 },
    end: Function { at: 0xc0_c3c0, size: 0x160, hash: 0x7313_8f22_a896_1509 },
    jump: 0xa5_bdbc,
    work: 0x3d_00a0,
};
const PLACES: Places = if cfg!(target_arch = "x86_64") { X86 } else { ARM };
const OFFSETS: rules::Offsets = rules::Offsets { player: 0x98, planning: 0x6a8, priority: 0xb8 };

static BASE: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn work(ai: usize) {
    let base = BASE.load(Ordering::Acquire);
    if pol::bit(POL_BIT_LEFTOVER_PLANS) {
        let (end, start) = (base + PLACES.end.at, base + PLACES.start.at);
        if let Some(t) = rules::renew(&OFFSETS, ai, std::mem::transmute(end), std::mem::transmute(start)) {
            log(&t);
        }
    }
    let game: unsafe extern "C" fn(usize) = std::mem::transmute(base + PLACES.work);
    game(ai)
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    for f in [&PLACES.turn_end, &PLACES.start, &PLACES.end] {
        if fnv(std::slice::from_raw_parts((base + f.at) as *const u8, f.size)) != f.hash {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.at));
        }
    }
    BASE.store(base, Ordering::Release);
    let jump = base + PLACES.jump;
    let code = patch::jump(work as *const () as usize);
    let how = if cfg!(target_arch = "x86_64") {
        let page = patch::executable_near(&code, jump, 1 << 30)?;
        patch::write_code(jump, &patch::rel32_x86(0xe9, jump, page).ok_or("out of reach, not installed")?)?
    } else {
        let page = patch::executable_near(&code, jump, 120 << 20)?;
        patch::write_code(jump, &patch::branche(jump, page).ok_or("out of reach, not installed")?)?
    };
    Ok(how.to_string())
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
            for f in [&p.turn_end, &p.start, &p.end] {
                assert_eq!(fnv(&slice[f.at..f.at + f.size]), f.hash, "{:#x}", f.at);
            }
        }
        let jump = u32::from_le_bytes(arm[ARM.jump..ARM.jump + 4].try_into().unwrap());
        assert_eq!((jump >> 26, patch::cible_branche(ARM.jump, jump)), (0b000101, Some(ARM.work)));
        assert_eq!(x86[X86.jump], 0xe9);
        assert_eq!(patch::cible_rel32_x86(X86.jump, &x86[X86.jump..X86.jump + 5]), Some(X86.work));
    }
}
