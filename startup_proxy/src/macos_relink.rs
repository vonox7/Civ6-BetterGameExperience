//! Paires relayées par l'hôte, sous macOS : le pendant de `relink.rs` (voir son en-tête : ce que
//! fait Civ6, ce que fait BGE). Les deux volets y sont :
//! - **le re-lien** : pendant le départ de tour simultané, `partie.lua` fait rouvrir la liaison
//!   directe d'une paire relayée ; l'introduction qui arrive sur la nouvelle connexion rattache le
//!   joueur réseau existant, sans départ publié ;
//! - **la liaison perdue** (correctifs POL actifs) : une liaison directe qui se ferme en partie fait
//!   passer la paire par l'hôte au lieu de faire partir le joueur.
//! Règles communes : `relink_regle.rs`. Mêmes réglages (`actif=off`, `relink=off`, et dans les builds
//! de diagnostic `relink_test`, `relink_drop`), mêmes lignes de journal (`relink:`), mêmes natives
//! vues de `partie.lua` (rendues par `CALE_PARTIE`).
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`), en partant
//! des noms RTTI (`20NetIntroductionSteam`, `16FNetSessionSteam`…) puis des traitements de messages.
//! Le code est celui de Windows (FireWire), compilé par clang :
//! - **vtables de messages** : deux destructeurs en tête, traitement en + 0x28 (Windows + 0x20) ;
//! - **session** (`FNetSessionSteam`, et sa base `FNetSession`, mêmes fonctions) : mêmes membres
//!   que sous Windows (transport + 0x28, joueurs + 0x40, file + 0x48, relais + 0x60, « on part »
//!   + 0x81), entrées décalées : file + 0x270, joueurs + 0x278, relais + 0x290, envoi à un joueur
//!   (routé par la table des relais) + 0xa8, `disconnect` + 0xf8, relais vers `ConnectionClosed`
//!   (`notify` = 1) + 0x110, « on part » + 0x2c0. Pas de session EOS sous macOS ;
//! - **identifiant de connexion sur 64 bits** (32 sous Windows) : message + 0x10, joueur réseau
//!   + 0x10, clé de la table connexion → joueur (gestionnaire des joueurs + 0x40 : seaux + 0x48,
//!   nombre + 0x50, compte + 0x54, réserve + 0x64 ; nœud de 0x18 octets : clé, joueur + 8, suivant
//!   + 0x10 ; seau = 32 bits bas de la clé modulo le nombre) ;
//! - **champs** : message joueur + 0x3c, steamID + 0x40, `NetRelay` existant + 0x40, expéditeur
//!   d'origine + 0x28 (Windows + 0x38, + 0x3c, + 0x3c, + 0x24) ; joueur réseau : identifiant + 0x18
//!   (Windows + 0x14) ; connexion en attente : joueur + 0x40, « vers l'hôte » + 0x50, état + 0x54,
//!   steamID + 0x6c (Windows + 0x50, + 0x58, + 0x5c, + 0x78) ; gestionnaire des joueurs : hôte + 4,
//!   nous + 8, comme sous Windows ;
//! - **table des relais** : celle de Windows (seaux + 8, nombre + 0x10, compte + 0x14, réserve
//!   + 0x24 ; nœud de 0x28 octets : clé, `std::vector<int>` + 8 à + 0x18, suivant + 0x20).
//!
//! Fonctions appelées (une seule par tranche, empreinte FNV-1a de la fonction entière) :
//!
//! | rôle | arm64 | x86_64 |
//! |---|---|---|
//! | tête de file (file) | `0x100c1f4c4` | `0x100cd1170` |
//! | retrait de la tête (file, réussi) | `0x100c1f4e0` | `0x100cd1190` |
//! | connexion d'un identifiant (gestionnaire + 0x88, id) | `0x100bf051c` | `0x100c9ce70` |
//! | steamID de la connexion | `0x100befeb4` | `0x100c9c710` |
//! | joueur réseau d'un identifiant de joueur | `0x100c00444` | `0x100caeaa0` |
//! | insertion connexion → joueur (retour indirect de 24 octets) | `0x100c01524` | `0x100ce11d0` |
//! | ajout d'un partenaire relayé (table, a, b ; rien s'il y est) | `0x100c01c2c` | `0x100cafe00` |
//! | constructeur de base d'un message (message, type, 0) | `0x100bfc9cc` | `0x100caae60` |
//! | rendu à la réserve d'une table (réserve, nœud, taille) | `0x100cccc8c` | `0x100d927d0` |
//! | `operator delete` (stub), pour le vecteur d'un nœud de relais | `0x1017edfb0` | `0x101922460` |
//!
//! Le retrait d'une entrée des tables (relais, connexion → joueur) est inliné partout dans l'exe :
//! il est refait ici comme le jeu le fait (`0x100c005b0` / `0x100caec0a` pour la connexion, vidage
//! de la table des relais `0x100c01a9c` / `0x100cafc70`).
//!
//! Détours : cases de traitement des vtables (`NetIntroductionSteam`, `NetRelay`, les trois
//! messages répétés, et `NetPeerInfoSteam` en mode test), `disconnect` dans les deux vtables de
//! session, et `ConnectionClosed` (`0x100c0b8b4` / `0x100cbacb0`) en ligne, ses 16 / 20 premiers
//! octets recopiés dans le trampoline (des `stp`, des `push` : rien de relatif). Tout est vérifié
//! au démarrage, avant que le jeu n'exécute ce code ; sinon rien n'est posé.

use super::journal::log;
use super::options::{argument_n, lire, rendre, LuaCFn};
use super::salon_texte::actif_off;
use super::{macho, patch};
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

#[path = "relink_regle.rs"]
mod regle;
use regle::*;

struct Fonction {
    nom: &'static str,
    adresse: usize,
    taille: usize,
    empreinte: u64,
}

const fn f(nom: &'static str, adresse: usize, taille: usize, empreinte: u64) -> Fonction {
    Fonction { nom, adresse, taille, empreinte }
}

/// Une vtable de message (point d'adresse) et son traitement.
struct Message {
    vtable: usize,
    traitement: Fonction,
}

const fn m(vtable: usize, traitement: Fonction) -> Message {
    Message { vtable, traitement }
}

struct Exe {
    intro: Message,
    relay: Message,
    peer_info: Message,
    /// Dans l'ordre de `REPEATED`.
    repeated: [Message; 3],
    /// Le pointeur global du gestionnaire réseau (connexions + 0x88, sessions + 0x10).
    net_manager: usize,
    queue_front: Fonction,
    queue_pop: Fonction,
    connection: Fonction,
    set_steam: Fonction,
    player_find: Fonction,
    conn_insert: Fonction,
    add_partner: Fonction,
    msg_ctor: Fonction,
    pool_free: Fonction,
    delete: Fonction,
    closed: Fonction,
    /// Octets du début de `ConnectionClosed` recopiés dans le trampoline.
    prologue: usize,
    thunk: Fonction,
    disconnect: Fonction,
    send: Fonction,
    leaving: Fonction,
    /// Accesseurs de la session : file, joueurs, relais.
    getters: [Fonction; 3],
    /// Vtables `FNetSessionSteam` et `FNetSession`.
    sessions: [usize; 2],
}

const ARM: Exe = Exe {
    intro: m(0x1_01b1_5820, f("NetIntroductionSteam : traitement", 0x1_00c2_e9d4, 0x344, 0x3fef_c487_fa9e_c44e)),
    relay: m(0x1_01b1_51e0, f("NetRelay : traitement", 0x1_00c2_4c28, 0x38, 0x3e79_b152_874b_1e28)),
    peer_info: m(0x1_01b1_57e0, f("NetPeerInfoSteam : traitement", 0x1_00c2_e660, 0x124, 0x14ed_3bcb_9e84_a3e9)),
    repeated: [
        m(0x1_01b1_4c20, f("NetRegister : traitement", 0x1_00c2_531c, 0x324, 0x6a1a_70f5_0374_9dbf)),
        m(0x1_01b1_4c60, f("NetAppRegister : traitement", 0x1_00c2_57ec, 0x24, 0x6e55_182b_13ed_3498)),
        m(0x1_01b1_4d20, f("NetSnapshotProcessed : traitement", 0x1_00c2_6088, 0x9c, 0x1419_afc2_e823_2fd9)),
    ],
    net_manager: 0x1_0d40_b4e0,
    queue_front: f("tête de file", 0x1_00c1_f4c4, 0x1c, 0x90e3_44cb_ed2c_9bc4),
    queue_pop: f("retrait de la tête", 0x1_00c1_f4e0, 0x98, 0x4211_b1e0_961e_0ea6),
    connection: f("connexion", 0x1_00bf_051c, 0x4c, 0x83a8_9d9b_6199_ef9c),
    set_steam: f("steamID de la connexion", 0x1_00be_feb4, 0x80, 0x74dc_fb6b_587f_9952),
    player_find: f("joueur réseau", 0x1_00c0_0444, 0x4c, 0x604a_967a_da8a_c5fa),
    conn_insert: f("insertion connexion → joueur", 0x1_00c0_1524, 0x1c4, 0xde33_3817_0032_96a9),
    add_partner: f("ajout d'un partenaire relayé", 0x1_00c0_1c2c, 0x258, 0x3fae_92cf_c622_3ab6),
    msg_ctor: f("constructeur de message", 0x1_00bf_c9cc, 0x3c, 0x5fdb_7cbb_950f_95e3),
    pool_free: f("rendu à la réserve", 0x1_00cc_cc8c, 0x8, 0x6b14_473e_1442_cf90),
    // adrp x16 ; ldr x16, [x16, #0x2c8] ; br x16
    delete: f("operator delete", 0x1_017e_dfb0, 0xc, 0xa00f_cd1e_ad2e_902d),
    closed: f("ConnectionClosed", 0x1_00c0_b8b4, 0xd38, 0xdbde_fe58_50c6_a388),
    prologue: 16,
    thunk: f("relais vers ConnectionClosed", 0x1_00c0_c5ec, 0x8, 0x1dd7_b690_a466_cfd6),
    disconnect: f("disconnect", 0x1_00c0_a9b8, 0x3ac, 0x823b_825a_d916_be11),
    send: f("envoi à un joueur", 0x1_00c0_6c34, 0x4b4, 0x15a8_210f_03bf_0370),
    leaving: f("on part", 0x1_00c1_37fc, 0x8, 0xb436_61f5_0886_96ec),
    getters: [
        f("session : file", 0x1_00c1_37b4, 0x8, 0xd419_e921_ddae_cb8e),
        f("session : joueurs", 0x1_00c1_37bc, 0x8, 0xcb74_c885_ad47_d13a),
        f("session : relais", 0x1_00c1_37d4, 0x8, 0x5998_aa7c_17a0_286a),
    ],
    sessions: [0x1_01b1_3c20, 0x1_01b1_3190],
};

const X86: Exe = Exe {
    intro: m(0x1_01c5_0570, f("NetIntroductionSteam : traitement", 0x1_00ce_2b00, 0x3c0, 0x2194_e73c_79d2_4c42)),
    relay: m(0x1_01c4_ff30, f("NetRelay : traitement", 0x1_00cd_7110, 0x30, 0x0161_bd45_214f_068a)),
    peer_info: m(0x1_01c5_0530, f("NetPeerInfoSteam : traitement", 0x1_00ce_2780, 0x140, 0x631c_9a57_a2a1_3264)),
    repeated: [
        m(0x1_01c4_f970, f("NetRegister : traitement", 0x1_00cd_7850, 0x320, 0xe0ab_8974_1c56_c109)),
        m(0x1_01c4_f9b0, f("NetAppRegister : traitement", 0x1_00cd_7d10, 0x30, 0xbf4a_53e4_d538_e9b1)),
        m(0x1_01c4_fa70, f("NetSnapshotProcessed : traitement", 0x1_00cd_86d0, 0x90, 0x4771_e58d_68ed_43cf)),
    ],
    net_manager: 0x1_0e22_96a0,
    queue_front: f("tête de file", 0x1_00cd_1170, 0x20, 0xa326_b9d2_cded_601d),
    queue_pop: f("retrait de la tête", 0x1_00cd_1190, 0x80, 0xaec6_d02d_e971_ca5e),
    connection: f("connexion", 0x1_00c9_ce70, 0x50, 0xb6fe_8ade_7884_3b9d),
    set_steam: f("steamID de la connexion", 0x1_00c9_c710, 0xb0, 0xc47d_c832_b4f1_fff7),
    player_find: f("joueur réseau", 0x1_00ca_eaa0, 0x50, 0x1ff9_b5c3_a016_bcaa),
    conn_insert: f("insertion connexion → joueur", 0x1_00ce_11d0, 0x1e0, 0xe0f6_59f9_17d3_baa0),
    add_partner: f("ajout d'un partenaire relayé", 0x1_00ca_fe00, 0x2e0, 0xacfe_8d6e_5d50_e137),
    msg_ctor: f("constructeur de message", 0x1_00ca_ae60, 0x50, 0x6a9c_7997_4173_9317),
    pool_free: f("rendu à la réserve", 0x1_00d9_27d0, 0x10, 0x6076_1193_a398_762a),
    // jmp [rip + d]
    delete: f("operator delete", 0x1_0192_2460, 0x6, 0x09ce_ec89_8d1b_880c),
    closed: f("ConnectionClosed", 0x1_00cb_acb0, 0xf70, 0x0008_9812_7a00_474b),
    prologue: 20,
    thunk: f("relais vers ConnectionClosed", 0x1_00cb_bc20, 0x10, 0xaeab_bf19_f3bd_be5c),
    disconnect: f("disconnect", 0x1_00cb_9c00, 0x400, 0xe86d_94f8_237a_23db),
    send: f("envoi à un joueur", 0x1_00cb_55f0, 0x560, 0x2691_ae14_fa01_caf3),
    leaving: f("on part", 0x1_00cc_7cf0, 0x10, 0x38a7_e8c5_143f_4875),
    getters: [
        f("session : file", 0x1_00cc_7c60, 0x10, 0x787b_e351_0d7a_89e0),
        f("session : joueurs", 0x1_00cc_7c70, 0x10, 0x754c_fc4f_e16b_7c48),
        f("session : relais", 0x1_00cc_7ca0, 0x10, 0x522c_2d21_61d2_e6a8),
    ],
    sessions: [0x1_01c4_e910, 0x1_01c4_de18],
};

const EXE: Exe = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

/// Case de traitement d'une vtable de message.
const PROCESS: usize = 0x28;
// Session.
#[cfg(feature = "diag")]
const SESSION_TRANSPORT: usize = 0x28;
const SESSION_PLAYERS: usize = 0x40;
const SESSION_QUEUE: usize = 0x48;
const SESSION_RELAYS: usize = 0x60;
const SESSION_LEAVING_FLAG: usize = 0x81;
const SESSION_SEND: usize = 0xa8;
const SESSION_DISCONNECT: usize = 0xf8;
const SESSION_CLOSED: usize = 0x110;
const SESSION_GETTERS: [usize; 3] = [0x270, 0x278, 0x290];
const SESSION_LEAVING: usize = 0x2c0;
/// Transport : fermeture d'une connexion (transport, connexion, 0), comme `disconnect` l'appelle.
#[cfg(feature = "diag")]
const TRANSPORT_CLOSE: usize = 0x18;
// Gestionnaire réseau.
const MANAGER_SESSIONS: usize = 0x10;
const MANAGER_CONNECTIONS: usize = 0x88;
// Gestionnaire des joueurs.
const PLAYERS_HOST: usize = 0x04;
const PLAYERS_LOCAL: usize = 0x08;
const PLAYERS_CONNECTIONS: usize = 0x40;
// Tables de hachage du jeu (connexion → joueur, relais).
const TABLE_BUCKETS: usize = 0x08;
const TABLE_LEN: usize = 0x10;
const TABLE_COUNT: usize = 0x14;
const TABLE_POOL: usize = 0x24;
const CONN_NEXT: usize = 0x10;
const CONN_NODE: usize = 0x18;
const RELAY_NEXT: usize = 0x20;
const RELAY_NODE: usize = 0x28;
// Joueur réseau.
const PLAYER_CONNECTION: usize = 0x10;
const PLAYER_ID: usize = 0x18;
// Connexion en attente.
const PENDING_PLAYER: usize = 0x40;
const PENDING_STATE: usize = 0x54;
// Messages.
const MSG_CONNECTION: usize = 0x10;
const MSG_SENDER: usize = 0x28;
const MSG_PLAYER: usize = 0x3c;
const MSG_STEAM: usize = 0x40;
const MSG_RELAY_EXISTING: usize = 0x40;
/// Taille du `NetPeerInfoSteam` fabriqué (son traitement ne lit que + 0x3c à + 0x48).
const MSG_SIZE: usize = 0x80;
/// `NetRelay` : type et taille (sa fabrique alloue 0x48 octets).
const RELAY_TYPE: u32 = 0x4b5;
const RELAY_SIZE: usize = 0x48;

static SLIDE: AtomicUsize = AtomicUsize::new(0);
static INSTALLE: AtomicBool = AtomicBool::new(false);
static SESSION: AtomicUsize = AtomicUsize::new(0);
static ORIG_INTRO: AtomicUsize = AtomicUsize::new(0);
static ORIG_RELAY: AtomicUsize = AtomicUsize::new(0);
static ORIG_REPEATED: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
static ORIG_DISCONNECT: AtomicUsize = AtomicUsize::new(0);
static TRAMP_CLOSED: AtomicUsize = AtomicUsize::new(0);
/// Connexions re-liées récemment, et jusqu'à quand leurs messages répétés sont écartés.
static RECENT: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

struct Attempt {
    partner: i32,
    start_ms: u64,
}
static ATTEMPT: Mutex<Option<Attempt>> = Mutex::new(None);
/// Bit n : le joueur n a été lié directement par BGE depuis le début de la dernière tentative.
static RELINKED: AtomicU64 = AtomicU64::new(0);
/// Bit n : le joueur n passe par l'hôte du fait de BGE (`keep_through_host`).
static KEPT: AtomicU64 = AtomicU64::new(0);
/// Joueurs déconnectés exprès (`disconnect`), et jusqu'à quand.
static DELIBERATE: Mutex<Vec<(i32, u64)>> = Mutex::new(Vec::new());

type Process = unsafe extern "C-unwind" fn(*mut u8, *mut c_void);
type Closed = unsafe extern "C-unwind" fn(usize, usize, u8);
type Disconnect = unsafe extern "C-unwind" fn(usize, i32);

/// Ce que rend l'insertion dans la table connexion → joueur : le nœud, sa case, inséré ou non.
/// 24 octets : rendu par adresse (x8 en arm64, premier argument caché en x86_64).
#[repr(C)]
struct Inserted {
    node: usize,
    slot: usize,
    inserted: u64,
}

fn image(a: usize) -> usize {
    a.wrapping_add(SLIDE.load(Ordering::Relaxed))
}

unsafe fn rd<T: Copy>(a: usize) -> T {
    std::ptr::read_unaligned(a as *const T)
}

unsafe fn wr<T>(a: usize, v: T) {
    std::ptr::write_unaligned(a as *mut T, v)
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn now_ms() -> u64 {
    static DEBUT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    DEBUT.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn bit(player: i32) -> u64 {
    if (0..64).contains(&player) {
        1u64 << player
    } else {
        0
    }
}

/// Une nouvelle partie (l'interface de la partie se charge) : on oublie la précédente.
pub(crate) fn new_game() {
    SESSION.store(0, Ordering::Relaxed);
    *ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RELINKED.store(0, Ordering::Relaxed);
    RECENT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    KEPT.store(0, Ordering::Relaxed);
}

// ---- session et tables

/// Une session du jeu (sa vtable est celle de `FNetSessionSteam` ou de `FNetSession`) ?
unsafe fn session_valid(s: usize) -> bool {
    s != 0 && {
        let vt: usize = rd(s);
        EXE.sessions.iter().any(|&v| image(v) == vt)
    }
}

/// Les sessions que liste le gestionnaire réseau (seaux + 0x10, leur nombre + 0x18 ; entrée :
/// session + 8, suivante + 0x10). Civ6 en retire une session quand il la libère.
unsafe fn listed_sessions() -> Vec<usize> {
    let mut out = Vec::new();
    let manager: usize = rd(image(EXE.net_manager));
    if manager == 0 {
        return out;
    }
    let buckets: usize = rd(manager + MANAGER_SESSIONS);
    let n: u32 = rd(manager + MANAGER_SESSIONS + 8);
    if buckets == 0 || n == 0 || n > 4096 {
        return out;
    }
    let end: usize = rd(buckets + 8 * n as usize);
    for i in 0..n as usize {
        let mut e: usize = rd(buckets + 8 * i);
        let mut guard = 0;
        while e != 0 && e != end && guard < 64 {
            let s: usize = rd(e + 8);
            if s != 0 {
                out.push(s);
            }
            e = rd(e + 0x10);
            guard += 1;
        }
    }
    out
}

/// La session de la partie : celle du dernier message traité tant que Civ6 la liste, sinon la
/// première valide du gestionnaire réseau.
unsafe fn session() -> Option<usize> {
    let s = choose(SESSION.load(Ordering::Relaxed), &listed_sessions(), |s| session_valid(s));
    SESSION.store(s.unwrap_or(0), Ordering::Relaxed);
    s
}

unsafe fn object(s: usize, offset: usize) -> Option<usize> {
    let o: usize = rd(s + offset);
    (o != 0).then_some(o)
}

unsafe fn local(s: usize) -> Option<i32> {
    Some(rd(object(s, SESSION_PLAYERS)? + PLAYERS_LOCAL))
}

unsafe fn find_player(pm: usize, player: i32) -> usize {
    if player < 0 {
        return 0;
    }
    let find: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(image(EXE.player_find.adresse));
    find(pm, player as u32)
}

/// The player directly linked by this connection (reseau.rs). On the game's main thread.
pub(crate) fn player_of(conn: u64) -> Option<i32> {
    if !INSTALLE.load(Ordering::Relaxed) {
        return None;
    }
    unsafe {
        let pm = object(session()?, SESSION_PLAYERS)?;
        (0..64).find(|&p| {
            let np = find_player(pm, p);
            np != 0 && rd::<u64>(np + PLAYER_CONNECTION) == conn
        })
    }
}

/// L'entrée de `a` dans la table des relais, et ses partenaires (début, fin du vecteur).
unsafe fn relay_entry(r: usize, a: i32) -> Option<(usize, usize, usize)> {
    let buckets: usize = rd(r + TABLE_BUCKETS);
    let n: u32 = rd(r + TABLE_LEN);
    if buckets == 0 || n == 0 {
        return None;
    }
    let mut e: usize = rd(buckets + 8 * (a as u32 % n) as usize);
    let mut guard = 0;
    while e != 0 && guard < 4096 {
        if rd::<i32>(e) == a {
            let (begin, end): (usize, usize) = (rd(e + 8), rd(e + 0x10));
            return (begin != 0 && end >= begin && end - begin < 4 * 64).then_some((e, begin, end));
        }
        e = rd(e + RELAY_NEXT);
        guard += 1;
    }
    None
}

unsafe fn partners(begin: usize, end: usize) -> &'static [i32] {
    std::slice::from_raw_parts(begin as *const i32, (end - begin) / 4)
}

/// La paire (a, b) est-elle dans la table des relais, dans ce sens ? (Ce que la fonction d'ajout du
/// jeu vérifie avant d'ajouter.)
unsafe fn relayed(s: usize, a: i32, b: i32) -> bool {
    let Some(r) = object(s, SESSION_RELAYS) else { return false };
    relay_entry(r, a).is_some_and(|(_, begin, end)| partners(begin, end).contains(&b))
}

/// Retire l'entrée de `key` de la table des relais, comme le jeu la vide (`0x100c01a9c` /
/// `0x100cafc70`) : le vecteur rendu par `operator delete`, le nœud à la réserve, le compte baissé.
unsafe fn erase_relay_entry(r: usize, key: i32) {
    let buckets: usize = rd(r + TABLE_BUCKETS);
    let n: u32 = rd(r + TABLE_LEN);
    if buckets == 0 || n == 0 {
        return;
    }
    let mut link = buckets + 8 * (key as u32 % n) as usize;
    let mut guard = 0;
    loop {
        let e: usize = rd(link);
        if e == 0 || guard >= 4096 {
            return;
        }
        if rd::<i32>(e) == key {
            wr::<usize>(link, rd(e + RELAY_NEXT));
            let begin: usize = rd(e + 8);
            if begin != 0 {
                let delete: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(image(EXE.delete.adresse));
                delete(begin);
            }
            let free: unsafe extern "C-unwind" fn(usize, usize, usize) = std::mem::transmute(image(EXE.pool_free.adresse));
            free(r + TABLE_POOL, e, RELAY_NODE);
            wr::<u32>(r + TABLE_COUNT, rd::<u32>(r + TABLE_COUNT).saturating_sub(1));
            return;
        }
        link = e + RELAY_NEXT;
        guard += 1;
    }
}

/// Retire `b` des partenaires de `a` ; l'entrée de `a` disparaît si elle reste vide (sinon, au
/// départ de l'hôte, le jeu déconnecterait `a` : il déconnecte chaque clé de la table).
unsafe fn remove_partner(r: usize, a: i32, b: i32) {
    let Some((e, begin, end)) = relay_entry(r, a) else { return };
    let mut list = partners(begin, end).to_vec();
    let before = list.len();
    let left = remove_from(&mut list, b);
    if left < before {
        std::ptr::copy_nonoverlapping(list.as_ptr(), begin as *mut i32, left);
        wr::<usize>(e + 0x10, begin + 4 * left);
    }
    if left == 0 {
        erase_relay_entry(r, a);
    }
}

/// Retire la paire dans les deux sens ; vrai si elle était dans la table.
unsafe fn remove_pair(s: usize, a: i32, b: i32) -> bool {
    let Some(r) = object(s, SESSION_RELAYS) else { return false };
    let before = relayed(s, a, b) || relayed(s, b, a);
    remove_partner(r, a, b);
    remove_partner(r, b, a);
    before
}

/// Les paires de la table des relais, chacune une fois (a < b).
unsafe fn pairs(s: usize) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let Some(r) = object(s, SESSION_RELAYS) else { return out };
    let buckets: usize = rd(r + TABLE_BUCKETS);
    let n: u32 = rd(r + TABLE_LEN);
    if buckets == 0 || n == 0 || n > 4096 {
        return out;
    }
    for i in 0..n as usize {
        let mut e: usize = rd(buckets + 8 * i);
        let mut guard = 0;
        while e != 0 && guard < 4096 {
            let a: i32 = rd(e);
            if let Some((_, begin, end)) = relay_entry(r, a).filter(|&(x, _, _)| x == e) {
                for &b in partners(begin, end) {
                    let p = (a.min(b), a.max(b));
                    if !out.contains(&p) {
                        out.push(p);
                    }
                }
            }
            e = rd(e + RELAY_NEXT);
            guard += 1;
        }
    }
    out.sort();
    out
}

/// Ajoute `b` aux partenaires de `a`, par la fonction du jeu (rien s'il y est déjà).
unsafe fn add_partner(r: usize, a: i32, b: i32) {
    let add: unsafe extern "C-unwind" fn(usize, u32, i32) = std::mem::transmute(image(EXE.add_partner.adresse));
    add(r, a as u32, b);
}

/// La table connexion → joueur contient-elle `conn` ?
unsafe fn conn_contains(t: usize, conn: u64) -> bool {
    let buckets: usize = rd(t + TABLE_BUCKETS);
    let n: u32 = rd(t + TABLE_LEN);
    if buckets == 0 || n == 0 {
        return false;
    }
    let mut e: usize = rd(buckets + 8 * ((conn as u32) % n) as usize);
    let mut guard = 0;
    while e != 0 && guard < 4096 {
        if rd::<u64>(e) == conn {
            return true;
        }
        e = rd(e + CONN_NEXT);
        guard += 1;
    }
    false
}

/// `conn` → `np` dans la table, par l'insertion du jeu (comme `CreateNetPlayer`).
unsafe fn conn_insert(t: usize, conn: u64, np: usize) -> bool {
    let insert: unsafe extern "C-unwind" fn(usize, *const [u64; 2]) -> Inserted = std::mem::transmute(image(EXE.conn_insert.adresse));
    let key = [conn, 0];
    let r = insert(t, &key);
    if r.node == 0 {
        return false;
    }
    wr::<usize>(r.node + 8, np);
    true
}

/// Retire `conn` de la table, comme le jeu quand un joueur part (`0x100c005b0` / `0x100caec0a`).
unsafe fn conn_erase(t: usize, conn: u64) {
    let buckets: usize = rd(t + TABLE_BUCKETS);
    let n: u32 = rd(t + TABLE_LEN);
    if buckets == 0 || n == 0 {
        return;
    }
    let mut link = buckets + 8 * ((conn as u32) % n) as usize;
    let mut guard = 0;
    loop {
        let e: usize = rd(link);
        if e == 0 || guard >= 4096 {
            return;
        }
        if rd::<u64>(e) == conn {
            wr::<usize>(link, rd(e + CONN_NEXT));
            let free: unsafe extern "C-unwind" fn(usize, usize, usize) = std::mem::transmute(image(EXE.pool_free.adresse));
            free(t + TABLE_POOL, e, CONN_NODE);
            wr::<u32>(t + TABLE_COUNT, rd::<u32>(t + TABLE_COUNT).saturating_sub(1));
            return;
        }
        link = e + CONN_NEXT;
        guard += 1;
    }
}

/// La connexion en attente en tête de file : (adresse, joueur, état).
unsafe fn queue_front(s: usize) -> Option<(usize, i32, i32)> {
    let q = object(s, SESSION_QUEUE)?;
    let f: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(image(EXE.queue_front.adresse));
    let p = f(q);
    (p != 0).then(|| (p, rd(p + PENDING_PLAYER), rd(p + PENDING_STATE)))
}

unsafe fn pop_front(s: usize, succeeded: bool) {
    let Some(q) = object(s, SESSION_QUEUE) else { return };
    let f: unsafe extern "C-unwind" fn(usize, u8) = std::mem::transmute(image(EXE.queue_pop.adresse));
    f(q, succeeded as u8);
}

// ---- le re-lien

/// Introduction détournée. Re-lien : un joueur relayé avec nous se présente sur une connexion
/// qu'aucun joueur n'a, et son joueur réseau n'a pas de connexion. Sinon, le traitement d'origine.
unsafe extern "C-unwind" fn intro(msg: *mut u8, s: *mut c_void) {
    let s = s as usize;
    if session_valid(s) {
        SESSION.store(s, Ordering::Relaxed);
        if !msg.is_null() && relink(msg as usize, s) {
            return;
        }
    }
    let orig: Process = std::mem::transmute(ORIG_INTRO.load(Ordering::Acquire));
    orig(msg, s as *mut c_void)
}

unsafe fn relink(msg: usize, s: usize) -> bool {
    let Some(me) = local(s) else { return false };
    let player: i32 = rd(msg + MSG_PLAYER);
    let conn: u64 = rd(msg + MSG_CONNECTION);
    if player < 0 || player == me || conn == 0 || !relayed(s, me, player) {
        return false;
    }
    let Some(pm) = object(s, SESSION_PLAYERS) else { return false };
    if conn_contains(pm + PLAYERS_CONNECTIONS, conn) {
        return false; // arrivée par le relais (la connexion de l'hôte)
    }
    let np = find_player(pm, player);
    if np == 0 || rd::<u64>(np + PLAYER_CONNECTION) != 0 {
        return false;
    }
    // Comme le traitement d'origine : le steamID sur la connexion, et notre connexion en attente
    // vers le joueur retirée (réussie).
    let steam: u64 = rd(msg + MSG_STEAM);
    let manager: usize = rd(image(EXE.net_manager));
    if manager != 0 {
        let connection: unsafe extern "C-unwind" fn(usize, u64) -> usize = std::mem::transmute(image(EXE.connection.adresse));
        let c = connection(manager + MANAGER_CONNECTIONS, conn);
        if c != 0 {
            let set_steam: unsafe extern "C-unwind" fn(usize, u64, u8) = std::mem::transmute(image(EXE.set_steam.adresse));
            set_steam(c, steam, 0);
        }
    }
    if let Some((_, target, _)) = queue_front(s) {
        if target == player {
            pop_front(s, true);
        }
    }
    // Le joueur réseau existant prend la connexion : pas de remplacement, pas de départ publié.
    wr::<u64>(np + PLAYER_CONNECTION, conn);
    if !conn_insert(pm + PLAYERS_CONNECTIONS, conn, np) {
        log(&format!("relink: player {player}: connection {conn} not added to the connection table"));
    }
    remove_pair(s, me, player);
    RELINKED.fetch_or(bit(player), Ordering::Relaxed);
    KEPT.fetch_and(!bit(player), Ordering::Relaxed);
    {
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        let now = now_ms();
        recent.retain(|&(c, until)| c != conn && until > now);
        recent.push((conn, now + REPEATED_MS));
    }
    log(&format!("relink: player {player} linked directly (connection {conn}), pair {me}-{player} removed from the relay"));
    true
}

/// `NetRelay` détourné : une paire déjà relayée est ignorée (l'hôte le renvoie quand une tentative
/// échoue ; le traiter renverrait les introductions et publierait un départ).
unsafe extern "C-unwind" fn relay(msg: *mut u8, s: *mut c_void) {
    let s = s as usize;
    if session_valid(s) && !msg.is_null() {
        SESSION.store(s, Ordering::Relaxed);
        let a: i32 = rd(msg as usize + MSG_PLAYER);
        let b: i32 = rd(msg as usize + MSG_RELAY_EXISTING);
        if relayed(s, a, b) {
            log(&format!("relink: NetRelay {a}-{b} already known, ignored"));
            return;
        }
        if partner_kept_us(msg as usize, s, a, b) {
            return;
        }
        log(&format!("relink: NetRelay {a}-{b} (direct link failed, relayed through the host)"));
    }
    let orig: Process = std::mem::transmute(ORIG_RELAY.load(Ordering::Acquire));
    orig(msg, s as *mut c_void)
}

// ---- une liaison directe perdue passe par l'hôte (BGE-9AAB65)

/// Marque le joueur déconnecté exprès ; vrai s'il l'était (la marque est alors consommée).
fn deliberate(player: i32, mark: bool) -> bool {
    let now = now_ms();
    let mut d = DELIBERATE.lock().unwrap_or_else(|e| e.into_inner());
    d.retain(|&(_, until)| until > now);
    if mark {
        d.retain(|&(p, _)| p != player);
        d.push((player, now + DELIBERATE_MS));
        return true;
    }
    let was = d.iter().any(|&(p, _)| p == player);
    d.retain(|&(p, _)| p != player);
    was
}

fn kept(player: i32) -> bool {
    KEPT.load(Ordering::Relaxed) & bit(player) != 0
}

/// La paire (nous, `player`) passe par l'hôte : la connexion du joueur quitte la table connexion
/// → joueur, le joueur n'en a plus (comme un joueur relayé), la paire entre dans la table des relais
/// dans les deux sens. Le joueur réseau reste : aucun départ n'est publié.
unsafe fn keep_through_host(s: usize, me: i32, player: i32, np: usize) -> bool {
    let (Some(pm), Some(r)) = (object(s, SESSION_PLAYERS), object(s, SESSION_RELAYS)) else { return false };
    let conn: u64 = rd(np + PLAYER_CONNECTION);
    if conn != 0 {
        conn_erase(pm + PLAYERS_CONNECTIONS, conn);
        wr::<u64>(np + PLAYER_CONNECTION, 0);
    }
    add_partner(r, me, player);
    add_partner(r, player, me);
    KEPT.fetch_or(bit(player), Ordering::Relaxed);
    relayed(s, me, player)
}

/// Un `NetRelay(nous, player)` au joueur, par l'hôte (la paire est relayée) : il nous garde par
/// l'hôte lui aussi, même si son bout de la liaison ne s'est pas encore fermé. Construit comme celui
/// de l'hôte (gestionnaire de `NetPeerFailure`, `0x100c246a4` / `0x100cd6b70`) : constructeur de
/// base, drapeaux 0x0101, nouveau, existant ; envoyé par l'entrée + 0xa8 de la session.
unsafe fn tell_partner(s: usize, me: i32, player: i32) {
    #[repr(C, align(8))]
    struct Msg([u8; RELAY_SIZE]);
    let mut m = Msg([0; RELAY_SIZE]);
    let p = m.0.as_mut_ptr();
    let ctor: unsafe extern "C-unwind" fn(*mut u8, u32, u32) = std::mem::transmute(image(EXE.msg_ctor.adresse));
    ctor(p, RELAY_TYPE, 0);
    wr::<usize>(p as usize, image(EXE.relay.vtable));
    wr::<u16>(p as usize + 8, 0x0101);
    wr::<i32>(p as usize + MSG_PLAYER, me);
    wr::<i32>(p as usize + MSG_RELAY_EXISTING, player);
    let vt: usize = rd(s);
    let send: unsafe extern "C-unwind" fn(usize, *mut u8, i32, u32) = std::mem::transmute(rd::<usize>(vt + SESSION_SEND));
    send(s, p, player, 1);
}

/// `ConnectionClosed(session, joueur réseau, notify)` détourné (en ligne : le transport l'atteint
/// aussi sans passer par la vtable).
unsafe extern "C-unwind" fn closed(s: usize, np: usize, notify: u8) {
    if matches!(closed_here(s, np, notify), Some(OnClosed::KeepThroughHost | OnClosed::Ignore)) {
        return;
    }
    let orig: Closed = std::mem::transmute(TRAMP_CLOSED.load(Ordering::Acquire));
    orig(s, np, notify)
}

unsafe fn closed_here(s: usize, np: usize, notify: u8) -> Option<OnClosed> {
    if np == 0 || !session_valid(s) {
        return None;
    }
    let pm = object(s, SESSION_PLAYERS)?;
    let me: i32 = rd(pm + PLAYERS_LOCAL);
    let host: i32 = rd(pm + PLAYERS_HOST);
    let player: i32 = rd(np + PLAYER_ID);
    let hp = find_player(pm, host);
    let connection: u64 = rd(np + PLAYER_CONNECTION);
    let c = Closing {
        pol: super::pol::BgdPolActifs() != 0,
        leaving: rd::<u8>(s + SESSION_LEAVING_FLAG) != 0,
        notify: notify != 0,
        me,
        host,
        player,
        host_linked: hp != 0 && rd::<u64>(hp + PLAYER_CONNECTION) != 0,
        deliberate: deliberate(player, false),
        relayed: relayed(s, me, player),
        kept: kept(player),
        connected: connection != 0,
    };
    let d = on_closed(c);
    match d {
        OnClosed::Civ6(why) => {
            if c.pol && player != me && player >= 0 {
                log(&format!("relink: link to player {player} closed, Civ6 drops it ({why})"));
            }
            KEPT.fetch_and(!bit(player), Ordering::Relaxed);
        }
        OnClosed::Ignore => log(&format!("relink: old link to player {player} closed, already through the host")),
        OnClosed::KeepThroughHost => {
            SESSION.store(s, Ordering::Relaxed);
            if keep_through_host(s, me, player, np) {
                tell_partner(s, me, player);
                log(&format!("relink: direct link to player {player} lost (connection {connection}): kept through the host, pair {me}-{player} relayed"));
            } else {
                log(&format!("relink: direct link to player {player} lost, could not relay the pair: Civ6 drops it"));
                return Some(OnClosed::Civ6("relay failed"));
            }
        }
    }
    Some(d)
}

/// `disconnect(session, joueur)` détourné : le joueur est déconnecté exprès (fermé par l'hôte,
/// parti…) ; sa liaison, fermée un instant plus tard par le transport, ne doit pas être gardée.
unsafe extern "C-unwind" fn disconnect(s: usize, player: i32) {
    deliberate(player, true);
    let orig: Disconnect = std::mem::transmute(ORIG_DISCONNECT.load(Ordering::Acquire));
    orig(s, player)
}

/// Un `NetRelay` qui ne vient pas de l'hôte est celui de BGE (Civ6 ne l'envoie que depuis l'hôte) :
/// le joueur qui a perdu sa liaison avec nous (`tell_partner`). On le garde par l'hôte nous aussi,
/// s'il est encore lié directement. Jamais rendu à Civ6. Vrai si c'était celui de BGE.
unsafe fn partner_kept_us(msg: usize, s: usize, a: i32, b: i32) -> bool {
    let Some(pm) = object(s, SESSION_PLAYERS) else { return false };
    let me: i32 = rd(pm + PLAYERS_LOCAL);
    let host: i32 = rd(pm + PLAYERS_HOST);
    let sender: i32 = rd(msg + MSG_SENDER);
    if sender < 0 || sender == host {
        return false;
    }
    if super::pol::BgdPolActifs() == 0 || b != me || sender != a {
        log(&format!("relink: NetRelay {a}-{b} from player {sender}, not for us: ignored"));
        return true;
    }
    let np = find_player(pm, a);
    if np == 0 || rd::<u64>(np + PLAYER_CONNECTION) == 0 {
        log(&format!("relink: NetRelay from player {a}, who is not linked directly with us: ignored"));
        return true;
    }
    if keep_through_host(s, me, a, np) {
        log(&format!("relink: player {a} lost its direct link to us: kept through the host, pair {me}-{a} relayed"));
    }
    true
}

// ---- messages répétés sur la connexion re-liée

unsafe fn is_repeat(msg: *mut u8) -> bool {
    if msg.is_null() {
        return false;
    }
    let conn: u64 = rd(msg as usize + MSG_CONNECTION);
    let now = now_ms();
    RECENT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|&(c, until)| c == conn && now < until)
}

unsafe fn process_repeated(i: usize, msg: *mut u8, s: *mut c_void) {
    if is_repeat(msg) {
        log(&format!("relink: {} repeated on the re-linked connection, dropped", REPEATED[i]));
        return;
    }
    let orig: Process = std::mem::transmute(ORIG_REPEATED[i].load(Ordering::Acquire));
    orig(msg, s)
}
unsafe extern "C-unwind" fn repeated_register(msg: *mut u8, s: *mut c_void) {
    process_repeated(0, msg, s)
}
unsafe extern "C-unwind" fn repeated_app_register(msg: *mut u8, s: *mut c_void) {
    process_repeated(1, msg, s)
}
unsafe extern "C-unwind" fn repeated_snapshot(msg: *mut u8, s: *mut c_void) {
    process_repeated(2, msg, s)
}

/// Ce qu'appelle l'accroche de `NetSnapshotProcessed` (0 si elle n'est pas posée) : macos_reload.rs
/// accroche ensuite la même case et le vérifie.
pub(crate) fn snapshot_processed() -> usize {
    ORIG_REPEATED[2].load(Ordering::Acquire)
}

// ---- tentatives

/// Ouvre une connexion en attente vers `partner`, comme à l'arrivée d'un joueur.
unsafe fn start(partner: i32, steam: u64) -> Result<(), String> {
    if !INSTALLE.load(Ordering::Relaxed) {
        return Err("not installed".into());
    }
    let s = session().ok_or("no session")?;
    let me = local(s).ok_or("no local player")?;
    if partner < 0 || partner == me {
        return Err(format!("invalid partner {partner}"));
    }
    if !relayed(s, me, partner) {
        return Err(format!("{me}-{partner} is not relayed"));
    }
    if steam == 0 {
        return Err("unknown steamID".into());
    }
    let mut attempt = ATTEMPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(current) = attempt.as_ref() {
        if now_ms().saturating_sub(current.start_ms) < ATTEMPT_MAX_MS {
            return Err(format!("attempt to {} in progress", current.partner));
        }
    }
    // Une connexion échouée restée en tête (à l'arrivée du joueur, ou notre tentative précédente)
    // bloquerait la file : on la retire, comme la réponse que l'hôte n'envoie pas.
    if let Some((_, p, st)) = queue_front(s) {
        if st == STATE_FAILED {
            pop_front(s, false);
            log(&format!("relink: failed connection to {p} popped from the front of the queue"));
        } else {
            return Err(format!("queue busy (player {p}, state {st})"));
        }
    }
    #[repr(C, align(8))]
    struct Msg([u8; MSG_SIZE]);
    let mut msg = Msg([0; MSG_SIZE]);
    wr::<i32>(msg.0.as_mut_ptr() as usize + MSG_PLAYER, partner);
    wr::<u64>(msg.0.as_mut_ptr() as usize + MSG_STEAM, steam);
    RELINKED.fetch_and(!bit(partner), Ordering::Relaxed);
    *attempt = Some(Attempt { partner, start_ms: now_ms() });
    drop(attempt);
    let f: Process = std::mem::transmute(image(EXE.peer_info.traitement.adresse));
    f(msg.0.as_mut_ptr(), s as *mut c_void);
    log(&format!("relink: direct link attempt {me}-{partner} (steamID {steam})"));
    Ok(())
}

/// Où en est la tentative vers `partner` ; une connexion échouée en tête est retirée.
unsafe fn follow(partner: i32) -> State {
    let Some(s) = session() else { return State::Failed };
    let Some(me) = local(s) else { return State::Failed };
    let started = ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|a| a.partner == partner).map(|a| a.start_ms);
    let Some(started) = started else { return State::Failed };
    let front = queue_front(s);
    let relinked = RELINKED.load(Ordering::Relaxed) & bit(partner) != 0;
    let st = state(partner, front.map(|(_, p, st)| (p, st)), relayed(s, me, partner), relinked, now_ms().saturating_sub(started));
    if st != State::InProgress {
        if st == State::Failed {
            if let Some((_, p, _)) = front {
                if p == partner {
                    pop_front(s, false);
                }
            }
        }
        *ATTEMPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        log(&format!("relink: attempt {me}-{partner}: {}", if st == State::Relinked { "direct link" } else { "failed, the pair stays relayed" }));
    }
    st
}

// ---- natives de partie.lua (une chaîne chacune, macos_options.rs dit pourquoi)

fn arg_int(l: *mut c_void, i: c_int) -> Option<i32> {
    // SAFETY : lit un argument Lua par l'API du jeu.
    let t = unsafe { argument_n(l, i) };
    t.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v as i32)
}

/// `Civ6Proxy_MacRelayedPairs()` → « a-b,c-d » (vide sans paire).
unsafe extern "C-unwind" fn lua_pairs(l: *mut c_void) -> c_int {
    let text = if INSTALLE.load(Ordering::Relaxed) { session().map(|s| pairs_text(&pairs(s))).unwrap_or_default() } else { String::new() };
    rendre(l, &text)
}

/// `Civ6Proxy_MacRelinkStart(partenaire, steamID)` → `1` si la tentative a commencé, sinon `0`.
unsafe extern "C-unwind" fn lua_start(l: *mut c_void) -> c_int {
    let partner = arg_int(l, 1).unwrap_or(-1);
    let steam = argument_n(l, 2).trim().parse::<u64>().unwrap_or(0);
    let r = start(partner, steam);
    if let Err(e) = &r {
        log(&format!("relink: no attempt to {partner}: {e}"));
    }
    rendre(l, if r.is_ok() { "1" } else { "0" })
}

/// `Civ6Proxy_MacRelinkState(partenaire)` → `0` en cours, `1` lié directement, `2` échoué.
unsafe extern "C-unwind" fn lua_state(l: *mut c_void) -> c_int {
    let partner = arg_int(l, 1).unwrap_or(-1);
    let st = if INSTALLE.load(Ordering::Relaxed) { follow(partner) } else { State::Failed };
    rendre(
        l,
        match st {
            State::InProgress => "0",
            State::Relinked => "1",
            State::Failed => "2",
        },
    )
}

/// `Civ6Proxy_MacRelayForgetPair(a, b)` → `1` si la paire était dans la table locale (retirée),
/// sinon `0`. Jamais une paire dont on fait partie : `relink` la retire à l'arrivée de
/// l'introduction (voir `lua_forget` de relink.rs).
unsafe extern "C-unwind" fn lua_forget(l: *mut c_void) -> c_int {
    let (Some(a), Some(b)) = (arg_int(l, 1), arg_int(l, 2)) else { return rendre(l, "0") };
    let third_party = |s: usize| local(s).is_some_and(|me| me != a && me != b);
    let removed = INSTALLE.load(Ordering::Relaxed) && session().is_some_and(|s| third_party(s) && remove_pair(s, a, b));
    if removed {
        log(&format!("relink: pair {a}-{b} removed (announced as linked)"));
    }
    rendre(l, if removed { "1" } else { "0" })
}

/// `Civ6Proxy_MacRelinkDropTest()` : ferme une fois notre liaison directe avec le joueur
/// `relink_drop`. Ne fait rien hors des builds de diagnostic.
unsafe extern "C-unwind" fn lua_drop_test(l: *mut c_void) -> c_int {
    #[cfg(feature = "diag")]
    drop_test();
    rendre(l, "0")
}

/// Natives de `partie.lua`, à poser avec celles de macos_salon.rs (`NATIVES_PARTIE`).
pub(crate) const NATIVES_PARTIE: [(LuaCFn, &str); 5] = [
    (lua_pairs, "Civ6Proxy_MacRelayedPairs\0"),
    (lua_start, "Civ6Proxy_MacRelinkStart\0"),
    (lua_state, "Civ6Proxy_MacRelinkState\0"),
    (lua_forget, "Civ6Proxy_MacRelayForgetPair\0"),
    (lua_drop_test, "Civ6Proxy_MacRelinkDropTest\0"),
];

/// Cale placée devant le bloc de `partie.lua` : les fonctions qu'il attend, à nombres.
pub(crate) const CALE_PARTIE: &str = r#"
-- macOS : natives à une seule chaîne (startup_proxy/src/macos_relink.rs).
if Civ6Proxy_MacRelinkStart ~= nil then
	local function BGD_RLN(v) return string.format("%.0f", tonumber(v) or -1); end
	Civ6Proxy_RelayedPairs = function() return tostring(Civ6Proxy_MacRelayedPairs() or ""); end
	Civ6Proxy_RelinkStart = function(p, steam) return tonumber(Civ6Proxy_MacRelinkStart(BGD_RLN(p), tostring(steam or ""))) or 0; end
	Civ6Proxy_RelinkState = function(p) return tonumber(Civ6Proxy_MacRelinkState(BGD_RLN(p))) or 2; end
	Civ6Proxy_RelayForgetPair = function(a, b) return tonumber(Civ6Proxy_MacRelayForgetPair(BGD_RLN(a), BGD_RLN(b))) or 0; end
	Civ6Proxy_RelinkDropTest = function() Civ6Proxy_MacRelinkDropTest(); return 0; end
end
"#;

// ---- mode test (builds de diagnostic seulement), comme sous Windows

/// `relink_test=<joueur>` : la liaison vers ce joueur échoue à l'arrivée, par le vrai chemin
/// d'échec de Civ6 (la connexion en attente passe à l'état 10). Une fois par lancement ; jamais la
/// liaison vers l'hôte.
#[cfg(feature = "diag")]
static TEST_TARGET: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
#[cfg(feature = "diag")]
static ORIG_PEER_INFO: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "diag")]
const STATE_ABANDONED: i32 = 10;
#[cfg(feature = "diag")]
const PENDING_IS_HOST: usize = 0x50;
/// `relink_drop=<joueur>` : à notre prochain tour, notre liaison directe vers ce joueur est fermée
/// par le transport, comme quand elle échoue. Une fois par lancement.
#[cfg(feature = "diag")]
static DROP_TARGET: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

#[cfg(feature = "diag")]
unsafe fn drop_test() {
    let target = DROP_TARGET.load(Ordering::Relaxed);
    if target < 0 || !INSTALLE.load(Ordering::Relaxed) {
        return;
    }
    let Some(s) = session() else { return };
    let Some(pm) = object(s, SESSION_PLAYERS) else { return };
    let np = find_player(pm, target);
    let conn: u64 = if np != 0 { rd(np + PLAYER_CONNECTION) } else { 0 };
    let transport: usize = rd(s + SESSION_TRANSPORT);
    if conn == 0 || transport == 0 {
        log(&format!("relink: test: no direct link to player {target} to close"));
        return;
    }
    DROP_TARGET.store(-1, Ordering::Relaxed);
    log(&format!("relink: test: closing the direct link to player {target} (connection {conn})"));
    let close: unsafe extern "C-unwind" fn(usize, u64, u8) = std::mem::transmute(rd::<usize>(rd::<usize>(transport) + TRANSPORT_CLOSE));
    close(transport, conn, 0);
}

#[cfg(feature = "diag")]
unsafe extern "C-unwind" fn peer_info(msg: *mut u8, s: *mut c_void) {
    let orig: Process = std::mem::transmute(ORIG_PEER_INFO.load(Ordering::Acquire));
    orig(msg, s);
    let target = TEST_TARGET.load(Ordering::Relaxed);
    let s = s as usize;
    if target < 0 || msg.is_null() || rd::<i32>(msg as usize + MSG_PLAYER) != target || !session_valid(s) {
        return;
    }
    let Some(q) = object(s, SESSION_QUEUE) else { return };
    let (begin, end): (usize, usize) = (rd(q + 0x10), rd(q + 0x18));
    if end < begin + 8 {
        return;
    }
    let pending: usize = rd(end - 8);
    if pending == 0 || rd::<i32>(pending + PENDING_PLAYER) != target || rd::<u8>(pending + PENDING_IS_HOST) != 0 {
        return;
    }
    wr::<i32>(pending + PENDING_STATE, STATE_ABANDONED);
    TEST_TARGET.store(-1, Ordering::Relaxed);
    log(&format!("relink: test: link to player {target} marked failed, the host will relay the pair"));
}

// ---- pose

fn fonctions(e: &Exe) -> Vec<&Fonction> {
    let mut v: Vec<&Fonction> = [&e.intro, &e.relay, &e.peer_info].into_iter().chain(&e.repeated).map(|m| &m.traitement).collect();
    v.extend([
        &e.queue_front,
        &e.queue_pop,
        &e.connection,
        &e.set_steam,
        &e.player_find,
        &e.conn_insert,
        &e.add_partner,
        &e.msg_ctor,
        &e.pool_free,
        &e.delete,
        &e.closed,
        &e.thunk,
        &e.disconnect,
        &e.send,
        &e.leaving,
    ]);
    v.extend(&e.getters);
    v
}

/// Toutes les empreintes et toutes les cases de vtable. `octets(adresse, n)` lit l'image, `case`
/// une case de pointeur ramenée à l'adresse de l'exe. Partagé par l'exe chargé et les fichiers.
fn verifier_avec<'a>(e: &Exe, octets: impl Fn(usize, usize) -> &'a [u8], case: impl Fn(usize) -> usize) -> Result<(), String> {
    for f in fonctions(e) {
        if fnv(octets(f.adresse, f.taille)) != f.empreinte {
            return Err(format!("{} en {:#x}", f.nom, f.adresse));
        }
    }
    for m in [&e.intro, &e.relay, &e.peer_info].into_iter().chain(&e.repeated) {
        if case(m.vtable + PROCESS) != m.traitement.adresse {
            return Err(format!("vtable de {} en {:#x}", m.traitement.nom, m.vtable));
        }
    }
    for &vt in &e.sessions {
        let attendu = [
            (SESSION_SEND, &e.send),
            (SESSION_DISCONNECT, &e.disconnect),
            (SESSION_CLOSED, &e.thunk),
            (SESSION_GETTERS[0], &e.getters[0]),
            (SESSION_GETTERS[1], &e.getters[1]),
            (SESSION_GETTERS[2], &e.getters[2]),
            (SESSION_LEAVING, &e.leaving),
        ];
        for (k, f) in attendu {
            if case(vt + k) != f.adresse {
                return Err(format!("session {vt:#x} + {k:#x} : {} attendu", f.nom));
            }
        }
    }
    Ok(())
}

unsafe fn verifier() -> Result<(), String> {
    verifier_avec(&EXE, |a, n| std::slice::from_raw_parts(image(a) as *const u8, n), |a| rd::<usize>(image(a)).wrapping_sub(SLIDE.load(Ordering::Relaxed)))
}

/// Remplace la case `vtable + offset` par `hook`, l'original rangé d'abord dans `orig`.
unsafe fn poser(vtable: usize, offset: usize, hook: usize, orig: &AtomicUsize) -> Result<(), String> {
    let case = image(vtable + offset);
    orig.store(rd::<usize>(case), Ordering::Release);
    if super::reload::poser_case(case, hook) {
        Ok(())
    } else {
        Err(format!("vtable en {vtable:#x} non modifiable"))
    }
}

/// Appelée au démarrage, avant que le jeu n'exécute ce code. `Err` : rien n'est posé.
pub unsafe fn installer(_mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    if !enabled(&cfg) {
        log("relink: turned off (relink=off)");
        return Ok(());
    }
    SLIDE.store(slide as usize, Ordering::Relaxed);
    verifier().map_err(|m| format!("unknown exe ({m}), re-link not installed"))?;
    let e = &EXE;
    let repeated: [Process; 3] = [repeated_register, repeated_app_register, repeated_snapshot];
    poser(e.relay.vtable, PROCESS, relay as Process as usize, &ORIG_RELAY)?;
    for (i, m) in e.repeated.iter().enumerate() {
        poser(m.vtable, PROCESS, repeated[i] as usize, &ORIG_REPEATED[i])?;
    }
    poser(e.intro.vtable, PROCESS, intro as Process as usize, &ORIG_INTRO)?;
    INSTALLE.store(true, Ordering::Relaxed);
    log(&format!("relink: re-link of relayed pairs installed (macOS {})", std::env::consts::ARCH));
    // Liaisons perdues : `disconnect` dans les deux vtables de session (la même fonction), puis le
    // détour de `ConnectionClosed`.
    let perdues = (|| {
        for &vt in &e.sessions {
            poser(vt, SESSION_DISCONNECT, disconnect as Disconnect as usize, &ORIG_DISCONNECT)?;
        }
        patch::hook_with_trampoline_publie(image(e.closed.adresse), e.prologue, closed as Closed as usize, &TRAMP_CLOSED)
    })();
    match perdues {
        Ok(methode) => log(&format!("relink: a lost direct link goes through the host (with the fixes on, {methode})")),
        Err(m) => log(&format!("relink: {m}, lost links not kept")),
    }
    #[cfg(feature = "diag")]
    {
        if let Some(target) = drop_target(&cfg) {
            DROP_TARGET.store(target, Ordering::Relaxed);
            log(&format!("relink: test: the direct link to player {target} will be closed at our next turn"));
        }
        if let Some(target) = test_target(&cfg) {
            TEST_TARGET.store(target, Ordering::Relaxed);
            match poser(e.peer_info.vtable, PROCESS, peer_info as Process as usize, &ORIG_PEER_INFO) {
                Ok(()) => log(&format!("relink: test: the link to player {target} will fail on arrival")),
                Err(m) => log(&format!("relink: test: {m}")),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child");
        std::fs::read(p).ok()
    }

    /// Tranche `cpu` d'un binaire universel.
    fn tranche(b: &[u8], cpu: u32) -> Option<&[u8]> {
        let be = |o: usize| b.get(o..o + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap()));
        if be(0)? != 0xcafe_babe {
            return None;
        }
        (0..be(4)? as usize).find_map(|i| {
            let e = 8 + 20 * i;
            (be(e)? == cpu).then(|| b.get(be(e + 8)? as usize..(be(e + 8)? + be(e + 12)?) as usize)).flatten()
        })
    }

    /// Décalage dans le fichier d'une adresse, par les segments du Mach-O.
    fn decalage(t: &[u8], a: usize) -> usize {
        let u32_ = |o: usize| u32::from_le_bytes(t[o..o + 4].try_into().unwrap()) as usize;
        let u64_ = |o: usize| u64::from_le_bytes(t[o..o + 8].try_into().unwrap()) as usize;
        let mut o = 32;
        for _ in 0..u32_(16) {
            if u32_(o) == 0x19 {
                let (vm, fo, fs) = (u64_(o + 24), u64_(o + 40), u64_(o + 48));
                if (vm..vm + fs).contains(&a) {
                    return fo + a - vm;
                }
            }
            o += u32_(o + 4);
        }
        panic!("{a:#x} hors des segments");
    }

    fn octets(t: &[u8], a: usize, n: usize) -> &[u8] {
        &t[decalage(t, a)..decalage(t, a) + n]
    }

    fn mot(t: &[u8], a: usize) -> u32 {
        u32::from_le_bytes(octets(t, a, 4).try_into().unwrap())
    }

    /// Une case de pointeur du fichier (pointeur brut, ou chaîné : 36 bits bas).
    fn case(t: &[u8], a: usize) -> usize {
        (u64::from_le_bytes(octets(t, a, 8).try_into().unwrap()) & 0xf_ffff_ffff) as usize
    }

    /// Cible d'un `b`/`bl` arm64.
    fn branche(t: &[u8], a: usize) -> usize {
        patch::cible_branche(a, mot(t, a)).unwrap_or_else(|| panic!("pas de branche en {a:#x}"))
    }

    /// Page + bas d'un `adrp` suivi d'un `add` (arm64).
    fn adrp_add(t: &[u8], a: usize) -> usize {
        let (adrp, add) = (mot(t, a), mot(t, a + 4));
        assert_eq!(adrp & 0x9f00_0000, 0x9000_0000, "adrp en {a:#x}");
        assert_eq!(add & 0xffc0_0000, 0x9100_0000, "add en {:#x}", a + 4);
        let imm = (((adrp >> 5) & 0x7_ffff) << 2 | (adrp >> 29) & 3) as i64;
        let imm = if imm & (1 << 20) != 0 { imm - (1 << 21) } else { imm };
        ((a & !0xfff) as i64 + (imm << 12)) as usize + ((add >> 10) & 0xfff) as usize
    }

    /// Cible d'un opérande `[rip + d]` x86_64 dont le déplacement finit l'instruction (`at` : début
    /// de l'instruction, `n` : sa longueur).
    fn rip(t: &[u8], at: usize, n: usize) -> usize {
        let d = i32::from_le_bytes(octets(t, at + n - 4, 4).try_into().unwrap());
        (at as i64 + n as i64 + d as i64) as usize
    }

    fn fichier_ok(t: &[u8], e: &Exe) {
        assert_eq!(verifier_avec(e, |a, n| octets(t, a, n), |a| case(t, a)), Ok(()));
    }

    #[test]
    fn exe_arm64() {
        let Some(b) = exe() else { return };
        let t = tranche(&b, 0x0100_000c).expect("tranche arm64");
        fichier_ok(t, &ARM);
        // Traitement de l'introduction : relais (+ 0x290), joueur + 0x3c, gestionnaire réseau
        // (adrp/add puis ldr), connexion + 0x10 (64 bits), connexions + 0x88, file (+ 0x270), steamID
        // de la connexion en attente + 0x6c, retrait de la tête, joueurs (+ 0x278), `CreateNetPlayer`.
        let preuves: [(usize, u32, &str); 15] = [
            (0x1_00c2_ea10, 0xf941_4908, "ldr x8, [x8, #0x290]"),
            (0x1_00c2_ea1c, 0xb940_3e61, "ldr w1, [x19, #0x3c]"),
            (0x1_00c2_ea30, 0xf940_0108, "ldr x8, [x8]"),
            (0x1_00c2_ea34, 0xf940_0a61, "ldr x1, [x19, #0x10]"),
            (0x1_00c2_ea38, 0x9102_2100, "add x0, x8, #0x88"),
            (0x1_00c2_ea48, 0xf941_3908, "ldr x8, [x8, #0x270]"),
            (0x1_00c2_eac8, 0xf846_c2c1, "ldur x1, [x22, #0x6c]"),
            (0x1_00c2_ec98, 0xf940_2261, "ldr x1, [x19, #0x40] (steamID)"),
            (0x1_00c2_ecac, 0xf941_3d08, "ldr x8, [x8, #0x278]"),
            (0x1_00c2_ecb8, 0xf940_0a61, "ldr x1, [x19, #0x10]"),
            // NetRelay : nouveau + 0x3c, existant + 0x40.
            (0x1_00c2_4c4c, 0x2947_8a61, "ldp w1, w2, [x19, #0x3c]"),
            // NetPeerInfoSteam : joueur + 0x3c, steamID + 0x40.
            (0x1_00c2_e760, 0xf940_2263, "ldr x3, [x19, #0x40]"),
            // Connexion en attente : joueur + 0x40, vers l'hôte + 0x50, état + 0x54 ; échec : 0xb.
            (0x1_00c1_e6b0, 0xb900_4002, "str w2, [x0, #0x40]"),
            (0x1_00c1_e6bc, 0x3901_4003, "strb w3, [x0, #0x50]"),
            (0x1_00c1_fa10, 0xb900_5708, "str w8, [x24, #0x54]"),
        ];
        for (a, w, nom) in preuves {
            assert_eq!(mot(t, a), w, "{a:#x} : {nom}");
        }
        assert_eq!(adrp_add(t, 0x1_00c2_ea28), ARM.net_manager, "gestionnaire réseau");
        assert_eq!(branche(t, 0x1_00c2_ea3c), ARM.connection.adresse);
        assert_eq!(branche(t, 0x1_00c2_ea54), ARM.queue_front.adresse);
        assert_eq!(branche(t, 0x1_00c2_ead4), ARM.set_steam.adresse);
        assert_eq!(branche(t, 0x1_00c2_ec90), ARM.queue_pop.adresse);
        assert_eq!(branche(t, 0x1_00c2_ecc4), 0x1_00bf_fd30, "CreateNetPlayer");
        assert_eq!(mot(t, 0x1_00c1_fa0c), 0x5280_0168, "mov w8, #0xb");
        // Joueur réseau : connexion + 0x10 (64 bits), identifiant + 0x18, lu au début de
        // ConnectionClosed.
        assert_eq!(mot(t, 0x1_00bf_f4c4), 0xa900_841f, "stp xzr, x1, [x0, #8]");
        assert_eq!(mot(t, 0x1_00bf_f4c8), 0xb900_1802, "str w2, [x0, #0x18]");
        assert_eq!(mot(t, 0x1_00bf_f650), 0xb940_1800, "ldr w0, [x0, #0x18]");
        assert_eq!(branche(t, 0x1_00c0_b900), 0x1_00bf_f650);
        // CreateNetPlayer : connexion → joueur en + 0x40, insertion puis joueur au nœud + 8.
        assert_eq!(mot(t, 0x1_00c0_0244), 0x9101_0260, "add x0, x19, #0x40");
        assert_eq!(branche(t, 0x1_00c0_0254), ARM.conn_insert.adresse);
        assert_eq!(mot(t, 0x1_00c0_025c), 0xf900_0517, "str x23, [x8, #8]");
        // Départ d'un joueur : retrait de la table connexion → joueur, inliné (clé = connexion du
        // joueur, seaux + 0x48, nombre + 0x50, réserve + 0x64, nœud de 0x18, compte + 0x54).
        for (a, w, nom) in [
            (0x1_00c0_05b0, 0xf940_0ad8, "ldr x24, [x22, #0x10]"),
            (0x1_00c0_05b4, 0xb940_52a8, "ldr w8, [x21, #0x50]"),
            (0x1_00c0_05c0, 0xf940_26a9, "ldr x9, [x21, #0x48]"),
            (0x1_00c0_05f8, 0x9101_92b7, "add x23, x21, #0x64"),
            (0x1_00c0_0608, 0xf940_0828, "ldr x8, [x1, #0x10]"),
            (0x1_00c0_0614, 0x5280_0302, "mov w2, #0x18"),
            (0x1_00c0_061c, 0xb940_56a8, "ldr w8, [x21, #0x54]"),
        ] {
            assert_eq!(mot(t, a), w, "{a:#x} : {nom}");
        }
        assert_eq!(branche(t, 0x1_00c0_0618), ARM.pool_free.adresse);
        // Vidage de la table des relais : vecteur rendu par operator delete, nœud de 0x28 à la
        // réserve + 0x24.
        assert_eq!(mot(t, 0x1_00c0_1ac8), 0x9100_9274, "add x20, x19, #0x24");
        assert_eq!(mot(t, 0x1_00c0_1aec), 0xf940_06a0, "ldr x0, [x21, #8]");
        assert_eq!(branche(t, 0x1_00c0_1af8), ARM.delete.adresse);
        assert_eq!(mot(t, 0x1_00c0_1b04), 0x5280_0502, "mov w2, #0x28");
        assert_eq!(branche(t, 0x1_00c0_1b08), ARM.pool_free.adresse);
        // Le traitement de NetRelay ajoute la paire par la fonction qui appelle l'ajout d'un
        // partenaire dans les deux sens.
        assert_eq!(branche(t, 0x1_00c2_4c58), 0x1_00c0_1b6c);
        assert_eq!(branche(t, 0x1_00c0_1bb0), ARM.add_partner.adresse);
        // NetPeerFailure (hôte) : NetRelay de type 0x4b5, vtable, drapeaux, expéditeur + 0x28 au
        // nouveau (+ 0x3c), existant (+ 0x40) ; l'envoi au joueur par la session + 0xa8.
        assert_eq!(mot(t, 0x1_00c2_46e0), 0xb940_2a95, "ldr w21, [x20, #0x28]");
        assert_eq!(mot(t, 0x1_00c2_46ec), 0x5280_96a1, "mov w1, #0x4b5");
        assert_eq!(branche(t, 0x1_00c2_46f4), ARM.msg_ctor.adresse);
        assert_eq!(adrp_add(t, 0x1_00c2_46fc), ARM.relay.vtable);
        assert_eq!(mot(t, 0x1_00c2_470c), 0x2908_d3f5, "stp w21, w20, [sp, #0x44] (message en sp + 8)");
        assert_eq!(mot(t, 0x1_00c2_4760), 0xf940_5508, "ldr x8, [x8, #0xa8]");
        // Taille de NetRelay : sa fabrique alloue 0x48 octets.
        assert_eq!(mot(t, 0x1_00c2_a17c), 0x5280_0900, "mov w0, #0x48");
        // disconnect : relais vers ConnectionClosed (+ 0x110) pour un joueur relayé ; sinon le
        // transport (+ 0x28), sa fermeture (+ 0x18), la connexion du joueur (+ 0x10).
        assert_eq!(mot(t, 0x1_00c0_aa28), 0xf940_8902, "ldr x2, [x8, #0x110]");
        assert_eq!(mot(t, 0x1_00c0_abf4), 0xf940_1660, "ldr x0, [x19, #0x28]");
        assert_eq!(mot(t, 0x1_00c0_abf8), 0xf940_0aa1, "ldr x1, [x21, #0x10]");
        assert_eq!(mot(t, 0x1_00c0_ac00), 0xf940_0d03, "ldr x3, [x8, #0x18]");
        // Le relais de + 0x110 : mov w2, #1 ; b ConnectionClosed.
        assert_eq!(mot(t, ARM.thunk.adresse), 0x5280_0022);
        assert_eq!(branche(t, ARM.thunk.adresse + 4), ARM.closed.adresse);
        // Accesseurs de la session et « on part ».
        assert_eq!(mot(t, ARM.getters[0].adresse), 0xf940_2400, "ldr x0, [x0, #0x48]");
        assert_eq!(mot(t, ARM.getters[1].adresse), 0xf940_2000, "ldr x0, [x0, #0x40]");
        assert_eq!(mot(t, ARM.getters[2].adresse), 0xf940_3000, "ldr x0, [x0, #0x60]");
        assert_eq!(mot(t, ARM.leaving.adresse), 0x3942_0400, "ldrb w0, [x0, #0x81]");
        // Le prologue recopié de ConnectionClosed : quatre stp, rien de relatif.
        for k in 0..4 {
            assert_eq!(mot(t, ARM.closed.adresse + 4 * k) & 0xffc0_0000, if k == 0 { 0xa980_0000 } else { 0xa900_0000 }, "stp {k}");
        }
        // L'insertion rend son résultat par x8 (retour indirect) : `mov x19, x8` puis `stp x21, x8,
        // [x19]` et l'octet « inséré » en + 0x10.
        assert_eq!(mot(t, 0x1_00c0_1544), 0xaa08_03f3, "mov x19, x8");
        assert_eq!(mot(t, 0x1_00c0_16c8), 0xa900_2275, "stp x21, x8, [x19]");
    }

    #[test]
    fn exe_x86_64() {
        let Some(b) = exe() else { return };
        let t = tranche(&b, 0x0100_0007).expect("tranche x86_64");
        fichier_ok(t, &X86);
        let preuves: [(usize, &[u8], &str); 28] = [
            // Traitement de l'introduction.
            (0x1_00ce_2b37, &[0xff, 0x90, 0x90, 0x02, 0, 0], "call [rax+0x290]"),
            (0x1_00ce_2b3d, &[0x8b, 0x73, 0x3c], "mov esi, [rbx+0x3c]"),
            (0x1_00ce_2b57, &[0x48, 0x8b, 0x73, 0x10], "mov rsi, [rbx+0x10]"),
            (0x1_00ce_2b5b, &[0xbf, 0x88, 0, 0, 0], "mov edi, 0x88"),
            (0x1_00ce_2b60, &[0x48, 0x03, 0x38], "add rdi, [rax]"),
            (0x1_00ce_2b71, &[0xff, 0x90, 0x70, 0x02, 0, 0], "call [rax+0x270]"),
            (0x1_00ce_2bf9, &[0x49, 0x8b, 0x74, 0x24, 0x6c], "mov rsi, [r12+0x6c]"),
            (0x1_00ce_2e59, &[0xff, 0x90, 0x78, 0x02, 0, 0], "call [rax+0x278]"),
            // NetRelay, NetPeerInfoSteam.
            (0x1_00cd_712a, &[0x8b, 0x73, 0x3c, 0x8b, 0x53, 0x40], "mov esi, [rbx+0x3c] ; mov edx, [rbx+0x40]"),
            (0x1_00ce_288f, &[0x8b, 0x73, 0x3c, 0x48, 0x8b, 0x4b, 0x40], "mov esi, [rbx+0x3c] ; mov rcx, [rbx+0x40]"),
            // Connexion en attente : joueur + 0x40, vers l'hôte + 0x50, état + 0x54, steamID + 0x6c ;
            // échec : 0xb.
            (0x1_00cd_014b, &[0x89, 0x57, 0x40], "mov [rdi+0x40], edx"),
            (0x1_00cd_0156, &[0x88, 0x4f, 0x50], "mov [rdi+0x50], cl"),
            (0x1_00cd_2647, &[0x49, 0x89, 0x44, 0x24, 0x6c], "mov [r12+0x6c], rax"),
            (0x1_00cd_1606, &[0xc7, 0x43, 0x54, 0x0b, 0, 0, 0], "mov dword [rbx+0x54], 0xb"),
            // Joueur réseau : connexion + 0x10, identifiant + 0x18.
            (0x1_00ca_d8e2, &[0x48, 0x89, 0x77, 0x10, 0x89, 0x57, 0x18], "mov [rdi+0x10], rsi ; mov [rdi+0x18], edx"),
            (0x1_00ca_da74, &[0x8b, 0x47, 0x18], "mov eax, [rdi+0x18]"),
            // CreateNetPlayer : connexion → joueur en + 0x40, joueur au nœud + 8.
            (0x1_00ca_e5d2, &[0x49, 0x8d, 0x74, 0x24, 0x40], "lea rsi, [r12+0x40]"),
            (0x1_00ca_e603, &[0x4c, 0x89, 0x78, 0x08], "mov [rax+8], r15"),
            // Départ d'un joueur : retrait inliné de la table connexion → joueur.
            (0x1_00ca_ec0a, &[0x4d, 0x8b, 0x6c, 0x24, 0x10], "mov r13, [r12+0x10]"),
            (0x1_00ca_ec14, &[0x41, 0xf7, 0x77, 0x50], "div dword [r15+0x50]"),
            (0x1_00ca_ec18, &[0x49, 0x8b, 0x47, 0x48], "mov rax, [r15+0x48]"),
            (0x1_00ca_ec45, &[0x49, 0x8d, 0x47, 0x64], "lea rax, [r15+0x64]"),
            (0x1_00ca_ec5d, &[0xba, 0x18, 0, 0, 0], "mov edx, 0x18"),
            (0x1_00ca_ec6b, &[0x41, 0xff, 0x4f, 0x54], "dec dword [r15+0x54]"),
            // Vidage de la table des relais.
            (0x1_00ca_fc99, &[0x4c, 0x8d, 0x77, 0x24], "lea r14, [rdi+0x24]"),
            (0x1_00ca_fce6, &[0xba, 0x28, 0, 0, 0], "mov edx, 0x28"),
            // disconnect : transport + 0x28, connexion du joueur + 0x10, fermeture + 0x18.
            (0x1_00cb_9e9d, &[0x48, 0x8b, 0x7b, 0x28, 0x49, 0x8b, 0x77, 0x10], "mov rdi, [rbx+0x28] ; mov rsi, [r15+0x10]"),
            (0x1_00cb_9ea8, &[0x48, 0x8b, 0x40, 0x18], "mov rax, [rax+0x18]"),
        ];
        for (a, o, nom) in preuves {
            assert_eq!(octets(t, a, o.len()), o, "{a:#x} : {nom}");
        }
        assert_eq!(octets(t, 0x1_00ce_2b50, 3), [0x48, 0x8d, 0x05], "lea rax, [rip+d]");
        assert_eq!(rip(t, 0x1_00ce_2b50, 7), X86.net_manager, "gestionnaire réseau");
        // Appels : ceux du traitement de l'introduction (`CreateNetPlayer` en dernier), l'identifiant
        // du joueur au début de ConnectionClosed, l'insertion, la réserve, operator delete, l'ajout
        // d'une paire, le constructeur de message, le relais de + 0x110.
        for (a, cible) in [
            (0x1_00ce_2b63, X86.connection.adresse),
            (0x1_00ce_2b7a, X86.queue_front.adresse),
            (0x1_00ce_2c03, X86.set_steam.adresse),
            (0x1_00ce_2e3b, X86.queue_pop.adresse),
            (0x1_00ce_2e6d, 0x1_00ca_e280),
            (0x1_00cb_acff, 0x1_00ca_da70),
            (0x1_00ca_e5f7, X86.conn_insert.adresse),
            (0x1_00ca_ec66, X86.pool_free.adresse),
            (0x1_00ca_fce1, X86.delete.adresse),
            (0x1_00ca_fcf1, X86.pool_free.adresse),
            (0x1_00cd_7139, 0x1_00ca_fd60),
            (0x1_00ca_fd97, X86.add_partner.adresse),
            (0x1_00cd_6bc1, X86.msg_ctor.adresse),
            (0x1_00cb_bc2a, X86.closed.adresse),
        ] {
            assert_eq!(patch::cible_rel32_x86(a, octets(t, a, 5)), Some(cible), "appel en {a:#x}");
        }
        // NetPeerFailure (hôte) : type 0x4b5, drapeaux, vtable de NetRelay, expéditeur + 0x28.
        assert_eq!(octets(t, 0x1_00cd_6bab, 4), [0x45, 0x8b, 0x7e, 0x28], "mov r15d, [r14+0x28]");
        assert_eq!(octets(t, 0x1_00cd_6bba, 5), [0xbe, 0xb5, 0x04, 0, 0], "mov esi, 0x4b5");
        assert_eq!(octets(t, 0x1_00cd_6bc6, 6), [0x66, 0xc7, 0x45, 0xa0, 0x01, 0x01], "mov word [rbp-0x60], 0x101");
        assert_eq!(rip(t, 0x1_00cd_6bcc, 7), X86.relay.vtable);
        // Message en rbp - 0x68 : nouveau en + 0x3c (rbp - 0x2c), existant en + 0x40 (rbp - 0x28).
        assert_eq!(octets(t, 0x1_00cd_6bd7, 8), [0x44, 0x89, 0x7d, 0xd4, 0x44, 0x89, 0x65, 0xd8]);
        assert_eq!(octets(t, 0x1_00cd_6c31, 6), [0xff, 0x90, 0xa8, 0, 0, 0], "call [rax+0xa8]");
        // Taille de NetRelay : 0x48 octets.
        assert_eq!(octets(t, 0x1_00cd_c7a7, 5), [0xbf, 0x48, 0, 0, 0], "mov edi, 0x48");
        // Le relais de + 0x110 : edx = 1.
        assert_eq!(octets(t, X86.thunk.adresse + 4, 5), [0xba, 0x01, 0, 0, 0], "mov edx, 1");
        // Accesseurs et « on part ».
        assert_eq!(octets(t, X86.getters[0].adresse + 4, 4), [0x48, 0x8b, 0x47, 0x48]);
        assert_eq!(octets(t, X86.getters[1].adresse + 4, 4), [0x48, 0x8b, 0x47, 0x40]);
        assert_eq!(octets(t, X86.getters[2].adresse + 4, 4), [0x48, 0x8b, 0x47, 0x60]);
        assert_eq!(octets(t, X86.leaving.adresse + 4, 7), [0x0f, 0xb6, 0x87, 0x81, 0, 0, 0]);
        // Le prologue recopié de ConnectionClosed : push rbp ; mov rbp, rsp ; cinq push ; sub rsp.
        assert_eq!(
            octets(t, X86.closed.adresse, X86.prologue),
            [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0xa8, 0x02, 0, 0]
        );
        // L'insertion rend son résultat par adresse : rdi (caché), table en rsi, clé en rdx.
        assert_eq!(octets(t, 0x1_00ce_11e1, 6), [0x48, 0x89, 0xd1, 0x49, 0x89, 0xf6], "mov rcx, rdx ; mov r14, rsi");
    }

    #[test]
    fn deux_tranches_distinctes() {
        // Une adresse arm64 reprise telle quelle en x86_64 (le défaut corrigé dans ports_mac.rs) se
        // verrait ici.
        let (a, x) = (fonctions(&ARM), fonctions(&X86));
        for (fa, fx) in a.iter().zip(&x) {
            assert_eq!(fa.nom, fx.nom);
            assert_ne!(fa.adresse, fx.adresse, "{}", fa.nom);
            assert_ne!(fa.empreinte, fx.empreinte, "{}", fa.nom);
        }
        assert_ne!(ARM.net_manager, X86.net_manager);
        assert_ne!(ARM.sessions, X86.sessions);
    }

    #[test]
    fn natives_et_cale() {
        use super::super::salon_texte::PARTIE_BLOCK;
        for nom in ["Civ6Proxy_RelayedPairs", "Civ6Proxy_RelinkStart", "Civ6Proxy_RelinkState", "Civ6Proxy_RelayForgetPair", "Civ6Proxy_RelinkDropTest"] {
            assert!(PARTIE_BLOCK.contains(nom) && CALE_PARTIE.contains(&format!("{nom} = function")), "{nom}");
        }
        for (_, n) in NATIVES_PARTIE {
            assert!(CALE_PARTIE.contains(n.trim_end_matches('\0')), "{n}");
        }
    }
}
