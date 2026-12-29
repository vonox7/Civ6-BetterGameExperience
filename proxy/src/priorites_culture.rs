//! Victoire culturelle au passage de tour : la défense de tous, puis l'attaque de tous, puis un seul test.
//! Troisième règle de `priorites` (même option de partie, même garde POL). Analyses :
//! priorites_tour/culturelle.md et culturelle_macos.md.
//!
//! Le jeu teste cette victoire au tout début du tour de chaque majeur, avant sa culture : un attaquant
//! placé avant son défenseur est jugé avec son tourisme du jour contre les touristes domestiques de la
//! veille. Ici, l'exigence répond « non remplie » tant qu'un majeur vivant, IA comprise, n'a pas fait son
//! premier tour. Après le dernier :
//! 1. la culture de tous est déjà comptée (défense) ;
//! 2. les touristes de chaque paire sont recalculés, puis les domestiques de chacun (attaque) : une cible
//!    qui a moins de touristes qu'on ne lui en demande les partage selon sa culture à jour ;
//! 3. les exigences sont réévaluées, celles de l'attaquant à la plus grande marge d'abord. Le jeu désigne
//!    donc lui-même le vainqueur, et l'ordre du salon ne départage qu'une égalité parfaite.
//!
//! **L'attente finit toujours** : `attendu` est calqué sur les filtres d'activation du jeu, et `fin_passe`
//! solde le test si le dernier attendu disparaît, ou au plus tard quand le jeu déclare le tour fini.
//!
//! Ce fichier est commun à Windows et à macOS : les machines doivent décider de la même façon. Les accès
//! au jeu sont derrière `Jeu` (priorites.rs, priorites_mac.rs). Aucun verrou, et aucun pointeur
//! d'exigence gardé d'un tour à l'autre : une victoire les détruit.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Le jeu garde les touristes par paire dans un tableau de cette taille, à l'identifiant de la cible.
pub const CIBLES: i32 = 22;

/// État d'un majeur vivant dans le tour de jeu en cours.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Drapeaux {
    /// Son premier tour de ce tour de jeu reste à faire.
    pub premier: bool,
    pub actif: bool,
    /// Actif : son tour reste à faire.
    pub a_faire: bool,
    /// Inactif : le jeu doit encore l'activer.
    pub a_activer: bool,
}

/// Un majeur vivant est-il encore attendu ?
pub fn attendu(d: Drapeaux) -> bool {
    d.premier && if d.actif { d.a_faire } else { d.a_activer }
}

/// Touristes domestiques, comme `1802844e0` : culture accumulée (24.8) sans sa fraction, divisée en
/// entiers, moins ceux que les autres prennent.
pub fn domestiques(culture: i32, diviseur: i32, pris: i32) -> i32 {
    if diviseur < 1 { 0 } else { (culture >> 8) / diviseur - pris }
}

/// Attaquant et sa marge : ses visiteurs moins les touristes domestiques de son adversaire le plus
/// difficile. Il remplit la condition si elle est strictement positive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Marge {
    pub joueur: i32,
    pub marge: i32,
}

/// Un attaquant par ligne, la plus grande marge d'abord, égalité au plus petit identifiant. `couples` :
/// (attaquant, visiteurs − domestiques d'un adversaire), dans n'importe quel ordre.
pub fn classement(couples: &[(i32, i32)]) -> Vec<Marge> {
    let mut t: Vec<Marge> = Vec::new();
    for &(joueur, marge) in couples {
        match t.iter_mut().find(|m| m.joueur == joueur) {
            Some(m) => m.marge = m.marge.min(marge),
            None => t.push(Marge { joueur, marge }),
        }
    }
    t.sort_by_key(|m| (std::cmp::Reverse(m.marge), m.joueur));
    t
}

