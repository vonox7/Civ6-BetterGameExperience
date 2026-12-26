//! Pose et retrait des proxys, à côté des fichiers du jeu sans en remplacer aucun (voir
//! proxy/src/noms.rs) : `winmm.dll` à côté de l'exe, `BGD_GameCore_XP2.dll` à côté de GameCore. Une
//! vérification des fichiers ou une mise à jour du jeu par Steam ne les retire pas.
//! `rollover_proxy.cfg` n'est pas touché : sans lui, le proxy prend ses réglages par défaut.
//!
//! Jusqu'à la v0.3.0, chaque proxy prenait le nom de l'original, renommé `<nom>_orig.dll`.
//! L'installation et la désinstallation remettent ces originaux en place.
//!
//! Commun à Windows, Linux et macOS ; `run` diffère : relance en administrateur sous Windows, erreur
//! qui nomme le dossier sous Linux.
//!
//! Le proxy de démarrage va à côté de l'exe : `Base/Binaries/Win64Steam` pour le jeu Steam,
//! `Base/Binaries/Win64EOS` pour celui d'Epic Games (`exe_dir`). Le manifeste de release garde
//! `Win64Steam` comme destination : c'est le nom de la cible, que les installeurs déjà distribués
//! vérifient.
//!
//! Sous macOS, rien n'est posé dans le jeu : `Civ6.app` est scellé par sa signature. Les deux dylibs
//! vont dans `dylib/` du dossier de BetterGameExperience (`root`), sans droits d'administrateur, et
//! le lanceur les injecte au lancement du jeu (macos/app.rs, `launch`). Les fonctions de ce module
//! prennent la racine de pose : le dossier du jeu sous Windows et Linux, celui de
//! BetterGameExperience sous macOS.

use std::fs;
use std::path::{Path, PathBuf};

#[cfg(windows)]
use crate::game;
use crate::lang::f;
use crate::textes as tx;
use crate::noms;
use crate::release::{self, Manifest};
#[cfg(windows)]
use crate::win;

pub struct Target {
    pub name: &'static str,
    dest: &'static str,
    /// Chaîne présente dans le proxy, absente de tout autre fichier de ce nom.
    marker: &'static [u8],
}

/// Windows, et Linux (le jeu Windows sous Proton) : à côté des fichiers du jeu.
#[cfg(not(target_os = "macos"))]
pub const TARGETS: [Target; 2] = [
    Target { name: noms::GAMECORE_PROXY, dest: "DLC/Expansion2/Binaries/Win64", marker: b"RolloverProxyStatus" },
    Target { name: noms::DEMARRAGE, dest: "Base/Binaries/Win64Steam", marker: b"StartupProxyStatus" },
];

/// Dossiers possibles de l'exe, sous le dossier du jeu : Steam, puis Epic Games (analyses/epic).
#[cfg(not(target_os = "macos"))]
const DOSSIERS_EXE: [&str; 2] = ["Base/Binaries/Win64Steam", "Base/Binaries/Win64EOS"];

/// Dossier de l'exe du jeu, où va le proxy de démarrage : le premier de `DOSSIERS_EXE` qui contient
/// `CivilizationVI.exe` ou `CivilizationVI_DX12.exe`, `Win64Steam` sinon.
#[cfg(not(target_os = "macos"))]
pub fn exe_dir(game: &Path) -> &'static str {
    DOSSIERS_EXE
        .into_iter()
        .find(|d| ["CivilizationVI.exe", "CivilizationVI_DX12.exe"].iter().any(|e| game.join(d).join(e).is_file()))
        .unwrap_or(DOSSIERS_EXE[0])
}

/// Jeu Epic Games : son exe est dans `Win64EOS`.
#[cfg(not(target_os = "macos"))]
pub fn is_epic(game: &Path) -> bool {
    exe_dir(game) == DOSSIERS_EXE[1]
}

