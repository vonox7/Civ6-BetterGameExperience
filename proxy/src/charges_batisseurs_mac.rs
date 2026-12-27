//! `charges_batisseurs` on macOS: see charges_batisseurs.rs for the race and the rule. POL.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64):
//! - the effect `AdjustUnitChargesEffect` `0x6a3dc0` / `0x6a9160` (effect, context, value): for a
//!   unit type with charges (`+0x540`), over the cities of the player it takes the tile
//!   (`0x348398` / `0x335100`) and its rating (`0x348598` / `0x335300`) for `m_bestImprovementToMake`
//!   (`+0x258` of the city's CityBuild), then adds the value over the turns (`0xc05af8` /
//!   `0xc1e830`) to the context;
//! - the job that rates the buildings of a tile, `0x339f48` / `0x325690`, calls it on its thread;
//! - before the jobs of a player start, `0x335308` prepares each city, `0x34268c` / `0x32ed00`; the
//!   other start is one city alone (founded, taken), `0x341fb4` / `0x32e570`, which prepares only
//!   that one: there all cities of the player are noted.
//! Outside these jobs the effect stays the game's.

use super::charges_batisseurs::{fixe, valeur, Notes};
use super::journal::log;
use super::sources::{self, CHARGES};
use super::{patch, pol};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::RwLock;

struct Fonction {
    adresse: usize,
    taille: usize,
    /// FNV-1a 64 of the whole body.
    empreinte: u64,
    /// Whole instructions copied into the trampoline, none relative; 0: only called.
    prologue: usize,
}

struct Jeu {
    effet: Fonction,
    preparer: Fonction,
    une_ville: Fonction,
    noter_batiments: Fonction,
    case: Fonction,
    note: Fonction,
    /// (sret, value, turns, from, to) with the result by address.
    sur_les_tours: Fonction,
    joueur: usize,
}

const ARM: Jeu = Jeu {
    effet: Fonction { adresse: 0x6a3dc0, taille: 0x134, empreinte: 0xf028_69c5_d6a6_01aa, prologue: 16 },
    preparer: Fonction { adresse: 0x34268c, taille: 0x5e8, empreinte: 0xc8b3_dc7f_045f_d682, prologue: 16 },
    une_ville: Fonction { adresse: 0x341fb4, taille: 0x6d8, empreinte: 0xccef_47a9_7bc5_8519, prologue: 16 },
    noter_batiments: Fonction { adresse: 0x339f48, taille: 0x162c, empreinte: 0x1cbb_3804_2f29_0e64, prologue: 16 },
    case: Fonction { adresse: 0x348398, taille: 0x200, empreinte: 0x1061_d12b_173b_b062, prologue: 0 },
    note: Fonction { adresse: 0x348598, taille: 0x140, empreinte: 0xb58b_24c4_6ffb_fd12, prologue: 0 },
    sur_les_tours: Fonction { adresse: 0xc05af8, taille: 0x128, empreinte: 0xc564_bb9f_e495_cb1a, prologue: 0 },
    joueur: 0x3bbebc,
};
#[allow(dead_code)]
const X86: Jeu = Jeu {
    effet: Fonction { adresse: 0x6a9160, taille: 0x160, empreinte: 0x40ca_3611_15cf_ff79, prologue: 17 },
    preparer: Fonction { adresse: 0x32ed00, taille: 0x6c0, empreinte: 0xfc98_7760_4052_f87e, prologue: 20 },
    une_ville: Fonction { adresse: 0x32e570, taille: 0x790, empreinte: 0xeb37_ecfc_caa1_5a85, prologue: 20 },
    noter_batiments: Fonction { adresse: 0x325690, taille: 0x1a50, empreinte: 0xe129_2417_cb0b_417f, prologue: 20 },
    case: Fonction { adresse: 0x335100, taille: 0x200, empreinte: 0xcc21_e3e0_7400_06d7, prologue: 0 },
    note: Fonction { adresse: 0x335300, taille: 0x160, empreinte: 0xf0ae_7735_ad38_c3a6, prologue: 0 },
    sur_les_tours: Fonction { adresse: 0xc1e830, taille: 0x140, empreinte: 0xc12c_ae26_c306_ed01, prologue: 0 },
    joueur: 0x3ae800,
};
const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

/// Of the context: player, unit type, float, first and last turn, result. Of a player: cities; of
/// them: list (city, , next); of a city: id, owner, CityBuild; of a CityBuild: city, best improvement.
const CTX_JOUEUR: usize = 0x80;
const CTX_UNITE: usize = 0x90;
const CTX_DEBUT: usize = 0xb4;
const CTX_FIN: usize = 0xb8;
const CTX_FACTEUR: usize = 0xbc;
const CTX_RESULTAT: usize = 0xc0;
const UNITE_CHARGES: usize = 0x540;
const JOUEUR_VILLES: usize = 0x6d8;
const VILLES_LISTE: usize = 0xd8;
const VILLE_NUMERO: usize = 0xb0;
const VILLE_PROPRIETAIRE: usize = 0xe0;
const VILLE_BUILD: usize = 0x1958;
const BUILD_VILLE: usize = 0x98;
const BUILD_MEILLEURE: usize = 0x258;

