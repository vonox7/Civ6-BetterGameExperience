//! Index des tables du contrôle de synchro sous macOS, le pendant de index_synchro.rs (voir son
//! en-tête : le constat, la portée d'un index, quand il décrit la table). Mêmes règles
//! (index_synchro_regle.rs), même réglage (`index_synchro=on|verify|off`), mêmes lignes de journal.
//!
//! **Le même défaut.** Le seau est `(clé & 0xffffffff) % nombre de seaux` dans les deux tranches
//! (`udiv w10, w8, w9` ; `mov eax, ecx` / `div esi`), et presque toutes les clés d'archive ont les
//! mêmes 32 bits bas.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`) :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | construction du contrôle du client | `0x100bd7488` (`0x41c` octets) | `0x100c82eb0` (`0x4c0`) |
//! | sa recherche-insertion, premier parcours | `0x100bdb644`, `+0x10` à `+0x50` | `0x100c87da0`, `+0x9` à `+0x3e` |
//! | insertion si absente, le parcours qui la précède | `0x100bde614`, `+0x38` à `+0x5c` | `0x100cdf6a0`, `+0x1a` à `+0x52` |
//! | lecture d'un contrôle reçu (sa table) | `0x100c2bacc` (`0x2a4`) | `0x100cdf120` (`0x370`) |
//! | traitement par l'hôte (macos_sync_notes.rs) | `0x100bdbbbc` (`0x1350`) | `0x100c88270` (`0x1780`) |
//! | archives du client cherchées chez l'hôte | `0x100bdbd40` à `0x100bdbd80` | `0x100c883f0` à `0x100c88432` |
//! | archives de l'hôte cherchées chez le client | `0x100bdc76c` à `0x100bdc7ac` | `0x100c88f38` à `0x100c88f72` |
//! | retrait d'un contrôle de la file, les suivants recopiés | `0x100bdd45c` (`0x174`) | `0x100c8a0b0` (`0x1b0`) |
//!
//! Tables : gestionnaire de l'hôte en `+0x10` (seaux `+0x18`, leur nombre `+0x20`, éléments `+0x24`),
//! contrôle en `+0x40` (`+0x48`, `+0x50`, `+0x54`), nœuds comme sous Windows.
//!
//! **Le parcours remplacé sur place.** Chaque parcours laisse assez de place pour préparer deux
//! arguments, charger une adresse absolue et appeler une fonction Rust ordinaire : pas de relais
//! proche. L'appel perd les registres volatils et les drapeaux ; aucun n'est relu à la sortie, sauf
//! ceux que le code posé recharge (`x8`/`rcx` la clé, `x0`/`r8` la table, `x1`/`rsi` le nombre de
//! seaux). La fonction rend le nœud et, pour l'insertion, la place du seau, dans les deux registres
//! d'un résultat de seize octets. Aucun saut du jeu n'arrive au milieu d'un parcours.
//!
//! Différences avec Windows :
//! - quatre parcours et non cinq : la lecture d'un contrôle reçu appelle l'insertion commune
//!   (`0x100bde614`), que Windows y a recopiée ;
//! - une portée de plus, le retrait d'un contrôle de la file : recopier les contrôles suivants une
//!   case plus bas réinsère toutes leurs archives par cette même insertion, chaque fois précédée du
//!   parcours. L'index de Windows n'a pas cette portée ;
//! - la portée du traitement est ouverte par `sur_controle` (macos_sync_notes.rs), déjà détour de
//!   l'entrée du gestionnaire de l'hôte.

use super::journal::log;
use super::options::lire as lire_reglages;
use super::patch;
use super::salon_texte::actif_off;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

// `Site::B` et ce qui rend la fin de la table ne servent que sous Windows.
#[path = "index_synchro_regle.rs"]
#[allow(dead_code)]
mod regle;
use regle::{chercher, etat, mode, poser_mode, Garde, Mode, Portee, Site};

const EST_X86: bool = cfg!(target_arch = "x86_64");

#[derive(Clone, Copy)]
struct Fonction {
    adresse: usize,
    taille: usize,
    empreinte: u64,
}

const fn f(adresse: usize, taille: usize, empreinte: u64) -> Fonction {
    Fonction { adresse, taille, empreinte }
}

