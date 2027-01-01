//! Garde des messages réseau : bornes sur les comptes lus par le désérialiseur de `Data_Variant.cpp`.
//!
//! Le gel du 9 novembre 2026 : à la déconnexion d'un joueur, pendant le vidage de la file des
//! messages entrants, un message
//! compressé est arrivé abîmé (zlib le refuse). Le jeu ignore l'erreur de décompression et
//! désérialise la suite : `TypedVariantMap::Deserialize` lit alors un compte d'entrées sur 4 octets
//! (`0x61746143`, « Cata » lu comme un entier) et boucle dessus sans aucune borne ni contrôle de
//! lecture, en allouant à chaque tour. Le jeu gèle, puis manque de mémoire dix minutes plus tard.
//!
//! Sept lectures de compte ou de longueur ne sont pas bornées, six dans ce désérialiseur et une
//! dans la lecture de `NetGameConfig` :
//! - `DeserializeTypedVariantMap` (`1407a1e20`) : compte des paires clé/valeur, compte des entrées
//!   (la boucle du gel) ;
//! - `DeserializeNamedVariantMap` (`1407adf50`, la racine des messages `NetPlayerInfo` et
//!   `NetGameConfig`) : compte, ou mot de drapeaux négatif suivi du compte ;
//! - `DeserializeVariantList` (`1407ad890`) : compte ;
//! - `DeserializeDataVariant` (`1407a3450`) : longueur, allouée élément × longueur pour un tampon
//!   brut (bit 24 des drapeaux) ;
//! - `140266140`, lecture des clés changées de `NetGameConfig` : compte, avec une recherche linéaire
//!   à chaque tour.
//!
//! Toutes passent par la lecture de champ du sérialiseur, `ReadSerializerField` (`14099f9d0`,
//! vtable +0x30 du lecteur). On la détourne : après la lecture d'origine, si l'adresse de retour est
//! l'un des sept sites et que la valeur lue est impossible (plus de 100 000 entrées, ou un tampon de
//! plus de 16 Mo), elle est remplacée par 0. La boucle ne tourne pas, le message est consommé vide,
//! la partie continue. Une valeur plausible n'est jamais touchée. En jeu, le joueur le dit à tous
//! dans le chat (`partie.lua`, `Civ6Proxy_GardeMessages()`).
//!
//! Vider ne suffit pas pour `NetGameConfig` et `NetPlayerInfo` : leur traitement efface la
//! configuration (de la partie, d'un joueur) avant d'y recopier la carte reçue, qui l'effacerait
//! donc. Leur vtable est détournée : un message dont la lecture a demandé une correction n'est pas
//! appliqué, la configuration reste celle d'avant. Le traitement de `NetPlayerInfo` ne borne pas
//! l'identifiant du joueur (seulement -1) : un identifiant hors des emplacements n'est pas appliqué
//! non plus (voir `MESSAGES`).
//!
//! A failed read leaves its destination untouched, so at the seven sites the destination is set
//! before the read: no leftover count. A message whose root map count cannot be read is damaged. A
//! `NetGameConfig` with no changed key and an empty map would replace the whole game configuration
//! with nothing (every player's civ, leader and level): it is never applied. Such messages come from
//! the game's queue flush after a load, when a chunked snapshot is still arriving.
//!
//! Names: Ghidra project `civ6-netcode`, bookmarks "Gel 2026-11-09" (DX12 addresses above). The
//! same rules, installed by an external hook during development, ran over two whole ten-player
//! games (162 turns, 108,000 messages received) without a false alarm.
//! Addresses of both exes of 2026-11-05 (`EXES`): `CivilizationVI_DX12.exe` and
//! `CivilizationVI.exe` (DX11). DX11 is the same code at other addresses: same functions, same
//! size, byte for byte except relative displacements (calls, rip-relative addressing). At startup
//! the loaded exe is checked byte by byte against each table; on another exe (another version),
//! nothing is installed and the log says so. Without the DX11 table, a player on DX11 had no guard:
//! that player froze, then crashed, on 2026-11-10 (20:09), while the DX12 player next to them was
//! protected.
//! Réglages : `actif=off` (l'interrupteur général) ne pose rien, comme pour le reste du mod ;
//! c'est un correctif de bug, sans réglage en release. Dans les builds de diagnostic (feature
//! `diag`) seulement, `garde_messages` dans `rollover_proxy.cfg` (onglet, section Diagnostic) :
//! `off` désactive la garde seule ; `test` injecte une fois le compte du gel à la première lecture
//! « carte : entrées », pour voir la garde agir dans une partie jouée seul (le journal montre
//! l'injection, puis la correction). Le mode `test` abîme un vrai message : jamais en release.

use crate::{log, patch, pe::Image, win};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Base des adresses Ghidra de l'exe.
const BASE: u64 = 0x1_4000_0000;

/// Prologue of `ReadSerializerField(reader, descriptor, destination, bytes)` (`Exe::lecture`):
/// `mov [rsp+8],rbx ; push rdi ; sub rsp,70h ; mov rax,r8 ; mov rbx,rdx`, 16 bytes without
/// relative addressing, copied into the trampoline. The same in both exes.
const PROLOGUE: [u8; 16] = [0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48, 0x83, 0xec, 0x70, 0x49, 0x8b, 0xc0, 0x48, 0x8b, 0xda];

#[path = "messages_regle.rs"]
mod regle;
pub use regle::{a_annoncer, wipes_to_announce};
use regle::*;

/// `call qword ptr [rax+30h]`, juste avant chaque adresse de retour.
const APPEL: [u8; 3] = [0xff, 0x50, 0x30];

