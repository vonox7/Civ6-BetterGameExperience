//! `accord_essai` on macOS: see accord_essai.rs for the cause and the rule.
//!
//! No bit and no agreement in the lobby: it only undoes what this machine alone did to its copy of the
//! AI, so it brings this machine back to the others whether they have the fix or not. Network games
//! only; `accord_essai=off` in `rollover_proxy.cfg` turns it off at the next start of the game.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): `0x428350` / `0x420490` (action, from, to,
//! deal, only here) treats a deal; the fifth argument is 1 only when `0x427eec` / `0x420040` (called
//! by `SendWorkingDeal`) keeps the action on this machine, 0 for the ones that come as a message.
//! Rating a city calls `0x3653e0` / `0x353bd0` (list, key) for every city of the partner, which adds
//! an entry or renews it; `0x366d94` / `0x355630` frees what an entry holds.
//!
//! The trade screen asks `DealManager.GetPossibleDealItems` (`0x768f88` / `0x76b600`, a function of the
//! interface's Lua only) when it opens. Each city in that list is rated too, so the AI has learned them
//! all before the first offer is made: this is where a match really parted (run 1228-180836).

use super::accord_essai::Releve;
use super::journal::log;
use super::{absent_reactivation, patch};
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fonction {
    adresse: usize,
    taille: usize,
    /// FNV-1a 64 of the whole body.
    empreinte: u64,
    /// Whole instructions copied into the trampoline, none relative; 0: only called.
    prologue: usize,
}

struct Jeu {
    objets: Fonction,
    traiter: Fonction,
    apprendre: Fonction,
    detruire: Fonction,
}

const ARM: Jeu = Jeu {
    objets: Fonction { adresse: 0x768f88, taille: 0x290, empreinte: 0xb738_537f_51f7_caf2, prologue: 16 },
    traiter: Fonction { adresse: 0x428350, taille: 0x1f4, empreinte: 0x4ca2_1d7a_551f_212b, prologue: 16 },
    apprendre: Fonction { adresse: 0x3653e0, taille: 0x134, empreinte: 0xaf31_65d9_a064_e9e2, prologue: 16 },
    detruire: Fonction { adresse: 0x366d94, taille: 0x74, empreinte: 0x7a92_a3b4_aa6c_80fc, prologue: 0 },
};
#[allow(dead_code)]
const X86: Jeu = Jeu {
    objets: Fonction { adresse: 0x76b600, taille: 0x291, empreinte: 0x7e21_70f3_6dec_e407, prologue: 17 },
    traiter: Fonction { adresse: 0x420490, taille: 0x1b0, empreinte: 0xf02c_f9cf_40ba_3898, prologue: 17 },
    apprendre: Fonction { adresse: 0x353bd0, taille: 0x130, empreinte: 0x68e0_a827_d508_34f3, prologue: 16 },
    detruire: Fonction { adresse: 0x355630, taille: 0x90, empreinte: 0x6a04_9720_25bb_8320, prologue: 0 },
};
const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

static BASE: AtomicUsize = AtomicUsize::new(0);
static OBJETS: AtomicUsize = AtomicUsize::new(0);
static TRAITER: AtomicUsize = AtomicUsize::new(0);
static APPRENDRE: AtomicUsize = AtomicUsize::new(0);
static RETIREES: AtomicUsize = AtomicUsize::new(0);
/// Lines written: the window rates again at every change of the offer.
static LINES: AtomicUsize = AtomicUsize::new(0);
const MAX_LINES: usize = 40;

thread_local! {
    /// The lists noted during the rating in progress on this thread, None outside one.
    static ESSAI: RefCell<Option<Vec<Releve>>> = const { RefCell::new(None) };
}

/// `accord_essai=off` (last occurrence) turns the fix off.
fn wanted(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("accord_essai=")).last().map(str::trim) != Some("off")
}

/// From its creation to its end the lists of cities are noted, and then put back, also if the game
/// leaves the function with an error.
struct Rating {
    what: &'static str,
}

impl Rating {
    /// None in a rating already begun on this thread, and outside a network game.
    fn begin(what: &'static str) -> Option<Self> {
        (absent_reactivation::partie_reseau()
            && ESSAI.with_borrow_mut(|e| if e.is_none() { *e = Some(Vec::new()); true } else { false }))
        .then(|| Rating { what }) // not then_some: a Rating built and dropped would end the outer one
    }
}

impl Drop for Rating {
    fn drop(&mut self) {
        let detruire: unsafe extern "C" fn(usize) -> usize = unsafe { std::mem::transmute(BASE.load(Ordering::Relaxed) + JEU.detruire.adresse) };
        for releve in ESSAI.take().unwrap_or_default() {
            let line = match unsafe { releve.remettre(|e| { detruire(e); }) } {
                Some(n) => {
                    let total = RETIREES.fetch_add(n, Ordering::Relaxed) + n;
                    format!("open trade, {}: {n} city(ies) the AI did not know taken out again, {total} so far", self.what)
                }
                None => format!("open trade, {}: the AI's list of cities shrank, left as it is", self.what),
            };
            if LINES.fetch_add(1, Ordering::Relaxed) < MAX_LINES {
                log(&line);
            }
        }
    }
}

