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
//!
//! **Shared layer** (`couche_commune`). It holds the improvement and the route of each tile. The
//! game writes there what is made, but nothing when one disappears: the function that sets an
//! improvement (`0x737968` / `0x7446a9`) calls the writer `0x737e8c` / `0x744b40` only for a new one,
//! and the writer returns at once for -1; the route (`0xac8af0`) likewise. The layer is not in the
//! save, it is built from the map: after a rejoin such a tile has none, on the host still the old
//! one. We write "none" when one disappears: in the event of the removed improvement (`0x737af4` /
//! `0x744820`: event, tile, owner, improvement, pillaged; only called there, once the tile is empty;
//! a new improvement is written after it), and after the route function (manager, tile, route, ...)
//! when it left none. What a player remembers stays as it is. Setter of the improvements `0xa84b5c`
//! / `0xa89270`, getter `0xa84a78` / `0xa891a0` (partie_chargee_mac.rs).
//!
//! `fin_passe` says how many tiles of the shared layer differ from the map after a load.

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
    amelioration_retiree: Fonction,
    poser_route: Fonction,
    /// The writer of an improvement into the layers, which returns at once for -1.
    amelioration_vue: Fonction,
    ecrire_amelioration: usize,
    lire_amelioration: usize,
    /// The pointer to the game.
    partie: usize,
}

/// Of the game: the map; of the map: width, number of tiles, visibility manager; of its table: tile
/// by index; of a tile: column and row, improvement, route.
const PARTIE_CARTE: usize = 0x250;
const CARTE_LARGEUR: usize = 0x28;
const CARTE_NOMBRE: usize = 0x30;
const CARTE_VISIBILITE: usize = 0x288;
const CARTE_CASE: usize = 0x58;
const CASE_X: usize = 0x28;
const CASE_Y: usize = 0x2a;
const CASE_AMELIORATION: usize = 0x44;
const CASE_ROUTE: usize = 0x47;

const ARM: Jeu = Jeu {
    ecrire_route: Fonction { adresse: 0xa84dc8, taille: 0x8c, empreinte: 0x1a68_5d20_4e94_dce1, prologue: 16 },
    lire_route: Fonction { adresse: 0xa84d34, taille: 0x94, empreinte: 0x6bd6_3c5c_fe9f_695b, prologue: 0 },
    route_vue: Fonction { adresse: 0xac8d8c, taille: 0x1bc, empreinte: 0x3e80_d94c_2a5f_e0df, prologue: 0 },
    amelioration_retiree: Fonction { adresse: 0x737af4, taille: 0x1dc, empreinte: 0x6b0f_3e49_7e3c_eb66, prologue: 16 },
    poser_route: Fonction { adresse: 0xac8af0, taille: 0x1b8, empreinte: 0xc73d_ec58_388d_f04d, prologue: 16 },
    amelioration_vue: Fonction { adresse: 0x737e8c, taille: 0x190, empreinte: 0x7fe6_0a18_b861_0d57, prologue: 0 },
    ecrire_amelioration: 0xa84b5c,
    lire_amelioration: 0xa84a78,
    partie: 0x1390218,
};
#[allow(dead_code)]
const X86: Jeu = Jeu {
    ecrire_route: Fonction { adresse: 0xa894a0, taille: 0x74, empreinte: 0x4bb3_b6bb_3363_6913, prologue: 15 },
    lire_route: Fonction { adresse: 0xa89420, taille: 0x80, empreinte: 0x355a_6ee4_b9da_eeeb, prologue: 0 },
    route_vue: Fonction { adresse: 0xad0ef0, taille: 0x1b1, empreinte: 0x57f6_2579_6685_4386, prologue: 0 },
    amelioration_retiree: Fonction { adresse: 0x744820, taille: 0x194, empreinte: 0x61e2_f836_afb6_cccf, prologue: 17 },
    poser_route: Fonction { adresse: 0xad0c80, taille: 0x1ac, empreinte: 0x131f_985a_4495_1638, prologue: 17 },
    amelioration_vue: Fonction { adresse: 0x744b40, taille: 0x180, empreinte: 0xac02_8784_e764_cda5, prologue: 0 },
    ecrire_amelioration: 0xa89270,
    lire_amelioration: 0xa891a0,
    partie: 0x13dc0b0,
};
const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

static BASE: AtomicUsize = AtomicUsize::new(0);
static EN_SERVICE: AtomicU32 = AtomicU32::new(0);
static ECRIRE_ROUTE: AtomicUsize = AtomicUsize::new(0);
static AMELIORATION_RETIREE: AtomicUsize = AtomicUsize::new(0);
static POSER_ROUTE: AtomicUsize = AtomicUsize::new(0);
/// Tiles written "none" since the game was loaded: improvements, routes.
static EFFACEES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static EN_PASSE: AtomicBool = AtomicBool::new(false);
static DEFAITES: AtomicU32 = AtomicU32::new(0);
/// Of the manager in the first field.
static ATTENTE: Mutex<(usize, Attente)> = Mutex::new((0, Attente::new()));