/// The functions that contain these reads, in the order of `Exe::fonctions`, and their first bytes,
/// the same in both exes.
const FONCTIONS: [(&str, [u8; 12]); 5] = [
    ("DeserializeTypedVariantMap", [0x40, 0x55, 0x53, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x48]),
    ("DeserializeDataVariant", [0x4c, 0x8b, 0xdc, 0x49, 0x89, 0x5b, 0x10, 0x49, 0x89, 0x73, 0x18, 0x57]),
    ("DeserializeNamedVariantMap", [0x48, 0x8b, 0xc4, 0x55, 0x48, 0x8d, 0xa8, 0x38, 0xfe, 0xff, 0xff, 0x48]),
    ("DeserializeVariantList", [0x48, 0x89, 0x5c, 0x24, 0x18, 0x48, 0x89, 0x6c, 0x24, 0x20, 0x56, 0x41]),
    ("NetGameConfig : clés changées", [0x48, 0x89, 0x5c, 0x24, 0x18, 0x48, 0x89, 0x74, 0x24, 0x20, 0x55, 0x57]),
];

// The messages of `MESSAGES` (messages_regle.rs): their handler clears a configuration before copying
// the received map into it (map entry `+0x178`, `1407a6660`, fourth argument 0: cleared through
// `+0x160`), in the order of `Exe::vtables`.
// - `NetGameConfig`, handler `140266e00`: `1401033f0(configuration, map, changed keys)`. With no
//   changed key, the whole game configuration is cleared, then rebuilt.
// - `NetPlayerInfo`, handler `140267330`: `140116630(slots + id × 0x40, map, null)`, the player's
//   configuration cleared, then copied. Player ID at message + 0x38.
/// Vtable entries: destructor, text, write, read, process.
const LIRE: usize = 3;
const TRAITER: usize = 4;
/// The configuration's player slots, 0x40 bytes each, run from `[+0x2e0]` to `[+0x2e8]`.
const EMPLACEMENTS: usize = 0x2e0;
/// `NetGameConfig`: number of changed keys (0: the whole configuration is replaced), received map.
const CONFIG_CHANGED_KEYS: usize = 0x458;
const CONFIG_MAP: usize = 0x468;
/// Map: end marker, first entry (equal when the map is empty).
const MAP_END: usize = 0x30;
const MAP_FIRST: usize = 0x38;

/// Everything that depends on the exe: Ghidra addresses (base `0x140000000`) and bytes that contain
/// a relative displacement.
struct Exe {
    nom: &'static str,
    /// `ReadSerializerField`, the hooked function (prologue `PROLOGUE`).
    lecture: u64,
    /// Return address of `call qword ptr [rax+30h]` for each read of `SITES`.
    retours: [u64; 7],
    /// Start of each function of `FONCTIONS`.
    fonctions: [u64; 5],
    /// For each message of `MESSAGES`: its vtable (`Civ6NetMessage.cpp`), set by its constructors,
    /// and its five entries.
    vtables: [(u64, [u64; 5]); 2],
    /// The configuration singleton.
    configuration: u64,
    /// Application singleton read by the game view test.
    app: u64,
    /// The function that reads it: `sub rsp,38h ; mov rax,[rip+…]`, the displacement leading to
    /// `configuration`.
    singleton: (u64, [u8; 11]),
    /// Start of the `NetPlayerInfo` handler, up to the `slots + id × 0x40` computation (`cmp
    /// [rcx+38h],-1` … `call singleton` … `add rcx,[rax+2e0h]`).
    traitement_joueur: (u64, [u8; 0x35]),
}

