//! Départ et fin de tour simultanés (option de partie « No First/Last moves (BGD) », voir
//! depart_tour/README.md). Entre l'activation locale du tour et le départ donné par l'hôte, les
//! ordres du joueur ne partent pas et son minuteur de tour est gelé. Rien ne touche la simulation :
//! un ordre retenu n'existe nulle part, un minuteur est local.
//!
//! - **Envoi des ordres** (GameCore) : tout message sortant passe par `1800366b0`
//!   (`Messages_Manager.cpp`, journal `GameCore SEND: %s`), qui le sérialise puis le remet à l'exe.
//!   L'ordre local n'est exécuté qu'à son retour du réseau. Le détour ne rappelle pas l'original
//!   pour les ordres du joueur pendant l'attente (`bloque`).
//! - **Minuteur** (exe) : `1400f8590` (DX12), retrouvée par signature dans les deux exe, met en
//!   pause ou relance les deux chronos du gestionnaire de tour (départ, cumul, en marche, en
//!   `+0x18/+0x20/+0x28` et `+0x30/+0x38/+0x40`). Le temps écoulé (`1400f4df0`) qu'affichent
//!   l'interface et que lit la fin de tour automatique en dépend. Pendant l'attente, le détour les
//!   tient arrêtés à zéro ; au départ, il les remet à zéro puis laisse l'original les relancer.
//! - **Publication des événements GameCore** (exe) : refaite par `hook_publier` pour s'arrêter,
//!   une fois armée, juste avant l'activation du tour local. L'interface reste dans le passage
//!   de tour jusqu'au départ ; les événements retenus partent alors dans l'ordre.
//!
//! Le protocole (signaux du chat caché `.bgd_pret` / `.bgd_depart`) est en Lua : `ui_depart.lua`,
//! ajouté à `InGame.lua`, et `ui_depart_chat.lua`, ajouté à `ChatPanel.lua`, qui cache ces signaux
//! sauf avec `depart_signaux=on`.

use crate::exe::{is_file, rd, text_section};
use crate::patch::{self, Site};
use crate::{log, pol, win};
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicUsize, Ordering};
use std::sync::OnceLock;

const ENVOI: Site = Site {
    name: "envoi des messages de GameCore",
    address: 0x1_8003_66b0,
    // push rbp / push rbx / push rdi / push r14 / push r15 / lea rbp,[rsp-5b0h]
    expected: &[0x40, 0x55, 0x53, 0x57, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0xac, 0x24, 0x50, 0xfa, 0xff, 0xff],
    copy: (0, 16),
    resume: 16,
};

/// Pause et reprise des chronos du tour, `1400f8590` en DX12 : prologue (15 octets sans
/// instruction relative), appels à `140100ce0`, `140102d80`, `140101ce0` (rel32 libres), test de
/// `TURNTIMER_NONE` (`0xa5196dab`), puis lecture de `+0x28` et `+0x18`. Unique dans les deux exe.
const MINUTEUR_SIG: &[Option<u8>] = &sig(&[
    "48", "89", "5c", "24", "08", "48", "89", "74", "24", "10", "57", "48", "83", "ec", "20", "48", "8b", "f1", "e8", "?", "?", "?",
    "?", "48", "8b", "c8", "48", "8b", "d8", "e8", "?", "?", "?", "?", "48", "8b", "cb", "0f", "b6", "f8", "e8", "?", "?", "?", "?",
    "3d", "ab", "6d", "19", "a5", "0f", "95", "c0", "40", "84", "ff", "75", "5c", "84", "c0", "74", "58", "40", "38", "7e", "28",
    "75", "1c", "48", "8b", "5e", "18", "e8",
]);
const MINUTEUR_PROLOGUE: usize = 15;
/// Porte de la fin de tour automatique, `1400f5740` dans le projet Ghidra (civ6exe1105) : la fin
/// de tour que l'exe envoie quand le minuteur est écoulé (`1400f7fb0`, « Turn Timer Sending
/// TurnComplete ») ne part que si elle rend 1. Elle reçoit le gestionnaire du tour, le même `this`
/// que la pause du minuteur, et ne fait que lire : minuteur différent de `TURNTIMER_NONE`, drapeaux
/// `+0xf` et `+0xe` à 0, tour en cours différent de `GAME_START_TURN`. `+0xe` vaut 1 à la mise en
/// place du gestionnaire (chaque chargement, `1400f53e0`) jusqu'au premier `TurnEnd` (`1400f62e0`),
/// qui lève `+0xf` jusqu'à l'activation du tour local suivante (`1400f6140`). Au premier tour d'une
/// partie et au premier tour après un chargement, le minuteur écoulé ne finit donc pas le tour
/// (`UI.IsTurnTimerElapsed` ne teste que le type et le temps). Rapport BGE-5CDE64. Unique dans les
/// exe .58 et .74, DX11 et DX12.
const PORTE_SIG: &[Option<u8>] = &sig(&[
    "48", "89", "5c", "24", "08", "48", "89", "74", "24", "10", "57", "48", "83", "ec", "20", "48", "8b", "f9", "e8", "?", "?", "?",
    "?", "48", "8b", "c8", "48", "8b", "f0", "e8", "?", "?", "?", "?", "3d", "ab", "6d", "19", "a5", "74", "5f", "48", "8b", "8f",
    "50", "04", "00", "00", "48", "8b", "11", "ff", "92", "98", "00", "00", "00", "80", "7f", "0f", "00", "48", "8b", "d8", "75",
    "38", "80", "7f", "0e", "00", "75", "32", "48", "8b", "00", "48", "8b", "cb", "ff", "50", "58", "48", "8b", "ce", "8b", "f8",
    "e8", "?", "?", "?", "?", "3b", "f8", "74", "1b",
]);
/// Chronos : (départ QPC, cumul en secondes f64, en marche u8).
const CHRONOS: [(usize, usize, usize); 2] = [(0x18, 0x20, 0x28), (0x30, 0x38, 0x40)];

/// Drapeau du gestionnaire du tour « pas encore de `TurnEnd` depuis le chargement » : levé, il ferme
/// la porte de la fin de tour automatique (`cmp byte [this+0xe],0` dans la porte elle-même, que la
/// signature ou l'empreinte vérifie ; elle est seule à le lire).
const PREMIER_TOUR: usize = 0xe;

