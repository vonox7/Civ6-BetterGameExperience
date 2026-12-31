//! Le suivi d'un instantané par le client, commun à Windows et à macOS (voir l'en-tête de
//! `creation_sur_place.rs`) : le relevé de ce qui est d'un seul côté, la réparation, l'appel au
//! gestionnaire d'origine, la décision (accusé ou rechargement complet) et ce qui suit.
//!
//! Le module qui pose le détour (`creation_sur_place.rs`, `macos_creation_sur_place.rs`) donne : `log`,
//! `archives`, `loyaute`, `relecture_sur_place`, `synchro_commune` ; `outils` (les pièces de GameCore) ;
//! `partie_de` ; et, pour la demande du rechargement complet, `avant_l_appel`, `demandee` et `demander`.

use super::archives::{inscrite, noeuds, type_de};
use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

pub(super) type Fn1 = unsafe extern "C-unwind" fn(usize) -> usize;
pub(super) type Fn2 = unsafe extern "C-unwind" fn(usize, usize) -> usize;
pub(super) type FnU32 = unsafe extern "C-unwind" fn(usize, u32) -> usize;
pub(super) type FnEcrire = unsafe extern "C-unwind" fn(usize, usize, u32) -> usize;
pub(super) type FnJoueur = unsafe extern "C-unwind" fn(i32) -> usize;
pub(super) type FnBool = unsafe extern "C-unwind" fn(usize) -> u8;
pub(super) type Fn0 = unsafe extern "C-unwind" fn() -> usize;
pub(super) type FnCle = unsafe extern "C-unwind" fn(usize, u64);
pub(super) type FnPreparer = unsafe extern "C-unwind" fn(usize, usize, u8);
pub(super) type FnEvenement = unsafe extern "C-unwind" fn(usize, usize, usize, u32, u32) -> u32;
pub(super) type FnEvenementLieu = unsafe extern "C-unwind" fn(usize, usize, u32, u32) -> u32;
/// Écriture d'octets dans le flux du jeu, retour à une position.
pub(super) type FnEcrireFlux = unsafe extern "C-unwind" fn(usize, usize, TailleFlux) -> usize;
pub(super) type FnAller = unsafe extern "C-unwind" fn(usize, TailleFlux) -> usize;

/// Le gestionnaire d'origine, l'adresse de la fabrique d'archives, le flux du jeu (constructeur, écriture,
/// retour au début, destructeur) : posés avec le détour.
pub(super) static HANDLER_FN: AtomicUsize = AtomicUsize::new(0);
pub(super) static FACTORY_PTR: AtomicUsize = AtomicUsize::new(0);
pub(super) static FLUX_FNS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
/// Le réglage ; le détour reste posé sans lui, pour `loyaute`.
pub(super) static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Lignes écrites depuis le chargement de la partie.
static LOGS: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 1000;

pub(super) fn log_limited(msg: &str) {
    if LOGS.fetch_add(1, Ordering::Relaxed) < MAX_LOGS {
        log(&format!("in-place creation: {msg}"));
    }
}

pub(super) unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

pub(super) unsafe fn wr<T: Copy>(at: usize, v: T) {
    std::ptr::write_unaligned(at as *mut T, v)
}

pub(super) unsafe fn vfn<F: Copy>(obj: usize, slot: usize) -> F {
    fonction(rd::<usize>(rd::<usize>(obj) + slot))
}

pub(super) unsafe fn fonction<F: Copy>(at: usize) -> F {
    std::mem::transmute_copy::<usize, F>(&at)
}

static HISTORIQUE: Mutex<Option<Historique>> = Mutex::new(None);

/// Une partie se charge (nouvelle, sauvegarde ou rechargement complet) : ses contrôles repartent de zéro,
/// et le journal retrouve toutes ses lignes.
pub(super) fn recommencer() {
    *HISTORIQUE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    LOGS.store(0, Ordering::Relaxed);
}

/// Ce que l'instantané demande : objets d'un seul côté, et modificateurs des deux à refaire.
#[derive(Default, Debug, PartialEq)]
struct Releve {
    retraits: Vec<Objet>,
    creations: Vec<Objet>,
    remplaces: Vec<Objet>,
}