struct Exe {
    /// Construction, lecture, retrait de la file : détournées, avec les octets recopiés dans le
    /// trampoline (aucune instruction relative).
    portees: [(Fonction, usize); 3],
    /// Recherche-insertion, insertion, traitement par l'hôte : elles contiennent les parcours.
    hotes: [Fonction; 3],
}

const ARM: Exe = Exe {
    portees: [
        (f(0x1_00bd_7488, 0x41c, 0x2525_2e98_8e6d_e0c7), 16),
        (f(0x1_00c2_bacc, 0x2a4, 0x8df4_4cca_60f7_f2c9), 16),
        (f(0x1_00bd_d45c, 0x174, 0xd2a9_38a2_de8c_b98d), 16),
    ],
    hotes: [
        f(0x1_00bd_b644, 0xc0, 0xc38a_bfac_aed4_cfec),
        f(0x1_00bd_e614, 0x244, 0x2a59_e4a7_9901_db93),
        f(0x1_00bd_bbbc, 0x1350, 0x8c10_8a41_97c5_f1e1),
    ],
};

const X86: Exe = Exe {
    portees: [
        (f(0x1_00c8_2eb0, 0x4c0, 0xb47d_bb13_8ef6_ae5d), 20),
        (f(0x1_00cd_f120, 0x370, 0x8468_1644_d29b_a03e), 20),
        (f(0x1_00c8_a0b0, 0x1b0, 0xb99e_026b_ec3a_da9b), 17),
    ],
    hotes: [
        f(0x1_00c8_7da0, 0xd0, 0xb6ce_0ce5_c667_8852),
        f(0x1_00cd_f6a0, 0x2f0, 0xea24_76d2_88d8_538b),
        f(0x1_00c8_8270, 0x1780, 0x1c9c_88ef_cc8b_eca5),
    ],
};

const EXE: Exe = if EST_X86 { X86 } else { ARM };

// ---- les parcours

/// Un parcours remplacé, de `debut` à `fin` (exclue).
struct Parcours {
    site: Site,
    debut: usize,
    fin: usize,
    /// Suite du jeu quand la clé est trouvée, et quand elle manque.
    trouve: usize,
    absent: usize,
    /// Table et clé dans les deux premiers arguments.
    avant: Vec<u8>,
    /// Après l'appel, trouvée ou non (en x86_64, finit par le `test` du nœud).
    apres: Vec<u8>,
    /// Quand la clé manque.
    manque: Vec<u8>,
}

fn mots(m: &[u32]) -> Vec<u8> {
    m.iter().flat_map(|m| m.to_le_bytes()).collect()
}

fn parcours_arm() -> [Parcours; 4] {
    [
        // Clé `[x1]`, table `x0` : gardées dans la pile, à deux places que la suite écrit de toute
        // façon (la clé elle-même, et le résultat de l'insertion). Nœud en `x19`.
        Parcours {
            site: Site::A1,
            debut: 0x1_00bd_b654,
            fin: 0x1_00bd_b694,
            trouve: 0x1_00bd_b6c4,
            absent: 0x1_00bd_b694,
            avant: mots(&[0xf900_17e0, 0xf940_0021, 0xf900_03e1]), // str x0, [sp, #0x28] ; ldr x1, [x1] ; str x1, [sp]
            apres: mots(&[0xaa00_03f3]),                           // mov x19, x0
            manque: mots(&[0xf940_17e0, 0xf940_03e8]),             // ldr x0, [sp, #0x28] ; ldr x8, [sp]
        },
        // Clé `x25`, table `x0` (et `x20`). Nœud en `x21`, adresse du seau en `x8`, nombre de seaux en
        // `w1` ; l'indice du seau reste en `w24`. Tient juste : absente, la suite est l'instruction
        // d'après.
        Parcours {
            site: Site::A2,
            debut: 0x1_00bd_e64c,
            fin: 0x1_00bd_e670,
            trouve: 0x1_00bd_e7e0,
            absent: 0x1_00bd_e670,
            avant: mots(&[0xaa19_03e1]),                           // mov x1, x25
            apres: mots(&[0xaa00_03f5, 0xaa01_03e8, 0xb940_1281]), // mov x21, x0 ; mov x8, x1 ; ldr w1, [x20, #0x10]
            manque: Vec::new(),
        },
        // Clé `[x27]`, archives inscrites chez le gestionnaire `x21`. Nœud en `x26`.
        Parcours {
            site: Site::C,
            debut: 0x1_00bd_bd40,
            fin: 0x1_00bd_bd80,
            trouve: 0x1_00bd_bd80,
            absent: 0x1_00bd_bf70,
            avant: mots(&[0xf940_0361, 0x9100_42a0]), // ldr x1, [x27] ; add x0, x21, #0x10
            apres: mots(&[0xaa00_03fa]),              // mov x26, x0
            manque: Vec::new(),
        },
        // Clé `[x26]`, contrôle du client `x20`. Le nœud ne sert pas.
        Parcours {
            site: Site::D,
            debut: 0x1_00bd_c76c,
            fin: 0x1_00bd_c7ac,
            trouve: 0x1_00bd_cc64,
            absent: 0x1_00bd_c7ac,
            avant: mots(&[0xf940_0341, 0x9101_0280]), // ldr x1, [x26] ; add x0, x20, #0x40
            apres: Vec::new(),
            manque: Vec::new(),
        },
    ]
}

