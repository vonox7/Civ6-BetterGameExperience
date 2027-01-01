//! La loyauté des villes dans le contrôle de synchro, la part commune à Windows (loyaute.rs, voir son
//! en-tête) et à macOS (macos_loyaute.rs) : les clés, les deux variables ajoutées à l'archive, ce qui est
//! déclaré à l'hôte, ce qu'il compare, le refus. Chaque plateforme fournit la place de la loyauté dans le
//! GameCore chargé (`place_pour`) et accroche [`avant_construction`], [`avant_controle`] et
//! [`apres_controle`]. Les décalages sont ceux de Windows, puis ceux de macOS (relevés : macos_loyaute.rs).

use super::log;
use super::super::archives::{
    est_du_type, inscrite, noeud, noeuds, selon, vfn, wr, AR_KEY, AR_MGR, AR_REGISTERED, AR_VARS, AR_VARS_CAP, AR_VARS_END, MGR_BUCKETS,
    MGR_NODE_ARCHIVE, MGR_NODE_NEXT, MGR_REGISTER, MGR_UNREGISTER, SANS_CLE,
};
use super::super::exe::rd;
use super::super::synchro_commune;
use super::place_pour;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

/// Nom de l'archive, que son constructeur désigne.
pub const NOM: &[u8] = b"City::CulturalIdentity";
const NOM_VILLE: &[u8] = b"City";
/// L'archive d'une ville, dans la ville.
const VILLE_ARCHIVE: usize = 0x08;
/// La ville d'une loyauté.
const LOYAUTE_VILLE: usize = selon(0x90, 0x98);
/// Variables de l'archive, celles de Gathering Storm ; la première est `m_xLoyalty`.
const VARIABLES: usize = 14;
const PREMIERE: usize = selon(0x98, 0xa0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// La loyauté, dans la ville.
    pub loyaute: usize,
    /// Le sens et les tours restants, dans la loyauté.
    pub derives: [usize; 2],
}

/// Types de composant dans une clé d'archive : une ville, et la loyauté (celui de
/// `Player::CulturalIdentity`, dont le numéro est 0 ; celui d'une ville ne l'est jamais).
const TYPE_VILLE: u64 = 2;
const TYPE_LOYAUTE: u64 = 0x2b;
/// Table virtuelle d'une archive : enregistre le nom d'une variable.
const AR_NOMMER: usize = selon(0x10, 0x18);
// Contrôle d'un client : joueur, archives déclarées (voir `reparation_synchro`).
const MSG_PLAYER: usize = selon(0x24, 0x28);
const MSG_BUCKETS: usize = 0x48;
const MSG_NODE_NEXT: usize = 0x28;
pub(super) type Fn2 = unsafe extern "C-unwind" fn(usize, usize) -> usize;
type Fn3 = unsafe extern "C-unwind" fn(usize, usize, usize) -> usize;

/// macOS : la fonction du jeu qui ajoute une variable à une archive et agrandit son vecteur au besoin. 0 :
/// elles vont dans la place que le vecteur a en plus, sinon la loyauté reste hors du contrôle.
pub(super) static AJOUTER: AtomicUsize = AtomicUsize::new(0);

fn type_de(cle: u64) -> u64 {
    cle >> 16 & 0xffff
}

/// Clé de la loyauté de la ville `ville` ; `None` si ce n'est pas la clé d'une ville.
fn cle_loyaute(ville: u64) -> Option<u64> {
    (type_de(ville) == TYPE_VILLE && ville >> 32 != 0).then_some(ville & !0xffff_0000 | TYPE_LOYAUTE << 16)
}

/// Clé de la ville dont `cle` est la loyauté.
fn cle_ville(cle: u64) -> Option<u64> {
    (type_de(cle) == TYPE_LOYAUTE && cle >> 32 != 0).then_some(cle & !0xffff_0000 | TYPE_VILLE << 16)
}

/// La loyauté de la ville dont `archive` est l'archive, si tout y est comme attendu.
unsafe fn loyaute_de(mgr: usize, archive: usize, place: usize) -> Option<usize> {
    let ville = archive - VILLE_ARCHIVE;
    let l = ville + place;
    (rd::<usize>(l + AR_MGR) == mgr && rd::<usize>(l + LOYAUTE_VILLE) == ville && est_du_type(l, NOM)).then_some(l)
}

