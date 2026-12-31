//! Bits des correctifs POL baissés pour un nouveau venu, hôte sous macOS : le pendant de
//! `baisse_bits.rs` (voir son en-tête), avec ses règles (`baisse_bits_regle.rs`) et ses lignes de
//! journal. Aucune adresse à lui : la fin d'un contrôle vient de macos_sync_notes.rs, le tour de
//! macos_resynchro_volume.rs, le rechargement de tout le monde de macos_reload.rs, et chaque machine
//! relit les bits à l'écran de chargement (`chargement.lua`, macos_pol.rs).
//!
//! Le gestionnaire des contrôles non accroché (macos_sync_notes.rs non posé), la native n'est pas donnée
//! à `partie.lua` : le verdict n'est pas baissé, l'hôte le note au journal. En x86_64, un Mac n'a de
//! bits qu'avec `macos_essai=on` (version.rs) : sans lui, son verdict d'hôte est 0, rien à baisser.

use super::journal::log;
use super::options::{lire, rendre, LuaCFn};
use super::reload::{self, PEUT_LANCER as CAN_START, VERSIONS_MELEES as MIXED_VERSIONS};
use std::ffi::{c_int, c_void};

#[path = "baisse_bits_regle.rs"]
mod regle;
pub use regle::{nouvelle_partie, rechargement_lance};

/// `Civ6Proxy_MacBaisserBitsPol()` → `1` si l'hôte fera recharger tout le monde pour baisser les bits
/// des correctifs POL, `0` s'il ne le peut pas (`reload_all` coupé ou non posé, correctifs POL coupés).
unsafe extern "C-unwind" fn lua_baisser(l: *mut c_void) -> c_int {
    let oui = reload::hote_pret(&lire().unwrap_or_default()) && super::pol::BgdPolActifs() != 0;
    if oui {
        regle::demander();
    }
    rendre(l, if oui { "1" } else { "0" })
}

/// Fin d'un contrôle de fin de tour traité par l'hôte (macos_sync_notes.rs), pour `joueur`.
pub fn apres_controle(joueur: i32) {
    let tour = super::resynchro_volume::turn();
    regle::apres_controle(tour, || unsafe { reload::etat_pour(tour, joueur) }, || unsafe { reload::lancer_pour(tour, joueur) });
}

/// Native de `partie.lua`, et sa cale : le bloc attend un nombre.
pub(crate) const NATIVES_PARTIE: [(LuaCFn, &str); 1] = [(lua_baisser, "Civ6Proxy_MacBaisserBitsPol\0")];
/// La cale, vide si rien ne lancerait le rechargement que `partie.lua` annonce.
pub(crate) fn cale_partie() -> &'static str {
    if super::sync_notes::installed() { CALE_PARTIE } else { "" }
}
pub(crate) const CALE_PARTIE: &str = r#"
-- macOS : natives à une seule chaîne (startup_proxy/src/macos_baisse_bits.rs).
if Civ6Proxy_MacBaisserBitsPol ~= nil then
	Civ6Proxy_BaisserBitsPol = function() return tonumber(Civ6Proxy_MacBaisserBitsPol()) or 0; end
end
"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// Les deux états que la règle reconnaît, par leurs valeurs (celles que `partie.lua` lit aussi).
    #[test]
    fn etats_de_reload_all() {
        assert_eq!((CAN_START, MIXED_VERSIONS), (1, 5));
    }

    /// Sans gestionnaire accroché, `partie.lua` ne voit pas la native et ne baisse pas le verdict.
    #[test]
    fn pas_de_cale_sans_accroche() {
        assert_eq!(cale_partie().is_empty(), !super::super::sync_notes::installed());
        assert!(CALE_PARTIE.contains("Civ6Proxy_BaisserBitsPol = function"));
    }
}