static BASE: AtomicUsize = AtomicUsize::new(0);
static EFFET: AtomicUsize = AtomicUsize::new(0);
static PREPARER: AtomicUsize = AtomicUsize::new(0);
static UNE_VILLE: AtomicUsize = AtomicUsize::new(0);
static NOTER_BATIMENTS: AtomicUsize = AtomicUsize::new(0);
static EN_SERVICE: AtomicBool = AtomicBool::new(false);
static DITE: AtomicBool = AtomicBool::new(false);
static NOTES: RwLock<Notes> = RwLock::new(Notes::new());

thread_local! {
    static UNE_SEULE: Cell<bool> = const { Cell::new(false) };
    static BATIMENTS: Cell<bool> = const { Cell::new(false) };
}

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

/// The bit of sources.rs in service.
pub fn sources() -> u32 {
    if EN_SERVICE.load(Ordering::Relaxed) { CHARGES.1 } else { 0 }
}

fn actif() -> bool {
    pol::sources() & CHARGES.1 != 0
}

/// A function of the game that returns by address: in x8 on arm64, as the first argument on x86_64.
unsafe fn par_adresse(f: usize, a: usize, b: usize, c: usize, d: usize) -> i32 {
    let mut r = 0i32;
    #[cfg(target_arch = "aarch64")]
    std::arch::asm!("blr {f}", f = in(reg) f, in("x8") &mut r, inout("x0") a => _, inout("x1") b => _, inout("x2") c => _, inout("x3") d => _, clobber_abi("C"));
    #[cfg(not(target_arch = "aarch64"))]
    {
        let f: unsafe extern "C" fn(*mut i32, usize, usize, usize, usize) = std::mem::transmute(f);
        f(&mut r, a, b, c, d);
    }
    r
}

/// The best improvement still to make in a city, as the effect rates it.
unsafe fn note(build: usize) -> Option<i32> {
    let base = BASE.load(Ordering::Relaxed);
    let meilleure: i32 = rd(build + BUILD_MEILLEURE);
    let case: unsafe extern "C" fn(usize, i32, i32, i32) -> usize = std::mem::transmute(base + JEU.case.adresse);
    let c = if meilleure == -1 { 0 } else { case(build, meilleure, -1, 0) };
    (c != 0).then(|| par_adresse(base + JEU.note.adresse, build, meilleure as u32 as usize, c, 0))
}

unsafe fn cle(ville: usize) -> (i32, i32) {
    (rd(ville + VILLE_PROPRIETAIRE), rd(ville + VILLE_NUMERO))
}

struct Villes(usize);
impl Iterator for Villes {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        (self.0 != 0).then(|| unsafe {
            let ville = rd(self.0);
            self.0 = rd(self.0 + 0x10);
            ville
        })
    }
}
unsafe fn villes(joueur: usize) -> Villes {
    Villes(rd(rd::<usize>(joueur + JOUEUR_VILLES) + VILLES_LISTE))
}

fn garder(ville: (i32, i32), note: Option<i32>) {
    NOTES.write().unwrap_or_else(|e| e.into_inner()).noter(ville, note);
}

unsafe extern "C" fn sur_preparer(build: usize) {
    let suite: unsafe extern "C" fn(usize) = std::mem::transmute(PREPARER.load(Ordering::Acquire));
    suite(build);
    if !actif() {
        return;
    }
    let ville: usize = rd(build + BUILD_VILLE);
    garder(cle(ville), note(build));
    if UNE_SEULE.get() {
        let joueur: unsafe extern "C" fn(i32) -> usize = std::mem::transmute(BASE.load(Ordering::Relaxed) + JEU.joueur);
        let j = joueur(rd(ville + VILLE_PROPRIETAIRE));
        if j != 0 {
            for v in villes(j).filter(|&v| v != ville) {
                garder(cle(v), note(rd(v + VILLE_BUILD)));
            }
        }
    }
}

unsafe extern "C" fn sur_une_ville(build: usize) -> usize {
    let suite: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(UNE_VILLE.load(Ordering::Acquire));
    let avant = UNE_SEULE.replace(true);
    let r = suite(build);
    UNE_SEULE.set(avant);
    r
}

unsafe extern "C" fn sur_noter_batiments(case: usize) -> usize {
    let suite: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(NOTER_BATIMENTS.load(Ordering::Acquire));
    let avant = BATIMENTS.replace(true);
    let r = suite(case);
    BATIMENTS.set(avant);
    r
}

