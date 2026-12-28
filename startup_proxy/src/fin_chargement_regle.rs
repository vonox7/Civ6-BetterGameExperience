//! Règles communes de `fin_chargement.rs` (Windows) et `macos_chargement.rs` (macOS) : quand la pause
//! entre les ticks de l'écran de chargement est levée, et quand elle revient.

use std::time::{Duration, Instant};

/// Durée maximale sans pause par chargement. Le rechargement d'une petite carte cuit en 0,09 à
/// 0,21 s sans pause (80 étapes) ; une grande carte en demande environ deux fois plus.
pub const PLAFOND: Duration = Duration::from_secs(3);
/// Sans détour de `::Begin()`, un appel après ce silence ouvre la fenêtre d'un nouveau chargement
/// (les étapes se suivent à chaque image).
pub const NOUVEAU_CHARGEMENT: Duration = Duration::from_secs(2);

/// Pourquoi l'intervalle a été remis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fin {
    /// `WorldView_PostLoadUpdate` n'a plus rien à cuire.
    Cuit,
    /// [`PLAFOND`] atteint.
    Plafond,
}

/// La fenêtre sans pause d'un chargement.
#[derive(Clone, Copy, Debug)]
pub struct Fenetre {
    /// Valeur trouvée dans la globale (`LoadGameTickIntervalInMS`), remise à la fin.
    sauve: u32,
    pub debut: Instant,
    pub dernier: Instant,
    /// `vsync::debuts()` à l'ouverture.
    generation: Option<u64>,
    pub pas: u32,
    fini: bool,
}

/// Avant un appel : la valeur à écrire dans la globale (`None` : n'y rien écrire).
pub fn avant(f: &mut Option<Fenetre>, actuel: u32, generation: Option<u64>, t: Instant) -> Option<u32> {
    let nouveau = match f {
        None => true,
        Some(x) => generation != x.generation || t.saturating_duration_since(x.dernier) > NOUVEAU_CHARGEMENT,
    };
    if nouveau {
        // 0 trouvé : soit `LoadGameTickIntervalInMS 0`, soit un chargement interrompu pendant la
        // fenêtre précédente ; on garde alors la valeur sauvée d'avant.
        let sauve = if actuel == 0 { f.map_or(0, |x| x.sauve) } else { actuel };
        *f = Some(Fenetre { sauve, debut: t, dernier: t, generation, pas: 0, fini: false });
    }
    let x = f.as_mut()?;
    x.dernier = t;
    if x.fini {
        return None;
    }
    x.pas += 1;
    // Plafond atteint : cette étape garde la pause ; `apres` ferme la fenêtre.
    if t.saturating_duration_since(x.debut) >= PLAFOND {
        return Some(x.sauve);
    }
    Some(0)
}

/// Après un appel : la valeur à remettre et pourquoi, une seule fois par chargement.
pub fn apres(f: &mut Option<Fenetre>, encore: bool, t: Instant) -> Option<(u32, Fin)> {
    let x = f.as_mut()?;
    if x.fini {
        return None;
    }
    let fin = if !encore {
        Fin::Cuit
    } else if t.saturating_duration_since(x.debut) >= PLAFOND {
        Fin::Plafond
    } else {
        return None;
    };
    x.fini = true;
    Some((x.sauve, fin))
}

/// Le réglage `pause_fin_chargement` (dernière occurrence ; `on` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("pause_fin_chargement=")).last().map(str::trim) != Some("off")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(!enabled("pause_fin_chargement=off\n"));
        assert!(enabled("pause_fin_chargement=off\npause_fin_chargement=on\n"));
    }

    /// La fenêtre sans pause se ferme dès que le terrain est cuit, ne se rouvre pas dans le même
    /// chargement, et rend la valeur trouvée.
    #[test]
    fn fenetre_fermee_quand_cuit() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut f = None;
        assert_eq!(avant(&mut f, 16, Some(1), ms(0)), Some(0));
        assert_eq!(apres(&mut f, true, ms(1)), None);
        assert_eq!(avant(&mut f, 0, Some(1), ms(2)), Some(0));
        assert_eq!(apres(&mut f, false, ms(3)), Some((16, Fin::Cuit)));
        // Appels suivants du même chargement : rien n'est écrit, rien n'est remis.
        assert_eq!(avant(&mut f, 33, Some(1), ms(4)), None);
        assert_eq!(apres(&mut f, false, ms(5)), None);
    }

    /// Le terrain ne finit jamais : l'intervalle revient au plafond.
    #[test]
    fn fenetre_plafonnee() {
        let t0 = Instant::now();
        let mut f = None;
        assert_eq!(avant(&mut f, 16, None, t0), Some(0));
        let mut t = t0;
        while t < t0 + PLAFOND - Duration::from_millis(10) {
            t += Duration::from_millis(5);
            assert_eq!(avant(&mut f, 0, None, t), Some(0));
            assert_eq!(apres(&mut f, true, t), None);
        }
        t = t0 + PLAFOND;
        assert_eq!(apres(&mut f, true, t), Some((16, Fin::Plafond)));
        assert_eq!(avant(&mut f, 16, None, t + Duration::from_millis(5)), None);
        // Plafond atteint avant l'appel : la pause revient pour cet appel, la fenêtre se ferme après.
        let mut g = None;
        avant(&mut g, 16, None, t0);
        avant(&mut g, 0, None, t0 + PLAFOND / 2);
        assert_eq!(avant(&mut g, 0, None, t0 + PLAFOND), Some(16));
        assert_eq!(apres(&mut g, true, t0 + PLAFOND), Some((16, Fin::Plafond)));
        assert_eq!(apres(&mut g, true, t0 + PLAFOND), None);
    }

    /// Nouveau chargement : par un nouveau `::Begin()`, ou par le silence sans ce détour. Un 0
    /// trouvé reprend la valeur sauvée d'avant (chargement interrompu pendant la fenêtre).
    #[test]
    fn nouveau_chargement() {
        let t0 = Instant::now();
        let mut f = None;
        avant(&mut f, 16, Some(1), t0);
        apres(&mut f, false, t0);
        assert_eq!(avant(&mut f, 16, Some(2), t0 + Duration::from_millis(100)), Some(0));
        // Interrompu pendant la fenêtre (globale restée à 0), puis rechargé plus tard sans détour.
        let mut g = None;
        avant(&mut g, 16, None, t0);
        let tard = t0 + NOUVEAU_CHARGEMENT + Duration::from_millis(1);
        assert_eq!(avant(&mut g, 0, None, tard), Some(0));
        assert_eq!(apres(&mut g, false, tard), Some((16, Fin::Cuit)));
    }
}
