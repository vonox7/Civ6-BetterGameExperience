//! Relectures de l'IA sous macOS : le pendant des corrections de relecture.rs (voir son en-tête) qui
//! portent sur le grand stratège, l'arbre des technologies, les opérations et la religion. Un delta
//! relit dans un objet en service une variable dont l'archive ne tient qu'une partie ; le reste, que la
//! lecture défait, vient de la mise en place de l'objet. Même réglage que relecture_mac.rs
//! (`relecture_fidele=off` coupe les corrections, pas les détours), mêmes lignes de journal, pas un
//! correctif POL. La règle est commune (relecture_ia_regle.rs) ; ici, les détours et les places.
//!
//! Relevé dans GameCore_XP2 de Civ6 Aspyr 1.4.6, les deux tranches (arm64 / x86_64). Chaque variable est
//! trouvée par son nom dans le constructeur de son objet, puis sa table : entrée `+0x10` = lecture
//! complète (variable, flux), `+0x18` = delta, qui y saute, `+0x20` = comparaison, qui lit dans une
//! valeur temporaire par le lecteur sans passer par `+0x10`. La lecture d'une variable ne fait que
//! `lecteur(flux, variable + 0x10)` : le détour la remplace en entier et appelle le lecteur lui-même.
//!
//! | variable | lecture de la variable | lecteur |
//! |---|---|---|
//! | `AI::GrandStrategic.m_settleCities` (`+0xe8`) | `0x71fe48` / `0x72b120` | `0x720d3c` / `0x72c160` |
//! | `AI::GrandStrategic.m_cityPlanner` (`+0x110`) | `0x722ac0` / `0x72dfd0` | `0x714b50` / `0x71eff0` |
//! | `AI::GrandStrategic.m_victoryManager` (`+0x280`) | `0x7256ec` / `0x730f20` | `0xc0f8f8` / `0xc29bb0` |
//! | `AI::Research.m_treeAnalysis` (`+0x1f8`) | `0xabd940` / `0xac5080` | `0xabe77c` / `0xac5fc0` |
//!
//! - **Régions de colonisation.** Le lecteur vide le vecteur et refait les régions sans leur
//!   `std::function` de note, que seule la fin du chargement leur donne (la même pour toutes : une
//!   table et le grand stratège). Région de 0x148 / 0x160 octets ; `std::function` de la libc++ en
//!   `+0x48` / `+0x50` : tampon de 0x18 / 0x20 octets, puis `__f_` (`+0x60` / `+0x70`), qui vaut 0,
//!   l'adresse du tampon ou celle d'un bloc. Le jeu la déplace en `0x721954` / `0x72cdc0` : `__f_` au
//!   tampon -> entrée `+0x18` de sa table (copie vers un tampon) ; détruite par `+0x20` dans un tampon,
//!   `+0x28` dans un bloc ; copiée hors d'un tampon par `+0x10`. Une copie est prise à une région en
//!   service avant la lecture et donnée après à celles qui n'en ont pas.
//! - **Planificateur des villes.** Son lecteur appelle la remise à neuf `0x714ce0` / `0x71f190`
//!   (planificateur, joueur), sautée si le joueur relu est le sien. Un planificateur remis à neuf reçoit
//!   les listes que l'IA a activées, par les deux ajouts qu'emploie l'activation (`0x718a04` /
//!   `0x7233a0`) : `0x3fcccc` / `0x3f3590` et, pour les cases, `0x715654` / `0x71faa0` (table du jeu,
//!   table du planificateur, liste, argument).
//! - **Gestionnaire de victoire.** De même, remise `0xc0fb5c` / `0xc29e10`. Une victoire que la relecture
//!   met en route ou arrête l'est par le jeu, `0xc10314` / `0xc2a660` et `0xc109f8` / `0xc2ada0`
//!   (gestionnaire, victoire, annonce).
//! - **Arbre des technologies.** Le lecteur libère les listes d'unités et de bâtiments de chaque entrée
//!   et refait les entrées sans elles ; le joueur, lui, est remis par la lecture. Les listes sont prises
//!   avant et rendues après.
//! - **Équipes d'une opération** (`AI::Operation.m_teams`, `+0x148`). Le DeltaDesyncCallback `0x8802c4` /
//!   `0x85fb50` trouve l'opération puis saute (`0x880308` / `0x85fb8e`, épilogue fait, l'opération en
//!   premier argument) à la remise à neuf des équipes `0x88030c` / `0x85fba0`. Ce seul saut est redirigé,
//!   par un relais, vers notre fonction : elle lie les équipes relues, comme la fin du chargement
//!   (`0x87e144` en arm64), ou appelle la remise.
//! - **Religion** (`AI::Religious.m_conversionInfo`). La tâche `0xaa4160` / `0xaa9b80` bâtit chaque entrée
//!   sur la pile. Pour une ville d'un autre joueur, quand l'IA n'a pas de religion, le compilateur du Mac
//!   n'écrit pas plus que celui de Windows l'octet `+0x20`, que l'archive tient. L'instruction qui met
//!   `+0x24` à zéro (`0xaa443c`, `str wzr`) met à zéro les huit octets depuis `+0x20` (`str xzr`), ce
//!   qu'écrit aussi un PC corrigé. En x86_64 les trois mises à zéro de la fiche (`0xaa9ef4`, 22 octets)
//!   sont refaites avec `xmm0`, libre : aucun appel ne le reçoit et celui qui précède le détruit.
//!
//! Écarts avec Windows : objets du Mac 8 octets plus loin (joueur, opération), tables de la base de la
//! partie ailleurs, et trois places de la région propres à chaque tranche. Une correction ne s'applique
//! qu'à un objet en service ; le chargement d'une partie passe par les mêmes lectures avec un objet neuf
//! et garde le comportement d'origine.
//!
//! Tout ou rien, et séparé de relecture_mac.rs : chaque fonction détournée, appelée ou lue est vérifiée
//! par sa taille et son empreinte avant la première écriture. La tâche de la religion est vérifiée sans son
//! début, que conversions_mac.rs détourne avant.

