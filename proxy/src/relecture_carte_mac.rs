//! La carte et les joueurs relus sur place redeviennent ce que l'hôte a écrit, sous macOS : la suite de
//! relecture_mac.rs, pendant de cinq corrections de relecture.rs (voir son en-tête pour chaque défaut).
//! Même réglage (`relecture_fidele`), mêmes lignes de journal, même règle (relecture_carte_regle.rs) ;
//! le client seulement, pas un correctif POL. Posé à part des trois corrections de relecture_mac.rs : un
//! échec ici les laisse en place, et laisse ces cinq lectures au jeu d'origine.
//!
//! Relevé dans GameCore_XP2 de Civ6 Aspyr 1.4.6, les deux tranches (arm64 / x86_64). Chaque variable
//! est trouvée par son nom dans le constructeur de son objet, puis sa table : entrée `+0x10`, la lecture
//! complète (`FAutoArchive::load`), qui saute à lecture(flux, variable + 0x10) ; entrée `+0x18`, le
//! delta, qui saute à l'entrée `+0x10`. Détourner la première couvre donc les deux.
//!
//! | Variable | table | `+0x10` | lecture |
//! |---|---|---|---|
//! | `Map.m_aPlots` | `0x12e5210` / `0x1332bf8` | `0x83204c` / `0x80e440` | `0x82c43c` / `0x808070` |
//! | `Map.m_kUnits` | `0x12e52c8` / `0x1332cb0` | `0x833288` / `0x80f750` | `0x836908` / `0x812e80` |
//! | `m_vkMomentList` | `0x12cb8c8` / `0x1319908` | `0x603070` / `0x601360` | `0x604008` / `0x602420` |
//! | `m_pbPlayerRevealed` | `0x12f4c78` / `0x13425d8` | `0xa80b48` / `0xa84dc0` | `0x43e38` / `0x47910` |
//! | booléens d'un joueur | `0x12f0f40` / `0x133e8a0` | `0x9d1250` / `0x9c8520` | (la même) |
//!
//! - **Cases** : la lecture d'une case (`0xa8ccd8` / `0xa91c70`) met son numéro de fiche (`+0x4e`) à zéro
//!   sans la rendre, puis en prend une neuve ; elle ne lit ses propriétés (`+0x20`, nombre en `+0x50`)
//!   que si l'hôte en a écrit. Table d'une case (`0x12f5148` / `0x1342aa8`) : fiche `+0x38`, la rendre
//!   `+0x88` (Windows `+0x30`, `+0x80`). Vider des propriétés : `TypedVariantMap::Clear`, entrée
//!   `+0x168` de la table de l'exe. Masque d'une fiche : `0x82450c` / `0x8004b0` (`18004c850`).
//! - **Unités** : couches en `+0x70`, comme sous Windows ; vider une couche `0x836fd4` / `0x813510`
//!   (`180056570`), puis `operator delete`. L'agrandissement du vecteur est en ligne dans l'ajout du jeu
//!   (arm64) : il est refait ici de la même façon (double ou juste assez, `Platform::MallocAligned`).
//! - **Moments** : ères de la partie `0x5a25bc` / `0x59ec10`, ère en cours `+0xc0`, score d'ère
//!   `0x5a8180` / `0x5a5170`, celle qu'appelle l'enregistrement d'un moment (`0x602304` / `0x6004e0`).
//! - **Cases découvertes** : la table n'est que celle de cette variable (sous Windows, la lecture sert
//!   aussi à d'autres). Le joueur est celui dont la visibilité tient la variable en `+0x130`, cherché
//!   parmi les 64, et non lu dans la clé de l'archive ; la visibilité commune (`+0x48` de la table des
//!   visibilités), que le jeu donne à un joueur qui n'en a pas, est écartée. Noms : la découverte d'une
//!   case (`0xaf105c` / `0xafadb0`) dit quelles fonctions appeler et dans quel ordre. Générateur
//!   synchronisé : graine et nombre de tirages en `+0x100` de la partie. Jugement d'une case par l'IA
//!   d'une ville : `0x339f48` / `0x325690` (`1803e2aa0`), même entrée que sous Windows. Seul son début
//!   est vérifié : analyse_villes_mac.rs écrit plus loin dans cette fonction (`0x33a14c` / `0x32630e`). En
//!   x86_64, il en vérifie l'empreinte entière : ce module se pose après lui (macos.rs).
//! - **Joueur qui revit** : `m_bIsAlive` en `+0x250` du joueur, `m_bWasEverAlive` en `+0x268`, le jeu
//!   ranime par `0x9bcfe8` / `0x9b3e30` (`1802fa9a0`). L'entrée du delta est ici une fonction à part :
//!   elle seule est détournée, sans regarder l'adresse de retour. Un chargement n'y passe pas : la
//!   ligne « alive from a full read » de Windows n'existe pas.
//!
//! Les fonctions importées (`operator delete`, `FreeAligned`, `MallocAligned`, `String::IsEmpty`) sont
//! appelées par les talons du GameCore, donc celles que le jeu appelle : la ligne « IsEmpty not found »
//! n'existe pas non plus.
//!
//! Tout est vérifié (empreinte de chaque fonction, entrées des tables) avant d'écrire. Écrit dans le
//! code du jeu : les quatre entrées `+0x10` et l'entrée du delta des booléens deviennent un saut vers
//! une page proche, qui saute au détour ; le début du jugement d'une case, avec un trampoline.

