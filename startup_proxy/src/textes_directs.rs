//! Textes du dictionnaire relus par une recherche directe (`textes_directs=on`, par défaut).
//!
//! Après chaque configuration des mods, `StringDictionary::NotifyDatabaseUpdated`
//! (`Localization_FinalRelease.dll`) relit un par un les 15 000 textes déjà demandés. Sa requête
//! joint chaque texte aux priorités des langues et trie les 12 langues à chaque fois, pour ne garder
//! que la première.
//!
//! [`REQUETE`] rend la même ligne : elle cherche d'abord le texte dans la langue du jeu, par la clé
//! primaire (Language, Tag), et ne reprend le tri d'origine que s'il n'y est pas. Mêmes paramètres
//! (1 : langue, 2 : clé), mêmes colonnes. Le module l'écrit dans une page proche de la DLL et y dirige
//! le `lea` qui désigne le texte d'origine, avant que le jeu ne prépare la requête.

use crate::{exe, log, motifs, patch, win};

const DLL: &str = "Localization_FinalRelease.dll";
const ORIGINE: &[u8] = b"select Text, Plurality, Gender from LocalizedText left join LanguagePriorities on LocalizedText.Language = LanguagePriorities.Language and PrimaryLanguage= ? where Tag = ? ORDER BY Priority DESC LIMIT 1\0";
const REQUETE: &[u8] = b"select Text,Plurality,Gender from LocalizedText where rowid=coalesce((select rowid from LocalizedText where Language=?1 and Tag=?2),(select LocalizedText.rowid from LocalizedText left join LanguagePriorities on LocalizedText.Language=LanguagePriorities.Language and PrimaryLanguage=?1 where Tag=?2 order by Priority desc limit 1))\0";

/// `lea rdx,[rip+rel32]`.
const SIG_LEA: &str = "48 8D 15 ?? ?? ?? ??";
/// Autour de lui : `or r8d,-1` (longueur : jusqu'au zéro final) `; mov rcx,r15 ; test r12b,r12b ;
/// jne ; lea rdx,[texte] ; call [rax+18h]` (préparer).
const SIG_CONTEXTE: &str = "41 83 C8 FF 49 8B CF 45 84 E4 75 07 48 8D 15 ?? ?? ?? ?? FF 50 18";
const CONTEXTE_LEA: usize = 12;

/// Le réglage `textes_directs` (dernière occurrence ; `on` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("textes_directs=")).last().map(str::trim) != Some("off")
}

/// Le `lea` qui désigne la requête d'origine, dans la DLL projetée en `dll`.
unsafe fn reperer(dll: usize) -> Result<usize, String> {
    let textes = motifs::chaines(dll, ORIGINE);
    let [t] = textes[..] else { return Err(format!("text query: {} matches instead of 1", textes.len())) };
    let leas: Vec<usize> = motifs::chercher(dll, &motifs::motif(SIG_LEA)).into_iter().filter(|&l| motifs::cible_lea(l) == t).collect();
    let [l] = leas[..] else { return Err(format!("text query: used {} times instead of 1", leas.len())) };
    let (debut, _) = exe::text_section(dll).ok_or(".text not found")?;
    if l < debut + CONTEXTE_LEA || !motifs::correspond(l - CONTEXTE_LEA, &motifs::motif(SIG_CONTEXTE)) {
        return Err(format!("text query: unexpected code around {l:#x}"));
    }
    Ok(l)
}

pub fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("text lookup: not installed (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("text lookup: original query kept (textes_directs=off)");
        return;
    }
    match unsafe { installer() } {
        Ok(rva) => log(&format!("text lookup: direct query installed (site {:#x})", patch::IMAGE_BASE as usize + rva)),
        Err(e) => log(&format!("text lookup: not installed: {e}")),
    }
}

unsafe fn installer() -> Result<usize, String> {
    let dll = win::GetModuleHandleW(win::wide(DLL).as_ptr()) as usize;
    if dll == 0 {
        return Err(format!("{DLL} not loaded"));
    }
    let lea = reperer(dll)?;
    let page = patch::alloc_near(dll).ok_or("no memory within 2 GB of the DLL")?;
    std::ptr::copy_nonoverlapping(REQUETE.as_ptr(), page as *mut u8, REQUETE.len());
    // Le rel32 du `lea` est en +3 : deux octets plus loin que celui d'un `call`.
    let rel = patch::rel32(lea + 2, page).ok_or("query out of range")?;
    patch::write_rel32(lea + 2, rel);
    if motifs::cible_lea(lea) != page {
        return Err("code not writable".into());
    }
    Ok(lea - dll)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglage() {
        assert!(enabled(""));
        assert!(!enabled("textes_directs=off\r\n"));
        assert!(enabled("textes_directs=off\ntextes_directs=on\n"));
    }

    #[test]
    fn site_dans_la_dll() {
        motifs::pour_chaque_dll(DLL, |chemin, image| {
            let l = unsafe { reperer(image) }.unwrap_or_else(|e| panic!("{chemin}: {e}"));
            assert_eq!(unsafe { exe::rd::<[u8; 3]>(l) }, [0x48, 0x8d, 0x15], "{chemin}");
        });
    }
}