/// Une variable ajoutée : celle du jeu (table virtuelle, archive, valeur), puis la valeur au dernier
/// contrôle.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Derivee {
    table: usize,
    archive: usize,
    valeur: i32,
    vue: i32,
}

const NOMS_DERIVES: [&[u8]; 2] = [b"m_eLoyaltyDirection\0", b"m_iTurnsToConversion\0"];
/// Les variables ajoutées, par archive. Une archive détruite garde les siennes pour la suivante à la même
/// adresse.
static DERIVEES: Mutex<BTreeMap<usize, Box<[Derivee; 2]>>> = Mutex::new(BTreeMap::new());

/// Les deux variables ajoutées de la loyauté `l`, ajoutées maintenant si elles n'y sont pas ; `None` si
/// ses variables ne sont pas celles attendues.
unsafe fn derivees(l: usize) -> Option<*mut [Derivee; 2]> {
    let (debut, fin, bout) = (rd::<usize>(l + AR_VARS), rd::<usize>(l + AR_VARS_END), rd::<usize>(l + AR_VARS_CAP));
    if debut == 0 || fin < debut || bout < fin {
        return None;
    }
    let n = (fin - debut) / 8;
    let mut t = DERIVEES.lock().unwrap_or_else(|e| e.into_inner());
    if n == VARIABLES + 2 {
        let d = t.get_mut(&l)?;
        let ici = (0..2).all(|i| rd::<usize>(debut + 8 * (VARIABLES + i)) == &d[i] as *const Derivee as usize);
        return ici.then_some(&mut **d as *mut _);
    }
    let modele = l + PREMIERE;
    let ajouter = AJOUTER.load(Ordering::Relaxed);
    if n != VARIABLES || ajouter == 0 && bout - fin < 16 || rd::<usize>(debut) != modele || rd::<usize>(modele + 8) != l {
        return None;
    }
    let d = t.entry(l).or_default();
    **d = [Derivee { table: rd::<usize>(modele), archive: l, valeur: 0, vue: 0 }; 2];
    let d = &mut **d as *mut [Derivee; 2];
    for i in 0..2 {
        let v = d as usize + i * std::mem::size_of::<Derivee>();
        if ajouter == 0 {
            wr(fin + 8 * i, v);
            wr(l + AR_VARS_END, fin + 8 * (i + 1));
        } else {
            std::mem::transmute::<usize, Fn2>(ajouter)(l, v);
        }
    }
    // Leur nom, comme le constructeur d'une variable : il sert aux journaux du jeu.
    for (i, nom) in NOMS_DERIVES.iter().enumerate() {
        let debut = nom.as_ptr() as usize;
        let texte = [debut, debut + nom.len() - 1, debut + nom.len()];
        vfn::<Fn3>(l, AR_NOMMER)(l, d as usize + i * std::mem::size_of::<Derivee>(), texte.as_ptr() as usize);
    }
    Some(d)
}

/// Avant un contrôle : les valeurs du jeu.
unsafe fn relever(l: usize, d: *mut [Derivee; 2], champs: [usize; 2]) {
    for (v, champ) in (*d).iter_mut().zip(champs) {
        v.valeur = rd::<i32>(l + champ);
        v.vue = v.valeur;
    }
}

/// Après une réparation : rend au jeu celles qu'un delta a changées. Rend si c'est arrivé.
unsafe fn rendre(l: usize, d: *mut [Derivee; 2], champs: [usize; 2]) -> bool {
    let mut change = false;
    for (v, champ) in (*d).iter_mut().zip(champs) {
        if v.valeur != v.vue {
            wr::<i32>(l + champ, v.valeur);
            v.vue = v.valeur;
            change = true;
        }
    }
    change
}

/// Une loyauté inscriptible : sa clé, l'archive, ses variables ajoutées et leurs champs.
struct Loyaute {
    cle: u64,
    archive: usize,
    derivees: *mut [Derivee; 2],
    champs: [usize; 2],
}

