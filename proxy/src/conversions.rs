//! Villes à convertir de l'IA religieuse plus calculées pour les joueurs humains (correctif POL).
//!
//! `AI::Religious` (une par joueur, `AI\Religious.cpp`) est l'archive de synchro la plus souvent
//! réparée : dans les rapports, 1 575 des 1 583 variables désynchronisées de cette archive sont
//! `m_conversionInfo` (`+0x1c8`), la liste des villes que l'IA veut convertir, avec leur note. Elle
//! est recalculée une fois par tour par `1804ec440`, une tâche d'analyse inscrite pour toute grande
//! civilisation, humains compris, et lancée par `Player::Processor::Update` (`18005e2d0` puis
//! `180401050`) quand ce n'est pas le tour du joueur : le moment dépend de chaque machine, et la
//! liste aussi. Seul `Homeland.cpp` la lit (`1804bf970` puis `1804edc40`), pour les unités
//! religieuses de l'IA. Pour un humain, elle ne sert à rien.
//!
//! **Le détour.** À l'entrée de `1804ec440(religieux, suite)`, sous POL et pour un joueur humain
//! (`1802f9820`, état de l'emplacement 3, « pris ») : l'octet `+0x2b8` (« déjà calculé ce tour »,
//! hors archive, remis à zéro par l'abonnement `1804efd40`) est mis à 1 le temps de l'appel. La
//! fonction prend alors son propre chemin de sortie : elle libère la suite (`std::function`), rend 0
//! (« rien à faire ») et ne touche pas à la liste, qui reste celle de la sauvegarde, la même partout.
//! L'octet reprend ensuite sa valeur. Un joueur joué par l'IA (emplacement « ordinateur ») garde le
//! calcul d'origine : le test est refait à chaque appel.
//!
//! Correctif POL (`pol::actifs`) : il change le contenu d'une archive de synchro, il faut que
//! chaque machine fasse de même. Sans réglage, comme les autres correctifs de bug. Porté sous macOS
//! (conversions_mac.rs). Un détour non posé ne retire pas `ST_POL` (pas d'effet sur la partie,
//! l'IA seule lit la liste) : la machine garde le calcul d'origine et l'hôte répare comme avant.
//!
//! **Sites** (GameCore du 2026-11-02, même code et mêmes adresses en 1.0.12.58 ; 1.0.12.74 par
//! `patch::MOVED`) :
//! - `1804ec440` (`1804eb680` en .74) : `mov [rsp+10h],rdx ; push rbp ; push rbx ; push r14 ;
//!   push r15 ; lea rbp,[rsp-8] ; sub rsp,108h`, sans adresse relative, puis le test de `+0x2b8` et
//!   la lecture du joueur en `+0x98` ;
//! - `1802f9820` (`1802f9830` en .74), « joueur humain » : `[joueur+0xd8]`, configuration du joueur,
//!   puis saut à `18016a6f0` (`18016a6e0` en .74), qui compare l'état de l'emplacement à 3. Six
//!   fonctions voisines ont le même corps et un autre saut : le saut est vérifié.

use crate::patch::Site;
use crate::{log, pol};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// La tâche qui calcule `m_conversionInfo`.
const CONVERSIONS: u64 = 0x1_804e_c440;
/// « Joueur humain » (`Player`) : son octet bas.
const HUMAIN: u64 = 0x1_802f_9820;
/// Où saute `HUMAIN`.
const ETAT_EMPLACEMENT: u64 = 0x1_8016_a6f0;

const PROLOGUE: [u8; 23] = [
    0x48, 0x89, 0x54, 0x24, 0x10, 0x55, 0x53, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0x6c, 0x24, 0xf8, 0x48, 0x81, 0xec, 0x08, 0x01,
    0x00, 0x00,
];
/// Le prologue, `cmp byte [rcx+2B8h],0 ; mov rbx,rdx ; mov r15,rcx ; jnz … ; mov rax,[rcx+98h] ;
/// mov rcx,[rax+670h] ; add rcx,188h ; call`.
const SIGNATURE_CONVERSIONS: &str = "48 89 54 24 10 55 53 41 56 41 57 48 8d 6c 24 f8 48 81 ec 08 01 00 00 \
     80 b9 b8 02 00 00 00 48 8b da 4c 8b f9 0f 85 ?? ?? ?? ?? 48 8b 81 98 00 00 00 48 8b 88 70 06 00 00 48 81 c1 88 01 00 00 e8";