use super::patch;
use super::relecture::{demande, dire};
use super::relecture_carte_regle::{
    bytes_of, clear_properties, forget_plot, give_layers, give_names, is_revealed_of, keep_records, moment_scores, properties_left_empty,
    records_before, revealed_changes, revealed_in, take_layers, DispositionCarte, BYTES_COUNT, ENTRY_PLAYER, ENTRY_SEEN, ENTRY_X, ENTRY_Y,
    LAYER_PAIR, PLAYERS, VAR_VALUE,
};
use std::ffi::c_char;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

const EST_X86: bool = cfg!(target_arch = "x86_64");

/// (adresse, taille vérifiée, empreinte FNV-1a 64).
type Fonction = (usize, usize, u64);

/// Une classe de variable d'AutoArchive : sa table, ses deux entrées, et la lecture où saute la première.
struct Variable {
    table: usize,
    complete: Fonction,
    delta: Fonction,
    lecture: Fonction,
}

struct Jeu {
    cases: Variable,
    unites: Variable,
    moments: Variable,
    decouvertes: Variable,
    booleens: Variable,
    /// Table d'une case : (table, entrée de la fiche, entrée qui la rend) ; de la carte : la case d'un
    /// indice.
    case_table: usize,
    case_fiche: Fonction,
    case_rendre: Fonction,
    carte_table: usize,
    carte_case: Fonction,
    /// Masque de la fiche d'une case : (inutilisé, case).
    masque: Fonction,
    vider_couche: Fonction,
    /// Une partie existe ; ses ères ; score d'ère (ères, joueur, montant, 0).
    eres_la: Fonction,
    eres: Fonction,
    score_ere: Fonction,
    joueur: Fonction,
    carte: Fonction,
    /// Visibilité d'un joueur : (table des visibilités, numéro).
    visibilite: Fonction,
    majeur: Fonction,
    civilisation: Fonction,
    fleuves: Fonction,
    nommer_fleuves: Fonction,
    lieux: Fonction,
    lieu_en: Fonction,
    noms: Fonction,
    nommer_lieu: Fonction,
    /// Jugement d'une case par l'IA d'une ville, et les octets de son prologue recopiés.
    jugement: Fonction,
    jugement_prologue: usize,
    ranimer: Fonction,
    // Talons des fonctions importées.
    effacer: Fonction,
    liberer: Fonction,
    allouer: Fonction,
    texte_vide: Fonction,
    /// Pointeur vers la partie.
    partie: usize,
}

const DELTA_ARM: u64 = 0x06ef_d33d_0d52_7da9; // ldr x8, [x0] ; ldr x2, [x8, #0x10] ; br x2
const DELTA_X86: u64 = 0xfbf3_9399_c1d6_5845; // push rbp ; mov rbp, rsp ; mov rax, [rdi] ; mov rax, [rax+0x10] ; pop rbp ; jmp rax

