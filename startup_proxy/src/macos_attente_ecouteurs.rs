//! L'attente des écouteurs sous macOS, côté exe : le pendant d'attente_ecouteurs.rs (voir son en-tête
//! pour le défaut et le correctif), avec la même règle (attente_ecouteurs_regle.rs). Le proxy de
//! GameCore (proxy/src/messages_retenus_mac.rs) retient ses messages d'après l'export
//! `BgdEvenementsEnAttente` de ce chargeur, et lui annonce chaque nouvelle partie
//! (`BgdEvenementsNouvellePartie`). Correctif POL à bit (`POL_BIT_ATTENTE_ECOUTEURS`), posé par
//! défaut (`MAC_SANS_ESSAI` ; `poser_essais`, macos.rs), pas encore essayé avec un PC, et appliqué seulement avec son bit, en partie réseau (`BgdPartieReseau`).
//! En x86_64 (Mac Intel, Rosetta), jamais essayé dans le jeu : posé seulement avec `macos_essai=on`.
//!
//! Relevé dans Civ6_Exe_Child arm64 (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`), avec
//! leurs pendants dans l'exe Windows DX11 1.0.12.74 (base `0x140000000`) :
//! - les puits, inscrits sous la clé de leur événement comme sous Windows (la clé chargée avant la
//!   recherche du nœud, le puits rangé dans ce nœud après) : production `0x1012db5ec` (`141950`),
//!   amélioration `0x1012de128` (`148de0`), fin de tour `0x1012d55c0` (`14c030`). Chacun lit
//!   l'écouteur immédiat de la fiche de son événement (types `0x5f`, `0x8f` et `0x10`, les mêmes que
//!   sous Windows), range l'événement dans la file, puis rend le verrou de la file (`0x1008c5d28`,
//!   `b 0x100270eac`, le pendant de `LeaveCriticalSection`) : `bl` en `0x1012db694`, `0x1012de1f4` et
//!   `0x1012d5684` ;
//! - le relais que l'application appelle pour chaque événement de la file (fiche `+0x20`, avec
//!   l'événement et la fiche), que l'exe y inscrit au démarrage : un saut seul (`0x1012339f4`,
//!   `0x1012267bc`, `0x101210a80`, chacun inscrit une seule fois) vers un corps qui appelle lui-même
//!   les écouteurs (`0x101233a68`, `0x101226830`, `0x101210af4`, mêmes octets ; Windows passe par une
//!   fonction commune, `db800`) ;
//! - le lancement des tâches de GameCore, dans `Civ6App::UpdateFrame` (`0x1011e42dc`, `76998`) :
//!   l'appel de la condition qui le saute (`0x101312824`, `169530`, une simple lecture) en
//!   `0x1011e4cb8` (`76ac3`), suivi du lancement (`0x10137d93c` puis `0x10137fa74`, `f66c0` puis
//!   `f3df0`) ;
//! - l'appel qui vide la file (`0x1011ed270`, `6d420`) en `0x1011e40dc` (`6d762`), une fois par image,
//!   juste après l'écriture de l'attente des événements en cours (`0x1011e40d8`, `+48h` de la file),
//!   que lit la mise en cours de chaque événement (`0x1011f3704`, `6d850`). Gestionnaire des files
//!   `0x10d41b740` (`12c7800`), même disposition.
//!
//! En x86_64, les mêmes fonctions et les mêmes appels (`X86`), à deux détails près : le relais d'un
//! événement a un cadre inutile (`push rbp ; mov rbp, rsp ; pop rbp`) avant son saut, et le
//! déverrouillage aussi. Gestionnaire des files `0x10e239980`, même disposition.
//!
//! Les trois `bl` de sortie, l'appel de la condition et celui qui vide la file deviennent des `bl` vers
//! un saut absolu (par `x16`, libre à un appel ; `jmp [rip]` en x86_64) aux relais `sortie`, `sans_tache` et `vider` ; le saut de chaque relais d'événement
//! va, par un saut absolu de même, au relais `distribution`, qui appelle le corps puis compte
//! l'événement distribué. Les fonctions sont vérifiées entières (empreinte FNV-1a) et les sauts mot à
//! mot avant toute écriture, et tout est posé au démarrage, avant que le jeu n'exécute ce code.
//!
//! Journal : `attente des écouteurs : …`.

use super::attente_ecouteurs_regle::{Attente, Bilan, Issue, Note, Passage, ABANDON_MS, DELAI_MS, N};
use super::journal::log;
use super::{absent, patch, pol, version};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Une fonction de l'exe : adresse, taille, empreinte FNV-1a de ses octets.
struct Fonction {
    nom: &'static str,
    adresse: usize,
    taille: usize,
    empreinte: u64,
}

