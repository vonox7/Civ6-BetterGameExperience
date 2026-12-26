//! Progression négative après la conversion d'une unité en son amélioration (rapport BGE-FB6F10).
//! Correctif POL : il change la simulation (production des villes), il n'est appliqué que si tous
//! les joueurs ont le proxy (voir `pol`). Analyse : modificateurs_production/README.md, section
//! « Progression négative après une amélioration d'unité ».
//!
//! La file de production d'une ville garde la progression de chaque type d'unité en 24.8 dans le
//! tableau `file+0x230` (un i32 par index d'unité). Au tour de production, `1800f5080` appelle
//! `180105850(file, élément de tête, sortie)` pour une unité en tête de file (`élément+0x30 == 0`,
//! index en `élément+0x10`). Si cette unité ne peut plus être formée telle quelle (`1800f86d0`),
//! le jeu prend son amélioration (`18037dbe0`), remplace l'élément de tête (`1800f4d70`), puis :
//!
//! ```text
//! 180105d26  mov [rax+r13*4], ebx   ; progression[nouvelle] = progression[ancienne] + ajout
//! 180105d31  sub [rax+rcx*4], ebx   ; progression[ancienne] -= ce total, soit -ajout
//! ```
//!
//! L'ancienne unité garde donc une progression égale à moins la production du tour ; elle
//! réapparaît quand le joueur la remet en file (Hetairoi à -183,7 dans BGE-FB6F10). Tant qu'elle
//! reste sous 1, chaque tour de production reprélève aussi ses ressources stratégiques.
//!
//! Le détour, à l'entrée de `180105850`, sous POL :
//! - avant l'appel, une progression négative de l'unité de tête est remise à 0 : c'est la
//!   réparation des parties déjà touchées, sans effet ailleurs (une progression n'est jamais
//!   négative autrement) ;
//! - après l'appel, il reconnaît la conversion à ce qu'elle seule laisse : la progression de
//!   l'ancienne unité a changé, ne vaut pas celle que la sortie annonce (`sortie[1]`, la
//!   progression de l'unité produite), et vaut l'ancienne moins celle-ci. Elle est remise à 0, ce
//!   que voulait la soustraction. Le chemin ordinaire (`180105ae8 add`, puis `sortie[1]` relu au
//!   même index) et les sorties sans production ne remplissent pas ces conditions.
//!
//! La progression de la nouvelle unité reste celle du jeu (celle de l'ancienne plus l'ajout, qui
//! remplace la sienne) : seul le défaut est corrigé, pas la règle. Le jeu écrit lui-même ce
//! tableau directement (`mov rax,[r14+0x230]`, sans éditeur FAutoArchive) : le détour fait pareil.
//!
//! Adresses identiques dans les trois GameCore pris en charge : 1.0.12.58 (2023-11-11 et
//! 2024-06-26, même `.text`) et 1.0.12.74 (fonction au même endroit, octets relus ci-dessous
//! identiques). Pas de réglage joueur : seuls les builds de diagnostic (feature `diag`) lisent
//! `progression_unites=on|off` (on par défaut).

use crate::exe::rd;
use crate::patch::{self, Site};
use crate::progression_unites_regle::{corrigee, lisible};
use crate::{log, pol};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Ajout de la production d'un tour à l'unité en tête de file.
const AJOUT: Site = Site {
    name: "unit production progress",
    address: 0x1_8010_5850,
    // mov [rsp+18],r8 ; push rbp ; push rsi ; push r14 ; push r15 ; lea rbp,[rsp-3f] (recopiés),
    // puis sub rsp,b8 ; cmp dword [rdx+30],0 ; mov rsi,r8 ; mov r15,rdx ; mov r14,rcx ; jnz (dans
    // la fonction) ; mov [rsp+a8],r12 ; mov r12d,[rdx+10] ; cmp r12d,-1 ; jnz : les offsets de
    // l'élément que lit le détour.
    expected: &[
        0x4c, 0x89, 0x44, 0x24, 0x18, 0x55, 0x56, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0x6c, 0x24, 0xc1,
        0x48, 0x81, 0xec, 0xb8, 0x00, 0x00, 0x00, 0x83, 0x7a, 0x30, 0x00, 0x49, 0x8b, 0xf0, 0x4c, 0x8b,
        0xfa, 0x4c, 0x8b, 0xf1, 0x0f, 0x85, 0x77, 0x06, 0x00, 0x00, 0x4c, 0x89, 0xa4, 0x24, 0xa8, 0x00,
        0x00, 0x00, 0x44, 0x8b, 0x62, 0x10, 0x41, 0x83, 0xfc, 0xff, 0x75, 0x2c,
    ],
    copy: (0, 16), // Instructions entières, sans adressage relatif.
    resume: 16,
};

