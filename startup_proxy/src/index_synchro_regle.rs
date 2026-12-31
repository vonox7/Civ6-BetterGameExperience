//! Règles de l'index des tables du contrôle de synchro, communes à Windows (index_synchro.rs, qui
//! dit le pourquoi) et à macOS (macos_index_synchro.rs) : la table du jeu, l'index clé → nœud tenu à
//! côté, les insertions suivies, les portées, le mode. Les tables ont la même disposition des deux
//! côtés : seaux en +8, leur nombre en +0x10, les éléments en +0x14 ; clé en tête de nœud, nœud
//! suivant en +0x28 (contrôles) ou +0x10 (archives inscrites chez l'hôte).

use super::log;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

// ---------------------------------------------------------------------------------------------
// Les tables du jeu

/// Les parcours remplacés, dans l'ordre des relais de Windows. Sous macOS, la lecture d'un contrôle
/// reçu passe par `A2` : il n'y a pas de `B`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Site {
    A1,
    A2,
    B,
    C,
    D,
}

impl Site {
    pub fn de(n: usize) -> Option<Site> {
        [Site::A1, Site::A2, Site::B, Site::C, Site::D].get(n).copied()
    }

    /// Place du nœud suivant : archives inscrites chez l'hôte en +0x10, contrôles en +0x28.
    pub fn suivant(self) -> usize {
        if self == Site::C {
            0x10
        } else {
            0x28
        }
    }

    /// Recherche suivie d'une insertion par le jeu quand la clé manque.
    fn insertion(self) -> bool {
        matches!(self, Site::A2 | Site::B)
    }

    /// Le jeu attend la fin de la table (`seaux[nombre]`) plutôt que 0 quand la clé manque.
    pub fn fin_si_absente(self) -> bool {
        matches!(self, Site::A1 | Site::C | Site::D)
    }
}

pub unsafe fn lire<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

/// Ce qu'un index doit retrouver dans sa table : seaux (+8), nombre de seaux (+0x10), nombre
/// d'éléments (+0x14), et les inscriptions comptées par `cache_synchro` (archives de l'hôte).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Etat {
    pub seaux: usize,
    pub nb: u32,
    elements: u32,
    inscriptions: u64,
}

pub unsafe fn etat(table: usize, inscriptions: u64) -> Etat {
    Etat { seaux: lire(table + 8), nb: lire(table + 0x10), elements: lire(table + 0x14), inscriptions }
}

/// Tête du seau de `cle`, comme le jeu la calcule (32 bits bas de la clé).
unsafe fn tete(e: &Etat, cle: u64) -> usize {
    lire(e.seaux + 8 * ((cle as u32) % e.nb) as usize)
}

/// Le parcours du jeu : le nœud de `cle`, ou 0.
unsafe fn parcours(e: &Etat, suivant: usize, cle: u64) -> usize {
    if e.nb == 0 {
        return 0;
    }
    let mut n = tete(e, cle);
    while n != 0 {
        if lire::<u64>(n) == cle {
            return n;
        }
        n = lire(n + suivant);
    }
    0
}

/// Hachage des clés de l'index : le mélange final de MurmurHash3, pour que les 32 bits hauts
/// comptent.
#[derive(Default)]
struct Melange(u64);

impl Hasher for Melange {
    fn finish(&self) -> u64 {
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^= x >> 33;
        x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        x ^ x >> 33
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0.rotate_left(8) ^ b as u64;
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 ^= n;
    }
}

type Noeuds = HashMap<u64, usize, BuildHasherDefault<Melange>>;

/// Index d'une table : `None` si la table n'a pas pu être lue (chaînes plus longues que le nombre
/// d'éléments) ; le parcours du jeu sert alors jusqu'à la sortie de la portée.
struct Index {
    table: usize,
    suivant: usize,
    etat: Etat,
    noeuds: Option<Noeuds>,
    /// Clé d'une recherche manquée avant une insertion du jeu.
    attente: Option<u64>,
}