/// `test rax, rax`.
const TEST: [u8; 3] = [0x48, 0x85, 0xc0];

fn parcours_x86() -> [Parcours; 4] {
    let avec_test = |b: &[u8]| [b, &TEST].concat();
    [
        // Clé `[rsi]`, table `rdi` : gardées dans la pile, comme en arm64. Nœud en `rbx`.
        Parcours {
            site: Site::A1,
            debut: 0x1_00c8_7da9,
            fin: 0x1_00c8_7dde,
            trouve: 0x1_00c8_7e1c,
            absent: 0x1_00c8_7dde,
            avant: vec![0x48, 0x89, 0x7d, 0xb8, 0x48, 0x8b, 0x36, 0x48, 0x89, 0x75, 0xd0], // mov [rbp-48h], rdi ; mov rsi, [rsi] ; mov [rbp-30h], rsi
            apres: avec_test(&[0x48, 0x89, 0xc3]),                                         // mov rbx, rax
            manque: vec![0x48, 0x8b, 0x4d, 0xd0, 0x4c, 0x8b, 0x45, 0xb8],                  // mov rcx, [rbp-30h] ; mov r8, [rbp-48h]
        },
        // Clé `rbx`, table `r14`, résultat `rdi` gardé en `[rbp-38h]`, sa place dans la suite. Nœud en
        // `r15`, nombre de seaux en `esi` ; adresse du seau en `rax` (trouvée) ou son indice en `rdx`.
        Parcours {
            site: Site::A2,
            debut: 0x1_00cd_f6ba,
            fin: 0x1_00cd_f6f2,
            trouve: 0x1_00cd_f921,
            absent: 0x1_00cd_f6f2,
            avant: vec![0x48, 0x89, 0x7d, 0xc8, 0x4c, 0x89, 0xf7, 0x48, 0x89, 0xde], // mov [rbp-38h], rdi ; mov rdi, r14 ; mov rsi, rbx
            // mov r15, rax ; mov rdi, [rbp-38h] ; mov esi, [r14+10h] ; test rax, rax ; mov rax, rdx
            apres: [&[0x49, 0x89, 0xc7, 0x48, 0x8b, 0x7d, 0xc8, 0x41, 0x8b, 0x76, 0x10][..], &TEST, &[0x48, 0x89, 0xd0]].concat(),
            manque: Vec::new(),
        },
        // Clé `[r13]`, gestionnaire en `[rbp-430h]`. Nœud en `rbx`.
        Parcours {
            site: Site::C,
            debut: 0x1_00c8_83f0,
            fin: 0x1_00c8_8432,
            trouve: 0x1_00c8_85ea,
            absent: 0x1_00c8_8432,
            avant: vec![0x48, 0x8b, 0xbd, 0xd0, 0xfb, 0xff, 0xff, 0x48, 0x83, 0xc7, 0x10, 0x49, 0x8b, 0x75, 0x00], // mov rdi, [rbp-430h] ; add rdi, 10h ; mov rsi, [r13]
            apres: avec_test(&[0x48, 0x89, 0xc3]), // mov rbx, rax
            manque: Vec::new(),
        },
        // Clé `[r15]`, contrôle du client en `[rbp-3a0h]`. Le nœud ne sert pas.
        Parcours {
            site: Site::D,
            debut: 0x1_00c8_8f38,
            fin: 0x1_00c8_8f72,
            trouve: 0x1_00c8_958d,
            absent: 0x1_00c8_8f72,
            avant: vec![0x48, 0x8b, 0xbd, 0x60, 0xfc, 0xff, 0xff, 0x48, 0x83, 0xc7, 0x40, 0x49, 0x8b, 0x37], // mov rdi, [rbp-3a0h] ; add rdi, 40h ; mov rsi, [r15]
            apres: avec_test(&[]),
            manque: Vec::new(),
        },
    ]
}

