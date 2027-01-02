//! Plans an AI left behind in a human's seat, macOS: see leftover_plans_rules.rs. Windows: leftover_plans.rs.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): once per turn and kind of plan, `0x81f700` /
//! `0x7fb290` lets every plan of a player go on (call `0x81f730` / `0x7fb2bb` of `0x30e2c` / `0x33410`).
//! `0x9bed74` / `0x9b5e40`: does a human play this player?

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
    pass: Function,
    plan: Function,
    human: Function,
    call: usize,
}
#[allow(dead_code)]
const ARM: Places = Places {
    pass: Function { at: 0x81_f700, size: 0x88, hash: 0x7cde_824b_30c4_ff4a },
    plan: Function { at: 0x03_0e2c, size: 0x3b4, hash: 0xcb9c_dd90_77b3_5a04 },
    human: Function { at: 0x9b_ed74, size: 0x28, hash: 0x9c90_d851_28b5_9cbf },
    call: 0x81_f730,
};
#[allow(dead_code)]
const X86: Places = Places {
    pass: Function { at: 0x7f_b290, size: 0x8b, hash: 0x1f45_b717_f66f_d01a },
    plan: Function { at: 0x03_3410, size: 0x40, hash: 0x2c64_cc34_bfc4_d9ed },
    human: Function { at: 0x9b_5e40, size: 0x20, hash: 0xfc8c_54f2_b60f_c704 },
    call: 0x7f_b2bb,
};
const PLACES: Places = if cfg!(target_arch = "x86_64") { X86 } else { ARM };
const OFFSETS: rules::Offsets = rules::Offsets { manager: 0x230, player: 0x338 };

static BASE: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn plan_turn(plan: usize, kind: u32) -> u8 {
    let base = BASE.load(Ordering::Acquire);
    if pol::bit(POL_BIT_LEFTOVER_PLANS) && rules::rests(plan, OFFSETS, std::mem::transmute(base + PLACES.human.at)) {
        return 1; // nothing left to do this turn
    }
    let game: unsafe extern "C" fn(usize, u32) -> u8 = std::mem::transmute(base + PLACES.plan.at);
    game(plan, kind)
}

/// The call at `at` leads to `to` instead.
unsafe fn redirect(at: usize, to: usize) -> Result<String, String> {
    let code = patch::jump(to);
    let how = if cfg!(target_arch = "x86_64") {
        let page = patch::executable_near(&code, at, 1 << 30)?;
        patch::write_code(at, &patch::rel32_x86(0xe8, at, page).ok_or("out of reach, not installed")?)?
    } else {
        let page = patch::executable_near(&code, at, 120 << 20)?;
        let mut call = patch::branche(at, page).ok_or("out of reach, not installed")?;
        call[3] |= 0x80; // b -> bl
        patch::write_code(at, &call)?
    };
    Ok(how.to_string())
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    for f in [&PLACES.pass, &PLACES.plan, &PLACES.human] {
        if fnv(std::slice::from_raw_parts((base + f.at) as *const u8, f.size)) != f.hash {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.at));
        }
    }
    BASE.store(base, Ordering::Release);
    redirect(base + PLACES.call, plan_turn as *const () as usize)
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
            for f in [&p.pass, &p.plan, &p.human] {
                assert_eq!(fnv(&slice[f.at..f.at + f.size]), f.hash, "{:#x}", f.at);
            }
        }
        let call = u32::from_le_bytes(arm[ARM.call..ARM.call + 4].try_into().unwrap());
        assert_eq!((call >> 26, patch::cible_branche(ARM.call, call)), (0b100101, Some(ARM.plan.at)));
        assert_eq!(x86[X86.call], 0xe8);
        assert_eq!(patch::cible_rel32_x86(X86.call, &x86[X86.call..X86.call + 5]), Some(X86.plan.at));
    }
}
