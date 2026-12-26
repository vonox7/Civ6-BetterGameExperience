//! Dossier de Civilization VI : bibliothèques Steam, installations d'Epic Games, ou chemin de la
//! commande de lancement.

use std::fs;
use std::path::{Path, PathBuf};

use crate::win;

/// Un dossier est celui du jeu s'il contient le GameCore de Gathering Storm.
pub fn is_game_dir(dir: &Path) -> bool {
    dir.join("DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll").is_file()
}

/// Le jeu, sur Steam d'abord, puis sur Epic Games. Avec les deux, c'est le jeu Steam : l'autre se
/// désigne par `--game-dir`.
pub fn find() -> Option<PathBuf> {
    find_steam().or_else(find_epic)
}

/// Le jeu, dans l'une des bibliothèques Steam (`steamapps/libraryfolders.vdf`).
fn find_steam() -> Option<PathBuf> {
    let steam = win::steam_path()?;
    let mut libraries = vec![steam.clone()];
    if let Ok(vdf) = fs::read_to_string(steam.join("steamapps\\libraryfolders.vdf")) {
        for line in vdf.lines() {
            // "path"		"D:\\SteamLibrary"
            let mut parts = line.split('"').filter(|p| !p.trim().is_empty());
            if parts.next() == Some("path") {
                if let Some(path) = parts.next() {
                    libraries.push(PathBuf::from(path.replace("\\\\", "\\")));
                }
            }
        }
    }
    libraries
        .into_iter()
        .map(|lib| lib.join("steamapps\\common\\Sid Meier's Civilization VI"))
        .find(|dir| is_game_dir(dir))
}

/// Le jeu, installé par Epic Games : un dossier d'installation listé par le lanceur d'Epic qui est
/// celui du jeu. Les manifestes `.item` d'abord (`InstallLocation`), puis `LauncherInstalled.dat`,
/// sous `%ProgramData%` (analyses/epic).
fn find_epic() -> Option<PathBuf> {
    let data = PathBuf::from(std::env::var_os("ProgramData")?).join("Epic");
    let mut texts: Vec<String> = fs::read_dir(data.join("EpicGamesLauncher\\Data\\Manifests"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("item")))
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .collect();
    texts.extend(fs::read_to_string(data.join("UnrealEngineLauncher\\LauncherInstalled.dat")).ok());
    texts.iter().flat_map(|t| epic_locations(t)).find(|dir| is_game_dir(dir))
}

/// Catalogue de Civilization VI chez Epic Games (`CatalogNamespace`, `NamespaceId`).
const EPIC_NAMESPACE: &str = "cd14dcaa4f3443f19f7169a980559c62";

/// Dossiers d'installation de Civilization VI dans un manifeste `.item` ou dans
/// `LauncherInstalled.dat` (liste `InstallationList`), JSON avec ou sans BOM.
fn epic_locations(text: &str) -> Vec<PathBuf> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) else { return Vec::new() };
    let items = match json.get("InstallationList").and_then(|l| l.as_array()) {
        Some(list) => list.iter().collect(),
        None => vec![&json],
    };
    items
        .into_iter()
        .filter(|i| {
            ["CatalogNamespace", "NamespaceId"].iter().any(|k| i.get(k).and_then(|v| v.as_str()) == Some(EPIC_NAMESPACE))
        })
        .filter_map(|i| i.get("InstallLocation")?.as_str().map(PathBuf::from))
        .collect()
}

/// Le jeu, parmi les dossiers parents de l'exe que Steam lance (`%command%`).
pub fn from_command(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().find(|dir| is_game_dir(dir)).map(Path::to_path_buf)
}

/// Civilization VI tourne avec BetterGameExperience : son proxy de démarrage garde le mutex
/// `noms::MUTEX_JEU`. Un jeu sans le proxy n'a rien de BetterGameExperience chargé, l'installer est
/// sans risque ; un proxy d'avant la v0.17 ne crée pas ce mutex : l'installation attend alors que
/// ses fichiers se libèrent (install.rs, `wait_unlocked`).
pub fn running() -> bool {
    win::mutex_exists(crate::noms::MUTEX_JEU)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les fichiers du lanceur d'Epic relevés chez un joueur (binaires_jeu/1.0.12.54/epic_launcher),
    /// absents du dépôt : test sauté sans eux.
    #[test]
    fn dossiers_d_installation_epic() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../binaires_jeu/1.0.12.54/epic_launcher");
        let attendu = PathBuf::from(r"C:\Program Files\Epic Games\SidMeiersCivilizationVI");
        let Ok(item) = fs::read_to_string(dir.join("8B3CBEB545F538D48A5806BC268ED1CF.item")) else { return };
        assert_eq!(epic_locations(&item), vec![attendu.clone()]);
        let dat = fs::read_to_string(dir.join("LauncherInstalled.dat")).unwrap();
        let lieux = epic_locations(&dat);
        assert!(!lieux.is_empty() && lieux.iter().all(|l| *l == attendu), "{lieux:?}");
    }

    #[test]
    fn autres_jeux_epic_ignores() {
        let autre = r#"{"InstallationList":[{"InstallLocation":"D:\\Jeux\\Autre","NamespaceId":"abc","AppName":"X"}]}"#;
        assert!(epic_locations(autre).is_empty());
        assert!(epic_locations("pas du JSON").is_empty());
        let item = "\u{feff}{\"CatalogNamespace\":\"cd14dcaa4f3443f19f7169a980559c62\",\"InstallLocation\":\"E:\\\\Civ\"}";
        assert_eq!(epic_locations(item), vec![PathBuf::from(r"E:\Civ")]);
    }
}