/// Ce qu'a fait la mise à jour d'un index.
#[derive(Debug, PartialEq)]
enum Suivi {
    Inchange,
    Suivie,
    Reconstruit,
}

impl Index {
    unsafe fn construire(table: usize, suivant: usize, etat: Etat) -> Index {
        Index { table, suivant, etat, noeuds: Self::lire_table(&etat, suivant), attente: None }
    }

    unsafe fn lire_table(e: &Etat, suivant: usize) -> Option<Noeuds> {
        let mut noeuds = Noeuds::with_capacity_and_hasher(e.elements as usize, Default::default());
        let mut vus = 0u64;
        for i in 0..e.nb as usize {
            let mut n: usize = lire(e.seaux + 8 * i);
            while n != 0 {
                vus += 1;
                if vus > e.elements as u64 {
                    return None;
                }
                // Le premier de sa chaîne, comme le parcours.
                noeuds.entry(lire(n)).or_insert(n);
                n = lire(n + suivant);
            }
        }
        (vus == e.elements as u64).then_some(noeuds)
    }

    /// Accorde l'index à la table telle qu'elle est maintenant.
    unsafe fn mettre_a_jour(&mut self, maintenant: Etat) -> Suivi {
        let attente = self.attente.take();
        if self.etat == maintenant {
            return Suivi::Inchange;
        }
        if let (Some(cle), Some(noeuds)) = (attente, self.noeuds.as_mut()) {
            // Une insertion du jeu après la recherche manquée : un élément de plus, la clé en tête
            // de son seau. Un agrandissement a pu changer les seaux, pas les nœuds.
            if maintenant.elements == self.etat.elements.wrapping_add(1) && maintenant.inscriptions == self.etat.inscriptions && maintenant.nb != 0 {
                let t = tete(&maintenant, cle);
                if t != 0 && lire::<u64>(t) == cle && !noeuds.contains_key(&cle) {
                    noeuds.insert(cle, t);
                    self.etat = maintenant;
                    return Suivi::Suivie;
                }
            }
        }
        *self = Self::construire(self.table, self.suivant, maintenant);
        Suivi::Reconstruit
    }

    /// Le nœud de `cle` selon l'index (0 s'il manque), ou `None` si la table n'a pas pu être lue.
    unsafe fn trouver(&self, cle: u64) -> Option<usize> {
        let n = self.noeuds.as_ref()?.get(&cle).copied().unwrap_or(0);
        // Un nœud libéré puis réutilisé ne porte plus la clé.
        (n == 0 || lire::<u64>(n) == cle).then_some(n)
    }
}

// ---------------------------------------------------------------------------------------------
// Portées

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Portee {
    Construction,
    Lecture,
    Gestionnaire,
    /// macOS seulement : le décalage de la file des contrôles reçus.
    File,
}

impl Portee {
    fn nom(self) -> &'static str {
        match self {
            Portee::Construction => "client check build",
            Portee::Lecture => "received check read",
            Portee::Gestionnaire => "host check",
            Portee::File => "check queue shift",
        }
    }
}

#[derive(Default, Debug, PartialEq)]
struct Bilan {
    recherches: u64,
    trouvees: u64,
    suivies: u64,
    construits: u64,
    /// Tables illisibles : leur parcours reste celui du jeu.
    illisibles: u64,
    /// `verify` : parcours faits, et résultats différents de l'index.
    parcours: u64,
    ecarts: u64,
}

struct Cadre {
    portee: Portee,
    debut: Instant,
    index: Vec<Index>,
    bilan: Bilan,
}

#[derive(Default)]
struct Pile {
    cadres: Vec<Cadre>,
}

impl Pile {
    fn ouvrir(&mut self, portee: Portee) -> usize {
        self.cadres.push(Cadre { portee, debut: Instant::now(), index: Vec::new(), bilan: Bilan::default() });
        self.cadres.len() - 1
    }