/// Code arm64 posé sur un parcours : arguments, adresse absolue de `requete` en `x16`, `blr x16`,
/// `cbnz x0` vers la suite trouvée, `b` vers l'autre ; le reste, `brk`.
fn code_arm(p: &Parcours, requete: usize) -> Option<Vec<u8>> {
    if requete >> 48 != 0 {
        return None;
    }
    let part = |k: usize| ((requete >> (16 * k)) as u32 & 0xffff) << 5 | 16;
    let mut c = p.avant.clone();
    // movz x16 ; movk x16, lsl #16 ; movk x16, lsl #32 ; blr x16
    c.extend(mots(&[0xd280_0000 | part(0), 0xf2a0_0000 | part(1), 0xf2c0_0000 | part(2), 0xd63f_0200]));
    c.extend_from_slice(&p.apres);
    let ecart = p.trouve as i64 - (p.debut + c.len()) as i64;
    if ecart % 4 != 0 || !(-(1i64 << 20)..1i64 << 20).contains(&ecart) {
        return None;
    }
    c.extend(mots(&[0xb500_0000 | ((ecart >> 2) as u32 & 0x7_ffff) << 5]));
    c.extend_from_slice(&p.manque);
    if p.debut + c.len() != p.absent {
        c.extend_from_slice(&patch::branche(p.debut + c.len(), p.absent)?);
    }
    let taille = p.fin - p.debut;
    if c.len() > taille {
        return None;
    }
    while c.len() < taille {
        c.extend(mots(&[0xd420_0000]));
    }
    Some(c)
}

/// Code x86_64 posé sur un parcours : arguments, `mov rax, requete ; call rax`, `jne` vers la suite
/// trouvée, `jmp` vers l'autre ; le reste, `int3`.
fn code_x86(p: &Parcours, requete: usize) -> Option<Vec<u8>> {
    let mut c = p.avant.clone();
    c.extend_from_slice(&[0x48, 0xb8]);
    c.extend_from_slice(&(requete as u64).to_le_bytes());
    c.extend_from_slice(&[0xff, 0xd0]);
    c.extend_from_slice(&p.apres);
    // `jne` : `0f`, puis `85 rel32`, compté depuis la même fin d'instruction.
    c.push(0x0f);
    c.extend_from_slice(&patch::rel32_x86(0x85, p.debut + c.len(), p.trouve)?);
    c.extend_from_slice(&p.manque);
    c.extend_from_slice(&patch::rel32_x86(0xe9, p.debut + c.len(), p.absent)?);
    let taille = p.fin - p.debut;
    if c.len() > taille {
        return None;
    }
    c.resize(taille, 0xcc);
    Some(c)
}

// ---- les requêtes

/// Le nœud de la clé, ou 0. Puis, trouvée, l'adresse de son seau ; absente, l'indice du seau.
#[repr(C)]
struct Reponse {
    noeud: usize,
    seau: usize,
}

unsafe fn repondre(site: Site, table: usize, cle: u64) -> Reponse {
    let inscriptions = if site == Site::C { super::cache_synchro::inscriptions() } else { Some(0) };
    let noeud = chercher(site, table, cle, inscriptions);
    let e = etat(table, 0);
    let indice = (cle as u32).checked_rem(e.nb).unwrap_or(0) as usize;
    Reponse { noeud, seau: if noeud == 0 { indice } else { e.seaux + 8 * indice } }
}

unsafe extern "C" fn requete_a1(table: usize, cle: u64) -> Reponse {
    repondre(Site::A1, table, cle)
}

unsafe extern "C" fn requete_a2(table: usize, cle: u64) -> Reponse {
    repondre(Site::A2, table, cle)
}

unsafe extern "C" fn requete_c(table: usize, cle: u64) -> Reponse {
    repondre(Site::C, table, cle)
}

