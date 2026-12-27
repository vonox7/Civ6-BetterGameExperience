//! `charges_batisseurs`: the rating of one more charge for builders (the Pyramids), the same on every
//! machine. The rule, without an address of the game.
//!
//! The AI rates the buildings of all cities in jobs that run at the same time on several threads. The
//! effect "more charges" is worth the highest rating of the best improvement still to make, over all
//! cities of the player, and those ratings are renewed by the jobs of the other cities in that very
//! moment: a machine whose threads run in another order adds the old rating of a city where the
//! others add the new one. Seen in run 1227-202554: 102012 instead of 126076, so 4481 instead of 5538
//! for the Pyramids on the host alone. The number goes into `AI::CityBuild.m_buildingEvaluations` and
//! from there into the price of an order of the AI.
//!
//! Now the jobs use the ratings as they were before the jobs of that player started, which is what
//! the save and every machine have. On a turn that changes the best rating of a city the Pyramids
//! are rated with the one of the turn before, also in single player.

use std::collections::HashMap;

/// Best rating of an improvement still to make by city (owner, city); None: none to make.
#[derive(Default)]
pub struct Notes(Option<HashMap<(i32, i32), Option<i32>>>);

impl Notes {
    pub const fn new() -> Self {
        Notes(None)
    }

    pub fn noter(&mut self, ville: (i32, i32), note: Option<i32>) {
        self.0.get_or_insert_with(HashMap::new).insert(ville, note);
    }

    /// The highest over the cities, 0 without one; None: a city was not noted, the game must decide.
    pub fn meilleure(&self, villes: impl Iterator<Item = (i32, i32)>) -> Option<i32> {
        let mut m = 0;
        for v in villes {
            m = m.max((*self.0.as_ref()?.get(&v)?).unwrap_or(0));
        }
        Some(m)
    }
}

/// `charges` more, each worth `note` (24.8 fixed), as the game multiplies them.
pub fn valeur(charges: i32, note: i32) -> i32 {
    ((charges.wrapping_shl(8) as i64).wrapping_mul(note as u32 as i64) as u64 >> 8) as i32
}

/// A float as 24.8 fixed, as the game converts it.
pub fn fixe(x: f32) -> i32 {
    let bas = x.floor();
    ((bas as i32) << 8) | (((x - bas) * 256.0) as i32 & 0xff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes() {
        let mut n = Notes::new();
        assert_eq!(n.meilleure([(2, 1)].into_iter()), None);
        n.noter((2, 1), Some(102012));
        n.noter((2, 2), Some(54822));
        n.noter((2, 3), None);
        assert_eq!(n.meilleure([(2, 1), (2, 2), (2, 3)].into_iter()), Some(102012));
        assert_eq!(n.meilleure([(2, 3)].into_iter()), Some(0));
        assert_eq!(n.meilleure([(2, 1), (2, 4)].into_iter()), None, "a city the jobs were not started for");
        n.noter((2, 1), Some(126076));
        assert_eq!(n.meilleure([(2, 1)].into_iter()), Some(126076));
    }

    #[test]
    fn nombres() {
        assert_eq!(valeur(1, 126076), 126076);
        assert_eq!(valeur(2, 100), 200);
        assert_eq!((fixe(1.5), fixe(0.0), fixe(-0.25), fixe(3.999)), (384, 0, -64, 1023));
    }
}