/// `sub rsp,28h ; mov edx,[rcx+0D8h] ; mov rcx,[…] ; call … ; mov rcx,rax ; add rsp,28h ; jmp …`.
const SIGNATURE_HUMAIN: &str = "48 83 ec 28 8b 91 d8 00 00 00 48 8b 0d ?? ?? ?? ?? e8 ?? ?? ?? ?? 48 8b c8 48 83 c4 28 e9 ?? ?? ?? ??";
/// Décalage du `jmp` final dans `SIGNATURE_HUMAIN`.
const SAUT_HUMAIN: usize = 29;

/// Le joueur, dans l'objet religieux.
const JOUEUR: usize = 0x98;
/// « Déjà calculé ce tour », dans l'objet religieux.
const CALCULE: usize = 0x2b8;
/// Numéro du joueur, dans `Player`.
const NUMERO: usize = 0xd8;

static BASE: AtomicUsize = AtomicUsize::new(0);
static T_CONVERSIONS: AtomicUsize = AtomicUsize::new(0);
static F_HUMAIN: AtomicUsize = AtomicUsize::new(0);
/// Joueurs déjà notés au journal dans cette partie (un bit par joueur).
static NOTES: AtomicU64 = AtomicU64::new(0);

type Conversions = unsafe extern "system" fn(usize, usize) -> u32;
type Humain = unsafe extern "system" fn(usize) -> u32;

fn site() -> Site {
    Site { name: "villes à convertir", address: CONVERSIONS, expected: &PROLOGUE, copy: (0, PROLOGUE.len()), resume: PROLOGUE.len() }
}

unsafe extern "system" fn hook_conversions(religieux: usize, suite: usize) -> u32 {
    let original: Conversions = std::mem::transmute(T_CONVERSIONS.load(Ordering::Relaxed));
    let joueur = *((religieux + JOUEUR) as *const usize);
    if joueur == 0 || !pol::actifs() {
        return original(religieux, suite);
    }
    let humain: Humain = std::mem::transmute(F_HUMAIN.load(Ordering::Relaxed));
    if humain(joueur) & 0xff == 0 {
        return original(religieux, suite);
    }
    let calcule = (religieux + CALCULE) as *mut u8;
    let avant = *calcule;
    *calcule = 1;
    let r = original(religieux, suite);
    *calcule = avant;
    let numero = *((joueur + NUMERO) as *const i32);
    let bit = if (0..64).contains(&numero) { 1u64 << numero } else { 0 };
    if bit != 0 && NOTES.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        log(&format!("conversions : villes à convertir non calculées pour le joueur humain {numero} (POL)"));
    }
    r
}

/// Motif en octets, `None` pour `??`.
fn motif(signature: &str) -> Vec<Option<u8>> {
    signature.split_whitespace().map(|b| u8::from_str_radix(b, 16).ok()).collect()
}

fn correspond(motif: &[Option<u8>], octets: &[u8]) -> bool {
    motif.len() == octets.len() && motif.iter().zip(octets).all(|(m, b)| m.is_none_or(|m| m == *b))
}

/// La fonction `HUMAIN` est à `at` et saute à `cible` (adresses chargées). `octets` : ceux lus à `at`.
fn humain_ok(octets: &[u8], at: usize, cible: usize) -> bool {
    let m = motif(SIGNATURE_HUMAIN);
    if octets.len() < m.len() || !correspond(&m, &octets[..m.len()]) {
        return false;
    }
    let rel = i32::from_le_bytes(octets[SAUT_HUMAIN + 1..SAUT_HUMAIN + 5].try_into().unwrap());
    (at + SAUT_HUMAIN + 5).wrapping_add_signed(rel as isize) == cible
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    let conversions = base + crate::patch::rva(CONVERSIONS);
    let humain = base + crate::patch::rva(HUMAIN);
    let m = motif(SIGNATURE_CONVERSIONS);
    let lu = crate::patch::as_known(CONVERSIONS, std::slice::from_raw_parts(conversions as *const u8, m.len()));
    let octets_humain = std::slice::from_raw_parts(humain as *const u8, motif(SIGNATURE_HUMAIN).len());
    if !correspond(&m, &lu) || !humain_ok(octets_humain, humain, base + crate::patch::rva(ETAT_EMPLACEMENT)) {
        log("conversions : octets inattendus dans GameCore, rien n'est posé");
        return;
    }
    let s = site();
    if let Err(e) = crate::patch::check(base, std::slice::from_ref(&s)) {
        log(&format!("conversions : version inattendue, rien n'est posé : {e}"));
        return;
    }
    F_HUMAIN.store(humain, Ordering::Relaxed);
    BASE.store(base, Ordering::Relaxed);
    match crate::patch::install(base, &s, hook_conversions as *const () as usize) {
        Ok(t) => {
            T_CONVERSIONS.store(t, Ordering::Relaxed);
            log("conversions : villes à convertir de l'IA plus calculées pour les joueurs humains (POL)");
        }
        Err(e) => log(&format!("conversions : détour non posé : {e}")),
    }
}

