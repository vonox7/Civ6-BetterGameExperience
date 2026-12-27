//! What the visibility manager remembers of the map, macOS: `Visibility::Instance
//! .m_aExplicitLayers`, one instance per player and one shared by all (1000). POL, one switch per
//! fix (sources.rs, which also lists what is missing for Windows).
//!
//! **Routes the players remember** (`routes_memorisees`). The post-load pass (partie_chargee_mac.rs)
//! goes over the tiles and writes the route of the map into the memory of every player who sees the
//! tile. In play that write only happens when a route is made: a player who saw the tile later has
//! none. So the player who comes back differs from the host. As for the improvements, the write of
//! the pass is undone once the display has read it.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): step of the pass `0xac9cc8` / `0xad1e60`, for
//! each tile `0xac8d8c` / `0xad0ef0`, also called by the route made in play (`0xac8af0` /
//! `0xad0c80`): setter `0xa84dc8` / `0xa894a0` (manager, player, tile, route -> changed), getter
//! `0xa84d34` / `0xa89420`, route of the tile in `+0x47`.

use super::journal::log;
use super::sources::{self, Attente};
use super::{patch, pol};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

struct Fonction {
    adresse: usize,
    taille: usize,
    /// FNV-1a 64 of the whole body.
    empreinte: u64,
    /// Bytes copied into the trampoline: whole instructions, none relative.
    prologue: usize,
}

struct Jeu {
    ecrire_route: Fonction,
    lire_route: Fonction,
    /// The only caller of the setter, twice (players, then 1000).
    route_vue: Fonction,
}

const ARM: Jeu = Jeu {
    ecrire_route: Fonction { adresse: 0xa84dc8, taille: 0x8c, empreinte: 0x1a68_5d20_4e94_dce1, prologue: 16 },
    lire_route: Fonction { adresse: 0xa84d34, taille: 0x94, empreinte: 0x6bd6_3c5c_fe9f_695b, prologue: 0 },
    route_vue: Fonction { adresse: 0xac8d8c, taille: 0x1bc, empreinte: 0x3e80_d94c_2a5f_e0df, prologue: 0 },
};
#[allow(dead_code)]
const X86: Jeu = Jeu {
    ecrire_route: Fonction { adresse: 0xa894a0, taille: 0x74, empreinte: 0x4bb3_b6bb_3363_6913, prologue: 15 },
    lire_route: Fonction { adresse: 0xa89420, taille: 0x80, empreinte: 0x355a_6ee4_b9da_eeeb, prologue: 0 },
    route_vue: Fonction { adresse: 0xad0ef0, taille: 0x1b1, empreinte: 0x57f6_2579_6685_4386, prologue: 0 },
};
const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

static BASE: AtomicUsize = AtomicUsize::new(0);
static EN_SERVICE: AtomicU32 = AtomicU32::new(0);
static ECRIRE_ROUTE: AtomicUsize = AtomicUsize::new(0);
static EN_PASSE: AtomicBool = AtomicBool::new(false);
static DEFAITES: AtomicU32 = AtomicU32::new(0);
/// Of the manager in the first field.
static ATTENTE: Mutex<(usize, Attente)> = Mutex::new((0, Attente::new()));

type Ecrire = unsafe extern "C" fn(usize, i32, u32, i32) -> u64;

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// The bits of sources.rs in service.
pub fn sources() -> u32 {
    EN_SERVICE.load(Ordering::Relaxed)
}

fn actif(bit: u32) -> bool {
    sources() & bit != 0 && pol::actifs()
}

/// Start of the post-load pass.
pub fn debut_passe() {
    DEFAITES.store(0, Ordering::Relaxed);
    EN_PASSE.store(actif(sources::ROUTES.1), Ordering::SeqCst);
}

/// End of the post-load pass.
pub unsafe fn fin_passe() {
    if EN_PASSE.swap(false, Ordering::SeqCst) {
        defaire(None);
        log(&format!("loaded game: {} remembered route(s) of players left as saved", DEFAITES.load(Ordering::Relaxed)));
    }
}