/// Publication des événements GameCore vers l'interface, `14006e5d0` dans le projet Ghidra (DX12 ;
/// `14006e2c0` dans l'exe installé, `14006d2f0` en DX11), appelée à chaque image par
/// `Civ6App_PublishEvents` quand le thread GameCore est libre. Octets identiques dans les deux exe
/// hors déplacements relatifs (jokers). Unique dans les deux exe.
const PUBLIER_SIG: &[Option<u8>] = &sig(&[
    "4c", "8b", "dc", "57", "48", "81", "ec", "90", "00", "00", "00", "48", "8b", "f9", "33", "c0", "b9", "01", "00", "00", "00", "f0", "0f", "b1",
    "8f", "c0", "48", "00", "00", "0f", "85", "d7", "01", "00", "00", "49", "89", "5b", "18", "49", "89", "6b", "f0", "33", "ed", "49", "89", "73",
    "e8", "4d", "89", "73", "e0", "4d", "89", "7b", "d8", "4c", "8d", "3d", "?", "?", "?", "?", "8b", "47", "04", "48", "8d", "1c", "c0", "48",
    "c1", "e3", "04", "48", "03", "df", "48", "8d", "4b", "20", "e8", "?", "?", "?", "?", "48", "8d", "4b", "20", "e8", "?", "?", "?", "?",
    "8b", "43", "50", "4c", "8d", "77", "20", "ff", "c8", "83", "e0", "01", "48", "8d", "04", "40", "8b", "4c", "c3", "30", "39", "4b", "54", "0f",
    "47", "4b", "54", "89", "4b", "54", "8b", "47", "04", "48", "8d", "0c", "c0", "48", "c1", "e1", "04", "4c", "03", "f1", "41", "8b", "46", "30",
    "ff", "c8", "83", "e0", "01", "48", "8d", "04", "40", "49", "8d", "34", "c6", "41", "8b", "46", "30", "ff", "c8", "83", "e0", "01", "48", "8d",
    "04", "40", "41", "39", "6c", "c6", "10", "49", "8d", "1c", "c6", "75", "2a", "8b", "53", "08", "85", "d2", "75", "0d", "ff", "c2", "45", "33",
    "c0", "48", "8b", "cb", "e8", "?", "?", "?", "?", "8b", "43", "10", "48", "03", "03", "74", "03", "40", "88", "28", "ff", "43", "10", "48",
    "8b", "0b", "ff", "4b", "10", "eb", "03", "48", "8b", "0b", "41", "8b", "46", "3c", "48", "03", "c1", "48", "85", "f6", "0f", "84", "e0", "00",
    "00", "00", "44", "8b", "47", "04", "4c", "8d", "4f", "20", "48", "8b", "d6", "4b", "8d", "0c", "c0", "48", "c1", "e1", "04", "4c", "03", "c9",
    "49", "39", "69", "40", "74", "4b", "4c", "89", "4c", "24", "38", "48", "8d", "4c", "24", "30", "48", "89", "4c", "24", "68", "4c", "8d", "8f",
    "b0", "00", "00", "00", "4b", "8d", "0c", "c0", "48", "89", "84", "24", "a0", "00", "00", "00", "48", "c1", "e1", "0b", "48", "8d", "44", "24",
    "30", "4c", "03", "c9", "4c", "89", "7c", "24", "30", "48", "8d", "4f", "08", "48", "89", "44", "24", "20", "4c", "8d", "84", "24", "a0", "00",
    "00", "00", "e8", "?", "?", "?", "?", "eb", "30", "4b", "8d", "0c", "c0", "48", "89", "6c", "24", "68", "48", "c1", "e1", "0b", "4c", "8d",
    "8f", "b0", "00", "00", "00", "4c", "03", "c9", "48", "89", "84", "24", "a8", "00", "00", "00", "48", "8d", "4f", "08", "4c", "8d", "84", "24",
    "a8", "00", "00", "00", "e8", "?", "?", "?", "?", "84", "c0", "8b",
]);
/// `mov r11,rsp / push rdi / sub rsp,90h / mov rdi,rcx / xor eax,eax` : rien de relatif.
const PUBLIER_PROLOGUE: usize = 16;
/// Appels dans la publication : tassement de la file lue (`14005f590`), transfert de la file
/// écrite par GameCore (`14006ea00`), distribution sans enregistreur (`1400603a0`).
const APPEL_TASSER: usize = 0x52;
const APPEL_TRANSFERER: usize = 0x5b;
const APPEL_DISTRIBUER: usize = 0x184;
/// Distribution avec observateur de file (`140060450`), et `lea r15,[rip+…]` de la table du
/// foncteur qu'on lui passe (`140fba430`) : déplacement en `+0x3c`, instruction suivante en `+0x40`.
const APPEL_DISTRIBUER_OBS: usize = 0x152;
const LEA_FONCTEUR: usize = 0x39;

/// File d'événements (`publieur + 0x20 + i * 0x90`) : deux tampons de 0x18 octets (adresse,
/// capacité u32 en `+8`, taille u32 en `+0x10`), compteur de bascule en `+0x30` (le tampon lu est
/// `(compteur - 1) & 1`), taille maximale vue en `+0x34`, décalage déjà distribué en `+0x3c`,
/// enregistreur en `+0x40` (nul en partie).
const F_BASCULE: usize = 0x30;
const F_MAX: usize = 0x34;
const F_LU: usize = 0x3c;
const F_ENREGISTREUR: usize = 0x40;
/// Publieur (`1412fde40`) : jeu courant en `+4`, garde de réentrée en `+0x48c0`, table des types
/// (0x30 octets par type, fonction de distribution en `+0x20`) en `+0xb0 + i * 0x4800`.
const P_GARDE: usize = 0x48c0;
/// Enregistrement : taille u32 en `+0`, type u32 en `+4`, données en `+0x50`.
const E_TYPE: usize = 4;
const E_DONNEES: usize = 0x50;
/// Types d'événement, dans l'ordre de leur enregistrement (`1400dc7c0`, à partir de 1) :
/// `GameCoreEvent::LocalPlayerTurnBegin` est le 8e, `GameCoreEvent::PlayerTurnActivated` le 15e
/// (joueur en `+4` des données, comme le lit le minuteur `1400f6300`). Vérifiés au chargement par
/// la table des noms (`141302758`).
const TYPE_DEBUT_LOCAL: u32 = 8;
const TYPE_ACTIVE: u32 = 15;
const ACTIVE_JOUEUR: usize = 4;
const NOMS_TYPES: [(&[u8], u32); 3] = [
    (b"GameCoreEvent::EndTurnDirty\0", 1),
    (b"GameCoreEvent::LocalPlayerTurnBegin\0", TYPE_DEBUT_LOCAL),
    (b"GameCoreEvent::PlayerTurnActivated\0", TYPE_ACTIVE),
];

const fn hex(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => panic!("chiffre hexadécimal attendu"),
    }
}

const fn sig<const N: usize>(s: &[&str; N]) -> [Option<u8>; N] {
    let mut out = [None; N];
    let mut i = 0;
    while i < N {
        let b = s[i].as_bytes();
        if b[0] != b'?' {
            out[i] = Some(hex(b[0]) * 16 + hex(b[1]));
        }
        i += 1;
    }
    out
}

pub fn find_sig(hay: &[u8], pat: &[Option<u8>]) -> Vec<usize> {
    hay.windows(pat.len())
        .enumerate()
        .filter(|(_, w)| w.iter().zip(pat).all(|(a, b)| b.is_none_or(|b| *a == b)))
        .map(|(i, _)| i)
        .collect()
}

// Types de message (`+0x08`, u32) que le joueur ne peut pas envoyer pendant l'attente. Relevés
// dans leurs constructeurs (depart_tour/README.md). `CivicsCommand` (choix de recherche ou de
// dogme), `PlayerTurnComplete`, `GameTurnComplete`, `GameUpdate` passent.
const UNIT_COMMAND: u32 = 0x4938_30af;
const UNIT_OPERATION: u32 = 0x8c0f_3f36;
const CITY_COMMAND: u32 = 0x346b_0a13;
const CITY_OPERATION: u32 = 0x7ce9_adc2;
const DIPLOMACY_ACTION: u32 = 0xa797_ad1c;
const DIPLOMACY_SESSION: u32 = 0x08a6_cf5f;
const DIPLOMACY_STATEMENT: u32 = 0xa417_2391;
const PLAYER_OPERATION: u32 = 0xc45d_e12f;
const BLOQUES: [u32; 7] =
    [UNIT_COMMAND, UNIT_OPERATION, CITY_COMMAND, CITY_OPERATION, DIPLOMACY_ACTION, DIPLOMACY_SESSION, DIPLOMACY_STATEMENT];
/// `PlayerOperation` : joueur en `+0x18`, opération en `+0x20`.
const PO_JOUEUR: usize = 0x18;
const PO_OPERATION: usize = 0x20;
/// Nom du message (`char*`), pour le journal.
const M_NOM: usize = 0x10;

/// Garde-fou : sans départ reçu, l'attente se lève d'elle-même au premier ordre tenté après ce
/// délai (hôte parti, migration ratée, signal perdu).
const SECURITE_S: f64 = 120.0;
const MAX_LOGS: u32 = 30;

static GC_BASE: AtomicUsize = AtomicUsize::new(0);
static ENVOI_TRAMP: AtomicUsize = AtomicUsize::new(0);
static MINUTEUR_SITE: AtomicUsize = AtomicUsize::new(0);
static MINUTEUR_TRAMP: AtomicUsize = AtomicUsize::new(0);
/// Gestionnaire du tour, vu au dernier appel de la pause (`this`).
static MINUTEUR_THIS: AtomicUsize = AtomicUsize::new(0);
/// Porte de la fin de tour automatique (`PORTE_SIG`), 0 si introuvable.
static PORTE: AtomicUsize = AtomicUsize::new(0);

