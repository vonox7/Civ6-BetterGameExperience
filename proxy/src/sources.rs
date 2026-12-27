//! Fixes at the source of a sync difference: a machine that loads the game (a rejoin) must end up
//! with what the machines in play have, instead of the host sending the difference again. The rules
//! and names shared by the GameCore proxy and the startup proxy, without an address of the game.
//!
//! **POL, and only among equals.** Each fix changes what a loaded game holds, so all machines must
//! run the same ones. `pol::actifs()` guards that: it is on only when all humans announce the same
//! version, and a machine with one of these fixes announces `<version>+s<bits>` (`suffixe`). A
//! machine without them (Windows, where they are not ported, or with one switched off) announces
//! something else, so the POL fixes, these included, are off for the whole match.
//!
//! **Windows.** Not ported. Known there (partie_chargee.rs, relecture.rs): post-load pass
//! `18063def0`, improvement setter `18035de10` and getter `18035b4a0`, reset of an analyzer
//! `180411781`. Missing: route setter and getter, the function that makes or removes a route, the
//! event of a removed improvement.

/// (setting, bit): each on unless `<setting>=off`, the last line counts.
pub const ANALYSEURS: (&str, u32) = ("analyseurs_charges", 1);
pub const ROUTES: (&str, u32) = ("routes_memorisees", 2);
pub const COUCHE_COMMUNE: (&str, u32) = ("couche_commune", 4);

const TOUS: &[(&str, u32)] = &[ANALYSEURS, ROUTES, COUCHE_COMMUNE];

/// No improvement, no route.
#[allow(dead_code)]
pub const RIEN: i32 = -1;

/// The game writes an improvement or a route that is made into the shared layer, but not that one
/// is gone; a loaded game builds the layer from the map, where it is gone. True: write `RIEN`.
#[allow(dead_code)]
pub fn a_effacer(avant: i32, apres: i32) -> bool {
    avant != RIEN && apres == RIEN
}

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

/// The fixes the settings ask for.
pub fn demandes(cfg: &str) -> u32 {
    TOUS.iter().filter(|(nom, _)| demande(cfg, nom)).map(|(_, bit)| bit).sum()
}

/// What follows the version in the lobby; nothing without a fix, like a machine that has none.
#[allow(dead_code)]
pub fn suffixe(bits: u32) -> String {
    if bits == 0 { String::new() } else { format!("+s{bits}") }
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
    fn reglages_et_suffixe() {
        let tous = demandes("");
        assert_eq!(tous, TOUS.iter().map(|t| t.1).sum::<u32>());
        assert_eq!(TOUS.iter().fold(0, |b, t| b | t.1), tous, "a bit each");
        for (nom, bit) in TOUS {
            assert_eq!(demandes(&format!("{nom}=on\n {nom}=off \n")), tous & !bit);
            assert_eq!(demandes(&format!("{nom}=off\n{nom}=on\n")), tous);
        }
        assert_eq!(suffixe(0), "");
        assert_eq!(suffixe(3), "+s3");
    }
}
