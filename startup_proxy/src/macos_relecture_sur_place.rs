//! Relecture sur place d'une archive qui existe déjà chez le client, sous macOS, client seulement : le
//! pendant de relecture_sur_place.rs (voir son en-tête : pourquoi des données de création arrivent pour un
//! objet présent, ce que la relecture d'origine casse). Même règle (relecture_sur_place_regle.rs), même
//! réglage (`relecture_fidele`), mêmes lignes de journal.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`) :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | gestionnaire de l'instantané du client | `0x100bd7c10` (`0x3560` octets) | `0x100c836f0` (`0x41b0`) |
//! | son appel à la relecture, archive déjà là | `0x100bd92d8` | `0x100c85278` |
//! | relecture `f(archive, flux)`, la seule appelée là | `0x1015fcc00` (`0xb8`) | `0x1016ecb60` (`0xa0`) |
//! | lecture de l'en-tête `f(clé de l'archive, flux)` | `0x1015fc0c0` (`0x22c`) | `0x1016ebde0` (`0x220`) |
//!
//! La relecture du jeu fait les mêmes pas que sous Windows : désinscrire, lire l'en-tête, lire chaque
//! variable, inscrire si la clé n'est pas `0xffffffff`. Son code ne change pas : seul l'appel du
//! gestionnaire est redirigé, par un relais proche. GameCore l'importe aussi (`FAutoArchive::load`) et
//! garde l'originale.
//!
//! Différences avec Windows :
//! - les fonctions sont reconnues à leur empreinte, l'appel à sa cible, vérifiés avant que ce module ou un
//!   autre n'écrive dans l'exe ([`verifier`], appelé par macos.rs) ;
//! - les DeltaDesyncCallbacks sont des pointeurs de méthode de l'ABI Itanium, appelés comme le fait le jeu
//!   après un delta.

use super::journal::log;
use super::options::lire;
use super::salon_texte::actif_off;
use super::sites::{cible_en, connue, f, image, rediriger, Fonction, EST_X86};
use std::sync::atomic::Ordering;

#[path = "relecture_sur_place_regle.rs"]
mod regle;
// `creation_sur_place` : la relecture d'un modificateur, sans callback.
pub use regle::relire_sans_rappel;
use regle::{enabled, relecture_hook, Fn2, HEADER};

struct Exe {
    /// Gestionnaire de l'instantané, relecture, lecture de l'en-tête.
    fonctions: [Fonction; 3],
    /// L'appel du gestionnaire à la relecture.
    appel: usize,
}

const ARM: Exe = Exe {
    fonctions: [
        f(0x1_00bd_7c10, 0x3560, 0x3a5c_22e2_a467_17d7),
        f(0x1_015f_cc00, 0xb8, 0xcd25_f8bf_b07c_68f8),
        f(0x1_015f_c0c0, 0x22c, 0xabd1_4763_d880_ca75),
    ],
    appel: 0x1_00bd_92d8,
};

const X86: Exe = Exe {
    fonctions: [
        f(0x1_00c8_36f0, 0x41b0, 0xfef6_ae29_6dd7_1228),
        f(0x1_016e_cb60, 0xa0, 0x34db_99aa_59a2_96c2),
        f(0x1_016e_bde0, 0x220, 0xd117_b1fa_91f5_92ba),
    ],
    appel: 0x1_00c8_5278,
};

const EXE: Exe = if EST_X86 { X86 } else { ARM };

/// Le code d'origine, avant toute écriture dans l'exe.
pub unsafe fn verifier(slide: isize) -> Result<(), String> {
    let e = &EXE;
    if let Some(g) = e.fonctions.iter().find(|g| !connue(g, slide)) {
        return Err(format!("unknown exe (function at {:#x})", g.adresse));
    }
    if cible_en(image(e.appel, slide)) != Some(image(e.fonctions[1].adresse, slide)) {
        return Err(format!("unexpected call at {:#x}", e.appel));
    }
    Ok(())
}

/// `verifie` : ce que [`verifier`] a rendu sur le code d'origine.
pub unsafe fn installer(slide: isize, verifie: Result<(), String>) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        log("in-place re-read: not installed (actif=off)");
        return Ok(());
    }
    if !enabled(&cfg) {
        log("in-place re-read: every variable read again (relecture_fidele=off)");
        return Ok(());
    }
    verifie.map_err(|e| format!("{e}, not installed"))?;
    let e = &EXE;
    // Gardée même si l'appel n'est pas redirigé, comme sous Windows : `relire_sans_rappel` s'en passe, et sans
    // elle `relecture_hook` appellerait l'adresse 0 si le jeu y arrivait quand même.
    HEADER.store(image(e.fonctions[2].adresse, slide), Ordering::Relaxed);
    let methode = rediriger(&[image(e.appel, slide)], relecture_hook as Fn2 as usize).map_err(|m| format!("{m}, not installed"))?;
    log(&format!(
        "in-place re-read: only variables that differ from the host's are read again (macOS {}, call {:#x} -> {:#x}, {methode})",
        std::env::consts::ARCH, e.appel, e.fonctions[1].adresse
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::sites::{cible, essais};
    use super::*;

    /// Les fonctions, l'appel et les champs lus ici, dans le code du jeu des deux architectures.
    #[test]
    fn exe_des_deux_architectures() {
        let Some(b) = essais::empreintes("Civ6_Exe_Child", [&ARM.fonctions, &X86.fonctions]) else { return };
        for (cpu, e) in essais::CPU.into_iter().zip([&ARM, &X86]) {
            let g = &e.fonctions[0];
            assert!((g.adresse..g.adresse + g.taille).contains(&e.appel));
            let x86 = cpu == essais::CPU[1];
            assert_eq!(cible(x86, e.appel, &essais::octets(&b, cpu, e.appel, 5)), Some(e.fonctions[1].adresse), "{cpu:#x}");
        }
    }
}