    /// Ferme la portée ouverte en `profondeur` (et celles au-dessus, s'il en restait) : ses index
    /// sont jetés.
    fn fermer(&mut self, profondeur: usize) -> Option<Cadre> {
        if profondeur >= self.cadres.len() {
            return None;
        }
        let c = self.cadres.drain(profondeur..).next();
        c
    }

    /// Le nœud de `cle` dans `table` (0 s'il manque), pour la recherche du site `site`. L'index
    /// d'une portée englobante sert aussi ; sinon il est construit dans la portée en cours. Il faut
    /// une portée ouverte.
    unsafe fn chercher(&mut self, site: Site, table: usize, cle: u64, inscriptions: u64, verifier: bool) -> usize {
        let suivant = site.suivant();
        let maintenant = etat(table, inscriptions);
        let Some(haut) = self.cadres.len().checked_sub(1) else { return parcours(&maintenant, suivant, cle) };
        let place = self
            .cadres
            .iter()
            .enumerate()
            .rev()
            .find_map(|(k, c)| c.index.iter().position(|i| i.table == table && i.suivant == suivant).map(|j| (k, j)));
        let (k, j, construit) = match place {
            Some((k, j)) => (k, j, false),
            None => {
                let index = Index::construire(table, suivant, maintenant);
                self.cadres[haut].index.push(index);
                (haut, self.cadres[haut].index.len() - 1, true)
            }
        };
        let index = &mut self.cadres[k].index[j];
        let suivi = if construit { Suivi::Reconstruit } else { index.mettre_a_jour(maintenant) };
        let mut trouve = index.trouver(cle);
        if trouve.is_none() && index.noeuds.is_some() {
            // Nœud qui ne porte plus sa clé : la table a changé sans que l'état le montre.
            *index = Index::construire(table, suivant, maintenant);
            trouve = index.trouver(cle);
        }
        let lisible = trouve.is_some();
        let mut noeud = trouve.unwrap_or_else(|| parcours(&maintenant, suivant, cle));
        let mut ecart = None;
        if verifier && lisible {
            let p = parcours(&maintenant, suivant, cle);
            if p != noeud {
                ecart = Some((noeud, p));
                noeud = p;
                *index = Index::construire(table, suivant, maintenant);
            }
        }
        if noeud == 0 && site.insertion() {
            index.attente = Some(cle);
        }
        let b = &mut self.cadres[haut].bilan;
        b.recherches += 1;
        b.trouvees += (noeud != 0) as u64;
        b.suivies += (suivi == Suivi::Suivie) as u64;
        b.construits += (suivi == Suivi::Reconstruit) as u64;
        b.illisibles += !lisible as u64;
        if verifier && lisible {
            b.parcours += 1;
        }
        if let Some((i, p)) = ecart {
            b.ecarts += 1;
            log_limite(&format!("sync table index: verify: {site:?} table {table:#x} key {cle:#x}: index {i:#x}, walk {p:#x}"));
        }
        noeud
    }
}

fn bilan_texte(c: &Cadre, verifier: bool) -> String {
    let b = &c.bilan;
    let mut s = format!(
        "sync table index: {}: {} lookup(s), {} found, {} insert(s) followed, {} index build(s), {} ms",
        c.portee.nom(),
        b.recherches,
        b.trouvees,
        b.suivies,
        b.construits,
        c.debut.elapsed().as_millis()
    );
    if b.illisibles > 0 {
        s += &format!(", {} unreadable", b.illisibles);
    }
    if verifier {
        s += &format!(", verify: {} walked, {} differed", b.parcours, b.ecarts);
    }
    s
}

thread_local! {
    static PILE: RefCell<Pile> = const { RefCell::new(Pile { cadres: Vec::new() }) };
}

static MODE: AtomicU32 = AtomicU32::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 2000;

fn log_limite(msg: &str) {
    let n = LOGS.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LOGS {
        log(msg);
    } else if n == MAX_LOGS {
        log("sync table index: log limit reached");
    }
}

/// Mode en cours, posé à l'installation.
pub fn poser_mode(m: Mode) {
    MODE.store(m as u32, Ordering::Relaxed);
}