const ARM: Jeu = Jeu {
    cases: Variable {
        table: 0x12e5210,
        complete: (0x83204c, 0x10, 0x3846_4cc3_3a1a_411d),
        delta: (0x83205c, 0xc, DELTA_ARM),
        lecture: (0x82c43c, 0x190, 0xf3b0_c4ac_6afa_426b),
    },
    unites: Variable {
        table: 0x12e52c8,
        complete: (0x833288, 0x10, 0x8a4b_ab98_b3bc_8480),
        delta: (0x833298, 0xc, DELTA_ARM),
        lecture: (0x836908, 0x230, 0x1afc_7987_b201_ecae),
    },
    moments: Variable {
        table: 0x12cb8c8,
        complete: (0x603070, 0x10, 0xda69_bb7c_45b9_7110),
        delta: (0x603080, 0xc, DELTA_ARM),
        lecture: (0x604008, 0x120, 0x698e_7552_4681_5468),
    },
    decouvertes: Variable {
        table: 0x12f4c78,
        complete: (0xa80b48, 0x10, 0x5683_76af_700a_94b9),
        delta: (0xa80b58, 0xc, DELTA_ARM),
        lecture: (0x43e38, 0x228, 0xc22a_a954_0428_3902),
    },
    booleens: Variable {
        table: 0x12f0f40,
        complete: (0x9d1250, 0x68, 0x324a_a32c_4f6e_abb4),
        delta: (0x9d12b8, 0xc, DELTA_ARM),
        lecture: (0x9d1250, 0x68, 0x324a_a32c_4f6e_abb4),
    },
    case_table: 0x12f5148,
    case_fiche: (0xa90280, 0x8, 0x99d6_da2d_af17_f872),
    case_rendre: (0xa902c8, 0x28, 0xa75d_37f7_e145_eebc),
    carte_table: 0x12e4ea0,
    carte_case: (0x82fa84, 0x2c, 0xb092_309d_7c42_b167),
    masque: (0x82450c, 0xb0, 0x3542_cb42_76b7_ba38),
    vider_couche: (0x836fd4, 0x108, 0x6c9d_9957_3598_b9b9),
    eres_la: (0x42aeb8, 0x18, 0xae3f_0623_e315_e64b),
    eres: (0x5a25bc, 0x54, 0xdfe5_7fe2_721e_e8a2),
    score_ere: (0x5a8180, 0x94c, 0x33f1_127b_2ab4_b3bb),
    joueur: (0x3bbebc, 0x10, 0x2cda_f679_0ec0_9673),
    carte: (0x3bbe1c, 0x1c, 0xee0d_f415_5c57_fe05),
    visibilite: (0xa84b0c, 0x50, 0x106a_f20c_12e6_507d),
    majeur: (0x9bee9c, 0x3c, 0xfcd0_a204_4460_2263),
    civilisation: (0x9bcfc0, 0x28, 0xef6a_da7e_726a_9823),
    fleuves: (0xfa37a0, 0x54, 0x96c3_cd4a_cb50_07cf),
    nommer_fleuves: (0xfa528c, 0xe8, 0xba6b_c21a_6796_e593),
    lieux: (0xb42c14, 0x54, 0x1995_69ab_4bce_2e1b),
    lieu_en: (0xb44030, 0x94, 0x9fc2_1f78_4723_1bfc),
    noms: (0xfabe38, 0x54, 0x9fd5_0334_c3f4_0977),
    nommer_lieu: (0xfb000c, 0x76c, 0x6b79_c49e_a290_31a9),
    jugement: (0x339f48, 0x204, 0x2588_85ec_20d6_5638),
    jugement_prologue: 16, // stp x28, x27, [sp, #-0x60]! ; stp x26, x25 ; stp x24, x23 ; stp x22, x21
    ranimer: (0x9bcfe8, 0xe8, 0x4934_442a_62e0_5a29),
    effacer: (0xfca518, 0xc, 0xa13b_d113_649a_af19),
    liberer: (0xfc9e40, 0xc, 0xecb4_c129_9f76_b542),
    allouer: (0xfc9f00, 0xc, 0x8bd6_e2cd_7bb0_c302),
    texte_vide: (0xfca17c, 0xc, 0x4267_fae9_9dda_e021),
    partie: 0x1390218,
};

const X86: Jeu = Jeu {
    cases: Variable {
        table: 0x1332bf8,
        complete: (0x80e440, 0x20, 0x584d_8121_42a0_cf17),
        delta: (0x80e460, 0x10, DELTA_X86),
        lecture: (0x808070, 0x190, 0x4fc4_33d3_cb4e_3d61),
    },
    unites: Variable {
        table: 0x1332cb0,
        complete: (0x80f750, 0x20, 0x407f_e36b_1eff_87bc),
        delta: (0x80f770, 0x10, DELTA_X86),
        lecture: (0x812e80, 0x250, 0x6fdf_84c0_ea66_8ca9),
    },
    moments: Variable {
        table: 0x1319908,
        complete: (0x601360, 0x20, 0xd254_56b7_7818_419d),
        delta: (0x601380, 0x10, DELTA_X86),
        lecture: (0x602420, 0x130, 0x7239_eee6_ed89_661a),
    },
    decouvertes: Variable {
        table: 0x13425d8,
        complete: (0xa84dc0, 0x20, 0x5b4e_aec2_fff8_454d),
        delta: (0xa84de0, 0x10, DELTA_X86),
        lecture: (0x47910, 0x200, 0x5fa8_27d7_1f1d_78ee),
    },
    booleens: Variable {
        table: 0x133e8a0,
        complete: (0x9c8520, 0x60, 0x9767_e630_6c5e_d805),
        delta: (0x9c8580, 0x10, DELTA_X86),
        lecture: (0x9c8520, 0x60, 0x9767_e630_6c5e_d805),
    },
    case_table: 0x1342aa8,
    case_fiche: (0xa95060, 0x10, 0xaf5b_8cde_59e0_7c65),
    case_rendre: (0xa950b0, 0x20, 0x4974_33f4_f90e_33d6),
    carte_table: 0x1332888,
    carte_case: (0x80bb20, 0x40, 0x56e0_46fd_8e58_aa1a),
    masque: (0x8004b0, 0xb0, 0x4f51_fed3_7e32_acaa),
    vider_couche: (0x813510, 0x120, 0x738c_6f38_7f94_022c),
    eres_la: (0x423250, 0x20, 0x54cc_ce4f_d59e_fc75),
    eres: (0x59ec10, 0x40, 0xb526_742c_ce74_adb4),
    score_ere: (0x5a5170, 0xb50, 0x34fb_7cbe_4c06_96a3),
    joueur: (0x3ae800, 0x20, 0x8897_99f6_8d4a_d44f),
    carte: (0x3ae6f0, 0x20, 0xa986_3289_9213_8b6f),
    visibilite: (0xa89220, 0x50, 0xa5ab_b5a7_4b24_0828),
    majeur: (0x9b5f60, 0x30, 0xbad0_5d00_bd01_b861),
    civilisation: (0x9b3e00, 0x30, 0x4102_39c8_bc26_1fe9),
    fleuves: (0xff07a0, 0x40, 0xf9a1_28d5_8d7c_c6a6),
    nommer_fleuves: (0xff2390, 0xf0, 0x4dbf_3ee9_43fc_3715),
    lieux: (0xb50200, 0x40, 0xab55_bea8_bc2e_9cfa),
    lieu_en: (0xb51590, 0x90, 0x8454_539b_ff2c_055f),
    noms: (0xff9850, 0x40, 0xfde8_b4af_2acc_c9dc),
    nommer_lieu: (0xffdcc0, 0x840, 0xb6ae_ffb2_4776_daa8),
    jugement: (0x325690, 0x1c7, 0xe960_ce67_4e5c_8edd),
    jugement_prologue: 20, // push rbp ; mov rbp, rsp ; push r15, r14, r13, r12, rbx ; sub rsp, 0x198
    ranimer: (0x9b3e30, 0xe0, 0xc2ef_4fc5_3782_fab1),
    effacer: (0x101a76b, 0x6, 0x3c60_b9a6_2435_ae90),
    liberer: (0x101a3ff, 0x6, 0x0e91_9f43_fb67_520a),
    allouer: (0x101a45f, 0x6, 0x6d75_e934_50c9_300d),
    texte_vide: (0x101a59d, 0x6, 0xaf76_7e67_5aea_09e7),
    partie: 0x13dc0b0,
};