static PUBLIER_SITE: AtomicUsize = AtomicUsize::new(0);
static PUBLIER_TRAMP: AtomicUsize = AtomicUsize::new(0);
static TASSER: AtomicUsize = AtomicUsize::new(0);
static TRANSFERER: AtomicUsize = AtomicUsize::new(0);
static DISTRIBUER: AtomicUsize = AtomicUsize::new(0);
static DISTRIBUER_OBS: AtomicUsize = AtomicUsize::new(0);
static FONCTEUR_VTABLE: AtomicUsize = AtomicUsize::new(0);
static VARIANTE_VUE: AtomicBool = AtomicBool::new(false);
/// Lignes de diagnostic : passages des types 8 et 15 dans la publication (par partie).
static DIAG: AtomicU32 = AtomicU32::new(0);
const MAX_DIAG: u32 = 40;
/// L'activation du prochain tour local sera retenue (posé par le Lua à chaque fin de tour).
static ARME: AtomicBool = AtomicBool::new(false);
/// La publication est arrêtée juste avant l'activation du tour local : l'interface est encore
/// dans le passage de tour.
static RETENU: AtomicBool = AtomicBool::new(false);
/// Au départ : la publication reprend aux événements retenus, sans tasser la file avant.
static REPRISE: AtomicBool = AtomicBool::new(false);

static ATTENTE: AtomicBool = AtomicBool::new(false);
static DEPUIS: AtomicI64 = AtomicI64::new(0);
static JOUEUR: AtomicI32 = AtomicI32::new(-1);
static EXECUTE_SCRIPT: AtomicU32 = AtomicU32::new(0);
static REJETS: AtomicU32 = AtomicU32::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);
static SIGNAUX: AtomicBool = AtomicBool::new(false);

/// `depart_signaux=on|off` (off) : les signaux `.bgd_` restent visibles dans le chat.
pub fn set_signaux(on: bool) {
    SIGNAUX.store(on, Ordering::Relaxed);
}

fn qpc_freq() -> f64 {
    let mut f = 0i64;
    unsafe { win::QueryPerformanceFrequency(&mut f) };
    f.max(1) as f64
}

fn attente_s() -> f64 {
    (win::qpc() - DEPUIS.load(Ordering::Relaxed)) as f64 / qpc_freq()
}

/// Le message est-il un ordre du joueur, retenu pendant l'attente ?
unsafe fn bloque(msg: usize) -> bool {
    let kind = rd::<u32>(msg + 8);
    if BLOQUES.contains(&kind) {
        return true;
    }
    kind == PLAYER_OPERATION
        && rd::<i32>(msg + PO_JOUEUR) == JOUEUR.load(Ordering::Relaxed)
        && rd::<u32>(msg + PO_OPERATION) != EXECUTE_SCRIPT.load(Ordering::Relaxed)
}

unsafe fn nom(msg: usize) -> String {
    let p = rd::<usize>(msg + M_NOM);
    if p == 0 { "?".into() } else { CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned() }
}

type Fn8 = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> usize;

unsafe extern "system" fn hook_envoi(a: usize, b: usize, c: usize, d: usize, e: usize, f: usize, g: usize, h: usize) -> usize {
    if a != 0 && ATTENTE.load(Ordering::Relaxed) && bloque(a) {
        if attente_s() > SECURITE_S {
            partir("délai de sécurité dépassé");
        } else {
            let n = REJETS.fetch_add(1, Ordering::Relaxed) + 1;
            if LOGS.fetch_add(1, Ordering::Relaxed) < MAX_LOGS {
                log(&format!("depart : {} retenu, tour pas encore lancé ({n})", nom(a)));
            }
            return 0;
        }
    }
    let real: Fn8 = std::mem::transmute(ENVOI_TRAMP.load(Ordering::Relaxed));
    real(a, b, c, d, e, f, g, h)
}

/// Arrête les deux chronos à zéro : le temps écoulé reste nul, le minuteur affiche tout son temps.
unsafe fn chronos_a_zero(this: usize) {
    let now = win::qpc();
    for (depart, cumul, marche) in CHRONOS {
        *((this + depart) as *mut i64) = now;
        *((this + cumul) as *mut f64) = 0.0;
        *((this + marche) as *mut u8) = 0;
    }
}

unsafe extern "system" fn hook_minuteur(this: usize) {
    if this != 0 {
        MINUTEUR_THIS.store(this, Ordering::Relaxed);
        if ATTENTE.load(Ordering::Relaxed) {
            chronos_a_zero(this);
            return;
        }
    }
    let real: unsafe extern "system" fn(usize) = std::mem::transmute(MINUTEUR_TRAMP.load(Ordering::Relaxed));
    real(this)
}

type Distribuer = unsafe extern "system" fn(usize, *const [usize; 3], *mut usize, usize) -> u8;
type DistribuerObs = unsafe extern "system" fn(usize, *const [usize; 3], *mut usize, usize, usize) -> u8;

/// L'enregistrement est-il l'activation du tour local ?
unsafe fn activation_locale(rec: usize) -> bool {
    match rd::<u32>(rec + E_TYPE) {
        TYPE_DEBUT_LOCAL => true,
        TYPE_ACTIVE => rd::<i32>(rec + E_DONNEES + ACTIVE_JOUEUR) == JOUEUR.load(Ordering::Relaxed),
        _ => false,
    }
}

/// Publication des événements GameCore, refaite à l'identique (tasser, transférer, distribuer
/// jusqu'à épuisement), mais un enregistrement à la fois : armée, elle s'arrête devant
/// l'activation du tour local et la garde pour le départ. Les événements qui suivent restent dans
/// les files, dans l'ordre, et partent avec elle.
unsafe extern "system" fn hook_publier(p: usize) {
    let garde = &*((p + P_GARDE) as *const AtomicU32);
    if garde.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed).is_err() {
        return;
    }
    if RETENU.load(Ordering::Relaxed) && attente_s() > SECURITE_S {
        partir("délai de sécurité dépassé, interface retenue");
    }
    if RETENU.load(Ordering::Relaxed) {
        garde.store(0, Ordering::Release);
        return;
    }
    let tasser: unsafe extern "system" fn(usize) = std::mem::transmute(TASSER.load(Ordering::Relaxed));
    let transferer: unsafe extern "system" fn(usize) = std::mem::transmute(TRANSFERER.load(Ordering::Relaxed));
    let distribuer: Distribuer = std::mem::transmute(DISTRIBUER.load(Ordering::Relaxed));
    let distribuer_obs: DistribuerObs = std::mem::transmute(DISTRIBUER_OBS.load(Ordering::Relaxed));
    // Reprise : les enregistrements retenus sont encore dans la file lue, après le décalage
    // distribué ; un tassement les effacerait.
    let mut reprise = REPRISE.swap(false, Ordering::Relaxed);
    loop {
        let jeu = rd::<u32>(p + 4) as usize;
        let q = p + 0x20 + jeu * 0x90;
        if !reprise {
            tasser(q);
            transferer(q);
        }
        reprise = false;
        let tampon = q + (rd::<u32>(q + F_BASCULE).wrapping_sub(1) & 1) as usize * 0x18;
        let taille = rd::<u32>(tampon + 0x10);
        let max = (q + F_MAX) as *mut u32;
        if taille > *max {
            *max = taille;
        }
        let base = rd::<usize>(tampon);
        let table = p + 0xb0 + jeu * 0x4800;
        let fin = base + taille as usize;
        let mut cur = base + rd::<u32>(q + F_LU) as usize;
        let mut distribue = false;
        // Observateur de la file (`q + 0x40`, présent en partie) : l'originale passe alors par
        // `140060450` avec un foncteur sur la pile (table `140fba430`, file en `+8`, pointeur sur
        // lui-même en `+0x38`), détruit après par sa méthode `+0x20`.
        let observe = rd::<usize>(q + F_ENREGISTREUR) != 0;
        let mut foncteur = [0usize; 8];
        foncteur[0] = FONCTEUR_VTABLE.load(Ordering::Relaxed);
        foncteur[1] = q;
        foncteur[7] = foncteur.as_mut_ptr() as usize;
        if !VARIANTE_VUE.swap(true, Ordering::Relaxed) {
            log(&format!("depart : publication {} observateur de file", if observe { "avec" } else { "sans" }));
        }
        let mut retenu = false;
        while taille != 0 && cur < fin {
            let genre = rd::<u32>(cur + E_TYPE);
            if (genre == TYPE_DEBUT_LOCAL || genre == TYPE_ACTIVE) && DIAG.fetch_add(1, Ordering::Relaxed) < MAX_DIAG {
                // Only a "turn activated" event carries a player.
                let joueur = if genre == TYPE_ACTIVE { format!(" (player {})", rd::<i32>(cur + E_DONNEES + ACTIVE_JOUEUR)) } else { String::new() };
                log(&format!("depart: event type {genre}{joueur} published, {}", if ARME.load(Ordering::Relaxed) { "armed" } else { "not armed" }));
            }
            if ARME.load(Ordering::Relaxed) && activation_locale(cur) {
                *((q + F_LU) as *mut u32) = (cur - base) as u32;
                ARME.store(false, Ordering::Relaxed);
                RETENU.store(true, Ordering::Relaxed);
                attendre(JOUEUR.load(Ordering::Relaxed), EXECUTE_SCRIPT.load(Ordering::Relaxed));
                log(&format!("depart : interface retenue avant le début du tour (type {genre})"));
                retenu = true;
                break;
            }
            // Le distributeur va jusqu'à la fin du tampon qu'on lui donne : un tampon réduit à
            // cet enregistrement.
            let suivant = cur + rd::<u32>(cur) as usize;
            let un = [base, 0, suivant - base];
            let mut c = cur;
            if observe {
                distribuer_obs(p + 8, &un, &mut c, table, foncteur.as_mut_ptr() as usize);
            } else {
                distribuer(p + 8, &un, &mut c, table);
            }
            cur = suivant;
            distribue = true;
        }
        if observe {
            let detruire: unsafe extern "system" fn(usize, u8) = std::mem::transmute(rd::<usize>(foncteur[0] + 0x20));
            detruire(foncteur.as_mut_ptr() as usize, 0);
        }
        if retenu {
            garde.store(0, Ordering::Release);
            return;
        }
        *((q + F_LU) as *mut u32) = rd::<u32>(tampon + 0x10);
        if !distribue {
            break;
        }
    }
    garde.store(0, Ordering::Release);
}

