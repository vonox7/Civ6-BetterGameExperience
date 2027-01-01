//! Contrôle de synchro compact et réparations compressées, sous macOS : le pendant de
//! synchro_compacte.rs (voir son en-tête : le contrôle d'origine, les échanges, les replis, avec
//! qui). Mêmes règles et mêmes octets (synchro_compacte_regle.rs), même suite des échanges
//! (synchro_compacte_echange.rs), mêmes réglages (`controle_compact`, `reparations_compressees`,
//! `actif=off`), mêmes lignes de journal. Un Mac peut être client ou hôte, face à un PC ou à un Mac.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`), en partant
//! des noms RTTI (`16NetGameSyncCheck`, `15NetSyncSnapshot`, `16FNetSessionSteam`) :
//!
//! | rôle | arm64 | x86_64 |
//! |---|---|---|
//! | vtable `NetGameSyncCheck` | `0x101b14d60` | `0x101c4fab0` |
//! | destructeur, écriture, lecture, traitement (cases 0, + 0x18, + 0x20, + 0x28) | `0x100bdb704`, `0x100c261c8`, `0x100c26284`, `0x100c26300` | `0x100cd8a60`, `0x100cd87f0`, `0x100cd88a0`, `0x100cd8920` |
//! | constructeur (message, testSync) | `0x100c26124` | `0x100cd8760` |
//! | en-tête d'un message : écriture, lecture (message, flux) | `0x100bfe42c`, `0x100bfe504` | `0x100caca40`, `0x100cacaf0` |
//! | lecture de la table (flux, table) | `0x100c2bacc` | `0x100cdf120` |
//! | vtable `NetSyncSnapshot` | `0x101b14de0` | `0x101c4fb30` |
//! | écriture, lecture, traitement | `0x100c2686c`, `0x100c26b34`, `0x100c26c24` | `0x100cd9030`, `0x100cd9320`, `0x100cd9420` |
//! | lecture des parties (flux, partie) : trois listes, piles d'appels, priorités | `0x100c2c48c`, `0x100c2c904`, `0x100c2d09c` | `0x100cdff30`, `0x100ce04f0`, `0x100ce0ff0` |
//! | constructeur de la demande d'instantané complet (message, joueur, 0) | `0x100c2584c` | `0x100cd7d70` |
//! | cette demande, en ligne à la fin du traitement d'une réparation | `0x100bdac04` | `0x100c87206` |
//! | gestionnaire de l'hôte (détourné par macos_sync_notes.rs) | `0x100bdbbbc` | `0x100c88270` |
//! | parcours de la file, en ligne ; retrait d'un message (file, message) | `0x100bdb7dc`, `0x100bdd45c` | `0x100c87e70`, `0x100c8a0b0` |
//! | session d'un identifiant (gestionnaire réseau, identifiant) | `0x100be118c` | `0x100c8c850` |
//! | hachage d'une archive | `0x1015fcfa8` | `0x1016ecee0` |
//! | mise à jour de la session, à chaque image (case + 0xd8 de `FNetSessionSteam` et `FNetSession`) | `0x100c08368` | `0x100cb6fb0` |
//! | ces deux vtables | `0x101b13c20`, `0x101b13190` | `0x101c4e910`, `0x101c4de18` |
//! | globales : gestionnaire de synchro, gestionnaire réseau | `0x10d40b4d8`, `0x10d40b4e0` | `0x10e229698`, `0x10e2296a0` |
//!
//! Structures, relues dans les deux tranches (Windows entre parenthèses) :
//! - **`NetGameSyncCheck`**, 0x68 octets : joueur émetteur + 0x28 (+ 0x24), testSync + 0x39 (+ 0x38) ;
//!   table comme sous Windows (+ 0x40 : seaux + 0x48, leur nombre + 0x50, lignes + 0x54 ; nœud : clé,
//!   hachage + 8, suivant + 0x28) ;
//! - **`NetSyncSnapshot`** : parties + 0x40, + 0x68, + 0x90, + 0xe0, + 0x108, puis unitTest et testSync
//!   + 0x130, + 0x131 (+ 0x38, + 0x60, + 0x88, + 0xd8, + 0x100, + 0x128) ;
//! - **session** : envoi à un joueur + 0xa8, à tous + 0xc0, joueur local + 0x150, hôte + 0x158, joueur
//!   réseau + 0x160, « je suis l'hôte » + 0x1c8 ; joueur réseau : « a répondu » + 0x23 (+ 0x1f) ;
//! - **gestionnaire de synchro** : session + 8, archives + 0x18 et + 0x20 (nœud : clé, archive + 8,
//!   suivant + 0x10), instantané demandé + 0x38, file + 0x40, son compte + 0x50, 0x68 octets par
//!   message ;
//! - **flux** : écriture + 0x28 (0 : réussie), lecture + 0x38 (+ 0x30), garde + 0x48 (+ 0x40). Le
//!   descripteur d'une lecture a six mots (cinq), le premier `0xffffffff` sur 64 bits (-1).
//!
//! **Différences avec Windows.**
//! - Clang a mis l'écriture de la table dans celle du message (et celles des parties dans celle de
//!   l'instantané) : l'écriture d'origine entière passe par un flux en mémoire, d'où les octets de la
//!   table (ou des parties) sont pris ; l'en-tête, puis testSync, sont écrits comme par le jeu. L'octet
//!   envoyé est le même. Les entrées des vtables sont remplacées au lieu d'un `jmp`.
//! - Le parcours de la file est en ligne dans ses appelants : il est refait ici, avec les fonctions du
//!   jeu. De même la demande d'un instantané complet.
//! - Pas de `SetTimer` : pendant un échange, la veille de l'hôte est faite à la fin de la mise à jour de
//!   la session, une fois par seconde. C'est elle qui vide la réception (`0x100c09904` /
//!   `0x100cb8890`, son seul appelant), où chaque message est traité (`0x100c10d58` / `0x100cc0c40`,
//!   puis la case + 0x248 de la session, puis `Process`) : la veille est donc sur le thread qui traite
//!   les contrôles, celui de la boucle d'images (`Civ6App::UpdateFrame`), et jamais au milieu d'un
//!   traitement. Tant que le jeu ne met pas la session à jour, rien n'arrive non plus.
//! - Le gestionnaire de l'hôte est détourné à son entrée par macos_sync_notes.rs, qui appelle
//!   [`gestionnaire`] avant les notes et la réparation convergente.
//!
//! Tout est vérifié au démarrage (empreinte FNV-1a de chaque fonction détournée, appelée ou relue,
//! contenu des cases) avant que ce module ou un autre n'écrive ; sinon rien n'est posé, le jeu
//! d'origine reste et le Mac n'annonce pas le protocole.

use super::cache_synchro::{generation_suivie, Generation};
use super::journal::log;
use super::options::{argument_n, lire as lire_reglages, rendre, LuaCFn};
use super::salon_texte::actif_off;
use super::{macho, reload};
use std::cell::Cell;
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "synchro_compacte_echange.rs"]
mod echange;
#[path = "synchro_compacte_regle.rs"]
mod regle;
use echange::{en_attente, nouvel_id, souvent, Entrant, Envoi, Etat, Reponse, Suite, DELAI, TEMOIN, VEILLE_MS};
use regle::{Ligne, Trame};

const EST_X86: bool = cfg!(target_arch = "x86_64");

// ---------------------------------------------------------------------------------------------
// Adresses

#[derive(Clone, Copy)]
struct Fonction {
    nom: &'static str,
    adresse: usize,
    taille: usize,
    empreinte: u64,
}

const fn f(nom: &'static str, adresse: usize, taille: usize, empreinte: u64) -> Fonction {
    Fonction { nom, adresse, taille, empreinte }
}

struct Exe {
    vtable_controle: usize,
    controle_detruire: Fonction,
    controle_ecrire: Fonction,
    controle_lire: Fonction,
    controle_traiter: Fonction,
    constructeur: Fonction,
    entete_ecrire: Fonction,
    entete_lire: Fonction,
    table_lire: Fonction,
    vtable_instantane: usize,
    inst_ecrire: Fonction,
    inst_lire: Fonction,
    inst_traiter: Fonction,
    parties_lire: [Fonction; 5],
    demande: Fonction,
    /// Traitement d'une réparation, d'où la demande d'instantané complet est reprise.
    reparation: Fonction,
    gestionnaire: Fonction,
    /// Un des deux parcours de la file, repris par `parcourir`.
    parcours: Fonction,
    effacer: Fonction,
    session: Fonction,
    hachage: Fonction,
    maj: Fonction,
    /// Vtables `FNetSessionSteam` et `FNetSession`.
    sessions: [usize; 2],
    global_synchro: usize,
    global_reseau: usize,
}

