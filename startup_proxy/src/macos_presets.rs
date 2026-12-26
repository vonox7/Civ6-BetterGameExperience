//! Presets de Multiplayer Helper sous macOS, le pendant de presets_mph.rs (voir son en-tête). Les
//! textes sont communs (presets_texte.rs) : `presets_equipes.lua` à la fin du HostGame.lua de MPH,
//! `presets_taille.lua` à la fin de GameSetupLogic.lua. Les natives rendent une seule chaîne
//! (macos_options.rs dit pourquoi) : une cale Lua devant le bloc des équipes rend
//! `Civ6Proxy_EquipesPresets()` en nombre.

use super::journal::log;
use super::options::{lire, publier, rendre, LuaCFn};
use super::presets_texte::{ajouter, equipes_actives, hostgame_corrige, BLOC_EQUIPES, BLOC_TAILLE, CS_INTROUVABLE};
use std::ffi::{c_int, c_void};

pub(crate) use super::presets_texte::{SCRIPT_HOTE, SCRIPT_LOGIQUE};

/// `Civ6Proxy_MacEquipesPresets()` → `1` si l'hôte pose les équipes des presets d'équipe, sinon `0`.
/// Relu à chaque appel : le réglage prend effet sans redémarrer.
unsafe extern "C-unwind" fn equipes(l: *mut c_void) -> c_int {
    rendre(l, if equipes_actives(&lire().unwrap_or_default()) { "1" } else { "0" })
}

const NATIVES: [(LuaCFn, &str); 2] = [(equipes, "Civ6Proxy_MacEquipesPresets\0"), (super::salon::journal, "Civ6Proxy_Journal\0")];
const NATIVES_TAILLE: [(LuaCFn, &str); 1] = [(super::salon::journal, "Civ6Proxy_Journal\0")];

const CALE: &str = r#"
-- macOS : natives à une seule chaîne (startup_proxy/src/macos_presets.rs).
if Civ6Proxy_MacEquipesPresets ~= nil then
	Civ6Proxy_EquipesPresets = function() return tonumber(Civ6Proxy_MacEquipesPresets()) or 0; end
end
"#;

/// Le HostGame.lua de MPH sans le 12 en dur et avec le bloc des équipes ; None pour celui du jeu.
/// Natives non posées : seul le 12 est retiré (sans `Civ6Proxy_EquipesPresets`, le bloc ne fait rien).
pub unsafe fn hostgame_lua(l: *mut c_void, src: &[u8]) -> Option<Vec<u8>> {
    let (corrige, trouve) = hostgame_corrige(src)?;
    if !trouve {
        log(CS_INTROUVABLE);
    }
    if !publier(l, &NATIVES) {
        log("presets : natives non posées, pas d'équipes automatiques");
        return Some(corrige);
    }
    Some(ajouter(&corrige, CALE, BLOC_EQUIPES))
}

/// GameSetupLogic.lua suivi du bloc qui garde le nombre de cités-États quand la taille ne change
/// pas (`Civ6Proxy_Journal` seulement pour le journal : le bloc s'en passe).
pub unsafe fn gamesetuplogic_lua(l: *mut c_void, src: &[u8]) -> Vec<u8> {
    publier(l, &NATIVES_TAILLE);
    ajouter(src, "", BLOC_TAILLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque native qu'attend un bloc est posée ou rendue par la cale, et chaque native posée sert.
    #[test]
    fn natives_et_cale() {
        for (natives, cale, bloc) in [(&NATIVES[..], CALE, BLOC_EQUIPES), (&NATIVES_TAILLE[..], "", BLOC_TAILLE)] {
            let posees: Vec<&str> = natives.iter().map(|(_, n)| n.trim_end_matches('\0')).collect();
            for (i, _) in bloc.match_indices("Civ6Proxy_") {
                let nom: String = bloc[i..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                assert!(posees.contains(&nom.as_str()) || cale.contains(&format!("{nom} = function")), "{nom} attendue mais ni posée ni rendue");
            }
            for n in &posees {
                assert!(bloc.contains(n) || cale.contains(n), "{n} posée mais pas utilisée");
            }
        }
    }

    #[test]
    fn cale_devant_le_bloc() {
        let t = String::from_utf8(ajouter(b"MPH_PRESET", CALE, BLOC_EQUIPES)).unwrap();
        assert!(t.find("Civ6Proxy_EquipesPresets = function").unwrap() < t.find("(function()").unwrap());
    }
}