/// Instructions de la fonction dont dépend la reconnaissance de la conversion.
const CONTEXTE: [(u64, &[u8]); 4] = [
    // Conversion : mov rax,[r14+230] ; mov rcx,[rbp-29] ; mov rdi,[rbp-39] ;
    // mov [rax+r13*4],ebx ; mov rax,[r14+230] ; sub [rax+rcx*4],ebx (le défaut).
    (0x1_8010_5d17, &[
        0x49, 0x8b, 0x86, 0x30, 0x02, 0x00, 0x00, 0x48, 0x8b, 0x4d, 0xd7, 0x48, 0x8b, 0x7d, 0xc7, 0x42,
        0x89, 0x1c, 0xa8, 0x49, 0x8b, 0x86, 0x30, 0x02, 0x00, 0x00, 0x29, 0x1c, 0x88,
    ]),
    // Conversion : mov ecx,[rax+r13*4] ; mov [rsi+4],ecx (sortie[1] = progression de la nouvelle).
    (0x1_8010_5e58, &[0x42, 0x8b, 0x0c, 0xa8, 0x89, 0x4e, 0x04]),
    // Chemin ordinaire : mov rax,[r14+230] ; add [rax+rdi*4],ecx.
    (0x1_8010_5ae1, &[0x49, 0x8b, 0x86, 0x30, 0x02, 0x00, 0x00, 0x01, 0x0c, 0xb8]),
    // Chemin ordinaire : mov ecx,[rax+rdi*4] ; mov [rsi+4],ecx (sortie[1] = même index).
    (0x1_8010_5b1b, &[0x8b, 0x0c, 0xb8, 0x89, 0x4e, 0x04]),
];

/// File de production : tableau des progressions d'unités (pointeur vers des i32 en 24.8), ville.
const F_PROGRESSIONS: usize = 0x230;
const F_VILLE: usize = 0x1e8;
/// Ville : propriétaire (i32).
const V_PROPRIETAIRE: usize = 0xd8;
/// Élément de file : genre (0 : unité) et index d'unité (-1 : aucun).
const E_GENRE: usize = 0x30;
const E_UNITE: usize = 0x10;

static ENABLED: AtomicBool = AtomicBool::new(true);
static BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMP: AtomicUsize = AtomicUsize::new(0);

type AjoutFn = unsafe extern "system-unwind" fn(usize, usize, *mut i32);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

unsafe fn proprietaire(file: usize) -> i32 {
    let ville: usize = rd(file + F_VILLE);
    if ville == 0 { -1 } else { rd(ville + V_PROPRIETAIRE) }
}

unsafe extern "system-unwind" fn hook(file: usize, element: usize, sortie: *mut i32) {
    let original: AjoutFn = std::mem::transmute(TRAMP.load(Ordering::Relaxed));
    if !(ENABLED.load(Ordering::Relaxed) && pol::actifs()) || file == 0 || element == 0 || sortie.is_null() {
        return original(file, element, sortie);
    }
    let index: i32 = rd(element + E_UNITE);
    let tableau: usize = rd(file + F_PROGRESSIONS);
    if rd::<i32>(element + E_GENRE) != 0 || index < 0 || tableau == 0 {
        return original(file, element, sortie);
    }
    // L'élément peut être remplacé par l'appel : son index est lu avant.
    let entree = (tableau + 4 * index as usize) as *mut i32;
    let mut avant = *entree;
    if avant < 0 {
        log(&format!(
            "unit progress: player {}, unit {index}: negative progress {:.1} reset to 0 before production",
            proprietaire(file),
            lisible(avant)
        ));
        *entree = 0;
        avant = 0;
    }
    original(file, element, sortie);
    let tableau: usize = rd(file + F_PROGRESSIONS);
    if tableau == 0 {
        return;
    }
    let entree = (tableau + 4 * index as usize) as *mut i32;
    let (apres, produite) = (*entree, *sortie.add(1));
    if let Some(v) = corrigee(avant, apres, produite) {
        *entree = v;
        log(&format!(
            "unit progress: player {}, unit {index} upgraded in the queue: {:.1} left on it cleared (upgrade at {:.1})",
            proprietaire(file),
            lisible(apres),
            lisible(produite)
        ));
    }
}