/// Ou pourquoi les objets d'un seul côté ne peuvent pas être réparés.
unsafe fn relever(mgr: usize, snap: usize) -> Result<Releve, String> {
    let mut r = Releve::default();
    for n in noeuds(snap + SNAP_DELETES, SNAP_NEXT) {
        let cle = rd::<u64>(n);
        let Some(archive) = inscrite(mgr, cle) else { continue };
        let nom = type_de(archive).unwrap_or_default();
        let genre = Genre::de(&nom).ok_or_else(|| format!("{nom} {cle:x} (not on the host) is not supported"))?;
        r.retraits.push(Objet { genre, cle, donnees: 0, taille: 0 });
    }
    for n in noeuds(snap + SNAP_CREATES, SNAP_NEXT) {
        let cle = rd::<u64>(n);
        let (donnees, taille) = (rd::<usize>(n + SNAP_DATA), rd::<u32>(n + SNAP_DATA_SIZE));
        if inscrite(mgr, cle).is_some() {
            if donnees != 0 && (13..1 << 24).contains(&taille) {
                let d = std::slice::from_raw_parts(donnees as *const u8, taille as usize);
                if type_des_donnees(d, cle).is_some_and(|t| Genre::Modificateur.est(t)) {
                    r.remplaces.push(Objet { genre: Genre::Modificateur, cle, donnees, taille });
                }
            }
            continue;
        }
        if donnees == 0 || !(13..1 << 24).contains(&taille) {
            return Err(format!("{cle:x} (not on the client) has no creation data"));
        }
        let nom = type_des_donnees(std::slice::from_raw_parts(donnees as *const u8, taille as usize), cle).unwrap_or("?");
        let genre = Genre::de(nom).ok_or_else(|| format!("{nom} {cle:x} (not on the client) is not supported"))?;
        r.creations.push(Objet { genre, cle, donnees, taille });
    }
    Ok(r)
}

