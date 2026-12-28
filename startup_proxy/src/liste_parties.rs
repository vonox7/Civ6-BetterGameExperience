//! Liste des parties en ligne : un seul affichage par image, au lieu d'un par partie reçue (voir
//! liste_parties.lua).

pub const SCRIPT: &str = "lobby.lua";

const BLOC: &str = include_str!("liste_parties.lua");

pub fn patch_lua(src: &[u8]) -> Vec<u8> {
    super::presets_texte::ajouter(src, "", BLOC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloc_ajoute_a_la_fin() {
        assert_eq!(super::super::options_texte::script_name("/x/Base/Assets/UI/FrontEnd/Multiplayer/Lobby.lua"), SCRIPT);
        let src = b"Initialize();";
        let out = patch_lua(src);
        assert!(out.starts_with(b"Initialize();\r\n"), "script du jeu intact, bloc sur sa propre ligne");
        assert!(out.ends_with(BLOC.as_bytes()));
        assert_eq!(out.len(), src.len() + 2 + BLOC.len());
    }
}
