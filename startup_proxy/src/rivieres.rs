//! Rivières absentes de la vue 3D (`rivieres=on`, par défaut ; DX12 et DX11).
//!
//! Au chargement, `Synthesis::Map::RiverFeaturelinePass` trace chaque réseau en remontant depuis ses
//! embouchures. Il cherche une embouchure au bout de chaque arête, et n'en crée une que si aucune
//! arête ne repart de son sommet aval et si l'hexagone en face est de l'eau (classe 3 ou 4 du
//! terrain, masque 0x18). Un réseau sans embouchure n'est jamais dessiné, alors qu'il existe dans la
//! partie : rivière qui finit dans les terres, ou arête parasite d'un script de carte qui repart de
//! la vraie embouchure (rapports BGE-0D5C24 et BGE-F88DE3, analyses/rivieres_invisibles/README.md).
//!
//! On retire le seul test d'eau : le `je` qui saute la création de l'embouchure devient deux `nop`.
//! Le test du sommet aval reste, sans quoi des arêtes seraient tracées deux fois. C'est du dessin
//! seulement : la grille lue est celle de la vue, la partie ne change pas.

use crate::{log, motifs, win};
use std::ffi::c_void;

/// `cmp byte [rsp+?],0 ; jne ; cmp byte [rsp+?],0 ; jne` (une arête repart du sommet aval) ;
/// `test r9b,r9b` (eau en face) ; `lea r8 ; mov r9d,1 ; lea rbx`, qui gardent les drapeaux ;
/// `je +0x50`, le site, en +37.
const SITE: &str = "80 7C 24 ?? 00 75 ?? 80 7C 24 ?? 00 75 ?? 45 84 C9 4C 8D 05 ?? ?? ?? ?? 41 B9 01 00 00 00 48 8D 1D ?? ?? ?? ?? 74 50";
const SAUT: usize = 37;
const NOPS: [u8; 2] = [0x90, 0x90];

/// Le réglage `rivieres` (dernière occurrence ; `on` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("rivieres=")).last().map(str::trim) != Some("off")
}

/// Adresse du `je` à neutraliser, si le motif est unique.
unsafe fn site(exe_base: usize) -> Result<usize, String> {
    match motifs::chercher(exe_base, &motifs::motif(SITE))[..] {
        [at] => Ok(at + SAUT),
        ref sites => Err(format!("{} river mouth sites", sites.len())),
    }
}

unsafe fn poser(exe_base: usize) -> Result<(), String> {
    let at = site(exe_base)?;
    let mut old = 0u32;
    if win::VirtualProtect(at as *mut c_void, NOPS.len(), win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return Err("VirtualProtect a échoué".into());
    }
    std::ptr::copy_nonoverlapping(NOPS.as_ptr(), at as *mut u8, NOPS.len());
    win::VirtualProtect(at as *mut c_void, NOPS.len(), old, &mut old);
    win::FlushInstructionCache(win::GetCurrentProcess(), at as *const c_void, NOPS.len());
    Ok(())
}

pub fn install(exe_base: usize) {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("rivers: not installed (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("rivers: drawn as the game does (rivieres=off)");
        return;
    }
    match unsafe { poser(exe_base) } {
        Ok(()) => log("rivers: drawn even when they do not end in water"),
        Err(e) => log(&format!("rivers: not installed ({e})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglage() {
        assert!(enabled(""));
        assert!(!enabled("rivieres=off\n"));
        assert!(enabled("rivieres=off\nrivieres=on\n"));
    }

    /// Dans chaque exe connu qui est là : un seul site, à une adresse relevée, dont le `je` saute
    /// juste après la création de l'embouchure ; une fois posé, les deux `nop` et rien d'autre.
    #[test]
    fn site_dans_les_exes() {
        // 1.0.12.54, .58, .72 (DX12 seul) et .74.
        const DX12: [usize; 4] = [0xc1523f, 0xc5670f, 0xc5ba6f, 0xc5bb9f];
        const DX11: [usize; 3] = [0xc0654f, 0xc4828f, 0xc4d58f];
        crate::motifs::pour_chaque_exe(|chemin, dx11, image| unsafe {
            let at = site(image).unwrap_or_else(|e| panic!("{chemin}: {e}"));
            let rva = at - image;
            assert!(if dx11 { DX11.contains(&rva) } else { DX12.contains(&rva) }, "{chemin}: {rva:#x}");
            let octets = |a: usize, n: usize| std::slice::from_raw_parts(a as *const u8, n).to_vec();
            assert_eq!(octets(at, 2), [0x74, 0x50], "{chemin}");
            // Fin de la création : `jmp` vers la cible du `je`.
            assert_eq!(octets(at + 0x3c, 2), [0xeb, 0x14], "{chemin}");
            let avant = octets(at - SAUT, 0x80);
            poser(image).unwrap_or_else(|e| panic!("{chemin}: {e}"));
            let mut attendu = avant;
            attendu[SAUT..SAUT + 2].copy_from_slice(&NOPS);
            assert_eq!(octets(at - SAUT, 0x80), attendu, "{chemin}");
            assert!(site(image).is_err(), "{chemin}: déjà posé, rien à refaire");
            println!("{chemin}: {rva:#x}");
        });
    }
}