use super::journal::log;
use super::patch;
use super::relecture::{demande, dire};
use super::relecture_ia_regle::{self as regle, Disposition, PLANNER_AI, PLANNER_PLOTS_COUNT, VICTORY_AI, VICTORY_LIST_AT, VICTORY_LIST_COUNT};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const EST_X86: bool = cfg!(target_arch = "x86_64");

/// (adresse, taille, empreinte FNV-1a 64).
type Fonction = (usize, usize, u64);

struct Jeu {
    /// Lectures des quatre variables, remplacées, et leurs lecteurs.
    lectures: [Fonction; 4],
    lecteurs: [Fonction; 4],
    /// Remises à neuf du planificateur et du gestionnaire de victoire, et leur début recopié.
    remises: [Fonction; 2],
    prologue: usize,
    /// Ajout d'une liste à une table, et à la table des cases.
    ajout: Fonction,
    ajout_cases: Fonction,
    /// Mise en route et arrêt d'une victoire ; les victoires du jeu (vecteur {début, fin}).
    route: Fonction,
    arret: Fonction,
    victoires: Fonction,
    /// `Platform::FreeAligned`, par la case d'importation du GameCore.
    liberer: Fonction,
    /// Rappel des équipes, son saut final, et la remise où il saute.
    equipes: Fonction,
    equipes_saut: usize,
    equipes_remise: Fonction,
    /// Tâche de la religion, sans son début ; mises à zéro d'une entrée, avant et après.
    religion: Fonction,
    entree: usize,
    entree_avant: &'static [u8],
    entree_apres: &'static [u8],
    /// La partie (pointeur).
    partie: usize,
    /// Région : taille, tampon et `__f_` de sa `std::function`.
    region: usize,
    region_tampon: usize,
    region_f: usize,
    /// (table du planificateur, table de la base de la partie), celle des cases en dernier ; table de la
    /// base pour la liste du gestionnaire de victoire.
    tables: [(usize, usize); 4],
    table_victoire: usize,
}

const ARM: Jeu = Jeu {
    lectures: [
        (0x71fe48, 0x10, 0x703c_ce96_6a7a_daa9),
        (0x722ac0, 0x10, 0x6f66_dfa6_1738_69f5),
        (0x7256ec, 0x10, 0xb972_797c_cd7d_80f1),
        (0xabd940, 0x10, 0x0ca1_ac15_d482_8bab),
    ],
    lecteurs: [
        (0x720d3c, 0x2c0, 0xd30d_1c60_b463_eb53),
        (0x714b50, 0x190, 0xa305_610a_c2fa_0876),
        (0xc0f8f8, 0x264, 0xb332_4002_b35d_c3cf),
        (0xabe77c, 0x16c, 0x6d70_e932_8850_ab9d),
    ],
    // sub sp ; trois stp.
    remises: [(0x714ce0, 0x1a4, 0x7328_45cb_ab00_93a9), (0xc0fb5c, 0x218, 0xd087_2e86_3593_db02)],
    prologue: 16,
    ajout: (0x3fcccc, 0x1c4, 0x7007_cf26_a040_90c0),
    ajout_cases: (0x715654, 0x1cc, 0x47dc_8db1_f34c_d930),
    route: (0xc10314, 0x4e0, 0x8ff9_9545_ad42_3e40),
    arret: (0xc109f8, 0x4e8, 0x0c32_7a40_56d1_c9b1),
    victoires: (0x1e44a8, 0x1c, 0xb911_ba25_74dd_2514),
    liberer: (0xfc9e40, 0xc, 0xecb4_c129_9f76_b542),
    equipes: (0x8802c4, 0x48, 0x0436_431e_b734_6664),
    equipes_saut: 0x880308,
    equipes_remise: (0x88030c, 0x398, 0x63fd_06d5_f5f4_e282),
    religion: (0xaa4170, 0x99c, 0x7669_324e_13e6_ea37),
    entree: 0xaa443c,
    entree_avant: &[0xff, 0x57, 0x00, 0xb9], // str wzr, [sp, #0x54]
    entree_apres: &[0xff, 0x2b, 0x00, 0xf9], // str xzr, [sp, #0x50]
    partie: 0x1390218,
    region: 0x148,
    region_tampon: 0x48,
    region_f: 0x60,
    tables: [(0x28, 0xb90), (0x40, 0xc78), (0x58, 0x17f8), (0x10, 0x1130)],
    table_victoire: 0x1e50,
};