/// Retire et crée les objets d'un seul côté. Rend ce qui reste à faire après le gestionnaire d'origine ;
/// `recharger` dit pourquoi le rechargement complet est à demander, si le gestionnaire ne le fait pas ;
/// `objets`, une fois l'instantané relevé, s'il a des objets d'un seul côté (des modificateurs refaits
/// seuls n'en sont pas : ils existent des deux côtés).
unsafe fn reparer(mgr: usize, snap: usize, recharger: &mut Option<String>, objets: &mut bool) -> Option<(Outils, Suite)> {
    let Releve { mut retraits, mut creations, remplaces } = match relever(mgr, snap) {
        Ok(x) => x,
        Err(e) => {
            log_limited(&format!("{e}, left to the full reload"));
            return None;
        }
    };
    let total = retraits.len() + creations.len();
    *objets = total > 0;
    let modifies = retraits.iter().chain(&creations).filter(|x| x.genre == Genre::Modificateur).count();
    let cles: Vec<u64> = retraits.iter().chain(&creations).map(|x| x.cle).collect();
    let (insiste, trop) = {
        let mut h = HISTORIQUE.lock().unwrap_or_else(|e| e.into_inner());
        let h = h.get_or_insert_with(Historique::default);
        (h.compter(&cles), h.noter(total > 0))
    };
    if total == 0 && remplaces.is_empty() {
        return None;
    }
    // Le gestionnaire d'origine les relirait sur place, sans rien demander : ce que fait leur relecture
    // n'est pas ce que fait leur création.
    if remplaces.len() > MAX_REMPLACES {
        log_limited(&format!("{} modifiers with other content, left to the full reload", remplaces.len()));
        *recharger = Some(format!("{} modifiers with other content", remplaces.len()));
        return None;
    }
    if total - modifies > MAX_OBJETS || modifies + remplaces.len() > MAX_REMPLACES {
        log_limited(&format!("{total} objects on one side only ({modifies} modifiers), left to the full reload"));
        return None;
    }
    if let Some(c) = insiste {
        log_limited(&format!("{c:x} still on one side only after {MAX_SUITE} repairs in a row, left to the full reload"));
        return None;
    }
    if trop {
        log_limited(&format!("objects on one side at more than {MAX_RECENTS} of the last {FENETRE} checks, left to the full reload"));
        return None;
    }
    let o = match outils() {
        Ok(o) => o,
        Err(e) => {
            log_limited(&format!("GameCore not recognised ({e}), left to the full reload"));
            if !remplaces.is_empty() {
                *recharger = Some("GameCore not recognised".into());
            }
            return None;
        }
    };
    let absents = creations.len();
    creations.extend(&remplaces);
    trier_retraits(&mut retraits);
    trier_creations(&mut creations);
    // Les modificateurs sont les derniers.
    let (creations, modificateurs) = creations.split_at(creations.partition_point(|x| x.genre != Genre::Modificateur));
    let cles = |v: &[Objet]| v.iter().filter(|x| x.genre == Genre::Modificateur).map(|x| x.cle).collect::<HashSet<u64>>();
    let mut suite = Suite {
        formations_retirees: retraits.iter().filter(|x| x.genre == Genre::Formation).map(|x| (joueur(x.cle), numero(x.cle))).collect(),
        ..Suite::default()
    };
    let fait = (|| -> Result<(), String> {
        let ch = Chantier { o: &o, mgr };
        let (retires, refaits) = (cles(&retraits), cles(&remplaces));
        let mut attendus: HashSet<u64> = ch.modificateurs().into_iter().filter(|c| !retires.contains(c) && !refaits.contains(c)).collect();
        for x in &retraits {
            ch.retirer(x, &mut suite).map_err(|e| format!("{} not removed: {e}", x.nom()))?;
            log_limited(&format!("{} removed (not on the host)", x.nom()));
        }
        // Tous avant d'en refaire un : le jeu refuse plus d'exemplaires d'une définition qu'elle n'en permet.
        ch.detruire_modificateurs(refaits.iter().copied())?;
        let numeros = |g: Genre| retraits.iter().filter(|x| x.genre == g).map(|x| numero(x.cle)).collect::<Vec<_>>();
        ch.defaire_compteur_modificateurs(&numeros(Genre::Modificateur))?;
        ch.defaire_compteur_troncons(&numeros(Genre::Route))?;
        for x in creations {
            ch.creer(x, &mut suite).map_err(|e| format!("{} not created: {e}", x.nom()))?;
            log_limited(&format!("{} created ({} bytes)", x.nom(), x.taille));
            match x.genre {
                Genre::Unite => suite.unites.push(x.cle),
                Genre::Arbre => suite.arbres.push(x.cle),
                Genre::Operation => suite.operations.push(x.cle),
                Genre::Ville => suite.villes.push(x.cle),
                Genre::Quartier => suite.quartiers.push(x.cle),
                _ => {}
            }
        }
        ch.retirer_imprevus(&attendus)?;
        for x in modificateurs {
            // Né d'une création d'avant (un modificateur en fait naître d'autres) : celui de l'hôte le
            // remplace.
            if inscrite(mgr, x.cle).is_some() && !attendus.contains(&x.cle) {
                ch.detruire_modificateurs([x.cle])?;
            }
            ch.creer(x, &mut suite).map_err(|e| format!("{} not created: {e}", x.nom()))?;
            let quoi = if refaits.contains(&x.cle) { "built again" } else { "created" };
            log_limited(&format!("{} {quoi} ({} bytes)", x.nom(), x.taille));
            attendus.insert(x.cle);
        }
        ch.retirer_imprevus(&attendus)?;
        // Second passage (voir « Modificateurs renumérotés ») : relus une fois qu'ils existent tous.
        for x in modificateurs {
            let Some(a) = inscrite(mgr, x.cle) else { continue };
            let mut flux = Flux::sur(x.donnees, x.taille);
            let Some(relues) = relecture_sur_place::relire_sans_rappel(a, flux.ptr()) else { break };
            if !relues.is_empty() {
                let indices: Vec<String> = relues.iter().map(u32::to_string).collect();
                log_limited(&format!("{} read again once every modifier exists (index {})", x.nom(), indices.join(", ")));
            }
        }
        let perdus = attendus.difference(&ch.modificateurs()).count();
        if perdus != 0 {
            return Err(format!("{perdus} modifier(s) on both sides lost"));
        }
        Ok(())
    })();
    log_limited(&format!(
        "{} object(s) not on the host, {absents} not on the client, {} modifier(s) with other content: {}",
        retraits.len(),
        remplaces.len(),
        match &fait {
            Ok(()) => "repaired in place".to_string(),
            Err(e) => format!("left to the full reload ({e})"),
        }
    ));
    if let Err(e) = fait {
        *recharger = Some(e);
    }
    Some((o, suite))
}