const JEU: Jeu = if EST_X86 { X86 } else { ARM };

/// Ce que lit la règle commune (relecture_carte_regle.rs), les mêmes places dans les deux tranches.
const DISPOSITION: DispositionCarte =
    DispositionCarte { case_fiche: 0x38, case_rendre: 0x88, proprietes_vider: 0x168, visibilite_largeur: 0xd0, visibilite_decouvertes: 0x140 };

/// Table d'une variable : lecture complète, delta.
const ENTREE_COMPLETE: usize = 0x10;
const ENTREE_DELTA: usize = 0x18;
/// Variable : son archive.
const VAR_ARCHIVE: usize = 0x08;
/// Partie : sa carte, son générateur synchronisé (graine, nombre de tirages). Carte : table des
/// visibilités ; celle-ci : la visibilité commune.
const PARTIE_CARTE: usize = 0x250;
const PARTIE_HASARD: usize = 0x100;
const CARTE_VISIBILITES: usize = 0x288;
const VISIBILITE_COMMUNE: usize = 0x48;
/// Table de la carte : la case d'un indice.
const CARTE_CASE: usize = 0x48;
/// Lieu : son nom (`Localization::String`). Ères de la partie : l'ère en cours.
const LIEU_NOM: usize = 0x68;
const ERE_EN_COURS: usize = 0xc0;
/// Joueur : l'archive de ses variables, son numéro, `m_bIsAlive` et `m_bWasEverAlive`.
const JOUEUR_ARCHIVE: usize = 0x38;
const JOUEUR_NUMERO: usize = 0xe0;
const JOUEUR_VIVANT: usize = 0x250;
const JOUEUR_A_VECU: usize = 0x268;

static BASE: AtomicUsize = AtomicUsize::new(0);
static T_JUGEMENT: AtomicUsize = AtomicUsize::new(0);
/// Tout est posé et le réglage le demande : sans lui, les détours font ce que fait le jeu.
static ACTIF: AtomicBool = AtomicBool::new(false);
/// Joueurs (un bit par numéro, 0 à 63) à qui une relecture a retiré des cases découvertes : l'IA de
/// leurs villes oublie le jugement des cases qu'ils n'ont plus découvertes.
static CACHEES: AtomicU64 = AtomicU64::new(0);

/// Nouvelle partie : les joueurs à qui une relecture avait retiré des cases sont ceux d'une autre.
pub fn reset() {
    CACHEES.store(0, Ordering::Relaxed);
}

fn actif() -> bool {
    ACTIF.load(Ordering::Relaxed)
}