const ARM: Exe = Exe {
    vtable_controle: 0x1_01b1_4d60,
    controle_detruire: f("NetGameSyncCheck : destructeur", 0x1_00bd_b704, 0xd8, 0x2a1f_e7fd_fa57_9acf),
    controle_ecrire: f("NetGameSyncCheck : écriture", 0x1_00c2_61c8, 0xbc, 0x1a1d_20fb_92ed_15b1),
    controle_lire: f("NetGameSyncCheck : lecture", 0x1_00c2_6284, 0x7c, 0x09a3_2ea5_72a8_2af3),
    controle_traiter: f("NetGameSyncCheck : traitement", 0x1_00c2_6300, 0x12c, 0x773e_1e5e_6ae2_04be),
    constructeur: f("NetGameSyncCheck : constructeur", 0x1_00c2_6124, 0x68, 0xc79d_5384_9494_0cd7),
    entete_ecrire: f("en-tête : écriture", 0x1_00bf_e42c, 0xd8, 0x1ab3_5a76_f77a_a9d6),
    entete_lire: f("en-tête : lecture", 0x1_00bf_e504, 0x1a4, 0x1193_e39d_510d_2abd),
    table_lire: f("table : lecture", 0x1_00c2_bacc, 0x2a4, 0x8df4_4cca_60f7_f2c9),
    vtable_instantane: 0x1_01b1_4de0,
    inst_ecrire: f("NetSyncSnapshot : écriture", 0x1_00c2_686c, 0x2c8, 0xced8_662f_3f26_32c8),
    inst_lire: f("NetSyncSnapshot : lecture", 0x1_00c2_6b34, 0xf0, 0x751f_9ff3_6f2d_8b87),
    inst_traiter: f("NetSyncSnapshot : traitement", 0x1_00c2_6c24, 0x64, 0xc268_67f6_3a4d_49f0),
    parties_lire: [LISTE_ARM, LISTE_ARM, LISTE_ARM, f("piles d'appels : lecture", 0x1_00c2_c904, 0x350, 0xbd2c_1ac0_9301_0f9b), f("priorités : lecture", 0x1_00c2_d09c, 0xdd0, 0x6aa9_30d5_a980_8e8e)],
    demande: f("demande d'instantané : constructeur", 0x1_00c2_584c, 0x44, 0x5ce5_7f11_0bbb_a994),
    reparation: f("traitement d'une réparation", 0x1_00bd_7c10, 0x3560, 0x3a5c_22e2_a467_17d7),
    gestionnaire: f("gestionnaire de l'hôte", 0x1_00bd_bbbc, 0x1350, 0x8c10_8a41_97c5_f1e1),
    parcours: f("parcours de la file", 0x1_00bd_b7dc, 0x130, 0xd954_ce85_5581_5490),
    effacer: f("retrait d'un message de la file", 0x1_00bd_d45c, 0x174, 0xd2a9_38a2_de8c_b98d),
    session: f("session d'un identifiant", 0x1_00be_118c, 0x4c, 0x9d09_9cff_90c5_ac42),
    hachage: f("hachage d'une archive", 0x1_015f_cfa8, 0x1d8, 0x6555_b708_18a9_180a),
    maj: f("mise à jour de la session", 0x1_00c0_8368, 0x10c8, 0x7672_97eb_f062_269d),
    sessions: [0x1_01b1_3c20, 0x1_01b1_3190],
    global_synchro: 0x1_0d40_b4d8,
    global_reseau: 0x1_0d40_b4e0,
};
const LISTE_ARM: Fonction = f("liste d'archives : lecture", 0x1_00c2_c48c, 0x250, 0xfaa8_3d3f_9b8b_7cd4);

const X86: Exe = Exe {
    vtable_controle: 0x1_01c4_fab0,
    controle_detruire: f("NetGameSyncCheck : destructeur", 0x1_00cd_8a60, 0xe0, 0x289a_e990_b902_95ea),
    controle_ecrire: f("NetGameSyncCheck : écriture", 0x1_00cd_87f0, 0xb0, 0x02c6_e6d4_f80c_9aa2),
    controle_lire: f("NetGameSyncCheck : lecture", 0x1_00cd_88a0, 0x80, 0xf7b8_9786_bb12_4f8e),
    controle_traiter: f("NetGameSyncCheck : traitement", 0x1_00cd_8920, 0x140, 0x9ffe_eef1_bc90_290f),
    constructeur: f("NetGameSyncCheck : constructeur", 0x1_00cd_8760, 0x60, 0x520c_4b2c_9a31_d1ea),
    entete_ecrire: f("en-tête : écriture", 0x1_00ca_ca40, 0xb0, 0x80a2_d647_aa7b_1d53),
    entete_lire: f("en-tête : lecture", 0x1_00ca_caf0, 0x1c0, 0x6d6e_0b73_b542_2244),
    table_lire: f("table : lecture", 0x1_00cd_f120, 0x370, 0x8468_1644_d29b_a03e),
    vtable_instantane: 0x1_01c4_fb30,
    inst_ecrire: f("NetSyncSnapshot : écriture", 0x1_00cd_9030, 0x2f0, 0x199f_25a8_3a8e_67f6),
    inst_lire: f("NetSyncSnapshot : lecture", 0x1_00cd_9320, 0x100, 0x5d88_d967_e1e9_772e),
    inst_traiter: f("NetSyncSnapshot : traitement", 0x1_00cd_9420, 0x60, 0x9784_b26a_60d2_d37d),
    parties_lire: [LISTE_X86, LISTE_X86, LISTE_X86, f("piles d'appels : lecture", 0x1_00ce_04f0, 0x3d0, 0x9e73_2222_b6d1_9ca0), f("priorités : lecture", 0x1_00ce_0ff0, 0x1e0, 0xfb1a_6e90_df76_4abe)],
    demande: f("demande d'instantané : constructeur", 0x1_00cd_7d70, 0x40, 0x056e_fae0_ab63_0963),
    reparation: f("traitement d'une réparation", 0x1_00c8_36f0, 0x41b0, 0xfef6_ae29_6dd7_1228),
    gestionnaire: f("gestionnaire de l'hôte", 0x1_00c8_8270, 0x1780, 0x1c9c_88ef_cc8b_eca5),
    parcours: f("parcours de la file", 0x1_00c8_7e70, 0xf0, 0xf3b6_6636_efc9_763a),
    effacer: f("retrait d'un message de la file", 0x1_00c8_a0b0, 0x1b0, 0xb99e_026b_ec3a_da9b),
    session: f("session d'un identifiant", 0x1_00c8_c850, 0x50, 0x2ea5_1695_3069_c68a),
    hachage: f("hachage d'une archive", 0x1_016e_cee0, 0x2e0, 0x2a2c_0fd5_7344_5192),
    maj: f("mise à jour de la session", 0x1_00cb_6fb0, 0x1310, 0xe338_df3b_2d29_97a9),
    sessions: [0x1_01c4_e910, 0x1_01c4_de18],
    global_synchro: 0x1_0e22_9698,
    global_reseau: 0x1_0e22_96a0,
};
const LISTE_X86: Fonction = f("liste d'archives : lecture", 0x1_00cd_ff30, 0x300, 0x910b_ac18_1ccb_9b12);

const EXE: Exe = if EST_X86 { X86 } else { ARM };

impl Exe {
    /// Tout ce que ce module détourne, appelle ou reprend.
    fn fonctions(&self) -> Vec<&Fonction> {
        let mut v = vec![
            &self.controle_detruire,
            &self.controle_ecrire,
            &self.controle_lire,
            &self.controle_traiter,
            &self.constructeur,
            &self.entete_ecrire,
            &self.entete_lire,
            &self.table_lire,
            &self.inst_ecrire,
            &self.inst_lire,
            &self.inst_traiter,
            &self.demande,
            &self.reparation,
            &self.gestionnaire,
            &self.parcours,
            &self.effacer,
            &self.session,
            &self.hachage,
            &self.maj,
        ];
        v.extend(&self.parties_lire);
        v
    }

    /// Cases remplacées et ce que le jeu y met.
    fn cases(&self) -> [(usize, &Fonction); 8] {
        [
            (self.vtable_controle + V_ECRIRE, &self.controle_ecrire),
            (self.vtable_controle + V_LIRE, &self.controle_lire),
            (self.vtable_controle + V_TRAITER, &self.controle_traiter),
            (self.vtable_instantane + V_ECRIRE, &self.inst_ecrire),
            (self.vtable_instantane + V_LIRE, &self.inst_lire),
            (self.vtable_instantane + V_TRAITER, &self.inst_traiter),
            (self.sessions[0] + S_MAJ, &self.maj),
            (self.sessions[1] + S_MAJ, &self.maj),
        ]
    }
}

// ---------------------------------------------------------------------------------------------
// Structures (les mêmes dans les deux tranches)

/// Tables virtuelles des messages : deux destructeurs, texte, écriture, lecture, traitement.
const V_ECRIRE: usize = 0x18;
const V_LIRE: usize = 0x20;
const V_TRAITER: usize = 0x28;
const TAILLE_CONTROLE: usize = 0x68;
const C_JOUEUR: usize = 0x28;
const C_TEST: usize = 0x39;
const C_TABLE: usize = 0x40;
const C_SEAUX: usize = 0x48;
const C_NB_SEAUX: usize = 0x50;
const C_LIGNES: usize = 0x54;
const N_HACHAGE: usize = 0x08;
const N_SUIVANT: usize = 0x28;
const PARTIES: [usize; 5] = [0x40, 0x68, 0x90, 0xe0, 0x108];
const I_FIN: usize = 0x130;
const G_SESSION: usize = 0x08;
const G_SEAUX: usize = 0x18;
const G_NB_SEAUX: usize = 0x20;
const G_DEMANDE: usize = 0x38;
const G_FILE: usize = 0x40;
const G_COMPTE: usize = 0x50;
const S_ENVOYER: usize = 0xa8;
const S_ENVOYER_A_TOUS: usize = 0xc0;
const S_MAJ: usize = 0xd8;
const S_LOCAL: usize = 0x150;
const S_HOTE: usize = 0x158;
const S_JOUEUR: usize = 0x160;
const S_EST_HOTE: usize = 0x1c8;
const J_A_REPONDU: usize = 0x23;
const F_ECRIRE: usize = 0x28;
const F_LIRE: usize = 0x38;
const F_GARDE: usize = 0x48;
/// Descripteur d'une lecture : position (-1 sur 32 bits : la position courante), taille, 0x10, puis
/// trois mots nuls (pas de rappel).
type Descripteur = [u64; 6];
const fn descripteur(n: usize) -> Descripteur {
    [0xffff_ffff, n as u64, 0x10, 0, 0, 0]
}