fn verifier() -> bool {
    MODE.load(Ordering::Relaxed) == Mode::Verify as u32
}

/// Portée ouverte pendant l'appel d'une des fonctions détournées.
pub struct Garde(Option<usize>);

impl Garde {
    pub fn ouvrir(portee: Portee) -> Garde {
        Garde(PILE.try_with(|p| p.try_borrow_mut().ok().map(|mut p| p.ouvrir(portee))).ok().flatten())
    }
}

impl Drop for Garde {
    fn drop(&mut self) {
        let Some(profondeur) = self.0 else { return };
        let ferme = PILE.try_with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.fermer(profondeur))).ok().flatten();
        if let Some(c) = ferme.filter(|c| c.bilan.recherches > 0) {
            log_limite(&bilan_texte(&c, verifier()));
        }
    }
}

/// Le nœud de `cle` dans `table`, ou 0 : par l'index si une portée est ouverte sur ce fil, sinon par
/// le parcours du jeu. `inscriptions` : celles comptées par `cache_synchro` pour les archives de
/// l'hôte (`None` sans ses compteurs : parcours du jeu), 0 pour les autres tables.
pub unsafe fn chercher(site: Site, table: usize, cle: u64, inscriptions: Option<u64>) -> usize {
    let indexe = inscriptions.and_then(|n| {
        PILE.try_with(|p| {
            let mut p = p.try_borrow_mut().ok()?;
            if p.cadres.is_empty() {
                return None;
            }
            Some(p.chercher(site, table, cle, n, verifier()))
        })
        .ok()
        .flatten()
    });
    indexe.unwrap_or_else(|| parcours(&etat(table, 0), site.suivant(), cle))
}

// ---------------------------------------------------------------------------------------------
// Mode

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Off,
    On,
    Verify,
}

