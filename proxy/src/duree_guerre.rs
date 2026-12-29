//! Durée minimale d'une guerre avant de pouvoir faire la paix, choisie par l'hôte : option de partie
//! « Minimum War Duration (BGE) » (`BGD_DUREE_GUERRE`). Correctif POL : il change la simulation, il
//! n'est appliqué que si tous les joueurs ont le proxy (voir `pol`). Analyse :
//! analyses/duree_guerre/README.md.
//!
//! Le jeu lit `DIPLOMACY_WAR_MIN_TURNS` de la table GlobalParameters une fois par partie chargée, dans
//! un objet dont le pointeur est en `180b8aa70` (`+0x2a0`, i32). Une seule fonction relit ce champ :
//! `Diplomacy::CanMakePeaceWith` (`1802a0cd0`), qu'appellent l'interface, la validation d'un ordre de
//! paix et l'IA. Elle le met à l'échelle de la vitesse de partie puis le compare au tour de la
//! déclaration de guerre.
//!
//! Un détour sur cette fonction : si les correctifs POL sont actifs, la partie en réseau en direct et
//! l'option différente de 0, il écrit la valeur choisie dans le champ, puis appelle l'originale. L'état
//! est lu à l'appel : l'option n'est connue qu'à l'écran de chargement. L'ancienne valeur n'est pas
//! remise : l'objet est refait à chaque partie, et une remise laisserait un instant l'ancienne valeur à
//! l'autre fil (interface et simulation appellent toutes deux cette fonction).
//!
//! Pas de réglage joueur : seuls les builds de diagnostic (feature `diag`) lisent
//! `duree_guerre=on|off` (on par défaut).

use crate::exe::rd;
use crate::patch::{self, Site};
use crate::{duree_guerre_regle, log, pol};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// `Diplomacy::CanMakePeaceWith` (diplomatie du joueur, i32 autre joueur, bool ignorer la durée, raisons
/// du refus ou nul) -> bool dans `al`.
const PAIX: Site = Site {
    name: "CanMakePeaceWith",
    address: 0x1_802a_0cd0,
    // mov [rsp+0x18],rbp ; push rsi ; push rdi ; push r12 ; push r13 ; push r14 ; sub rsp,0xa0
    expected: &[
        0x48, 0x89, 0x6C, 0x24, 0x18, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x48, 0x81, 0xEC, 0xA0, 0x00, 0x00, 0x00,
    ],
    copy: (0, 20),
    resume: 20,
};
/// Pointeur vers les GlobalParameters de la partie, nul hors partie.
const PARAMETRES: u64 = 0x1_80b8_aa70;
/// Dans la fonction : `mov rax,[rip+…]`, le chargement de `PARAMETRES`.
const LECTURE_PARAMETRES: usize = 0x57;
/// Dans la fonction : `mov ebx,[rax+0x2a0]`, la seule lecture du champ.
const LECTURE_CHAMP: usize = 0xb8;
const LECTURE_CHAMP_OCTETS: [u8; 6] = [0x8B, 0x98, duree_guerre_regle::CHAMP as u8, (duree_guerre_regle::CHAMP >> 8) as u8, 0x00, 0x00];

static ENABLED: AtomicBool = AtomicBool::new(true);
static BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMP: AtomicUsize = AtomicUsize::new(0);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// Les booléens passent en registres entiers, tels quels : seul l'octet bas compte, le jeu ne garantit
/// pas le reste.
type PaixFn = unsafe extern "system-unwind" fn(usize, i32, usize, usize) -> usize;

unsafe extern "system-unwind" fn paix_hook(diplomatie: usize, joueur: i32, ignorer_duree: usize, raisons: usize) -> usize {
    appliquer();
    let orig: PaixFn = std::mem::transmute(TRAMP.load(Ordering::Relaxed));
    orig(diplomatie, joueur, ignorer_duree, raisons)
}

/// Met la valeur de l'option dans le champ du jeu, s'il y a lieu. Journalisé quand le champ change, donc
/// une fois par partie.
unsafe fn appliquer() {
    let option = pol::duree_guerre();
    if option == 0 {
        return;
    }
    let actif = pol::actifs() && pol::partie_reseau();
    let base = BASE.load(Ordering::Relaxed);
    let parametres: usize = if base == 0 { 0 } else { rd(base + patch::rva(PARAMETRES)) };
    if let Some((avant, apres)) = duree_guerre_regle::appliquer(parametres, actif, option) {
        log(&format!("war duration: minimum war duration {avant} -> {apres} (before game speed scaling) (POL, game option)"));
    }
}

