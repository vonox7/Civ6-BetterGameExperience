//! Lecture de `Mods.sqlite` gardée ouverte pendant la configuration des mods
//! (`mods_lecture=on`, par défaut).
//!
//! `Mods.sqlite` est sur disque, en mode journal rollback. Hors transaction, chaque petite lecture
//! du jeu reprend et relâche le verrou partagé du fichier, et vérifie l'absence de `-journal` et de
//! `-wal` : très cher sous Proton, et l'étape de configuration en fait des milliers. Tant qu'une
//! requête `SELECT` avancée n'est pas réinitialisée, SQLite garde ce verrou et ne refait rien de tout
//! cela. Le module en tient une ([`tenir`]) pendant :
//!
//! - l'étape de configuration, détournée à son entrée : elle a plusieurs appelants, dont le retour au
//!   menu, et `config_gardee` ne redirige que l'appel de l'automate de chargement ;
//! - l'étape de gameplay, dans le crochet `UpdateContent` de `bdd`, s'il est posé.
//!
//! Ni `BEGIN`, ni `SAVEPOINT`, ni `PRAGMA` qui écrive : les transactions du jeu sur cette connexion
//! restent permises (SQLite 3.13 : un lecteur actif ne gêne ni `COMMIT` ni `ROLLBACK`), et une autre
//! instance du jeu peut toujours lire le fichier ; pour l'écrire, elle attend la fin de l'étape.
//!
//! La connexion : le premier argument des deux étapes contient le cadre interne en `+0x30`
//! (`bdd::CADRE`), et ce cadre garde sa connexion à un déplacement lu dans le code qui l'ouvre
//! ([`SIG_PRAGMA`], `+0x30` dans les exes connus).

use crate::{bdd, exe, localisation, log, motifs, patch};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Entrée de l'étape de configuration : `mov [rsp+10h],rdx ; mov [rsp+8],rcx ; push rbp ; push rbx ;
/// push rdi ; push r12` (les 15 octets recopiés), puis `push r13 ; push r14 ; push r15 ;
/// lea rbp,[rsp+..]`.
const PROLOGUE: &str = "48 89 54 24 10 48 89 4C 24 08 55 53 57 41 54 41 55 41 56 41 57 48 8D AC 24";
const COPIE: usize = 15;
/// Ouverture de `Mods.sqlite` : `mov rcx,[r14+connexion] ; lea rdx,[texte] ; mov r8d,r12d ;
/// mov rax,[rcx] ; call [rax+20h]`. Un autre `PRAGMA` a la même forme : le texte les départage.
const SIG_PRAGMA: &str = "49 8B 4E ?? 48 8D 15 ?? ?? ?? ?? 45 8B C4 48 8B 01 FF 50 20";
const PRAGMA_CONNEXION: usize = 3;
const PRAGMA_LEA: usize = 4;
const T_PRAGMA: &[u8] = b"PRAGMA foreign_keys = ON;\0";

type ConfigFn = unsafe extern "system-unwind" fn(usize, usize) -> usize;

static ORIG: AtomicUsize = AtomicUsize::new(0);
/// Déplacement de la connexion depuis le premier argument des étapes.
static CONNEXION: AtomicUsize = AtomicUsize::new(0);
/// Module posé, et connexion pas reconnue comme une autre base.
static ACTIF: AtomicBool = AtomicBool::new(false);
/// Dernière connexion reconnue comme celle de `Mods.sqlite`.
static VERIFIEE: AtomicUsize = AtomicUsize::new(0);
/// Une lecture est tenue.
static TENUE: AtomicBool = AtomicBool::new(false);
static JOURNALISE: AtomicBool = AtomicBool::new(false);

/// Lecture tenue jusqu'au `Drop`. Vide si une autre l'est déjà (étape imbriquée), ou si rien n'a pu
/// être tenu.
pub struct Lecture(Option<localisation::Requete>);

impl Drop for Lecture {
    fn drop(&mut self) {
        if let Some(r) = self.0.take() {
            // Réinitialisée puis libérée, avant qu'une autre lecture puisse être tenue.
            drop(r);
            TENUE.store(false, Ordering::Release);
        }
    }
}

/// Tient une lecture sur la connexion de `Mods.sqlite`, `fw` étant le premier argument de l'étape.
pub unsafe fn tenir(fw: usize) -> Lecture {
    if fw == 0 || !ACTIF.load(Ordering::Relaxed) || TENUE.swap(true, Ordering::Acquire) {
        return Lecture(None);
    }
    let requete = ouvrir(exe::rd(fw + CONNEXION.load(Ordering::Relaxed)));
    if requete.is_none() {
        TENUE.store(false, Ordering::Release);
    } else if !JOURNALISE.swap(true, Ordering::Relaxed) {
        log("mods database: read lock held during the mod configuration");
    }
    Lecture(requete)
}

