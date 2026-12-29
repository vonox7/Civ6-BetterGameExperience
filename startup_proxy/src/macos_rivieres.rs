//! Rivières absentes de la vue 3D sous macOS : le pendant de rivieres.rs (voir son en-tête et
//! analyses/rivieres_invisibles/README.md). Même réglage `rivieres=on|off` (on par défaut), mêmes
//! lignes de journal.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`). Le test
//! d'eau y est le dernier avant la création de l'embouchure : `(1 << classe) & masque`, puis un
//! saut vers l'arête suivante, qu'on retire. Les bornes de la grille et le test du sommet aval, qui
//! le précèdent, restent :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | fonction | `0x1006e03ec` (`0x3c64` octets) | `0x1007647f0` (`0x42d0`) |
//! | site | `0x1006e0990` : `cbz w13` → `nop` | `0x100764d0b` : `je` → `nop` de 6 octets |
//!
//! Empreinte de la fonction entière vérifiée avant d'écrire. Dessin seulement, sans effet sur les
//! autres.

use super::journal::log;
use super::options::lire;
use super::salon_texte::actif_off;
use super::{macho, patch};

struct Exe {
    fonction: usize,
    taille: usize,
    empreinte: u64,
    site: usize,
    original: &'static [u8],
    corrige: &'static [u8],
}

const ARM: Exe = Exe {
    fonction: 0x1_006e_03ec,
    taille: 0x3c64,
    empreinte: 0x335f_05b5_0793_5db8,
    site: 0x1_006e_0990,
    // cbz w13, 0x1006e05b4 → nop
    original: &[0x2d, 0xe1, 0xff, 0x34],
    corrige: &[0x1f, 0x20, 0x03, 0xd5],
};

const X86: Exe = Exe {
    fonction: 0x1_0076_47f0,
    taille: 0x42d0,
    empreinte: 0x3475_bdcc_5352_ea72,
    site: 0x1_0076_4d0b,
    // je 0x100764a70 → nop word [rax+rax]
    original: &[0x0f, 0x84, 0x5f, 0xfd, 0xff, 0xff],
    corrige: &[0x66, 0x0f, 0x1f, 0x44, 0x00, 0x00],
};

const EXE: Exe = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Le réglage `rivieres` (dernière occurrence ; `on` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("rivieres=")).last().map(str::trim) != Some("off")
}

pub unsafe fn installer(_mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        log("rivers: not installed (actif=off)");
        return Ok(());
    }
    if !enabled(&cfg) {
        log("rivers: drawn as the game does (rivieres=off)");
        return Ok(());
    }
    let image = |a: usize| (a as isize + slide) as usize;
    let e = &EXE;
    if fnv(std::slice::from_raw_parts(image(e.fonction) as *const u8, e.taille)) != e.empreinte {
        return Err("not installed (unknown exe)".into());
    }
    let methode = patch::write_code(image(e.site), e.corrige).map_err(|e| format!("not installed ({e})"))?;
    log(&format!("rivers: drawn even when they do not end in water (macOS {}, {methode})", std::env::consts::ARCH));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> Option<Vec<u8>> {
        super::super::cibles::binaire("Civ6_Exe_Child")
    }

    /// Le fichier de la tranche `cpu` et l'adresse d'exe → décalage dans la tranche.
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

    #[test]
    fn reglage() {
        assert!(enabled(""));
        assert!(!enabled("rivieres=off\n"));
        assert!(enabled("rivieres=off\nrivieres=on\n"));
    }

    #[test]
    fn exe_des_deux_architectures() {
        let Some(b) = exe() else { return };
        // Empreinte de la fonction une fois le site corrigé.
        for (cpu, e, apres) in [(0x0100_000c, &ARM, 0xeb58_38de_af48_d5e2u64), (0x0100_0007, &X86, 0xf14f_174e_2e47_c951)] {
            let mut code = octets(&b, cpu, e.fonction, e.taille);
            assert_eq!(fnv(&code), e.empreinte, "{cpu:#x}");
            assert!((e.fonction..e.fonction + e.taille).contains(&e.site));
            assert_eq!(e.original.len(), e.corrige.len());
            let site = e.site - e.fonction..e.site - e.fonction + e.original.len();
            assert_eq!(&code[site.clone()], e.original, "{cpu:#x}");
            code[site].copy_from_slice(e.corrige);
            assert_eq!(fnv(&code), apres, "{cpu:#x}");
        }
    }
}