unsafe extern "C" fn requete_d(table: usize, cle: u64) -> Reponse {
    repondre(Site::D, table, cle)
}

/// La fonction appelée à la place du parcours `site`.
fn requete(site: Site) -> usize {
    match site {
        Site::A1 => requete_a1 as *const () as usize,
        Site::A2 | Site::B => requete_a2 as *const () as usize,
        Site::C => requete_c as *const () as usize,
        Site::D => requete_d as *const () as usize,
    }
}

// ---- les portées

static POSE: AtomicBool = AtomicBool::new(false);
static T_CONSTRUCTION: AtomicUsize = AtomicUsize::new(0);
static T_LECTURE: AtomicUsize = AtomicUsize::new(0);
static T_FILE: AtomicUsize = AtomicUsize::new(0);

/// Appelle la fonction d'origine, à deux arguments, dans une portée.
unsafe fn dans(portee: Portee, trampoline: &AtomicUsize, a: usize, b: usize) -> usize {
    let _g = Garde::ouvrir(portee);
    let f: unsafe extern "C-unwind" fn(usize, usize) -> usize = std::mem::transmute(trampoline.load(Ordering::Acquire));
    f(a, b)
}

unsafe extern "C-unwind" fn portee_construction(a: usize, b: usize) -> usize {
    dans(Portee::Construction, &T_CONSTRUCTION, a, b)
}

unsafe extern "C-unwind" fn portee_lecture(a: usize, b: usize) -> usize {
    dans(Portee::Lecture, &T_LECTURE, a, b)
}

unsafe extern "C-unwind" fn portee_file(a: usize, b: usize) -> usize {
    dans(Portee::File, &T_FILE, a, b)
}

/// La portée du traitement par l'hôte, tenue par `sur_controle` (macos_sync_notes.rs) pendant
/// l'appel du gestionnaire d'origine. `None` si l'index n'est pas posé.
pub fn portee_gestionnaire() -> Option<impl Sized> {
    POSE.load(Ordering::Relaxed).then(|| Garde::ouvrir(Portee::Gestionnaire))
}

// ---- installation

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Le code d'origine : à vérifier avant que `cache_synchro` et `sync_notes` n'écrivent dans le
/// gestionnaire de l'hôte (macos.rs l'appelle avant de poser l'un ou l'autre).
pub unsafe fn verifier(slide: isize) -> Result<(), String> {
    let e = &EXE;
    for g in e.portees.iter().map(|(g, _)| g).chain(&e.hotes) {
        if fnv(std::slice::from_raw_parts((g.adresse as isize + slide) as *const u8, g.taille)) != g.empreinte {
            return Err(format!("unknown exe (function at {:#x}), not installed", g.adresse));
        }
    }
    Ok(())
}