/// Le proxy est déchargé, l'originale reste : ses octets sont remis.
pub unsafe fn on_proxy_unload() {
    let base = BASE.swap(0, Ordering::Relaxed);
    if base != 0 && T_CONVERSIONS.swap(0, Ordering::Relaxed) != 0 {
        crate::patch::restore(base, &site());
    }
}

/// Nouvelle partie.
pub fn reset() {
    NOTES.store(0, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_bien_formees() {
        let m = motif(SIGNATURE_CONVERSIONS);
        assert!(correspond(&m[..PROLOGUE.len()], &PROLOGUE), "le prologue ouvre la signature");
        assert!(PROLOGUE.len() >= 14, "place pour le saut");
        assert_eq!(motif(SIGNATURE_HUMAIN)[SAUT_HUMAIN], Some(0xe9), "le saut final");
    }

    /// Lit un GameCore : ses octets et la conversion décalage de fichier -> adresse.
    fn gamecore(path: &std::path::Path) -> Option<(Vec<u8>, Vec<(usize, usize, usize)>)> {
        let b = std::fs::read(path).ok()?;
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let pe = u32_at(0x3c);
        let n = u16::from_le_bytes(b[pe + 6..pe + 8].try_into().unwrap()) as usize;
        let opt = u16::from_le_bytes(b[pe + 20..pe + 22].try_into().unwrap()) as usize;
        let sections = (0..n).map(|i| pe + 24 + opt + i * 40).map(|s| (u32_at(s + 12), u32_at(s + 16), u32_at(s + 20))).collect();
        Some((b, sections))
    }

    fn adresse(sections: &[(usize, usize, usize)], offset: usize) -> Option<usize> {
        sections.iter().find_map(|&(va, size, raw)| (raw..raw + size).contains(&offset).then(|| crate::patch::IMAGE_BASE as usize + offset - raw + va))
    }

    fn offset(sections: &[(usize, usize, usize)], addr: usize) -> usize {
        let rva = addr - crate::patch::IMAGE_BASE as usize;
        sections.iter().find_map(|&(va, size, raw)| (va..va + size).contains(&rva).then(|| rva - va + raw)).unwrap()
    }

    /// Les GameCore de `binaires_jeu` (1.0.12.58 aux adresses du tableau, 1.0.12.74 par `MOVED`,
    /// 1.0.12.54 par `MOVED_54`) ; une version absente est sautée.
    #[test]
    fn sites_dans_les_gamecore() {
        let racine = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("binaires_jeu");
        use crate::patch::Adresses;
        for (version, build) in [("1.0.12.58", Adresses::Connues), ("1.0.12.74", Adresses::V74), ("1.0.12.54", Adresses::V54)] {
            let Some((b, sections)) = gamecore(&racine.join(version).join("GameCore_XP2_FinalRelease.dll")) else { continue };
            let ou = |a: u64| crate::patch::moved_in_build_for_tests(build, a) as usize;
            let m = motif(SIGNATURE_CONVERSIONS);
            let trouve: Vec<usize> =
                (0..b.len() - m.len()).filter(|&o| correspond(&m, &b[o..o + m.len()])).filter_map(|o| adresse(&sections, o)).collect();
            assert_eq!(trouve, vec![ou(CONVERSIONS)], "{version} : la tâche des conversions, une seule fois");
            let h = offset(&sections, ou(HUMAIN));
            assert!(humain_ok(&b[h..h + 40], ou(HUMAIN), ou(ETAT_EMPLACEMENT)), "{version} : « joueur humain » et son saut");
            eprintln!("{version} : conversions {:#x}, humain {:#x}", ou(CONVERSIONS), ou(HUMAIN));
        }
    }
}