// ---------------------------------------------------------------------------------------------
// État

/// Adresses en mémoire, posées par `installer`.
struct Adresses {
    controle_detruire: Fn1,
    controle_ecrire: Fn2,
    constructeur: Constructeur,
    entete_ecrire: Fn2,
    entete_lire: Fn2,
    table_lire: Fn2,
    inst_ecrire: Fn2,
    inst_traiter: Fn2,
    parties_lire: [Fn2; 5],
    demande: Demande,
    gestionnaire: GestionnaireDuJeu,
    effacer: Effacer,
    session: SessionDe,
    hachage: Hachage,
    global_synchro: usize,
    global_reseau: usize,
}

static ADR: Mutex<Option<&'static Adresses>> = Mutex::new(None);
static POSES: AtomicBool = AtomicBool::new(false);
static COMPACT: AtomicBool = AtomicBool::new(true);
static COMPRESSE: AtomicBool = AtomicBool::new(true);
/// Joueurs équipés (`partie.lua`).
static EQUIPES: AtomicU64 = AtomicU64::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 2000;
static N_ENVOIS: AtomicU32 = AtomicU32::new(0);
static N_EGALES: AtomicU32 = AtomicU32::new(0);
static N_COMPRESSEES: AtomicU32 = AtomicU32::new(0);
/// Ce que les cases tenaient à la pose : traitement du contrôle, mise à jour de la session.
static SUITE_TRAITEMENT: AtomicUsize = AtomicUsize::new(0);
static SUITE_MAJ: AtomicUsize = AtomicUsize::new(0);

fn adr() -> Option<&'static Adresses> {
    *ADR.lock().unwrap_or_else(|e| e.into_inner())
}

fn journal(msg: &str) {
    let n = LOGS.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LOGS {
        log(msg);
    } else if n == MAX_LOGS {
        log("compact sync: log limit reached");
    }
}

thread_local! {
    /// Joueur auquel le gestionnaire de l'hôte répond (pendant l'appel d'origine), ou -1.
    static CIBLE: Cell<i32> = const { Cell::new(-1) };
    /// Profondeur des parcours de la file en cours sur ce thread (la veille n'en lance pas dedans).
    static PARCOURS: Cell<u32> = const { Cell::new(0) };
    /// Pendant l'appel d'origine : la table comparée est celle que l'hôte a comparée en dernier pour ce
    /// joueur (voir [`table_deja_comparee`]).
    static REPETEE: Cell<bool> = const { Cell::new(false) };
}

/// Pour `sync_notes`, pendant la comparaison d'un contrôle par l'hôte : la table est la même que la
/// dernière comparée pour ce joueur, et `resynchro_volume` ne doit pas la compter une seconde fois.
pub fn table_deja_comparee() -> bool {
    REPETEE.with(|r| r.get())
}

static ETAT: Mutex<Option<Etat>> = Mutex::new(None);

fn etat<R>(f: impl FnOnce(&mut Etat) -> R) -> R {
    let mut g = ETAT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Etat::default))
}

// ---------------------------------------------------------------------------------------------
// Mémoire et appels du jeu

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

unsafe fn methode<F: Copy>(objet: usize, entree: usize) -> F {
    std::mem::transmute_copy(&rd::<usize>(rd::<usize>(objet) + entree))
}

type Fn1 = unsafe extern "C-unwind" fn(usize);
type Fn1Usize = unsafe extern "C-unwind" fn(usize) -> usize;
type Fn2 = unsafe extern "C-unwind" fn(usize, usize);
type GestionnaireDuJeu = unsafe extern "C-unwind" fn(usize, usize) -> u64;
type Hachage = unsafe extern "C-unwind" fn(usize) -> u32;
type Constructeur = unsafe extern "C-unwind" fn(usize, u32);
type Demande = unsafe extern "C-unwind" fn(usize, i32, u32);
type Effacer = unsafe extern "C-unwind" fn(usize, usize) -> usize;
type SessionDe = unsafe extern "C-unwind" fn(usize, u32) -> usize;
type Envoyer = unsafe extern "C-unwind" fn(usize, usize, i32, u32) -> usize;
type EnvoyerATous = unsafe extern "C-unwind" fn(usize, usize, u32, u32) -> usize;
type Maj = unsafe extern "C-unwind" fn(usize, f32) -> usize;
type Ecrire = unsafe extern "C-unwind" fn(usize, *const u8, usize) -> usize;
type Lire = unsafe extern "C-unwind" fn(usize, *mut u64, *mut u8, usize) -> usize;

/// La session du gestionnaire de synchro, comme le jeu la retrouve.
unsafe fn session(a: &Adresses) -> Option<usize> {
    let (synchro, reseau) = (rd::<usize>(a.global_synchro), rd::<usize>(a.global_reseau));
    if synchro == 0 || reseau == 0 {
        return None;
    }
    let s = (a.session)(reseau, rd::<u32>(synchro + G_SESSION));
    (s != 0).then_some(s)
}

/// Un booléen du jeu : seul l'octet bas compte.
unsafe fn est_hote(session: usize) -> bool {
    methode::<unsafe extern "C-unwind" fn(usize) -> u8>(session, S_EST_HOTE)(session) != 0
}

unsafe fn joueur_hote(session: usize) -> i32 {
    methode::<unsafe extern "C-unwind" fn(usize) -> i32>(session, S_HOTE)(session)
}

unsafe fn joueur_local(session: usize) -> i32 {
    methode::<unsafe extern "C-unwind" fn(usize) -> i32>(session, S_LOCAL)(session)
}

fn equipe(joueur: i32) -> bool {
    (0..64).contains(&joueur)
        && EQUIPES.load(Ordering::Relaxed) & (1 << joueur) != 0
        && super::pol::BgdPolActifs() != 0
        && super::absent::BgdPartieReseau() != 0
}

/// Écriture et lecture directes sur un flux du jeu.
unsafe fn ecrire(flux: usize, octets: &[u8]) {
    if !octets.is_empty() {
        methode::<Ecrire>(flux, F_ECRIRE)(flux, octets.as_ptr(), octets.len());
    }
}

/// Comme le jeu : le descripteur, puis la garde. Une lecture au-delà de la fin laisse le reste de la
/// destination tel quel.
unsafe fn lire(flux: usize, dest: *mut u8, n: usize) {
    let mut desc = descripteur(n);
    methode::<Lire>(flux, F_LIRE)(flux, desc.as_mut_ptr(), dest, n);
    methode::<Fn1>(flux, F_GARDE)(flux);
}

// ---------------------------------------------------------------------------------------------
// Flux de ce module, passés aux fonctions du jeu : un écrivain en mémoire, un lecteur en mémoire,
// et un lecteur qui rend d'abord des octets déjà lus puis lit le flux du jeu. Le jeu n'y appelle que
// écrire, lire et la garde ; toute autre entrée marque le flux en échec et rend 0.

#[repr(C)]
struct TableFlux {
    avant: [Fn1Usize; 5],
    ecrire: Ecrire,
    entre: Fn1Usize,
    lire: Lire,
    entre2: Fn1Usize,
    garde: Fn1Usize,
    apres: [Fn1Usize; 22],
}

enum Genre {
    Ecrivain(Vec<u8>),
    Lecteur { octets: *const u8, longueur: usize, position: usize },
    Repris { octets: [u8; 4], position: usize, flux: usize },
}

#[repr(C)]
struct Flux {
    vtable: &'static TableFlux,
    echec: bool,
    genre: Genre,
}

static TABLE_FLUX: TableFlux = TableFlux {
    avant: [inconnue as Fn1Usize; 5],
    ecrire: flux_ecrire,
    entre: inconnue,
    lire: flux_lire,
    entre2: inconnue,
    garde: flux_garde,
    apres: [inconnue as Fn1Usize; 22],
};

impl Flux {
    fn ecrivain() -> Flux {
        Flux { vtable: &TABLE_FLUX, echec: false, genre: Genre::Ecrivain(Vec::new()) }
    }
    fn lecteur(octets: &[u8]) -> Flux {
        Flux { vtable: &TABLE_FLUX, echec: false, genre: Genre::Lecteur { octets: octets.as_ptr(), longueur: octets.len(), position: 0 } }
    }
    fn repris(octets: [u8; 4], flux: usize) -> Flux {
        Flux { vtable: &TABLE_FLUX, echec: false, genre: Genre::Repris { octets, position: 0, flux } }
    }
    fn adresse(&mut self) -> usize {
        self as *mut Flux as usize
    }
    /// Lecteur en mémoire lu en entier, sans échec.
    fn lu_en_entier(&self) -> bool {
        matches!(self.genre, Genre::Lecteur { longueur, position, .. } if !self.echec && position == longueur)
    }
}

unsafe extern "C-unwind" fn inconnue(flux: usize) -> usize {
    (*(flux as *mut Flux)).echec = true;
    0
}

/// Rend 0 (écrit), comme le flux du jeu, ou 1.
unsafe extern "C-unwind" fn flux_ecrire(flux: usize, octets: *const u8, n: usize) -> usize {
    let f = &mut *(flux as *mut Flux);
    match &mut f.genre {
        Genre::Ecrivain(_) if n == 0 => 0,
        Genre::Ecrivain(v) if !octets.is_null() => {
            v.extend_from_slice(std::slice::from_raw_parts(octets, n));
            0
        }
        _ => {
            f.echec = true;
            1
        }
    }
}