/// `DealManager.GetPossibleDealItems`: a Lua function, which can end with an error.
unsafe extern "C-unwind" fn sur_objets(lua: usize) -> i32 {
    let suite: unsafe extern "C-unwind" fn(usize) -> i32 = std::mem::transmute(OBJETS.load(Ordering::Acquire));
    let _rating = Rating::begin("list of items");
    suite(lua)
}

unsafe extern "C-unwind" fn sur_traiter(action: i32, de: i32, a: i32, accord: usize, ici: u32) -> u64 {
    let suite: unsafe extern "C-unwind" fn(i32, i32, i32, usize, u32) -> u64 = std::mem::transmute(TRAITER.load(Ordering::Acquire));
    let _rating = if ici & 1 != 0 { Rating::begin("offer") } else { None };
    suite(action, de, a, accord, ici)
}

unsafe extern "C" fn sur_apprendre(liste: usize, cle: usize) {
    let suite: unsafe extern "C" fn(usize, usize) = std::mem::transmute(APPRENDRE.load(Ordering::Acquire));
    ESSAI.with_borrow_mut(|e| {
        if let Some(e) = e {
            if !e.iter().any(|r| r.est(liste)) {
                e.push(Releve::nouveau(liste));
            }
        }
    });
    suite(liste, cle);
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    if !wanted(cfg) {
        return Ok("accord_essai=off".into());
    }
    let j = &JEU;
    for f in [&j.objets, &j.traiter, &j.apprendre, &j.detruire] {
        if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.adresse));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    patch::hook_with_trampoline_publie(base + j.apprendre.adresse, j.apprendre.prologue, sur_apprendre as *const () as usize, &APPRENDRE)?;
    patch::hook_with_trampoline_publie(base + j.objets.adresse, j.objets.prologue, sur_objets as *const () as usize, &OBJETS)?;
    let m = patch::hook_with_trampoline_publie(base + j.traiter.adresse, j.traiter.prologue, sur_traiter as *const () as usize, &TRAITER)?;
    Ok(format!("installed ({m})"))
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second rating inside the first neither starts nor ends anything.
    #[test]
    fn a_rating_in_a_rating() {
        let begun = || ESSAI.with_borrow(|e| e.is_some());
        assert!(Rating::begin("no network game").is_none() && !begun());
        ESSAI.set(Some(Vec::new()));
        assert!(Rating::begin("inner").is_none());
        assert!(begun(), "the outer one goes on");
        drop(Rating { what: "outer" });
        assert!(!begun());
    }

    #[test]
    fn setting() {
        assert!(wanted("") && wanted("accord_essai=on\n"));
        assert!(!wanted("a=b\n accord_essai=off \n"));
        assert!(wanted("accord_essai=off\naccord_essai=on\n"), "last occurrence");
    }

    /// The functions in both slices of the installed GameCore, and who calls them how.
    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        for (t, j) in [(arm, &ARM), (x86, &X86)] {
            for f in [&j.objets, &j.traiter, &j.apprendre, &j.detruire] {
                assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte, "{:#x}", f.adresse);
            }
        }
        let mot = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        for (site, cible) in [(0x4280c4, ARM.traiter.adresse), (0x8464b8, ARM.traiter.adresse), (0x4a62f8, ARM.apprendre.adresse), (0x3654dc, ARM.detruire.adresse)] {
            assert_eq!(patch::cible_branche(site, mot(site)), Some(cible), "{site:#x}");
        }
        assert_eq!([mot(0x428080), mot(0x4280c0), mot(0x8464b4)], [0x5280_0024, 0x5280_0004, 0x5280_0004], "w4 = 1 here, 0 for all, 0 from a message");
        for (site, cible) in [(0x4201af, X86.traiter.adresse), (0x4201e8, X86.traiter.adresse), (0x353cc5, X86.detruire.adresse)] {
            assert_eq!(patch::cible_rel32_x86(site, &x86[site..site + 5]), Some(cible), "{site:#x}");
        }
        assert_eq!(x86[0x4201a9..0x4201af], [0x41, 0xb8, 1, 0, 0, 0]);
        // The copied prologues: no address relative to the code.
        for m in [&ARM.objets, &ARM.traiter, &ARM.apprendre].iter().flat_map(|f| (0..4).map(|k| mot(f.adresse + 4 * k))) {
            assert!(m & 0x1f00_0000 != 0x1000_0000 && m & 0x7c00_0000 != 0x1400_0000 && m & 0x7e00_0000 != 0x3400_0000, "{m:#x}");
        }
        assert_eq!(x86[X86.apprendre.adresse..][..16], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x81, 0xec, 0xe8, 0, 0, 0]);
        assert_eq!(x86[X86.objets.adresse..][..17], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x38]);
        // The function registered under that name: adrp and add of it, then of the name.
        let adrp_add = |a: usize| {
            let (p, o) = (mot(a), mot(a + 4));
            let pages = ((((p >> 5) & 0x7_ffff) << 2 | (p >> 29) & 3) as i32) << 11 >> 11;
            ((a & !0xfff) as i64 + pages as i64 * 0x1000) as usize + ((o >> 10) & 0xfff) as usize
        };
        assert_eq!(adrp_add(0x768b14), ARM.objets.adresse);
        assert!(arm[adrp_add(0x768b1c)..].starts_with(b"GetPossibleDealItems\0"));
        assert_eq!(x86[X86.traiter.adresse..][..17], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x18]);
    }
}
