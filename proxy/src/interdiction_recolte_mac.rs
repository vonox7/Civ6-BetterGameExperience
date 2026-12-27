//! World Congress ban on clearing a feature (`interdiction_recolte`), macOS. POL, rule and what is
//! missing for Windows in sources.rs.
//!
//! `Player.m_aChopBehaviors` has an entry per effect on clearing a feature: feature, ban or not,
//! yield, amount. The effect of the ban calls the function that adds it with yield -1 and amount 0,
//! but the function stores these two only for an entry that is not a ban: a ban keeps what was on
//! the stack, another value on each machine, and the archive of every player under the ban differs
//! at the next sync check. We store the two values the caller gave.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): `0x9c0b74` / `0x9b7c50` (player, feature, ban,
//! yield, amount), which skips the two at `0x9c0b98` / `0x9b7c6c` and always appends to the vector in
//! `player+0x5c8` (end in `+0x5d0`); called by the ban (`0xd7c928` / `0xd91eb0`) and by the yield.

use super::journal::log;
use super::sources::{self, INTERDICTION};
use super::{patch, pol};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct Jeu {
    ajouter: usize,
    taille: usize,
    /// FNV-1a 64 of the whole body.
    empreinte: u64,
    /// Whole instructions copied into the trampoline, none relative.
    prologue: usize,
}

const ARM: Jeu = Jeu { ajouter: 0x9c0b74, taille: 0x108, empreinte: 0x516c_b7a8_bfb1_8ad8, prologue: 16 };
#[allow(dead_code)]
const X86: Jeu = Jeu { ajouter: 0x9b7c50, taille: 0xf3, empreinte: 0x0413_64e6_3bbe_f4d2, prologue: 17 };
const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

/// Of the player: end of the vector. Of an entry: size, ban, yield, amount.
const FIN: usize = 0x5d0;
const ENTREE: usize = 0x10;
const INTERDIT: usize = 4;
const RENDEMENT: usize = 8;
const MONTANT: usize = 12;

static AJOUTER: AtomicUsize = AtomicUsize::new(0);
static EN_SERVICE: AtomicBool = AtomicBool::new(false);
static DITE: AtomicBool = AtomicBool::new(false);

/// The bit of sources.rs in service.
pub fn sources() -> u32 {
    if EN_SERVICE.load(Ordering::Relaxed) { INTERDICTION.1 } else { 0 }
}

unsafe extern "C" fn sur_ajouter(joueur: usize, element: i32, interdit: u32, rendement: i32, montant: i32) {
    let suite: unsafe extern "C" fn(usize, i32, u32, i32, i32) = std::mem::transmute(AJOUTER.load(Ordering::Acquire));
    suite(joueur, element, interdit, rendement, montant);
    if interdit & 1 == 0 || pol::sources() & INTERDICTION.1 == 0 {
        return;
    }
    let e = std::ptr::read_unaligned((joueur + FIN) as *const usize) - ENTREE;
    if std::ptr::read((e + INTERDIT) as *const u8) == 0 {
        return;
    }
    let avant = [RENDEMENT, MONTANT].map(|c| std::ptr::read_unaligned((e + c) as *const i32));
    std::ptr::write_unaligned((e + RENDEMENT) as *mut i32, rendement);
    std::ptr::write_unaligned((e + MONTANT) as *mut i32, montant);
    if !DITE.swap(true, Ordering::Relaxed) {
        log(&format!("ban on clearing feature {element}: yield {rendement} and amount {montant} stored, the game had left {avant:?}"));
    }
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    if sources::demandes(cfg) & INTERDICTION.1 == 0 {
        return Ok("interdiction_recolte=off".into());
    }
    let corps = std::slice::from_raw_parts((base + JEU.ajouter) as *const u8, JEU.taille);
    if fnv(corps) != JEU.empreinte {
        return Err(format!("GameCore inattendu ({:#x}), aucun détour", JEU.ajouter));
    }
    let m = patch::hook_with_trampoline_publie(base + JEU.ajouter, JEU.prologue, sur_ajouter as *const () as usize, &AJOUTER)?;
    EN_SERVICE.store(true, Ordering::Relaxed);
    Ok(format!("posé ({m})"))
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The function in both slices of the installed GameCore, and the test it makes.
    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        for (t, j) in [(arm, &ARM), (x86, &X86)] {
            assert_eq!(fnv(&t[j.ajouter..j.ajouter + j.taille]), j.empreinte, "{:#x}", j.ajouter);
        }
        let mot = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        assert_eq!(mot(0x9c0b98), 0x3700_0042, "tbnz w2, #0, +8");
        // The ban: yield -1, amount 0.
        assert_eq!([mot(0xd7c93c), mot(0xd7c940), mot(0xd7c944)], [0x5280_0022, 0x1280_0003, 0x5280_0004]);
        assert_eq!(patch::cible_branche(0xd7c948, mot(0xd7c948)), Some(ARM.ajouter));
        assert_eq!(x86[0x9b7c6a..0x9b7c6e], [0x85, 0xd2, 0x75, 0x07], "test edx, edx ; jne +7");
        assert_eq!(patch::cible_rel32_x86(0xd91eca, &x86[0xd91eca..0xd91ecf]), Some(X86.ajouter));
        let a = X86.ajouter;
        assert_eq!(x86[a..a + 17], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x18]);
    }
}