unsafe extern "C-unwind" fn flux_lire(flux: usize, desc: *mut u64, dest: *mut u8, n: usize) -> usize {
    let f = &mut *(flux as *mut Flux);
    if dest.is_null() && n > 0 {
        f.echec = true;
        return 0;
    }
    match &mut f.genre {
        Genre::Lecteur { octets, longueur, position } => {
            if *longueur - *position < n {
                f.echec = true;
                return 0;
            }
            std::ptr::copy_nonoverlapping(octets.add(*position), dest, n);
            *position += n;
            n
        }
        Genre::Repris { octets, position, flux } => {
            let k = (octets.len() - *position).min(n);
            std::ptr::copy_nonoverlapping(octets.as_ptr().add(*position), dest, k);
            *position += k;
            if n > k {
                // Le reste au flux du jeu, avec un descripteur à sa taille.
                let mut d = if desc.is_null() { descripteur(0) } else { std::ptr::read_unaligned(desc as *const Descripteur) };
                d[1] = (n - k) as u64;
                methode::<Lire>(*flux, F_LIRE)(*flux, d.as_mut_ptr(), dest.add(k), n - k);
            }
            n
        }
        Genre::Ecrivain(_) => {
            f.echec = true;
            0
        }
    }
}

unsafe extern "C-unwind" fn flux_garde(flux: usize) -> usize {
    let f = &*(flux as *const Flux);
    if let Genre::Repris { flux, .. } = f.genre {
        methode::<Fn1>(flux, F_GARDE)(flux);
    }
    0
}

/// Ce que `ecriture` (message, flux) écrit, ou None si elle appelle autre chose du flux.
unsafe fn capturer(ecriture: Fn2, msg: usize) -> Option<Vec<u8>> {
    let mut c = Flux::ecrivain();
    ecriture(msg, c.adresse());
    match std::mem::replace(&mut c.genre, Genre::Ecrivain(Vec::new())) {
        Genre::Ecrivain(v) if !c.echec => Some(v),
        _ => None,
    }
}

/// Ce que `ecriture` écrit après l'en-tête du message.
unsafe fn capturer_corps(a: &Adresses, ecriture: Fn2, msg: usize) -> Option<Vec<u8>> {
    let tete = capturer(a.entete_ecrire, msg)?;
    let mut tout = capturer(ecriture, msg)?;
    tout.starts_with(&tete).then(|| tout.split_off(tete.len()))
}

// ---------------------------------------------------------------------------------------------
// Tables de contrôle en mémoire

/// Identifiant local de l'empreinte d'un message dont la table n'a que la ligne témoin. Tous les seaux
/// sont regardés : la table n'a qu'une ligne, et son rangement ne regarde pas ce module.
unsafe fn temoin(msg: usize) -> Option<u32> {
    if rd::<u32>(msg + C_LIGNES) != 1 {
        return None;
    }
    let (seaux, n) = (rd::<usize>(msg + C_SEAUX), rd::<u32>(msg + C_NB_SEAUX) as usize);
    if seaux == 0 {
        return None;
    }
    for i in 0..n {
        let mut p = rd::<usize>(seaux + 8 * i);
        while p != 0 {
            if rd::<u64>(p) == TEMOIN {
                return Some(rd::<u32>(p + N_HACHAGE));
            }
            p = rd::<usize>(p + N_SUIVANT);
        }
    }
    None
}

/// Remplit la table d'un message avec ces lignes, par la lecture du jeu.
unsafe fn remplir(a: &Adresses, table: usize, lignes: &[Ligne]) -> bool {
    let octets = regle::ecrire_table(lignes);
    let mut f = Flux::lecteur(&octets);
    (a.table_lire)(f.adresse(), table);
    f.lu_en_entier()
}

/// La table d'un message au format du jeu : ce que l'écriture d'origine met après l'en-tête et testSync.
unsafe fn table_brute(a: &Adresses, msg: usize) -> Option<Vec<u8>> {
    let mut corps = capturer_corps(a, a.controle_ecrire, msg)?;
    (corps.first() == Some(&rd::<u8>(msg + C_TEST))).then(|| corps.split_off(1))
}

/// Empreinte de la table entière d'un message (format du jeu), calculée comme le client la calcule
/// pour l'envoyer.
unsafe fn empreinte_table(a: &Adresses, msg: usize) -> Option<[u8; 32]> {
    let lignes = regle::lire_table(&table_brute(a, msg)?)?;
    Some(regle::empreinte(&regle::paires(&lignes)))
}

/// Paires (clé, hachage) des archives inscrites chez l'hôte, triées par clé. Gardées tant que la
/// génération de `cache_synchro` ne change pas.
unsafe fn paires_hote(a: &Adresses, mgr: usize) -> Option<Arc<Vec<(u64, u32)>>> {
    let avant = generation_suivie();
    if let Some(g) = avant {
        if let Some(p) = etat(|e| e.paires.as_ref().filter(|(h, _)| *h == g).map(|(_, p)| p.clone())) {
            return Some(p);
        }
    }
    let (seaux, n) = (rd::<usize>(mgr + G_SEAUX), rd::<u32>(mgr + G_NB_SEAUX) as usize);
    if seaux == 0 || n == 0 || n > 1 << 24 {
        return None;
    }
    let mut paires = Vec::new();
    for i in 0..n {
        let mut p = rd::<usize>(seaux + 8 * i);
        while p != 0 {
            let archive = rd::<usize>(p + 8);
            if archive != 0 {
                paires.push((rd::<u64>(p), (a.hachage)(archive)));
            }
            p = rd::<usize>(p + 0x10);
            if paires.len() > regle::MAX_LIGNES {
                return None;
            }
        }
    }
    paires.sort_unstable();
    paires.dedup_by_key(|p| p.0);
    let paires = Arc::new(paires);
    if let (Some(g), true) = (avant, generation_suivie() == avant) {
        etat(|e| e.paires = Some((g, paires.clone())));
    }
    Some(paires)
}

// ---------------------------------------------------------------------------------------------
// Envoi d'une trame

/// Un tampon nul pour un message du jeu (celui-ci n'en écrit qu'une partie).
#[repr(C, align(16))]
struct Tampon<const N: usize>([u8; N]);

/// Construit un `NetGameSyncCheck`, l'envoie à `joueur` avec ces octets à la place de sa table, et
/// le détruit. Le jeu sérialise pendant l'envoi.
unsafe fn envoyer(a: &Adresses, session: usize, joueur: i32, test: u8, octets: Vec<u8>, quoi: &str) {
    let mut tampon = Box::new(Tampon([0u8; TAILLE_CONTROLE + 8]));
    let msg = tampon.0.as_mut_ptr() as usize;
    (a.constructeur)(msg, test as u32);
    etat(|e| e.sortants.insert(msg, octets));
    methode::<Envoyer>(session, S_ENVOYER)(session, msg, joueur, 1);
    if etat(|e| e.sortants.remove(&msg)).is_some() {
        journal(&format!("compact sync: {quoi} to player {joueur} was not written during the send"));
    }
    (a.controle_detruire)(msg);
}

unsafe fn envoyer_trame(a: &Adresses, session: usize, joueur: i32, t: &Trame) {
    envoyer(a, session, joueur, 0, t.octets(), t.nom());
}

// ---------------------------------------------------------------------------------------------
// Détours du contrôle

/// En-tête et testSync, comme le jeu, puis ces octets à la place de la table.
unsafe fn ecrire_a_la_place(a: &Adresses, msg: usize, flux: usize, octets: &[u8]) {
    (a.entete_ecrire)(msg, flux);
    ecrire(flux, std::slice::from_raw_parts((msg + C_TEST) as *const u8, 1));
    ecrire(flux, octets);
}

/// Écriture de `NetGameSyncCheck` (entrée de sa table virtuelle).
unsafe extern "C-unwind" fn ecrire_controle(msg: usize, flux: usize) {
    let Some(a) = adr() else { return };
    if let Some(octets) = etat(|e| e.sortants.remove(&msg)) {
        return ecrire_a_la_place(a, msg, flux, &octets);
    }
    // Client, réglage actif, hôte équipé.
    let hote = match session(a) {
        Some(s) if COMPACT.load(Ordering::Relaxed) && !est_hote(s) => joueur_hote(s),
        _ => -1,
    };
    if !equipe(hote) {
        return (a.controle_ecrire)(msg, flux);
    }
    let Some(brut) = table_brute(a, msg) else { return (a.controle_ecrire)(msg, flux) };
    let Some(lignes) = regle::lire_table(&brut) else {
        journal("compact sync: own check table not understood, sent as is");
        return ecrire_a_la_place(a, msg, flux, &brut);
    };
    let id = nouvel_id();
    let octets = echange::trame_empreinte(id, &lignes).octets();
    if souvent(&N_ENVOIS) {
        journal(&format!("compact sync: check {id:016x} sent as a digest to host {hote}: {} rows, {} bytes instead of {}", lignes.len(), octets.len(), brut.len()));
    }
    etat(|e| e.garder(Envoi { id, test: rd::<u8>(msg + C_TEST), lignes, brut }));
    ecrire_a_la_place(a, msg, flux, &octets)
}