/// Les adresses d'une architecture. Tableaux dans l'ordre des événements (production, amélioration, fin de tour).
struct Jeu {
    x86: bool,
    puits: [Fonction; N],
    /// Les corps des relais.
    corps: [Fonction; N],
    mise_a_jour: Fonction,
    condition: Fonction,
    publier: Fonction,
    vider: Fonction,
    mise_en_cours: Fonction,
    /// L'appel qui rend le verrou de la file dans chaque puits, et le saut de chaque relais.
    sorties: [usize; N],
    relais: [usize; N],
    /// Les octets du relais avant son saut.
    avant_relais: &'static [u8],
    /// Le déverrouillage d'une file, un saut (`b 0x100270eac` ; `jmp 0x1002be090`), et ses octets.
    deverrouiller: usize,
    deverrouiller_octets: &'static [u8],
    /// L'appel de la condition dans `Civ6App::UpdateFrame`.
    porte: usize,
    /// L'appel qui vide la file des événements.
    vidage: usize,
}

const ARM: Jeu = Jeu {
    x86: false,
    puits: [
        Fonction { nom: "puits de la production", adresse: 0x1_012d_b5ec, taille: 0xc0, empreinte: 0x704e_101b_18dc_b01d },
        Fonction { nom: "puits des améliorations", adresse: 0x1_012d_e128, taille: 0xe4, empreinte: 0x31f4_3026_abff_c9df },
        Fonction { nom: "puits de la fin de tour", adresse: 0x1_012d_55c0, taille: 0xdc, empreinte: 0x6d8f_f757_5f9a_29cd },
    ],
    corps: [
        Fonction { nom: "relais de la production", adresse: 0x1_0123_3a68, taille: 0x1d4, empreinte: 0x261e_1cf8_cdc0_90aa },
        Fonction { nom: "relais des améliorations", adresse: 0x1_0122_6830, taille: 0x1d4, empreinte: 0x261e_1cf8_cdc0_90aa },
        Fonction { nom: "relais de la fin de tour", adresse: 0x1_0121_0af4, taille: 0x1d4, empreinte: 0x261e_1cf8_cdc0_90aa },
    ],
    mise_a_jour: Fonction { nom: "Civ6App::UpdateFrame", adresse: 0x1_011e_42dc, taille: 0xa8c, empreinte: 0xae2e_2569_1c11_592f },
    condition: Fonction { nom: "condition du lancement", adresse: 0x1_0131_2824, taille: 0x14, empreinte: 0xdf82_720e_3d88_d60e },
    publier: Fonction { nom: "publication des événements", adresse: 0x1_011e_4054, taille: 0x288, empreinte: 0xbebf_dea9_254a_5dcc },
    vider: Fonction { nom: "vidage de la file", adresse: 0x1_011e_d270, taille: 0x2dc, empreinte: 0x8ecf_c8de_92a9_3d10 },
    mise_en_cours: Fonction { nom: "mise en cours des événements", adresse: 0x1_011f_3704, taille: 0x1c0, empreinte: 0x8f38_2b77_3242_31da },
    sorties: [0x1_012d_b694, 0x1_012d_e1f4, 0x1_012d_5684],
    relais: [0x1_0123_39f4, 0x1_0122_67bc, 0x1_0121_0a80],
    avant_relais: &[],
    deverrouiller: 0x1_008c_5d28,
    deverrouiller_octets: &0x17e6_ac61u32.to_le_bytes(),
    porte: 0x1_011e_4cb8,
    vidage: 0x1_011e_40dc,
};