fn gc(a: usize) -> usize {
    BASE.load(Ordering::Relaxed) + a
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

unsafe fn wr<T>(at: usize, v: T) {
    std::ptr::write_unaligned(at as *mut T, v)
}

type Lecture = unsafe extern "C-unwind" fn(usize, usize) -> usize;
type Fn0 = unsafe extern "C-unwind" fn() -> usize;
type Fn1 = unsafe extern "C-unwind" fn(usize) -> usize;
type Test = unsafe extern "C-unwind" fn(usize) -> u8;

/// La lecture du jeu où saute l'entrée `+0x10` de cette variable.
unsafe fn lecture(v: &Variable) -> Lecture {
    std::mem::transmute(gc(v.lecture.0))
}

// ------------------------------------------------------------------ cases de la carte

unsafe extern "C-unwind" fn sur_cases(var: usize, flux: usize) -> usize {
    let vec = var + VAR_VALUE;
    let on = actif();
    let before = if on { records_before(vec) } else { Vec::new() };
    let cleared = if on { clear_properties(vec, &DISPOSITION) } else { Vec::new() };
    let r = lecture(&JEU.cases)(flux, vec);
    let removed = properties_left_empty(vec, &cleared);
    if removed != 0 {
        dire(format!("re-read: map plots: {removed} property set(s) the host does not have cleared"));
    }
    if !before.is_empty() {
        let masque: unsafe extern "C-unwind" fn(usize, usize) = std::mem::transmute(gc(JEU.masque.0));
        let k = keep_records(vec, &before, &DISPOSITION, |case| masque(0, case));
        dire(format!(
            "re-read: map plots: {} record(s) kept, {} domain mask(s) computed again, {} record(s) released",
            k.kept, k.masks, k.released
        ));
    }
    r
}

// ------------------------------------------------------------------ unités de la carte

/// Agrandit le vecteur des couches {début, capacité u32, nombre u32} à `n` places au moins, comme
/// l'ajout d'une couche par le jeu (`0x836c28` / `0x813eb0`).
unsafe fn agrandir(vec: usize, n: u32) {
    let allouer: unsafe extern "C-unwind" fn(usize, usize, *const c_char, i32, i32, i32) -> usize = std::mem::transmute(gc(JEU.allouer.0));
    let liberer: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(gc(JEU.liberer.0));
    let (ancien, capacite, nombre): (usize, u32, u32) = (rd(vec), rd(vec + 8), rd(vec + 0x10));
    let capacite = n.max(capacite.wrapping_mul(2));
    let neuf = allouer(capacite as usize * LAYER_PAIR, 0x10, c"relecture_carte_mac.rs".as_ptr(), line!() as i32, 1, 0);
    std::ptr::copy_nonoverlapping(ancien as *const u8, neuf as *mut u8, nombre as usize * LAYER_PAIR);
    wr(vec, neuf);
    wr(vec + 8, capacite);
    liberer(ancien);
}

unsafe extern "C-unwind" fn sur_unites(var: usize, flux: usize) -> usize {
    let value = var + VAR_VALUE;
    let old = if actif() { take_layers(value) } else { Vec::new() };
    let r = lecture(&JEU.unites)(flux, value);
    if !old.is_empty() {
        let vider: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(gc(JEU.vider_couche.0));
        let effacer: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(gc(JEU.effacer.0));
        let l = give_layers(
            value,
            &old,
            |couche| {
                vider(couche);
                effacer(couche)
            },
            |vec, n| agrandir(vec, n),
        );
        if l.moved || l.dropped != 0 || l.extra != 0 {
            dire(format!(
                "re-read: map units: {} layer(s) put in the host's order{}, {} empty layer(s) the host does not have removed, {} kept",
                l.kept,
                if l.moved { " (order changed)" } else { "" },
                l.dropped,
                l.extra
            ));
        }
    }
    r
}

// ------------------------------------------------------------------ moments historiques

unsafe extern "C-unwind" fn sur_moments(var: usize, flux: usize) -> usize {
    let moments = var + VAR_VALUE;
    // En service seulement : au chargement, la liste est neuve, et le score d'ère se lit avec les ères.
    let en_service = rd::<usize>(moments) != rd::<usize>(moments + 8);
    let la: unsafe extern "C-unwind" fn() -> u8 = std::mem::transmute(gc(JEU.eres_la.0));
    let eres = if actif() && en_service && la() != 0 { std::mem::transmute::<usize, Fn0>(gc(JEU.eres.0))() } else { 0 };
    let ere: i32 = if eres != 0 { rd(eres + ERE_EN_COURS) } else { -1 };
    let before = if eres != 0 { moment_scores(moments, ere) } else { [0; PLAYERS] };
    let r = lecture(&JEU.moments)(flux, moments);
    if eres != 0 {
        let after = moment_scores(moments, ere);
        let change: unsafe extern "C-unwind" fn(usize, i32, i32, i32) = std::mem::transmute(gc(JEU.score_ere.0));
        for player in 0..PLAYERS {
            let d = after[player] - before[player];
            if d != 0 {
                change(eres, player as i32, d, 0);
                dire(format!("re-read: historic moments of player {player} in era {ere}: era score {d:+}"));
            }
        }
    }
    r
}

// ------------------------------------------------------------------ cases découvertes

/// Table des visibilités des joueurs. None sans partie ou sans elle.
unsafe fn visibilites() -> Option<usize> {
    let partie: usize = rd(gc(JEU.partie));
    let carte: usize = if partie != 0 { rd(partie + PARTIE_CARTE) } else { 0 };
    let toutes: usize = if carte != 0 { rd(carte + CARTE_VISIBILITES) } else { 0 };
    (toutes != 0).then_some(toutes)
}

/// Visibilité d'un joueur (0 à 63), celle que lit le jugement d'une case.
unsafe fn visibilite_de(joueur: i16) -> Option<usize> {
    // Le jeu ne borne pas un numéro négatif autre que -1 : il lirait avant sa table.
    if !(0..PLAYERS as i16).contains(&joueur) {
        return None;
    }
    let de: unsafe extern "C-unwind" fn(usize, i32) -> usize = std::mem::transmute(gc(JEU.visibilite.0));
    Some(de(visibilites()?, joueur as i32)).filter(|&v| v != 0)
}

/// Joueur dont cette variable est `m_pbPlayerRevealed`, hors de la visibilité commune.
unsafe fn joueur_des_cases(var: usize) -> Option<i16> {
    let commune: usize = rd(visibilites()? + VISIBILITE_COMMUNE);
    (0..PLAYERS as i16).find(|&j| visibilite_de(j).is_some_and(|v| v != commune && is_revealed_of(var, v, &DISPOSITION)))
}

unsafe extern "C-unwind" fn sur_decouvertes(var: usize, flux: usize) -> usize {
    let vec = var + VAR_VALUE;
    // Vide avant la lecture : le chargement d'une partie, qui lit dans un objet neuf.
    let joueur = if actif() && rd::<u32>(vec + BYTES_COUNT) != 0 { joueur_des_cases(var) } else { None };
    let before = if joueur.is_some() { bytes_of(vec) } else { Vec::new() };
    let r = lecture(&JEU.decouvertes)(flux, vec);
    if let (false, Some(joueur)) = (before.is_empty(), joueur) {
        let (lost, found) = revealed_changes(&before, &bytes_of(vec));
        if lost != 0 {
            CACHEES.fetch_or(1 << joueur, Ordering::Relaxed);
            dire(format!(
                "re-read: revealed plots of player {joueur}: {lost} the host has not found, their city AI evaluations will be forgotten"
            ));
        }
        if !found.is_empty() {
            if let Some(given) = nommer(joueur, &found).filter(|&n| n != 0) {
                dire(format!(
                    "re-read: revealed plots of player {joueur}: {} found by the host, {given} name(s) given without a random draw",
                    found.len()
                ));
            }
        }
    }
    r
}

/// Les noms que la découverte de ces cases a fait donner chez l'hôte (`0xaf105c` / `0xafadb0`), sans
/// tirage. Nombre de noms donnés ; None si ce joueur ne nomme rien.
unsafe fn nommer(joueur: i16, cases: &[u32]) -> Option<u32> {
    let partie: usize = rd(gc(JEU.partie));
    if partie == 0 {
        return None;
    }
    let objet = |f: &Fonction| std::mem::transmute::<usize, Fn0>(gc(f.0))();
    // Le jeu cherche le joueur sans borne : `joueur_des_cases` ne rend que 0 à 63.
    let j = std::mem::transmute::<usize, Fn1>(gc(JEU.joueur.0))(joueur as usize);
    if j == 0 || std::mem::transmute::<usize, Test>(gc(JEU.majeur.0))(j) == 0 {
        return None;
    }
    let civ = std::mem::transmute::<usize, Fn1>(gc(JEU.civilisation.0))(j) as u32;
    let carte = objet(&JEU.carte);
    if carte == 0 {
        return None;
    }
    let (fleuves, lieux, noms) = (objet(&JEU.fleuves), objet(&JEU.lieux), objet(&JEU.noms));
    let case_de: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(carte) + CARTE_CASE));
    let nommer_fleuves: unsafe extern "C-unwind" fn(usize, u32, u32) = std::mem::transmute(gc(JEU.nommer_fleuves.0));
    let lieu_en: unsafe extern "C-unwind" fn(usize, *const [i32; 2]) -> usize = std::mem::transmute(gc(JEU.lieu_en.0));
    let sans_nom: Test = std::mem::transmute(gc(JEU.texte_vide.0));
    let nommer_lieu: unsafe extern "C-unwind" fn(usize, usize, u32, u32) = std::mem::transmute(gc(JEU.nommer_lieu.0));
    Some(give_names(
        cases,
        partie + PARTIE_HASARD,
        |i| case_de(carte, i),
        |i| {
            if fleuves != 0 {
                nommer_fleuves(fleuves, i, civ);
            }
        },
        |i, en| {
            if lieux != 0 && noms != 0 {
                let lieu = lieu_en(lieux, &en);
                if lieu != 0 && sans_nom(lieu + LIEU_NOM) != 0 {
                    nommer_lieu(noms, lieu, i, civ);
                }
            }
        },
    ))
}