/// Proxy de démarrage posé dans un dossier sans exe : celui que l'installeur 0.16 et d'avant créait
/// sous `Win64Steam` pour un jeu Epic, où le jeu ne le charge pas. Retiré à l'installation et à la
/// désinstallation ; un fichier qui n'est pas le nôtre reste.
#[cfg(not(target_os = "macos"))]
fn stray_startup(game: &Path) -> Result<Option<PathBuf>, String> {
    let dest = exe_dir(game);
    for d in DOSSIERS_EXE.into_iter().filter(|d| *d != dest) {
        let path = game.join(d).join(noms::DEMARRAGE);
        if path.exists() && contains(&path, b"StartupProxyStatus")? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

#[cfg(target_os = "macos")]
fn stray_startup(_game: &Path) -> Result<Option<PathBuf>, String> {
    Ok(None)
}

/// Retire le proxy de démarrage d'un dossier sans exe, et ce dossier s'il est resté vide (créé
/// pour lui seul).
fn remove_stray(game: &Path) -> Result<(), String> {
    if let Some(path) = stray_startup(game)? {
        fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let _ = fs::remove_dir(path.parent().unwrap());
    }
    Ok(())
}

/// macOS : les mêmes marques, les dylibs étant compilées depuis les mêmes crates.
#[cfg(target_os = "macos")]
pub const TARGETS: [Target; 2] = [
    Target { name: noms::MAC_GAMECORE_PROXY, dest: noms::MAC_DOSSIER_DYLIBS, marker: b"RolloverProxyStatus" },
    Target { name: noms::MAC_CHARGEUR, dest: noms::MAC_DOSSIER_DYLIBS, marker: b"StartupProxyStatus" },
];

/// Racine de pose sous macOS : le dossier de BetterGameExperience (le jeu n'est pas touché). Sous
/// Windows et Linux, c'est le dossier du jeu lui-même.
#[cfg(target_os = "macos")]
pub fn root(_game: &Path) -> PathBuf {
    release::data_dir().unwrap_or_else(release::work_dir)
}

/// Chemin de la dylib `name` posée sous `root` (macOS : injection au lancement).
#[cfg(target_os = "macos")]
pub fn target_path(root: &Path, name: &str) -> Option<PathBuf> {
    TARGETS.iter().find(|t| t.name == name).map(|t| t.path(root))
}

/// Anciennes installations (v0.3.0 et avant) : Windows et Linux, pas macOS.
#[cfg(not(target_os = "macos"))]
const ANCIENS: [(&str, &str); 2] = noms::ANCIENS;
#[cfg(target_os = "macos")]
const ANCIENS: [(&str, &str); 0] = [];

/// Images et sons des signaux d'équipe : posés au lancement du jeu par le proxy de démarrage
/// (startup_proxy/src/medias.rs), qui les embarque, et non par l'installeur : un installeur déjà
/// distribué refuse tout manifeste qui liste plus que les deux DLL. Retirés à la désinstallation si
/// leur `.modinfo` est le nôtre.
const MEDIAS_DOSSIER: &str = "DLC/BGEPings";
const MEDIAS_ID: &[u8] = b"863cf39b-8e3e-4dd9-aab1-1b4d4a66dabd";
const MEDIAS: [&str; 13] = [
    "BGEPings.modinfo",
    "Art/TPAssist.dds", "Art/TPComing.dds", "Art/TPDanger.dds", "Art/TPDenied.dds", "Art/TPFocus.dds",
    "Art/TPLook.dds", "Art/TPMissing.dds", "Art/TPRipple.dds", "Art/TPWheel.dds",
    "Platforms/Windows/Audio/TeamPingsAudio.bnk", "Platforms/Windows/Audio/TeamPingsAudio.xml",
    "Platforms/Windows/Audio/TeamPingsBanks.ini",
];

/// Marques des anciens proxys, posés sous le nom des originaux.
const ANCIENNES_MARQUES: [&[u8]; 2] = [b"RolloverProxyStatus", b"StartupProxyStatus"];

/// Fichier où le processus administrateur laisse son erreur (Windows).
#[cfg(windows)]
const ERROR_FILE: &str = "erreur.txt";

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    /// Proxy pas posé.
    Absent,
    /// Un fichier de ce nom qui n'est pas de BetterGameDLLs (une autre `winmm.dll`, d'un autre mod).
    Foreign,
    /// Ancien proxy posé à la place d'un original (installation de la v0.3.0 ou d'avant).
    Old,
    /// Proxy posé, d'une autre version que la release (ou release inconnue).
    Installed,
    UpToDate,
}

#[derive(Clone, Copy)]
pub enum Action {
    Install,
    Uninstall,
}

fn contains(path: &Path, marker: &[u8]) -> Result<bool, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(data.windows(marker.len()).any(|w| w == marker))
}

