//! Statistiques mémoire de SQLite coupées (`sqlite_sans_stats=on`, par défaut).
//!
//! Le SQLite 3.13.0 lié dans `DatabaseDLL_FinalRelease.dll` compte sa mémoire
//! (`sqlite3Config.bMemstat`, 1 au départ) : à chaque allocation et à chaque libération, un verrou
//! global et un appel à `_msize`. Ces compteurs ne changent aucun résultat. Le module met le champ
//! à 0, ce que ferait `sqlite3_config(SQLITE_CONFIG_MEMSTATUS, 0)`, que la DLL n'appelle pas. SQLite
//! le relit à chaque allocation : l'écrire à chaud est sans danger.

use crate::{config_gardee, exe, log, motifs, patch, win};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

const DLL: &str = "DatabaseDLL_FinalRelease.dll";
/// Début de `sqlite3Malloc` : `push rbx ; sub rsp,20h ; lea rax,[rcx-1] ; mov rbx,rcx ;
/// cmp rax,7FFFFEFEh ; ja ; cmp dword [bMemstat],0 ; je`.
const SIG_MALLOC: &str = "40 53 48 83 EC 20 48 8D 41 FF 48 8B D9 48 3D FE FE FF 7F 77 ?? 83 3D ?? ?? ?? ?? 00 74";
/// Le rel32 du `cmp`, et la fin de l'instruction : un octet immédiat suit le rel32.
const MALLOC_REL: usize = 23;
const MALLOC_SUITE: usize = 28;
const T_VERSION: &[u8] = b"3.13.0\0";
/// `bCoreMutex` (+4), `bFullMutex` (+8) et `mxStrlen` (+0x14), voisins de `bMemstat` : valeurs de
/// départ de SQLite 3.13.
const VOISINS: [(usize, u32); 3] = [(4, 1), (8, 1), (0x14, 0x7fff_fffe)];

/// Le réglage `sqlite_sans_stats` (dernière occurrence ; `on` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("sqlite_sans_stats=")).last().map(str::trim) != Some("off")
}

/// Adresse de `sqlite3Config.bMemstat` dans la DLL projetée en `dll`, et sa valeur (0 ou 1).
unsafe fn reperer(dll: usize) -> Result<(usize, u32), String> {
    let sites = motifs::chercher(dll, &motifs::motif(SIG_MALLOC));
    let [m] = sites[..] else { return Err(format!("sqlite3Malloc: {} matches instead of 1", sites.len())) };
    if motifs::chaines(dll, T_VERSION).is_empty() {
        return Err("not SQLite 3.13.0".into());
    }
    let cible = (m as i64 + MALLOC_SUITE as i64 + exe::rd::<i32>(m + MALLOC_REL) as i64) as usize;
    let (debut, taille) = exe::text_section(dll).ok_or(".text not found")?;
    let fin = dll + config_gardee::image_size(dll);
    if cible < debut + taille || cible + 0x18 > fin || (cible - dll) % 4 != 0 {
        return Err(format!("sqlite3Config: unexpected address {cible:#x}"));
    }
    let valeur: u32 = exe::rd(cible);
    if valeur > 1 || VOISINS.iter().any(|&(d, v)| exe::rd::<u32>(cible + d) != v) {
        return Err("sqlite3Config: unexpected values".into());
    }
    Ok((cible, valeur))
}

pub fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("sqlite: memory statistics kept (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("sqlite: memory statistics kept (sqlite_sans_stats=off)");
        return;
    }
    match unsafe { installer() } {
        Ok(message) => log(&message),
        Err(e) => log(&format!("sqlite: memory statistics kept: {e}")),
    }
}

unsafe fn installer() -> Result<String, String> {
    let dll = win::GetModuleHandleW(win::wide(DLL).as_ptr()) as usize;
    if dll == 0 {
        return Err(format!("{DLL} not loaded"));
    }
    let (cible, valeur) = reperer(dll)?;
    if valeur == 0 {
        return Ok("sqlite: memory statistics already off".into());
    }
    let mut old = 0u32;
    if win::VirtualProtect(cible as *mut c_void, 4, win::PAGE_READWRITE, &mut old) == 0 {
        return Err("sqlite3Config not writable".into());
    }
    (*(cible as *const AtomicU32)).store(0, Ordering::SeqCst);
    win::VirtualProtect(cible as *mut c_void, 4, old, &mut old);
    Ok(format!("sqlite: memory statistics off ({:#x})", patch::IMAGE_BASE as usize + cible - dll))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglage() {
        assert!(enabled(""));
        assert!(!enabled("sqlite_sans_stats=off\r\n"));
        assert!(enabled("sqlite_sans_stats=off\nsqlite_sans_stats=on\n"));
    }

    #[test]
    fn site_dans_la_dll() {
        motifs::pour_chaque_dll(DLL, |chemin, image| {
            let (_, valeur) = unsafe { reperer(image) }.unwrap_or_else(|e| panic!("{chemin}: {e}"));
            assert_eq!(valeur, 1, "{chemin}");
        });
    }
}
