//! Relecture sur place : le client ne relit que les variables qui diffèrent de celles de l'hôte
//! (`relecture_fidele=on`, par défaut, le réglage de `relecture` dans le proxy GameCore). Jeux
//! 1.0.12.74 et 1.0.12.58, exes DX11 et DX12 : sites trouvés par motif, relevés dans les quatre
//! exes (test `sites_in_installed_exes`) ; les adresses citées ici viennent de la 1.0.12.72.
//!
//! Quand l'hôte envoie à un client une archive que celui-ci possède déjà, en données de création
//! (« full AutoArchive snapshot, already exists on client) Syncing... », par exemple avec
//! `reparation_synchro=create`), le gestionnaire du client (`1407f1630` en DX11 1.0.12.72) la relit
//! sur place par `140dbd170` : il la désinscrit du gestionnaire, relit son en-tête et *chaque*
//! variable, puis la réinscrit. Relire une variable qui a déjà la valeur de l'hôte n'est pas neutre :
//! ses octets restent les mêmes, mais l'IA du client décide ensuite autrement que celle de l'hôte
//! (des contrats d'IA d'un seul côté, puis un rechargement complet). Sur une petite carte avec des
//! IA, des archives d'IA renvoyées ainsi à chaque tour, alors que rien n'avait divergé, donnaient 16
//! rechargements complets en 20 tours ; 15 points de dégâts sur une unité d'IA, chez le client
//! seulement, avec `reparation_synchro=create`, en donnaient 2. Avec ce module, aucun dans les deux
//! cas, comme le jeu d'origine et `fulldelta`.
//!
//! Le chemin de delta d'origine (`140dbd3c0`) ne relit que les variables qui diffèrent et saute les
//! autres (vtable `+0x18`). Ce module fait de même sur place : l'appel du gestionnaire à `140dbd170`
//! est redirigé vers une copie de cette fonction qui, pour chaque variable, écrit sa valeur actuelle
//! (vtable `+0x20`) dans le flux de travail du gestionnaire (celui des empreintes, vtable `+0x40` du
//! gestionnaire) et la compare aux octets suivants des données reçues. Mêmes octets : la variable
//! est sautée, et le saut doit s'arrêter juste après eux (sinon retour en arrière et relecture).
//! Octets différents : relue, comme dans l'original. Désinscription, en-tête et réinscription sont
//! faits comme dans l'original, dont tous les octets sont vérifiés avant la pose (rien n'est posé
//! sinon).
//!
//! Après la réinscription, chaque variable relue lance sa DeltaDesyncCallback, comme après un delta
//! (`1407f2e10` : première entrée de la table de l'archive à l'indice de la variable, appelée
//! `f(objet, variable)`, tant que l'archive est encore inscrite sous sa clé). L'original n'en lance
//! aucune. Les types d'IA n'en ont pas ; un arbre de comportement en a une sur `m_definitions`, qui
//! refait l'édition de liens de l'arbre après sa relecture (voir `relecture`, proxy GameCore).
//!
//! Le client seulement : il n'a pas besoin que l'hôte ait ce proxy. Pas un correctif POL : il ne
//! change que la façon dont le client relit une archive que l'hôte lui renvoie. Il complète
//! `relecture` (proxy GameCore), qui rend exacte la relecture des variables qui diffèrent.

use crate::{exe, log, motifs, win};
use std::sync::atomic::Ordering;

#[path = "relecture_sur_place_regle.rs"]
mod regle;
pub use regle::relire_sans_rappel;
use regle::{enabled, relecture_hook, Fn2, HEADER};

/// Gestionnaire du client, branche « already exists on client » : flux sur les données de
/// création, puis `call relecture(archive = [rdi+8], flux)`.
const SITE: &str = "33 D2 48 8D 4D ?? E8 ?? ?? ?? ?? 48 8B 4F 08 48 8D 55 ?? E8 ?? ?? ?? ?? 48 8D 4D ?? E8";
const SITE_CALL: usize = 0x13;

/// `140dbd170` (DX11 1.0.12.72), en entier : la copie en refait chaque pas, avec les mêmes champs.
/// Seul le rel32 de l'appel de l'en-tête (`+0x38`) est libre.
const RELECTURE: &str = "48 89 5C 24 08 48 89 6C 24 10 48 89 74 24 18 57 48 83 EC 20 80 79 48 00 48 8B F2 48 8B F9 \
                         74 11 48 8B 49 50 48 8B D7 48 8B 01 FF 50 08 C6 47 48 00 48 8B D6 48 8D 4F 58 E8 ?? ?? ?? ?? \
                         48 8B 5F 08 48 3B 5F 10 74 1F 66 0F 1F 84 00 00 00 00 00 48 8B 0B 48 8B D6 48 8B 01 FF 50 08 \
                         48 83 C3 08 48 3B 5F 10 75 EA 48 8B 4F 50 48 85 C9 74 1B B8 FF FF FF FF 48 39 47 58 74 10 \
                         48 8B 01 48 8B D7 FF 10 84 C0 74 04 C6 47 48 01";
const HEADER_CALL: usize = 0x38;

#[derive(Debug, PartialEq)]
pub struct Sites {
    pub call: usize,
    pub func: usize,
    pub header: usize,
}