/// Both exes of 2026-11-05. DX11 was found function by function: the same bytes as DX12 except
/// relative displacements, the same size (`.pdata` table), and the same context around each read.
const EXES: [Exe; 6] = [
    Exe {
        nom: "DX12 1.0.12.74",
        lecture: 0x1_409a_0240,
        retours: [0x1_407a_1f04, 0x1_407a_205f, 0x1_407a_dfa3, 0x1_407a_dffa, 0x1_407a_d8c1, 0x1_407a_34b4, 0x1_4026_67fb],
        fonctions: [0x1_407a_1de0, 0x1_407a_3410, 0x1_407a_df10, 0x1_407a_d850, 0x1_4026_67a0],
        vtables: [
            (0x1_40fe_0100, [0x1_4026_7020, 0x1_4026_7300, 0x1_4026_7ce0, 0x1_4026_8030, 0x1_4026_7460]),
            (0x1_40fe_0128, [0x1_4026_7100, 0x1_4026_7400, 0x1_4026_7e70, 0x1_4026_82a0, 0x1_4026_7990]),
        ],
        configuration: 0x1_4231_00a0,
        app: 0x1_412f_b2c8,
        singleton: (0x1_4010_0980, [0x48, 0x83, 0xec, 0x38, 0x48, 0x8b, 0x05, 0x15, 0xf7, 0x20, 0x02]),
        traitement_joueur: (
            0x1_4026_79a0,
            [
                0x83, 0x79, 0x38, 0xff, 0x48, 0x8b, 0xf2, 0x48, 0x8b, 0xd9, 0x0f, 0x84, 0x62, 0x02, 0x00, 0x00, 0x48, 0x89,
                0xbc, 0x24, 0x90, 0x20, 0x00, 0x00, 0xe8, 0xc3, 0x8f, 0xe9, 0xff, 0x8b, 0x4b, 0x38, 0x48, 0x8d, 0x53, 0x40,
                0x48, 0xc1, 0xe1, 0x06, 0x45, 0x33, 0xc0, 0x48, 0x8b, 0xf8, 0x48, 0x03, 0x88, 0xe0, 0x02, 0x00, 0x00,
            ],
        ),
    },
    Exe {
        nom: "DX11 1.0.12.74",
        lecture: 0x1_4099_2190,
        retours: [0x1_407a_0bb4, 0x1_407a_0d0f, 0x1_407a_cbc3, 0x1_407a_cc1a, 0x1_407a_c4e1, 0x1_407a_20c4, 0x1_4026_576b],
        fonctions: [0x1_407a_0a90, 0x1_407a_2020, 0x1_407a_cb30, 0x1_407a_c470, 0x1_4026_5710],
        vtables: [
            (0x1_40fd_0c00, [0x1_4026_5fe0, 0x1_4026_62c0, 0x1_4026_6c90, 0x1_4026_6fe0, 0x1_4026_6420]),
            (0x1_40fd_0c28, [0x1_4026_60c0, 0x1_4026_63c0, 0x1_4026_6e20, 0x1_4026_7250, 0x1_4026_6950]),
        ],
        configuration: 0x1_422d_8a20,
        app: 0x1_412c_3c88,
        singleton: (0x1_400f_ffc0, [0x48, 0x83, 0xec, 0x38, 0x48, 0x8b, 0x05, 0x55, 0x8a, 0x1d, 0x02]),
        traitement_joueur: (
            0x1_4026_6960,
            [
                0x83, 0x79, 0x38, 0xff, 0x48, 0x8b, 0xf2, 0x48, 0x8b, 0xd9, 0x0f, 0x84, 0x62, 0x02, 0x00, 0x00, 0x48, 0x89,
                0xbc, 0x24, 0x90, 0x20, 0x00, 0x00, 0xe8, 0x43, 0x96, 0xe9, 0xff, 0x8b, 0x4b, 0x38, 0x48, 0x8d, 0x53, 0x40,
                0x48, 0xc1, 0xe1, 0x06, 0x45, 0x33, 0xc0, 0x48, 0x8b, 0xf8, 0x48, 0x03, 0x88, 0xe0, 0x02, 0x00, 0x00,
            ],
        ),
    },
    Exe {
        nom: "DX12 1.0.12.58",
        lecture: 0x1_4099_a760,
        retours: [0x1_4079_c424, 0x1_4079_c57f, 0x1_407a_86a3, 0x1_407a_86fa, 0x1_407a_7fc1, 0x1_4079_dba4, 0x1_4026_14bb],
        fonctions: [0x1_4079_c300, 0x1_4079_db00, 0x1_407a_8610, 0x1_407a_7f50, 0x1_4026_1460],
        vtables: [
            (0x1_40fd_ae20, [0x1_4026_1ce0, 0x1_4026_1fc0, 0x1_4026_2990, 0x1_4026_2ce0, 0x1_4026_2120]),
            (0x1_40fd_ae48, [0x1_4026_1dc0, 0x1_4026_20c0, 0x1_4026_2b20, 0x1_4026_2f50, 0x1_4026_2650]),
        ],
        configuration: 0x1_4230_afa0,
        app: 0x1_412f_62c8,
        singleton: (0x1_400f_c630, [0x48, 0x83, 0xec, 0x38, 0x48, 0x8b, 0x05, 0x65, 0xe9, 0x20, 0x02]),
        traitement_joueur: (
            0x1_4026_2660,
            [0x83, 0x79, 0x38, 0xff, 0x48, 0x8b, 0xf2, 0x48, 0x8b, 0xd9, 0x0f, 0x84, 0x62, 0x02, 0x00, 0x00, 0x48, 0x89, 0xbc, 0x24, 0x90, 0x20, 0x00, 0x00, 0xe8, 0xb3, 0x9f, 0xe9, 0xff, 0x8b, 0x4b, 0x38, 0x48, 0x8d, 0x53, 0x40, 0x48, 0xc1, 0xe1, 0x06, 0x45, 0x33, 0xc0, 0x48, 0x8b, 0xf8, 0x48, 0x03, 0x88, 0xe0, 0x02, 0x00, 0x00],
        ),
    },
    Exe {
        nom: "DX11 1.0.12.58",
        lecture: 0x1_4098_cd90,
        retours: [0x1_4079_bb74, 0x1_4079_bccf, 0x1_407a_7d83, 0x1_407a_7dda, 0x1_407a_76a1, 0x1_4079_d284, 0x1_4025_ffdb],
        fonctions: [0x1_4079_ba50, 0x1_4079_d1e0, 0x1_407a_7cf0, 0x1_407a_7630, 0x1_4025_ff80],
        vtables: [
            (0x1_40fc_a970, [0x1_4026_0800, 0x1_4026_0ae0, 0x1_4026_14b0, 0x1_4026_1800, 0x1_4026_0c40]),
            (0x1_40fc_a998, [0x1_4026_08e0, 0x1_4026_0be0, 0x1_4026_1640, 0x1_4026_1a70, 0x1_4026_1170]),
        ],
        configuration: 0x1_422d_29a0,
        app: 0x1_412b_dc88,
        singleton: (0x1_400f_aa30, [0x48, 0x83, 0xec, 0x38, 0x48, 0x8b, 0x05, 0x65, 0x7f, 0x1d, 0x02]),
        traitement_joueur: (
            0x1_4026_1180,
            [0x83, 0x79, 0x38, 0xff, 0x48, 0x8b, 0xf2, 0x48, 0x8b, 0xd9, 0x0f, 0x84, 0x62, 0x02, 0x00, 0x00, 0x48, 0x89, 0xbc, 0x24, 0x90, 0x20, 0x00, 0x00, 0xe8, 0x93, 0x98, 0xe9, 0xff, 0x8b, 0x4b, 0x38, 0x48, 0x8d, 0x53, 0x40, 0x48, 0xc1, 0xe1, 0x06, 0x45, 0x33, 0xc0, 0x48, 0x8b, 0xf8, 0x48, 0x03, 0x88, 0xe0, 0x02, 0x00, 0x00],
        ),
    },
    Exe {
        nom: "DX12 1.0.12.54",
        lecture: 0x1_4095_b170,
        retours: [0x1_4077_3c44, 0x1_4077_3d9f, 0x1_4077_fd93, 0x1_4077_fdea, 0x1_4077_f6b1, 0x1_4077_5154, 0x1_4023_a25b],
        fonctions: [0x1_4077_3b20, 0x1_4077_50b0, 0x1_4077_fd00, 0x1_4077_f640, 0x1_4023_a200],
        vtables: [
            (0x1_40f9_7480, [0x1_4023_aa80, 0x1_4023_ad60, 0x1_4023_b740, 0x1_4023_ba90, 0x1_4023_aec0]),
            (0x1_40f9_74a8, [0x1_4023_ab60, 0x1_4023_ae60, 0x1_4023_b8d0, 0x1_4023_bd00, 0x1_4023_b3f0]),
        ],
        configuration: 0x1_422c_00a0,
        app: 0x1_412a_b6c8,
        singleton: (0x1_400e_1990, [0x48, 0x83, 0xec, 0x38, 0x48, 0x8b, 0x05, 0x05, 0xe7, 0x1d, 0x02]),
        traitement_joueur: (
            0x1_4023_b400,
            [0x83, 0x79, 0x38, 0xff, 0x48, 0x8b, 0xf2, 0x48, 0x8b, 0xd9, 0x0f, 0x84, 0x62, 0x02, 0x00, 0x00, 0x48, 0x89, 0xbc, 0x24, 0x90, 0x20, 0x00, 0x00, 0xe8, 0x73, 0x65, 0xea, 0xff, 0x8b, 0x4b, 0x38, 0x48, 0x8d, 0x53, 0x40, 0x48, 0xc1, 0xe1, 0x06, 0x45, 0x33, 0xc0, 0x48, 0x8b, 0xf8, 0x48, 0x03, 0x88, 0xe0, 0x02, 0x00, 0x00],
        ),
    },
    Exe {
        nom: "DX11 1.0.12.54",
        lecture: 0x1_4094_c2f0,
        retours: [0x1_4077_0d94, 0x1_4077_0eef, 0x1_4077_d123, 0x1_4077_d17a, 0x1_4077_ca41, 0x1_4077_2574, 0x1_4023_86bb],
        fonctions: [0x1_4077_0c70, 0x1_4077_24d0, 0x1_4077_d090, 0x1_4077_c9d0, 0x1_4023_8660],
        vtables: [
            (0x1_40f8_7fd0, [0x1_4023_8ee0, 0x1_4023_91c0, 0x1_4023_9b90, 0x1_4023_9ee0, 0x1_4023_9320]),
            (0x1_40f8_7ff8, [0x1_4023_8fc0, 0x1_4023_92c0, 0x1_4023_9d20, 0x1_4023_a150, 0x1_4023_9850]),
        ],
        configuration: 0x1_4228_8a20,
        app: 0x1_4127_4088,
        singleton: (0x1_400d_f0f0, [0x48, 0x83, 0xec, 0x38, 0x48, 0x8b, 0x05, 0x25, 0x99, 0x1a, 0x02]),
        traitement_joueur: (
            0x1_4023_9860,
            [0x83, 0x79, 0x38, 0xff, 0x48, 0x8b, 0xf2, 0x48, 0x8b, 0xd9, 0x0f, 0x84, 0x62, 0x02, 0x00, 0x00, 0x48, 0x89, 0xbc, 0x24, 0x90, 0x20, 0x00, 0x00, 0xe8, 0x73, 0x58, 0xea, 0xff, 0x8b, 0x4b, 0x38, 0x48, 0x8d, 0x53, 0x40, 0x48, 0xc1, 0xe1, 0x06, 0x45, 0x33, 0xc0, 0x48, 0x8b, 0xf8, 0x48, 0x03, 0x88, 0xe0, 0x02, 0x00, 0x00],
        ),
    },
];