const X86: Jeu = Jeu {
    x86: true,
    puits: [
        Fonction { nom: "puits de la production", adresse: 0x1_0136_af00, taille: 0xe0, empreinte: 0x89df_d6f9_b6bf_d065 },
        Fonction { nom: "puits des améliorations", adresse: 0x1_0136_dbe0, taille: 0xe0, empreinte: 0x521c_bdae_441e_68c7 },
        Fonction { nom: "puits de la fin de tour", adresse: 0x1_0136_4f30, taille: 0xd0, empreinte: 0xdd77_3f90_b53c_6690 },
    ],
    corps: [
        Fonction { nom: "relais de la production", adresse: 0x1_012c_d4b0, taille: 0x180, empreinte: 0x0f9d_b20e_4d31_a5c1 },
        Fonction { nom: "relais des améliorations", adresse: 0x1_012c_1ab0, taille: 0x180, empreinte: 0x0f9d_b20e_4d31_a5c1 },
        Fonction { nom: "relais de la fin de tour", adresse: 0x1_012a_e5b0, taille: 0x180, empreinte: 0x0f9d_b20e_4d31_a5c1 },
    ],
    mise_a_jour: Fonction { nom: "Civ6App::UpdateFrame", adresse: 0x1_0127_c920, taille: 0xbf0, empreinte: 0x418d_f630_f24e_64c4 },
    condition: Fonction { nom: "condition du lancement", adresse: 0x1_013a_49f0, taille: 0x10, empreinte: 0x77ac_aedf_2451_c678 },
    publier: Fonction { nom: "publication des événements", adresse: 0x1_0127_c660, taille: 0x2c0, empreinte: 0x7050_ed82_b5ec_d279 },
    vider: Fonction { nom: "vidage de la file", adresse: 0x1_0128_6e00, taille: 0x330, empreinte: 0xb304_0d13_032f_5a80 },
    mise_en_cours: Fonction { nom: "mise en cours des événements", adresse: 0x1_0128_dda0, taille: 0x1f0, empreinte: 0x9a0e_d9e9_b38b_a582 },
    sorties: [0x1_0136_afc6, 0x1_0136_dca6, 0x1_0136_4ff3],
    relais: [0x1_012c_d435, 0x1_012c_1a35, 0x1_012a_e535],
    avant_relais: &CADRE,
    deverrouiller: 0x1_0096_75c0,
    deverrouiller_octets: &[0x55, 0x48, 0x89, 0xe5, 0x5d, 0xe9, 0xc6, 0x6a, 0x95, 0xff],
    porte: 0x1_0127_d459,
    vidage: 0x1_0127_c6db,
};

/// `push rbp ; mov rbp, rsp ; pop rbp`.
const CADRE: [u8; 5] = [0x55, 0x48, 0x89, 0xe5, 0x5d];

const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

static ATTENTE: Attente = Attente::new(Duration::from_millis(DELAI_MS));
static BILAN: Mutex<Bilan> = Mutex::new(Bilan::NEUF);
static INSTALLE: AtomicBool = AtomicBool::new(false);
static SLIDE: AtomicUsize = AtomicUsize::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 40;

fn image(a: usize) -> usize {
    (a as isize + SLIDE.load(Ordering::Relaxed) as isize) as usize
}

fn log_limite(msg: &str) {
    if LOGS.fetch_add(1, Ordering::Relaxed) < MAX_LOGS {
        log(&format!("attente des écouteurs : {msg}"));
    }
}

fn noter(issue: &Issue) {
    let note = BILAN.lock().unwrap_or_else(|p| p.into_inner()).noter(issue);
    match note {
        Some(Note::Bilan { retenues, moyenne_ms, max_ms, passages, delais }) => log_limite(&format!(
            "{retenues} retenues, {moyenne_ms:.1} ms en moyenne, {max_ms:.0} ms au plus, {passages} files gardées vidées, {delais} abandons"
        )),
        Some(Note::Delai) => log_limite(&format!(
            "événements non distribués par le jeu après {ABANDON_MS} ms, GameCore repart sans attendre jusqu'à la distribution suivante"
        )),
        None => {}
    }
}

fn actif() -> bool {
    pol::BgdPolBits() & version::POL_BIT_ATTENTE_ECOUTEURS != 0 && absent::BgdPartieReseau() != 0
}

/// Lu par le proxy de GameCore (messages_retenus_mac.rs) avant chaque message : 1 s'il doit arrêter
/// de vider sa file, des événements suivis attendant leurs écouteurs.
#[no_mangle]
pub extern "C" fn BgdEvenementsEnAttente() -> u32 {
    if !INSTALLE.load(Ordering::Relaxed) {
        return 0;
    }
    let issue = ATTENTE.retenir(actif(), Instant::now());
    noter(&issue);
    (issue == Issue::Retenue) as u32
}

/// Appelé par le proxy de GameCore à chaque nouvelle partie (le détour de `DllCreateGameContext`) :
/// les comptes repartent de zéro.
#[no_mangle]
pub extern "C" fn BgdEvenementsNouvellePartie() {
    ATTENTE.remettre();
}

/// Le déverrouillage : la file, rend ce que rend l'original.
type Sortie = unsafe extern "C" fn(usize) -> usize;
/// Le corps d'un relais : l'événement et sa fiche.
type Relais = unsafe extern "C-unwind" fn(usize, usize) -> usize;
/// Le jeu ne définit et ne lit que l'octet bas en x86_64 : la valeur est transmise, jamais comparée.
type Condition = unsafe extern "C" fn() -> u32;
/// Le gestionnaire des files.
type Vidage = unsafe extern "C-unwind" fn(usize);

