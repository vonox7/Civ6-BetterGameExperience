//! Fixes at the source of a sync difference: a machine that loads the game (a rejoin) must end up
//! with what the machines in play have, instead of the host sending the difference again. The rules
//! and names shared by the GameCore proxy and the startup proxy, without an address of the game.
//!
//! **Only the fixes every machine has.** Each fix changes what a loaded game holds, so all machines
//! must run the same ones. In the lobby (startup_proxy/src/salon.lua) each machine announces the bits
//! it can apply, the host writes the bits common to all humans into its verdict, and only those are
//! in service (`pol::sources`), only while the POL fixes are. A machine that announces none (an
//! older build, a fix not ported there or switched off) keeps that fix off for everybody, and the
//! other POL fixes on.
//!
//! **Only with more than one human in a network game.** One machine has nothing to be equal with, and
//! some fixes change what the AI computes: single player, hotseat and a lobby of one get none.
//!
//! **Windows** (never run): `analyseurs_charges` is in relecture.rs, whose sites are known. The other
//! five are not announced there (`PORTES`). What they need of GameCore_XP2 1.0.12.72:
//! - `interdiction_recolte`: the function that adds an entry to `Player.m_aChopBehaviors` (player,
//!   feature, ban, yield, amount), called by the effects EFFECT_ADJUST_PLAYER_BAN_CHOP and
//!   EFFECT_ADJUST_PLAYER_ADD_CHOP_YIELD; first to check that the PC compiler also skips yield and
//!   amount for a ban;
//! - `charges_batisseurs`: the effect `AdjustUnitChargesEffect`, the job that rates the buildings of a
//!   tile, the two functions that prepare a city before its jobs, the tile of the best improvement,
//!   its rating, the value over the turns (sites of macOS in charges_batisseurs_mac.rs); the rule is
//!   in charges_batisseurs.rs;
//! - `accord_essai`: the function that treats a deal (action, from, to, deal, only here), the one that
//!   adds a city to `AI::Targets.m_knowledgeBase` or renews it, and the one that frees an entry; the
//!   rule is in accord_essai.rs, its layout of an entry to be checked in the PC build;
//! - `routes_memorisees`: the setter and the getter of a player's remembered route
//!   (`Map::Player::Visibility::Manager::SetRevealedRouteType` and `GetRevealedRouteType`, next to
//!   the ones of the improvements, `18035de10` and `18035b4a0`); the pass is known (`18063def0`);
//! - `couche_commune`: that route setter, the event of a removed improvement (called by
//!   `Map::Improvement::Builder::SetImprovementType` once the tile is empty), the function that sets
//!   the route of a tile, the visibility manager in the map, and in a tile the improvement, the
//!   route, the column and the row.
//! The writers can be found by the display messages they send: 0x5d0f4014 and 0x33d8725a (route),
//! 0xe5b20b82 and 0xf391d7b3 (improvement), 0xb1a27578 (improvement removed), 0xc197426a (route
//! removed).

/// (setting, bit): each on unless `<setting>=off`, the last line counts.
pub const ANALYSEURS: (&str, u32) = ("analyseurs_charges", 1);
pub const ROUTES: (&str, u32) = ("routes_memorisees", 2);
pub const COUCHE_COMMUNE: (&str, u32) = ("couche_commune", 4);
pub const INTERDICTION: (&str, u32) = ("interdiction_recolte", 8);
pub const CHARGES: (&str, u32) = ("charges_batisseurs", 16);
pub const ACCORD: (&str, u32) = ("accord_essai", 32);

const TOUS: &[(&str, u32)] = &[ANALYSEURS, ROUTES, COUCHE_COMMUNE, INTERDICTION, CHARGES, ACCORD];

/// No improvement, no route.
#[allow(dead_code)]
pub const RIEN: i32 = -1;

/// The game writes an improvement or a route that is made into the shared layer, but not that one
/// is gone; a loaded game builds the layer from the map, where it is gone. True: write `RIEN`.
#[allow(dead_code)]
pub fn a_effacer(avant: i32, apres: i32) -> bool {
    avant != RIEN && apres == RIEN
}

/// The fixes this platform has the sites for.
pub const PORTES: u32 = if cfg!(windows) { ANALYSEURS.1 } else { ANALYSEURS.1 | ROUTES.1 | COUCHE_COMMUNE.1 | INTERDICTION.1 | CHARGES.1 | ACCORD.1 };

/// The layer all players share in the visibility manager, next to one per player.
#[allow(dead_code)]
pub const COMMUNE: i32 = 1000;

/// What a player remembers of a tile and the post-load pass overwrote with the map: (player, tile,
/// old value). The pass writes one tile after the other and reads the local player back for the
/// display, so a write stays until the pass comes to another tile.
#[allow(dead_code)]
#[derive(Default)]
pub struct Attente(Vec<(i32, u32, i32)>);

#[allow(dead_code)]
impl Attente {
    pub const fn new() -> Self {
        Attente(Vec::new())
    }

    /// Before a write to `tile` (None: the pass is over): the writes to undo now.
    pub fn a_defaire(&mut self, tile: Option<u32>) -> Vec<(i32, u32, i32)> {
        if self.0.first().map(|p| p.1) == tile { Vec::new() } else { std::mem::take(&mut self.0) }
    }

    /// `player`'s memory of `tile` was `old` and the pass changed it. The shared layer follows the
    /// map: it stays.
    pub fn noter(&mut self, player: i32, tile: u32, old: i32) {
        if player != COMMUNE {
            self.0.push((player, tile, old));
        }
    }
}

fn demande(cfg: &str, nom: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix(nom)?.strip_prefix('=')).last().map(str::trim) != Some("off")
}

/// The fixes of this platform that the settings ask for.
pub fn demandes(cfg: &str) -> u32 {
    TOUS.iter().filter(|(nom, _)| demande(cfg, nom)).map(|(_, bit)| bit).sum::<u32>() & PORTES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn couche_commune() {
        assert!(a_effacer(3, RIEN));
        assert!(!a_effacer(RIEN, RIEN) && !a_effacer(RIEN, 3) && !a_effacer(3, 4));
    }

    #[test]
    fn memoire_des_joueurs() {
        let mut a = Attente::new();
        assert!(a.a_defaire(Some(5)).is_empty());
        a.noter(0, 5, -1);
        a.noter(8, 5, 2);
        a.noter(COMMUNE, 5, -1);
        assert!(a.a_defaire(Some(5)).is_empty(), "same tile: the display still reads it");
        assert_eq!(a.a_defaire(Some(6)), [(0, 5, -1), (8, 5, 2)]);
        a.noter(1, 6, 3);
        assert_eq!(a.a_defaire(None), [(1, 6, 3)]);
        assert!(a.a_defaire(None).is_empty());
    }

    #[test]
    fn reglages() {
        let tous = demandes("");
        assert_eq!(tous, PORTES);
        assert_eq!(TOUS.iter().fold(0, |b, t| b + t.1), 63, "a bit each");
        for (nom, bit) in TOUS {
            assert_eq!(demandes(&format!("{nom}=on\n {nom}=off \n")), tous & !bit);
            assert_eq!(demandes(&format!("{nom}=off\n{nom}=on\n")), tous);
        }
    }
}