/// Lecture et traitement d'origine de chaque message de `MESSAGES`.
static ORIGINES: [[AtomicUsize; 2]; 2] = [[AtomicUsize::new(0), AtomicUsize::new(0)], [AtomicUsize::new(0), AtomicUsize::new(0)]];

/// Return addresses of the seven reads in the loaded exe (0 until the guard is installed).
static RETOURS: [AtomicUsize; 7] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];
struct PlayerInfo {
    configuration: usize,
    guard: Result<LeaderGuard, String>,
}

struct LeaderGuard {
    app: usize,
    current_view: usize,
    map_vtable: usize,
    lookup: usize,
}

static PLAYER_INFO: std::sync::OnceLock<PlayerInfo> = std::sync::OnceLock::new();
static TRAMP: AtomicUsize = AtomicUsize::new(0);
/// Mode test : injection du compte du gel encore à faire.
static INJECTION: AtomicBool = AtomicBool::new(false);
/// The game version is not supported (no line in `patch::BUILDS`, or unreadable): BGE installs
/// nothing (`DllMain`), and says so. An exe of a supported version that only fails the fingerprints
/// of a module is not counted: the log says it, the chat does not.
pub fn unknown_exe() -> bool {
    crate::patch::unsupported_game().is_some()
}

unsafe fn config_wipes(msg: *mut u8) -> bool {
    let changed_keys = std::ptr::read_unaligned(msg.add(CONFIG_CHANGED_KEYS) as *const u32);
    let map = msg as usize + CONFIG_MAP;
    wipes_configuration(changed_keys, std::ptr::read_unaligned((map + MAP_FIRST) as *const usize), map + MAP_END)
}

// `C-unwind` : si la lecture d'origine levait une exception C++, elle traverserait ces cadres au
// lieu d'arrêter le processus. Aucune levée n'a été trouvée dans le désérialiseur (Ghidra,
// 2026-11-10), mais la lecture virtuelle du lecteur n'a pas été suivie.
type Lecture = unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, *mut u8, usize) -> usize;