/// Un client, hors essais du jeu.
unsafe fn concerne(mgr: usize, snap: usize) -> bool {
    if mgr == 0 || snap == 0 || rd::<u8>(snap + SNAP_UNIT_TEST) != 0 || rd::<u8>(snap + SNAP_TEST_SYNC) != 0 {
        return false;
    }
    partie_de(mgr).is_some_and(|(_, net)| vfn::<FnBool>(net, NET_IS_HOST)(net) == 0)
}

/// Le client peut refaire les objets d'un seul côté et les modificateurs que l'hôte lui envoie : le
/// réglage, et un GameCore reconnu. Sans cela, `loyaute` ne déclare rien, et l'hôte envoie les
/// modificateurs en deltas.
pub fn pret() -> bool {
    ACTIVE.load(Ordering::Relaxed) && FACTORY_PTR.load(Ordering::Relaxed) != 0 && unsafe { outils() }.is_ok()
}

/// Ce qui suit les deltas de l'hôte pour l'instantané en cours : fait par [`decision`], avant que le
/// gestionnaire choisisse entre son accusé et la demande, ou après l'appel d'origine s'il n'y passe pas.
struct Fin<'a> {
    mgr: usize,
    outils: Option<&'a Outils>,
    suite: Option<&'a Suite>,
    sans_contrat: Option<HashSet<(usize, i32, u32)>>,
    /// Ce que la carte montrait de chaque quartier.
    quartiers: HashMap<u64, Montre>,
    /// Les contrats qui ont une référence de plus pendant l'appel d'origine (`tenir_contrats`).
    tenus: Vec<usize>,
    recharger: Option<String>,
    fait: bool,
}

impl Fin<'_> {
    /// Une seule fois ; rend la raison de recharger, s'il le faut.
    unsafe fn finir(&mut self) -> Option<&str> {
        if !self.fait {
            self.fait = true;
            if let Some(o) = self.outils {
                let ch = Chantier { o, mgr: self.mgr };
                let (n, relies) = ch.relire_contrats();
                if n != 0 {
                    log_limited(&format!(
                        "{n} contract handle(s) read again on another contract: the old one let go, {relies} linked as a load does"
                    ));
                }
                if let Some(avant) = &self.sans_contrat {
                    let crees = self.suite.map(|s| s.contrats_crees.clone()).unwrap_or_default();
                    let (n, anciennes) = ch.relier_contrats(avant, &crees);
                    if n > anciennes {
                        log_limited(&format!(
                            "{} contract handle(s) read again without their contract: linked as a load does",
                            n - anciennes
                        ));
                    }
                    if anciennes != 0 {
                        log_limited(&format!(
                            "{anciennes} contract handle(s) without their contract before this check: linked to the one created in place"
                        ));
                    }
                }
                let n = ch.lacher_contrats(&std::mem::take(&mut self.tenus));
                if n != 0 {
                    log_limited(&format!("{n} contract(s) no AI holds after the host's lists: destroyed, as the game does"));
                }
                if let Some(s) = self.suite {
                    if let Some(e) = ch.terminer(s) {
                        self.recharger.get_or_insert(e);
                    }
                }
                let n = ch.retyper();
                if n != 0 {
                    log_limited(&format!("{n} unit(s) of another type than before: type data set again, new model shown"));
                }
                for cle in ch.remontrer_quartiers(&std::mem::take(&mut self.quartiers)) {
                    log_limited(&format!("District::Instance {}-{:x} changed by the deltas: shown again", joueur(cle), numero(cle)));
                }
            }
        }
        self.recharger.as_deref()
    }
}

/// La [`Fin`] de l'appel d'origine en cours, pour [`decision`] ; 0 hors de cet appel.
static FIN: AtomicUsize = AtomicUsize::new(0);

/// Remet `FIN` à 0 à la sortie de l'appel d'origine, même par une exception.
struct FinPosee;

impl Drop for FinPosee {
    fn drop(&mut self) {
        FIN.store(0, Ordering::Relaxed);
    }
}

/// Appelé là où le gestionnaire choisit (sous Windows, par la caverne de `DECISION`), avec lui : toutes les
/// archives sont appliquées, il va envoyer son accusé ou demander l'instantané complet. S'il faut
/// recharger, il le demande lui-même, sans accusé.
pub(super) unsafe extern "C-unwind" fn decision(mgr: usize) {
    let p = FIN.load(Ordering::Relaxed);
    if p == 0 {
        return;
    }
    let fin = &mut *(p as *mut Fin);
    if fin.mgr != mgr || fin.fait {
        return;
    }
    if let Some(e) = fin.finir() {
        if rd::<u8>(mgr + MGR_FULL) == 0 {
            log_limited(&format!("{e}: full reload requested, in place of the acknowledgement"));
            wr::<u8>(mgr + MGR_FULL, 1);
        }
    }
}