/// Lecture de `NetGameSyncCheck` (entrée de sa table virtuelle) : en-tête et testSync comme le jeu,
/// puis une trame de ce module ou la table.
unsafe extern "C-unwind" fn lire_controle(msg: usize, flux: usize) {
    let Some(a) = adr() else { return };
    let table = msg + C_TABLE;
    etat(|e| e.entrants.remove(&msg));
    (a.entete_lire)(msg, flux);
    lire(flux, (msg + C_TEST) as *mut u8, 1);
    let mut tete = [0u8; 4];
    lire(flux, tete.as_mut_ptr(), 4);
    if u32::from_le_bytes(tete) != regle::MAGIC_CONTROLE {
        let mut f = Flux::repris(tete, flux);
        (a.table_lire)(f.adresse(), table);
        if f.echec {
            journal("compact sync: check table read through an unexpected stream entry");
        }
        return;
    }
    let mut n = [0u8; 4];
    lire(flux, n.as_mut_ptr(), 4);
    let n = u32::from_le_bytes(n) as usize;
    let trame = if n == 0 || n > regle::MAX_TRAME {
        None
    } else {
        let mut corps = vec![0u8; n];
        lire(flux, corps.as_mut_ptr(), n);
        Trame::lire(&corps)
    };
    match trame {
        Some(Trame::Empreinte { id, lignes, empreinte, nulles }) => {
            let local = etat(|e| e.inscrire(id, lignes, empreinte, nulles));
            remplir(a, table, &[Ligne { cle: TEMOIN, hachage: local, vars: Vec::new() }]);
        }
        Some(t) => {
            etat(|e| e.entrants.insert(msg, Entrant::Trame(t)));
        }
        None => {
            etat(|e| e.entrants.insert(msg, Entrant::Illisible));
        }
    }
}

/// Traitement de `NetGameSyncCheck` (entrée de sa table virtuelle) : les trames de ce module y
/// sont traitées et s'arrêtent là.
unsafe extern "C-unwind" fn traiter_controle(msg: usize, session: usize) {
    let suite: Fn2 = std::mem::transmute(SUITE_TRAITEMENT.load(Ordering::Relaxed));
    let Some(a) = adr() else { return suite(msg, session) };
    let entrant = etat(|e| e.entrants.remove(&msg));
    let joueur = rd::<i32>(msg + C_JOUEUR);
    match entrant {
        None => {
            // Une empreinte n'a de sens que chez l'hôte.
            if session != 0 && !est_hote(session) {
                if let Some(local) = temoin(msg) {
                    etat(|e| e.recues.remove(&local));
                    journal(&format!("compact sync: digest from player {joueur} received while not host, dropped"));
                    return;
                }
            }
            suite(msg, session)
        }
        Some(Entrant::Illisible) => {
            journal(&format!("compact sync: unreadable frame from player {joueur}"));
            if session != 0 && est_hote(session) {
                // Peut-être la réponse attendue : les échanges en cours de ce joueur sont abandonnés.
                let abandons = etat(|e| e.abandonner(joueur));
                envoyer_trame(a, session, joueur, &Trame::DemandeComplete { id: 0 });
                if abandons > 0 {
                    parcourir(a);
                }
            }
        }
        Some(Entrant::Trame(t)) if session != 0 => {
            if est_hote(session) {
                trame_hote(a, session, joueur, t)
            } else {
                trame_client(a, session, joueur, t)
            }
        }
        Some(Entrant::Trame(_)) => {}
    }
}

/// Client : une demande de l'hôte.
unsafe fn trame_client(a: &Adresses, session: usize, hote: i32, t: Trame) {
    if hote != joueur_hote(session) {
        journal(&format!("compact sync: {} from player {hote}, who is not the host, ignored", t.nom()));
        return;
    }
    let id = t.id();
    match etat(|e| e.repondre(&t)) {
        Some((test, octets, quoi)) => {
            journal(&format!("compact sync: host asked for check {id:016x}: {quoi}, {} bytes", octets.len()));
            envoyer(a, session, hote, test, octets, quoi);
        }
        // Jamais muet : l'hôte attend cette réponse pour sortir le contrôle de sa file.
        None => {
            journal(&format!("compact sync: {} for check {id:016x}, which is no longer kept: host told", t.nom()));
            envoyer_trame(a, session, hote, &Trame::NonGarde { id });
        }
    }
}

/// Hôte : une réponse d'un client à une demande de ce module.
unsafe fn trame_hote(a: &Adresses, session: usize, joueur: i32, t: Trame) {
    let (id, nom) = (t.id(), t.nom());
    // None : rien en cours pour cette trame. Terminé : table prête ou échange abandonné, le contrôle en
    // file peut en sortir.
    let Some(Reponse { demande, note, termine, differences }) = etat(|e| e.recevoir(joueur, t)) else {
        journal(&format!("compact sync: {nom} from player {joueur} for an unknown check {id:016x}"));
        return;
    };
    if let Some(n) = note {
        journal(&format!("compact sync: player {joueur}, check {id:016x}: {n}"));
    }
    if !differences.is_empty() {
        let mgr = rd::<usize>(a.global_synchro);
        let name = |key| (mgr != 0).then(|| super::archives::inscrite(mgr, key)).flatten().and_then(|x| super::archives::type_de(x));
        journal(&format!("compact sync: player {joueur}, check {id:016x}: differs in {}", echange::named(&differences, name)));
    }
    if let Some(d) = demande {
        if matches!(d, Trame::DemandeComplete { .. }) {
            journal(&format!("compact sync: player {joueur}, check {id:016x}: full table requested"));
        }
        envoyer_trame(a, session, joueur, &d);
    }
    if termine {
        parcourir(a);
    }
}

/// Reprend le parcours de la file du gestionnaire, comme à l'arrivée d'un contrôle : le jeu ne la
/// reparcourt pas de lui-même. Le parcours du jeu est en ligne dans ses appelants : même boucle ici
/// (le gestionnaire à son entrée, donc avec tous ses détours ; un message traité est retiré). Hors de
/// tout verrou de ce module : le parcours rappelle `gestionnaire`.
unsafe fn parcourir(a: &Adresses) {
    let mgr = rd::<usize>(a.global_synchro);
    if session(a).is_none() || rd::<u32>(mgr + G_COMPTE) == 0 {
        return;
    }
    PARCOURS.with(|p| p.set(p.get() + 1));
    let mut msg = rd::<usize>(mgr + G_FILE);
    loop {
        // Un booléen : l'octet bas.
        if (a.gestionnaire)(mgr, msg) as u8 == 0 {
            msg += TAILLE_CONTROLE;
        } else {
            msg = (a.effacer)(mgr + G_FILE, msg);
        }
        if msg == rd::<usize>(mgr + G_FILE) + TAILLE_CONTROLE * rd::<u32>(mgr + G_COMPTE) as usize {
            break;
        }
    }
    PARCOURS.with(|p| p.set(p.get() - 1));
}

// ---------------------------------------------------------------------------------------------
// Veille de l'hôte

/// Un échange attend : la prochaine veille.
static VEILLE: AtomicBool = AtomicBool::new(false);
static PROCHAINE: Mutex<Option<Instant>> = Mutex::new(None);

fn prochaine_veille() -> Instant {
    Instant::now() + Duration::from_millis(VEILLE_MS as u64)
}

/// Hôte, un échange commence : la mise à jour de la session veille, chaque seconde.
fn armer_veille() {
    let mut p = PROCHAINE.lock().unwrap_or_else(|e| e.into_inner());
    if p.is_none() {
        *p = Some(prochaine_veille());
    }
    VEILLE.store(true, Ordering::Relaxed);
}

/// Mise à jour de la session, à chaque image (case + 0xd8 des deux classes de session). La session peut
/// avoir été fermée pendant l'appel : elle n'est plus touchée après.
unsafe extern "C-unwind" fn maj_session(session: usize, dt: f32) -> usize {
    let suite: Maj = std::mem::transmute(SUITE_MAJ.load(Ordering::Relaxed));
    let r = suite(session, dt);
    if VEILLE.load(Ordering::Relaxed) {
        veille();
    }
    r
}

/// Chaque seconde tant qu'un échange attend une réponse : passé `DELAI`, relance le parcours de la
/// file, où le gestionnaire demande la table entière. S'arrête quand plus rien n'attend, ou quand
/// cette machine n'est plus l'hôte (ses échanges ne peuvent plus aboutir).
unsafe fn veille() {
    // Jamais au milieu d'un parcours de la file (une mise à jour imbriquée).
    if PARCOURS.with(|p| p.get()) > 0 {
        return;
    }
    {
        let mut p = PROCHAINE.lock().unwrap_or_else(|e| e.into_inner());
        if p.is_some_and(|t| Instant::now() < t) {
            return;
        }
        *p = Some(prochaine_veille());
    }
    let arreter = || {
        *PROCHAINE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        VEILLE.store(false, Ordering::Relaxed);
    };
    let Some(a) = adr() else { return arreter() };
    let (attente, depasse) = etat(|e| e.attentes());
    if attente == 0 {
        return arreter();
    }
    if !session(a).is_some_and(|s| est_hote(s)) {
        etat(|e| e.recues.retain(|_, r| !en_attente(r)));
        journal(&format!("compact sync: no longer host, {attente} exchange(s) dropped"));
        return arreter();
    }
    if depasse > 0 {
        parcourir(a);
    }
}

// ---------------------------------------------------------------------------------------------
// Gestionnaire de l'hôte

/// Appelé par le détour du gestionnaire de l'hôte (macos_sync_notes.rs) : une empreinte y est comparée.
/// `suite` : les notes, la réparation convergente, puis le gestionnaire du jeu.
pub unsafe fn gestionnaire(mgr: usize, msg: usize, suite: unsafe fn(usize, usize) -> u64) -> u64 {
    if !POSES.load(Ordering::Relaxed) {
        return suite(mgr, msg);
    }
    PARCOURS.with(|p| p.set(p.get() + 1));
    let r = comparer(mgr, msg, suite);
    PARCOURS.with(|p| p.set(p.get() - 1));
    r
}