unsafe fn ouvrir(connexion: usize) -> Option<localisation::Requete> {
    if connexion == 0 {
        return None;
    }
    let c = localisation::Connexion(connexion);
    if VERIFIEE.load(Ordering::Relaxed) != connexion {
        let fichier = fichier_principal(&c);
        if !fichier.as_deref().is_some_and(est_mods) {
            ACTIF.store(false, Ordering::Relaxed);
            log(&format!("mods database: unexpected database ({}), read lock not used", fichier.as_deref().unwrap_or("unreadable")));
            return None;
        }
        VERIFIEE.store(connexion, Ordering::Relaxed);
    }
    let r = c.preparer("SELECT rowid FROM sqlite_master")?;
    // Sans ligne, la requête est finie et ne tient rien.
    r.avancer().then_some(r)
}

/// Fichier de la base `main` de la connexion.
unsafe fn fichier_principal(c: &localisation::Connexion) -> Option<String> {
    let r = c.preparer("PRAGMA database_list")?;
    while r.avancer() {
        // Colonnes : numéro, nom, fichier.
        if r.texte(1)?.to_bytes() == b"main" {
            return r.texte(2).map(|f| f.to_string_lossy().into_owned());
        }
    }
    None
}

fn est_mods(fichier: &str) -> bool {
    exe::is_file(fichier, "Mods.sqlite")
}

/// Si l'originale déroule la pile : lecture relâchée, puis arrêt du processus (`panic = "abort"` en
/// release), comme dans les crochets de `config_gardee`.
unsafe extern "system-unwind" fn config_hook(fw: usize, out: usize) -> usize {
    let _lecture = tenir(fw);
    let orig: ConfigFn = std::mem::transmute(ORIG.load(Ordering::Relaxed));
    orig(fw, out)
}

/// Le réglage `mods_lecture` (dernière occurrence ; `on` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("mods_lecture=")).last().map(str::trim) != Some("off")
}

/// Vérifie l'entrée de l'étape de configuration, et rend le déplacement de la connexion dans le
/// cadre interne.
unsafe fn reperer(exe_base: usize, config_fn: usize) -> Result<usize, String> {
    let (debut, taille) = exe::text_section(exe_base).ok_or(".text not found")?;
    let p = motifs::motif(PROLOGUE);
    if config_fn < debut || config_fn + p.len() > debut + taille || !motifs::correspond(config_fn, &p) {
        return Err(format!("configuration step {config_fn:#x}: unexpected prologue"));
    }
    let sites: Vec<usize> = motifs::chercher(exe_base, &motifs::motif(SIG_PRAGMA))
        .into_iter()
        .filter(|s| motifs::designe(exe_base, motifs::cible_lea(s + PRAGMA_LEA), T_PRAGMA))
        .collect();
    let [s] = sites[..] else { return Err(format!("mods database opening: {} matches instead of 1", sites.len())) };
    let connexion = exe::rd::<u8>(s + PRAGMA_CONNEXION) as usize;
    if connexion == 0 || connexion >= 0x80 || connexion % 8 != 0 {
        return Err(format!("mods database opening: unexpected connection field {connexion:#x}"));
    }
    Ok(connexion)
}

/// Après `config_gardee` et `config_menu`, qui lisent le code de l'étape. `etape` : son adresse,
/// cherchée avant eux (`config_gardee::etape_config`).
pub fn install(exe_base: usize, etape: Result<usize, String>) {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("mods database: read lock not installed (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("mods database: locked at every read (mods_lecture=off)");
        return;
    }
    match unsafe { etape.and_then(|f| installer(exe_base, f)) } {
        Ok(f) => log(&format!("mods database: one read lock per mod configuration (configuration step {:#x})", f - exe_base + 0x1_4000_0000)),
        Err(e) => log(&format!("mods database: read lock not installed: {e}")),
    }
}

unsafe fn installer(exe_base: usize, config_fn: usize) -> Result<usize, String> {
    let connexion = reperer(exe_base, config_fn)?;
    let prologue: [u8; COPIE] = exe::rd(config_fn);
    let tramp = patch::install_at("configuration step", config_fn, &prologue, config_fn + COPIE, config_hook as ConfigFn as usize)?;
    ORIG.store(tramp, Ordering::Relaxed);
    CONNEXION.store(bdd::CADRE + connexion, Ordering::Relaxed);
    ACTIF.store(true, Ordering::Relaxed);
    Ok(config_fn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglage() {
        assert!(enabled(""));
        assert!(!enabled("mods_lecture=off\r\n"));
        assert!(enabled("mods_lecture=off\nmods_lecture=on\n"));
    }

    #[test]
    fn base_attendue() {
        assert!(est_mods(r"C:\Users\x\AppData\Local\Firaxis Games\Sid Meier's Civilization VI\Mods.sqlite"));
        assert!(est_mods("Z:/jeu/MODS.SQLITE"));
        assert!(!est_mods(r"C:\jeu\AutreMods.sqlite"));
        assert!(!est_mods(""));
    }

    /// L'entrée de l'étape et le champ de la connexion dans chaque exe connu qui est là.
    #[test]
    fn sites_dans_les_exes() {
        motifs::pour_chaque_exe(|chemin, _, image| unsafe {
            let connexion = crate::config_gardee::etape_config(image).and_then(|f| reperer(image, f));
            assert_eq!(connexion, Ok(0x30), "{chemin}");
        });
    }
}