unsafe fn defaire(case: Option<u32>) {
    let (gestionnaire, ecritures) = {
        let mut a = ATTENTE.lock().unwrap_or_else(|e| e.into_inner());
        (a.0, a.1.a_defaire(case))
    };
    let ecrire: Ecrire = std::mem::transmute(ECRIRE_ROUTE.load(Ordering::Acquire));
    for (joueur, case, avant) in ecritures {
        ecrire(gestionnaire, joueur, case, avant);
        DEFAITES.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe extern "C" fn sur_ecrire_route(gestionnaire: usize, joueur: i32, case: u32, route: i32) -> u64 {
    let ecrire: Ecrire = std::mem::transmute(ECRIRE_ROUTE.load(Ordering::Acquire));
    if !EN_PASSE.load(Ordering::SeqCst) {
        return ecrire(gestionnaire, joueur, case, route);
    }
    defaire(Some(case));
    let lire: unsafe extern "C" fn(usize, i32, u32) -> i32 = std::mem::transmute(BASE.load(Ordering::Relaxed) + JEU.lire_route.adresse);
    let avant = lire(gestionnaire, joueur, case);
    let r = ecrire(gestionnaire, joueur, case, route);
    if r & 0xff != 0 {
        let mut a = ATTENTE.lock().unwrap_or_else(|e| e.into_inner());
        a.0 = gestionnaire;
        a.1.noter(joueur, case, avant);
    }
    r
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    let demandes = sources::demandes(cfg) & sources::ROUTES.1;
    if demandes == 0 {
        return Ok("routes_memorisees=off".into());
    }
    for f in [&JEU.ecrire_route, &JEU.lire_route, &JEU.route_vue] {
        if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
            return Err(format!("GameCore inattendu ({:#x}), aucun détour", f.adresse));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    let f = &JEU.ecrire_route;
    let methode = patch::hook_with_trampoline_publie(base + f.adresse, f.prologue, sur_ecrire_route as *const () as usize, &ECRIRE_ROUTE)?;
    EN_SERVICE.store(demandes, Ordering::Relaxed);
    Ok(format!("posé, bits {demandes} ({methode})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The functions in both slices of the installed GameCore, and who calls the setter.
    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        let mut faux = Vec::new();
        for (t, j) in [(arm, &ARM), (x86, &X86)] {
            for f in [&j.ecrire_route, &j.lire_route, &j.route_vue] {
                let e = fnv(&t[f.adresse..f.adresse + f.taille]);
                if e != f.empreinte {
                    faux.push(format!("{:#x}: {e:#x}", f.adresse));
                }
            }
        }
        assert!(faux.is_empty(), "{faux:#?}");
        let mot = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        for (site, cible) in [(0xac8e70, ARM.ecrire_route.adresse), (0xac8e90, ARM.ecrire_route.adresse), (0xac8eb8, ARM.lire_route.adresse), (0xac9d14, ARM.route_vue.adresse)] {
            assert_eq!(patch::cible_branche(site, mot(site)), Some(cible), "{site:#x}");
        }
        for (site, cible) in [(0xad0fdf, X86.ecrire_route.adresse), (0xad0fff, X86.ecrire_route.adresse), (0xad1027, X86.lire_route.adresse), (0xad1e94, X86.route_vue.adresse)] {
            assert_eq!(patch::cible_rel32_x86(site, &x86[site..site + 5]), Some(cible), "{site:#x}");
        }
        // The copied prologues: no address relative to the code.
        for k in 0..4 {
            let m = mot(ARM.ecrire_route.adresse + 4 * k);
            assert!(m & 0x1f00_0000 != 0x1000_0000 && m & 0x7c00_0000 != 0x1400_0000 && m & 0x7e00_0000 != 0x3400_0000, "{m:#x}");
        }
        let a = X86.ecrire_route.adresse;
        assert_eq!(x86[a..a + 15], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x50, 0x89, 0xcb, 0x41, 0x89, 0xd6]);
    }
}
