//! The rating of missionaries, macOS: see religious_targets_rules.rs. Windows: religious_targets.rs.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): `0x6a4028` / `0x6a93f0` takes the share of religious
//! targets into the rating (second argument: about what).

use super::version::POL_BIT_RELIGIOUS_TARGETS;
use super::{analyse_villes_regle, patch, pol, religious_targets_rules as rules};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Function {
    at: usize,
    size: usize,
    /// FNV-1a 64 of these bytes.
    hash: u64,
    /// Whole instructions, none relative, that make room for the jump.
    first: usize,
}
/// `sub sp, sp, #0xb0`.
#[allow(dead_code)]
const ARM: Function = Function { at: 0x6a_4028, size: 0x2f4, hash: 0x7a75_d363_7f1e_f4f9, first: 4 };
/// `push rbp`, `mov rbp, rsp`, `push r15`.
#[allow(dead_code)]
const X86: Function = Function { at: 0x6a_93f0, size: 0x360, hash: 0x6743_1731_772d_c642, first: 6 };
const SHARE: Function = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

type Share = unsafe extern "C" fn(usize, usize, usize, usize) -> usize;
static GAME: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn share(a: usize, about: usize, c: usize, d: usize) -> usize {
    let game: Share = std::mem::transmute(GAME.load(Ordering::Acquire));
    if pol::bit(POL_BIT_RELIGIOUS_TARGETS) && analyse_villes_regle::in_a_job() {
        return rules::rate(about, || game(a, about, c, d));
    }
    game(a, about, c, d)
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    let at = base + SHARE.at;
    let bytes = std::slice::from_raw_parts(at as *const u8, SHARE.size);
    if fnv(bytes) != SHARE.hash {
        return Err(format!("unexpected GameCore ({:#x}), not installed", SHARE.at));
    }
    let reach = if cfg!(target_arch = "x86_64") { 1 << 30 } else { 120 << 20 };
    let mut back = bytes[..SHARE.first].to_vec();
    back.extend(patch::jump(at + SHARE.first));
    GAME.store(patch::executable_near(&back, at, reach)?, Ordering::Release);
    let page = patch::executable_near(&patch::jump(share as *const () as usize), at, reach)?;
    let how = if cfg!(target_arch = "x86_64") {
        let mut jump = patch::rel32_x86(0xe9, at, page).ok_or("out of reach, not installed")?.to_vec();
        jump.resize(SHARE.first, 0x90);
        patch::write_code(at, &jump)?
    } else {
        patch::write_code(at, &patch::branche(at, page).ok_or("out of reach, not installed")?)?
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
        for (slice, f) in [(arm, &ARM), (x86, &X86)] {
            assert_eq!(fnv(&slice[f.at..f.at + f.size]), f.hash, "{:#x}", f.at);
        }
        assert_eq!(arm[ARM.at..ARM.at + 4], 0xd102_c3ffu32.to_le_bytes());
        assert_eq!(x86[X86.at..X86.at + 6], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57]);
    }
}