impl Target {
    /// Où la cible va sous `game` : à côté de l'exe pour le proxy de démarrage (`exe_dir`).
    fn path(&self, game: &Path) -> PathBuf {
        #[cfg(not(target_os = "macos"))]
        if self.name == noms::DEMARRAGE {
            return game.join(exe_dir(game)).join(self.name);
        }
        game.join(self.dest).join(self.name)
    }

    fn state(&self, game: &Path, m: Option<&Manifest>) -> Result<State, String> {
        let path = self.path(game);
        if !path.exists() {
            return Ok(State::Absent);
        }
        if !contains(&path, self.marker)? {
            return Ok(State::Foreign);
        }
        let expected = m.and_then(|m| m.files.iter().find(|f| f.name == self.name));
        let current = release::sha256(&path).ok();
        Ok(if expected.is_some_and(|f| Some(&f.sha256) == current.as_ref()) { State::UpToDate } else { State::Installed })
    }
}

/// Ancienne installation : (original, `_orig`) de chaque fichier concerné.
fn old_files(game: &Path) -> impl Iterator<Item = (PathBuf, PathBuf)> + '_ {
    ANCIENS.iter().map(move |(dest, name)| {
        let dll = game.join(dest).join(name);
        let orig = dll.with_file_name(name.replace(".dll", "_orig.dll"));
        (dll, orig)
    })
}