const X86: Jeu = Jeu {
    lectures: [
        (0x72b120, 0x20, 0xbce5_3fbf_fbc5_e81d),
        (0x72dfd0, 0x20, 0x2d0b_a163_72bb_2b4b),
        (0x730f20, 0x20, 0xd26d_6ca4_56e3_e05a),
        (0xac5080, 0x20, 0x85aa_c9b6_fccb_2444),
    ],
    lecteurs: [
        (0x72c160, 0x390, 0xf860_0175_8707_4e06),
        (0x71eff0, 0x1a0, 0x7df3_5f3c_71ae_7e23),
        (0xc29bb0, 0x260, 0xb12e_b9d8_7e1d_dd51),
        (0xac5fc0, 0x170, 0xed83_6911_7ccd_2e0e),
    ],
    // push rbp ; mov rbp, rsp ; push r15, r14, r13, r12, rbx ; sub rsp, imm8.
    remises: [(0x71f190, 0x1b0, 0x4f5c_2d95_b52e_e2e9), (0xc29e10, 0x200, 0x6e66_8b11_8f7b_7cc7)],
    prologue: 17,
    ajout: (0x3f3590, 0x1a0, 0x5e1a_1a74_1bb5_3b2e),
    ajout_cases: (0x71faa0, 0x1a0, 0xfbf2_18ef_18e1_8280),
    route: (0xc2a660, 0x520, 0x1504_2e06_fe6e_a351),
    arret: (0xc2ada0, 0x530, 0xd35e_f519_f797_39cb),
    victoires: (0x1ba3d0, 0x20, 0x6a0b_2ca3_dedc_a827),
    liberer: (0x101a3ff, 0x6, 0x0e91_9f43_fb67_520a),
    equipes: (0x85fb50, 0x50, 0x3090_8f50_008d_7c89),
    equipes_saut: 0x85fb8e,
    equipes_remise: (0x85fba0, 0x440, 0xa2fc_f666_646e_6cac),
    religion: (0xaa9b94, 0xb9c, 0xa2f2_4768_dff4_c081),
    entree: 0xaa9ef4,
    // mov qword [rbp-0x80], 0 ; mov dword [rbp-0x74], 0 ; mov dword [rbp-0x60], 0
    entree_avant: &[
        0x48, 0xc7, 0x45, 0x80, 0, 0, 0, 0, 0xc7, 0x45, 0x8c, 0, 0, 0, 0, 0xc7, 0x45, 0xa0, 0, 0, 0, 0,
    ],
    // xorps xmm0, xmm0 ; movups [rbp-0x80], xmm0 ; mov dword [rbp-0x60], 0 ; nop
    entree_apres: &[
        0x0f, 0x57, 0xc0, 0x0f, 0x11, 0x45, 0x80, 0xc7, 0x45, 0xa0, 0, 0, 0, 0, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0,
    ],
    partie: 0x13dc0b0,
    region: 0x160,
    region_tampon: 0x50,
    region_f: 0x70,
    tables: [(0x28, 0xed0), (0x40, 0x1020), (0x58, 0x2090), (0x10, 0x16f0)],
    table_victoire: 0x29c0,
};

const JEU: Jeu = if EST_X86 { X86 } else { ARM };

/// Places de la règle commune, les mêmes dans les deux tranches : celles de Windows plus 8.
const PLACES: Disposition = Disposition { ia_argument: 0x2d8, ia_listes: 0x490, op_joueur: 0x98, op_definitions: 0xf8, op_equipes: 0x158 };
/// Numéro d'un joueur ; base de la partie ; valeur d'une variable ; nombre d'éléments d'un vecteur.
const NUMERO: usize = 0xe0;
const PARTIE_BASE: usize = 0x258;
const VALEUR: usize = 0x10;
const NOMBRE: usize = regle::VEC_COUNT;
/// Table d'une fonction de la libc++ : copie dans un bloc, copie dans un tampon, destruction dans un
/// tampon, destruction d'un bloc.
const F_COPIER_BLOC: usize = 0x10;
const F_COPIER: usize = 0x18;
const F_DETRUIRE: usize = 0x20;
const F_DETRUIRE_BLOC: usize = 0x28;

// Rangs dans `lectures` et `lecteurs`, puis dans `remises`.
const REGIONS: usize = 0;
const PLANIFICATEUR: usize = 1;
const VICTOIRE: usize = 2;
const ARBRE: usize = 3;

static BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMPOLINES: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static ACTIF: AtomicBool = AtomicBool::new(false);

type Lecture = unsafe extern "C-unwind" fn(usize, usize) -> usize;
type Remise = unsafe extern "C-unwind" fn(usize, usize);
type Ajout = unsafe extern "C-unwind" fn(usize, usize, i32, i32);
type Poursuite = unsafe extern "C-unwind" fn(usize, usize, u32);

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

unsafe fn wr<T>(at: usize, v: T) {
    std::ptr::write_unaligned(at as *mut T, v)
}

fn dans(f: Fonction) -> usize {
    BASE.load(Ordering::Relaxed) + f.0
}

fn actif() -> bool {
    ACTIF.load(Ordering::Relaxed)
}

unsafe fn lecteur(i: usize) -> Lecture {
    std::mem::transmute(dans(JEU.lecteurs[i]))
}

/// La base de la partie ; 0 hors d'une partie.
unsafe fn base_partie() -> usize {
    let partie: usize = rd(BASE.load(Ordering::Relaxed) + JEU.partie);
    if partie != 0 {
        rd(partie + PARTIE_BASE)
    } else {
        0
    }
}

// ------------------------------------------------------------------ régions de colonisation

/// Une `std::function` de la libc++, hors du jeu : son tampon, puis `__f_`.
#[repr(align(16))]
struct Place([usize; 4], usize);

/// Copie la fonction `f`, dont le tampon est en `tampon`, vers le tampon `vers` ; rend le `__f_` de la
/// copie, comme le constructeur de copie de la libc++.
unsafe fn copier(f: usize, tampon: usize, vers: usize) -> usize {
    let table: usize = rd(f);
    if f == tampon {
        let copie: unsafe extern "C-unwind" fn(usize, usize) = std::mem::transmute(rd::<usize>(table + F_COPIER));
        copie(f, vers);
        vers
    } else {
        let copie: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(rd::<usize>(table + F_COPIER_BLOC));
        copie(f)
    }
}

unsafe fn detruire(f: usize, tampon: usize) {
    let table: usize = rd(f);
    let fin: unsafe extern "C-unwind" fn(usize) =
        std::mem::transmute(rd::<usize>(table + if f == tampon { F_DETRUIRE } else { F_DETRUIRE_BLOC }));
    fin(f)
}

/// Les régions d'un vecteur, dans leur ordre.
unsafe fn regions(vecteur: usize, j: &Jeu) -> Vec<usize> {
    let (debut, n): (usize, u32) = (rd(vecteur), rd(vecteur + NOMBRE));
    (0..if debut == 0 { 0 } else { n as usize }).map(|i| debut + i * j.region).collect()
}