/// La lecture détournée. Le bout d'assembleur `bgd_messages_lecture_stub` l'appelle avec, en
/// cinquième argument, l'adresse de retour de l'appelant de la lecture : le site dans le
/// désérialiseur. Après la lecture d'origine, une valeur impossible à l'un des sept sites devient 0.
unsafe extern "C-unwind" fn lecture(lecteur: *mut c_void, desc: *mut c_void, dest: *mut u8, n: usize, retour: usize) -> usize {
    let real: Lecture = std::mem::transmute(TRAMP.load(Ordering::Relaxed));
    let site = if n == 4 && !dest.is_null() { RETOURS.iter().position(|r| r.load(Ordering::Relaxed) == retour) } else { None };
    let Some(i) = site else {
        return real(lecteur, desc, dest, n);
    };
    // A failed read leaves the destination as it was: start from a known value, not from a leftover
    // one. A message whose root map count cannot be read is damaged (not applied); elsewhere 0, as
    // the game itself does for the changed keys.
    let racine = i == SITE_RACINE;
    std::ptr::write_unaligned(dest as *mut u32, if racine { NON_LU } else { 0 });
    let r = real(lecteur, desc, dest, n);
    let (nom, regle) = SITES[i];
    if racine && std::ptr::read_unaligned(dest as *const u32) == NON_LU {
        std::ptr::write_unaligned(dest as *mut u32, 0);
        let total = compter();
        if journaliser(total) {
            log(&format!("messages: {nom}: read failed, count set to 0 ({total} corrections)"));
        }
        return r;
    }
    if i == SITE_INJECTION && INJECTION.swap(false, Ordering::Relaxed) {
        std::ptr::write_unaligned(dest as *mut u32, COMPTE_DU_GEL);
        log("messages : test : compte du gel (0x61746143) injecté à la lecture « carte : entrées », la garde doit le remplacer");
    }
    let valeur = std::ptr::read_unaligned(dest as *const u32);
    let drapeaux = if regle == Regle::Longueur { std::ptr::read_unaligned(dest.add(4) as *const u32) } else { 0 };
    if let Some(motif) = absurde(regle, valeur, drapeaux) {
        std::ptr::write_unaligned(dest as *mut u32, 0);
        let total = compter();
        if journaliser(total) {
            log(&format!("messages : {nom} : {motif} impossible ({valeur:#x}, drapeaux {drapeaux:#x}) remplacé par 0 ({total} corrections)"));
        }
    }
    r
}

// Le détour reçoit les quatre arguments de la lecture et, en [rsp], l'adresse de retour de son
// appelant : on la passe en cinquième argument (pile, après les 32 octets de garde). À l'entrée,
// rsp ≡ 8 (mod 16) ; moins 0x28, il est aligné pour l'appel.
std::arch::global_asm!(
    ".text",
    ".globl bgd_messages_lecture_stub",
    ".seh_proc bgd_messages_lecture_stub",
    "bgd_messages_lecture_stub:",
    "    mov r10, qword ptr [rsp]",
    "    sub rsp, 0x28",
    "    .seh_stackalloc 0x28",
    "    .seh_endprologue",
    "    mov qword ptr [rsp + 0x20], r10",
    "    call {lecture}",
    "    add rsp, 0x28",
    "    ret",
    ".seh_endproc",
    lecture = sym lecture,
);
extern "C-unwind" {
    fn bgd_messages_lecture_stub();
}

type Fonction = unsafe extern "C-unwind" fn(*mut u8, *mut c_void);

/// Lecture d'un message de `MESSAGES` : s'il a fallu corriger une lecture pendant la sienne, il est
/// noté abîmé. Le compteur est global : une correction faite au même instant sur un autre thread
/// fait au pire écarter ce message aussi (la garde n'agit presque jamais).
unsafe fn lire(i: usize, msg: *mut u8, lecteur: *mut c_void) {
    let origine: Fonction = std::mem::transmute(ORIGINES[i][0].load(Ordering::Relaxed));
    let avant = CORRECTIONS.load(Ordering::Relaxed);
    origine(msg, lecteur);
    let abime = CORRECTIONS.load(Ordering::Relaxed) != avant;
    noter_lecture(msg as usize, abime);
    if abime {
        log(&format!("messages: {} damaged when read, it will not be applied", MESSAGES[i]));
    }
}

impl PlayerInfo {
    unsafe fn slots() -> Option<(&'static Self, usize, usize)> {
        let info = PLAYER_INFO.get()?;
        let configuration = *(info.configuration as *const usize);
        if configuration == 0 {
            return None;
        }
        let begin = *((configuration + EMPLACEMENTS) as *const usize);
        let end = *((configuration + EMPLACEMENTS + 8) as *const usize);
        let count = if begin == 0 { 0 } else { end.saturating_sub(begin) / 0x40 };
        Some((info, begin, count))
    }
}

impl LeaderGuard {
    // A saved-game lobby can already say LAUNCHED.
    unsafe fn in_game(&self) -> bool {
        let app = *(self.app as *const usize);
        if app == 0 {
            return false;
        }
        let game = *((app + 0x14f8) as *const usize);
        game_view_active(game, *((app + self.current_view) as *const usize))
    }

    unsafe fn leader(&self, map: usize) -> Result<Option<u32>, ()> {
        const LEADER_TYPE_ID: u32 = 0xdfe4_fcc7;
        type Lookup = unsafe extern "C" fn(usize, u32) -> *const u8;
        let lookup: Lookup = std::mem::transmute(self.lookup);
        let value = lookup(map, LEADER_TYPE_ID);
        if value.is_null() {
            return Ok(None);
        }
        // Only a missing key or an inline Int32/UInt32 is evidence for this guard.
        if !matches!(*value.cast::<u16>(), 2 | 3) || *value.add(0x14).cast::<u32>() & (1 << 29) != 0 {
            return Err(());
        }
        Ok(Some(*value.add(8).cast::<u32>()))
    }

    unsafe fn stale(&self, slot: usize, msg: *mut u8) -> bool {
        let in_game = self.in_game();
        if !in_game {
            return false;
        }
        let current = *((slot + 0x18) as *const usize);
        let incoming = msg.add(0x40) as usize;
        if current == 0 || *(current as *const usize) != self.map_vtable || *(incoming as *const usize) != self.map_vtable {
            return false;
        }
        match (self.leader(current), self.leader(incoming)) {
            (Ok(old), Ok(new)) => stale_player_info(in_game, old, new),
            _ => false,
        }
    }
}