fn is_old_proxy(dll: &Path) -> Result<bool, String> {
    if !dll.exists() {
        return Ok(false);
    }
    for marker in ANCIENNES_MARQUES {
        if contains(dll, marker)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// État de chaque proxy, puis de chaque ancien proxy encore posé à la place d'un original.
pub fn status(game: &Path, m: Option<&Manifest>) -> Vec<(&'static str, State)> {
    let mut out: Vec<(&'static str, State)> =
        TARGETS.iter().map(|t| (t.name, t.state(game, m).unwrap_or(State::Foreign))).collect();
    for ((_, name), (dll, _)) in ANCIENS.iter().zip(old_files(game)) {
        if is_old_proxy(&dll).unwrap_or(false) {
            out.push((name, State::Old));
        }
    }
    out
}

/// Installe la release téléchargée dans `work`, ou retire les proxys ; en administrateur si le
/// dossier du jeu n'est pas modifiable (Program Files).
#[cfg(windows)]
pub fn run(action: Action, game: &Path, work: &Path) -> Result<(), String> {
    if not_writable(game).is_none() {
        return apply(action, game, work);
    }
    let _ = fs::remove_file(work.join(ERROR_FILE));
    let arg = match action {
        Action::Install => "install",
        Action::Uninstall => "uninstall",
    };
    let params = format!("--apply {arg} \"{}\" \"{}\"", work.display(), game.display());
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    match win::run_elevated(&exe, &params)? {
        0 => Ok(()),
        code => Err(fs::read_to_string(work.join(ERROR_FILE)).unwrap_or(f(tx::FAILURE_CODE_X, &[&code]))),
    }
}

/// Linux : jamais de `sudo`. Un dossier du jeu en lecture seule (disque monté en lecture seule,
/// bibliothèque appartenant à root, permissions NTFS) est une erreur qui le nomme.
#[cfg(target_os = "linux")]
pub fn run(action: Action, game: &Path, work: &Path) -> Result<(), String> {
    if let Some(dir) = not_writable(game) {
        return Err(f(tx::LINUX_FOLDER_NOT_WRITABLE_X, &[&dir.display()]));
    }
    apply(action, game, work)
}

/// macOS : la racine de pose est le dossier de BetterGameExperience, toujours modifiable par
/// l'utilisateur.
#[cfg(target_os = "macos")]
pub fn run(action: Action, root: &Path, work: &Path) -> Result<(), String> {
    apply(action, root, work)
}

/// Point d'entrée du processus administrateur : son erreur va dans `work`. Ses arguments viennent
/// du processus utilisateur : le dossier du jeu est revérifié avant toute écriture.
#[cfg(windows)]
pub fn apply_elevated(action: &str, work: &Path, game: &Path) -> i32 {
    let action = if action == "uninstall" { Action::Uninstall } else { Action::Install };
    let result = if game::is_game_dir(game) {
        apply(action, game, work)
    } else {
        Err(f(tx::X_IS_NOT_THE_CIVILIZATION_VI, &[&game.display()]))
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            let _ = fs::write(work.join(ERROR_FILE), e);
            1
        }
    }
}

fn apply(action: Action, game: &Path, work: &Path) -> Result<(), String> {
    #[cfg(windows)]
    wait_unlocked(game)?;
    match action {
        // Relue ici : en administrateur, on ne se fie pas à ce que le processus utilisateur a vérifié.
        // Chaque fichier est lu une fois, contrôlé, et ce sont ces octets qui sont écrits.
        Action::Install => {
            let (m, data) = release::load(work)?;
            install(game, &m, &data)
        }
        Action::Uninstall => uninstall(game),
    }
}

/// Windows : attend, une minute au plus, qu'aucun proxy posé ne soit chargé par un jeu en cours. Le
/// jeu équipé d'un proxy récent est vu avant (game.rs, `running`) ; ceci couvre un proxy d'avant la
/// v0.17, sans mutex, par exemple pendant que le jeu se ferme après la notification de mise à jour.
/// Appelé là où l'on a le droit d'écrire (au besoin, dans le processus administrateur) : un refus
/// d'accès ne s'y confond pas avec un fichier chargé.
#[cfg(windows)]
fn wait_unlocked(game: &Path) -> Result<(), String> {
    let stray = stray_startup(game).ok().flatten();
    let paths: Vec<PathBuf> = TARGETS.iter().map(|t| t.path(game)).chain(old_files(game).map(|(dll, _)| dll)).chain(stray).collect();
    for _ in 0..120 {
        if !paths.iter().any(|p| locked(p)) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Err(crate::lang::t(tx::CLOSE_CIVILIZATION_VI_THEN_RUN_THE).into())
}

/// Vrai si `path` existe et ne peut pas s'ouvrir en écriture parce qu'un processus l'utilise
/// (`ERROR_SHARING_VIOLATION`) : une DLL chargée, ou un fichier qu'un antivirus lit encore. Rien
/// n'est écrit : l'ouverture ne tronque pas.
#[cfg(windows)]
fn locked(path: &Path) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    matches!(fs::OpenOptions::new().write(true).open(path), Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
}

/// Le premier dossier de destination où l'on ne peut pas écrire, s'il y en a un (Windows, Linux).
#[cfg(not(target_os = "macos"))]
fn not_writable(game: &Path) -> Option<PathBuf> {
    TARGETS.iter().map(|t| t.path(game).parent().unwrap().to_path_buf()).find(|dir| {
        let probe = dir.join(".bgd_test");
        let ok = fs::write(&probe, b"").is_ok();
        let _ = fs::remove_file(&probe);
        !ok
    })
}

/// Remet les originaux d'une installation de la v0.3.0 ou d'avant. Un `_orig` à côté d'un original
/// en place vient d'une installation écrasée par Steam (vérification des fichiers, mise à jour) :
/// l'original remis par Steam fait foi, le `_orig` est retiré.
fn restore_old(game: &Path) -> Result<(), String> {
    for (dll, orig) in old_files(game) {
        if is_old_proxy(&dll)? {
            if !orig.exists() {
                return Err(f(tx::X_IS_MISSING_VERIFY_THE_GAME, &[&orig.display()]));
            }
            fs::remove_file(&dll).map_err(|e| format!("{}: {e}", dll.display()))?;
            fs::rename(&orig, &dll).map_err(|e| format!("{}: {e}", orig.display()))?;
        } else if orig.exists() {
            fs::remove_file(&orig).map_err(|e| format!("{}: {e}", orig.display()))?;
        }
    }
    Ok(())
}

/// Refuse d'écraser un fichier qui n'est pas de BetterGameDLLs.
fn check_foreign(game: &Path) -> Result<(), String> {
    for t in &TARGETS {
        if t.state(game, None)? == State::Foreign {
            return Err(f(
                tx::X_IS_NOT_A_BETTERGAMEDLLS_FILE,
                &[&t.path(game).display()],
            ));
        }
    }
    Ok(())
}

/// Pose les fichiers de la release : `data[i]`, déjà contrôlé, est le contenu de `m.files[i]`
/// (`release::load`).
fn install(game: &Path, m: &Manifest, data: &[Vec<u8>]) -> Result<(), String> {
    // La release doit poser exactement nos cibles, aux mêmes endroits.
    let known = |f: &release::File| TARGETS.iter().any(|t| t.name == f.name && t.dest == f.dest);
    let targets = &TARGETS;
    if m.files.len() != targets.len() || data.len() != m.files.len() || !m.files.iter().all(known)
        || !targets.iter().all(|t| m.files.iter().filter(|f| f.name == t.name).count() == 1) {
        return Err(f(tx::VERSION_X_NEEDS_A_NEWER_INSTALLER, &[&m.version]));
    }
    check_foreign(game)?;
    restore_old(game)?;
    remove_stray(game)?;
    let mut staged = Vec::new();
    let mut published = 0;
    let result = (|| {
        for t in targets {
            let i = m.files.iter().position(|f| f.name == t.name).unwrap();
            let path = t.path(game);
            // Windows, Linux : jamais de dossier créé dans le jeu, celui de l'exe ou de GameCore existe
            // dans un jeu complet. macOS : `dylib/` du dossier de BetterGameExperience.
            #[cfg(not(target_os = "macos"))]
            if !path.parent().unwrap().is_dir() {
                return Err(f(tx::X_IS_NOT_THE_CIVILIZATION_VI, &[&game.display()]));
            }
            #[cfg(target_os = "macos")]
            fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("{}: {e}", path.display()))?;
            let previous = match fs::read(&path) {
                Ok(data) => Some(data),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("{}: {e}", path.display())),
            };
            let temporary = path.with_file_name(format!("{}.bge-new-{}", t.name, std::process::id()));
            staged.push((path, temporary, previous));
            let temporary = &staged.last().unwrap().1;
            fs::write(temporary, &data[i]).map_err(|e| format!("{}: {e}", temporary.display()))?;
        }
        for (path, temporary, _) in &staged {
            fs::rename(temporary, path).map_err(|e| format!("{}: {e}", path.display()))?;
            published += 1;
        }
        Ok(())
    })();
    if result.is_err() {
        for (path, temporary, previous) in staged[..published].iter().rev() {
            match previous {
                Some(bytes) => {
                    fs::write(temporary, bytes).map_err(|e| format!("Rollback {}: {e}", path.display()))?;
                    fs::rename(temporary, path).map_err(|e| format!("Rollback {}: {e}", path.display()))?;
                }
                None => fs::remove_file(path).map_err(|e| format!("Rollback {}: {e}", path.display()))?,
            }
        }
    }
    for (_, temporary, _) in staged { let _ = fs::remove_file(temporary); }
    result
}

fn uninstall(game: &Path) -> Result<(), String> {
    restore_old(game)?;
    remove_stray(game)?;
    for t in TARGETS.iter().rev() {
        if matches!(t.state(game, None)?, State::Installed | State::UpToDate) {
            let dll = t.path(game);
            fs::remove_file(&dll).map_err(|e| format!("{}: {e}", dll.display()))?;
        }
    }
    remove_medias(game)
}

/// Retire les images et sons des signaux, si leur `.modinfo` est le nôtre : nos fichiers, puis
/// leurs dossiers devenus vides. Un fichier ajouté par le joueur reste, avec son dossier.
fn remove_medias(game: &Path) -> Result<(), String> {
    let dossier = game.join(MEDIAS_DOSSIER);
    let modinfo = dossier.join(MEDIAS[0]);
    if !modinfo.exists() || !contains(&modinfo, MEDIAS_ID)? {
        return Ok(());
    }
    // Le .modinfo d'abord : le jeu ne voit plus le mod, même si la suite échoue.
    for relatif in MEDIAS {
        let p = dossier.join(relatif);
        if p.exists() {
            fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    for sous in ["Platforms/Windows/Audio", "Platforms/Windows", "Platforms", "Art", ""] {
        let _ = fs::remove_dir(dossier.join(sous));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Un exe en cours d'exécution (celui des tests) est vu comme chargé, un fichier ordinaire ou
    /// absent ne l'est pas.
    #[cfg(windows)]
    #[test]
    fn fichier_charge() {
        assert!(super::locked(&std::env::current_exe().unwrap()));
        let dir = std::env::temp_dir().join(format!("bge_verrou_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("libre.dll");
        std::fs::write(&file, b"x").unwrap();
        assert!(!super::locked(&file));
        assert_eq!(std::fs::read(&file).unwrap(), b"x");
        assert!(!super::locked(&dir.join("absent.dll")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    use super::*;

    /// Faux jeu : les deux originaux d'aujourd'hui, et le contenu donné à chaque chemin.
    fn game(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bgd_install_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (path, data) in [("DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll", &b"original GameCore"[..]), ("Base/Binaries/Win64Steam/DatabaseDLL_FinalRelease.dll", b"original DatabaseDLL")]
            .iter()
            .chain(files)
        {
            let p = dir.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, data).unwrap();
        }
        dir
    }

    fn read(dir: &Path, path: &str) -> Option<Vec<u8>> {
        fs::read(dir.join(path)).ok()
    }

    /// Chemin de la cible `i` sous `dir`, relatif.
    fn cible(i: usize) -> String {
        format!("{}/{}", TARGETS[i].dest, TARGETS[i].name)
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn ancienne_installation_remise() {
        let dir = game(
            "ancienne",
            &[
                ("DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll", b"proxy RolloverProxyStatus"),
                ("DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease_orig.dll", b"vrai GameCore"),
                ("Base/Binaries/Win64Steam/DatabaseDLL_FinalRelease_orig.dll", b"vieil original"),
            ],
        );
        let st = status(&dir, None);
        assert!(st.iter().any(|(n, s)| *n == noms::GAMECORE && *s == State::Old));
        assert!(!st.iter().any(|(n, _)| *n == "DatabaseDLL_FinalRelease.dll"), "original remis par Steam : pas un ancien proxy");
        restore_old(&dir).unwrap();
        assert_eq!(read(&dir, "DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll").unwrap(), b"vrai GameCore");
        assert!(read(&dir, "DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease_orig.dll").is_none());
        assert_eq!(read(&dir, "Base/Binaries/Win64Steam/DatabaseDLL_FinalRelease.dll").unwrap(), b"original DatabaseDLL");
        assert!(read(&dir, "Base/Binaries/Win64Steam/DatabaseDLL_FinalRelease_orig.dll").is_none(), "_orig périmé retiré");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn ancien_proxy_sans_orig() {
        let dir = game("sans_orig", &[("Base/Binaries/Win64Steam/DatabaseDLL_FinalRelease.dll", b"proxy StartupProxyStatus")]);
        assert!(restore_old(&dir).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn winmm_d_un_autre_mod() {
        let dir = game("autre", &[(&cible(1), b"chargeur ASI")]);
        let st = status(&dir, None);
        assert!(st.iter().any(|(n, s)| *n == TARGETS[1].name && *s == State::Foreign));
        assert!(st.iter().any(|(n, s)| *n == TARGETS[0].name && *s == State::Absent));
        assert!(check_foreign(&dir).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Release de deux fichiers, et leur contenu, comme `release::load` les rend.
    fn release_de(contenus: [&[u8]; 2]) -> (Manifest, Vec<Vec<u8>>) {
        let files = TARGETS
            .iter()
            .zip(contenus)
            .map(|(t, c)| release::File { name: t.name.into(), dest: t.dest.into(), sha256: release::sha256_hex(c) })
            .collect();
        (Manifest { version: "9.9.9".into(), files }, contenus.iter().map(|c| c.to_vec()).collect())
    }

    #[test]
    fn pose_des_octets_controles() {
        let dir = game("pose", &[]);
        // Le dossier de travail n'est pas relu : seuls les octets donnés sont écrits.
        let (m, data) = release_de([b"proxy RolloverProxyStatus", b"demarrage StartupProxyStatus"]);
        install(&dir, &m, &data).unwrap();
        assert_eq!(read(&dir, &cible(0)).unwrap(), data[0]);
        assert_eq!(read(&dir, &cible(1)).unwrap(), data[1]);
        let restes: Vec<_> = fs::read_dir(dir.join(TARGETS[0].dest)).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".bge-new-")).collect();
        assert!(restes.is_empty(), "fichiers temporaires restés");
        assert!(status(&dir, Some(&m)).iter().all(|(_, s)| *s == State::UpToDate));
        // Une release qui ne pose pas exactement nos cibles est refusée.
        assert!(install(&dir, &m, &data[..1]).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn desinstallation_retire_les_medias_poses_par_le_proxy() {
        let modinfo = b"<Mod id=\"863cf39b-8e3e-4dd9-aab1-1b4d4a66dabd\"/>";
        let mut files: Vec<(String, Vec<u8>)> =
            MEDIAS.iter().map(|r| (format!("{MEDIAS_DOSSIER}/{r}"), b"media".to_vec())).collect();
        files[0].1 = modinfo.to_vec();
        files.push((format!("{MEDIAS_DOSSIER}/Art/mien.dds"), b"joueur".to_vec()));
        let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, d)| (p.as_str(), d.as_slice())).collect();
        let dir = game("medias", &refs);
        uninstall(&dir).unwrap();
        assert!(MEDIAS.iter().all(|r| !dir.join(MEDIAS_DOSSIER).join(r).exists()));
        assert!(!dir.join(MEDIAS_DOSSIER).join("Platforms").exists());
        assert_eq!(read(&dir, "DLC/BGEPings/Art/mien.dds").unwrap(), b"joueur");
        fs::remove_dir_all(&dir).unwrap();
        // Un autre mod sous ce nom n'est pas touché.
        let dir = game("medias_autre", &[("DLC/BGEPings/BGEPings.modinfo", b"<Mod id=\"autre\"/>"), ("DLC/BGEPings/Art/TPWheel.dds", b"x")]);
        uninstall(&dir).unwrap();
        assert!(dir.join("DLC/BGEPings/Art/TPWheel.dds").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    /// Linux : un dossier du jeu en lecture seule est nommé dans l'erreur, sans `sudo`.
    #[cfg(target_os = "linux")]
    #[test]
    fn dossier_en_lecture_seule_nomme() {
        use std::os::unix::fs::PermissionsExt;
        let dir = game("lecture_seule", &[]);
        let win64 = dir.join("DLC/Expansion2/Binaries/Win64");
        fs::set_permissions(&win64, fs::Permissions::from_mode(0o555)).unwrap();
        // root écrit quand même : le test ne vérifie alors rien.
        if let Some(refused) = not_writable(&dir) {
            assert_eq!(refused, win64);
            let err = run(Action::Install, &dir, &dir).unwrap_err();
            assert!(err.contains(&win64.display().to_string()), "{err}");
        }
        fs::set_permissions(&win64, fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn dossiers_modifiables() {
        let dir = game("modifiable", &[]);
        assert_eq!(not_writable(&dir), None);
        assert!(!dir.join("DLC/Expansion2/Binaries/Win64/.bgd_test").exists(), "sonde retirée");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn administrateur_hors_du_jeu() {
        let work = std::env::temp_dir().join(format!("bgd_install_work_{}", std::process::id()));
        let faux = std::env::temp_dir().join(format!("bgd_install_faux_{}", std::process::id()));
        let _ = fs::remove_dir_all(&faux);
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&faux).unwrap();
        assert_eq!(apply_elevated("install", &work, &faux), 1);
        assert_eq!(apply_elevated("uninstall", &work, &faux), 1);
        assert!(fs::read_to_string(work.join(ERROR_FILE)).unwrap().contains(&faux.display().to_string()));
        assert_eq!(fs::read_dir(&faux).unwrap().count(), 0, "rien d'écrit hors du jeu");
        fs::remove_dir_all(&work).unwrap();
        fs::remove_dir_all(&faux).unwrap();
    }

    /// Jeu Epic Games : exe dans `Win64EOS`, pas de `Win64Steam`.
    #[cfg(not(target_os = "macos"))]
    fn jeu_epic(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let dir = game(name, &[("Base/Binaries/Win64EOS/CivilizationVI_DX12.exe", b"exe"), ("Base/Binaries/Win64EOS/CivilizationVI.exe", b"exe")]);
        fs::remove_dir_all(dir.join("Base/Binaries/Win64Steam")).unwrap();
        for (path, data) in files {
            let p = dir.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, data).unwrap();
        }
        dir
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn dossier_de_l_exe() {
        let dir = game("exe_steam", &[("Base/Binaries/Win64Steam/CivilizationVI.exe", b"exe")]);
        assert_eq!(exe_dir(&dir), "Base/Binaries/Win64Steam");
        assert!(!is_epic(&dir));
        fs::remove_dir_all(&dir).unwrap();
        let dir = jeu_epic("exe_epic", &[]);
        assert_eq!(exe_dir(&dir), "Base/Binaries/Win64EOS");
        assert!(is_epic(&dir));
        assert_eq!(TARGETS[1].path(&dir), dir.join("Base/Binaries/Win64EOS").join(noms::DEMARRAGE));
        assert_eq!(not_writable(&dir), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Epic : le proxy de démarrage va dans `Win64EOS`, sans créer `Win64Steam` ; celui que
    /// l'installeur 0.16 y avait posé est retiré avec son dossier.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn pose_dans_un_jeu_epic() {
        let (m, data) = release_de([b"proxy RolloverProxyStatus", b"demarrage StartupProxyStatus"]);
        let dir = jeu_epic("pose_epic", &[]);
        install(&dir, &m, &data).unwrap();
        assert_eq!(read(&dir, &format!("Base/Binaries/Win64EOS/{}", noms::DEMARRAGE)).unwrap(), data[1]);
        assert!(!dir.join("Base/Binaries/Win64Steam").exists(), "Win64Steam créé");
        assert!(status(&dir, Some(&m)).iter().all(|(_, s)| *s == State::UpToDate));
        fs::remove_dir_all(&dir).unwrap();

        let egare = format!("Base/Binaries/Win64Steam/{}", noms::DEMARRAGE);
        let dir = jeu_epic("egare_epic", &[(&egare, b"vieux StartupProxyStatus")]);
        install(&dir, &m, &data).unwrap();
        assert!(!dir.join("Base/Binaries/Win64Steam").exists(), "proxy égaré et son dossier retirés");
        fs::remove_dir_all(&dir).unwrap();

        // Un fichier d'un autre mod n'est pas touché.
        let dir = jeu_epic("autre_epic", &[(&egare, b"chargeur ASI")]);
        install(&dir, &m, &data).unwrap();
        assert_eq!(read(&dir, &egare).unwrap(), b"chargeur ASI");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Epic : un proxy posé à la main dans `Win64EOS` (BGE 0.9 chez un joueur) est le nôtre, mis à
    /// jour par l'installation et retiré par la désinstallation, comme le proxy égaré.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn proxy_pose_a_la_main_dans_un_jeu_epic() {
        let ici = format!("Base/Binaries/Win64EOS/{}", noms::DEMARRAGE);
        let egare = format!("Base/Binaries/Win64Steam/{}", noms::DEMARRAGE);
        let dir = jeu_epic("main_epic", &[(&ici, b"0.9.0 StartupProxyStatus"), (&egare, b"0.16 StartupProxyStatus")]);
        assert!(status(&dir, None).iter().any(|(n, s)| *n == noms::DEMARRAGE && *s == State::Installed));
        uninstall(&dir).unwrap();
        assert!(read(&dir, &ici).is_none());
        assert!(!dir.join("Base/Binaries/Win64Steam").exists());
        assert!(read(&dir, "Base/Binaries/Win64EOS/CivilizationVI.exe").is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Dossier sans exe ni dossier de l'exe : refusé, rien n'est créé.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn jeu_incomplet_refuse() {
        let dir = game("incomplet", &[]);
        fs::remove_dir_all(dir.join("Base")).unwrap();
        let (m, data) = release_de([b"proxy RolloverProxyStatus", b"demarrage StartupProxyStatus"]);
        assert!(install(&dir, &m, &data).is_err());
        assert!(!dir.join("Base").exists());
        assert!(read(&dir, &cible(0)).is_none(), "rien de posé");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn desinstallation() {
        let dir = game(
            "desinstallation",
            &[(&cible(1), b"StartupProxyStatus"), (&cible(0), b"RolloverProxyStatus")],
        );
        uninstall(&dir).unwrap();
        assert!(status(&dir, None).iter().all(|(_, s)| *s == State::Absent));
        assert!(read(&dir, "DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll").is_some());
        fs::remove_dir_all(&dir).unwrap();
    }
}