/// Remplace le déverrouillage de la file dans le puits de l'événement `E`.
unsafe extern "C" fn sortie<const E: usize>(file: usize) -> usize {
    // Compté avant de rendre la file : l'application ne peut pas distribuer l'événement avant.
    ATTENTE.range(E);
    let origine: Sortie = std::mem::transmute::<usize, Sortie>(image(JEU.deverrouiller));
    origine(file)
}

/// Remplace le relais de l'événement `E` : ses écouteurs, puis le compte.
unsafe extern "C-unwind" fn distribution<const E: usize>(evenement: usize, fiche: usize) -> usize {
    let corps: Relais = std::mem::transmute::<usize, Relais>(image(JEU.corps[E].adresse));
    let r = corps(evenement, fiche);
    ATTENTE.distribue(E, Instant::now());
    r
}

/// Remplace, sur le fil de l'application, la condition qui saute le lancement d'une tâche de
/// GameCore : pas de nouvelle tâche tant que des événements attendent leurs écouteurs.
unsafe extern "C" fn sans_tache() -> u32 {
    if BgdEvenementsEnAttente() == 1 {
        return 1;
    }
    let origine: Condition = std::mem::transmute::<usize, Condition>(image(JEU.condition.adresse));
    let r = origine();
    GAME_SAYS_NO.store(r & 0xff, Ordering::Relaxed);
    ASKED.fetch_add(1, Ordering::Relaxed);
    r
}

// TESTBED ONLY: what holds the events when nothing moves any more.
static GAME_SAYS_NO: AtomicU32 = AtomicU32::new(9);
static ASKED: AtomicU32 = AtomicU32::new(0);
static HELD: Mutex<Option<(Instant, u32, u32)>> = Mutex::new(None);

unsafe fn watch(manager: usize) {
    let rd = |a: usize| std::ptr::read_unaligned(a as *const u32);
    let active = rd(manager + 4) as usize;
    let queue = manager + 0x20 + active * 0x90;
    let swaps = rd(queue + 0x30);
    let mut text = String::new();
    let mut guards = 0;
    for b in 0..2usize {
        let buffer = queue + b * 0x18;
        let (start, used) = (std::ptr::read_unaligned(buffer as *const usize), rd(buffer + 0x10) as usize);
        text += &format!(" | {} {used}:", if b == (!swaps & 1) as usize { "current" } else { "next" });
        let (mut i, mut n) = (0, 0);
        while start != 0 && i + 0x50 <= used && n < 8 {
            let guard = rd(start + i + 0x44);
            guards += (b == (!swaps & 1) as usize) as u32 * guard;
            text += &format!(" ({})", (0..0x60).step_by(4).map(|o| format!("{:x}", rd(start + i + o))).collect::<Vec<_>>().join(" "));
            i += (rd(start + i) as usize).max(0x50);
            n += 1;
        }
    }
    let mut held = HELD.lock().unwrap_or_else(|p| p.into_inner());
    let asked = ASKED.load(Ordering::Relaxed);
    if guards == 0 {
        *held = None;
        return;
    }
    let now = Instant::now();
    match *held {
        Some((since, s, said)) if s == swaps => {
            let secs = now.duration_since(since).as_secs() as u32;
            if secs >= 12 {
                // Experiment: what if nobody held it?
                let buffer = queue + (!swaps & 1) as usize * 0x18;
                let (start, used) = (std::ptr::read_unaligned(buffer as *const usize), rd(buffer + 0x10) as usize);
                let mut i = 0;
                while start != 0 && i + 0x50 <= used {
                    ((start + i + 0x44) as *mut u32).write_unaligned(0);
                    i += (rd(start + i) as usize).max(0x50);
                }
                *held = None;
                log(&format!("events held for {secs} s: let go"));
                return;
            }
            if secs >= 8 && secs >= said * 4 {
                *held = Some((since, s, secs.max(4)));
                log(&format!("events held for {secs} s: queue {active} swaps {swaps}, the game says no: {}, asked {asked}{text}", GAME_SAYS_NO.load(Ordering::Relaxed)));
            }
        }
        _ => *held = Some((now, swaps, 0)),
    }
}

