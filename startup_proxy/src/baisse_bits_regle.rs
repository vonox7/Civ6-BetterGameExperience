//! Les règles de `baisse_bits.rs` qui ne dépendent pas de l'exe : la demande en attente, et ce que
//! l'hôte en fait à chaque contrôle de fin de tour selon l'état de `reload_all`. Communes au module
//! Windows (`baisse_bits.rs`) et au chargeur macOS (`macos_baisse_bits.rs`), qui donnent `log` et les
//! deux états de `reload_all` (`CAN_START`, `MIXED_VERSIONS`).

use super::{log, CAN_START, MIXED_VERSIONS};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

static EN_ATTENTE: AtomicBool = AtomicBool::new(false);
/// Dernier (tour, état) journalisé pour un rechargement impossible : une ligne par tour et par état.
static DIT: AtomicI64 = AtomicI64::new(-1);

/// `partie.lua` a baissé le verdict des bits : l'hôte fera recharger tout le monde.
pub fn demander() {
    if !EN_ATTENTE.swap(true, Ordering::Relaxed) {
        DIT.store(-1, Ordering::Relaxed);
        log("POL bits lowered: the host reloads everyone at the next turn-end check; every machine takes the lowered bits at that load");
    }
}

/// Ce que l'hôte fait d'une demande en attente, selon l'état de `reload_all` pour ce contrôle.
#[derive(Debug, PartialEq, Eq)]
enum Suite {
    /// Lancer le rechargement de tout le monde.
    Recharger,
    /// Correctifs POL coupés sur l'hôte : plus de bits à baisser.
    Oublier,
    /// Pas maintenant : un prochain contrôle réessaie.
    Attendre,
}

fn suite(etat: i32) -> Suite {
    match etat {
        CAN_START => Suite::Recharger,
        MIXED_VERSIONS => Suite::Oublier,
        _ => Suite::Attendre,
    }
}

/// Fin d'un contrôle de fin de tour traité par l'hôte, au tour `tour` (-1 : inconnu). `etat` et
/// `lancer` sont ceux de `reload_all` pour ce tour et ce joueur.
pub fn apres_controle(tour: i32, etat: impl FnOnce() -> i32, lancer: impl FnOnce() -> i32) {
    if !EN_ATTENTE.load(Ordering::Relaxed) || tour < 0 {
        return;
    }
    let etat = etat();
    match suite(etat) {
        Suite::Recharger => {
            // Le lancement appelle `rechargement_lance`, qui retire la demande.
            let r = lancer();
            if r != CAN_START {
                log(&format!("POL bits lowered: turn {tour}: the reload of everyone did not start (state {r}), the next check tries again"));
            }
        }
        Suite::Oublier => {
            log("POL bits lowered: the POL fixes are off on the host, no reload needed");
            EN_ATTENTE.store(false, Ordering::Relaxed);
        }
        Suite::Attendre => {
            let cle = (i64::from(tour) << 8) | i64::from(etat & 0xff);
            if DIT.swap(cle, Ordering::Relaxed) != cle {
                log(&format!("POL bits lowered: turn {tour}: no reload of everyone now (state {etat}), the next check tries again"));
            }
        }
    }
}

/// Un rechargement de tout le monde vient de partir (`reload_all`) : le verdict baissé est déjà posé,
/// chaque machine le lit à ce chargement.
pub fn rechargement_lance() {
    if EN_ATTENTE.swap(false, Ordering::Relaxed) {
        log("POL bits lowered: this reload of everyone lowers the POL bits on every machine");
    }
}

/// Une partie se charge (l'interface de la partie est chargée).
pub fn nouvelle_partie() {
    EN_ATTENTE.store(false, Ordering::Relaxed);
    DIT.store(-1, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::Mutex;

    /// La demande est commune : un test à la fois.
    static UN: Mutex<()> = Mutex::new(());

    #[test]
    fn only_a_reload_that_can_start_is_started() {
        // Les valeurs de reload_all_regle.rs : 1 peut lancer, 5 correctifs POL coupés.
        use Suite::{Attendre, Oublier, Recharger};
        let attendu = [Attendre, Recharger, Attendre, Attendre, Attendre, Oublier, Attendre];
        for (etat, attendu) in attendu.into_iter().enumerate() {
            assert_eq!(suite(etat as i32), attendu, "state {etat}");
        }
    }

    #[test]
    fn a_started_reload_ends_the_request() {
        let _un = UN.lock().unwrap_or_else(|e| e.into_inner());
        demander();
        rechargement_lance();
        assert!(!EN_ATTENTE.load(Ordering::Relaxed));
        demander();
        nouvelle_partie();
        assert!(!EN_ATTENTE.load(Ordering::Relaxed));
    }

    /// Un contrôle après l'autre : tour inconnu, pas maintenant, lancement refusé, lancé.
    #[test]
    fn each_check_tries_again() {
        let _un = UN.lock().unwrap_or_else(|e| e.into_inner());
        nouvelle_partie();
        let lances = Cell::new(0);
        let controle = |tour: i32, etat: i32, rend: i32| {
            apres_controle(
                tour,
                || etat,
                || {
                    lances.set(lances.get() + 1);
                    if rend == CAN_START {
                        rechargement_lance();
                    }
                    rend
                },
            );
            EN_ATTENTE.load(Ordering::Relaxed)
        };
        assert!(!controle(5, CAN_START, CAN_START), "rien demandé");
        assert_eq!(lances.get(), 0);
        demander();
        assert!(controle(-1, CAN_START, CAN_START), "tour inconnu");
        assert!(controle(5, 0, CAN_START), "pas maintenant");
        assert_eq!(lances.get(), 0);
        assert!(controle(5, CAN_START, 0), "lancement refusé");
        assert!(!controle(6, CAN_START, CAN_START));
        assert_eq!(lances.get(), 2);
        demander();
        assert!(!controle(6, MIXED_VERSIONS, CAN_START), "correctifs POL coupés");
        assert_eq!(lances.get(), 2);
    }
}