/// Trouve l'appel du gestionnaire, vérifie la fonction appelée octet par octet et lit l'adresse de
/// la lecture de l'en-tête. `text_va` est l'adresse de `text[0]`.
pub fn locate(text: &[u8], text_va: usize) -> Result<Sites, String> {
    let hits = motifs::trouver(text, &motifs::motif(SITE));
    let [h] = hits[..] else { return Err(format!("{} in-place call sites instead of 1", hits.len())) };
    // Cible d'un `call rel32` à l'offset `o` de `text`, en offset de `text` s'il y tombe.
    let cible = |o: usize| -> Option<usize> {
        let t = o as i64 + 5 + i32::from_le_bytes(text[o + 1..o + 5].try_into().unwrap()) as i64;
        usize::try_from(t).ok().filter(|&t| t < text.len())
    };
    let call = h + SITE_CALL;
    let motif = motifs::motif(RELECTURE);
    let func = cible(call)
        .filter(|&f| f + motif.len() <= text.len() && motifs::trouver(&text[f..f + motif.len()], &motif) == [0])
        .ok_or("in-place re-read function: unexpected bytes (already redirected?)")?;
    let header = cible(func + HEADER_CALL).ok_or("header read outside .text")?;
    Ok(Sites { call: text_va + call, func: text_va + func, header: text_va + header })
}

/// Appelé par DllMain : aucun code de l'exe n'a encore tourné.
pub fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("in-place re-read: not installed (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("in-place re-read: every variable read again (relecture_fidele=off)");
        return;
    }
    unsafe {
        let module = win::GetModuleHandleW(std::ptr::null()) as usize;
        let Some((start, size)) = exe::text_section(module) else {
            log("in-place re-read: .text of the exe not found, not installed");
            return;
        };
        let text = std::slice::from_raw_parts(start as *const u8, size);
        let sites = match locate(text, start) {
            Ok(s) => s,
            Err(e) => {
                log(&format!("in-place re-read: unknown exe ({e}), not installed"));
                return;
            }
        };
        HEADER.store(sites.header, Ordering::Relaxed);
        if let Err(e) = motifs::rediriger_appel(sites.call, relecture_hook as Fn2 as usize) {
            log(&format!("in-place re-read: not installed ({e})"));
            return;
        }
        let ghidra = |a: usize| a - module + 0x1_4000_0000;
        log(&format!(
            "in-place re-read: only variables that differ from the host's are read again (call {:#x} -> {:#x})",
            ghidra(sites.call),
            ghidra(sites.func)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `.text` d'un fichier PE : (octets, adresse Ghidra de son premier octet).
    fn text_of(file: &[u8]) -> (&[u8], usize) {
        let rd32 = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap()) as usize;
        let rd16 = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap()) as usize;
        let nt = rd32(0x3c);
        let sections = nt + 24 + rd16(nt + 20);
        let s = (0..rd16(nt + 6)).map(|i| sections + 40 * i).find(|&s| &file[s..s + 5] == b".text").unwrap();
        let (va, raw, rawsize) = (rd32(s + 12), rd32(s + 20), rd32(s + 16));
        (&file[raw..raw + rawsize], 0x1_4000_0000 + va)
    }

    const EXE_DIR: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam";
    /// Appel, fonction et lecture de l'en-tête attendus, dans l'ordre de `crate::test_exe`
    /// (1.0.12.74 puis 1.0.12.58, DX12 puis DX11) ; `None` : non relevés.
    const EXPECTED: [(&str, Option<Sites>); 6] = [
        ("CivilizationVI_DX12.exe", Some(Sites { call: 0x1_407f_4bbb, func: 0x1_40dc_b310, header: 0x1_40dc_b3b0 })),
        ("CivilizationVI.exe", Some(Sites { call: 0x1_407f_39ab, func: 0x1_40db_d1d0, header: 0x1_40db_d270 })),
        ("CivilizationVI_DX12.exe", Some(Sites { call: 0x1_407e_f14b, func: 0x1_40dc_64f0, header: 0x1_40dc_6590 })),
        ("CivilizationVI.exe", Some(Sites { call: 0x1_407e_ec0b, func: 0x1_40db_7f90, header: 0x1_40db_8030 })),
        ("CivilizationVI_DX12.exe", Some(Sites { call: 0x1_407c_7aeb, func: 0x1_40d8_5070, header: 0x1_40d8_5110 })),
        ("CivilizationVI.exe", Some(Sites { call: 0x1_407c_4d7b, func: 0x1_40d7_63f0, header: 0x1_40d7_6490 })),
    ];

    #[test]
    fn sites_in_installed_exes() {
        let mut seen = 0;
        for (i, (name, sites)) in EXPECTED.iter().enumerate() {
            let path = crate::test_exe(EXE_DIR, i, name);
            let Ok(file) = std::fs::read(&path) else {
                eprintln!("{path} missing, skipped");
                continue;
            };
            seen += 1;
            let (text, va) = text_of(&file);
            let found = locate(text, va).unwrap_or_else(|e| panic!("{path}: {e}"));
            eprintln!("{path}: {found:x?}");
            if let Some(sites) = sites {
                assert_eq!(&found, sites, "{path}");
            }
        }
        if seen == 0 {
            eprintln!("no game exe found, test skipped");
        }
    }
}