/// Les types 8 et 15 sont-ils bien ceux qu'on croit ? La table des noms d'événements (remplie au
/// lancement par `1400dc7c0`, un pointeur par type à partir de 1) est cherchée dans `.data`.
unsafe fn verifier_types(exe: usize) -> Result<(), String> {
    let sections = sections(exe);
    let section = |nom: &[u8]| {
        sections.iter().find(|s| s.0.starts_with(nom)).map(|s| std::slice::from_raw_parts(s.1 as *const u8, s.2))
    };
    let rdata = section(b".rdata\0").ok_or(".rdata introuvable")?;
    let data = section(b".data\0").ok_or(".data introuvable")?;
    let mut chaines = [0usize; 3];
    for (i, (nom, _)) in NOMS_TYPES.iter().enumerate() {
        // Chaîne entière : précédée d'un zéro (pas la fin d'un nom plus long).
        let at = rdata
            .windows(nom.len() + 1)
            .position(|w| w[0] == 0 && &w[1..] == *nom)
            .ok_or_else(|| format!("{} introuvable", String::from_utf8_lossy(&nom[..nom.len() - 1])))?;
        chaines[i] = rdata.as_ptr() as usize + at + 1;
    }
    let qword = |at: usize| (at + 8 <= data.len()).then(|| usize::from_le_bytes(data[at..at + 8].try_into().unwrap()));
    for at in (0..data.len().saturating_sub(8)).step_by(8) {
        if qword(at) != Some(chaines[0]) {
            continue;
        }
        let ok = NOMS_TYPES.iter().zip(chaines).all(|((_, t), c)| qword(at + (*t as usize - 1) * 8) == Some(c));
        if ok {
            return Ok(());
        }
    }
    Err("table des noms d'événements introuvable ou différente".into())
}

/// Sections du module : (nom, début, taille virtuelle).
unsafe fn sections(module: usize) -> Vec<([u8; 8], usize, usize)> {
    let nt = module + rd::<u32>(module + 0x3c) as usize;
    let count = rd::<u16>(nt + 6) as usize;
    let first = nt + 24 + rd::<u16>(nt + 20) as usize;
    (0..count)
        .map(|i| first + 40 * i)
        .map(|s| (rd::<[u8; 8]>(s), module + rd::<u32>(s + 12) as usize, rd::<u32>(s + 8) as usize))
        .collect()
}

/// Cible d'un `call rel32` en `at`.
unsafe fn cible_appel(at: usize) -> Option<usize> {
    (rd::<u8>(at) == 0xe8).then(|| (at as i64 + 5 + rd::<i32>(at + 1) as i64) as usize)
}

/// Arme la retenue : la prochaine activation du tour de `joueur` restera dans la file.
fn armer(joueur: i32, execute_script: u32) {
    if PUBLIER_TRAMP.load(Ordering::Relaxed) == 0 {
        return;
    }
    JOUEUR.store(joueur, Ordering::Relaxed);
    EXECUTE_SCRIPT.store(execute_script, Ordering::Relaxed);
    if !ARME.swap(true, Ordering::Relaxed) {
        log(&format!("depart : armé pour le prochain tour (joueur {joueur})"));
    }
}

/// Entre en attente : ordres du joueur `joueur` retenus, minuteur gelé à zéro.
unsafe fn attendre(joueur: i32, execute_script: u32) {
    JOUEUR.store(joueur, Ordering::Relaxed);
    EXECUTE_SCRIPT.store(execute_script, Ordering::Relaxed);
    REJETS.store(0, Ordering::Relaxed);
    DEPUIS.store(win::qpc(), Ordering::Relaxed);
    ATTENTE.store(true, Ordering::Relaxed);
    let this = MINUTEUR_THIS.load(Ordering::Relaxed);
    if this != 0 && MINUTEUR_TRAMP.load(Ordering::Relaxed) != 0 {
        chronos_a_zero(this);
    }
    log(&format!("depart : attente (joueur {joueur})"));
}

/// Fin de tour forcée par l'hôte (option « No First/Last moves (BGD) ») : ce temps est ajouté au cumul
/// des deux chronos. Le temps écoulé dépasse la limite, l'exe envoie lui-même le `TurnComplete` du
/// joueur local à l'image suivante (`1400f8170`) et refuse d'annuler la fin de tour (`1401c9c10`).
const FORCE_S: f64 = 1.0e6;
static FORCE: AtomicBool = AtomicBool::new(false);

/// Force la fin du tour local. Rend faux si le minuteur n'a pas encore été vu.
unsafe fn fin_forcer() -> bool {
    let this = MINUTEUR_THIS.load(Ordering::Relaxed);
    if this == 0 || MINUTEUR_TRAMP.load(Ordering::Relaxed) == 0 {
        return false;
    }
    if ATTENTE.swap(false, Ordering::Relaxed) {
        log("depart : attente levée par la fin du tour");
    }
    lacher();
    for (_, cumul, _) in CHRONOS {
        let p = (this + cumul) as *mut f64;
        if *p < FORCE_S {
            *p += FORCE_S;
        }
    }
    FORCE.store(true, Ordering::Relaxed);
    log("depart : fin du tour forcée (minuteur de l'hôte écoulé)");
    true
}