// ------------------------------------------------------------------ pose

/// Sans ce détour, cette machine refuserait ou accepterait une paix autrement que les autres, l'option
/// choisie : ses correctifs POL sont coupés (`ST_POL`), comme pour `priorites`.
fn indisponible(pourquoi: &str) {
    crate::STATUS.fetch_and(!crate::ST_POL, Ordering::Relaxed);
    log(&format!("war duration: {pourquoi}, no hook (POL fixes unavailable)"));
}

/// Les deux lectures de la fonction visent bien le pointeur et le champ attendus. `code` : la fonction,
/// chargée en `rva` dans l'image ; `parametres` : l'adresse relative de `PARAMETRES`.
fn lectures_attendues(code: &[u8], rva: usize, parametres: usize) -> bool {
    let lecture = &code[LECTURE_PARAMETRES..LECTURE_PARAMETRES + 7];
    let d = i32::from_le_bytes(lecture[3..].try_into().unwrap());
    lecture[..3] == [0x48, 0x8B, 0x05]
        && (rva + LECTURE_PARAMETRES + 7).wrapping_add(d as isize as usize) == parametres
        && code[LECTURE_CHAMP..LECTURE_CHAMP + LECTURE_CHAMP_OCTETS.len()] == LECTURE_CHAMP_OCTETS
}

/// Appelé après `priorites`, donc après `vision_guerre`, le dernier module qui pose `ST_POL` : la
/// coupure faite ici tient.
pub unsafe fn on_gamecore_loaded(base: usize) {
    if !ENABLED.load(Ordering::Relaxed) {
        return indisponible("off (duree_guerre=off)");
    }
    if let Err(e) = patch::check(base, &[PAIX]) {
        return indisponible(&format!("unexpected game version: {e}"));
    }
    let rva = patch::rva(PAIX.address);
    let code = std::slice::from_raw_parts((base + rva) as *const u8, LECTURE_CHAMP + LECTURE_CHAMP_OCTETS.len());
    if !lectures_attendues(code, rva, patch::rva(PARAMETRES)) {
        return indisponible("game parameters not read where expected");
    }
    BASE.store(base, Ordering::Relaxed);
    match patch::install(base, &PAIX, paix_hook as *const () as usize) {
        Ok(t) => TRAMP.store(t, Ordering::Relaxed),
        Err(e) => {
            BASE.store(0, Ordering::Relaxed);
            return indisponible(&format!("failed to hook: {e}"));
        }
    }
    log("war duration: hook installed (minimum war duration chosen by the host) (POL, game option)");
}

pub unsafe fn on_proxy_unload() {
    let base = BASE.swap(0, Ordering::Relaxed);
    if base != 0 {
        patch::restore(base, &PAIX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prologue, pointeur et champ relus dans les GameCore du dépôt (`binaires_jeu`) : 1.0.12.58
    /// (2023-11-11 et 2024-06-26), 1.0.12.74 et 1.0.12.54 (Epic), aux adresses traduites par `MOVED` et
    /// `MOVED_54`.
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
            let Ok(file) = std::fs::read(&path) else {
                eprintln!("absent, test sauté : {}", path.display());
                continue;
            };
            seen += 1;
            let img = crate::pe::Image::file(&file).unwrap();
            let rva = |a: u64| (patch::moved_in_build_for_tests(build, a) - patch::IMAGE_BASE) as usize;
            let code = img.at(rva(PAIX.address) as u32, LECTURE_CHAMP + LECTURE_CHAMP_OCTETS.len()).unwrap();
            assert_eq!(code[..PAIX.expected.len()], *PAIX.expected, "{}", path.display());
            assert!(lectures_attendues(code, rva(PAIX.address), rva(PARAMETRES)), "{}", path.display());
            // La première instruction relative est après les octets recopiés dans le trampoline.
            assert_eq!(code[0x17..0x1a], [0x48, 0x8D, 0x2D], "lea rbp,[rip+…] : {}", path.display());
        }
        if seen == 0 {
            eprintln!("aucun GameCore trouvé, test sauté");
        }
    }

    #[test]
    fn prologue_recopie_en_entier() {
        assert_eq!(PAIX.copy, (0, PAIX.expected.len()));
        assert_eq!(PAIX.resume, PAIX.expected.len());
    }
}
