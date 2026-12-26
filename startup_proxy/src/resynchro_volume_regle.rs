//! Règles de `resynchro_volume`, communes à Windows (resynchro_volume.rs, qui dit le pourquoi) et
//! à macOS (macos_resynchro_volume.rs) : seuils, garde d'un rechargement de tout le monde par
//! période.

/// Tours entre deux rechargements de tout le monde déclenchés par le volume.
pub const PERIODE: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seuils {
    pub actif: bool,
    pub octets: u64,
    pub archives: u32,
}

impl Default for Seuils {
    fn default() -> Self {
        Seuils { actif: true, octets: 500 * 1024, archives: 30 }
    }
}

/// Les réglages (dernière occurrence de chaque clé).
pub fn seuils(cfg: &str) -> Seuils {
    let mut s = Seuils::default();
    for l in cfg.lines().map(str::trim) {
        if let Some(v) = l.strip_prefix("resynchro_volume=") {
            s.actif = v.trim() != "off";
        } else if let Some(v) = l.strip_prefix("resynchro_volume_ko=") {
            if let Ok(n) = v.trim().parse::<u64>() {
                s.octets = n.max(1) * 1024;
            }
        } else if let Some(v) = l.strip_prefix("resynchro_volume_archives=") {
            if let Ok(n) = v.trim().parse::<u32>() {
                s.archives = n.max(1);
            }
        }
    }
    s
}

pub fn depasse(s: &Seuils, octets: u64, archives: u32) -> bool {
    s.actif && (octets >= s.octets || archives >= s.archives)
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Garde {
    /// Tour du dernier rechargement déclenché ici.
    dernier: Option<i32>,
    /// La pause de cette période a été annoncée.
    annonce: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Recharger tout le monde.
    Recharger,
    /// Dépassement pendant la période : rien, annoncé (reprise au tour donné).
    Pause { reprise: i32 },
    /// Dépassement pendant une pause déjà annoncée : rien.
    Silence,
}

impl Garde {
    /// Aucune recharge encore (pour un `static`).
    pub const fn nouvelle() -> Garde {
        Garde { dernier: None, annonce: false }
    }

    /// Un dépassement au tour `tour`.
    pub fn decider(&mut self, tour: i32) -> Decision {
        let Some(t) = self.dernier else { return Decision::Recharger };
        if tour < t {
            *self = Garde::default();
            return Decision::Recharger;
        }
        if tour - t >= PERIODE {
            return Decision::Recharger;
        }
        if std::mem::replace(&mut self.annonce, true) {
            Decision::Silence
        } else {
            Decision::Pause { reprise: t + PERIODE }
        }
    }

    /// Le rechargement a démarré.
    pub fn recharge(&mut self, tour: i32) {
        *self = Garde { dernier: Some(tour), annonce: false };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglages() {
        assert_eq!(seuils(""), Seuils::default());
        let s = seuils("resynchro_volume_ko=800\nresynchro_volume_archives=50\nresynchro_volume_ko=abc\n");
        assert_eq!(s, Seuils { actif: true, octets: 800 * 1024, archives: 50 });
        assert!(!seuils("resynchro_volume=off\r\n").actif);
        assert!(seuils("resynchro_volume=off\nresynchro_volume=on\n").actif, "la dernière occurrence l'emporte");
    }

    /// Les cas des rapports : un joueur sain ne déclenche rien, le joueur 6 de BGE-2890AC si.
    #[test]
    fn seuils_des_rapports() {
        let s = Seuils::default();
        assert!(!depasse(&s, 16 * 1024, 10), "joueur sain au plus haut observé");
        assert!(depasse(&s, 5_800 * 1024, 80), "joueur 6, chaque tour");
        assert!(depasse(&s, 7_240 * 1024, 107), "joueur 6, tour du retour");
        assert!(depasse(&s, 100 * 1024, 30), "beaucoup de petites archives");
        assert!(!depasse(&Seuils { actif: false, ..s }, 9_000 * 1024, 200));
    }

    #[test]
    fn un_rechargement_par_periode() {
        let mut g = Garde::default();
        assert_eq!(g.decider(55), Decision::Recharger);
        g.recharge(55);
        // Le contrôle de la partie rechargée dépasse encore : pause annoncée une fois.
        assert_eq!(g.decider(55), Decision::Pause { reprise: 65 });
        assert_eq!(g.decider(56), Decision::Silence);
        assert_eq!(g.decider(64), Decision::Silence);
        // Fin de la période : un nouveau rechargement possible, puis une nouvelle pause.
        assert_eq!(g.decider(65), Decision::Recharger);
        g.recharge(65);
        assert_eq!(g.decider(66), Decision::Pause { reprise: 75 });
    }

    #[test]
    fn tour_plus_petit_remet_a_zero() {
        let mut g = Garde::default();
        g.recharge(80);
        assert_eq!(g.decider(12), Decision::Recharger, "autre partie ou sauvegarde plus ancienne");
        assert_eq!(g, Garde::default());
    }
}