/// Remplace, sur le fil de l'application, l'appel qui vide la file des événements.
unsafe extern "C-unwind" fn vider(gestionnaire: usize) {
    watch(gestionnaire);
    if ATTENTE.avant_de_vider(gestionnaire, Instant::now()) == Passage::Debut {
        BILAN.lock().unwrap_or_else(|p| p.into_inner()).passage();
        log_limite(&format!("événements encore gardés par une animation ou une fenêtre après {DELAI_MS} ms, la file se vide sans l'attendre"));
    }
    let origine: Vidage = std::mem::transmute::<usize, Vidage>(image(JEU.vider.adresse));
    origine(gestionnaire);
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// La cible du branchement `octets` en `site` (`bl`/`call` si `appel`, sinon `b`/`jmp rel32`), s'il en est un.
fn cible(x86: bool, site: usize, octets: &[u8], appel: bool) -> Option<usize> {
    if x86 {
        (octets[0] == if appel { 0xe8 } else { 0xe9 }).then(|| patch::cible_rel32_x86(site, octets)).flatten()
    } else {
        let mot = u32::from_le_bytes(octets[..4].try_into().ok()?);
        (mot >> 26 == if appel { 0x25 } else { 0x05 }).then(|| patch::cible_branche(site, mot)).flatten()
    }
}

/// Les fonctions, entières, et les sauts, dans l'image chargée à `slide`.
unsafe fn verifier(j: &Jeu, slide: isize) -> Result<(), String> {
    let lus = |a: usize, n: usize| std::slice::from_raw_parts((a as isize + slide) as *const u8, n);
    for f in j.puits.iter().chain(&j.corps).chain([&j.mise_a_jour, &j.condition, &j.publier, &j.vider, &j.mise_en_cours]) {
        if fnv(lus(f.adresse, f.taille)) != f.empreinte {
            return Err(format!("exe inattendu ({} en {:#x}), rien posé", f.nom, f.adresse));
        }
    }
    let inattendu = |site: usize| Err(format!("exe inattendu (saut en {site:#x}), rien posé"));
    for (&site, corps) in j.relais.iter().zip(&j.corps) {
        let avant = j.avant_relais;
        if lus(site - avant.len(), avant.len()) != avant || cible(j.x86, site, lus(site, 5), false) != Some(corps.adresse) {
            return inattendu(site);
        }
    }
    if lus(j.deverrouiller, j.deverrouiller_octets.len()) != j.deverrouiller_octets {
        return inattendu(j.deverrouiller);
    }
    Ok(())
}

/// `bl`/`call` (`appel`) ou `b`/`jmp` de `depuis` vers `vers`, s'il est à portée (±128 Mo en arm64, ±2 Go en x86_64).
fn branchement(depuis: usize, vers: usize, appel: bool) -> Option<Vec<u8>> {
    if JEU.x86 {
        patch::rel32_x86(if appel { 0xe8 } else { 0xe9 }, depuis, vers).map(|b| b.to_vec())
    } else {
        patch::branche(depuis, vers).map(|b| (u32::from_le_bytes(b) | (appel as u32) << 31).to_le_bytes().to_vec())
    }
}

/// Distance de la page aux sites : 120 Mo en arm64 ; 1 Go en x86_64, où 240 Mo de l'exe suivent les sites.
const PORTEE: usize = if JEU.x86 { 1 << 30 } else { 120 << 20 };

/// Place de chaque saut dans la page : les `N` sorties, les `N` relais, la condition, puis le vidage.
const PLACE: usize = 0x10;

/// Appelé au démarrage par `poser_essais` (macos.rs), avant que le jeu n'exécute ce code.
pub unsafe fn installer(slide: isize) -> Result<String, String> {
    verifier(&JEU, slide)?;
    SLIDE.store(slide as usize, Ordering::Relaxed);
    let accroches: [usize; 2 * N + 2] = [
        sortie::<0> as Sortie as usize,
        sortie::<1> as Sortie as usize,
        sortie::<2> as Sortie as usize,
        distribution::<0> as Relais as usize,
        distribution::<1> as Relais as usize,
        distribution::<2> as Relais as usize,
        sans_tache as Condition as usize,
        vider as Vidage as usize,
    ];
    let mut page = Vec::new();
    for a in accroches {
        let mut saut = patch::jump(a);
        saut.resize(PLACE, 0);
        page.extend(saut);
    }
    let p = patch::executable_near(&page, image(JEU.porte), PORTEE)?;
    let hors = || "page hors de portée, rien posé".to_string();
    // Tous les branchements d'abord, pour ne rien écrire si l'un est hors de portée. Les relais avant les
    // sorties : un événement distribué sans avoir été compté rangé ne compte pas (`distribue`). La
    // condition et le vidage en dernier.
    let mut ecritures = Vec::new();
    for e in 0..N {
        ecritures.push((JEU.relais[e], branchement(image(JEU.relais[e]), p + (N + e) * PLACE, false).ok_or_else(hors)?));
    }
    for e in 0..N {
        ecritures.push((JEU.sorties[e], branchement(image(JEU.sorties[e]), p + e * PLACE, true).ok_or_else(hors)?));
    }
    ecritures.push((JEU.porte, branchement(image(JEU.porte), p + 2 * N * PLACE, true).ok_or_else(hors)?));
    ecritures.push((JEU.vidage, branchement(image(JEU.vidage), p + (2 * N + 1) * PLACE, true).ok_or_else(hors)?));
    let mut methode = "";
    for (site, octets) in &ecritures {
        methode = patch::write_code(image(*site), octets).map_err(|e| format!("écriture en {site:#x} : {e}"))?;
    }
    INSTALLE.store(true, Ordering::Relaxed);
    Ok(format!(
        "événements suivis comptés, et GameCore prié de retenir ses messages jusqu'à ce que leurs écouteurs aient tourné, correctifs POL actifs en réseau, {DELAI_MS} ms au plus derrière une animation ou une fenêtre (sorties {:#x}, {:#x}, {:#x} ; relais {:#x}, {:#x}, {:#x} ; lancement {:#x} ; vidage {:#x}) ({methode})",
        JEU.sorties[0], JEU.sorties[1], JEU.sorties[2], JEU.relais[0], JEU.relais[1], JEU.relais[2], JEU.porte, JEU.vidage
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home)
            .join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child");
        std::fs::read(p).ok()
    }

    /// Les clés des événements (`cle`, attente_ecouteurs.rs) : CITY_PRODUCTION_CHANGED,
    /// IMPROVEMENT_ADDED_TO_MAP, PLAYER_TURN_DEACTIVATED.
    const CLES: [u32; N] = [0x2842_ce14, 0xe5b2_0b82, 0x6c4d_c5c4];
    /// Le chargement de chaque clé avant la recherche de son nœud, dans l'inscription des puits.
    const RECHERCHES: [usize; N] = [0x1_012c_cd1c, 0x1_012c_e144, 0x1_012c_a724];
    /// L'insertion d'un nœud.
    const INSERER: usize = 0x1_012e_dbe4;
    /// Le gestionnaire des files, et où chaque puits le charge.
    const GESTIONNAIRE: usize = 0x1_0d41_b740;
    const SECTIONS: [usize; N] = [0x1_012d_b634, 0x1_012d_e194, 0x1_012d_5620];
    /// Les types des événements (leur fiche : `0x10d41b740 + 0xb0 + type × 0x30`, par banque de `0x4800`).
    const TYPES: [usize; N] = [0x5f, 0x8f, 0x10];
    /// La lecture de l'écouteur immédiat dans chaque puits, et l'inscription de chaque relais.
    const LECTURES: [usize; N] = [0x1_012d_b648, 0x1_012d_e1a8, 0x1_012d_5634];
    const INSCRIPTIONS: [usize; N] = [0x1_0120_8198, 0x1_0120_5dc0, 0x1_0120_222c];

    /// Le mot en `a`, une adresse de `__TEXT` (son décalage dans la tranche arm64 : `a - 0x100000000`).
    fn mot_de(t: &[u8], a: usize) -> u32 {
        let o = a - 0x1_0000_0000;
        u32::from_le_bytes(t[o..o + 4].try_into().unwrap())
    }

    /// La cible de `adrp xN ; add xN, xN, #lo` en `a`, et `N`.
    fn adresse(t: &[u8], a: usize) -> (usize, u32) {
        let (p, s) = (mot_de(t, a), mot_de(t, a + 4));
        assert_eq!(p & 0x9f00_0000, 0x9000_0000, "adrp en {a:#x}");
        assert_eq!(s & 0xffc0_0000, 0x9100_0000, "add en {:#x}", a + 4);
        assert_eq!((s & 31, (s >> 5) & 31), (p & 31, p & 31));
        let imm = ((((p >> 5) & 0x7_ffff) << 2 | (p >> 29) & 3) as i64) << 43 >> 31;
        (((a as i64 & !0xfff) + imm) as usize + ((s >> 10) & 0xfff) as usize, p & 31)
    }

    /// `ldr`/`str` 64 bits `x9, [x8, #off]`.
    fn x9_x8(base: u32, off: usize) -> u32 {
        base | ((off / 8) as u32) << 10 | 8 << 5 | 9
    }

    /// Les fonctions et sauts vérifiés à l'installation, les appels redirigés, et le lien entre chaque
    /// événement, son puits, sa fiche et son relais.
    #[test]
    fn sites_de_l_exe_arm64() {
        let Some(b) = exe() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        unsafe { verifier(&ARM, t.as_ptr() as isize - 0x1_0000_0000) }.unwrap();
        let bl = |a: usize| {
            let m = mot_de(t, a);
            assert_eq!(m >> 26, 0x25, "bl en {a:#x}");
            patch::cible_branche(a, m)
        };
        assert_eq!(bl(ARM.porte), Some(ARM.condition.adresse));
        // Le vidage de la file : l'attente des événements en cours écrite juste avant, dans la file active.
        assert_eq!(bl(ARM.vidage), Some(ARM.vider.adresse));
        assert_eq!(adresse(t, ARM.vidage - 0x18), (GESTIONNAIRE, 0));
        assert_eq!(mot_de(t, ARM.vidage - 0x10), 0xb940_0409, "ldr w9, [x0, #4]");
        assert_eq!(mot_de(t, ARM.vidage - 4), 0x3901_a128, "strb w8, [x9, #0x68]");
        for (e, s) in SECTIONS.iter().enumerate() {
            assert_eq!(adresse(t, *s), (GESTIONNAIRE, 19), "{}", ARM.puits[e].nom);
        }
        for e in 0..N {
            assert_eq!(bl(ARM.sorties[e]), Some(ARM.deverrouiller), "{}", ARM.puits[e].nom);
            let s = ARM.sorties[e] - ARM.puits[e].adresse;
            assert!(s < ARM.puits[e].taille);
            // La clé, sa recherche, l'insertion faute de nœud, puis le puits rangé dans le nœud.
            let k = RECHERCHES[e];
            assert_eq!(mot_de(t, k), 0x5280_0009 | (CLES[e] & 0xffff) << 5, "{}", ARM.puits[e].nom);
            assert_eq!(mot_de(t, k + 4), 0x72a0_0009 | (CLES[e] >> 16) << 5);
            assert_eq!(bl(k + 0x70), Some(INSERER));
            assert_eq!(adresse(t, k + 0x80), (ARM.puits[e].adresse, 10));
            assert_eq!(mot_de(t, k + 0x88), 0xf900_150a, "str x10, [x8, #0x28]");
            // Le puits lit l'écouteur immédiat de sa fiche, où l'exe inscrit le relais.
            assert_eq!(mot_de(t, LECTURES[e]), x9_x8(0xf940_0000, 0xb0 + TYPES[e] * 0x30 + 0x10));
            assert!((ARM.puits[e].adresse..ARM.sorties[e]).contains(&LECTURES[e]));
            assert_eq!(adresse(t, INSCRIPTIONS[e]), (ARM.relais[e], 9));
            assert_eq!(mot_de(t, INSCRIPTIONS[e] + 8), x9_x8(0xf900_0000, TYPES[e] * 0x30 + 0x20));
        }
    }

    /// Tranche x86_64 d'un binaire universel (macho.rs n'a que `tranche_arm64`). Là aussi, une adresse
    /// de `__TEXT` moins `0x100000000` est son décalage.
    fn tranche_x86_64(b: &[u8]) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let e = (0..be(4)).map(|i| 8 + 20 * i).find(|&e| be(e) == 0x0100_0007).expect("tranche x86_64");
        &b[be(e + 8)..be(e + 8) + be(e + 12)]
    }

    /// Les mêmes liens en x86_64, et aucun `call`/`jmp rel32` du jeu dans une instruction remplacée.
    #[test]
    fn sites_de_l_exe_x86_64() {
        let Some(b) = exe() else { return };
        let t = tranche_x86_64(&b);
        unsafe { verifier(&X86, t.as_ptr() as isize - 0x1_0000_0000) }.unwrap();
        let lus = |a: usize, n: usize| &t[a - 0x1_0000_0000..][..n];
        let appel = |a: usize| cible(true, a, lus(a, 5), true);
        /// Le gestionnaire des files, et où chaque puits et la publication le chargent.
        const GESTIONNAIRE: usize = 0x1_0e23_9980;
        // La cible de `lea r64, [rip + d32]` en `a`.
        let lea = |a: usize| {
            assert_eq!((lus(a, 2)[0] & 0xfb, lus(a, 2)[1], lus(a, 3)[2] & 0xc7), (0x48, 0x8d, 0x05), "lea en {a:#x}");
            (a as i64 + 7 + i32::from_le_bytes(lus(a + 3, 4).try_into().unwrap()) as i64) as usize
        };
        assert_eq!(appel(X86.porte), Some(X86.condition.adresse));
        assert_eq!(appel(X86.vidage), Some(X86.vider.adresse));
        assert_eq!(lea(0x1_0127_c6c5), GESTIONNAIRE);
        assert_eq!(lus(X86.vidage - 4, 4), [0x88, 0x44, 0x0f, 0x68], "mov [rdi+rcx+0x68], al");
        const NOEUDS: [usize; N] = [0x1_0135_d414, 0x1_0135_e994, 0x1_0135_ab94];
        const INSCRIPTIONS: [usize; N] = [0x1_012a_4fa3, 0x1_012a_238f, 0x1_0129_da73];
        for e in 0..N {
            let (puits, sortie) = (&X86.puits[e], X86.sorties[e]);
            assert_eq!(appel(sortie), Some(X86.deverrouiller), "{}", puits.nom);
            let code = puits.adresse..puits.adresse + puits.taille - 5;
            assert_eq!(code.clone().filter(|&a| appel(a) == Some(X86.deverrouiller)).collect::<Vec<_>>(), [sortie]);
            // Le gestionnaire, puis l'écouteur immédiat de la fiche : `mov rcx, [rbx+rax+d32]`.
            assert_eq!(code.clone().filter(|&a| lus(a, 3) == [0x48, 0x8d, 0x1d] && lea(a) == GESTIONNAIRE).count(), 1);
            let lecture = [&[0x48, 0x8b, 0x8c, 0x03][..], &((0xb0 + TYPES[e] * 0x30 + 0x10) as u32).to_le_bytes()].concat();
            assert_eq!(code.clone().filter(|&a| lus(a, 8) == lecture).count(), 1, "{}", puits.nom);
            // La clé cherchée (`cmp dword [rdx+0x20], clé`), puis le puits rangé dans son nœud.
            assert_eq!(lus(NOEUDS[e] - 0x54, 7), [&[0x81, 0x7a, 0x20][..], &CLES[e].to_le_bytes()].concat());
            assert_eq!(lea(NOEUDS[e]), puits.adresse);
            assert_eq!(lus(NOEUDS[e] + 7, 4), [0x48, 0x89, 0x48, 0x28], "mov [rax+0x28], rcx");
            // Le relais, du début de sa fonction, inscrit dans la fiche : `mov [rcx+r14+d32], rdx`.
            assert_eq!(lea(INSCRIPTIONS[e]), X86.relais[e] - CADRE.len());
            let inscrit = [&[0x4a, 0x89, 0x94, 0x31][..], &((0xb0 + TYPES[e] * 0x30 + 0x20) as u32).to_le_bytes()].concat();
            assert_eq!(lus(INSCRIPTIONS[e] + 7, 8), inscrit);
        }
        let sites: Vec<usize> = X86.sorties.into_iter().chain(X86.relais).chain([X86.porte, X86.vidage]).collect();
        assert_eq!(sites.len(), 2 * N + 2);
        for a in 0x1_0000_0000..0x1_0192_2000 {
            if let Some(c) = patch::cible_rel32_x86(a, lus(a, 5)) {
                assert!(!sites.iter().any(|s| (s + 1..s + 5).contains(&c)), "{a:#x} arrive en {c:#x}");
            }
        }
    }

    /// Fonctions du jeu appelées par adresse : voir cibles_mac.rs.
    #[test]
    fn cibles_des_appels_directs() {
        let mut paires = vec![
            ("déverrouillage", ARM.deverrouiller, X86.deverrouiller),
            ("condition", ARM.condition.adresse, X86.condition.adresse),
            ("vidage", ARM.vider.adresse, X86.vider.adresse),
        ];
        paires.extend((0..N).map(|e| (ARM.corps[e].nom, ARM.corps[e].adresse, X86.corps[e].adresse)));
        super::super::cibles::verifier("Civ6_Exe_Child", &paires);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn page() {
        assert!(patch::jump(0).len() <= PLACE);
        assert_eq!(branchement(0x1000, 0x2000, true), Some(vec![0xe8, 0xfb, 0x0f, 0, 0]));
        assert_eq!(branchement(0x2000, 0x1000, false), Some(vec![0xe9, 0xfb, 0xef, 0xff, 0xff]));
        assert_eq!(branchement(0x1000, 0x1000 + (3 << 30), true), None);
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn page() {
        assert_eq!(patch::jump(0).len(), PLACE);
        assert_eq!(branchement(0x1000, 0x2000, true), Some(0x9400_0400u32.to_le_bytes().to_vec()));
        assert_eq!(branchement(0x1000, 0x2000, false), Some(0x1400_0400u32.to_le_bytes().to_vec()));
        assert_eq!(branchement(0x1000, 0x1000 + (200 << 20), true), None);
    }
}