/// Le jeu n'a qu'un argument ; le deuxième passe tel quel.
unsafe extern "C-unwind" fn sur_jugement(entree: usize, reste: usize) -> usize {
    if rd::<u8>(entree + ENTRY_SEEN) != 0 {
        let joueur = rd::<i16>(entree + ENTRY_PLAYER);
        if (0..PLAYERS as i16).contains(&joueur) && CACHEES.load(Ordering::Relaxed) & (1 << joueur) != 0 {
            let (x, y) = (rd::<i32>(entree + ENTRY_X), rd::<i32>(entree + ENTRY_Y));
            if visibilite_de(joueur).and_then(|v| revealed_in(v, x, y, &DISPOSITION)) == Some(false) {
                forget_plot(entree);
                dire(format!("re-read: city AI of player {joueur}: evaluation of plot ({x}, {y}), which it has not found, forgotten"));
            }
        }
    }
    let juger: Lecture = std::mem::transmute(T_JUGEMENT.load(Ordering::Acquire));
    juger(entree, reste)
}

// ------------------------------------------------------------------ joueur qui revit

/// L'entrée du delta des variables booléennes : elle saute à l'entrée `+0x10` de la table.
unsafe extern "C-unwind" fn sur_booleen(var: usize, flux: usize) -> usize {
    let lire: Lecture = std::mem::transmute(rd::<usize>(rd::<usize>(var) + ENTREE_COMPLETE));
    let before: u8 = rd(var + VAR_VALUE);
    let r = lire(var, flux);
    if before == 0 && rd::<u8>(var + VAR_VALUE) == 1 && actif() {
        ranimer(var);
    }
    r
}