/// Accès au jeu. `joueur` : pointeur du joueur ; `exigence` : pointeur d'un test (attaquant, défenseur).
#[allow(clippy::missing_safety_doc)]
pub trait Jeu {
    /// Majeurs vivants, d'identifiant entre 0 et 63.
    unsafe fn majeurs(&self) -> Vec<usize>;
    unsafe fn id(&self, joueur: usize) -> i32;
    unsafe fn drapeaux(&self, joueur: usize) -> Drapeaux;
    /// Le jeu a déclaré le tour de jeu fini.
    unsafe fn tour_fini(&self) -> bool;
    unsafe fn a_rencontre(&self, joueur: usize, autre: i32) -> bool;
    /// Recalcule les touristes que `joueur` prend à `cible`.
    unsafe fn recalculer(&self, joueur: usize, cible: i32);
    unsafe fn culture(&self, joueur: usize) -> i32;
    unsafe fn diviseur(&self) -> i32;
    /// Touristes que les autres prennent à ce joueur.
    unsafe fn pris(&self, joueur: usize) -> i32;
    unsafe fn domestiques(&self, joueur: usize) -> i32;
    unsafe fn ecrire_domestiques(&self, joueur: usize, valeur: i32);
    /// Touristes en visite chez ce joueur, toutes origines.
    unsafe fn visiteurs(&self, joueur: usize) -> i32;
    /// Exigences culturelles abonnées en ce moment, dans l'ordre du jeu.
    unsafe fn exigences(&self) -> Vec<usize>;
    /// (attaquant, défenseur) ; `None` si le jeu ne les compare pas : l'un manque, le défenseur n'est pas
    /// majeur ou est l'attaquant. L'exigence est quand même réévaluée, le jeu peut la dire remplie.
    unsafe fn couple(&self, exigence: usize) -> Option<(usize, usize)>;
    /// Fait réévaluer l'exigence par le jeu : peut donner la victoire, qui les détruit toutes.
    unsafe fn reevaluer(&self, exigence: usize, joueur: usize);
}

/// Résultat d'un test final.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Bilan {
    /// Dans l'ordre où les attaquants ont été présentés au jeu.
    pub marges: Vec<Marge>,
    /// Le jeu a désigné un vainqueur : les exigences ont disparu.
    pub victoire: bool,
}

impl Bilan {
    /// Premier attaquant qui remplit la condition.
    pub fn gagnant(&self) -> Option<i32> {
        self.marges.first().filter(|m| m.marge > 0).map(|m| m.joueur)
    }
}

/// Exigences relevées, avec leur attaquant et leur marge si le jeu compare ce couple. Les pointeurs ne
/// valent que jusqu'au prochain appel qui peut donner la victoire.
unsafe fn relever(jeu: &impl Jeu) -> Vec<(usize, Option<(i32, i32)>)> {
    let mut t = Vec::new();
    for e in jeu.exigences() {
        let c = jeu.couple(e).map(|(a, d)| (jeu.id(a), jeu.visiteurs(a).saturating_sub(jeu.domestiques(d))));
        t.push((e, c));
    }
    t
}

fn couples(releve: &[(usize, Option<(i32, i32)>)]) -> Vec<(i32, i32)> {
    releve.iter().filter_map(|x| x.1).collect()
}

/// Diagnostic : l'attaquant à qui le jeu d'origine donnerait la victoire à cet instant, le premier créé.
#[cfg(any(feature = "diag", test))]
pub unsafe fn vainqueur_du_jeu(jeu: &impl Jeu) -> Option<i32> {
    let couples = couples(&relever(jeu));
    let marges = classement(&couples);
    couples.iter().map(|c| c.0).find(|&j| marges.iter().any(|m| m.joueur == j && m.marge > 0))
}

/// Suite du passage de tour. Vide entre deux tours de jeu ; `attente` se recalcule des drapeaux du jeu, qui
/// sont dans la sauvegarde : une machine qui rejoint retrouve la valeur des autres.
pub struct Suivi {
    /// Premiers tours de majeurs en cours : `DoTurn` a déjà baissé les drapeaux du joueur quand le jeu teste.
    en_tour: AtomicU32,
    /// Un test reste dû.
    attente: AtomicBool,
    /// Test final en cours : l'exigence répond comme d'origine.
    force: AtomicBool,
}

impl Suivi {
    pub const fn new() -> Suivi {
        Suivi { en_tour: AtomicU32::new(0), attente: AtomicBool::new(false), force: AtomicBool::new(false) }
    }

    pub fn reset(&self) {
        self.en_tour.store(0, Ordering::Relaxed);
        self.attente.store(false, Ordering::Relaxed);
        self.force.store(false, Ordering::Relaxed);
    }

    unsafe fn reste_attendu(jeu: &impl Jeu) -> bool {
        jeu.majeurs().into_iter().any(|j| attendu(jeu.drapeaux(j)))
    }