/// Les villes inscrites et leur loyauté. Relevées avant tout changement du gestionnaire.
unsafe fn loyautes(mgr: usize) -> Vec<Loyaute> {
    let mut out = Vec::new();
    for n in noeuds(mgr + MGR_BUCKETS, MGR_NODE_NEXT) {
        let Some(cle) = cle_loyaute(rd::<u64>(n)) else { continue };
        let archive = rd::<usize>(n + MGR_NODE_ARCHIVE);
        if archive == 0 || !est_du_type(archive, NOM_VILLE) {
            continue;
        }
        let Some(place) = place_pour(rd::<usize>(archive)) else { return Vec::new() };
        if let Some(l) = loyaute_de(mgr, archive, place.loyaute) {
            if let Some(d) = derivees(l) {
                out.push(Loyaute { cle, archive: l, derivees: d, champs: place.derives });
            }
        }
    }
    out
}

/// Comme le jeu (`180996680` ; macOS : `FAutoArchive::SetID`, `0x1015fe61c` et `0x1016ee9e0`) : désinscrit, change la clé, inscrit. Rend vrai si l'archive est inscrite
/// sous `cle`.
unsafe fn donner_cle(archive: usize, cle: u64) -> bool {
    if rd::<u64>(archive + AR_KEY) != cle {
        let mgr = rd::<usize>(archive + AR_MGR);
        if rd::<u8>(archive + AR_REGISTERED) != 0 {
            vfn::<Fn2>(mgr, MGR_UNREGISTER)(mgr, archive);
            wr::<u8>(archive + AR_REGISTERED, 0);
        }
        wr::<u64>(archive + AR_KEY, cle);
        // Jamais à la place d'une autre archive : l'inscription du jeu l'écraserait.
        if cle != SANS_CLE {
            if inscrite(mgr, cle).is_none() && vfn::<Fn2>(mgr, MGR_REGISTER)(mgr, archive) as u8 != 0 {
                wr::<u8>(archive + AR_REGISTERED, 1);
            } else {
                wr::<u64>(archive + AR_KEY, SANS_CLE);
            }
        }
    }
    cle != SANS_CLE && rd::<u8>(archive + AR_REGISTERED) != 0
}

/// Retire sa clé à cette loyauté (`creation_sur_place`, pour une ville que l'hôte n'a pas).
pub unsafe fn sans_cle(archive: usize) {
    donner_cle(archive, SANS_CLE);
}

/// La loyauté d'une ville que le client vient de créer (`creation_sur_place`) : ses variables ajoutées,
/// puis les données de création de l'hôte (`lire`), puis sa clé. Ses champs dérivés suivent après le
/// gestionnaire d'origine (`apres_instantane`). Rend son archive.
pub unsafe fn creer(mgr: usize, cle: u64, lire: impl FnOnce(usize)) -> Result<usize, String> {
    let ville = cle_ville(cle).ok_or("not a city loyalty key")?;
    let archive = inscrite(mgr, ville)
        .filter(|&a| a != 0 && est_du_type(a, NOM_VILLE))
        .ok_or("its city is missing")?;
    let place = place_pour(rd::<usize>(archive)).ok_or("GameCore not recognised")?;
    let l = loyaute_de(mgr, archive, place.loyaute).ok_or("its city has no loyalty where expected")?;
    if rd::<u8>(l + AR_REGISTERED) != 0 {
        return Err("its city's loyalty already has a key".into());
    }
    // L'hôte en envoie toutes les variables, les deux ajoutées comprises.
    derivees(l).ok_or("unexpected loyalty variables")?;
    lire(l);
    if !donner_cle(l, cle) {
        return Err("not registered".into());
    }
    Ok(l)
}

/// Donne leur clé à celles que `voulue` retient, avec leurs champs dérivés du moment, la retire aux
/// autres. Rend combien en ont une.
unsafe fn appliquer(mgr: usize, voulue: impl Fn(u64) -> bool) -> usize {
    let mut n = 0;
    for l in loyautes(mgr) {
        if donner_cle(l.archive, if voulue(l.cle) { l.cle } else { SANS_CLE }) {
            relever(l.archive, l.derivees, l.champs);
            n += 1;
        }
    }
    n
}

// ------------------------------------------------------------------ client

/// L'hôte qui n'a pas voulu de ces archives : (partie réseau, joueur).
static REFUS: Mutex<Option<(u32, i32)>> = Mutex::new(None);
pub(super) static INSTALLED: AtomicBool = AtomicBool::new(false);
/// Noté une fois : l'hôte a notre niveau, mais ce client ne refait pas les objets.
static SANS_CREATION: AtomicBool = AtomicBool::new(false);
/// Dernier état noté : client (nombre d'archives déclarées), hôte (joueurs qui en déclarent).
static DERNIER: AtomicUsize = AtomicUsize::new(0);
static JOUEURS: Mutex<u64> = Mutex::new(0);
/// Host: the players whose check was seen at least once, so that `JOUEURS` is known for them.
static SEEN: Mutex<u64> = Mutex::new(0);
/// Le contrôle en cours vient d'un client qui a le niveau de synchro.
static NIVEAU_DU_CLIENT: AtomicBool = AtomicBool::new(false);
/// Lignes écrites depuis le chargement de la partie.
static LOGS: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 500;