/// Une variable booléenne qu'un delta vient de rendre vraie : si c'est `m_bIsAlive` d'un joueur qui a
/// déjà vécu, elle reprend sa valeur et le jeu ranime le joueur.
unsafe fn ranimer(var: usize) {
    // L'archive d'abord : le numéro et la variable suivante ne se lisent que dans un joueur.
    let joueur = var.wrapping_sub(JOUEUR_VIVANT);
    if rd::<usize>(var + VAR_ARCHIVE) != joueur.wrapping_add(JOUEUR_ARCHIVE) {
        return;
    }
    let numero: i32 = rd(joueur + JOUEUR_NUMERO);
    if !(0..PLAYERS as i32).contains(&numero) || rd::<usize>(gc(JEU.partie)) == 0 {
        return;
    }
    if std::mem::transmute::<usize, Fn1>(gc(JEU.joueur.0))(numero as usize) != joueur || rd::<u8>(joueur + JOUEUR_A_VECU + VAR_VALUE) == 0 {
        return;
    }
    wr(var + VAR_VALUE, 0u8);
    let vivre: unsafe extern "C-unwind" fn(usize, u32) = std::mem::transmute(gc(JEU.ranimer.0));
    vivre(joueur, 1);
    dire(format!("re-read: player {numero} alive again (delta read): the game revived it"));
}

// ------------------------------------------------------------------ installation

impl Jeu {
    pub fn variables(&self) -> [&Variable; 5] {
        [&self.cases, &self.unites, &self.moments, &self.decouvertes, &self.booleens]
    }

    /// Toutes les fonctions détournées, appelées ou lues.
    pub fn fonctions(&self) -> Vec<Fonction> {
        let mut v: Vec<Fonction> = self.variables().iter().flat_map(|v| [v.complete, v.delta, v.lecture]).collect();
        v.extend([
            self.case_fiche,
            self.case_rendre,
            self.carte_case,
            self.masque,
            self.vider_couche,
            self.eres_la,
            self.eres,
            self.score_ere,
            self.joueur,
            self.carte,
            self.visibilite,
            self.majeur,
            self.civilisation,
            self.fleuves,
            self.nommer_fleuves,
            self.lieux,
            self.lieu_en,
            self.noms,
            self.nommer_lieu,
            self.jugement,
            self.ranimer,
            self.effacer,
            self.liberer,
            self.allouer,
            self.texte_vide,
        ]);
        v
    }

    /// Entrées de tables que le jeu ou nous suivons : (adresse de l'entrée, fonction attendue).
    pub fn entrees(&self) -> Vec<(usize, usize)> {
        let mut v: Vec<(usize, usize)> =
            self.variables().iter().flat_map(|v| [(v.table + ENTREE_COMPLETE, v.complete.0), (v.table + ENTREE_DELTA, v.delta.0)]).collect();
        v.extend([
            (self.case_table + DISPOSITION.case_fiche, self.case_fiche.0),
            (self.case_table + DISPOSITION.case_rendre, self.case_rendre.0),
            (self.carte_table + CARTE_CASE, self.carte_case.0),
        ]);
        v
    }
}