type Ecrire = unsafe extern "C" fn(usize, i32, u32, i32) -> u64;
type Lire = unsafe extern "C" fn(usize, i32, u32) -> i32;

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

/// The map of the running game, 0 without one.
unsafe fn carte() -> usize {
    let partie: usize = rd(BASE.load(Ordering::Relaxed) + JEU.partie);
    if partie == 0 { 0 } else { rd(partie + PARTIE_CARTE) }
}

unsafe fn numero(carte: usize, case: usize) -> u32 {
    (rd::<i32>(carte + CARTE_LARGEUR) * rd::<i16>(case + CASE_Y) as i32 + rd::<i16>(case + CASE_X) as i32) as u32
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// The bits of sources.rs in service.
pub fn sources() -> u32 {
    EN_SERVICE.load(Ordering::Relaxed)
}

fn actif(bit: u32) -> bool {
    sources() & bit != 0 && pol::sources() & bit != 0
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
    if actif(sources::COUCHE_COMMUNE.1) {
        for n in &EFFACEES {
            n.store(0, Ordering::Relaxed);
        }
        comparer();
    }
}

/// The shared layer against the map, all tiles: logged only.
unsafe fn comparer() {
    let (base, carte) = (BASE.load(Ordering::Relaxed), carte());
    if carte == 0 {
        return;
    }
    let visibilite: usize = rd(carte + CARTE_VISIBILITE);
    let case: unsafe extern "C" fn(usize, u32) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(carte) + CARTE_CASE));
    let ameliorations: Lire = std::mem::transmute(base + JEU.lire_amelioration);
    let routes: Lire = std::mem::transmute(base + JEU.lire_route.adresse);
    let nombre: u32 = rd(carte + CARTE_NOMBRE);
    let mut autres = [0u32; 2];
    for i in 0..nombre {
        let c = case(carte, i);
        let n = numero(carte, c);
        autres[0] += (ameliorations(visibilite, sources::COMMUNE, n) != rd::<i16>(c + CASE_AMELIORATION) as i32) as u32;
        autres[1] += (routes(visibilite, sources::COMMUNE, n) != rd::<i8>(c + CASE_ROUTE) as i32) as u32;
    }
    log(&format!("loaded game: shared layer of {nombre} tiles, {} improvement(s) and {} route(s) other than on the map", autres[0], autres[1]));
}

/// `case` has lost its improvement (0) or route (1): "none" in the shared layer too.
unsafe fn effacer(quoi: usize, case: usize, ecrire: usize) {
    let carte = carte();
    if carte == 0 {
        return;
    }
    let ecrire: Ecrire = std::mem::transmute(ecrire);
    if ecrire(rd(carte + CARTE_VISIBILITE), sources::COMMUNE, numero(carte, case), sources::RIEN) & 0xff != 0 {
        let n = EFFACEES[quoi].fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_power_of_two() {
            log(&format!("shared layer: {} that disappeared written, {n} so far", ["improvement", "route"][quoi]));
        }
    }
}

unsafe extern "C" fn sur_amelioration_retiree(evenement: usize, case: usize, proprietaire: usize, avant: i32, pillee: usize) {
    let suite: unsafe extern "C" fn(usize, usize, usize, i32, usize) = std::mem::transmute(AMELIORATION_RETIREE.load(Ordering::Acquire));
    if sources::a_effacer(avant, rd::<i16>(case + CASE_AMELIORATION) as i32) && actif(sources::COUCHE_COMMUNE.1) {
        effacer(0, case, BASE.load(Ordering::Relaxed) + JEU.ecrire_amelioration);
    }
    suite(evenement, case, proprietaire, avant, pillee);
}