/// Début du tour ou du segment suivant (congrès compris) après une fin forcée : chronos remis à
/// zéro et relancés. Retirer seulement le temps ajouté ne suffit pas : l'exe ne remet pas toujours
/// le temps écoulé à zéro au changement de segment. Rapport BGE-9E21BE : fin forcée pendant une
/// réactivation du tour (automatisation), puis segment de congrès ouvert avec 167 s écoulées pour
/// une limite de 165 s ; l'exe a fini le tour du congrès 2 s après son ouverture, sans vote.
unsafe fn fin_lever() {
    if !FORCE.swap(false, Ordering::Relaxed) {
        return;
    }
    let this = MINUTEUR_THIS.load(Ordering::Relaxed);
    let tramp = MINUTEUR_TRAMP.load(Ordering::Relaxed);
    if this == 0 || tramp == 0 {
        return;
    }
    chronos_a_zero(this);
    // Pendant l'attente du départ simultané, le minuteur reste gelé : `partir` le relancera.
    if !ATTENTE.load(Ordering::Relaxed) {
        let real: unsafe extern "system" fn(usize) = std::mem::transmute(tramp);
        real(this);
    }
    log("depart : fin forcée levée, minuteur remis à zéro");
}

/// Rend à l'interface l'activation retenue : elle part à la prochaine publication.
fn lacher() -> bool {
    let retenu = RETENU.swap(false, Ordering::Relaxed);
    if retenu {
        REPRISE.store(true, Ordering::Relaxed);
    }
    retenu
}

/// Lève l'attente : ordres libres, activation du tour rendue à l'interface, minuteur relancé de
/// zéro (sauf partie en pause, que l'original respecte). Rend vrai si l'on attendait.
fn partir(pourquoi: &str) -> bool {
    let retenu = lacher();
    if !ATTENTE.swap(false, Ordering::Relaxed) {
        return retenu;
    }
    unsafe {
        let this = MINUTEUR_THIS.load(Ordering::Relaxed);
        let tramp = MINUTEUR_TRAMP.load(Ordering::Relaxed);
        if this != 0 && tramp != 0 {
            chronos_a_zero(this);
            let real: unsafe extern "system" fn(usize) = std::mem::transmute(tramp);
            real(this);
        }
    }
    log(&format!("depart : parti ({pourquoi}, {:.1} s d'attente, {} ordres retenus)", attente_s(), REJETS.load(Ordering::Relaxed)));
    true
}

// ---------------------------------------------------------------------------------------------
// Fonctions natives, posées dans les contextes de `ui_depart.lua` et `ui_depart_chat.lua`.

type LuaCFn = unsafe extern "C-unwind" fn(*mut c_void) -> i32;

struct Hks {
    push_closure: unsafe extern "C-unwind" fn(*mut c_void, LuaCFn, i32, *const c_char, i32),
    set_field: unsafe extern "C-unwind" fn(*mut c_void, i32, *const c_char),
    cpcall: unsafe extern "C-unwind" fn(*mut c_void, LuaCFn, *mut c_void) -> i32,
    set_top: unsafe extern "C-unwind" fn(*mut c_void, i32),
    to_number: unsafe extern "C-unwind" fn(*mut c_void, i32) -> f64,
    to_lstring: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut usize) -> *const c_char,
    push_number: unsafe extern "C-unwind" fn(*mut c_void, f64),
}

static HKS: OnceLock<Option<Hks>> = OnceLock::new();

unsafe fn hks() -> Option<&'static Hks> {
    HKS.get_or_init(|| {
        let m = win::GetModuleHandleW(win::wide("HavokScript_FinalRelease.dll").as_ptr());
        if m.is_null() {
            return None;
        }
        let get = |name: &[u8]| {
            let p = win::GetProcAddress(m, name.as_ptr());
            (!p.is_null()).then_some(p)
        };
        Some(Hks {
            push_closure: std::mem::transmute(get(b"?hks_pushnamedcclosure@@YAXPEAUlua_State@@P6AH0@ZHPEBDH@Z\0")?),
            set_field: std::mem::transmute(get(b"?lua_setfield@@YAXPEAUlua_State@@HPEBD@Z\0")?),
            cpcall: std::mem::transmute(get(b"?lua_cpcall@@YAHPEAUlua_State@@P6AH0@ZPEAX@Z\0")?),
            set_top: std::mem::transmute(get(b"?lua_settop@@YAXPEAUlua_State@@H@Z\0")?),
            to_number: std::mem::transmute(get(b"?lua_tonumber@@YANPEAUlua_State@@H@Z\0")?),
            to_lstring: std::mem::transmute(get(b"?lua_tolstring@@YAPEBDPEAUlua_State@@HPEA_K@Z\0")?),
            push_number: std::mem::transmute(get(b"?lua_pushnumber@@YAXPEAUlua_State@@N@Z\0")?),
        })
    })
    .as_ref()
}

const LUA_GLOBALSINDEX: i32 = -10002;

/// `Civ6RolloverProxy_DepartDispo()` → 1 si cette machine peut retenir les ordres (détour posé)
/// et que les correctifs POL sont actifs (tous les humains ont BetterGameDLLs à la même version),
/// sinon 0 ; puis 1 si le minuteur est gelé avec, sinon 0 ; puis 1 si l'activation du tour peut
/// être retenue avant l'interface (publication détournée), sinon 0.
unsafe extern "C-unwind" fn lua_dispo(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let dispo = ENVOI_TRAMP.load(Ordering::Relaxed) != 0 && pol::actifs();
    (h.push_number)(l, dispo as u8 as f64);
    (h.push_number)(l, (MINUTEUR_TRAMP.load(Ordering::Relaxed) != 0) as u8 as f64);
    (h.push_number)(l, (PUBLIER_TRAMP.load(Ordering::Relaxed) != 0) as u8 as f64);
    3
}

/// `Civ6RolloverProxy_DepartArmer(joueur local, PlayerOperations.EXECUTE_SCRIPT)` : la prochaine
/// activation du tour local sera retenue avant l'interface.
unsafe extern "C-unwind" fn lua_armer(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    armer((h.to_number)(l, 1) as i32, (h.to_number)(l, 2) as i64 as u32);
    0
}

/// `Civ6RolloverProxy_DepartAttendre(joueur local, PlayerOperations.EXECUTE_SCRIPT)`.
unsafe extern "C-unwind" fn lua_attendre(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let joueur = (h.to_number)(l, 1) as i32;
    // Les hachages du jeu dépassent 2^31 : lus en nombre, rendus en u32.
    let exec = (h.to_number)(l, 2) as i64 as u32;
    attendre(joueur, exec);
    0
}