/// Un saut long par détour, chacun à une place de 16 octets.
const PLACE: usize = 0x10;

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    let j = &JEU;
    for (a, n, e) in j.fonctions() {
        if fnv(std::slice::from_raw_parts((base + a) as *const u8, n)) != e {
            return Err(format!("GameCore inattendu ({a:#x}), aucun détour"));
        }
    }
    for (entree, fonction) in j.entrees() {
        if rd::<usize>(base + entree) != base + fonction {
            return Err(format!("table inattendue ({entree:#x}), aucun détour"));
        }
    }
    let points: [(usize, usize); 5] = [
        (j.cases.complete.0, sur_cases as *const () as usize),
        (j.unites.complete.0, sur_unites as *const () as usize),
        (j.moments.complete.0, sur_moments as *const () as usize),
        (j.decouvertes.complete.0, sur_decouvertes as *const () as usize),
        (j.booleens.delta.0, sur_booleen as *const () as usize),
    ];
    let mut sauts = Vec::new();
    for (_, crochet) in points {
        let mut s = patch::jump(crochet);
        s.resize(PLACE, 0xcc);
        sauts.extend(s);
    }
    let portee = if EST_X86 { 1usize << 30 } else { 120 << 20 };
    let page = patch::executable_near(&sauts, base + j.unites.complete.0, portee)?;
    let mut ecrits = Vec::new();
    for (i, (a, _)) in points.into_iter().enumerate() {
        let (at, vers) = (base + a, page + i * PLACE);
        let saut = if EST_X86 { patch::rel32_x86(0xe9, at, vers).map(|s| s.to_vec()) } else { patch::branche(at, vers).map(|s| s.to_vec()) };
        ecrits.push((at, saut.ok_or("relais hors de portée, aucun détour")?));
    }
    // Inactifs jusqu'au dernier : un détour posé seul fait ce que fait le jeu.
    ACTIF.store(false, Ordering::Relaxed);
    BASE.store(base, Ordering::Relaxed);
    let methode = patch::hook_with_trampoline_publie(base + j.jugement.0, j.jugement_prologue, sur_jugement as *const () as usize, &T_JUGEMENT)?;
    for (at, saut) in ecrits {
        patch::write_code(at, &saut).map_err(|e| format!("détour de {:#x} : {e} ; relecture d'origine", at - base))?;
    }
    ACTIF.store(demande(cfg), Ordering::Relaxed);
    super::journal::log("re-read: 6 map and player hooks installed");
    Ok(format!("posé ({methode}){}", if demande(cfg) { "" } else { ", relecture_fidele=off" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tranche(b: &[u8], cpu: u32) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| &b[be(16 + 20 * i)..be(16 + 20 * i) + be(20 + 20 * i)])).unwrap()
    }

    /// Les fonctions, les entrées des tables, les entrées détournées et les places lues, dans les deux
    /// tranches du GameCore installé.
    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(b) = super::super::cibles::binaire("GameCore_XP2.dll") else { return };
        for (x86, j) in [(false, &ARM), (true, &X86)] {
            let t = tranche(&b, if x86 { 0x0100_0007 } else { 0x0100_000c });
            let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
            for (a, n, e) in j.fonctions() {
                assert_eq!(fnv(&t[a..a + n]), e, "{a:#x}");
            }
            for (a, f) in j.entrees() {
                assert_eq!(u64::from_le_bytes(t[a..a + 8].try_into().unwrap()) as usize, f, "{a:#x}");
            }
            // Les entrées +0x10 : lecture(flux, variable + 0x10), et rien d'autre.
            for v in [&j.cases, &j.unites, &j.moments, &j.decouvertes] {
                let a = v.complete.0;
                if x86 {
                    let saut = (0..v.complete.1 - 5).find(|&k| {
                        t[a + k] == 0xe9 && (a + k + 5).wrapping_add(i32::from_le_bytes(t[a + k + 1..a + k + 5].try_into().unwrap()) as usize) == v.lecture.0
                    });
                    assert!(saut.is_some(), "{a:#x}");
                } else {
                    let m = mot(a + 0xc);
                    assert_eq!(m >> 26, 5, "{a:#x} : b");
                    assert_eq!((a + 0xc).wrapping_add((((m << 6) as i32 >> 6) as isize * 4) as usize), v.lecture.0, "{a:#x}");
                }
            }
            // Le prologue recopié du jugement : des sauvegardes de registres, sans adresse relative.
            let (a, n) = (j.jugement.0, j.jugement_prologue);
            if x86 {
                assert_eq!(&t[a..a + n], &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0x98, 1, 0, 0]);
            } else {
                for k in 0..n / 4 {
                    assert_eq!(mot(a + 4 * k) & 0xfe00_0000, 0xa800_0000, "{a:#x}+{k} : stp");
                }
            }
        }
    }

    #[test]
    fn cibles_directes() {
        let nommees = |j: &Jeu| {
            [
                ("lecture des cases", j.cases.lecture.0),
                ("lecture des unités", j.unites.lecture.0),
                ("lecture des moments", j.moments.lecture.0),
                ("masque", j.masque.0),
                ("vider une couche", j.vider_couche.0),
                ("ères de la partie", j.eres.0),
                ("score d'ère", j.score_ere.0),
                ("nommer des fleuves", j.nommer_fleuves.0),
                ("lieu d'une case", j.lieu_en.0),
                ("nommer un lieu", j.nommer_lieu.0),
                ("jugement", j.jugement.0),
                ("ranimer", j.ranimer.0),
            ]
        };
        let paires: Vec<_> = nommees(&ARM).into_iter().zip(nommees(&X86)).map(|((n, a), (_, x))| (n, a, x)).collect();
        super::super::cibles::verifier("GameCore_XP2.dll", &paires);
    }

    /// Une nouvelle partie oublie les joueurs à qui une relecture avait retiré des cases.
    #[test]
    fn nouvelle_partie() {
        CACHEES.store(5, Ordering::Relaxed);
        reset();
        assert_eq!(CACHEES.load(Ordering::Relaxed), 0);
    }
}