/// Copie, dans `place`, la fonction de la première région qui en a une ; faux s'il n'y en a pas.
unsafe fn prendre_note(vecteur: usize, place: &mut Place, j: &Jeu) -> bool {
    let Some(r) = regions(vecteur, j).into_iter().find(|&r| rd::<usize>(r + j.region_f) != 0) else { return false };
    place.1 = copier(rd(r + j.region_f), r + j.region_tampon, place.0.as_mut_ptr() as usize);
    place.1 != 0
}

/// Donne la fonction de `place` à chaque région qui n'en a pas, puis la détruit ; nombre de régions.
unsafe fn donner_note(vecteur: usize, place: &Place, j: &Jeu) -> usize {
    let tampon = place.0.as_ptr() as usize;
    let mut n = 0;
    for r in regions(vecteur, j) {
        if rd::<usize>(r + j.region_f) == 0 {
            wr(r + j.region_f, copier(place.1, tampon, r + j.region_tampon));
            n += 1;
        }
    }
    detruire(place.1, tampon);
    n
}

unsafe extern "C-unwind" fn sur_regions(variable: usize, flux: usize) -> usize {
    let vecteur = variable + VALEUR;
    let mut place = Place([0; 4], 0);
    let prise = actif() && prendre_note(vecteur, &mut place, &JEU);
    let r = lecteur(REGIONS)(flux, vecteur);
    if prise {
        let n = donner_note(vecteur, &place, &JEU);
        dire(format!("re-read: {n} settle region(s) given their scoring function again"));
    }
    r
}

// ------------------------------------------------------------------ planificateur des villes

/// Ce que l'activation d'une liste remplit au planificateur : (table de la base, table du planificateur).
fn tables_du_planificateur(j: &Jeu, base: usize, planificateur: usize) -> [(usize, usize); 4] {
    j.tables.map(|(sienne, table)| (base + table, planificateur + sienne))
}

/// De même pour la seule liste du gestionnaire de victoire.
fn table_de_victoire(j: &Jeu, base: usize, gestionnaire: usize) -> (usize, usize) {
    (base + j.table_victoire, gestionnaire + VICTORY_LIST_AT)
}

/// Numéro du joueur que tient l'objet en `ia`.
unsafe fn numero(objet: usize, ia: usize) -> i32 {
    rd(rd::<usize>(objet + ia) + NUMERO)
}

unsafe extern "C-unwind" fn sur_planificateur(variable: usize, flux: usize) -> usize {
    let planificateur = variable + VALEUR;
    let ia = if actif() { regle::in_service(planificateur, PLANNER_AI, PLANNER_PLOTS_COUNT) } else { 0 };
    regle::keep_during_read(planificateur, ia);
    let r = lecteur(PLANIFICATEUR)(flux, planificateur);
    if regle::reset_skipped() {
        let joueur = numero(planificateur, PLANNER_AI);
        dire(format!("re-read: city planner of player {joueur} kept its tables (the archive holds only its player and two counters)"));
        return r;
    }
    let base = if actif() { base_partie() } else { 0 };
    if base != 0 {
        let (ajout, cases): (Ajout, Ajout) = (std::mem::transmute(dans(JEU.ajout)), std::mem::transmute(dans(JEU.ajout_cases)));
        let tables = tables_du_planificateur(&JEU, base, planificateur);
        let n = regle::add_lists(rd(planificateur + PLANNER_AI), &PLACES, &tables, |rang, table, sienne, liste, argument| {
            if rang + 1 < JEU.tables.len() {
                ajout(table, sienne, liste, argument)
            } else {
                cases(table, sienne, liste, argument)
            }
        });
        if n != 0 {
            let joueur = numero(planificateur, PLANNER_AI);
            dire(format!("re-read: city planner of player {joueur} given its {n} active AI list(s) again"));
        }
    }
    r
}

/// Remise à neuf : sautée pour l'objet en service que relit un delta, si le joueur relu est le sien.
unsafe extern "C-unwind" fn sur_remise_planificateur(objet: usize, ia: usize) {
    if !regle::skip_reset(objet, ia) {
        let remise: Remise = std::mem::transmute(TRAMPOLINES[0].load(Ordering::Acquire));
        remise(objet, ia)
    }
}

unsafe extern "C-unwind" fn sur_remise_victoire(objet: usize, ia: usize) {
    if !regle::skip_reset(objet, ia) {
        let remise: Remise = std::mem::transmute(TRAMPOLINES[1].load(Ordering::Acquire));
        remise(objet, ia)
    }
}

// ------------------------------------------------------------------ gestionnaire de victoire