/// Traitement d'un message de `MESSAGES` : pas appliqué s'il est abîmé, ni pour un `NetPlayerInfo`
/// dont l'identifiant n'est pas un emplacement.
unsafe fn traiter(i: usize, msg: *mut u8, contexte: *mut c_void) {
    if prendre_abime(msg as usize) {
        log(&format!("messages: damaged {} not applied, the configuration is kept", MESSAGES[i]));
        return;
    }
    if i == 0 && config_wipes(msg) {
        let total = compter_wipe();
        log(&format!("messages: NetGameConfig replacing the whole configuration with nothing, not applied ({total} corrections)"));
        return;
    }
    if i == 1 {
        let id = std::ptr::read_unaligned(msg.add(0x38) as *const i32);
        if let Some((info, begin, n)) = PlayerInfo::slots() {
            if !joueur_valide(id, n) {
                let total = compter_seul();
                log(&format!("messages : NetPlayerInfo : joueur {id} hors des {n} emplacements, non appliqué ({total} corrections)"));
                return;
            }
            if id >= 0 && info.guard.as_ref().is_ok_and(|guard| guard.stale(begin + id as usize * 0x40, msg)) {
                log(&format!("messages: stale NetPlayerInfo for player {id} ignored, leader kept"));
                return;
            }
        }
    }
    let origine: Fonction = std::mem::transmute(ORIGINES[i][1].load(Ordering::Relaxed));
    origine(msg, contexte);
}

unsafe extern "C-unwind" fn lire_config(msg: *mut u8, lecteur: *mut c_void) {
    lire(0, msg, lecteur)
}
unsafe extern "C-unwind" fn traiter_config(msg: *mut u8, contexte: *mut c_void) {
    traiter(0, msg, contexte)
}
unsafe extern "C-unwind" fn lire_joueur(msg: *mut u8, lecteur: *mut c_void) {
    lire(1, msg, lecteur)
}
unsafe extern "C-unwind" fn traiter_joueur(msg: *mut u8, contexte: *mut c_void) {
    traiter(1, msg, contexte)
}

/// Détourne lecture et traitement des messages de `MESSAGES` en remplaçant leurs entrées de vtable.
/// Les vtables sont relogées par le chargeur avant DllMain : `verifier` les a comparées à l'exe chargé.
unsafe fn installer_messages(exe: usize, table: &Exe) -> Result<(), String> {
    let detours: [[Fonction; 2]; 2] = [[lire_config, traiter_config], [lire_joueur, traiter_joueur]];
    for (i, (adresse, _)) in table.vtables.iter().enumerate() {
        let vtable = (exe + (adresse - BASE) as usize) as *mut usize;
        let mut old = 0u32;
        if win::VirtualProtect(vtable.add(LIRE) as *mut c_void, 16, win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(format!("{}: VirtualProtect failed", MESSAGES[i]));
        }
        ORIGINES[i][0].store(*vtable.add(LIRE), Ordering::Relaxed);
        ORIGINES[i][1].store(*vtable.add(TRAITER), Ordering::Relaxed);
        *vtable.add(LIRE) = detours[i][0] as usize;
        *vtable.add(TRAITER) = detours[i][1] as usize;
        win::VirtualProtect(vtable.add(LIRE) as *mut c_void, 16, old, &mut old);
    }
    Ok(())
}

/// Are all the table's bytes there, in the image read by `lire(address, n)`? Otherwise, the first
/// difference. `entree(address)` reads a vtable entry and brings it back to base `0x140000000`.
/// Shared by the loaded exe (`verifier`) and the files (tests).
fn empreinte<'a>(table: &Exe, lire: impl Fn(u64, usize) -> &'a [u8], entree: impl Fn(u64) -> u64) -> Result<(), String> {
    if lire(table.lecture, PROLOGUE.len()) != PROLOGUE {
        return Err(format!("ReadSerializerField: unexpected bytes at {:#x}", table.lecture));
    }
    for ((nom, debut), adresse) in FONCTIONS.iter().zip(table.fonctions) {
        if lire(adresse, debut.len()) != debut {
            return Err(format!("{nom} : octets inattendus en {adresse:#x}"));
        }
    }
    for ((nom, _), retour) in SITES.iter().zip(table.retours) {
        if lire(retour - APPEL.len() as u64, APPEL.len()) != APPEL {
            return Err(format!("{nom}: no read call before {retour:#x}"));
        }
    }
    let (singleton, octets_singleton) = &table.singleton;
    let (traitement, octets_traitement) = &table.traitement_joueur;
    let empreintes: [(&str, u64, &[u8]); 2] = [
        ("configuration singleton", *singleton, octets_singleton),
        ("NetPlayerInfo handler", *traitement, octets_traitement),
    ];
    for (nom, adresse, octets) in empreintes {
        if lire(adresse, octets.len()) != octets {
            return Err(format!("{nom} : octets inattendus en {adresse:#x}"));
        }
    }
    // 7-byte `mov rax,[rip+d]` at offset 4: the singleton is at function + 11 + d.
    let d = i32::from_le_bytes(octets_singleton[7..11].try_into().unwrap());
    if singleton.wrapping_add(11).wrapping_add_signed(i64::from(d)) != table.configuration {
        return Err(format!("configuration singleton: does not lead to {:#x}", table.configuration));
    }
    for (nom, (vtable, entrees)) in MESSAGES.iter().zip(&table.vtables) {
        for (k, attendue) in entrees.iter().enumerate() {
            if entree(vtable + 8 * k as u64) != *attendue {
                return Err(format!("{nom}: unexpected vtable at {vtable:#x}"));
            }
        }
    }
    Ok(())
}

