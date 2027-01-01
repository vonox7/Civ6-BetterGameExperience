//! Effects for a unit that stands on an improvement, macOS: see on_improvement_rules.rs. Windows: on_improvement.rs.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): the test `0xd0b92c` / `0xd221d0` asks at
//! `0xd0ba5c` / `0xd222d1` whether the civilization can build it (`0x73841c` / `0x745090`).

use super::journal::log;
use super::version::POL_BIT_ON_IMPROVEMENT;
use super::{patch, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "on_improvement_rules.rs"]
mod rules;

struct Places {
    test: usize,
    size: usize,
    /// FNV-1a 64 of these bytes.
    hash: u64,
    call: usize,
    can_build: usize,
}
#[allow(dead_code)]
const ARM: Places = Places { test: 0xd0_b92c, size: 0x17c, hash: 0xfbd7_0010_d499_5c8b, call: 0xd0_ba5c, can_build: 0x73_841c };
#[allow(dead_code)]
const X86: Places = Places { test: 0xd2_21d0, size: 0x13e, hash: 0xef59_39d3_c656_3a1c, call: 0xd2_22d1, can_build: 0x74_5090 };
const PLACES: Places = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

static CAN_BUILD: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn can_build(improvement: i32, player: i32) -> bool {
    let game: unsafe extern "C" fn(i32, i32) -> u32 = std::mem::transmute(CAN_BUILD.load(Ordering::Acquire));
    let (answer, text) = rules::answer(pol::bit(POL_BIT_ON_IMPROVEMENT), game(improvement, player) & 1 != 0, improvement, player);
    if let Some(t) = text {
        log(&t);
    }
    answer
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    if fnv(std::slice::from_raw_parts((base + PLACES.test) as *const u8, PLACES.size)) != PLACES.hash {
        return Err(format!("unexpected GameCore ({:#x}), not installed", PLACES.test));
    }
    CAN_BUILD.store(base + PLACES.can_build, Ordering::Release);
    let call = base + PLACES.call;
    let code = patch::jump(can_build as *const () as usize);
    let how = if cfg!(target_arch = "x86_64") {
        let page = patch::executable_near(&code, call, 1 << 30)?;
        patch::write_code(call, &patch::rel32_x86(0xe8, call, page).ok_or("out of reach, not installed")?)?
    } else {
        let page = patch::executable_near(&code, call, 120 << 20)?;
        let mut branch = patch::branche(call, page).ok_or("out of reach, not installed")?;
        branch[3] |= 0x80; // b -> bl
        patch::write_code(call, &branch)?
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
            assert_eq!(fnv(&slice[p.test..p.test + p.size]), p.hash, "{:#x}", p.test);
        }
        let call = u32::from_le_bytes(arm[ARM.call..ARM.call + 4].try_into().unwrap());
        assert_eq!((call >> 26, patch::cible_branche(ARM.call, call)), (0b100101, Some(ARM.can_build)));
        assert_eq!(x86[X86.call], 0xe8);
        assert_eq!(patch::cible_rel32_x86(X86.call, &x86[X86.call..X86.call + 5]), Some(X86.can_build));
    }
}
