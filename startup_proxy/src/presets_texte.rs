//! Presets de Multiplayer Helper : les textes ajoutés aux scripts et ce qui ne dépend pas du
//! système. Commun à Windows (presets_mph.rs, voir son en-tête) et macOS (macos_presets.rs).

pub(crate) const SCRIPT_HOTE: &str = "hostgame.lua";
pub(crate) const SCRIPT_LOGIQUE: &str = "gamesetuplogic.lua";

/// L'écriture en dur du preset 9 dans `CheckPreset`.
pub(crate) const CS_EN_DUR: &[u8] = br#"GameConfiguration.SetValue("CITY_STATE_COUNT",12)"#;
const CS_RETIRE: &[u8] = br#"--[[ BetterGameExperience : CITY_STATE_COUNT=12 removed (presets_mph.rs) ]]"#;

pub(crate) const BLOC_EQUIPES: &str = include_str!("presets_equipes.lua");
pub(crate) const BLOC_TAILLE: &str = include_str!("presets_taille.lua");

/// Le réglage `equipes_presets` (dernière occurrence ; `on` par défaut).
pub fn equipes_actives(cfg: &str) -> bool {
    !super::salon_texte::actif_off(cfg)
        && cfg.lines().filter_map(|l| l.trim().strip_prefix("equipes_presets=")).last().map(str::trim) != Some("off")
}

/// `CheckPreset` sans le 12 en dur, ou None si la ligne n'y est pas exactement une fois (hostgame.lua
/// du jeu, autre version de MPH).
pub(crate) fn retirer_cs_en_dur(src: &[u8]) -> Option<Vec<u8>> {
    let mut trouves = src.windows(CS_EN_DUR.len()).enumerate().filter(|(_, w)| *w == CS_EN_DUR).map(|(i, _)| i);
    let i = trouves.next()?;
    if trouves.next().is_some() {
        return None;
    }
    let mut out = src[..i].to_vec();
    out.extend_from_slice(CS_RETIRE);
    out.extend_from_slice(&src[i + CS_EN_DUR.len()..]);
    Some(out)
}

/// `src`, une fin de ligne, `cale` (texte Lua posé devant le bloc, vide sous Windows) puis `bloc`.
pub(crate) fn ajouter(src: &[u8], cale: &str, bloc: &str) -> Vec<u8> {
    let mut out = src.to_vec();
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(cale.as_bytes());
    out.extend_from_slice(bloc.as_bytes());
    out
}

/// Le HostGame.lua de MPH sans le 12 en dur, et si la ligne y était. None pour un autre
/// HostGame.lua (celui du jeu n'a pas de presets).
pub(crate) fn hostgame_corrige(src: &[u8]) -> Option<(Vec<u8>, bool)> {
    if !src.windows(b"MPH_PRESET".len()).any(|w| w == b"MPH_PRESET") {
        return None;
    }
    Some(match retirer_cs_en_dur(src) {
        Some(corrige) => (corrige, true),
        None => (src.to_vec(), false),
    })
}

/// Journal quand la ligne du 12 n'est pas dans le HostGame.lua de MPH.
pub(crate) const CS_INTROUVABLE: &str = "presets : CITY_STATE_COUNT=12 introuvable dans CheckPreset (autre version de MPH), laissé tel quel";

#[cfg(test)]
mod tests {
    use super::*;

    const MPH: &str = r"C:\Program Files (x86)\Steam\steamapps\workshop\content\289070\3307282026\ui";

    #[test]
    fn reglage() {
        assert!(equipes_actives(""));
        assert!(!equipes_actives("equipes_presets=off\n"));
        assert!(equipes_actives("equipes_presets=off\nequipes_presets=on\n"), "la dernière occurrence compte");
        assert!(!equipes_actives("actif=off\n"), "interrupteur général");
    }

    #[test]
    fn douze_retire() {
        let src = b"if currentPreset == 9 then\r\n\t\t\tGameConfiguration.SetValue(\"CITY_STATE_COUNT\",12)\r\n\t\tend";
        let out = retirer_cs_en_dur(src).unwrap();
        assert!(!out.windows(CS_EN_DUR.len()).any(|w| w == CS_EN_DUR));
        assert!(out.ends_with(b"]]\r\n\t\tend"));
        assert!(retirer_cs_en_dur(b"x = 1").is_none());
        assert!(retirer_cs_en_dur(&[&src[..], &src[..]].concat()).is_none(), "deux fois : autre version, rien");
        assert!(hostgame_corrige(b"function OnShow() end").is_none(), "HostGame.lua du jeu : intact");
        let mph = b"MPH_PRESET\r\nGameConfiguration.SetValue(\"CITY_STATE_COUNT\",12)";
        assert!(hostgame_corrige(mph).is_some_and(|(_, trouve)| trouve));
        assert!(hostgame_corrige(b"MPH_PRESET").is_some_and(|(t, trouve)| !trouve && t == b"MPH_PRESET"));
        assert!(ajouter(b"a", "c", "b") == b"a\r\ncb");
        // Le HostGame.lua installé de MPH : la ligne y est une seule fois.
        if let Ok(f) = std::fs::read(format!(r"{MPH}\hostgame.lua")) {
            assert!(retirer_cs_en_dur(&f).is_some());
        }
        if let Ok(f) = std::fs::read(format!(r"{MPH}\gamesetuplogic.lua")) {
            assert!(String::from_utf8_lossy(&f).contains("function MapSize_ValueChanged(p)"));
        }
    }
}