/// Après macos_cache_synchro.rs (ses compteurs d'inscriptions) et macos_sync_notes.rs (l'entrée du
/// gestionnaire de l'hôte). `verifie` : ce que `verifier` a rendu sur le code d'origine.
pub unsafe fn installer(slide: isize, verifie: Result<(), String>) -> Result<(), String> {
    let cfg = lire_reglages().unwrap_or_default();
    if actif_off(&cfg) {
        log("sync table index: not installed (actif=off)");
        return Ok(());
    }
    let m = mode(&cfg);
    if m == Mode::Off {
        log("sync table index: turned off (index_synchro=off)");
        return Ok(());
    }
    verifie?;
    if !super::sync_notes::installed() {
        return Err("no hook on the host's check handler, not installed".into());
    }
    let image = |a: usize| (a as isize + slide) as usize;
    let e = &EXE;
    // Tous les codes d'abord : rien n'est écrit si l'un d'eux ne tient pas.
    let parcours = if EST_X86 { parcours_x86() } else { parcours_arm() };
    let mut codes = Vec::new();
    for p in &parcours {
        let code = if EST_X86 { code_x86(p, requete(p.site)) } else { code_arm(p, requete(p.site)) };
        codes.push((image(p.debut), code.ok_or_else(|| format!("site {:?} out of range, not installed", p.site))?));
    }
    poser_mode(m);
    // Ce qui est écrit, avec l'original : remis en place au premier échec.
    let mut ecrits: Vec<(usize, Vec<u8>)> = Vec::new();
    let garder = |ecrits: &mut Vec<(usize, Vec<u8>)>, at: usize, n: usize| ecrits.push((at, std::slice::from_raw_parts(at as *const u8, n).to_vec()));
    let crochets: [(usize, &AtomicUsize); 3] = [
        (portee_construction as *const () as usize, &T_CONSTRUCTION),
        (portee_lecture as *const () as usize, &T_LECTURE),
        (portee_file as *const () as usize, &T_FILE),
    ];
    let mut r = Ok("");
    // Les portées d'abord : un site posé sans elles ferait le parcours du jeu, rien de plus.
    for ((g, prologue), (crochet, trampoline)) in e.portees.iter().zip(crochets) {
        if r.is_ok() {
            garder(&mut ecrits, image(g.adresse), *prologue);
            r = patch::hook_with_trampoline_publie(image(g.adresse), *prologue, crochet, trampoline);
        }
    }
    for (at, code) in &codes {
        if r.is_ok() {
            garder(&mut ecrits, *at, code.len());
            r = patch::write_code(*at, code);
        }
    }
    let methode = match r {
        Ok(m) => m,
        Err(raison) => {
            for (at, original) in ecrits.iter().rev() {
                if let Err(e) = patch::write_code(*at, original) {
                    log(&format!("sync table index: {at:#x} not restored ({e})"));
                }
            }
            return Err(format!("{raison}, not installed"));
        }
    };
    POSE.store(true, Ordering::Relaxed);
    log(&format!(
        "sync table index: installed, mode {m:?} (macOS {}, lookup-insert {:#x}, insert {:#x}, host lookups {:#x} {:#x}; scopes {:#x} {:#x} {:#x} {:#x}; {methode}){}",
        std::env::consts::ARCH,
        e.hotes[0].adresse,
        e.hotes[1].adresse,
        parcours[2].debut,
        parcours[3].debut,
        e.portees[0].0.adresse,
        e.portees[1].0.adresse,
        e.hotes[2].adresse,
        e.portees[2].0.adresse,
        if super::cache_synchro::inscriptions().is_some() { "" } else { ", host registry walk kept (no cache_synchro counters)" }
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPU_ARM: u32 = 0x0100_000c;
    const CPU_X86: u32 = 0x0100_0007;

    /// `n` octets de l'exe à l'adresse `a`, dans la tranche `cpu`.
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

    /// Le code posé sur chaque parcours, au bit près, pour une fonction de Rust en 0x123456789abc :
    /// arguments, appel, suite trouvée, suite absente, puis des instructions qui arrêtent.
    #[test]
    fn code_pose() {
        const CODE: [(usize, &str); 8] = [
            (0x1_00bd_b654, "e01700f9210040f9e10300f9905793d210cfaaf29046c2f200023fd6f30300aa800200b5e01740f9e80340f905000014000020d4000020d4000020d4000020d4"),
            (0x1_00bd_e64c, "e10319aa905793d210cfaaf29046c2f200023fd6f50300aae80301aa811240b9a00b00b5"),
            (0x1_00bd_bd40, "610340f9a0420091905793d210cfaaf29046c2f200023fd6fa0300aa200100b584000014000020d4000020d4000020d4000020d4000020d4000020d4000020d4"),
            (0x1_00bd_c76c, "410340f980020191905793d210cfaaf29046c2f200023fd6002700b509000014000020d4000020d4000020d4000020d4000020d4000020d4000020d4000020d4"),
            (0x1_00c8_7da9, "48897db8488b36488975d048b8bc9a785634120000ffd04889c34885c00f8550000000488b4dd04c8b45b8e905000000cccccccccc"),
            (0x1_00cd_f6ba, "48897dc84c89f74889de48b8bc9a785634120000ffd04989c7488b7dc8418b76104885c04889d00f853a020000e906000000cccccccccccc"),
            (0x1_00c8_83f0, "488bbdd0fbffff4883c710498b750048b8bc9a785634120000ffd04889c34885c00f85d3010000e916000000cccccccccccccccccccccccccccccccccccccccccccc"),
            (0x1_00c8_8f38, "488bbd60fcffff4883c740498b3748b8bc9a785634120000ffd04885c00f8532060000e912000000cccccccccccccccccccccccccccccccccccc"),
        ];
        let requete = 0x1234_5678_9abc;
        let arm = parcours_arm().map(|p| (p.debut, p.fin, code_arm(&p, requete).unwrap()));
        let x86 = parcours_x86().map(|p| (p.debut, p.fin, code_x86(&p, requete).unwrap()));
        for ((debut, fin, code), (site, attendu)) in arm.into_iter().chain(x86).zip(CODE) {
            assert_eq!((debut, code.len()), (site, fin - debut));
            assert_eq!(code.iter().map(|b| format!("{b:02x}")).collect::<String>(), attendu, "{site:#x}");
        }
    }

    #[test]
    fn exe_des_deux_architectures() {
        let Some(b) = super::super::cibles::binaire("Civ6_Exe_Child") else { return };
        for (cpu, e, parcours) in [(CPU_ARM, &ARM, parcours_arm()), (CPU_X86, &X86, parcours_x86())] {
            for g in e.portees.iter().map(|(g, _)| g).chain(&e.hotes) {
                assert_eq!(fnv(&octets(&b, cpu, g.adresse, g.taille)), g.empreinte, "{cpu:#x} {:#x}", g.adresse);
            }
            // Chaque parcours et ses deux suites dans la fonction qui le contient.
            for (p, hote) in parcours.iter().zip([0, 1, 2, 2]) {
                let g = &e.hotes[hote];
                let dans = |a: usize| (g.adresse..g.adresse + g.taille).contains(&a);
                assert!(dans(p.debut) && dans(p.fin) && dans(p.trouve) && dans(p.absent), "{cpu:#x} {:?}", p.site);
            }
        }
        let mot = |a: usize| u32::from_le_bytes(octets(&b, CPU_ARM, a, 4).try_into().unwrap());
        // Première instruction de chaque parcours, puis le lien suivi : `ldr x8, [x1]`,
        // `ldr x8, [x0, #8]`, `ldr x8, [x27]`, `ldr x8, [x26]` ; `[x19, #0x28]`, `[x21, #0x28]`,
        // `[x26, #0x10]`, `[x11, #0x28]`.
        assert_eq!(parcours_arm().map(|p| mot(p.debut)), [0xf940_0028, 0xf940_0408, 0xf940_0368, 0xf940_0348]);
        assert_eq!([0x1_00bd_b67c, 0x1_00bd_e668, 0x1_00bd_bd68, 0x1_00bd_c794].map(mot), [0xf940_1673, 0xf940_16b5, 0xf940_0b5a, 0xf940_156b]);
        let x = |a: usize, n: usize| octets(&b, CPU_X86, a, n);
        assert_eq!(x(0x1_00c8_7dd5, 4), [0x48, 0x8b, 0x5b, 0x28], "mov rbx, [rbx+28h]");
        assert_eq!(x(0x1_00cd_f6e9, 4), [0x4d, 0x8b, 0x7f, 0x28], "mov r15, [r15+28h]");
        assert_eq!(x(0x1_00c8_8429, 4), [0x48, 0x8b, 0x5b, 0x10], "mov rbx, [rbx+10h]");
        assert_eq!(x(0x1_00c8_8f69, 4), [0x48, 0x8b, 0x52, 0x28], "mov rdx, [rdx+28h]");
        // Suites x86_64 d'une clé trouvée, après la comparaison à la fin de la table : `cmp rbx,
        // [rax+rsi*8] ; je` vers l'absente ; `cmp rdx, [rax+rsi*8] ; jne 0x100c8958d`.
        assert_eq!(x(0x1_00c8_85e0, 6), [0x48, 0x3b, 0x1c, 0xf0, 0x0f, 0x84]);
        assert_eq!(x(0x1_00c8_91c0, 10), [0x48, 0x3b, 0x14, 0xf0, 0x0f, 0x85, 0xc3, 0x03, 0, 0]);
        let paires: Vec<(&str, usize, usize)> = ["construction", "lecture", "retrait de la file"]
            .into_iter()
            .zip(ARM.portees.iter().zip(&X86.portees))
            .map(|(n, (a, x))| (n, a.0.adresse, x.0.adresse))
            .chain(["recherche-insertion", "insertion", "traitement"].into_iter().zip(ARM.hotes.iter().zip(&X86.hotes)).map(|(n, (a, x))| (n, a.adresse, x.adresse)))
            .collect();
        super::super::cibles::verifier("Civ6_Exe_Child", &paires);
    }
}