unsafe extern "C-unwind" fn sur_victoire(variable: usize, flux: usize) -> usize {
    let gestionnaire = variable + VALEUR;
    // Un gestionnaire en service : son IA a déjà activé des listes (au chargement, il est neuf).
    let suivre = actif() && !regle::active_lists(rd(gestionnaire + VICTORY_AI), &PLACES).0.is_empty();
    let victoires = if suivre {
        let toutes: unsafe extern "C-unwind" fn() -> usize = std::mem::transmute(dans(JEU.victoires));
        regle::victories_of(toutes())
    } else {
        Vec::new()
    };
    let avant = regle::pursued(gestionnaire, victoires.len());
    let ia = if actif() { regle::in_service(gestionnaire, VICTORY_AI, VICTORY_LIST_COUNT) } else { 0 };
    regle::keep_during_read(gestionnaire, ia);
    let r = lecteur(VICTOIRE)(flux, gestionnaire);
    let gardee = regle::reset_skipped();
    if !victoires.is_empty() {
        let (route, arret): (Poursuite, Poursuite) = (std::mem::transmute(dans(JEU.route)), std::mem::transmute(dans(JEU.arret)));
        let (started, stopped) = regle::follow_victories(gestionnaire, &victoires, &avant, |victoire, en_route| {
            if en_route {
                route(gestionnaire, victoire, 0)
            } else {
                arret(gestionnaire, victoire, 0)
            }
        });
        if started + stopped != 0 {
            let joueur = numero(gestionnaire, VICTORY_AI);
            dire(format!(
                "re-read: victory manager of player {joueur}: {started} victory pursuit(s) started and {stopped} stopped \
                 as the read says, with their AI preferences"
            ));
        }
    }
    if gardee {
        let joueur = numero(gestionnaire, VICTORY_AI);
        dire(format!("re-read: victory manager of player {joueur} kept its list (no archive holds it)"));
        return r;
    }
    let base = if actif() { base_partie() } else { 0 };
    if base != 0 {
        let ajout: Ajout = std::mem::transmute(dans(JEU.ajout));
        let liste = table_de_victoire(&JEU, base, gestionnaire);
        let n = regle::add_lists(rd(gestionnaire + VICTORY_AI), &PLACES, &[liste], |_, table, sienne, liste, argument| {
            ajout(table, sienne, liste, argument)
        });
        if n != 0 {
            let joueur = numero(gestionnaire, VICTORY_AI);
            dire(format!("re-read: victory manager of player {joueur} given its {n} active AI list(s) again"));
        }
    }
    r
}

// ------------------------------------------------------------------ arbre des technologies, équipes

unsafe extern "C-unwind" fn sur_arbre(variable: usize, flux: usize) -> usize {
    let vecteur = variable + VALEUR;
    let prises = if actif() { regle::take_unlocks(vecteur) } else { Vec::new() };
    let r = lecteur(ARBRE)(flux, vecteur);
    if !prises.is_empty() {
        let liberer: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(dans(JEU.liberer));
        let (given, freed) = regle::give_unlocks(vecteur, prises, |liste| liberer(liste));
        dire(format!(
            "re-read: research tree: {given} tech(s) kept the units and buildings they unlock, {freed} list(s) without their tech freed"
        ));
    }
    r
}

/// Fin du DeltaDesyncCallback des équipes, une fois l'opération trouvée.
unsafe extern "C-unwind" fn sur_equipes(operation: usize) {
    if actif() && operation != 0 {
        if let Some(n) = regle::link_teams(operation, &PLACES) {
            dire(format!("re-read: operation teams kept: {n} team(s) linked to their definitions"));
            return;
        }
    }
    let remise: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(dans(JEU.equipes_remise));
    remise(operation)
}

// ------------------------------------------------------------------ pose

/// Les fonctions vérifiées avant la première écriture.
fn fonctions(j: &Jeu) -> Vec<Fonction> {
    let mut v = [&j.lectures[..], &j.lecteurs[..], &j.remises[..]].concat();
    v.extend([j.ajout, j.ajout_cases, j.route, j.arret, j.victoires, j.liberer, j.equipes, j.equipes_remise, j.religion]);
    v
}

/// Le saut qui finit le rappel des équipes, vers `cible`.
fn saut_equipes(site: usize, cible: usize) -> Option<Vec<u8>> {
    if EST_X86 {
        patch::rel32_x86(0xe9, site, cible).map(|s| s.to_vec())
    } else {
        patch::branche(site, cible).map(|s| s.to_vec())
    }
}