unsafe fn comparer(mgr: usize, msg: usize, suite: unsafe fn(usize, usize) -> u64) -> u64 {
    let joueur = if msg == 0 { -1 } else { rd::<i32>(msg + C_JOUEUR) };
    // `empreinte` : celle de la table passée à la comparaison, quand on la connaît.
    let appel = |mgr: usize, msg: usize, empreinte: Option<[u8; 32]>| -> u64 {
        let deja = empreinte.is_some_and(|x| etat(|e| e.comparees.deja(joueur, &x)));
        let avant = CIBLE.with(|c| c.replace(joueur));
        let avant_repetee = REPETEE.with(|c| c.replace(deja));
        let r = suite(mgr, msg);
        REPETEE.with(|c| c.set(avant_repetee));
        CIBLE.with(|c| c.set(avant));
        if let (Some(x), true) = (empreinte, r as u8 != 0) {
            etat(|e| e.comparees.noter(joueur, x));
        }
        r
    };
    let (Some(a), Some(local)) = (adr(), if msg == 0 { None } else { temoin(msg) }) else {
        // Une table entière. D'un joueur de la liste, ce peut être la réponse à une demande de table
        // de ce module : son empreinte dit si c'est l'état déjà comparé.
        let empreinte = match adr() {
            Some(a) if msg != 0 && rd::<u8>(msg + C_TEST) == 0 && equipe(joueur) => empreinte_table(a, msg),
            _ => None,
        };
        return appel(mgr, msg, empreinte);
    };
    let Some(session) = session(a) else { return 0 };
    if !est_hote(session) {
        return 0;
    }
    // Le test du jeu : un contrôle de test, ou l'hôte a lui-même répondu à la ronde de synchro ;
    // sinon le contrôle reste en file.
    let local_np = methode::<unsafe extern "C-unwind" fn(usize, i32) -> usize>(session, S_JOUEUR)(session, joueur_local(session));
    if rd::<u8>(msg + C_TEST) == 0 && (local_np == 0 || rd::<u8>(local_np + J_A_REPONDU) == 0) {
        return 0;
    }
    match etat(|e| e.juger(joueur, local)) {
        Suite::Inconnue => {
            journal(&format!("compact sync: player {joueur}: digest no longer known, full table requested"));
            envoyer_trame(a, session, joueur, &Trame::DemandeComplete { id: 0 });
            1
        }
        Suite::Attendre => 0,
        Suite::Retirer => 1,
        Suite::Delai(id) => {
            journal(&format!("compact sync: player {joueur}, check {id:016x}: no answer for {} s, full table requested", DELAI.as_secs()));
            envoyer_trame(a, session, joueur, &Trame::DemandeComplete { id });
            1
        }
        Suite::Passer(id, empreinte, lignes) => {
            if remplir(a, msg + C_TABLE, &lignes) {
                journal(&format!("compact sync: player {joueur}: rebuilt table handed to the game's comparison ({} rows)", lignes.len()));
                appel(mgr, msg, Some(empreinte))
            } else {
                // La lecture du jeu vide la table d'abord : une table partielle ferait croire à
                // l'hôte que des archives manquent chez le client. Comme pour la même empreinte.
                journal(&format!("compact sync: player {joueur}, check {id:016x}: rebuilt table not taken by the game's reader, full table requested"));
                envoyer_trame(a, session, joueur, &Trame::DemandeComplete { id });
                1
            }
        }
        Suite::Comparer => {
            super::loyaute::before_digest(mgr, joueur);
            let Some(hote) = paires_hote(a, mgr) else {
                journal("compact sync: host archives not readable, full table requested");
                let id = etat(|e| e.recues.remove(&local).map(|r| r.id)).unwrap_or(0);
                envoyer_trame(a, session, joueur, &Trame::DemandeComplete { id });
                return 1;
            };
            let Some((meme, id, n, empreinte)) = etat(|e| e.comparer(local, &hote)) else { return 0 };
            if meme {
                match etat(|e| e.table_egale(local, &hote)) {
                    Some(l) if remplir(a, msg + C_TABLE, &l) => {
                        if souvent(&N_EGALES) {
                            journal(&format!("compact sync: player {joueur}, check {id:016x}: same digest ({n} rows), table rebuilt"));
                        }
                        appel(mgr, msg, Some(empreinte))
                    }
                    _ => {
                        journal(&format!("compact sync: player {joueur}, check {id:016x}: same digest but table not rebuilt, full table requested"));
                        envoyer_trame(a, session, joueur, &Trame::DemandeComplete { id });
                        1
                    }
                }
            } else {
                journal(&format!("compact sync: player {joueur}, check {id:016x}: digest differs ({n} rows, host {}), sketch requested", hote.len()));
                let demande = etat(|e| e.demander_esquisse(local, id, &hote));
                envoyer_trame(a, session, joueur, &demande);
                armer_veille();
                0
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Détours de l'instantané

/// Écriture de `NetSyncSnapshot` : en-tête et deux octets de fin comme le jeu, les parties compressées.
unsafe extern "C-unwind" fn ecrire_instantane(msg: usize, flux: usize) {
    let Some(a) = adr() else { return };
    let joueur = CIBLE.with(|c| c.get());
    if !COMPRESSE.load(Ordering::Relaxed) || !equipe(joueur) {
        return (a.inst_ecrire)(msg, flux);
    }
    let fin = std::slice::from_raw_parts((msg + I_FIN) as *const u8, 2);
    let brut = match capturer_corps(a, a.inst_ecrire, msg) {
        Some(mut b) if b.ends_with(fin) => {
            b.truncate(b.len() - 2);
            b
        }
        // Rien n'est encore écrit : le message du jeu.
        _ => return (a.inst_ecrire)(msg, flux),
    };
    (a.entete_ecrire)(msg, flux);
    if let Some(t) = regle::compresser_instantane(&brut) {
        if souvent(&N_COMPRESSEES) {
            journal(&format!("compact sync: repair to player {joueur} compressed, {} bytes instead of {}", t.len(), brut.len()));
        }
        ecrire(flux, &t);
    } else {
        ecrire(flux, &brut);
    }
    ecrire(flux, fin);
}

unsafe extern "C-unwind" fn lire_instantane(msg: usize, flux: usize) {
    let Some(a) = adr() else { return };
    etat(|e| e.rejetes.remove(&msg));
    (a.entete_lire)(msg, flux);
    let mut tete = [0u8; 4];
    lire(flux, tete.as_mut_ptr(), 4);
    let lire_parties = |f: &mut Flux| {
        for (partie, k) in a.parties_lire.iter().zip(PARTIES) {
            partie(f.adresse(), msg + k);
        }
    };
    let bon = if u32::from_le_bytes(tete) == regle::MAGIC_INSTANTANE {
        let mut e = [0u8; regle::ENTETE_INSTANTANE];
        lire(flux, e.as_mut_ptr(), e.len());
        match regle::entete_instantane(&e) {
            None => Err("sizes out of range".to_string()),
            Some((brut, comp, sha)) => {
                let mut c = vec![0u8; comp];
                lire(flux, c.as_mut_ptr(), comp);
                match regle::decompresser_instantane(brut, &sha, &c) {
                    None => Err(format!("{comp} bytes do not inflate to {brut} bytes of the announced digest")),
                    Some(parties) => {
                        let mut f = Flux::lecteur(&parties);
                        lire_parties(&mut f);
                        if f.lu_en_entier() {
                            Ok(())
                        } else {
                            Err("parts not read exactly".to_string())
                        }
                    }
                }
            }
        }
    } else {
        let mut f = Flux::repris(tete, flux);
        lire_parties(&mut f);
        if f.echec {
            Err("parts read through an unexpected stream entry".to_string())
        } else {
            Ok(())
        }
    };
    lire(flux, (msg + I_FIN) as *mut u8, 1);
    lire(flux, (msg + I_FIN + 1) as *mut u8, 1);
    if let Err(pourquoi) = bon {
        journal(&format!("compact sync: compressed repair rejected ({pourquoi}), a full snapshot will be requested"));
        etat(|e| e.rejetes.insert(msg));
    }
}

unsafe extern "C-unwind" fn traiter_instantane(msg: usize, session: usize) {
    let Some(a) = adr() else { return };
    if etat(|e| e.rejetes.remove(&msg)) {
        if demander_complet(a) {
            journal("compact sync: rejected repair not applied, full snapshot requested");
        }
        return;
    }
    (a.inst_traiter)(msg, session)
}

/// La demande d'un instantané complet, comme le jeu quand une réparation ne passe pas : la marque du
/// gestionnaire, puis le message envoyé par la session. Il ne tient aucune mémoire, le jeu ne le
/// détruit pas non plus.
unsafe fn demander_complet(a: &Adresses) -> bool {
    let mgr = rd::<usize>(a.global_synchro);
    let Some(session) = session(a) else { return false };
    std::ptr::write((mgr + G_DEMANDE) as *mut u8, 1);
    let mut tampon = Tampon([0u8; 0x100]);
    let msg = tampon.0.as_mut_ptr() as usize;
    (a.demande)(msg, joueur_local(session), 0);
    methode::<EnvoyerATous>(session, S_ENVOYER_A_TOUS)(session, msg, 1, 0);
    true
}

// ---------------------------------------------------------------------------------------------
// Lua, partie, version annoncée

/// `Civ6Proxy_SynchroCompacte(ids)` (partie.lua) : "1,3,5", les joueurs équipés, ou "".
unsafe extern "C-unwind" fn lua_joueurs(l: *mut c_void) -> c_int {
    let ids = argument_n(l, 1);
    let m = regle::masque_joueurs(&ids);
    if EQUIPES.swap(m, Ordering::Relaxed) != m {
        log(&format!("compact sync: equipped players [{ids}]"));
    }
    0
}

/// `Civ6Proxy_MacSynchroCompacteProtocole()` → le protocole de ces trames, 0 si les détours ne sont
/// pas en place.
unsafe extern "C-unwind" fn mac_protocole(l: *mut c_void) -> c_int {
    rendre(l, &regle::protocole(POSES.load(Ordering::Relaxed)).to_string())
}

pub(crate) const NATIVES_SALON: [(LuaCFn, &str); 1] = [(mac_protocole, "Civ6Proxy_MacSynchroCompacteProtocole\0")];
pub(crate) const NATIVES_PARTIE: [(LuaCFn, &str); 1] = [(lua_joueurs, "Civ6Proxy_SynchroCompacte\0")];
pub(crate) const CALE_SALON: &str = r#"
-- macOS : natives à une seule chaîne (startup_proxy/src/macos_synchro_compacte.rs).
if Civ6Proxy_MacSynchroCompacteProtocole ~= nil then
	Civ6Proxy_SynchroCompacteProtocole = function() return tonumber(Civ6Proxy_MacSynchroCompacteProtocole()) or 0; end
end
"#;

/// Nouvelle partie : rien de la précédente, réglages relus.
pub fn new_game() {
    EQUIPES.store(0, Ordering::Relaxed);
    *ETAT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    for compteur in [&LOGS, &N_ENVOIS, &N_EGALES, &N_COMPRESSEES] {
        compteur.store(0, Ordering::Relaxed);
    }
    relire(&lire_reglages().unwrap_or_default());
}

fn relire(cfg: &str) {
    COMPACT.store(regle::controle_compact(cfg), Ordering::Relaxed);
    COMPRESSE.store(regle::reparations_compressees(cfg), Ordering::Relaxed);
}

// ---------------------------------------------------------------------------------------------
// Installation

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Le code d'origine : à vérifier avant que `cache_synchro` et `sync_notes` n'écrivent dans le
/// gestionnaire de l'hôte, et `reload` dans la vtable du contrôle (macos.rs l'appelle avant eux).
pub unsafe fn verifier(slide: isize) -> Result<(), String> {
    if actif_off(&lire_reglages().unwrap_or_default()) {
        return Ok(());
    }
    let image = |a: usize| (a as isize + slide) as usize;
    let e = &EXE;
    for g in e.fonctions() {
        if fnv(std::slice::from_raw_parts(image(g.adresse) as *const u8, g.taille)) != g.empreinte {
            return Err(format!("unknown exe ({} at {:#x}), not installed", g.nom, g.adresse));
        }
    }
    let destructeur = [(e.vtable_controle, &e.controle_detruire)];
    for (case, g) in e.cases().iter().chain(&destructeur) {
        if rd::<usize>(image(*case)) != image(g.adresse) {
            return Err(format!("vtable entry {case:#x} is not {}, not installed", g.nom));
        }
    }
    Ok(())
}

/// Appelé par macos.rs après `sync_notes` (détour du gestionnaire) et `reload` (traitement du
/// contrôle, que ce module enchaîne : son entrée est la première, comme sous Windows). `verifie` : ce
/// que `verifier` a rendu sur le code d'origine.
pub unsafe fn installer(_mh: *const macho::MachHeader64, slide: isize, verifie: Result<(), String>) -> Result<(), String> {
    let cfg = lire_reglages().unwrap_or_default();
    if actif_off(&cfg) {
        log("compact sync: not installed (actif=off)");
        return Ok(());
    }
    relire(&cfg);
    verifie?;
    if !super::sync_notes::installed() {
        return Err("check handler not hooked, not installed".into());
    }
    let image = |a: usize| (a as isize + slide) as usize;
    let e = &EXE;
    // Les cases telles qu'elles sont : le traitement du contrôle mène à `reload`, la mise à jour de la
    // session peut mener à un autre module ; les autres sont celles du jeu, ce module appelle ses
    // fonctions directement.
    let cases = e.cases();
    let tenu = cases.map(|(case, _)| rd::<usize>(image(case)));
    for (k, (case, g)) in cases.iter().enumerate() {
        if ![2, 6, 7].contains(&k) && tenu[k] != image(g.adresse) {
            return Err(format!("vtable entry {case:#x} ({}) already changed, not installed", g.nom));
        }
    }
    if tenu[2] == 0 {
        return Err(format!("vtable entry {:#x} (check processing) is empty, not installed", cases[2].0));
    }
    if tenu[6] == 0 || tenu[6] != tenu[7] {
        return Err("session vtables differ, not installed".into());
    }
    let fn1 = |g: &Fonction| std::mem::transmute::<usize, Fn1>(image(g.adresse));
    let fn2 = |g: &Fonction| std::mem::transmute::<usize, Fn2>(image(g.adresse));
    let a: &'static Adresses = Box::leak(Box::new(Adresses {
        controle_detruire: fn1(&e.controle_detruire),
        controle_ecrire: fn2(&e.controle_ecrire),
        constructeur: std::mem::transmute::<usize, Constructeur>(image(e.constructeur.adresse)),
        entete_ecrire: fn2(&e.entete_ecrire),
        entete_lire: fn2(&e.entete_lire),
        table_lire: fn2(&e.table_lire),
        inst_ecrire: fn2(&e.inst_ecrire),
        inst_traiter: fn2(&e.inst_traiter),
        parties_lire: [0, 1, 2, 3, 4].map(|k| fn2(&e.parties_lire[k])),
        demande: std::mem::transmute::<usize, Demande>(image(e.demande.adresse)),
        gestionnaire: std::mem::transmute::<usize, GestionnaireDuJeu>(image(e.gestionnaire.adresse)),
        effacer: std::mem::transmute::<usize, Effacer>(image(e.effacer.adresse)),
        session: std::mem::transmute::<usize, SessionDe>(image(e.session.adresse)),
        hachage: std::mem::transmute::<usize, Hachage>(image(e.hachage.adresse)),
        global_synchro: image(e.global_synchro),
        global_reseau: image(e.global_reseau),
    }));
    SUITE_TRAITEMENT.store(tenu[2], Ordering::Relaxed);
    SUITE_MAJ.store(tenu[6], Ordering::Relaxed);
    *ADR.lock().unwrap_or_else(|e| e.into_inner()) = Some(a);
    let maj = maj_session as Maj as usize;
    let accroches = [ecrire_controle as Fn2, lire_controle, traiter_controle, ecrire_instantane, lire_instantane, traiter_instantane].map(|h| h as usize);
    let accroches = accroches.into_iter().chain([maj, maj]);
    for (k, accroche) in accroches.enumerate() {
        if !reload::poser_case(image(cases[k].0), accroche) {
            for j in 0..k {
                reload::poser_case(image(cases[j].0), tenu[j]);
            }
            *ADR.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return Err("vtables not writable, not installed".into());
        }
    }
    POSES.store(true, Ordering::Relaxed);
    let dit = |b: &AtomicBool| if b.load(Ordering::Relaxed) { "on" } else { "off" };
    log(&format!(
        "compact sync: installed (macOS {}, check vtable {:#x}, snapshot vtable {:#x}, handler {:#x}), compact checks {}, compressed repairs {}",
        std::env::consts::ARCH,
        e.vtable_controle,
        e.vtable_instantane,
        e.gestionnaire.adresse,
        dit(&COMPACT),
        dit(&COMPRESSE),
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPU_ARM64: u32 = 0x0100_000c;
    const CPU_X86_64: u32 = 0x0100_0007;

    fn octets(b: &[u8], cpu: u32, a: usize, n: usize) -> Vec<u8> {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let t = (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| &b[be(16 + 20 * i)..be(16 + 20 * i) + be(20 + 20 * i)])).unwrap();
        let u32_ = |o: usize| u32::from_le_bytes(t[o..o + 4].try_into().unwrap()) as usize;
        let u64_ = |o: usize| u64::from_le_bytes(t[o..o + 8].try_into().unwrap()) as usize;
        let mut o = 32;
        for _ in 0..u32_(16) {
            if u32_(o) == 0x19 {
                let (vm, fo, fs) = (u64_(o + 24), u64_(o + 40), u64_(o + 48));
                if (vm..vm + fs).contains(&a) {
                    return t[fo + a - vm..fo + a - vm + n].to_vec();
                }
            }
            o += u32_(o + 4);
        }
        panic!("{a:#x} hors des segments");
    }

    /// Les fonctions, les cases et les appels d'où les adresses et les décalages viennent.
    #[test]
    fn exe_des_deux_architectures() {
        use super::super::patch;
        let Some(b) = super::super::cibles::binaire("Civ6_Exe_Child") else { return };
        let mot = |a: usize| u32::from_le_bytes(octets(&b, CPU_ARM64, a, 4).try_into().unwrap());
        for (cpu, e) in [(CPU_ARM64, &ARM), (CPU_X86_64, &X86)] {
            for g in e.fonctions() {
                assert_eq!(fnv(&octets(&b, cpu, g.adresse, g.taille)), g.empreinte, "{cpu:#x} {} {:#x}", g.nom, g.adresse);
            }
            for (case, g) in e.cases().iter().chain(&[(e.vtable_controle, &e.controle_detruire)]) {
                assert_eq!(u64::from_le_bytes(octets(&b, cpu, *case, 8).try_into().unwrap()) as usize, g.adresse, "{cpu:#x} {case:#x} {}", g.nom);
            }
            // (site arm64, site x86_64, fonction appelée, fonction qui l'appelle).
            let p = &e.parties_lire;
            let appels = [
                (0x1_00c2_61e8, 0x1_00cd_8807, &e.entete_ecrire, &e.controle_ecrire),
                (0x1_00c2_629c, 0x1_00cd_88b1, &e.entete_lire, &e.controle_lire),
                (0x1_00c2_62ec, 0x1_00cd_8907, &e.table_lire, &e.controle_lire),
                (0x1_00c2_6890, 0x1_00cd_9047, &e.entete_ecrire, &e.inst_ecrire),
                (0x1_00c2_6b50, 0x1_00cd_9333, &e.entete_lire, &e.inst_lire),
                (0x1_00c2_6b5c, 0x1_00cd_933f, &p[0], &e.inst_lire),
                (0x1_00c2_6b68, 0x1_00cd_934b, &p[1], &e.inst_lire),
                (0x1_00c2_6b74, 0x1_00cd_935a, &p[2], &e.inst_lire),
                (0x1_00c2_6b80, 0x1_00cd_9369, &p[3], &e.inst_lire),
                (0x1_00c2_6b8c, 0x1_00cd_9378, &p[4], &e.inst_lire),
                (0x1_00bd_b804, 0x1_00c8_7e8b, &e.session, &e.parcours),
                (0x1_00bd_b868, 0x1_00c8_7eea, &e.gestionnaire, &e.parcours),
                (0x1_00bd_b878, 0x1_00c8_7ef9, &e.effacer, &e.parcours),
                (0x1_00bd_ac14, 0x1_00c8_7216, &e.session, &e.reparation),
                (0x1_00bd_ac3c, 0x1_00c8_723a, &e.demande, &e.reparation),
            ];
            for (arm, x86, cible, dans) in appels {
                let site = if cpu == CPU_ARM64 { arm } else { x86 };
                assert!((dans.adresse..dans.adresse + dans.taille).contains(&site), "{site:#x} {}", dans.nom);
                let vers = if cpu == CPU_ARM64 { patch::cible_branche(site, mot(site)) } else { patch::cible_rel32_x86(site, &octets(&b, cpu, site, 5)) };
                assert_eq!(vers, Some(cible.adresse), "{site:#x} {}", cible.nom);
            }
        }
        // Les globales : `adrp x8` ; `add x8, x8, #…` (réseau, à la demande d'instantané) ; `lea rcx, [rip + …]`.
        let (adrp, add) = (mot(0x1_00bd_ac04), mot(0x1_00bd_ac08));
        let pages = ((adrp >> 29 & 3) | (adrp >> 5 & 0x7ffff) << 2) as usize;
        assert_eq!((adrp >> 24 & 0x9f, 0x1_00bd_a000 + (pages << 12) + (add >> 10 & 0xfff) as usize), (0x90, ARM.global_reseau));
        let lea = octets(&b, CPU_X86_64, 0x1_00c8_7206, 7);
        assert_eq!((&lea[..3], 0x1_00c8_720d + i32::from_le_bytes(lea[3..].try_into().unwrap()) as usize), (&[0x48u8, 0x8d, 0x0d][..], X86.global_reseau));
        // Le parcours : `ldr x8, [x8, #0x1c8]` (hôte), `ldr w8, [x19, #0x50]` (compte), `mov w23, #0x68`,
        // `ldr x8, [x19, #0x40]` (file), `ldr x8, [x8, #0x150]` (local), `#0x160` (joueur réseau),
        // `ldrb w8, [x0, #0x23]` (a répondu).
        for (a, m) in [
            (0x1_00bd_b814, 0xf940_e508),
            (0x1_00bd_b830, 0xb940_5268),
            (0x1_00bd_b840, 0x5280_0d17),
            (0x1_00bd_b84c, 0xf940_2268),
            (0x1_00bd_b8b4, 0xf940_a908),
            (0x1_00bd_b8c8, 0xf940_b108),
            (0x1_00bd_b8d8, 0x3940_8c08),
            // La demande : `strb w8, [x19, #0x38]`, `ldr x8, [x8, #0xc0]`, `mov w2, #1`, `mov w3, #0`.
            (0x1_00bd_ac20, 0x3900_e268),
            (0x1_00bd_ac44, 0xf940_6108),
            (0x1_00bd_ac50, 0x5280_0022),
            (0x1_00bd_ac54, 0x5280_0003),
        ] {
            assert_eq!(mot(a), m, "{a:#x}");
        }
        let x = |a: usize, attendu: &[u8]| assert_eq!(octets(&b, CPU_X86_64, a, attendu.len()), attendu, "{a:#x}");
        x(0x1_00c8_7ea2, &[0xff, 0x90, 0xc8, 0x01, 0, 0]);
        x(0x1_00c8_7ebc, &[0x83, 0x7b, 0x50, 0]);
        x(0x1_00c8_7ed0, &[0x49, 0x83, 0xc4, 0x68]);
        x(0x1_00c8_7edb, &[0x48, 0x03, 0x43, 0x40]);
        x(0x1_00c8_7f09, &[0xff, 0x90, 0x50, 0x01, 0, 0]);
        x(0x1_00c8_7f17, &[0xff, 0x91, 0x60, 0x01, 0, 0]);
        x(0x1_00c8_7f22, &[0x80, 0x78, 0x23, 0]);
        x(0x1_00c8_721e, &[0x41, 0xc6, 0x46, 0x38, 0x01]);
        // Une lecture : `call [rax+0x38]` puis `call [rax+0x48]` ; `ldr x8, [x8, #0x38]`, `[x8, #0x48]`.
        x(0x1_00cd_88f1, &[0xff, 0x50, 0x38]);
        x(0x1_00cd_88fa, &[0xff, 0x50, 0x48]);
        assert_eq!((mot(0x1_00c2_62c0), mot(0x1_00c2_62d8)), (0xf940_1d08, 0xf940_2508));
        // Son descripteur : -1 sur 32 bits.
        assert_eq!(octets(&b, CPU_ARM64, 0x1_018d_7220, 16), [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
        // La mise à jour de la session vide la réception, seule à le faire (macos_flush.rs).
        assert_eq!(patch::cible_branche(0x1_00c0_92b4, mot(0x1_00c0_92b4)), Some(0x1_00c0_9904));
        assert_eq!(patch::cible_rel32_x86(0x1_00cb_819d, &octets(&b, CPU_X86_64, 0x1_00cb_819d, 5)), Some(0x1_00cb_8890));
    }

    #[test]
    fn cibles_des_appels_directs() {
        let paires: Vec<_> = ARM.fonctions().into_iter().zip(X86.fonctions()).map(|(a, x)| (a.nom, a.adresse, x.adresse)).collect();
        super::super::cibles::verifier("Civ6_Exe_Child", &paires);
    }

    /// Les flux de ce module, comme le jeu les appelle.
    #[test]
    fn flux() {
        unsafe {
            let mut e = Flux::ecrivain();
            let a = e.adresse();
            assert_eq!(flux_ecrire(a, b"abc".as_ptr(), 3), 0);
            assert_eq!(flux_ecrire(a, b"de".as_ptr(), 2), 0);
            assert!(matches!(&e.genre, Genre::Ecrivain(v) if v == b"abcde"));
            assert!(!e.echec);
            inconnue(a);
            assert!(e.echec);

            let data = *b"0123456789";
            let mut l = Flux::lecteur(&data);
            let a = l.adresse();
            let mut d = [0u8; 4];
            let mut desc = descripteur(4);
            flux_lire(a, desc.as_mut_ptr(), d.as_mut_ptr(), 4);
            assert_eq!(&d, b"0123");
            assert!(!l.lu_en_entier());
            let mut r = [9u8; 8];
            flux_lire(a, desc.as_mut_ptr(), r.as_mut_ptr(), 8);
            assert!(l.echec, "lecture au-delà de la fin");
            assert_eq!(r, [9; 8], "destination laissée telle quelle");
            let mut l = Flux::lecteur(&data);
            let a = l.adresse();
            let mut r = [0u8; 10];
            flux_lire(a, desc.as_mut_ptr(), r.as_mut_ptr(), 10);
            assert!(l.lu_en_entier());

            // Repris : quatre octets déjà lus, puis le flux du jeu (ici un lecteur de ce module).
            let reste = *b"wxyz!";
            let mut interne = Flux::lecteur(&reste);
            let mut p = Flux::repris(*b"abcd", interne.adresse());
            let a = p.adresse();
            let mut d = [0u8; 2];
            flux_lire(a, desc.as_mut_ptr(), d.as_mut_ptr(), 2);
            assert_eq!(&d, b"ab");
            let mut d = [0u8; 5];
            flux_lire(a, desc.as_mut_ptr(), d.as_mut_ptr(), 5);
            assert_eq!(&d, b"cdwxy");
            let mut d = [0u8; 2];
            flux_lire(a, desc.as_mut_ptr(), d.as_mut_ptr(), 2);
            assert_eq!(&d, b"z!");
            flux_garde(a);
            assert!(interne.lu_en_entier() && !p.echec);
            // Le vtable vu par le jeu : écrire en + 0x28, lire en + 0x38, garde en + 0x48.
            let vt = &TABLE_FLUX as *const TableFlux as usize;
            assert_eq!(rd::<usize>(vt + F_ECRIRE), flux_ecrire as Ecrire as usize);
            assert_eq!(rd::<usize>(vt + F_LIRE), flux_lire as Lire as usize);
            assert_eq!(rd::<usize>(vt + F_GARDE), flux_garde as Fn1Usize as usize);
            assert_eq!(std::mem::size_of::<TableFlux>(), 32 * 8);
        }
    }
}