    /// L'exigence doit-elle répondre « non remplie » ? « Non remplie », et non son ancien état : chaque
    /// couple repart ainsi de zéro au test final, aucun résultat périmé ne s'y mêle.
    pub unsafe fn suspendu(&self, jeu: &impl Jeu) -> bool {
        !self.force.load(Ordering::Relaxed) && (self.en_tour.load(Ordering::Relaxed) != 0 || Self::reste_attendu(jeu))
    }

    /// Avant le premier tour d'un majeur.
    pub fn entrer(&self) {
        self.en_tour.fetch_add(1, Ordering::Relaxed);
    }

    /// Après ce tour, merveilles et personnages départagés : le test final si c'était le dernier.
    pub unsafe fn sortir(&self, jeu: &impl Jeu) -> Option<Bilan> {
        if self.en_tour.fetch_sub(1, Ordering::Relaxed) != 1 || Self::reste_attendu(jeu) {
            return None;
        }
        Some(self.test_final(jeu))
    }

    /// Fin de la passe la plus externe. Le jeu rend la main entre deux majeurs : `attente` passe d'une
    /// passe à l'autre, et le test est soldé si le dernier attendu a disparu sans jouer.
    pub unsafe fn fin_passe(&self, jeu: &impl Jeu) -> Option<Bilan> {
        if self.en_tour.load(Ordering::Relaxed) != 0 {
            return None; // Passe lancée par un tour en cours : `sortir` s'en charge.
        }
        let en_suspens = !jeu.tour_fini() && Self::reste_attendu(jeu);
        if en_suspens {
            self.attente.store(true, Ordering::Relaxed);
            return None;
        }
        self.attente.load(Ordering::Relaxed).then(|| self.test_final(jeu))
    }

    unsafe fn test_final(&self, jeu: &impl Jeu) -> Bilan {
        self.attente.store(false, Ordering::Relaxed);
        // Fait même sans exigence (victoire désactivée ou déjà donnée) : l'état simulé ne doit dépendre
        // que de lui-même, pas des abonnements de cette machine.
        let majeurs = jeu.majeurs();
        for &a in &majeurs {
            for &p in &majeurs {
                let cible = jeu.id(p);
                if a != p && cible < CIBLES && jeu.a_rencontre(a, cible) {
                    jeu.recalculer(a, cible);
                }
            }
        }
        // Après toutes les paires : chaque recalcul corrige les domestiques par écart, ceci les remplace.
        let diviseur = jeu.diviseur();
        for &p in &majeurs {
            jeu.ecrire_domestiques(p, domestiques(jeu.culture(p), diviseur, jeu.pris(p)));
        }

        let releve = relever(jeu);
        let marges = classement(&couples(&releve));
        let mut victoire = false;
        if let Some(&joueur) = majeurs.first() {
            self.force.store(true, Ordering::Relaxed);
            // D'abord les couples que le jeu ne compare pas, puis toutes les exigences d'un attaquant
            // d'affilée : son équipe gagne à la dernière remplie. Les perdants aussi sont réévalués, comme
            // par le jeu.
            'tous: for tour in std::iter::once(None).chain(marges.iter().map(|m| Some(m.joueur))) {
                for &(e, c) in &releve {
                    if c.map(|c| c.0) != tour {
                        continue;
                    }
                    let abonnees = jeu.exigences();
                    if abonnees.is_empty() {
                        victoire = true;
                        break 'tous;
                    }
                    if abonnees.contains(&e) {
                        jeu.reevaluer(e, joueur);
                    }
                }
            }
            self.force.store(false, Ordering::Relaxed);
            victoire |= !releve.is_empty() && jeu.exigences().is_empty();
        }
        Bilan { marges, victoire }
    }
}

