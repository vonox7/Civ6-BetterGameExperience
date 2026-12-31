//! Hôte seulement : un humain de cette version rejoint une partie en cours sans tous les bits des
//! correctifs POL du verdict (un Mac qui ne les pose pas tous). Sa machine calcule sans ceux-là : sa
//! partie se désynchroniserait à chaque tour. Les baisser pour tous demande de le faire au même point
//! de la simulation sur chaque machine : ce point est un rechargement de tout le monde (`reload_all`).
//!
//! `partie.lua` baisse le verdict des bits, le diffuse, puis appelle `Civ6Proxy_BaisserBitsPol()`.
//! L'hôte fait recharger tout le monde au prochain contrôle de fin de tour qu'il traite
//! (`sync_notes`). Chaque machine relit les bits à l'écran de chargement (`chargement.lua`), avant que
//! la partie soit lue : toutes repartent de la même copie, avec les mêmes bits. Les autres correctifs
//! POL restent actifs.
//!
//! Pas tant qu'un joueur d'une autre version de BGE est connecté : le rechargement de tout le monde de
//! la 0.15.0 peut oublier la vérification de la partie chargée, et l'hôte l'attendrait jusqu'au départ
//! de ce joueur. `partie.lua` le note alors seulement au journal.
//!
//! Les bits baissent au premier rechargement de tout le monde lancé après la décision, quel que soit
//! son chemin (objets d'un seul côté, volume, ou celui-ci). Tant qu'il ne peut pas partir (hors du
//! tour de synchro, d'autres joueurs encore en chargement, rechargements du tour épuisés), chaque
//! contrôle suivant réessaie. Sans `reload_all` sur l'hôte, rien n'est demandé. Une partie chargée
//! oublie la demande.
//!
//! Règles communes avec macOS (`macos_baisse_bits.rs`) : `baisse_bits_regle.rs`.

use crate::log;
use crate::reload_all::{CAN_START, MIXED_VERSIONS};
use std::ffi::c_void;

#[path = "baisse_bits_regle.rs"]
mod regle;
pub use regle::{nouvelle_partie, rechargement_lance};

/// `Civ6Proxy_BaisserBitsPol()` → 1 si l'hôte fera recharger tout le monde pour baisser les bits des
/// correctifs POL, 0 s'il ne le peut pas (`reload_all` coupé ou non posé, correctifs POL coupés).
pub(crate) unsafe extern "C-unwind" fn lua_baisser(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    let oui = crate::reload_all::host_ready(&cfg) && crate::salon::pol_actifs();
    if oui {
        regle::demander();
    }
    (h.push_integer)(l, oui as i32);
    1
}

/// Fin d'un contrôle de fin de tour traité par l'hôte (`sync_notes`), pour `joueur`.
pub fn apres_controle(joueur: i32) {
    let tour = crate::resynchro_volume::tour();
    regle::apres_controle(tour, || unsafe { crate::reload_all::state_for(tour, joueur) }, || unsafe { crate::reload_all::start_for(tour, joueur) });
}