pub(super) fn log_limited(msg: &str) {
    if LOGS.fetch_add(1, Ordering::Relaxed) < MAX_LOGS {
        log(&format!("loyalty check: {msg}"));
    }
}

/// Une partie se charge : le journal retrouve toutes ses lignes.
pub fn nouvelle_partie() {
    LOGS.store(0, Ordering::Relaxed);
}

/// Le réglage `loyaute_synchro` (dernière occurrence ; `on` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("loyaute_synchro=")).last().map(str::trim) != Some("off")
}

/// Déclarer ces archives : l'hôte les connaît, et ne les a pas refusées.
fn declarees(connues: bool, partie: Option<(u32, i32)>, refus: Option<(u32, i32)>) -> bool {
    connues && partie.is_some() && refus != partie
}

fn refus() -> Option<(u32, i32)> {
    *REFUS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cet hôte de cette partie n'a pas voulu de ces archives.
pub fn refusees_par(partie: (u32, i32)) -> bool {
    refus() == Some(partie)
}

/// Plus d'hôte reconnu (`synchro_commune`) : le prochain repart de zéro.
pub fn oublier_refus() {
    *REFUS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Avant que ce client construise son contrôle : la loyauté de ses villes, déclarée ou non. `creation` :
/// ce client peut-il refaire les objets que l'hôte lui envoie ?
pub(super) unsafe fn avant_construction(mgr: usize, creation: impl Fn() -> bool) {
    if mgr == 0 {
        return;
    }
    // Les déclarer dit aussi à l'hôte que ce client refait les modificateurs qu'il lui envoie.
    let connues = synchro_commune::avec_hote(mgr);
    let pret = connues && creation();
    if connues && !pret && !SANS_CREATION.swap(true, Ordering::Relaxed) {
        log_limited("not reported to the host: in-place creation is off or GameCore not recognised");
    }
    let oui = declarees(pret, synchro_commune::partie(mgr), refus());
    let n = appliquer(mgr, |_| oui);
    let avant = DERNIER.swap(n, Ordering::Relaxed);
    if (avant == 0) != (n == 0) {
        log_limited(&match n {
            0 => "city loyalty no longer reported to the host".to_string(),
            _ => format!("{n} city loyalty archive(s) reported to the host"),
        });
    }
}

/// Une archive de la liste des absentes chez l'hôte est la loyauté d'une ville qui n'y est pas.
fn refusees(absentes: &[u64]) -> usize {
    absentes.iter().filter(|&&c| cle_ville(c).is_some_and(|v| !absentes.contains(&v))).count()
}

/// Appelé par `creation_sur_place` avant le gestionnaire d'origine de l'instantané, chez un client, avec
/// les clés des archives absentes chez l'hôte.
pub unsafe fn instantane(mgr: usize, absentes: &[u64]) {
    if !INSTALLED.load(Ordering::Relaxed) {
        return;
    }
    let n = refusees(absentes);
    if n == 0 {
        return;
    }
    if let Some(p) = synchro_commune::partie(mgr) {
        *REFUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
        log_limited(&format!("the host (player {}) does not know {n} city loyalty archive(s), no longer reported to it", p.1));
    }
    appliquer(mgr, |_| false);
    DERNIER.store(0, Ordering::Relaxed);
}

/// Appelé par `creation_sur_place` après le gestionnaire d'origine, chez un client.
pub unsafe fn apres_instantane(mgr: usize) {
    if !INSTALLED.load(Ordering::Relaxed) {
        return;
    }
    let inscrites = loyautes(mgr).into_iter().filter(|l| rd::<u8>(l.archive + AR_REGISTERED) != 0);
    let n = inscrites.filter(|l| rendre(l.archive, l.derivees, l.champs)).count();
    if n != 0 {
        log_limited(&format!("direction or turns left of {n} city loyalty archive(s) set to the host's"));
    }
}

// ------------------------------------------------------------------ hôte

/// Le contrôle que l'hôte traite vient-il d'un client qui a le niveau de synchro ? Lui seul y déclare la
/// loyauté de ses villes.
pub fn client_au_niveau() -> bool {
    NIVEAU_DU_CLIENT.load(Ordering::Relaxed)
}

/// Chez l'hôte, pour un client qui a le niveau : la loyauté qu'il déclare, et celle d'une ville qu'il
/// n'a pas, dont l'hôte lui envoie alors les données de création avec celles de la ville.
fn comparee(declaree: impl Fn(u64) -> bool, cle: u64) -> bool {
    declaree(cle) || cle_ville(cle).is_some_and(|v| !declaree(v))
}

/// Will the next check of this player list the loyalty of its cities? As the last one did; a player not
/// seen yet does, as each one that sends short checks. A wrong guess costs one exchange, and is known after.
fn expected(seen: u64, reports: u64, player: i32) -> bool {
    (0..64).contains(&player) && (seen >> player & 1 == 0 || reports >> player & 1 != 0)
}

/// Before the host compares a short check (`synchro_compacte`): the loyalty of its cities as of now, as the
/// client had it when it built its own. [`avant_controle`] needs the client's rows, so it comes only after
/// the comparison: without this, each new city and each change of direction looked like a difference.
pub unsafe fn before_digest(mgr: usize, player: i32) {
    if mgr == 0 || !INSTALLED.load(Ordering::Relaxed) {
        return;
    }
    let seen = *SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let reports = *JOUEURS.lock().unwrap_or_else(|e| e.into_inner());
    let yes = expected(seen, reports, player);
    appliquer(mgr, |_| yes);
}

/// Avant que l'hôte traite le contrôle `msg` d'un client.
pub(super) unsafe fn avant_controle(mgr: usize, msg: usize) {
    if mgr == 0 || msg == 0 {
        return;
    }
    let declaree = |cle| noeud(msg + MSG_BUCKETS, MSG_NODE_NEXT, cle).is_some();
    let n = appliquer(mgr, declaree);
    if n != 0 {
        appliquer(mgr, |cle| comparee(declaree, cle));
    }
    NIVEAU_DU_CLIENT.store(n != 0, Ordering::Relaxed);
    let joueur = rd::<i32>(msg + MSG_PLAYER);
    if (0..64).contains(&joueur) {
        *SEEN.lock().unwrap_or_else(|e| e.into_inner()) |= 1 << joueur;
        let mut j = JOUEURS.lock().unwrap_or_else(|e| e.into_inner());
        if (*j >> joueur & 1 != 0) != (n != 0) {
            *j ^= 1 << joueur;
            log_limited(&format!("player {joueur} reports {n} city loyalty archive(s)"));
        }
    }
}

/// Le contrôle est traité.
pub(super) fn apres_controle() {
    NIVEAU_DU_CLIENT.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::super::archives::{AR_TYPE, AR_TYPE_END};

    #[test]
    fn loyalty_before_a_short_check() {
        assert!(expected(0, 0, 2), "not seen yet");
        assert!(expected(0b100, 0b100, 2), "listed it last time");
        assert!(!expected(0b100, 0, 2), "did not list it last time");
        assert!(expected(0b010, 0, 2), "another player's check says nothing");
        assert!(!expected(0, 0, -1));
    }

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(!enabled("loyaute_synchro=off\n"));
        assert!(enabled("loyaute_synchro=off\nloyaute_synchro=on\n"));
    }

    fn cle(joueur: u16, genre: u64, numero: u32) -> u64 {
        joueur as u64 | genre << 16 | (numero as u64) << 32
    }

    #[test]
    fn keys() {
        let ville = cle(62, TYPE_VILLE, 0x0003_0001);
        assert_eq!(cle_loyaute(ville), Some(cle(62, TYPE_LOYAUTE, 0x0003_0001)));
        assert_eq!(cle_ville(cle_loyaute(ville).unwrap()), Some(ville));
        // Une autre archive, la loyauté d'un joueur, un numéro nul.
        assert_eq!(cle_loyaute(cle(62, 3, 0x0003_0001)), None);
        assert_eq!(cle_ville(cle(62, TYPE_LOYAUTE, 0)), None);
        assert_eq!(cle_loyaute(cle(62, TYPE_VILLE, 0)), None);
    }

    /// Chez l'hôte : la loyauté déclarée, et celle d'une ville que le client n'a pas ; pas celle d'une ville
    /// qu'il a sans la déclarer.
    #[test]
    fn compared_by_the_host() {
        let (v1, v2, v3) = (cle(1, TYPE_VILLE, 0x1_0000), cle(1, TYPE_VILLE, 0x2_0001), cle(2, TYPE_VILLE, 0x1_0000));
        let declarees = [v1, cle_loyaute(v1).unwrap(), v2];
        let declaree = |c| declarees.contains(&c);
        assert!(comparee(declaree, cle_loyaute(v1).unwrap()));
        assert!(!comparee(declaree, cle_loyaute(v2).unwrap()));
        assert!(comparee(declaree, cle_loyaute(v3).unwrap()));
        assert!(!comparee(declaree, cle(1, 3, 0x1_0000)));
    }

    #[test]
    fn reported_to() {
        assert!(declarees(true, Some((7, 0)), None));
        assert!(!declarees(false, Some((7, 0)), None));
        assert!(!declarees(true, None, None));
        // Refusé : par cet hôte dans cette partie seulement.
        assert!(!declarees(true, Some((7, 0)), Some((7, 0))));
        assert!(declarees(true, Some((8, 0)), Some((7, 0))));
        assert!(declarees(true, Some((7, 1)), Some((7, 0))));
    }

    /// Une loyauté absente chez l'hôte avec sa ville n'est pas un refus ; sans elle, si.
    #[test]
    fn refusal() {
        let (a, b) = (cle(1, TYPE_VILLE, 0x1_0000), cle(1, TYPE_VILLE, 0x2_0001));
        let (la, lb) = (cle_loyaute(a).unwrap(), cle_loyaute(b).unwrap());
        assert_eq!(refusees(&[]), 0);
        assert_eq!(refusees(&[la, a, cle(1, 0x3f, 5)]), 0);
        assert_eq!(refusees(&[la, a, lb]), 1);
        assert_eq!(refusees(&[cle(1, TYPE_LOYAUTE, 0)]), 0);
    }

    // Gestionnaire factice : un seau, des nœuds {clé, archive, suivant}.
    unsafe extern "C-unwind" fn inscrire(mgr: usize, archive: usize) -> usize {
        let seau = rd::<usize>(mgr + MGR_BUCKETS);
        let n = Box::into_raw(Box::new([rd::<u64>(archive + AR_KEY) as usize, archive, rd::<usize>(seau)])) as usize;
        wr(seau, n);
        1
    }

    unsafe extern "C-unwind" fn desinscrire(mgr: usize, archive: usize) -> usize {
        let seau = rd::<usize>(mgr + MGR_BUCKETS);
        let mut at = seau;
        while rd::<usize>(at) != 0 {
            let n = rd::<usize>(at);
            if rd::<u64>(n) == rd::<u64>(archive + AR_KEY) {
                wr(at, rd::<usize>(n + MGR_NODE_NEXT));
                drop(Box::from_raw(n as *mut [usize; 3]));
                return 0;
            }
            at = n + MGR_NODE_NEXT;
        }
        0
    }

    const PLACE_TEST: usize = 0x200;
    const CHAMPS: [usize; 2] = [0x200, 0x204];

    static NOMMEES: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());

    unsafe extern "C-unwind" fn nommer(archive: usize, _var: usize, texte: usize) -> usize {
        let (d, f) = (rd::<usize>(texte), rd::<usize>(texte + 8));
        let nom = std::str::from_utf8(std::slice::from_raw_parts(d as *const u8, f - d)).unwrap().to_string();
        NOMMEES.lock().unwrap().push((archive, nom));
        0
    }

    struct Jeu {
        _archive: Box<[usize; 4]>,
        mgr: Box<[usize; 8]>,
        _table: Box<[usize; 2]>,
        _seaux: Box<[usize; 2]>,
    }

    impl Jeu {
        fn new() -> Jeu {
            let table = Box::new([inscrire as Fn2 as usize, desinscrire as Fn2 as usize]);
            let seaux = Box::new([0usize; 2]);
            let mut mgr = Box::new([0usize; 8]);
            mgr[0] = table.as_ptr() as usize;
            mgr[MGR_BUCKETS / 8] = seaux.as_ptr() as usize;
            mgr[MGR_BUCKETS / 8 + 1] = 1;
            let mut archive = Box::new([0usize; 4]);
            archive[AR_NOMMER / 8] = nommer as Fn3 as usize;
            Jeu { _archive: archive, mgr, _table: table, _seaux: seaux }
        }

        fn mgr(&mut self) -> usize {
            self.mgr.as_mut_ptr() as usize
        }

        /// Une ville inscrite sous `cle`, sa loyauté sans clé. Rend l'adresse de la loyauté.
        unsafe fn ville(&mut self, cle: u64) -> usize {
            let mgr = self.mgr();
            // Jamais libérée : `NOMMEES` et `DERIVEES` gardent son adresse.
            let ville = Box::leak(Box::new([0usize; 0xa0])).as_mut_ptr() as usize;
            let l = ville + PLACE_TEST;
            for (a, nom) in [(ville + VILLE_ARCHIVE, NOM_VILLE), (l, NOM)] {
                wr(a + AR_MGR, mgr);
                wr(a + AR_KEY, SANS_CLE);
                wr(a + AR_TYPE, nom.as_ptr() as usize);
                wr(a + AR_TYPE_END, nom.as_ptr() as usize + nom.len());
            }
            // Ses variables, avec la place qu'un vecteur de 14 a en plus.
            let vars = Box::leak(Box::new([0usize; 19])).as_mut_ptr() as usize;
            wr(vars, l + PREMIERE);
            wr(l, self._archive.as_ptr() as usize);
            wr(l + PREMIERE, 0x1234usize);
            wr(l + PREMIERE + 8, l);
            wr(l + AR_VARS, vars);
            wr(l + AR_VARS_END, vars + 8 * VARIABLES);
            wr(l + AR_VARS_CAP, vars + 8 * 19);
            wr(l + LOYAUTE_VILLE, ville);
            assert!(donner_cle(ville + VILLE_ARCHIVE, cle));
            l
        }
    }

    /// Un client qui ne déclare la loyauté d'aucune ville n'a pas le niveau : l'hôte ne lui envoie pas de
    /// modificateur à refaire.
    #[test]
    fn client_without_the_level() {
        let mut j = Jeu::new();
        // Son contrôle : aucune archive déclarée.
        let seaux = [0usize; 2];
        let mut msg = [0usize; 0x10];
        msg[MSG_BUCKETS / 8] = seaux.as_ptr() as usize;
        msg[MSG_BUCKETS / 8 + 1] = 1;
        assert!(!client_au_niveau());
        unsafe { avant_controle(j.mgr(), msg.as_ptr() as usize) };
        assert!(!client_au_niveau());
        // Ce qu'un client au niveau laisse ne dure que son contrôle.
        NIVEAU_DU_CLIENT.store(true, Ordering::Relaxed);
        apres_controle();
        assert!(!client_au_niveau());
    }

    /// Les loyautés sont reconnues à leur ville, et un écart à ce qui est attendu les écarte.
    #[test]
    fn recognition() {
        let mut j = Jeu::new();
        unsafe {
            let l = j.ville(cle(1, TYPE_VILLE, 0x1_0000));
            let (mgr, ville) = (j.mgr(), l - PLACE_TEST + VILLE_ARCHIVE);
            assert_eq!(loyaute_de(mgr, ville, PLACE_TEST), Some(l));
            assert_eq!(loyaute_de(mgr, ville, PLACE_TEST + 8), None);
            assert_eq!(loyaute_de(mgr + 8, ville, PLACE_TEST), None);
            wr(l + LOYAUTE_VILLE, ville);
            assert_eq!(loyaute_de(mgr, ville, PLACE_TEST), None);
        }
    }

    /// Les deux variables ajoutées : une fois, nommées, du type de la première, reprises par l'archive
    /// suivante à la même adresse. Rien si les variables ne sont pas celles attendues.
    #[test]
    fn derived_variables() {
        let mut j = Jeu::new();
        unsafe {
            let l = j.ville(cle(1, TYPE_VILLE, 0x1_0000));
            let vars = rd::<usize>(l + AR_VARS);
            let d = derivees(l).unwrap();
            assert_eq!(rd::<usize>(l + AR_VARS_END), vars + 8 * (VARIABLES + 2));
            for i in 0..2 {
                let v = rd::<usize>(vars + 8 * (VARIABLES + i));
                assert_eq!(v, &(*d)[i] as *const Derivee as usize);
                assert_eq!((rd::<usize>(v), rd::<usize>(v + 8)), (0x1234, l));
            }
            assert_eq!(derivees(l), Some(d), "once");
            assert_eq!(rd::<usize>(l + AR_VARS_END), vars + 8 * (VARIABLES + 2));
            let noms: Vec<String> = NOMMEES.lock().unwrap().iter().filter(|n| n.0 == l).map(|n| n.1.clone()).collect();
            assert_eq!(noms, ["m_eLoyaltyDirection", "m_iTurnsToConversion"]);
            // Une nouvelle archive à la même adresse.
            wr(l + AR_VARS_END, vars + 8 * VARIABLES);
            wr(l + PREMIERE, 0x5678usize);
            assert_eq!(derivees(l), Some(d));
            assert_eq!((*d)[0].table, 0x5678);
            // Les variables d'un autre, une de moins, plus de place, une autre première variable.
            wr(vars + 8 * VARIABLES, 0x99usize);
            assert_eq!(derivees(l), None);
            wr(l + AR_VARS_END, vars + 8 * (VARIABLES - 1));
            assert_eq!(derivees(l), None);
            wr(l + AR_VARS_END, vars + 8 * VARIABLES);
            wr(l + AR_VARS_CAP, vars + 8 * (VARIABLES + 1));
            assert_eq!(derivees(l), None);
            wr(l + AR_VARS_CAP, vars + 8 * 19);
            wr(vars, l);
            assert_eq!(derivees(l), None);
        }
    }

    /// Relevés avant un contrôle, rendus seulement si un delta les a changés : ce que le jeu a calculé
    /// entre-temps reste.
    #[test]
    fn derived_values() {
        let mut j = Jeu::new();
        unsafe {
            let l = j.ville(cle(1, TYPE_VILLE, 0x1_0000));
            let d = derivees(l).unwrap();
            let jeu = |l: usize| CHAMPS.map(|c| rd::<i32>(l + c));
            wr::<i32>(l + CHAMPS[0], 2);
            wr::<i32>(l + CHAMPS[1], -1);
            relever(l, d, CHAMPS);
            assert_eq!(((*d)[0].valeur, (*d)[1].valeur), (2, -1));
            assert!(!rendre(l, d, CHAMPS));
            wr::<i32>(l + CHAMPS[1], 5);
            assert!(!rendre(l, d, CHAMPS));
            assert_eq!(jeu(l), [2, 5], "no delta: the game's values stay");
            (*d)[0].valeur = 1;
            assert!(rendre(l, d, CHAMPS));
            assert_eq!(jeu(l), [1, 5]);
            assert!(!rendre(l, d, CHAMPS), "once");
        }
    }

    /// La clé donnée inscrit, retirée désinscrit, deux fois la même ne change rien, et une clé déjà prise
    /// reste à son archive.
    #[test]
    fn keying() {
        let mut j = Jeu::new();
        unsafe {
            let (a, b) = (cle(1, TYPE_VILLE, 0x1_0000), cle(2, TYPE_VILLE, 0x1_0001));
            let (la, lb) = (j.ville(a), j.ville(b));
            let mgr = j.mgr();
            let la_cle = cle_loyaute(a).unwrap();
            let sous = |c: u64| inscrite(mgr, c);
            assert_eq!(noeuds(mgr + MGR_BUCKETS, MGR_NODE_NEXT).len(), 2);
            for _ in 0..2 {
                assert!(donner_cle(la, la_cle));
                assert_eq!((sous(la_cle), rd::<u8>(la + AR_REGISTERED)), (Some(la), 1));
                assert_eq!(noeuds(mgr + MGR_BUCKETS, MGR_NODE_NEXT).len(), 3);
            }
            assert!(!donner_cle(lb, la_cle));
            assert_eq!((sous(la_cle), rd::<u64>(lb + AR_KEY), rd::<u8>(lb + AR_REGISTERED)), (Some(la), SANS_CLE, 0));
            for _ in 0..2 {
                assert!(!donner_cle(la, SANS_CLE));
                assert_eq!((sous(la_cle), rd::<u8>(la + AR_REGISTERED)), (None, 0));
            }
            assert_eq!(noeuds(mgr + MGR_BUCKETS, MGR_NODE_NEXT).len(), 2);
        }
    }
}