/// `index_synchro=on|verify|off`, la dernière ligne l'emporte ; `on` par défaut.
pub fn mode(cfg: &str) -> Mode {
    match cfg.lines().filter_map(|l| l.trim().strip_prefix("index_synchro=")).last().map(str::trim) {
        Some("off") => Mode::Off,
        Some("verify") => Mode::Verify,
        _ => Mode::On,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings() {
        assert_eq!(mode(""), Mode::On, "on par défaut");
        assert_eq!(mode("index_synchro=off\r\n"), Mode::Off);
        assert_eq!(mode("index_synchro=verify"), Mode::Verify);
        assert_eq!(mode("index_synchro=off\nindex_synchro=on"), Mode::On, "la dernière ligne l'emporte");
    }

    /// Table du jeu reproduite : objet (+8 seaux, +0x10 nombre, +0x14 éléments), seaux terminés par
    /// la fin, nœuds de 0x30 octets (clé en +0, suivant en +0x28 ou +0x10 pour les archives
    /// inscrites) insérés en tête de seau.
    struct Essai {
        objet: Box<[u64; 4]>,
        seaux: Vec<usize>,
        noeuds: Vec<Box<[u64; 6]>>,
        /// Place du suivant, en mots de 8 octets.
        suivant: usize,
    }

    const FIN: usize = 0xfeed;

    impl Essai {
        fn new(nb: usize) -> Essai {
            let mut t = Essai { objet: Box::new([0; 4]), seaux: Vec::new(), noeuds: Vec::new(), suivant: 5 };
            t.seaux(nb);
            t
        }
        fn registre(nb: usize) -> Essai {
            let mut t = Essai { objet: Box::new([0; 4]), seaux: Vec::new(), noeuds: Vec::new(), suivant: 2 };
            t.seaux(nb);
            t
        }
        fn table(&self) -> usize {
            self.objet.as_ptr() as usize
        }
        fn nb(&self) -> usize {
            self.seaux.len() - 1
        }
        fn ecrire_objet(&mut self, elements: u32) {
            self.objet[1] = self.seaux.as_ptr() as u64;
            self.objet[2] = self.nb() as u64 | (elements as u64) << 32;
        }
        fn elements(&self) -> u32 {
            (self.objet[2] >> 32) as u32
        }
        /// Nouveau tableau de seaux (agrandissement) : les nœuds restent où ils sont.
        fn seaux(&mut self, nb: usize) {
            let elements = if self.seaux.is_empty() { 0 } else { self.elements() };
            let mut seaux = vec![0usize; nb + 1];
            seaux[nb] = FIN;
            let anciens: Vec<usize> = self.noeuds.iter().map(|n| n.as_ptr() as usize).collect();
            for &n in anciens.iter().rev() {
                let p = n as *mut u64;
                unsafe {
                    let i = (*p as u32 as usize) % nb;
                    *p.add(self.suivant) = seaux[i] as u64;
                    seaux[i] = n;
                }
            }
            self.seaux = seaux;
            self.ecrire_objet(elements);
        }
        fn inserer(&mut self, cle: u64) -> usize {
            let mut n = Box::new([0u64; 6]);
            let i = (cle as u32 as usize) % self.nb();
            n[0] = cle;
            n[self.suivant] = self.seaux[i] as u64;
            let p = n.as_ptr() as usize;
            self.seaux[i] = p;
            self.noeuds.push(n);
            let e = self.elements() + 1;
            self.ecrire_objet(e);
            p
        }
        fn retirer(&mut self, cle: u64) {
            let i = (cle as u32 as usize) % self.nb();
            let mut prec: Option<*mut u64> = None;
            let mut n = self.seaux[i];
            while n != 0 {
                let p = n as *mut u64;
                let suivant = unsafe { *p.add(self.suivant) } as usize;
                if unsafe { *p } == cle {
                    match prec {
                        Some(q) => unsafe { *q.add(self.suivant) = suivant as u64 },
                        None => self.seaux[i] = suivant,
                    }
                    let e = self.elements() - 1;
                    self.ecrire_objet(e);
                    return;
                }
                prec = Some(p);
                n = suivant;
            }
        }
    }

    /// Clés comme celles du jeu : presque toutes `(numéro << 32) | 0x0045ffff`.
    fn cle(n: u64) -> u64 {
        if n % 31 == 0 {
            n << 32 | 0x1234
        } else {
            n << 32 | 0x0045_ffff
        }
    }

    #[test]
    fn index_answers_like_the_walk() {
        let mut t = Essai::new(97);
        for n in 1..500 {
            t.inserer(cle(n));
        }
        let mut p = Pile::default();
        p.ouvrir(Portee::Gestionnaire);
        unsafe {
            let e = etat(t.table(), 0);
            for n in 0..600 {
                let k = cle(n);
                assert_eq!(p.chercher(Site::D, t.table(), k, 0, false), parcours(&e, 0x28, k), "clé {k:#x}");
            }
        }
        let c = p.fermer(0).unwrap();
        assert_eq!(c.bilan.recherches, 600);
        assert_eq!(c.bilan.trouvees, 499);
        assert_eq!(c.bilan.construits, 1, "un index, construit une fois");
    }

    #[test]
    fn inserts_after_a_miss_are_followed_through_a_rehash() {
        let mut t = Essai::new(8);
        let mut p = Pile::default();
        p.ouvrir(Portee::Construction);
        unsafe {
            for n in 1..200 {
                let k = cle(n);
                assert_eq!(p.chercher(Site::A1, t.table(), k, 0, false), 0);
                assert_eq!(p.chercher(Site::A2, t.table(), k, 0, false), 0);
                // Comme le jeu : l'agrandissement éventuel, puis le nœud lié en tête de son seau.
                if n % 50 == 0 {
                    let nb = t.nb() * 2 + 1;
                    t.seaux(nb);
                }
                let noeud = t.inserer(k);
                assert_eq!(p.chercher(Site::A1, t.table(), k, 0, true), noeud);
            }
        }
        let c = p.fermer(0).unwrap();
        assert_eq!(c.bilan.construits, 1);
        assert_eq!(c.bilan.suivies, 199);
        assert_eq!(c.bilan.ecarts, 0);
    }

    #[test]
    fn other_changes_rebuild() {
        let mut t = Essai::new(31);
        for n in 1..50 {
            t.inserer(cle(n));
        }
        let mut p = Pile::default();
        p.ouvrir(Portee::Gestionnaire);
        unsafe {
            assert_ne!(p.chercher(Site::D, t.table(), cle(5), 0, false), 0);
            // Insertion sans recherche manquée annoncée : reconstruit.
            let noeud = t.inserer(cle(60));
            assert_eq!(p.chercher(Site::D, t.table(), cle(60), 0, false), noeud);
            // Retrait : reconstruit.
            t.retirer(cle(5));
            assert_eq!(p.chercher(Site::D, t.table(), cle(5), 0, false), 0);
            // Archives inscrites : une inscription comptée reconstruit, même table inchangée.
            let mut r = Essai::registre(31);
            for n in 1..50 {
                r.inserer(cle(n));
            }
            assert_ne!(p.chercher(Site::C, r.table(), cle(6), 7, false), 0);
            assert_ne!(p.chercher(Site::C, r.table(), cle(6), 8, false), 0);
            assert_eq!(p.chercher(Site::C, r.table(), cle(70), 8, false), 0);
        }
        let c = p.fermer(0).unwrap();
        // D : 1 + insertion + retrait ; C : 1 + inscription.
        assert_eq!(c.bilan.construits, 5);
        assert_eq!(c.bilan.suivies, 0);
    }

    #[test]
    fn a_missed_lookup_without_an_insert_changes_nothing() {
        let mut t = Essai::new(31);
        t.inserer(cle(1));
        let mut p = Pile::default();
        p.ouvrir(Portee::Lecture);
        unsafe {
            assert_eq!(p.chercher(Site::B, t.table(), cle(2), 0, false), 0);
            assert_ne!(p.chercher(Site::B, t.table(), cle(1), 0, false), 0);
            // L'attente a été oubliée : une insertion d'une autre clé reconstruit.
            t.inserer(cle(3));
            assert_ne!(p.chercher(Site::B, t.table(), cle(3), 0, false), 0);
        }
        let c = p.fermer(0).unwrap();
        assert_eq!((c.bilan.construits, c.bilan.suivies), (2, 0));
    }

    #[test]
    fn unreadable_tables_fall_back_to_the_walk() {
        let mut t = Essai::new(7);
        for n in 1..20 {
            t.inserer(cle(n));
        }
        // Nombre d'éléments faux : l'index refuse la table.
        t.ecrire_objet(3);
        let mut p = Pile::default();
        p.ouvrir(Portee::Gestionnaire);
        unsafe {
            assert_ne!(p.chercher(Site::D, t.table(), cle(10), 0, true), 0);
            assert_eq!(p.chercher(Site::D, t.table(), cle(40), 0, true), 0);
        }
        let c = p.fermer(0).unwrap();
        assert_eq!(c.bilan.illisibles, 2);
        assert_eq!(c.bilan.parcours, 0);
    }

    #[test]
    fn scopes_nest_and_drop_their_indexes() {
        let mut t = Essai::new(31);
        t.inserer(cle(1));
        let mut p = Pile::default();
        let exterieure = p.ouvrir(Portee::Gestionnaire);
        unsafe {
            p.chercher(Site::D, t.table(), cle(1), 0, false);
            let interieure = p.ouvrir(Portee::Lecture);
            // L'index de la portée englobante sert.
            p.chercher(Site::D, t.table(), cle(1), 0, false);
            let c = p.fermer(interieure).unwrap();
            assert_eq!((c.bilan.recherches, c.bilan.construits, c.index.len()), (1, 0, 0));
        }
        let c = p.fermer(exterieure).unwrap();
        assert_eq!((c.bilan.recherches, c.index.len()), (1, 1));
        assert!(p.cadres.is_empty());
        assert!(p.fermer(0).is_none());
    }
}