/// `Civ6RolloverProxy_DepartPartir(raison)` → 1 si l'on attendait.
unsafe extern "C-unwind" fn lua_partir(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let p = (h.to_lstring)(l, 1, std::ptr::null_mut());
    let raison = if p.is_null() { "départ".into() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
    (h.push_number)(l, partir(&raison) as u8 as f64);
    1
}

/// `Civ6RolloverProxy_DepartEtat()` → en attente (1|0), ordres retenus, secondes d'attente,
/// activation du tour retenue avant l'interface (1|0).
unsafe extern "C-unwind" fn lua_etat(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let on = ATTENTE.load(Ordering::Relaxed);
    (h.push_number)(l, on as u8 as f64);
    (h.push_number)(l, REJETS.load(Ordering::Relaxed) as f64);
    (h.push_number)(l, if on { attente_s() } else { 0.0 });
    (h.push_number)(l, RETENU.load(Ordering::Relaxed) as u8 as f64);
    4
}

/// `Civ6RolloverProxy_DepartSignaux()` → 1 si les signaux `.bgd_` restent visibles dans le chat.
unsafe extern "C-unwind" fn lua_signaux(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    (h.push_number)(l, SIGNAUX.load(Ordering::Relaxed) as u8 as f64);
    1
}

/// `Civ6RolloverProxy_FinForcer()` → 1 si la fin du tour local est forcée, 0 si le minuteur n'a
/// pas encore été vu.
unsafe extern "C-unwind" fn lua_fin_forcer(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    (h.push_number)(l, fin_forcer() as u8 as f64);
    1
}

/// `Civ6RolloverProxy_FinLever()` : au début du tour local (ou d'un segment de congrès), après une
/// fin forcée, minuteur remis à zéro.
unsafe extern "C-unwind" fn lua_fin_lever(_l: *mut c_void) -> i32 {
    fin_lever();
    0
}

/// La fin de tour automatique de l'exe partirait-elle si le minuteur était écoulé ? `None` tant que
/// le gestionnaire du tour n'a pas été vu ou si la porte est introuvable. Appelée depuis le Lua de
/// l'interface, sur le fil principal, comme la fin de tour automatique elle-même.
unsafe fn fin_auto() -> Option<bool> {
    let this = MINUTEUR_THIS.load(Ordering::Relaxed);
    let porte = PORTE.load(Ordering::Relaxed);
    if this == 0 || porte == 0 || MINUTEUR_TRAMP.load(Ordering::Relaxed) == 0 {
        return None;
    }
    let f: unsafe extern "system" fn(usize) -> u8 = std::mem::transmute(porte);
    Some(f(this) != 0)
}

/// Chronos à zéro, puis relancés par le code du jeu ; pendant l'attente du départ, ils restent gelés
/// (`partir` les relancera). `this` et le trampoline ont été vérifiés par l'appelant.
unsafe fn relancer_a_zero(this: usize) {
    chronos_a_zero(this);
    if !ATTENTE.load(Ordering::Relaxed) {
        let real: unsafe extern "system" fn(usize) = std::mem::transmute(MINUTEUR_TRAMP.load(Ordering::Relaxed));
        real(this);
    }
}

/// Le joueur veut annuler sa fin de tour, minuteur écoulé (rapport BGE-E92A71). Au premier tour après
/// un chargement, la porte est fermée : le minuteur écoulé ne finit pas le tour, mais l'interface
/// puis l'exe (`AppRequestTurnUnready`) refusent l'annulation. Les deux lisent ces chronos : remis à
/// zéro et relancés, l'annulation repasse par le chemin du jeu. 1 si c'est fait, 0 si la porte est
/// ouverte (refus normal : le minuteur finit le tour), 2 si l'hôte a forcé la fin du tour, 3 pendant
/// l'attente du départ ; `None` si on ne sait pas.
unsafe fn fin_reprendre() -> Option<u8> {
    if fin_auto()? {
        return Some(0);
    }
    if FORCE.load(Ordering::Relaxed) {
        return Some(2);
    }
    if ATTENTE.load(Ordering::Relaxed) {
        return Some(3);
    }
    relancer_a_zero(MINUTEUR_THIS.load(Ordering::Relaxed));
    log("depart : fin de tour reprise après un chargement, minuteur local remis à zéro");
    Some(1)
}

/// Ouvre la porte de la fin de tour automatique au premier tour après un rechargement de tout le
/// monde : le minuteur y finit le tour comme aux autres. Chronos remis à zéro, le temps du
/// chargement ne compte pas. 1 si elle vient d'être ouverte, 0 si elle l'était déjà ou reste fermée
/// pour une autre raison (pas de minuteur) ; `None` si on ne sait pas encore.
unsafe fn fin_ouvrir() -> Option<u8> {
    if fin_auto()? {
        return Some(0);
    }
    let this = MINUTEUR_THIS.load(Ordering::Relaxed);
    *((this + PREMIER_TOUR) as *mut u8) = 0;
    if fin_auto() != Some(true) {
        log("depart : fin de tour automatique toujours fermée après le rechargement (pas de minuteur ?)");
        return Some(0);
    }
    relancer_a_zero(this);
    log("depart : fin de tour automatique ouverte après le rechargement de tous, minuteur à zéro");
    Some(1)
}

unsafe fn rendre_etat(l: *mut c_void, etat: Option<u8>) -> i32 {
    match (hks(), etat) {
        (Some(h), Some(v)) => {
            (h.push_number)(l, v as f64);
            1
        }
        _ => 0,
    }
}

/// `Civ6RolloverProxy_FinReprendre()` → `fin_reprendre` ; rien si on ne sait pas.
unsafe extern "C-unwind" fn lua_fin_reprendre(l: *mut c_void) -> i32 {
    rendre_etat(l, fin_reprendre())
}

/// `Civ6RolloverProxy_FinOuvrir()` → `fin_ouvrir` ; rien si on ne sait pas encore.
unsafe extern "C-unwind" fn lua_fin_ouvrir(l: *mut c_void) -> i32 {
    rendre_etat(l, fin_ouvrir())
}

/// `Civ6RolloverProxy_FinAuto()` → 1 si la fin de tour automatique de l'exe est ouverte, 0 si elle
/// est fermée (minuteur écoulé sans effet) ; rien si on ne sait pas.
unsafe extern "C-unwind" fn lua_fin_auto(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    match fin_auto() {
        Some(ouverte) => {
            (h.push_number)(l, ouverte as u8 as f64);
            1
        }
        None => 0,
    }
}

/// `Civ6RolloverProxy_DepartJournal(texte)` : une ligne dans le journal du proxy.
unsafe extern "C-unwind" fn lua_journal(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let p = (h.to_lstring)(l, 1, std::ptr::null_mut());
    if !p.is_null() {
        log(&format!("depart : {}", CStr::from_ptr(p).to_string_lossy()));
    }
    0
}

/// Host: the players no longer waited for (bit per player ID), kept across reloads of the interface
/// for one lobby session (`key`, the lobby token of the host's announcement).
static IGNORED: std::sync::Mutex<(String, u64)> = std::sync::Mutex::new((String::new(), 0));

fn remember(key: &str, mask: u64) {
    *IGNORED.lock().unwrap_or_else(|e| e.into_inner()) = (key.to_string(), mask);
}

fn recall(key: &str) -> u64 {
    let g = IGNORED.lock().unwrap_or_else(|e| e.into_inner());
    if !key.is_empty() && g.0 == key { g.1 } else { 0 }
}

unsafe fn arg_text(h: &Hks, l: *mut c_void, i: i32) -> String {
    let p = (h.to_lstring)(l, i, std::ptr::null_mut());
    if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

/// `Civ6RolloverProxy_DepartMemoriser(session, mask)`.
unsafe extern "C-unwind" fn lua_memoriser(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let key = arg_text(h, l, 1);
    let mask = (h.to_number)(l, 2);
    remember(&key, if mask.is_finite() && mask >= 0.0 { mask as u64 } else { 0 });
    0
}

/// `Civ6RolloverProxy_DepartMemoire(session)` → the mask remembered for that session, else 0.
unsafe extern "C-unwind" fn lua_memoire(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    (h.push_number)(l, recall(&arg_text(h, l, 1)) as f64);
    1
}

const NATIVES: [(&[u8], LuaCFn); 13] = [
    (b"Civ6RolloverProxy_DepartDispo\0", lua_dispo),
    (b"Civ6RolloverProxy_DepartArmer\0", lua_armer),
    (b"Civ6RolloverProxy_DepartAttendre\0", lua_attendre),
    (b"Civ6RolloverProxy_DepartPartir\0", lua_partir),
    (b"Civ6RolloverProxy_DepartEtat\0", lua_etat),
    (b"Civ6RolloverProxy_DepartSignaux\0", lua_signaux),
    (b"Civ6RolloverProxy_DepartJournal\0", lua_journal),
    (b"Civ6RolloverProxy_FinForcer\0", lua_fin_forcer),
    (b"Civ6RolloverProxy_FinLever\0", lua_fin_lever),
    (b"Civ6RolloverProxy_FinReprendre\0", lua_fin_reprendre),
    (b"Civ6RolloverProxy_FinOuvrir\0", lua_fin_ouvrir),
    (b"Civ6RolloverProxy_DepartMemoriser\0", lua_memoriser),
    (b"Civ6RolloverProxy_DepartMemoire\0", lua_memoire),
];

unsafe extern "C-unwind" fn installer(l: *mut c_void) -> i32 {
    if let Some(h) = hks() {
        for (name, f) in NATIVES {
            (h.push_closure)(l, f, 0, name.as_ptr() as *const c_char, 0);
            (h.set_field)(l, LUA_GLOBALSINDEX, name.as_ptr() as *const c_char);
        }
    }
    0
}

/// Fonctions natives de l'écran d'accord (`ui_accord_fin.lua`).
const NATIVES_ACCORDS: [(&[u8], LuaCFn); 1] = [(b"Civ6RolloverProxy_FinAuto\0", lua_fin_auto)];

unsafe extern "C-unwind" fn installer_accords(l: *mut c_void) -> i32 {
    if let Some(h) = hks() {
        for (name, f) in NATIVES_ACCORDS {
            (h.push_closure)(l, f, 0, name.as_ptr() as *const c_char, 0);
            (h.set_field)(l, LUA_GLOBALSINDEX, name.as_ptr() as *const c_char);
        }
    }
    0
}

unsafe fn poser(l: *mut c_void, f: LuaCFn) -> bool {
    let Some(h) = hks() else { return false };
    let r = (h.cpcall)(l, f, std::ptr::null_mut());
    if r != 0 {
        (h.set_top)(l, -2);
    }
    r == 0
}

unsafe fn publier(l: *mut c_void) -> bool {
    poser(l, installer)
}

/// Pose `NATIVES_ACCORDS` dans le contexte qui compile DiplomacyDealView.lua. Faux si elles n'ont
/// pas pu l'être : `ui_accord_fin.lua` garde alors sa garde d'avant (minuteur écoulé seul).
pub unsafe fn publier_accords(l: *mut c_void) -> bool {
    poser(l, installer_accords)
}

// ---------------------------------------------------------------------------------------------
// Scripts.

const BLOC_PARTIE: &str = concat!(include_str!("../../textes/bgd_textes.lua"), include_str!("../../textes/bgd_texte.lua"), include_str!("ui_depart.lua"));
const BLOC_PANNEAU: &str = include_str!("ui_depart_panneau.lua");
const BLOC_CHAT: &str =concat!(include_str!("../../textes/bgd_textes.lua"), include_str!("../../textes/bgd_texte.lua"), include_str!("ui_depart_chat.lua"));

/// Le script suivi de son bloc, si c'est `InGame.lua` (ou son remplaçant du même nom, celui de
/// MPH) ou `ChatPanel.lua` (que MPH inclut). Le bloc d'InGame coupe aussi la synchro de tour de
/// MPH (`CPL_SYNCTURN`), qui ne synchronise rien : il l'est donc toujours, détours posés ou non.
pub fn patch(chunk: &str, src: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let (bloc, what) = if is_file(chunk, "InGame.lua") {
        (BLOC_PARTIE, "départ simultané et synchro de tour de MPH coupée")
    } else if is_file(chunk, "ChatPanel.lua") {
        (BLOC_CHAT, "signaux du départ simultané cachés")
    } else if is_file(chunk, "ActionPanel.lua") {
        (BLOC_PANNEAU, "bouton de fin de tour en attente pendant la retenue du début de tour")
    } else {
        return None;
    };
    let mut out = src.to_vec();
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(bloc.as_bytes());
    Some((out, what))
}

/// L'accroche Lua de `ui` est toujours nécessaire : le bloc d'InGame coupe la synchro de tour de
/// MPH même sans départ simultané.
pub fn interface_requise() -> bool {
    true
}

/// `patch`, après avoir posé les fonctions natives dans le contexte qui compile le script.
pub unsafe fn patch_lua(l: *mut c_void, chunk: &str, src: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let r = patch(chunk, src)?;
    if !publier(l) {
        log(&format!("depart : {chunk} : fonctions natives non posées, départ simultané indisponible"));
    }
    Some(r)
}

// ---------------------------------------------------------------------------------------------
// Pose.

pub unsafe fn on_gamecore_loaded(base: usize) {
    match patch::check(base, &[ENVOI]).and_then(|()| patch::install(base, &ENVOI, hook_envoi as *const () as usize)) {
        Ok(t) => {
            GC_BASE.store(base, Ordering::Relaxed);
            ENVOI_TRAMP.store(t, Ordering::Relaxed);
        }
        Err(e) => {
            log(&format!("depart : envoi des ordres non détourné, départ simultané indisponible : {e}"));
            return;
        }
    }
    let exe = win::GetModuleHandleW(std::ptr::null()) as usize;
    let minuteur = (|| {
        let (start, size) = text_section(exe).ok_or("section .text de l'exe introuvable")?;
        let text = std::slice::from_raw_parts(start as *const u8, size);
        let at = match &find_sig(text, MINUTEUR_SIG)[..] {
            [at] => start + at,
            v => return Err(format!("pause du minuteur trouvée {} fois au lieu d'une", v.len())),
        };
        let prologue = std::slice::from_raw_parts(at as *const u8, MINUTEUR_PROLOGUE).to_vec();
        let t = patch::install_at("pause du minuteur", at, &prologue, at + MINUTEUR_PROLOGUE, hook_minuteur as *const () as usize)?;
        MINUTEUR_SITE.store(at, Ordering::Relaxed);
        MINUTEUR_TRAMP.store(t, Ordering::Relaxed);
        Ok::<usize, String>(at - exe)
    })();
    match minuteur {
        Ok(rva) => log(&format!("depart : détours posés (envoi des ordres, minuteur en exe+{rva:#x})")),
        Err(e) => log(&format!("depart : envoi des ordres détourné, minuteur laissé tel quel : {e}")),
    }
    match trouver_porte(exe) {
        Ok(rva) => log(&format!("depart : porte de la fin de tour automatique en exe+{rva:#x}")),
        Err(e) => log(&format!("depart : porte de la fin de tour automatique introuvable, accords bloqués au minuteur écoulé seul : {e}")),
    }
    match poser_publication(exe) {
        Ok(rva) => log(&format!("depart : publication des événements détournée (exe+{rva:#x}), début de tour retenu avant l'interface")),
        Err(e) => log(&format!("depart : publication laissée telle quelle, attente après le début du tour : {e}")),
    }
}

/// Retrouve la porte de la fin de tour automatique (rien n'y est posé : elle est seulement appelée).
unsafe fn trouver_porte(exe: usize) -> Result<usize, String> {
    let deja = PORTE.load(Ordering::Relaxed);
    if deja != 0 {
        return Ok(deja - exe);
    }
    let (start, size) = text_section(exe).ok_or("section .text de l'exe introuvable")?;
    let text = std::slice::from_raw_parts(start as *const u8, size);
    let at = match &find_sig(text, PORTE_SIG)[..] {
        [at] => start + at,
        v => return Err(format!("trouvée {} fois au lieu d'une", v.len())),
    };
    PORTE.store(at, Ordering::Relaxed);
    Ok(at - exe)
}

/// Détourne la publication des événements GameCore, une seule fois (GameCore peut être rechargé).
unsafe fn poser_publication(exe: usize) -> Result<usize, String> {
    let deja = PUBLIER_SITE.load(Ordering::Relaxed);
    if deja != 0 {
        return Ok(deja - exe);
    }
    let (start, size) = text_section(exe).ok_or("section .text de l'exe introuvable")?;
    let text = std::slice::from_raw_parts(start as *const u8, size);
    let at = match &find_sig(text, PUBLIER_SIG)[..] {
        [at] => start + at,
        v => return Err(format!("publication trouvée {} fois au lieu d'une", v.len())),
    };
    let appel = |off: usize| cible_appel(at + off).ok_or_else(|| format!("appel attendu en +{off:#x}"));
    let (tasser, transferer, distribuer) = (appel(APPEL_TASSER)?, appel(APPEL_TRANSFERER)?, appel(APPEL_DISTRIBUER)?);
    let distribuer_obs = appel(APPEL_DISTRIBUER_OBS)?;
    if rd::<[u8; 3]>(at + LEA_FONCTEUR) != [0x4c, 0x8d, 0x3d] {
        return Err("lea de la table du foncteur attendu".into());
    }
    let vtable = (at as i64 + LEA_FONCTEUR as i64 + 7 + rd::<i32>(at + LEA_FONCTEUR + 3) as i64) as usize;
    verifier_types(exe)?;
    let prologue = std::slice::from_raw_parts(at as *const u8, PUBLIER_PROLOGUE).to_vec();
    TASSER.store(tasser, Ordering::Relaxed);
    TRANSFERER.store(transferer, Ordering::Relaxed);
    DISTRIBUER.store(distribuer, Ordering::Relaxed);
    DISTRIBUER_OBS.store(distribuer_obs, Ordering::Relaxed);
    FONCTEUR_VTABLE.store(vtable, Ordering::Relaxed);
    let t = patch::install_at("publication des événements", at, &prologue, at + PUBLIER_PROLOGUE, hook_publier as *const () as usize)?;
    PUBLIER_TRAMP.store(t, Ordering::Relaxed);
    PUBLIER_SITE.store(at, Ordering::Relaxed);
    Ok(at - exe)
}

/// Nouvelle partie : aucune attente ne survit à la précédente.
pub fn reset() {
    ATTENTE.store(false, Ordering::Relaxed);
    ARME.store(false, Ordering::Relaxed);
    RETENU.store(false, Ordering::Relaxed);
    REPRISE.store(false, Ordering::Relaxed);
    DIAG.store(0, Ordering::Relaxed);
    VARIANTE_VUE.store(false, Ordering::Relaxed);
    FORCE.store(false, Ordering::Relaxed);
    MINUTEUR_THIS.store(0, Ordering::Relaxed);
    REJETS.store(0, Ordering::Relaxed);
    LOGS.store(0, Ordering::Relaxed);
}

/// The game is destroyed: a hold still running is dropped, without touching the game's turn timer,
/// which goes away with it.
pub fn game_destroyed() {
    let held = ATTENTE.load(Ordering::Relaxed) || RETENU.load(Ordering::Relaxed);
    reset();
    if held {
        log("depart: game destroyed, turn-start hold dropped");
    }
}

/// Le proxy est déchargé alors que l'exe et l'originale restent en mémoire : on remet leurs octets.
pub unsafe fn on_proxy_unload() {
    ATTENTE.store(false, Ordering::Relaxed);
    ARME.store(false, Ordering::Relaxed);
    fin_lever();
    let at = PUBLIER_SITE.swap(0, Ordering::Relaxed);
    let tramp = PUBLIER_TRAMP.swap(0, Ordering::Relaxed);
    if at != 0 && tramp != 0 {
        // Des événements retenus seraient effacés par le prochain tassement : on préfère les
        // perdre que de laisser l'exe sauter dans une DLL déchargée.
        RETENU.store(false, Ordering::Relaxed);
        REPRISE.store(false, Ordering::Relaxed);
        patch::restore_at(at, std::slice::from_raw_parts(tramp as *const u8, PUBLIER_PROLOGUE));
    }
    let at = MINUTEUR_SITE.swap(0, Ordering::Relaxed);
    let tramp = MINUTEUR_TRAMP.load(Ordering::Relaxed);
    if at != 0 && tramp != 0 {
        // Le trampoline commence par le prologue d'origine.
        patch::restore_at(at, std::slice::from_raw_parts(tramp as *const u8, MINUTEUR_PROLOGUE));
    }
    let base = GC_BASE.swap(0, Ordering::Relaxed);
    if base != 0 && ENVOI_TRAMP.load(Ordering::Relaxed) != 0 {
        patch::restore(base, &ENVOI);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXES: [&str; 2] = [
        r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam\CivilizationVI_DX12.exe",
        r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam\CivilizationVI.exe",
    ];

    /// Les exe installés, et ceux des versions archivées dans `binaires_jeu` (dont la 1.0.12.54
    /// d'Epic Games).
    fn exes() -> Vec<String> {
        let mut v: Vec<String> = EXES.iter().map(|s| s.to_string()).collect();
        for version in ["1.0.12.58", "1.0.12.74", "1.0.12.54"] {
            for exe in ["CivilizationVI.exe", "CivilizationVI_DX12.exe"] {
                v.push(format!(concat!(env!("CARGO_MANIFEST_DIR"), "/../binaires_jeu/{}/{}"), version, exe));
            }
        }
        v
    }

    #[test]
    fn signature_unique_dans_les_deux_exe() {
        for path in &exes() {
            let Ok(data) = std::fs::read(path) else {
                eprintln!("absent, test sauté : {path}");
                continue;
            };
            assert_eq!(find_sig(&data, MINUTEUR_SIG).len(), 1, "{path}");
            assert_eq!(find_sig(&data, PORTE_SIG).len(), 1, "{path} : porte de la fin de tour automatique");
            let publier = find_sig(&data, PUBLIER_SIG);
            assert_eq!(publier.len(), 1, "{path}");
            assert_eq!(&data[publier[0] + LEA_FONCTEUR..publier[0] + LEA_FONCTEUR + 3], &[0x4c, 0x8d, 0x3d]);
            for off in [APPEL_TASSER, APPEL_TRANSFERER, APPEL_DISTRIBUER, APPEL_DISTRIBUER_OBS] {
                assert_eq!(data[publier[0] + off], 0xe8, "{path} : appel en +{off:#x}");
            }
            // Le prologue recopié s'arrête sur une fin d'instruction (xor eax,eax).
            assert_eq!(&data[publier[0] + PUBLIER_PROLOGUE - 2..publier[0] + PUBLIER_PROLOGUE], &[0x33, 0xc0]);
        }
    }

    /// Les exe archivés des deux versions prises en charge : porte unique, et les deux drapeaux
    /// qu'elle lit sont levés comme décrit (`mov dword [rcx+0xd],0x100` à la mise en place,
    /// `mov byte [rcx+8],1 / mov word [rcx+0xe],0x100` au `TurnEnd`), une seule fois chacun.
    #[test]
    fn porte_dans_les_exe_archives() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../binaires_jeu");
        let mise_en_place: &[Option<u8>] = &sig(&["c7", "41", "0d", "00", "01", "00", "00"]);
        let fin_de_tour: &[Option<u8>] = &sig(&["c6", "41", "08", "01", "66", "c7", "41", "0e", "00", "01"]);
        for version in ["1.0.12.58", "1.0.12.74", "1.0.12.54"] {
            for exe in ["CivilizationVI.exe", "CivilizationVI_DX12.exe"] {
                let path = format!("{dir}/{version}/{exe}");
                let Ok(data) = std::fs::read(&path) else {
                    eprintln!("absent, test sauté : {path}");
                    continue;
                };
                assert_eq!(find_sig(&data, PORTE_SIG).len(), 1, "{path}");
                assert_eq!(find_sig(&data, mise_en_place).len(), 1, "{path}");
                assert_eq!(find_sig(&data, fin_de_tour).len(), 1, "{path}");
            }
        }
    }

    #[test]
    fn signature_avec_jokers() {
        assert_eq!(MINUTEUR_SIG[0], Some(0x48));
        assert_eq!(MINUTEUR_SIG[19], None);
        let pat = sig(&["aa", "?", "cc"]);
        assert_eq!(find_sig(&[0, 0xaa, 7, 0xcc, 0xaa, 8, 0xcd], &pat), vec![1]);
    }

    #[test]
    fn blocs_ajoutes() {
        let (out, _) = patch(r"C:\x\Base\Assets\UI\InGame.lua", b"Initialize();").unwrap();
        assert!(out.starts_with(b"Initialize();\r\n-- "));
        assert!(patch("ui/ingame.lua", b"x").is_some(), "le remplaçant de MPH");
        assert!(patch(r"C:\x\Popups\ChatPanel.lua", b"x").is_some());
        assert!(patch(r"C:\x\chatpanel_MPH.lua", b"x").is_none(), "MPH inclut ChatPanel.lua, qui reçoit le bloc");
        assert!(patch(r"C:\x\InGameTopOptionsMenu.lua", b"x").is_none());
        assert!(patch(r"C:\x\Base\Assets\UI\ActionPanel.lua", b"x").is_some());
        assert!(patch(r"C:\x\ActionPanel_Expansion2.lua", b"x").is_none(), "il inclut ActionPanel.lua, qui reçoit le bloc");
        for (name, _) in NATIVES {
            let name = std::str::from_utf8(&name[..name.len() - 1]).unwrap();
            assert!([BLOC_PARTIE, BLOC_PANNEAU, BLOC_CHAT].iter().any(|b| b.contains(name)), "{name} posée mais pas utilisée");
        }
        for (name, _) in NATIVES_ACCORDS {
            let name = std::str::from_utf8(&name[..name.len() - 1]).unwrap();
            assert!(include_str!("ui_accord_fin.lua").contains(name), "{name} posée mais pas utilisée");
        }
    }
}