// Follow NetPlayerInfo's destructor to the embedded map's vtable and its read-only Find(key).
fn map_lookup(pe: &Image, table: &Exe) -> Option<(u32, u32)> {
    const DESTROY: &[u8] = &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0xf9, 0x8b, 0xda, 0x48, 0x83, 0xc1, 0x40, 0xe8,
    ];
    const MAP: &[u8] = &[
        0x40, 0x56, 0x57, 0x41, 0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x79, 0x38, 0x4c, 0x8d, 0x71, 0x30, 0x48, 0x8d, 0x05,
    ];
    const FIND: &[u8] = &[
        0x4c, 0x8b, 0x41, 0x40, 0x4c, 0x8d, 0x49, 0x30, 0x49, 0x8b, 0xc1, 0x4d, 0x85, 0xc0, 0x74, 0x17, 0x41, 0x39,
        0x50, 0x20, 0x72, 0x09, 0x49, 0x8b, 0xc0, 0x4d, 0x8b, 0x40, 0x08, 0xeb, 0x03, 0x4d, 0x8b, 0x00, 0x4d, 0x85,
        0xc0, 0x75, 0xe9, 0x49, 0x3b, 0xc1, 0x74, 0x05, 0x3b, 0x50, 0x20, 0x73, 0x03, 0x49, 0x8b, 0xc1, 0x48, 0x83,
        0xc1, 0x30, 0x48, 0x3b, 0xc1, 0x74, 0x05, 0x48, 0x83, 0xc0, 0x28, 0xc3, 0x33, 0xc0, 0xc3,
    ];
    let destroy = (table.vtables[1].1[0] - BASE) as u32;
    if pe.at(destroy, DESTROY.len())? != DESTROY {
        return None;
    }
    let map = pe.rel32_target(destroy + 0x13)?;
    if pe.at(map, MAP.len())? != MAP || pe.at(map.checked_add(0x18)?, 6)? != [0x48, 0x8b, 0xf1, 0x48, 0x89, 0x01] {
        return None;
    }
    let vtable = pe.rel32_target(map.checked_add(0x13)?)?;
    let lookup = pe.pointer_at(vtable.checked_add(0x58)?)?;
    (pe.at(lookup, FIND.len())? == FIND).then_some((vtable, lookup))
}

fn verifier(pe: &Image, table: &Exe) -> Result<PlayerInfo, String> {
    let rva = |address: u64| (address - BASE) as u32;
    let read = |address, n| pe.at(rva(address), n).unwrap_or_default();
    empreinte(table, read, |address| pe.pointer_at(rva(address)).map_or(0, |p| BASE + u64::from(p)))?;
    Ok(PlayerInfo {
        configuration: pe.base as usize + rva(table.configuration) as usize,
        guard: verify_leader_guard(pe, table),
    })
}

fn verify_leader_guard(pe: &Image, table: &Exe) -> Result<LeaderGuard, String> {
    let rva = |address: u64| (address - BASE) as u32;
    let read = |address, n| pe.at(rva(address), n).unwrap_or_default();
    let (view, offset) = crate::snapshots::game_view_test(table.nom, read)?;
    if pe.rel32_target(rva(view) + 12) != Some(rva(table.app)) {
        return Err("game view: unexpected application singleton".into());
    }

    // The next call copies the entire map to [slot+18h] with r9 = 0 (replace).
    const REPLACE: &[u8] = &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0xf9, 0x45, 0x33, 0xc9,
        0x48, 0x8b, 0x49, 0x18, 0x49, 0x8b, 0xd8, 0x48, 0x8b, 0x01, 0xff, 0x90, 0x78, 0x01, 0x00, 0x00,
    ];
    let call = rva(table.traitement_joueur.0) + table.traitement_joueur.1.len() as u32;
    let replace = pe.rel32_target(call).ok_or("NetPlayerInfo: missing slot map copy")?;
    if pe.at(call, 1) != Some(&[0xe8]) || pe.at(replace, REPLACE.len()) != Some(REPLACE) {
        return Err("NetPlayerInfo: unexpected slot map copy".into());
    }
    // GetLeaderTypeID: map at +18h, variant flags at +14h, type at +0, inline value at +8.
    const GET_ID: &[u8] = &[
        0x48, 0x8b, 0x01, 0xff, 0x50, 0x68, 0x8b, 0x48, 0x14, 0xc1, 0xe9, 0x1d, 0xf6, 0xc1, 0x01, 0x75, 0x1b,
        0x0f, 0xb7, 0x08, 0x66, 0x83, 0xf9, 0x15, 0x77, 0x12, 0xba, 0x2e, 0x00, 0x30, 0x00, 0x0f, 0xa3, 0xca,
        0x73, 0x08, 0x8b, 0x40, 0x08, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0x33, 0xc0, 0x48, 0x83, 0xc4, 0x28, 0xc3,
    ];
    let getter = replace.checked_sub(0xe10).ok_or("NetPlayerInfo: missing leader getter")?;
    if pe.at(getter, 10) != Some(&[0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x49, 0x18, 0x8b, 0x15])
        || pe.rel32_target(getter + 9) != Some(rva(table.configuration) - 0x7c)
        || pe.at(getter + 14, GET_ID.len()) != Some(GET_ID)
    {
        return Err("NetPlayerInfo: unexpected leader getter".into());
    }
    let (vtable, lookup) = map_lookup(pe, table).ok_or("NetPlayerInfo: unexpected map lookup")?;
    let base = pe.base as usize;
    Ok(LeaderGuard {
        app: base + rva(table.app) as usize,
        current_view: offset as usize,
        map_vtable: base + vtable as usize,
        lookup: base + lookup as usize,
    })
}