unsafe extern "C" fn sur_poser_route(gestionnaire: usize, case: usize, route: i32, x3: usize) -> usize {
    let suite: unsafe extern "C" fn(usize, usize, i32, usize) -> usize = std::mem::transmute(POSER_ROUTE.load(Ordering::Acquire));
    let avant = rd::<i8>(case + CASE_ROUTE) as i32;
    let r = suite(gestionnaire, case, route, x3);
    if sources::a_effacer(avant, rd::<i8>(case + CASE_ROUTE) as i32) && actif(sources::COUCHE_COMMUNE.1) {
        effacer(1, case, BASE.load(Ordering::Relaxed) + JEU.ecrire_route.adresse);
    }
    r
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
    let lire: Lire = std::mem::transmute(BASE.load(Ordering::Relaxed) + JEU.lire_route.adresse);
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
    let demandes = sources::demandes(cfg) & (sources::ROUTES.1 | sources::COUCHE_COMMUNE.1);
    if demandes == 0 {
        return Ok("routes_memorisees=off, couche_commune=off".into());
    }
    let j = &JEU;
    for f in [&j.ecrire_route, &j.lire_route, &j.route_vue, &j.amelioration_retiree, &j.poser_route, &j.amelioration_vue] {
        if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
            return Err(format!("GameCore inattendu ({:#x}), aucun détour", f.adresse));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    let detours: [(u32, &Fonction, usize, &AtomicUsize); 3] = [
        (sources::ROUTES.1, &j.ecrire_route, sur_ecrire_route as *const () as usize, &ECRIRE_ROUTE),
        (sources::COUCHE_COMMUNE.1, &j.amelioration_retiree, sur_amelioration_retiree as *const () as usize, &AMELIORATION_RETIREE),
        (sources::COUCHE_COMMUNE.1, &j.poser_route, sur_poser_route as *const () as usize, &POSER_ROUTE),
    ];
    let mut methode = "";
    for (bit, f, crochet, trampoline) in detours {
        if demandes & bit != 0 {
            methode = patch::hook_with_trampoline_publie(base + f.adresse, f.prologue, crochet, trampoline)?;
        }
    }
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
            for f in [&j.ecrire_route, &j.lire_route, &j.route_vue, &j.amelioration_retiree, &j.poser_route, &j.amelioration_vue] {
                let e = fnv(&t[f.adresse..f.adresse + f.taille]);
                if e != f.empreinte {
                    faux.push(format!("{:#x}: {e:#x}", f.adresse));
                }
            }
        }
        assert!(faux.is_empty(), "{faux:#?}");
        let mot = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        for (site, cible) in [(0xac8e70, ARM.ecrire_route.adresse), (0xac8e90, ARM.ecrire_route.adresse), (0xac8eb8, ARM.lire_route.adresse), (0xac9d14, ARM.route_vue.adresse), (0x737a28, ARM.amelioration_retiree.adresse), (0x737acc, ARM.amelioration_vue.adresse), (0x737f64, ARM.ecrire_amelioration), (0x737f8c, ARM.lire_amelioration), (0xac8c48, ARM.route_vue.adresse)] {
            assert_eq!(patch::cible_branche(site, mot(site)), Some(cible), "{site:#x}");
        }
        for (site, cible) in [(0xad0fdf, X86.ecrire_route.adresse), (0xad0fff, X86.ecrire_route.adresse), (0xad1027, X86.lire_route.adresse), (0xad1e94, X86.route_vue.adresse), (0x744766, X86.amelioration_retiree.adresse), (0x7447ff, X86.amelioration_vue.adresse), (0x744c16, X86.ecrire_amelioration), (0x744c3e, X86.lire_amelioration), (0xad0dce, X86.route_vue.adresse)] {
            assert_eq!(patch::cible_rel32_x86(site, &x86[site..site + 5]), Some(cible), "{site:#x}");
        }
        // The copied prologues: no address relative to the code.
        for m in [&ARM.ecrire_route, &ARM.amelioration_retiree, &ARM.poser_route].iter().flat_map(|f| (0..4).map(|k| mot(f.adresse + 4 * k))) {
            assert!(m & 0x1f00_0000 != 0x1000_0000 && m & 0x7c00_0000 != 0x1400_0000 && m & 0x7e00_0000 != 0x3400_0000, "{m:#x}");
        }
        let a = X86.ecrire_route.adresse;
        assert_eq!(x86[a..a + 15], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x50, 0x89, 0xcb, 0x41, 0x89, 0xd6]);
        for f in [&X86.amelioration_retiree, &X86.poser_route] {
            assert_eq!(x86[f.adresse..f.adresse + 16], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec]);
        }
        // Tile by index and the number of tiles, in the pass; the manager of the map; the width.
        for (a, m, quoi) in [(0xac9ce0, 0xb940_3008u32, "ldr w8, [x0, #0x30]"), (0xac9cf8, 0xf940_2d08, "ldr x8, [x8, #0x58]"), (0x82ec58, 0xf941_4400, "ldr x0, [x0, #0x288]"), (0x3bbe28, 0xf941_2900, "ldr x0, [x8, #0x250]"), (0xa8d674, 0xb940_280a, "ldr w10, [x0, #0x28]")] {
            assert_eq!(mot(a), m, "{quoi}");
        }
        assert_eq!(x86[0x80ab64..0x80ab6b], [0x48, 0x8b, 0x87, 0x88, 0x02, 0, 0]);
        assert_eq!(x86[0x3ae700..0x3ae707], [0x48, 0x8b, 0x80, 0x50, 0x02, 0, 0]);
        assert_eq!(0x3ae6fb + i32::from_le_bytes(x86[0x3ae6f7..0x3ae6fb].try_into().unwrap()) as usize, X86.partie);
    }
}
