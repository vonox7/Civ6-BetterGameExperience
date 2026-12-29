//! Durée minimale d'une guerre choisie par l'hôte (option de partie « Minimum War Duration (BGE) »,
//! `BGD_DUREE_GUERRE`), sous macOS : le pendant de duree_guerre.rs (voir son en-tête et
//! analyses/duree_guerre/README.md). Correctif POL, sans réglage.
//!
//! Retrouvé dans GameCore_XP2 (Civ6 Aspyr 1.4.6), adresses relatives à l'image, arm64 puis x86_64 :
//! - `Diplomacy::CanMakePeaceWith` `0x920098`, `0x90cff0`, seule fonction qui lit
//!   `DIPLOMACY_WAR_MIN_TURNS` ; mêmes arguments que sous Windows ;
//! - pointeur vers les GlobalParameters de la partie : `[0x1390220]`, `[0x13dc0b8]` ; le champ est en
//!   `+0x2a0`, comme sous Windows.
//!
//! Comme sous Windows, rien n'est écrit hors d'une partie en réseau en direct : export
//! `BgdPartieReseau` du chargeur, lu par `absent_reactivation::partie_reseau`.

use super::journal::log;
use super::{absent_reactivation, duree_guerre_regle, patch, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Jeu {
    /// `CanMakePeaceWith`, détournée : adresse, taille et empreinte FNV-1a 64 de toute la fonction.
    adresse: usize,
    taille: usize,
    empreinte: u64,
    /// Octets recopiés dans le trampoline.
    prologue: usize,
    /// Pointeur vers les GlobalParameters.
    parametres: usize,
}

#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
const ARM64: Jeu = Jeu {
    adresse: 0x920098,
    taille: 0x2d8,
    empreinte: 0x2bb3_155e_266e_317a,
    // sub sp ; stp ; stp ; stp
    prologue: 16,
    parametres: 0x1390220,
};

#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
const X86_64: Jeu = Jeu {
    adresse: 0x90cff0,
    taille: 0x330,
    empreinte: 0x5c30_28ca_66fc_74d2,
    // push rbp ; mov rbp, rsp ; push r15 ; push r14 ; push r13 ; push r12 ; push rbx ; sub rsp, 0x98
    prologue: 20,
    parametres: 0x13dc0b8,
};

#[cfg(target_arch = "aarch64")]
const JEU: &Jeu = &ARM64;
#[cfg(target_arch = "x86_64")]
const JEU: &Jeu = &X86_64;

static BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMP: AtomicUsize = AtomicUsize::new(0);

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Les booléens passent en registres entiers, tels quels : seul l'octet bas compte.
type PaixFn = unsafe extern "C-unwind" fn(usize, i32, usize, usize) -> usize;

unsafe extern "C-unwind" fn paix_hook(diplomatie: usize, joueur: i32, ignorer_duree: usize, raisons: usize) -> usize {
    appliquer();
    let original: PaixFn = std::mem::transmute(TRAMP.load(Ordering::Relaxed));
    original(diplomatie, joueur, ignorer_duree, raisons)
}

/// Met la valeur de l'option dans le champ du jeu, s'il y a lieu. Journalisé quand le champ change, donc
/// une fois par partie.
unsafe fn appliquer() {
    let option = pol::duree_guerre();
    if option == 0 {
        return;
    }
    let actif = pol::actifs() && absent_reactivation::partie_reseau();
    let base = BASE.load(Ordering::Relaxed);
    let parametres = if base == 0 { 0 } else { std::ptr::read_volatile((base + JEU.parametres) as *const usize) };
    if let Some((avant, apres)) = duree_guerre_regle::appliquer(parametres, actif, option) {
        log(&format!("war duration: minimum war duration {avant} -> {apres} (before game speed scaling) (POL, game option)"));
    }
}

/// Une erreur prive cette machine de `ST_POL` (macos.rs) : sans ce détour, elle jugerait une paix
/// autrement que les autres, l'option choisie.
pub unsafe fn installer(base: usize) -> Result<String, String> {
    if fnv(std::slice::from_raw_parts((base + JEU.adresse) as *const u8, JEU.taille)) != JEU.empreinte {
        return Err(format!("version inattendue (CanMakePeaceWith en {:#x}), durée de guerre laissée au jeu", JEU.adresse));
    }
    BASE.store(base, Ordering::Relaxed);
    let methode = patch::hook_with_trampoline_publie(base + JEU.adresse, JEU.prologue, paix_hook as *const () as usize, &TRAMP)?;
    Ok(format!("détour posé en {:#x} (durée minimale choisie par l'hôte) ({methode})", JEU.adresse))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jeu() -> Option<Vec<u8>> {
        super::super::cibles::binaire("GameCore_XP2.dll")
    }

    #[test]
    fn fonction_du_jeu_arm64() {
        let Some(b) = jeu() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        let a = ARM64.adresse;
        assert_eq!(fnv(&t[a..a + ARM64.taille]), ARM64.empreinte);
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        // sub sp, sp, #0xc0 ; stp x24, x23 ; stp x22, x21 ; stp x20, x19 : rien de relatif.
        assert_eq!([mot(a), mot(a + 4), mot(a + 8), mot(a + 12)], [0xd103_03ff, 0xa908_5ff8, 0xa909_57f6, 0xa90a_4ff4]);
        assert_eq!(ARM64.prologue, 16);
        // Seule lecture du champ : `ldr w?, [x?, #0x2a0]`.
        let lectures: Vec<usize> = (a..a + ARM64.taille).step_by(4).filter(|&k| mot(k) & 0xffff_fc00 == 0xb942_a000).collect();
        assert_eq!(lectures, [0x920214]);
        // `adrp x24` puis `add x24, x24, #0x220` : le pointeur, lu par `ldr x8, [x24]` juste avant.
        let (page, bas) = (mot(0x9201b4), mot(0x9201b8));
        assert_eq!(page & 0x9f00_001f, 0x9000_0018, "adrp x24");
        let pages = ((page >> 5 & 0x7_ffff) << 2 | page >> 29 & 3) as usize;
        assert_eq!(bas & 0xffc0_03ff, 0x9100_0318, "add x24, x24, #imm");
        assert_eq!((0x9201b4 & !0xfff) + (pages << 12) + (bas >> 10 & 0xfff) as usize, ARM64.parametres);
        assert_eq!(mot(0x920210), 0xf940_0308, "ldr x8, [x24]");
    }

    #[test]
    fn fonction_du_jeu_x86_64() {
        let Some(b) = jeu() else { return };
        let t = super::super::spectateurs::tranche_x86_64(&b).expect("tranche x86_64");
        let a = X86_64.adresse;
        assert_eq!(fnv(&t[a..a + X86_64.taille]), X86_64.empreinte);
        let prologue = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0x98, 0, 0, 0];
        assert_eq!(t[a..a + X86_64.prologue], prologue);
        assert!(patch::jump(0).len() <= X86_64.prologue);
        let champ = (duree_guerre_regle::CHAMP as u32).to_le_bytes();
        let lectures: Vec<usize> = (a..a + X86_64.taille - 4).filter(|&k| t[k..k + 4] == champ).collect();
        assert_eq!(lectures.len(), 1, "une seule lecture du champ : {lectures:x?}");
        // `lea r13, [rip+…]` : le pointeur, puis `mov rcx, [r13] ; mov esi, [rcx+0x2a0]`.
        assert_eq!(t[0x90d0fb..0x90d0fe], [0x4c, 0x8d, 0x2d]);
        let d = i32::from_le_bytes(t[0x90d0fe..0x90d102].try_into().unwrap());
        assert_eq!((0x90d102usize).wrapping_add(d as isize as usize), X86_64.parametres);
        assert_eq!(t[0x90d172..0x90d17c], [0x49, 0x8b, 0x4d, 0x00, 0x8b, 0xb1, 0xa0, 0x02, 0, 0]);
    }
}