/// Pose le détour, sauf `garde_messages=off`. Appelée par DllMain : aucun code de l'exe n'a encore
/// tourné, la lecture n'est donc exécutée par aucun thread pendant qu'on l'écrase.
pub unsafe fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    // L'interrupteur général : avec `actif=off`, le jeu doit se comporter comme sans BGE.
    if crate::salon::actif_off(&cfg) {
        log("messages : garde non posée (actif=off)");
        return;
    }
    // Correctif de bug : pas de réglage en release, la garde est toujours posée.
    #[cfg(feature = "diag")]
    let m = mode(&cfg);
    #[cfg(not(feature = "diag"))]
    let m = Mode::On;
    match m {
        Mode::Off => {
            log("messages : garde désactivée (garde_messages=off)");
            return;
        }
        Mode::Test => INJECTION.store(true, Ordering::Relaxed),
        Mode::On => {}
    }
    let exe = win::GetModuleHandleW(std::ptr::null()) as usize;
    let mut raisons = Vec::new();
    let Some(pe) = Image::mapped(exe) else {
        log("messages: unreadable exe, guard not installed");
        return;
    };
    let Some((table, info)) = EXES.iter().filter(|t| crate::exe::for_this_game(t.nom)).find_map(|t| {
        verifier(&pe, t).map_err(|e| raisons.push(format!("{}: {e}", t.nom))).ok().map(|info| (t, info))
    }) else {
        log(&format!(
            "messages: unknown exe ({}), guard not installed",
            crate::exe::no_table(&raisons)
        ));
        return;
    };
    let image = |adresse: u64| exe + (adresse - BASE) as usize;
    for (r, retour) in RETOURS.iter().zip(table.retours) {
        r.store(image(retour), Ordering::Relaxed);
    }
    if let Err(reason) = &info.guard {
        log(&format!("messages: stale leader guard disabled: {reason}"));
    }
    if PLAYER_INFO.set(info).is_err() {
        return;
    }
    let at = image(table.lecture);
    match patch::install_at("lecture de champ", at, &PROLOGUE, at + PROLOGUE.len(), bgd_messages_lecture_stub as *const () as usize) {
        Ok(t) => {
            TRAMP.store(t, Ordering::Relaxed);
            log(&format!("messages: guard installed ({}, field read at exe+{:#x}, {} sites)", table.nom, at - exe, SITES.len()));
            match installer_messages(exe, table) {
                Ok(()) => log("messages : NetGameConfig et NetPlayerInfo abîmés écartés"),
                Err(e) => log(&format!("messages : {e}, messages de configuration non surveillés")),
            }
        }
        Err(e) => log(&format!("messages : {e}, garde absente")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE_DIR: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam";

    /// The file of each exe, in the order of `EXES`.
    const FICHIERS: [&str; 6] = ["CivilizationVI_DX12.exe", "CivilizationVI.exe", "CivilizationVI_DX12.exe", "CivilizationVI.exe", "CivilizationVI_DX12.exe", "CivilizationVI.exe"];

    fn flip(bytes: &mut [u8], rva: u32) {
        let pe = Image::file(bytes).unwrap();
        let offset = pe.at(rva, 1).unwrap().as_ptr() as usize - bytes.as_ptr() as usize;
        bytes[offset] ^= 1;
    }

    #[test]
    fn changed_leader_code_preserves_existing_guards() {
        for (i, table) in EXES.iter().enumerate() {
            let Ok(mut bytes) = std::fs::read(crate::test_exe(EXE_DIR, i, FICHIERS[i])) else { continue };
            let pe = Image::file(&bytes).unwrap();
            let original = verifier(&pe, table).unwrap();
            if original.guard.is_err() && i >= 2 {
                continue;
            }
            assert!(original.guard.is_ok(), "{}", table.nom);
            let (vtable, lookup) = map_lookup(&pe, table).unwrap();
            let read = |address, n| pe.at((address - BASE) as u32, n).unwrap();
            let (view, _) = crate::snapshots::game_view_test(table.nom, read).unwrap();
            let call = (table.traitement_joueur.0 - BASE) as u32 + 0x35;
            let copy = pe.rel32_target(call).unwrap();
            for rva in [(view - BASE) as u32 + 13, copy + 0x13, copy - 0xe10 + 0x24, vtable + 0x58, lookup + 0x40] {
                flip(&mut bytes, rva);
                let info = verifier(&Image::file(&bytes).unwrap(), table).unwrap();
                assert_eq!(info.configuration, original.configuration);
                assert!(info.guard.is_err(), "{}: {rva:#x}", table.nom);
                flip(&mut bytes, rva);
            }
        }
    }

    #[test]
    fn changed_original_fingerprint_refuses_all_guards() {
        for (i, table) in EXES.iter().enumerate() {
            let Ok(mut bytes) = std::fs::read(crate::test_exe(EXE_DIR, i, FICHIERS[i])) else { continue };
            for address in [table.lecture, table.singleton.0, table.traitement_joueur.0, table.vtables[1].0] {
                let rva = (address - BASE) as u32;
                flip(&mut bytes, rva);
                assert!(verifier(&Image::file(&bytes).unwrap(), table).is_err(), "{}: {rva:#x}", table.nom);
                flip(&mut bytes, rva);
            }
        }
    }

    /// Each table matches its own installed exe, and only that one.
    #[test]
    fn octets_dans_les_exes() {
        for (i, nom) in FICHIERS.iter().enumerate() {
            let Ok(fichier) = std::fs::read(crate::test_exe(EXE_DIR, i, nom)) else {
                eprintln!("{nom} missing, test skipped");
                continue;
            };
            let pe = Image::file(&fichier).unwrap();
            for (j, table) in EXES.iter().enumerate() {
                let resultat = verifier(&pe, table);
                if i == j {
                    let info = resultat.unwrap();
                    assert_eq!(info.configuration as u64, table.configuration);
                    if i < 2 {
                        info.guard.unwrap();
                    }
                } else {
                    assert!(resultat.is_err(), "the {} table must not match {nom}", table.nom);
                }
            }
        }
    }
}