/// Sans ce détour, cette machine calculerait autrement que les autres sous POL : ses correctifs
/// POL sont coupés (`ST_POL`), comme pour `production_modifiers`.
fn indisponible() {
    crate::STATUS.fetch_and(!crate::ST_POL, Ordering::Relaxed);
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    if !ENABLED.load(Ordering::Relaxed) {
        log("unit progress: off (progression_unites=off), no hook");
        return;
    }
    if let Err(e) = patch::check(base, &[AJOUT]) {
        indisponible();
        log(&format!("unit progress: unexpected game version, no hook (POL fix unavailable): {e}"));
        return;
    }
    for (addr, bytes) in CONTEXTE {
        let have = std::slice::from_raw_parts((base + patch::rva(addr)) as *const u8, bytes.len());
        if patch::as_known(addr, have) != bytes {
            indisponible();
            log(&format!("unit progress: unexpected bytes at {addr:#x} ({have:02x?}), no hook (POL fix unavailable)"));
            return;
        }
    }
    // GameCore vient d'être chargé : aucun tour de production ne tourne avant que TRAMP soit publié.
    match patch::install(base, &AJOUT, hook as *const () as usize) {
        Ok(t) => {
            TRAMP.store(t, Ordering::Relaxed);
            BASE.store(base, Ordering::Relaxed);
        }
        Err(e) => {
            indisponible();
            log(&format!("unit progress: failed to hook: {e}"));
            return;
        }
    }
    // Pas de `ST_POL` posé ici : il annulerait la coupure d'un module précédent.
    log("unit progress: hook installed (no negative progress left on a unit upgraded in the queue) (POL)");
}

pub unsafe fn on_proxy_unload() {
    let base = BASE.swap(0, Ordering::Relaxed);
    if base != 0 {
        patch::restore(base, &AJOUT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Octets du site et du contexte relus dans les GameCore du dépôt (`binaires_jeu`) : 1.0.12.58
    /// (2023-11-11 et 2024-06-26), 1.0.12.74 et 1.0.12.54 (Epic), aux adresses traduites par
    /// `MOVED` et `MOVED_54`.
    #[test]
    fn octets_des_gamecore_connus() {
        use patch::Adresses;
        let dirs = [
            ("1.0.12.58", Adresses::Connues),
            ("1.0.12.58_gamecore_2024-06-26", Adresses::Connues),
            ("1.0.12.74", Adresses::V74),
            ("1.0.12.54", Adresses::V54),
        ];
        let mut seen = 0;
        for (dir, build) in dirs {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../binaires_jeu").join(dir).join(crate::noms::GAMECORE);
            let Ok(file) = std::fs::read(&path) else { continue };
            seen += 1;
            let img = crate::pe::Image::file(&file).unwrap();
            let rva = |a: u64| (patch::moved_in_build_for_tests(build, a) - patch::IMAGE_BASE) as u32;
            assert_eq!(img.at(rva(AJOUT.address), AJOUT.expected.len()), Some(AJOUT.expected), "{} : site", path.display());
            for (addr, bytes) in CONTEXTE {
                assert_eq!(img.at(rva(addr), bytes.len()), Some(bytes), "{} : {addr:#x}", path.display());
            }
        }
        if seen == 0 {
            eprintln!("aucun GameCore trouvé, test sauté");
        }
    }
}