unsafe extern "C" fn sur_effet(effet: usize, ctx: usize, x2: usize) -> u64 {
    let suite: unsafe extern "C" fn(usize, usize, usize) -> u64 = std::mem::transmute(EFFET.load(Ordering::Acquire));
    if !BATIMENTS.get() || x2 == 0 || !actif() {
        return suite(effet, ctx, x2);
    }
    let (joueur, unite): (usize, usize) = (rd(ctx + CTX_JOUEUR), rd(ctx + CTX_UNITE));
    if joueur == 0 || unite == 0 || rd::<i32>(unite + UNITE_CHARGES) < 1 {
        return suite(effet, ctx, x2);
    }
    let Some(note) = NOTES.read().unwrap_or_else(|e| e.into_inner()).meilleure(villes(joueur).map(|v| cle(v))) else {
        return suite(effet, ctx, x2);
    };
    if note > 0 {
        let (v, f) = (valeur(rd(x2 + 8), note), fixe(rd(ctx + CTX_FACTEUR)));
        let (debut, fin): (u32, u32) = (rd(ctx + CTX_DEBUT), rd(ctx + CTX_FIN));
        let r = par_adresse(BASE.load(Ordering::Relaxed) + JEU.sur_les_tours.adresse, &v as *const i32 as usize, &f as *const i32 as usize, debut as usize, fin as usize);
        let total: i32 = rd(ctx + CTX_RESULTAT);
        std::ptr::write_unaligned((ctx + CTX_RESULTAT) as *mut i32, total.wrapping_add(r >> 8));
    }
    if !DITE.swap(true, Ordering::Relaxed) {
        log(&format!("more charges for builders: rated with the improvements known before the jobs of the cities ({note})"));
    }
    1
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    if sources::demandes(cfg) & CHARGES.1 == 0 {
        return Ok("charges_batisseurs=off".into());
    }
    let j = &JEU;
    for f in [&j.effet, &j.preparer, &j.une_ville, &j.noter_batiments, &j.case, &j.note, &j.sur_les_tours] {
        if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
            return Err(format!("GameCore inattendu ({:#x}), aucun détour", f.adresse));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    let mut methode = "";
    for (f, crochet, trampoline) in [
        (&j.preparer, sur_preparer as *const () as usize, &PREPARER),
        (&j.une_ville, sur_une_ville as *const () as usize, &UNE_VILLE),
        (&j.noter_batiments, sur_noter_batiments as *const () as usize, &NOTER_BATIMENTS),
        (&j.effet, sur_effet as *const () as usize, &EFFET),
    ] {
        methode = patch::hook_with_trampoline_publie(base + f.adresse, f.prologue, crochet, trampoline)?;
    }
    EN_SERVICE.store(true, Ordering::Relaxed);
    Ok(format!("posé ({methode})"))
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The functions in both slices of the installed GameCore, and the calls between them.
    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        for (t, j) in [(arm, &ARM), (x86, &X86)] {
            for f in [&j.effet, &j.preparer, &j.une_ville, &j.noter_batiments, &j.case, &j.note, &j.sur_les_tours] {
                assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte, "{:#x}", f.adresse);
            }
        }
        let mot = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        for (site, cible) in [(0x6a3e38, ARM.case.adresse), (0x6a3e58, ARM.note.adresse), (0x6a3ec0, ARM.sur_les_tours.adresse), (0x341ff0, ARM.preparer.adresse), (0x33539c, ARM.preparer.adresse), (0x339f20, ARM.noter_batiments.adresse), (0x343338, ARM.joueur)] {
            assert_eq!(patch::cible_branche(site, mot(site)), Some(cible), "{site:#x}");
        }
        for (site, cible) in [(0x6a91f8, X86.case.adresse), (0x6a9215, X86.note.adresse), (0x6a9296, X86.sur_les_tours.adresse), (0x32e5a1, X86.preparer.adresse), (0x32faeb, X86.joueur)] {
            assert_eq!(patch::cible_rel32_x86(site, &x86[site..site + 5]), Some(cible), "{site:#x}");
        }
        // The copied prologues: no address relative to the code.
        for m in [&ARM.effet, &ARM.preparer, &ARM.une_ville, &ARM.noter_batiments].iter().flat_map(|f| (0..4).map(|k| mot(f.adresse + 4 * k))) {
            assert!(m & 0x1f00_0000 != 0x1000_0000 && m & 0x7c00_0000 != 0x1400_0000 && m & 0x7e00_0000 != 0x3400_0000, "{m:#x}");
        }
        let debut = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48];
        for (f, sub) in [(&X86.effet, 0x83), (&X86.preparer, 0x81), (&X86.une_ville, 0x81), (&X86.noter_batiments, 0x81)] {
            assert_eq!((&x86[f.adresse..f.adresse + 14], x86[f.adresse + 14]), (&debut[..], sub), "{:#x}", f.adresse);
        }
    }
}