pub(super) unsafe extern "C-unwind" fn gestionnaire(mgr: usize, snap: usize) -> usize {
    let mut suite = None;
    let mut recharger = None;
    let concerne = concerne(mgr, snap);
    let actif = concerne && ACTIVE.load(Ordering::Relaxed) && synchro_commune::avec_hote(mgr);
    if concerne {
        let absentes: Vec<u64> = noeuds(snap + SNAP_DELETES, SNAP_NEXT).into_iter().map(|n| rd::<u64>(n)).collect();
        loyaute::instantane(mgr, &absentes);
        if actif {
            let deltas = noeuds(snap + SNAP_DELTAS, SNAP_NEXT).len();
            // Archives absentes chez l'hôte ou à créer ; `reparer` en ôte les modificateurs refaits seuls.
            let mut objets = SNAP_COUNTS[1..].iter().any(|&c| rd::<u32>(snap + c) != 0);
            suite = reparer(mgr, snap, &mut recharger, &mut objets);
            let repare = suite.is_some() && recharger.is_none();
            let apres = {
                let mut h = HISTORIQUE.lock().unwrap_or_else(|e| e.into_inner());
                h.get_or_insert_with(Historique::default).suivre(objets, repare)
            };
            match apres {
                Apres::Revenu(n) if deltas > 0 => log_limited(&format!(
                    "no object on one side {n} check(s) after the last repair in place; {deltas} archive(s) left to the deltas"
                )),
                Apres::Revenu(n) => log_limited(&format!("in sync again {n} check(s) after the last repair in place")),
                Apres::Recharger if recharger.is_none() => {
                    recharger = Some(format!("objects on one side {MAX_APRES} checks in a row after the last repair in place"));
                }
                _ => {}
            }
        }
    }
    avant_l_appel();
    let autres = if actif && suite.is_none() { outils().ok() } else { None };
    let outils_ = if actif { suite.as_ref().map(|(o, _)| o).or(autres.as_ref()) } else { None };
    let mut fin = Fin {
        mgr,
        outils: outils_,
        suite: suite.as_ref().map(|(_, s)| s),
        sans_contrat: outils_.map(|o| Chantier { o, mgr }.sans_contrat()),
        quartiers: outils_.map(|o| Chantier { o, mgr }.quartiers_montres(suite.as_ref().map(|(_, s)| s))).unwrap_or_default(),
        tenus: outils_.map(|o| Chantier { o, mgr }.tenir_contrats(suite.as_ref().map(|(_, s)| s))).unwrap_or_default(),
        recharger,
        fait: false,
    };
    let r = {
        FIN.store(&mut fin as *mut Fin as usize, Ordering::Relaxed);
        let _posee = FinPosee;
        fonction::<Fn2>(HANDLER_FN.load(Ordering::Relaxed))(mgr, snap)
    };
    // Sans passage par la décision : demandé après coup, comme avant.
    if let Some(e) = fin.finir() {
        if !demandee(mgr) {
            log_limited(&format!("{e}: full reload requested"));
            demander(mgr);
        }
    }
    if concerne {
        loyaute::apres_instantane(mgr);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::super::archives::{AR_TYPE, AR_TYPE_END, MGR_BUCKETS};
    use super::regle::tests::cle;
    use super::*;

    /// Instantané et gestionnaire factices : seules les archives d'un seul côté sont relevées, et un
    /// type inconnu arrête tout.
    #[test]
    fn snapshot_reading() {
        let nom = b"AI::Operation";
        let mut archive = [0u8; 0x90];
        let a = archive.as_mut_ptr() as usize;
        let (connue, en_trop, absente) = (cle(1, 0x38, 1), cle(1, 0x38, 2), cle(1, 0x3f, 3));
        let mut donnees = absente.to_le_bytes().to_vec();
        donnees.push(5);
        donnees.extend_from_slice(&12u32.to_le_bytes());
        donnees.extend_from_slice(b"BehaviorTree");
        // Nœuds {clé, octets, …, taille, suivant} et {clé, archive, suivant}.
        let creation2 = [absente as usize, donnees.as_ptr() as usize, 0, donnees.len(), 0];
        let creation1 = [connue as usize, 0, 0, 0, creation2.as_ptr() as usize];
        let retrait = [en_trop as usize, 0, 0, 0, 0];
        let retrait_absent = [cle(1, 0x38, 9) as usize, 0, 0, 0, retrait.as_ptr() as usize];
        let inscrite2 = [en_trop as usize, a, 0];
        let inscrite1 = [connue as usize, a, inscrite2.as_ptr() as usize];
        let seaux = [[creation1.as_ptr() as usize, 1], [retrait_absent.as_ptr() as usize, 1], [inscrite1.as_ptr() as usize, 1]];
        let (mut snap, mut mgr) = ([0u8; 0x130], [0u8; 0x30]);
        let (s, m) = (snap.as_mut_ptr() as usize, mgr.as_mut_ptr() as usize);
        unsafe {
            wr(a + AR_TYPE, nom.as_ptr() as usize);
            wr(a + AR_TYPE_END, nom.as_ptr() as usize + nom.len());
            for (table, b) in [(s + SNAP_CREATES, 0), (s + SNAP_DELETES, 1), (m + MGR_BUCKETS, 2)] {
                wr(table, seaux[b].as_ptr() as usize);
                wr::<u32>(table + 8, 1);
            }
            let r = relever(m, s).unwrap();
            assert_eq!(r.retraits, [Objet { genre: Genre::Operation, cle: en_trop, donnees: 0, taille: 0 }]);
            assert_eq!(
                r.creations,
                [Objet { genre: Genre::Arbre, cle: absente, donnees: donnees.as_ptr() as usize, taille: donnees.len() as u32 }]
            );
            assert_eq!(r.remplaces, []);
            let autre = b"Player";
            wr(a + AR_TYPE, autre.as_ptr() as usize);
            wr(a + AR_TYPE_END, autre.as_ptr() as usize + autre.len());
            assert!(relever(m, s).unwrap_err().contains("Player"));
        }
    }

    /// Un modificateur des deux côtés envoyé en données de création est à refaire ; une autre archive des
    /// deux côtés, ou un modificateur sans ses données, non.
    #[test]
    fn modifiers_on_both_sides() {
        let cle = |n: u32| cle(0xffff, 0x45, n);
        let donnees = |c: u64, nom: &[u8]| {
            let mut d = c.to_le_bytes().to_vec();
            d.push(5);
            d.extend_from_slice(&(nom.len() as u32).to_le_bytes());
            d.extend_from_slice(nom);
            d
        };
        let (a, b, c) = (donnees(cle(1), b"DynamicModifier"), donnees(cle(2), b"AI::Operation"), donnees(cle(4), b"DynamicModifier"));
        let creation4 = [cle(4) as usize, c.as_ptr() as usize, 0, c.len(), 0];
        let creation3 = [cle(3) as usize, 0, 0, 0, creation4.as_ptr() as usize];
        let creation2 = [cle(2) as usize, b.as_ptr() as usize, 0, b.len(), creation3.as_ptr() as usize];
        let creation1 = [cle(1) as usize, a.as_ptr() as usize, 0, a.len(), creation2.as_ptr() as usize];
        let inscrite3 = [cle(3) as usize, 1, 0];
        let inscrite2 = [cle(2) as usize, 1, inscrite3.as_ptr() as usize];
        let inscrite1 = [cle(1) as usize, 1, inscrite2.as_ptr() as usize];
        let seaux = [[creation1.as_ptr() as usize, 1], [inscrite1.as_ptr() as usize, 1]];
        let (mut snap, mut mgr) = ([0u8; 0x130], [0u8; 0x30]);
        let (s, m) = (snap.as_mut_ptr() as usize, mgr.as_mut_ptr() as usize);
        unsafe {
            for (table, b) in [(s + SNAP_CREATES, 0), (m + MGR_BUCKETS, 1)] {
                wr(table, seaux[b].as_ptr() as usize);
                wr::<u32>(table + 8, 1);
            }
            let r = relever(m, s).unwrap();
            let objet = |c: u64, d: &[u8]| Objet { genre: Genre::Modificateur, cle: c, donnees: d.as_ptr() as usize, taille: d.len() as u32 };
            assert_eq!(r, Releve { retraits: vec![], creations: vec![objet(cle(4), &c)], remplaces: vec![objet(cle(1), &a)] });
        }
    }
}