/// À appeler après `conversions::installer`, qui vérifie la tâche de la religion entière.
pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    let j = &JEU;
    let lu = |a: usize, n: usize| std::slice::from_raw_parts((base + a) as *const u8, n);
    for (a, n, e) in fonctions(j) {
        if fnv(lu(a, n)) != e {
            return Err(format!("GameCore inattendu ({a:#x}), aucun détour"));
        }
    }
    if lu(j.entree, j.entree_avant.len()) != j.entree_avant {
        return Err("entrée de la religion inattendue, aucun détour".into());
    }
    let site = base + j.equipes_saut;
    if saut_equipes(site, base + j.equipes_remise.0).as_deref() != Some(lu(j.equipes_saut, if EST_X86 { 5 } else { 4 })) {
        return Err("saut des équipes inattendu, aucun détour".into());
    }
    let portee = if EST_X86 { 1usize << 30 } else { 120 << 20 };
    let relais = patch::executable_near(&patch::jump(sur_equipes as *const () as usize), site, portee)?;
    let saut = saut_equipes(site, relais).ok_or("relais hors de portée, aucun détour")?;
    BASE.store(base, Ordering::Relaxed);
    // Tant qu'ACTIF est faux, chaque détour rend le jeu d'origine : une pose interrompue ne corrige rien.
    let interrompue = |a: usize, e: String| format!("détour de {a:#x} : {e} ; relecture d'origine");
    let remises = [sur_remise_planificateur as *const () as usize, sur_remise_victoire as *const () as usize];
    for (i, ((a, _, _), crochet)) in j.remises.into_iter().zip(remises).enumerate() {
        patch::hook_with_trampoline_publie(base + a, j.prologue, crochet, &TRAMPOLINES[i]).map_err(|e| interrompue(a, e))?;
    }
    let crochets = [
        sur_regions as *const () as usize,
        sur_planificateur as *const () as usize,
        sur_victoire as *const () as usize,
        sur_arbre as *const () as usize,
    ];
    for ((a, _, _), crochet) in j.lectures.into_iter().zip(crochets) {
        patch::write_code(base + a, &patch::jump(crochet)).map_err(|e| interrompue(a, e))?;
    }
    let methode = patch::write_code(site, &saut).map_err(|e| interrompue(j.equipes_saut, e))?;
    let poses = remises.len() + crochets.len() + 1;
    if !demande(cfg) {
        log(&format!("re-read: {poses} hooks installed, relecture_fidele=off"));
        return Ok(format!("posé ({methode}), relecture_fidele=off"));
    }
    patch::write_code(base + j.entree, j.entree_apres).map_err(|e| interrompue(j.entree, e))?;
    ACTIF.store(true, Ordering::Relaxed);
    log(&format!("re-read: {poses} hooks installed, religious AI conversion flag cleared"));
    Ok(format!("posé ({methode})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gamecore() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        std::fs::read(p).ok()
    }

    fn tranche(b: &[u8], cpu: u32) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| &b[be(16 + 20 * i)..be(16 + 20 * i) + be(20 + 20 * i)])).unwrap()
    }

    /// Mots arm64 relus : (adresse, mot, ce qu'il montre).
    const MOTS: &[(usize, u32, &str)] = &[
        (0x71fe48, 0xaa01_03e8, "mov x8, x1 : le flux"),
        (0x71fe4c, 0x9100_4001, "add x1, x0, #0x10 : la valeur"),
        (0x71fe50, 0xaa08_03e0, "mov x0, x8"),
        (0x714bf0, 0xaa00_03e1, "mov x1, x0 : le joueur, second argument de la remise"),
        (0x714bfc, 0xaa14_03e0, "mov x0, x20 : le planificateur"),
        (0xc0f99c, 0xf900_1681, "str x1, [x20, #0x28] : le joueur du gestionnaire"),
        (0xc11364, 0x9102_a001, "add x1, x0, #0xa8 : sa liste"),
        (0xc1136c, 0xb942_d923, "ldr w3, [x9, #0x2d8] : l'argument d'un ajout"),
        (0x9bf460, 0xb944_a008, "ldr w8, [x0, #0x4a0] : nombre de listes activées"),
        (0x9bf474, 0xf942_4a76, "ldr x22, [x19, #0x490] : listes activées"),
        (0x1e44b4, 0x5284_ec08, "mov w8, #0x2760 : les victoires"),
        (0x880300, 0xa941_7bfd, "ldp x29, x30, [sp, #0x10] : épilogue du rappel"),
        (0x880304, 0xa8c2_4ff4, "ldp x20, x19, [sp], #0x20"),
        (0xaa4788, 0x3901_43e9, "strb w9, [sp, #0x50] : l'octet, écrit dans l'autre branche seulement"),
    ];

    /// Octets x86_64 relus.
    const OCTETS: &[(usize, &[u8], &str)] = &[
        (0x72b124, &[0x48, 0x89, 0xf0, 0x48, 0x8d, 0x77, 0x10, 0x48, 0x89, 0xc7, 0x5d], "lecteur(flux, variable + 0x10)"),
        (0x71f092, &[0x49, 0x89, 0x06, 0x4c, 0x89, 0xf7, 0x48, 0x89, 0xc6], "le joueur, puis remise(planificateur, joueur)"),
        (0xc29c43, &[0x49, 0x89, 0x76, 0x28, 0x4c, 0x89, 0xf7], "le joueur en +0x28, remise(gestionnaire, joueur)"),
        (0x9e0b8c, &[0x48, 0x8b, 0x87, 0x90, 0x04, 0, 0], "mov rax, [rdi+0x490] : listes activées"),
        (0x1ba3d9, &[0x48, 0x05, 0x60, 0x27, 0, 0], "add rax, 0x2760 : les victoires"),
        (0x85fb87, &[0x48, 0x89, 0xc7, 0x5b, 0x41, 0x5e, 0x5d], "l'opération, puis l'épilogue du rappel"),
        (0x72c289, &[0x48, 0xc7, 0x44, 0x08, 0x70, 0, 0, 0, 0], "région neuve : __f_ (+0x70) nul"),
        (0xaaa30e, &[0x0f, 0x94, 0x45, 0x88], "sete [rbp-0x78] : l'octet, écrit dans l'autre branche seulement"),
    ];

    /// Les fonctions, les sites et les champs lus, dans les deux tranches du GameCore installé.
    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(b) = gamecore() else { return };
        for (cpu, j) in [(0x0100_000cu32, &ARM), (0x0100_0007, &X86)] {
            let t = tranche(&b, cpu);
            for (a, n, e) in fonctions(j) {
                assert_eq!(fnv(&t[a..a + n]), e, "{cpu:#x} {a:#x}");
            }
            assert_eq!(&t[j.entree..j.entree + j.entree_avant.len()], j.entree_avant, "{cpu:#x}");
            assert!((j.religion.0..j.religion.0 + j.religion.1).contains(&j.entree));
            let x86 = cpu == 0x0100_0007;
            // Chaque lecture saute au lecteur, le rappel des équipes à leur remise.
            for (f, l) in j.lectures.iter().zip(&j.lecteurs).chain([(&(j.equipes_saut, 0, 0), &j.equipes_remise)]) {
                let saut = f.0 + if f.1 == 0 { 0 } else if x86 { 0xf } else { 0xc };
                let vers = if x86 {
                    patch::cible_rel32_x86(saut, &t[saut..saut + 5])
                } else {
                    patch::cible_branche(saut, u32::from_le_bytes(t[saut..saut + 4].try_into().unwrap()))
                };
                assert_eq!(vers, Some(l.0), "{cpu:#x} {:#x}", f.0);
            }
            if x86 {
                for (a, o, quoi) in OCTETS {
                    assert_eq!(&t[*a..a + o.len()], *o, "{a:#x} : {quoi}");
                }
                for (a, _, _) in j.remises {
                    // push rbp ; mov rbp, rsp ; push r15, r14, r13, r12, rbx ; sub rsp, imm8.
                    let debut = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec];
                    assert_eq!(&t[a..a + 16], &debut, "{a:#x}");
                }
            } else {
                let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
                for (a, m, quoi) in MOTS {
                    assert_eq!(mot(*a), *m, "{a:#x} : {quoi}");
                }
                for (a, _, _) in j.remises {
                    assert_eq!(mot(a) & 0xffc0_03ff, 0xd100_03ff, "{a:#x}: sub sp, sp, #imm");
                    for k in 1..4 {
                        assert_eq!(mot(a + 4 * k) & 0xffc0_0000, 0xa900_0000, "{a:#x}+{k}: stp");
                    }
                }
            }
        }
    }

    /// Nombre que tient une instruction arm64 : `mov w`, `add`, `ldr` ou `str` à une place fixe.
    fn immediat(m: u32) -> Option<usize> {
        let place = (m >> 10 & 0xfff) as usize;
        match m {
            _ if m & 0xffe0_0000 == 0x5280_0000 => Some((m >> 5 & 0xffff) as usize),
            _ if m & 0xffc0_0000 == 0x9100_0000 => Some(place),
            _ if m & 0xff80_0000 == 0xf900_0000 => Some(place * 8),
            _ if m & 0xff80_0000 == 0xb900_0000 => Some(place * 4),
            _ => None,
        }
    }

    /// Chaque place du tableau est celle qu'emploie le jeu : (ce qu'elle est, instruction arm64, nombre
    /// x86_64 et sa largeur en octets, valeur).
    type Lue = (&'static str, usize, (usize, usize), usize);
    fn places(j: &Jeu) -> Vec<Lue> {
        // L'activation des listes (0x718a04 / 0x7233a0) part du grand stratège, dont le planificateur est en +0x120.
        let sienne = |i: usize| 0x120 + j.tables[i].0;
        vec![
            ("base de la partie", 0x718c60, (0x723601, 4), PARTIE_BASE),
            ("table 0 de la base", 0x718c64, (0x723608, 4), j.tables[0].1),
            ("table 1 de la base", 0x718c68, (0x72360f, 4), j.tables[1].1),
            ("table 2 de la base", 0x718c6c, (0x723616, 4), j.tables[2].1),
            ("table des cases de la base", 0x718c74, (0x72361d, 4), j.tables[3].1),
            ("table 0 du planificateur", 0x718c7c, (0x723624, 4), sienne(0)),
            ("table 1 du planificateur", 0x718c90, (0x72363f, 4), sienne(1)),
            ("table 2 du planificateur", 0x718ca8, (0x72365d, 4), sienne(2)),
            ("cases du planificateur", 0x718cc0, (0x723682, 4), sienne(3)),
            ("argument d'un ajout", 0x718c84, (0x723631, 4), PLACES.ia_argument),
            ("listes activées", 0x9bf474, (0x9e0b8f, 4), PLACES.ia_listes),
            ("table de la victoire", 0xc1135c, (0xc2b791, 4), j.table_victoire),
            ("liste du gestionnaire de victoire", 0xc11364, (0xc2b7a3, 4), VICTORY_LIST_AT),
            ("joueur d'une opération", 0x880538, (0x85fe40, 4), PLACES.op_joueur),
            ("définitions d'une opération", 0x88053c, (0x85fe55, 4), PLACES.op_definitions),
            ("équipes d'une opération", 0x880530, (0x85fe47, 4), PLACES.op_equipes),
            ("numéro d'un joueur", 0x722b74, (0x72e090, 4), NUMERO),
            ("taille d'une région", 0x71479c, (0x71ebaa, 4), j.region),
            ("tampon de sa note", 0x7147a4, (0x71ebb1, 1), j.region_tampon),
            ("sa note", 0x721a0c, (0x72c28d, 1), j.region_f),
        ]
    }

    #[test]
    fn places_lues_dans_le_jeu() {
        let Some(b) = gamecore() else { return };
        let (arm, x86) = (tranche(&b, 0x0100_000c), tranche(&b, 0x0100_0007));
        for (quoi, a, _, valeur) in places(&ARM) {
            assert_eq!(immediat(u32::from_le_bytes(arm[a..a + 4].try_into().unwrap())), Some(valeur), "arm64 {a:#x} : {quoi}");
        }
        for (quoi, _, (a, n), valeur) in places(&X86) {
            assert_eq!(x86[a..a + n], valeur.to_le_bytes()[..n], "x86_64 {a:#x} : {quoi}");
        }
    }

    /// Un planificateur et un gestionnaire de victoire relus reçoivent les listes activées de leur IA, dans
    /// leur ordre, aux tables de chaque GameCore ; rien sans joueur ni pour une IA neuve (chargement).
    #[test]
    fn listes_activees_aux_places_du_jeu() {
        const BASE: usize = 0x1000_0000;
        let attendues = [
            (&ARM, [(0xb90, 0x28), (0xc78, 0x40), (0x17f8, 0x58), (0x1130, 0x10)], 0x1e50),
            (&X86, [(0xed0, 0x28), (0x1020, 0x40), (0x2090, 0x58), (0x16f0, 0x10)], 0x29c0),
        ];
        let mut ia = vec![0u8; 0x500];
        let ia = ia.as_mut_ptr() as usize;
        for (j, tables, victoire) in attendues {
            let ajouts = |ia: usize, tables: &[(usize, usize)]| {
                let vus = std::cell::RefCell::new(Vec::new());
                let n = unsafe { regle::add_lists(ia, &PLACES, tables, |rang, table, sienne, liste, argument| vus.borrow_mut().push((rang, table, sienne, liste, argument))) };
                (n, vus.into_inner())
            };
            let du_planificateur = tables_du_planificateur(j, BASE, 0x5000);
            assert_eq!(ajouts(0, &du_planificateur), (0, vec![]), "sans joueur");
            unsafe {
                wr(ia + 0x2d8, 9i32);
                wr(ia + 0x490, [0usize; 3]);
                assert_eq!(ajouts(ia, &du_planificateur), (0, vec![]), "IA neuve");
                let vides = [-1i32; 3];
                wr(ia + 0x490, [vides.as_ptr() as usize, 3, 3]);
                assert_eq!(ajouts(ia, &du_planificateur), (0, vec![]), "places libres");
                let actives = [12i32, -1, 3];
                wr(ia + 0x490, [actives.as_ptr() as usize, 3, 3]);
                let toutes = [12, 3].iter().flat_map(|&l| tables.iter().enumerate().map(move |(rang, &(t, s))| (rang, BASE + t, 0x5000 + s, l, 9))).collect();
                assert_eq!(ajouts(ia, &du_planificateur), (2, toutes));
                let toutes = [12, 3].map(|l| (0, BASE + victoire, 0x7000 + 0xa8, l, 9)).to_vec();
                assert_eq!(ajouts(ia, &[table_de_victoire(j, BASE, 0x7000)]), (2, toutes));
            }
        }
    }

    /// Les équipes d'une opération, aux places du Mac.
    #[test]
    fn equipes_aux_places_du_jeu() {
        unsafe { regle::tests::teams_are_linked(&PLACES, [0x98, 0xf8, 0x158]) }
    }

    /// Les fonctions appelées par leur adresse sont des débuts de fonction dans les deux tranches, au même
    /// nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles() {
        let mut paires = vec![
            ("ajout", ARM.ajout.0, X86.ajout.0),
            ("ajout de cases", ARM.ajout_cases.0, X86.ajout_cases.0),
            ("mise en route", ARM.route.0, X86.route.0),
            ("arrêt", ARM.arret.0, X86.arret.0),
            ("victoires", ARM.victoires.0, X86.victoires.0),
            ("remise des équipes", ARM.equipes_remise.0, X86.equipes_remise.0),
        ];
        paires.extend(ARM.lecteurs.iter().zip(&X86.lecteurs).map(|(a, x)| ("lecteur", a.0, x.0)));
        super::super::cibles::verifier("GameCore_XP2.dll", &paires);
    }

    /// Une fiche de la religion corrigée : mêmes places à zéro qu'avant, plus `+0x20`, et rien d'autre.
    #[test]
    fn entree_de_la_religion() {
        for j in [&ARM, &X86] {
            assert_eq!(j.entree_avant.len(), j.entree_apres.len());
        }
        let mot = |o: &[u8]| u32::from_le_bytes(o.try_into().unwrap());
        // str wzr, [sp, #0x54] -> str xzr, [sp, #0x50] : la fiche est en sp + 0x30.
        assert_eq!(mot(ARM.entree_avant), 0xb900_0000 | (0x54 / 4) << 10 | 31 << 5 | 31);
        assert_eq!(mot(ARM.entree_apres), 0xf900_0000 | (0x50 / 8) << 10 | 31 << 5 | 31);
    }

    thread_local! {
        static APPELS: std::cell::RefCell<Vec<(&'static str, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    unsafe extern "C-unwind" fn bloc(f: usize) -> usize {
        APPELS.with_borrow_mut(|a| a.push(("bloc", f)));
        f + 1
    }
    unsafe extern "C-unwind" fn tampon(f: usize, vers: usize) {
        wr(vers, rd::<[usize; 2]>(f));
    }
    unsafe extern "C-unwind" fn fin(f: usize) {
        APPELS.with_borrow_mut(|a| a.push(("fin", f)));
    }
    unsafe extern "C-unwind" fn fin_bloc(f: usize) {
        APPELS.with_borrow_mut(|a| a.push(("fin du bloc", f)));
    }

    /// Les régions relues reçoivent la fonction de celles qu'elles remplacent, dans leur tampon ou dans
    /// un bloc comme l'originale.
    #[test]
    fn regions_et_leur_note() {
        let mut table = [0usize; 8];
        table[F_COPIER_BLOC / 8] = bloc as *const () as usize;
        table[F_COPIER / 8] = tampon as *const () as usize;
        table[F_DETRUIRE / 8] = fin as *const () as usize;
        table[F_DETRUIRE_BLOC / 8] = fin_bloc as *const () as usize;
        let table = table.as_ptr() as usize;
        for j in [&ARM, &X86] {
            APPELS.with_borrow_mut(|a| a.clear());
            let mut octets = vec![0u8; 3 * j.region];
            let debut = octets.as_mut_ptr() as usize;
            let vecteur = [debut, 0, 3];
            let v = vecteur.as_ptr() as usize;
            let mut place = Place([0; 4], 0);
            let sienne = place.0.as_ptr() as usize;
            unsafe {
                assert!(!prendre_note(v, &mut place, j), "régions sans fonction");
                assert!(!prendre_note([0usize, 0, 3].as_ptr() as usize, &mut place, j), "vecteur vide");
                let r = debut + j.region;
                wr(r + j.region_tampon, [table, 0xabcd]);
                wr(r + j.region_f, r + j.region_tampon);
                assert!(prendre_note(v, &mut place, j));
                assert_eq!((place.1, place.0[1]), (sienne, 0xabcd));
                octets.fill(0);
                assert_eq!(donner_note(v, &place, j), 3);
                for r in regions(v, j) {
                    assert_eq!(rd::<usize>(r + j.region_f), r + j.region_tampon);
                    assert_eq!(rd::<[usize; 2]>(r + j.region_tampon), [table, 0xabcd]);
                }
                APPELS.with_borrow(|a| assert_eq!(*a, [("fin", sienne)]));
                // Dans un bloc : copiée par la table, le tampon n'est pas touché.
                let externe = [table, 1];
                let f = externe.as_ptr() as usize;
                assert_eq!(copier(f, 0x10, 0x20), f + 1);
                detruire(f, 0x10);
                APPELS.with_borrow(|a| assert_eq!(a[1..], [("bloc", f), ("fin du bloc", f)]));
            }
        }
    }
}