/// Ligne de journal d'un bilan, `None` sans attaquant.
pub fn resume(b: &Bilan) -> Option<String> {
    if b.marges.is_empty() {
        return None;
    }
    let sur: Vec<String> = b.marges.iter().map(|m| format!("player {} {:+}", m.joueur, m.marge)).collect();
    let issue = match (b.gagnant(), b.victoire) {
        (Some(j), true) => format!("victory of player {j}"),
        (Some(j), false) => format!("player {j} qualifies, but the game gave no victory"),
        (None, false) => "nobody".into(),
        (None, true) => "victory given by the game although nobody qualified".into(),
    };
    Some(format!("culture victory: visiting minus domestic tourists of the toughest opponent [{}], {issue}", sur.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Clone, Default)]
    struct J {
        /// Culture et tourisme accumulés, entiers ; gains du tour.
        culture: i32,
        gain_culture: i32,
        tourisme: Vec<i32>,
        gain_tourisme: Vec<i32>,
        // Caches du jeu.
        prises: Vec<i32>,
        domestiques: i32,
        equipe: usize,
        /// Le jeu ne le compare à personne : toujours « remplie » contre lui.
        ignore: bool,
        drapeaux: Option<Drapeaux>,
        mort: bool,
    }

    /// Maquette du jeu : mêmes formules et mêmes caches, un joueur par identifiant (pointeur = id + 1).
    struct Maquette {
        j: RefCell<Vec<J>>,
        /// (attaquant, défenseur, remplie), dans l'ordre de création ; vide après une victoire.
        exigences: RefCell<Vec<(usize, usize, bool)>>,
        vainqueur: Cell<Option<usize>>,
        fini: Cell<bool>,
        suivi: Suivi,
        regle: bool,
    }

    const PRET: Drapeaux = Drapeaux { premier: true, actif: true, a_faire: true, a_activer: false };
    const PASSE: Drapeaux = Drapeaux { premier: false, actif: true, a_faire: false, a_activer: false };

    impl Maquette {
        fn new(joueurs: Vec<J>, regle: bool) -> Maquette {
            let n = joueurs.len();
            let mut e = Vec::new();
            for a in 0..n {
                for d in 0..n {
                    if joueurs[a].equipe != joueurs[d].equipe {
                        e.push((a, d, false));
                    }
                }
            }
            let m = Maquette {
                j: RefCell::new(joueurs),
                exigences: RefCell::new(e),
                vainqueur: Cell::new(None),
                fini: Cell::new(false),
                suivi: Suivi::new(),
                regle,
            };
            // Caches à jour de la veille.
            for a in 0..n {
                m.j.borrow_mut()[a].prises = vec![0; n];
            }
            for a in 0..n {
                for p in 0..n {
                    if a != p {
                        let v = m.prise(a, p);
                        m.j.borrow_mut()[a].prises[p] = v;
                    }
                }
            }
            for p in 0..n {
                m.rafraichir_domestiques(p);
                m.j.borrow_mut()[p].drapeaux = Some(PRET);
            }
            m
        }

        fn n(&self) -> i32 {
            self.j.borrow().len() as i32
        }

        /// `18027ce10` : part de l'attaquant, réduite si la cible est saturée.
        fn prise(&self, a: usize, p: usize) -> i32 {
            let j = self.j.borrow();
            let n = j.len() as i32;
            let part = |x: usize| if x == p { 0 } else { j[x].tourisme[p] / 200 / n };
            let (total, demande) = (j[p].culture / 100, (0..j.len()).map(part).sum::<i32>());
            if total < demande { part(a) * total / demande.max(1) } else { part(a) }
        }

        fn rafraichir_domestiques(&self, p: usize) {
            let v = self.j.borrow()[p].culture / 100 - unsafe { self.pris(p + 1) };
            self.j.borrow_mut()[p].domestiques = v;
        }

        /// Signal du début de tour d'un majeur : tous les couples, comme le jeu.
        fn signal(&self) {
            for i in 0.. {
                if i >= self.exigences.borrow().len() {
                    break;
                }
                self.evaluer(i);
            }
        }

        fn evaluer(&self, i: usize) {
            let (a, d, _) = self.exigences.borrow()[i];
            let suspendu = self.regle && unsafe { self.suivi.suspendu(self) };
            let ok = !suspendu && (self.j.borrow()[d].ignore || unsafe { self.visiteurs(a + 1) } > self.j.borrow()[d].domestiques);
            self.exigences.borrow_mut()[i].2 = ok;
            if ok && self.exigences.borrow().iter().filter(|e| e.0 == a).all(|e| e.2) {
                assert_eq!(self.vainqueur.replace(Some(a)), None, "un seul vainqueur");
                self.exigences.borrow_mut().clear();
            }
        }

        fn tour(&self, j: usize) -> Option<Bilan> {
            self.j.borrow_mut()[j].drapeaux = Some(PASSE);
            self.suivi.entrer();
            self.signal();
            {
                let g = self.j.borrow()[j].gain_culture;
                self.j.borrow_mut()[j].culture += g;
            }
            self.rafraichir_domestiques(j);
            for p in 0..self.n() as usize {
                if p != j {
                    let g = self.j.borrow()[j].gain_tourisme[p];
                    self.j.borrow_mut()[j].tourisme[p] += g;
                    unsafe { self.recalculer(j + 1, p as i32) };
                }
            }
            if self.regle { unsafe { self.suivi.sortir(self) } } else { None }
        }

        fn passage(&self, ordre: &[usize]) -> Option<Bilan> {
            let bilans: Vec<Bilan> = ordre.iter().filter_map(|&j| self.tour(j)).collect();
            assert!(bilans.len() <= 1, "un seul test par passage de tour");
            bilans.into_iter().next()
        }
    }

    impl Jeu for Maquette {
        unsafe fn majeurs(&self) -> Vec<usize> {
            let j = self.j.borrow();
            (0..j.len()).filter(|&i| !j[i].mort).map(|i| i + 1).collect()
        }
        unsafe fn id(&self, joueur: usize) -> i32 {
            joueur as i32 - 1
        }
        unsafe fn drapeaux(&self, joueur: usize) -> Drapeaux {
            self.j.borrow()[joueur - 1].drapeaux.unwrap()
        }
        unsafe fn tour_fini(&self) -> bool {
            self.fini.get()
        }
        unsafe fn a_rencontre(&self, _: usize, _: i32) -> bool {
            true
        }
        unsafe fn recalculer(&self, joueur: usize, cible: i32) {
            let (a, p) = (joueur - 1, cible as usize);
            let v = self.prise(a, p);
            let mut j = self.j.borrow_mut();
            let ancien = std::mem::replace(&mut j[a].prises[p], v);
            j[p].domestiques -= v - ancien;
        }
        unsafe fn culture(&self, joueur: usize) -> i32 {
            self.j.borrow()[joueur - 1].culture << 8
        }
        unsafe fn diviseur(&self) -> i32 {
            100
        }
        unsafe fn pris(&self, joueur: usize) -> i32 {
            self.j.borrow().iter().map(|x| x.prises[joueur - 1]).sum()
        }
        unsafe fn domestiques(&self, joueur: usize) -> i32 {
            self.j.borrow()[joueur - 1].domestiques
        }
        unsafe fn ecrire_domestiques(&self, joueur: usize, valeur: i32) {
            self.j.borrow_mut()[joueur - 1].domestiques = valeur;
        }
        unsafe fn visiteurs(&self, joueur: usize) -> i32 {
            self.j.borrow()[joueur - 1].prises.iter().sum()
        }
        unsafe fn exigences(&self) -> Vec<usize> {
            self.exigences.borrow().iter().map(|e| 1000 + e.0 * 100 + e.1).collect()
        }
        unsafe fn couple(&self, e: usize) -> Option<(usize, usize)> {
            let (a, d) = ((e - 1000) / 100, (e - 1000) % 100);
            (!self.j.borrow()[d].ignore).then_some((a + 1, d + 1))
        }
        unsafe fn reevaluer(&self, e: usize, _: usize) {
            let i = self.exigences.borrow().iter().position(|x| 1000 + x.0 * 100 + x.1 == e).expect("exigence détruite");
            self.evaluer(i);
        }
    }

    fn j(culture: i32, gain_culture: i32, tourisme: &[i32], gain_tourisme: &[i32], equipe: usize) -> J {
        J { culture, gain_culture, tourisme: tourisme.to_vec(), gain_tourisme: gain_tourisme.to_vec(), equipe, ..J::default() }
    }

    /// Exemple de l'analyse : A (0) attaque B (1), dont la culture du tour suffit tout juste.
    fn exemple() -> Vec<J> {
        vec![j(1_000_000, 0, &[0, 20_300], &[0, 100], 0), j(10_190, 20, &[0, 0], &[0, 0], 1)]
    }

    #[test]
    fn exemple_de_l_analyse() {
        // Le jeu d'origine : l'issue dépend de l'ordre.
        let m = Maquette::new(exemple(), false);
        m.passage(&[0, 1]);
        assert_eq!(m.vainqueur.get(), Some(0), "l'attaquant passe d'abord");
        let m = Maquette::new(exemple(), false);
        m.passage(&[1, 0]);
        assert_eq!(m.vainqueur.get(), None, "le défenseur passe d'abord");
        // La règle : 51 visiteurs contre 51 domestiques dans les deux ordres.
        for ordre in [[0, 1], [1, 0]] {
            let m = Maquette::new(exemple(), true);
            let b = m.passage(&ordre).unwrap();
            assert_eq!((m.vainqueur.get(), b.victoire, b.gagnant()), (None, false, None));
            assert_eq!(b.marges[0], Marge { joueur: 0, marge: 0 });
        }
    }

    #[test]
    fn victoire_meritee_dans_tous_les_ordres() {
        for ordre in [[0, 1], [1, 0]] {
            let mut t = exemple();
            t[0].gain_tourisme[1] = 500;
            let m = Maquette::new(t, true);
            let b = m.passage(&ordre).unwrap();
            assert_eq!((m.vainqueur.get(), b.victoire, b.gagnant()), (Some(0), true, Some(0)));
        }
    }

    fn permutations(n: usize) -> Vec<Vec<usize>> {
        if n == 0 {
            return vec![vec![]];
        }
        let mut t = Vec::new();
        for p in permutations(n - 1) {
            for i in 0..=p.len() {
                let mut q = p.clone();
                q.insert(i, n - 1);
                t.push(q);
            }
        }
        t
    }

    /// Parties tirées au hasard, cibles saturées comprises : même issue et mêmes touristes dans tous les
    /// ordres de passage. Le jeu d'origine, lui, en change dans une partie des cas.
    #[test]
    fn issue_independante_de_l_ordre() {
        let mut graine = 0x2545_f491_4f6c_dd1du64;
        let mut tirer = |max: i32| {
            graine ^= graine << 13;
            graine ^= graine >> 7;
            graine ^= graine << 17;
            (graine % max as u64) as i32
        };
        let (mut victoires, mut origine_variable) = (0, 0);
        for _ in 0..2000 {
            let n = 4;
            let joueurs: Vec<J> = (0..n)
                .map(|i| {
                    let t: Vec<i32> = (0..n).map(|p| if p == i { 0 } else { tirer(90_000) }).collect();
                    let g: Vec<i32> = (0..n).map(|p| if p == i { 0 } else { tirer(20_000) }).collect();
                    j(20_000 + tirer(50_000), tirer(5_000), &t, &g, i as usize)
                })
                .collect();
            let issue = |regle: bool, ordre: &[usize]| {
                let m = Maquette::new(joueurs.clone(), regle);
                let b = m.passage(ordre);
                let etat: Vec<_> = m.j.borrow().iter().map(|x| (x.prises.clone(), x.domestiques)).collect();
                (m.vainqueur.get(), b, etat)
            };
            let ordres = permutations(4);
            let reference = issue(true, &ordres[0]);
            assert_eq!(reference.0, reference.1.as_ref().unwrap().gagnant().map(|g| g as usize), "le vainqueur est la plus grande marge");
            victoires += reference.0.is_some() as u32;
            assert!(ordres.iter().all(|o| issue(true, o) == reference));
            let origine = issue(false, &ordres[0]).0;
            origine_variable += ordres.iter().any(|o| issue(false, o).0 != origine) as u32;
        }
        assert!((20..1900).contains(&victoires) && origine_variable > 20, "{victoires} victoires, {origine_variable} issues d'origine variables");
    }

    #[test]
    fn deux_gagnants_plus_grande_marge() {
        // Deux attaquants remplissent la condition contre tous ; le second du salon a la plus grande marge.
        let t = |a: i32, b: i32| vec![j(100, 0, &[0, 0, a], &[0; 3], 0), j(100, 0, &[0, 0, b], &[0; 3], 1), j(100_000, 0, &[0; 3], &[0; 3], 2)];
        for ordre in permutations(3) {
            let m = Maquette::new(t(330_000, 360_000), true);
            m.passage(&ordre);
            assert_eq!(m.vainqueur.get(), Some(1));
            // Égalité parfaite : le premier du salon.
            let m = Maquette::new(t(330_000, 330_000), true);
            m.passage(&ordre);
            assert_eq!(m.vainqueur.get(), Some(0));
        }
    }

    /// Une exigence que le jeu ne compare pas ne doit pas rester « non remplie » après le test final.
    #[test]
    fn couple_non_compare() {
        let mut t = vec![j(100, 0, &[0, 330_000, 0], &[0; 3], 0), j(20_000, 0, &[0; 3], &[0; 3], 1), j(900_000, 0, &[0; 3], &[0; 3], 2)];
        let issue = |t: &[J]| {
            let m = Maquette::new(t.to_vec(), true);
            m.passage(&[0, 1, 2]);
            m.vainqueur.get()
        };
        assert_eq!(issue(&t), None);
        t[2].ignore = true;
        assert_eq!(issue(&t), Some(0));
    }

    #[test]
    fn marge_du_plus_difficile() {
        let m = |joueur, marge| Marge { joueur, marge };
        assert_eq!(classement(&[(0, 10), (1, 4), (0, 3), (1, 5)]), [m(1, 4), m(0, 3)]);
        assert_eq!(classement(&[(5, 4), (2, 4)]), [m(2, 4), m(5, 4)], "égalité au plus petit identifiant");
        assert_eq!(classement(&[]), []);
    }

    #[test]
    fn qui_est_attendu() {
        let d = |premier, actif, a_faire, a_activer| attendu(Drapeaux { premier, actif, a_faire, a_activer });
        assert!(d(true, true, true, false), "actif, tour à faire");
        assert!(d(true, false, true, true), "à activer");
        assert!(!d(true, false, true, false), "ressuscité en cours de tour : jamais activé");
        assert!(!d(false, false, false, true), "phase suivante du même tour, congrès");
        assert!(!d(true, true, false, true), "tour déjà pris par le jeu");
    }

    #[test]
    fn test_du_solde_par_la_fin_de_passe() {
        let mut t = exemple();
        t[0].gain_tourisme[1] = 500;
        t.push(j(0, 0, &[0; 3], &[0; 3], 2));
        for x in &mut t[..2] {
            x.tourisme.push(0);
            x.gain_tourisme.push(0);
        }
        // `n` passe à 3 : le tourisme est mis à la même échelle.
        t[0].tourisme[1] = 30_450;
        t[0].gain_tourisme[1] = 750;
        // Le dernier attendu est éliminé sans avoir joué.
        let m = Maquette::new(t.clone(), true);
        assert_eq!(m.passage(&[0, 1]), None);
        assert_eq!(unsafe { m.suivi.fin_passe(&m) }, None, "le troisième est attendu");
        m.j.borrow_mut()[2].mort = true;
        assert!(unsafe { m.suivi.fin_passe(&m) }.unwrap().victoire);
        assert_eq!(m.vainqueur.get(), Some(0));
        // Jamais activé : soldé quand le jeu déclare le tour fini.
        let m = Maquette::new(t.clone(), true);
        m.passage(&[0, 1]);
        assert_eq!(unsafe { m.suivi.fin_passe(&m) }, None);
        m.fini.set(true);
        assert!(unsafe { m.suivi.fin_passe(&m) }.unwrap().victoire, "même si ses drapeaux restent levés");
        // Tout le monde a joué : plus rien à solder.
        let m = Maquette::new(t, true);
        assert!(m.passage(&[0, 1, 2]).is_some());
        assert_eq!(unsafe { m.suivi.fin_passe(&m) }, None);
    }

    #[test]
    fn victoire_du_jeu_d_origine() {
        let m = Maquette::new(exemple(), true);
        assert_eq!(unsafe { vainqueur_du_jeu(&m) }, None);
        m.tour(0);
        assert_eq!(unsafe { vainqueur_du_jeu(&m) }, Some(0), "au début du tour du défenseur");
        m.tour(1);
        assert_eq!(unsafe { vainqueur_du_jeu(&m) }, None);
    }

    #[test]
    fn arrondis_du_jeu() {
        assert_eq!(domestiques(10_199 * 256 + 255, 100, 50), 51);
        assert_eq!(domestiques(10_200 * 256, 100, 50), 52);
        assert_eq!(domestiques(10_200 * 256, 0, 50), 0);
    }

    #[test]
    fn ligne_de_journal() {
        let b = |marge, victoire| Bilan { marges: vec![Marge { joueur: 3, marge }], victoire };
        assert!(resume(&b(2, true)).unwrap().ends_with("[player 3 +2], victory of player 3"));
        assert!(resume(&b(0, false)).unwrap().ends_with("[player 3 +0], nobody"));
        assert_eq!(resume(&Bilan { marges: vec![], victoire: false }), None);
    }
}
