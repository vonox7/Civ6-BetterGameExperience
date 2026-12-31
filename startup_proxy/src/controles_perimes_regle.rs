//! Règles des contrôles de synchro périmés, communes à Windows (controles_perimes.rs, qui dit le
//! pourquoi) et à macOS (macos_controles_perimes.rs) : la liste des empreintes relevées au départ
//! d'une partie, ce que devient un contrôle qui arrive, le réglage, les lignes de journal. Les champs
//! de l'empreinte dépendent du jeu : `E` est celle de chaque côté.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Au-delà, la file est illisible : rien n'est relevé.
pub const FILE_MAX: u32 = 4096;

/// Les contrôles relevés au départ d'une partie, qui n'ont pas encore été rencontrés.
struct Perimes<E> {
    attendus: Vec<E>,
}

impl<E: PartialEq> Perimes<E> {
    /// Départ d'une partie : la file entière est périmée, contrôles relevés plus tôt compris.
    fn depart(&mut self, file: Vec<E>) {
        self.attendus = file;
    }

    /// Un contrôle arrive au gestionnaire : périmé (et consommé) ou non. Rend le nombre restant.
    /// Un contrôle qui n'est pas relevé vide la liste : les contrôles relevés, en tête de file, sont
    /// tous passés avant lui. Avec un relevé exact elle est déjà vide ; ce qui y reste a été lu en
    /// trop pendant un décalage de la file (voir « Le fil du départ ») et n'attend plus rien.
    fn rencontre(&mut self, e: &E) -> Option<usize> {
        let Some(i) = self.attendus.iter().position(|a| a == e) else {
            self.attendus.clear();
            return None;
        };
        self.attendus.remove(i);
        Some(self.attendus.len())
    }
}

/// La liste, et le nombre de contrôles relevés et pas encore rencontrés : le cas courant (zéro) ne
/// prend pas le verrou.
pub struct Releve<E> {
    perimes: Mutex<Perimes<E>>,
    en_attente: AtomicUsize,
}

impl<E: PartialEq> Releve<E> {
    pub const fn new() -> Self {
        Releve { perimes: Mutex::new(Perimes { attendus: Vec::new() }), en_attente: AtomicUsize::new(0) }
    }

    pub fn en_attente(&self) -> bool {
        self.en_attente.load(Ordering::Relaxed) > 0
    }

    /// Départ d'une partie, avec les contrôles dans la file. Rend la ligne de journal.
    pub fn depart(&self, file: Vec<E>) -> Option<String> {
        let n = file.len();
        {
            // Le compteur suit la liste sous le verrou : le départ peut croiser la boucle sur un autre fil.
            let mut p = self.perimes.lock().unwrap_or_else(|e| e.into_inner());
            p.depart(file);
            self.en_attente.store(n, Ordering::Relaxed);
        }
        (n > 0).then(|| {
            format!(
                "stale sync checks: leaving the game with {n} client check(s) still queued; if they come up in a later game, they are answered as handled without a comparison"
            )
        })
    }

    /// Un contrôle de `joueur` arrive au gestionnaire : périmé (à rendre « traité » sans le comparer)
    /// ou non, et la ligne de journal.
    pub fn arrivee(&self, e: &E, joueur: i32) -> (bool, Option<String>) {
        let (avant, reste) = {
            let mut p = self.perimes.lock().unwrap_or_else(|e| e.into_inner());
            let avant = p.attendus.len();
            let reste = p.rencontre(e);
            self.en_attente.store(p.attendus.len(), Ordering::Relaxed);
            (avant, reste)
        };
        match reste {
            Some(reste) => (
                true,
                Some(format!(
                    "stale sync checks: player {joueur}'s check from a game left earlier answered as handled, not compared ({reste} left)"
                )),
            ),
            None if avant > 0 => (
                false,
                Some(format!(
                    "stale sync checks: player {joueur}'s check was not noted when the game was left; the {avant} noted check(s) that never came up are dropped"
                )),
            ),
            None => (false, None),
        }
    }
}

pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("controles_perimes=")).last().map(str::trim) != Some("off")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Empreinte d'essai : joueur, tour, nombre d'archives.
    fn entree(joueur: u8, tour: u8, archives: u8) -> [u8; 3] {
        [joueur, tour, archives]
    }

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(enabled("controles_perimes=on"));
        assert!(!enabled("controles_perimes=off\r\n"));
        assert!(enabled("controles_perimes=off\ncontroles_perimes=on"), "la dernière ligne l'emporte");
    }

    #[test]
    fn each_queued_check_is_skipped_once() {
        let mut p = Perimes { attendus: Vec::new() };
        let (a, b) = (entree(1, 50, 30), entree(2, 50, 30));
        assert_eq!(p.rencontre(&a), None, "rien de relevé");
        p.depart(vec![a, b, a]);
        assert_eq!(p.rencontre(&a), Some(2));
        assert_eq!(p.rencontre(&b), Some(1));
        assert_eq!(p.rencontre(&a), Some(0), "deux contrôles identiques en file : deux passages");
        assert_eq!(p.rencontre(&a), None, "un contrôle neuf identique, ensuite : comparé");
    }

    #[test]
    fn a_new_departure_replaces_the_list() {
        let mut p = Perimes { attendus: Vec::new() };
        let (a, b) = (entree(1, 50, 30), entree(3, 12, 8));
        p.depart(vec![a]);
        p.depart(vec![b]);
        assert_eq!(p.attendus, vec![b]);
    }

    /// Relevé pendant un décalage de la file : `b` lu deux fois. L'empreinte en trop ne survit pas
    /// au premier contrôle de la partie suivante.
    #[test]
    fn a_fingerprint_noted_twice_is_dropped_at_the_first_new_check() {
        let mut p = Perimes { attendus: Vec::new() };
        let (a, b, neuf) = (entree(1, 50, 30), entree(2, 50, 30), entree(1, 3, 2));
        p.depart(vec![a, b, b]);
        assert_eq!(p.rencontre(&a), Some(2));
        assert_eq!(p.rencontre(&b), Some(1), "la file réelle est vide ; reste l'empreinte en trop");
        assert_eq!(p.rencontre(&neuf), None, "premier contrôle de la partie suivante : comparé");
        assert!(p.attendus.is_empty(), "et la liste est vidée");
        assert_eq!(p.rencontre(&b), None, "un contrôle identique à `b`, plus tard : comparé");
    }

    #[test]
    fn the_counter_follows_the_list() {
        let r = Releve::new();
        let (a, b) = (entree(1, 50, 30), entree(2, 50, 30));
        assert!(!r.en_attente());
        assert_eq!(r.depart(Vec::new()), None, "file vide : rien à dire");
        assert!(r.depart(vec![a, b, b]).unwrap().contains("with 3 client check(s)"));
        assert!(r.en_attente());
        let (perime, ligne) = r.arrivee(&a, 1);
        assert!(perime && ligne.unwrap().ends_with("(2 left)"));
        assert!(r.arrivee(&b, 2).0);
        let (perime, ligne) = r.arrivee(&entree(1, 3, 2), 1);
        assert!(!perime && ligne.unwrap().contains("the 1 noted check(s)"));
        assert!(!r.en_attente());
        assert_eq!(r.arrivee(&a, 1), (false, None));
    }
}
