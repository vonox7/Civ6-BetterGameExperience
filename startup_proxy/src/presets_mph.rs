//! Presets de Multiplayer Helper (MPH, Workshop 3307282026) : correctifs et équipes automatiques.
//! Voir analyses/lobby/README.md, L2 et L2b.
//!
//! - `hostgame.lua` (celui de MPH) : `CheckPreset` écrit en dur `CITY_STATE_COUNT = 12` pour
//!   « PPL Team » (preset 9). Hors de l'intervalle de la taille de carte (Duel 0-6, Tiny 0-10), le
//!   nombre retombe à 0 au rafraîchissement suivant ; sinon il écrase le choix de l'hôte, et chez un
//!   client qui rejoint il diverge en silence. La ligne est retirée : le nombre suit le défaut de la
//!   taille de carte (Small depuis option_partie.lua). Le même fichier reçoit `presets_equipes.lua` :
//!   équipes des emplacements posées par l'hôte pour les presets d'équipe (réglage
//!   `equipes_presets`).
//! - `gamesetuplogic.lua` (du jeu ou de MPH) : `MapSize_ValueChanged` remet le nombre de
//!   cités-États au défaut de la taille à chaque appel, y compris quand la taille n'a pas changé et
//!   que seuls les bornes de `MapConfiguration` sont à resynchroniser (ouverture du salon). Le
//!   nombre choisi par l'hôte est alors perdu. `presets_taille.lua` le garde dans ce cas.
//!
//! Les lignes des presets PPL (taille, niveau de la mer, carte, Goody Huts) sont corrigées dans la
//! base de configuration par option_partie.lua.

use crate::log;
use std::ffi::c_void;

pub(crate) use crate::presets_texte::{equipes_actives, SCRIPT_HOTE, SCRIPT_LOGIQUE};
use crate::presets_texte::{ajouter, hostgame_corrige, BLOC_EQUIPES, BLOC_TAILLE, CS_INTROUVABLE};

const NATIVES: crate::options::Natives = &[
    (lua_equipes, b"Civ6Proxy_EquipesPresets\0"),
    (crate::salon::lua_log, b"Civ6Proxy_Journal\0"),
];
const NATIVES_TAILLE: crate::options::Natives = &[(crate::salon::lua_log, b"Civ6Proxy_Journal\0")];

/// `Civ6Proxy_EquipesPresets()` → 1 si l'hôte pose les équipes des presets d'équipe, 0 sinon. Relu
/// à chaque appel : le réglage prend effet sans redémarrer.
unsafe extern "C-unwind" fn lua_equipes(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    (h.push_integer)(l, equipes_actives(&cfg) as i32);
    1
}

/// HostGame.lua de MPH : sans le 12 en dur, suivi du bloc des équipes. None pour un autre
/// HostGame.lua (celui du jeu n'a pas de presets).
pub(crate) fn patch_hostgame(src: &[u8]) -> Option<Vec<u8>> {
    let (corrige, trouve) = hostgame_corrige(src)?;
    if !trouve {
        log(CS_INTROUVABLE);
    }
    Some(ajouter(&corrige, "", BLOC_EQUIPES))
}

pub(crate) unsafe fn prepare_hostgame(l: *mut c_void, src: &[u8]) -> Option<Vec<u8>> {
    let text = patch_hostgame(src)?;
    crate::options::publish_natives(l, NATIVES, "presets");
    Some(text)
}

/// GameSetupLogic.lua suivi du bloc qui garde le nombre de cités-États quand la taille ne change pas.
pub(crate) fn patch_gamesetuplogic(src: &[u8]) -> Vec<u8> {
    ajouter(src, "", BLOC_TAILLE)
}

pub(crate) unsafe fn prepare_gamesetuplogic(l: *mut c_void, src: &[u8]) -> Vec<u8> {
    crate::options::publish_natives(l, NATIVES_TAILLE, "presets");
    patch_gamesetuplogic(src)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocs_ajoutes() {
        let src = b"MPH_PRESET\r\nGameConfiguration.SetValue(\"CITY_STATE_COUNT\",12)";
        assert!(patch_hostgame(src).unwrap().ends_with(BLOC_EQUIPES.as_bytes()));
        assert!(patch_hostgame(b"function OnShow() end").is_none(), "HostGame.lua du jeu : intact");
        assert!(patch_gamesetuplogic(b"x").ends_with(BLOC_TAILLE.as_bytes()));
    }

    #[test]
    fn natives_utilisees() {
        for (natives, bloc) in [(NATIVES, BLOC_EQUIPES), (NATIVES_TAILLE, BLOC_TAILLE)] {
            for &(_, name) in natives {
                let name = std::str::from_utf8(&name[..name.len() - 1]).unwrap();
                assert!(bloc.contains(name), "{name} posée mais pas utilisée");
            }
            for (i, _) in bloc.match_indices("Civ6Proxy_") {
                let nom: String = bloc[i..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                assert!(natives.iter().any(|&(_, n)| &n[..n.len() - 1] == nom.as_bytes()), "{nom} utilisée mais pas posée");
            }
        }
    }
}
