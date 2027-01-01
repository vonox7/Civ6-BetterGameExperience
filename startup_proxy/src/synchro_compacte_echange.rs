//! Contrôle compact : les échanges entre le client et l'hôte, communs à Windows (synchro_compacte.rs)
//! et macOS (macos_synchro_compacte.rs), sans rien de l'exe. Voir l'en-tête de synchro_compacte.rs
//! pour le déroulement ; les trames, l'empreinte et l'esquisse sont dans synchro_compacte_regle.rs.
//!
//! Le module parent fournit `regle` et `Generation` (la génération de son `cache_synchro`), lit et
//! écrit les messages, compare et envoie ; ce fichier garde l'état des échanges et dit la suite.

use super::regle::{self, Cellule, Ligne, Trame};
use super::Generation;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Clé de la ligne témoin (son hachage : l'identifiant local de l'empreinte).
pub const TEMOIN: u64 = 0xb6e5_c701_7e40_1a5e;
/// Sans réponse du client pendant ce temps, l'hôte demande la table entière. Les réponses mesurées
/// arrivent dans la seconde ; une réponse plus tardive coûte seulement une table entière.
pub const DELAI: Duration = Duration::from_secs(10);
/// Période de la veille de l'hôte pendant un échange.
pub const VEILLE_MS: u32 = 1000;
const ENVOIS_GARDES: usize = 4;

/// Les lignes répétées de chaque partie : les 30 premières, puis une sur 25 (compteurs remis à zéro
/// par `new_game`).
pub fn souvent(compteur: &AtomicU32) -> bool {
    let n = compteur.fetch_add(1, Ordering::Relaxed);
    n < 30 || n % 25 == 0
}

/// Une table de contrôle envoyée en empreinte (client).
pub struct Envoi {
    pub id: u64,
    pub test: u8,
    pub lignes: Vec<Ligne>,
    /// La table au format du jeu, telle qu'il l'a écrite.
    pub brut: Vec<u8>,
}

pub enum Etape {
    /// Pas encore comparée.
    Nouvelle,
    /// Esquisse demandée : cellules reçues du client, blocs demandés.
    Esquisse { hote: Vec<(u64, u32)>, recues: Vec<Cellule>, fin: u32 },
    /// Lignes demandées.
    Lignes { hote: Vec<(u64, u32)>, hote_seuls: Vec<(u64, u32)> },
    /// Table reconstruite, à passer au gestionnaire.
    Prete(Vec<Ligne>),
    /// Abandonnée : table entière demandée.
    Echec,
}

/// Une empreinte reçue (hôte), sous son identifiant local (le hachage de la ligne témoin).
pub struct Recue {
    pub joueur: i32,
    pub id: u64,
    pub lignes: u32,
    pub empreinte: [u8; 32],
    pub nulles: Vec<Ligne>,
    pub etape: Etape,
    pub depuis: Instant,
}

pub enum Entrant {
    Trame(Trame),
    Illisible,
}

#[derive(Default)]
pub struct Etat {
    pub envois: Vec<Envoi>,
    pub recues: HashMap<u32, Recue>,
    pub prochaine: u32,
    /// Trames lues, par message, en attendant son traitement.
    pub entrants: HashMap<usize, Entrant>,
    /// Octets à écrire à la place de la table d'un message que ce module envoie.
    pub sortants: HashMap<usize, Vec<u8>>,
    /// Instantanés lus dont la réparation compressée a échoué.
    pub rejetes: HashSet<usize>,
    /// Paires de l'hôte, pour une génération de `cache_synchro`.
    pub paires: Option<(Generation, Arc<Vec<(u64, u32)>>)>,
    /// Empreinte de la dernière table comparée, par joueur (hôte).
    pub comparees: Comparees,
}

/// Empreinte de la dernière table que le gestionnaire de l'hôte a traitée, par joueur. Un repli de ce
/// module (le client renvoie sa dernière table pour un contrôle qu'il ne garde plus, ou pour une
/// demande sans identifiant) peut faire comparer deux fois le même état : la seconde fois, une
/// réparation au-dessus des seuils de `resynchro_volume` compterait comme un second dépassement de
/// suite, et tout le monde rechargerait sans attendre le contrôle suivant. Une table du même état est
/// reconnue à son empreinte, celle que le client calcule pour l'envoyer.
#[derive(Default)]
pub struct Comparees(HashMap<i32, [u8; 32]>);

impl Comparees {
    /// La table d'empreinte `e` est celle que l'hôte a comparée en dernier pour `joueur`.
    pub fn deja(&self, joueur: i32, e: &[u8; 32]) -> bool {
        self.0.get(&joueur) == Some(e)
    }

    /// Le gestionnaire a traité une table de `joueur` (un contrôle laissé en file ne compte pas).
    pub fn noter(&mut self, joueur: i32, e: [u8; 32]) {
        self.0.insert(joueur, e);
    }
}

pub fn nouvel_id() -> u64 {
    static COMPTEUR: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
    let mut x = t ^ n.rotate_left(48) ^ (std::process::id() as u64).rotate_left(24);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) | 1
}

/// L'empreinte d'une table que le client va envoyer, sous un identifiant neuf.
pub fn trame_empreinte(id: u64, lignes: &[Ligne]) -> Trame {
    let nulles: Vec<Ligne> = lignes.iter().filter(|l| l.hachage == 0).cloned().collect();
    Trame::Empreinte { id, lignes: lignes.len() as u32, empreinte: regle::empreinte(&regle::paires(lignes)), nulles }
}

/// Un échange qui attend une réponse du client.
pub fn en_attente(r: &Recue) -> bool {
    matches!(r.etape, Etape::Esquisse { .. } | Etape::Lignes { .. })
}

/// Ce que l'hôte fait d'un contrôle en file dont la table n'a que la ligne témoin.
pub enum Suite {
    Inconnue,
    Attendre,
    Retirer,
    Comparer,
    Passer(u64, [u8; 32], Vec<Ligne>),
    Delai(u64),
}

/// An archive that differs between the client and the host: its key, and who has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Difference {
    pub key: u64,
    pub client: bool,
    pub host: bool,
}

/// The rows that only one side has; a key on both sides is an archive with two values.
fn differences(client: &[(u64, u32)], host: &[(u64, u32)]) -> Vec<Difference> {
    let mut keys = std::collections::BTreeMap::new();
    for p in client {
        keys.entry(p.0).or_insert((false, false)).0 = true;
    }
    for p in host {
        keys.entry(p.0).or_insert((false, false)).1 = true;
    }
    keys.into_iter().map(|(key, (client, host))| Difference { key, client, host }).collect()
}

/// Most differences written for one check.
const MAX_NAMED: usize = 12;

/// For the log: the differing archives as the game writes them, "City 3-2-196610" (player, kind, number).
/// `name`: the type of an archive this host has.
pub fn named(d: &[Difference], name: impl Fn(u64) -> Option<String>) -> String {
    let one = |x: &Difference| {
        let (player, kind, number) = (x.key & 0xffff, x.key >> 16 & 0xffff, x.key >> 32);
        let side = match (x.client, x.host) {
            (true, true) => "other value",
            (true, false) => "client only",
            _ => "host only",
        };
        format!("{} {player}-{kind}-{number} ({side})", name(x.key).unwrap_or_else(|| "?".into()))
    };
    let mut out: Vec<String> = d.iter().take(MAX_NAMED).map(one).collect();
    if d.len() > MAX_NAMED {
        out.push(format!("{} more", d.len() - MAX_NAMED));
    }
    out.join(", ")
}

/// Ce que l'hôte fait d'une réponse d'un client.
pub struct Reponse {
    pub demande: Option<Trame>,
    pub note: Option<String>,
    /// Table prête ou échange abandonné : le contrôle en file peut en sortir.
    pub termine: bool,
    /// The sketch is decoded: what differs at this moment.
    pub differences: Vec<Difference>,
}

impl Etat {
    /// Client : garde une table envoyée en empreinte.
    pub fn garder(&mut self, envoi: Envoi) {
        self.envois.push(envoi);
        let n = self.envois.len();
        if n > ENVOIS_GARDES {
            self.envois.drain(..n - ENVOIS_GARDES);
        }
    }

    /// Client : la réponse à une demande de l'hôte (testSync, octets, nom), ou None : rien à répondre.
    pub fn repondre(&self, t: &Trame) -> Option<(u8, Vec<u8>, &'static str)> {
        let id = t.id();
        let envoi = if id == 0 { self.envois.last() } else { self.envois.iter().find(|x| x.id == id) };
        let envoi = match (envoi, t) {
            (None, Trame::DemandeComplete { .. }) => self.envois.last(),
            (x, _) => x,
        }?;
        Some(match t {
            Trame::DemandeEsquisse { debut, fin, .. } => {
                let (d, f) = (*debut as usize * regle::CELLULES_PAR_BLOC, *fin as usize * regle::CELLULES_PAR_BLOC);
                let cellules = regle::esquisse(&regle::paires(&envoi.lignes), d, f);
                (0, Trame::Esquisse { id: envoi.id, debut: *debut, fin: *fin, cellules }.octets(), "sketch")
            }
            Trame::DemandeLignes { cles, .. } => {
                let lignes = cles.iter().filter_map(|k| envoi.lignes.binary_search_by_key(k, |l| l.cle).ok().map(|i| envoi.lignes[i].clone())).collect();
                (0, Trame::Lignes { id: envoi.id, lignes }.octets(), "rows")
            }
            Trame::DemandeComplete { .. } => (envoi.test, envoi.brut.clone(), "full table"),
            _ => return None,
        })
    }

    /// Hôte : range une empreinte lue, et rend son identifiant local.
    pub fn inscrire(&mut self, id: u64, lignes: u32, empreinte: [u8; 32], nulles: Vec<Ligne>) -> u32 {
        // Une empreinte jamais arrivée au gestionnaire (contrôle écarté avant la file).
        self.recues.retain(|_, r| r.depuis.elapsed() < Duration::from_secs(3600));
        self.prochaine = self.prochaine.wrapping_add(1).max(1);
        let local = self.prochaine;
        let r = Recue { joueur: -1, id, lignes, empreinte, nulles, etape: Etape::Nouvelle, depuis: Instant::now() };
        self.recues.insert(local, r);
        local
    }

    /// Hôte : abandonne les échanges en cours de ce joueur ; leur nombre.
    pub fn abandonner(&mut self, joueur: i32) -> usize {
        let mut n = 0;
        for r in self.recues.values_mut().filter(|r| r.joueur == joueur && en_attente(r)) {
            r.etape = Etape::Echec;
            n += 1;
        }
        n
    }

    /// Hôte : une réponse d'un client à une demande de ce module, ou None : rien en cours pour cette
    /// trame.
    pub fn recevoir(&mut self, joueur: i32, t: Trame) -> Option<Reponse> {
        let id = t.id();
        let sans_suite = Some(Reponse { demande: None, note: None, termine: false, differences: Vec::new() });
        let r = self.recues.values_mut().find(|r| r.joueur == joueur && r.id == id)?;
        let mut note = None;
        let mut differ = Vec::new();
        let demande = match (std::mem::replace(&mut r.etape, Etape::Echec), t) {
            // Abandonnée, ou déjà reconstruite : une réponse en retard ne change rien.
            (Etape::Echec, _) => return sans_suite,
            (Etape::Prete(l), _) => {
                r.etape = Etape::Prete(l);
                return sans_suite;
            }
            (Etape::Esquisse { hote, mut recues, fin }, Trame::Esquisse { debut, fin: f, cellules, .. })
                if debut as usize * regle::CELLULES_PAR_BLOC == recues.len() && f == fin =>
            {
                recues.extend(cellules);
                let mut d = recues.clone();
                regle::soustraire(&mut d, &regle::esquisse(&hote, 0, recues.len()));
                match regle::eplucher(d) {
                    Some((client_seuls, hote_seuls)) => {
                        differ = differences(&client_seuls, &hote_seuls);
                        let mut cles: Vec<u64> = client_seuls.iter().map(|p| p.0).collect();
                        cles.sort_unstable();
                        cles.dedup();
                        note = Some(format!(
                            "{fin} sketch block(s) decoded: {} pair(s) on the client side only, {} on the host side only",
                            client_seuls.len(),
                            hote_seuls.len()
                        ));
                        if cles.is_empty() {
                            match regle::reconstruire(&hote, &hote_seuls, &[], &r.nulles, r.lignes, &r.empreinte) {
                                Some(lignes) => {
                                    r.etape = Etape::Prete(lignes);
                                    None
                                }
                                None => Some(Trame::DemandeComplete { id }),
                            }
                        } else {
                            r.etape = Etape::Lignes { hote, hote_seuls };
                            Some(Trame::DemandeLignes { id, cles })
                        }
                    }
                    None => match regle::blocs_suivants(fin) {
                        Some(suivante) => {
                            r.etape = Etape::Esquisse { hote, recues, fin: suivante };
                            Some(Trame::DemandeEsquisse { id, debut: fin, fin: suivante })
                        }
                        None => {
                            note = Some(format!("sketch not decoded in {fin} blocks"));
                            Some(Trame::DemandeComplete { id })
                        }
                    },
                }
            }
            (Etape::Lignes { hote, hote_seuls }, Trame::Lignes { lignes, .. }) => {
                match regle::reconstruire(&hote, &hote_seuls, &lignes, &r.nulles, r.lignes, &r.empreinte) {
                    Some(table) => {
                        note = Some(format!("{} row(s) received, table rebuilt", lignes.len()));
                        r.etape = Etape::Prete(table);
                        None
                    }
                    None => {
                        note = Some("rebuilt table does not match the digest".to_string());
                        Some(Trame::DemandeComplete { id })
                    }
                }
            }
            // Ce que le client ne garde plus, il l'envoie en entier : sa dernière table.
            (_, Trame::NonGarde { .. }) => {
                note = Some("check no longer kept by the client".to_string());
                Some(Trame::DemandeComplete { id })
            }
            (_, t) => {
                note = Some(format!("unexpected {}", t.nom()));
                Some(Trame::DemandeComplete { id })
            }
        };
        r.depuis = Instant::now();
        let termine = matches!(r.etape, Etape::Prete(_) | Etape::Echec);
        Some(Reponse { demande, note, termine, differences: differ })
    }

    /// Hôte : ce que devient, au moment de la comparaison, le contrôle de `joueur` dont la ligne
    /// témoin porte `local`.
    pub fn juger(&mut self, joueur: i32, local: u32) -> Suite {
        enum Quoi {
            Attendre,
            Comparer,
            Passer,
            Retirer,
            Delai,
        }
        // Les empreintes d'un même joueur dans l'ordre d'arrivée.
        let plus_ancienne = self.recues.iter().any(|(&k, r)| r.joueur == joueur && k < local && !matches!(r.etape, Etape::Echec));
        let Some(r) = self.recues.get_mut(&local) else { return Suite::Inconnue };
        r.joueur = joueur;
        let quoi = match r.etape {
            Etape::Nouvelle if plus_ancienne => Quoi::Attendre,
            Etape::Nouvelle => Quoi::Comparer,
            Etape::Prete(_) => Quoi::Passer,
            Etape::Echec => Quoi::Retirer,
            _ if r.depuis.elapsed() > DELAI => Quoi::Delai,
            _ => Quoi::Attendre,
        };
        match quoi {
            Quoi::Attendre => Suite::Attendre,
            Quoi::Comparer => Suite::Comparer,
            Quoi::Passer => match self.recues.remove(&local) {
                Some(Recue { id, empreinte, etape: Etape::Prete(lignes), .. }) => Suite::Passer(id, empreinte, lignes),
                _ => Suite::Retirer,
            },
            Quoi::Retirer => {
                self.recues.remove(&local);
                Suite::Retirer
            }
            Quoi::Delai => Suite::Delai(self.recues.remove(&local).map_or(0, |r| r.id)),
        }
    }

    /// Hôte : l'empreinte reçue est-elle celle de ses paires ? (égale, identifiant, lignes, empreinte).
    pub fn comparer(&self, local: u32, hote: &[(u64, u32)]) -> Option<(bool, u64, u32, [u8; 32])> {
        let r = self.recues.get(&local)?;
        let meme = r.lignes as usize == hote.len() && regle::empreinte(hote) == r.empreinte;
        Some((meme, r.id, r.lignes, r.empreinte))
    }

    /// Hôte, même empreinte : l'échange est fini, la table est reconstruite de ses paires.
    pub fn table_egale(&mut self, local: u32, hote: &[(u64, u32)]) -> Option<Vec<Ligne>> {
        let r = self.recues.remove(&local)?;
        regle::reconstruire(hote, &[], &[], &r.nulles, r.lignes, &r.empreinte)
    }

    /// Hôte, empreinte différente : l'échange commence ; la première demande.
    pub fn demander_esquisse(&mut self, local: u32, id: u64, hote: &[(u64, u32)]) -> Trame {
        if let Some(r) = self.recues.get_mut(&local) {
            r.etape = Etape::Esquisse { hote: hote.to_vec(), recues: Vec::new(), fin: regle::BLOCS_PREMIERS };
            r.depuis = Instant::now();
        }
        Trame::DemandeEsquisse { id, debut: 0, fin: regle::BLOCS_PREMIERS }
    }

    /// Hôte : échanges qui attendent une réponse, et ceux qui l'attendent depuis plus de `DELAI`.
    pub fn attentes(&self) -> (usize, usize) {
        let attente = self.recues.values().filter(|r| en_attente(r));
        (attente.clone().count(), attente.filter(|r| r.depuis.elapsed() > DELAI).count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn differing_archives_are_named() {
        let key = |kind: u64, number: u64| number << 32 | kind << 16 | 3;
        let d = differences(&[(key(2, 7), 1), (key(0x2b, 7), 5)], &[(key(2, 7), 2), (key(1, 9), 4)]);
        let name = |k: u64| (k >> 16 & 0xffff == 2).then(|| "City".to_string());
        assert_eq!(named(&d, name), "City 3-2-7 (other value), ? 3-43-7 (client only), ? 3-1-9 (host only)");
        let many: Vec<(u64, u32)> = (0..MAX_NAMED as u64 + 3).map(|n| (key(2, n), 0)).collect();
        assert!(named(&differences(&many, &[]), name).ends_with("City 3-2-11 (client only), 3 more"));
    }

    /// Le même état comparé deux fois pour un joueur est reconnu ; un autre état ou un autre joueur non.
    #[test]
    fn table_deja_comparee_par_joueur() {
        let mut c = Comparees::default();
        let (a, b) = ([1u8; 32], [2u8; 32]);
        assert!(!c.deja(3, &a));
        c.noter(3, a);
        assert!(c.deja(3, &a));
        assert!(!c.deja(3, &b));
        assert!(!c.deja(4, &a));
        c.noter(3, b);
        assert!(!c.deja(3, &a));
        assert!(c.deja(3, &b));
    }

    fn table(n: u64) -> Vec<Ligne> {
        (0..n).map(|i| Ligne { cle: i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1, hachage: 1 + i as u32, vars: vec![i as u32] }).collect()
    }

    fn triee(mut l: Vec<Ligne>) -> Vec<Ligne> {
        l.sort_by_key(|l| l.cle);
        l
    }

    /// Un échange entier, trames sérialisées : `client` et `hote` ont des lignes différentes. Rend la
    /// table que l'hôte passerait au gestionnaire, ou None s'il a demandé la table entière.
    fn echange(client: &[Ligne], hote: &[Ligne]) -> (Option<Vec<Ligne>>, usize) {
        let (mut c, mut h) = (Etat::default(), Etat::default());
        let id = nouvel_id();
        let brut = regle::ecrire_table(client);
        c.garder(Envoi { id, test: 0, lignes: regle::lire_table(&brut).unwrap(), brut });
        let sans_tete = |o: &[u8]| Trame::lire(&o[8..]).unwrap();
        let Trame::Empreinte { id, lignes, empreinte, nulles } = sans_tete(&trame_empreinte(id, &c.envois[0].lignes).octets()) else { panic!() };
        let local = h.inscrire(id, lignes, empreinte, nulles);
        assert!(matches!(h.juger(2, local), Suite::Comparer));
        let paires = regle::paires(hote);
        let (meme, id, _, _) = h.comparer(local, &paires).unwrap();
        if meme {
            return (h.table_egale(local, &paires), 0);
        }
        let mut demande = h.demander_esquisse(local, id, &paires);
        assert_eq!(h.attentes(), (1, 0));
        assert!(matches!(h.juger(2, local), Suite::Attendre));
        let mut allers = 0;
        loop {
            allers += 1;
            let (_, octets, _) = c.repondre(&sans_tete(&demande.octets())).unwrap();
            let r = h.recevoir(2, sans_tete(&octets)).unwrap();
            match r.demande {
                Some(Trame::DemandeComplete { .. }) => return (None, allers),
                Some(d) => demande = d,
                None => break,
            }
        }
        assert_eq!(h.attentes(), (0, 0));
        match h.juger(2, local) {
            Suite::Passer(i, _, l) if i == id => (Some(l), allers),
            _ => panic!("table non passée"),
        }
    }

    #[test]
    fn echanges_entiers() {
        let hote = triee(table(3000));
        // Même état, avec des variables sur les lignes de hachage 0 seulement.
        let egales = |a: &[Ligne], b: &[Ligne]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x.cle, x.hachage) == (y.cle, y.hachage));
        let (t, allers) = echange(&hote, &hote);
        assert!(egales(&t.unwrap(), &hote) && allers == 0);
        // Des lignes changées, absentes et en plus chez le client : la table du client est rendue, les
        // lignes qui diffèrent avec leurs variables.
        let mut client = hote.clone();
        client[10].hachage ^= 0x55;
        client[20].hachage = 0;
        client.remove(700);
        client.push(Ligne { cle: u64::MAX - 9, hachage: 77, vars: vec![1, 2, 3] });
        let client = triee(client);
        let (t, allers) = echange(&client, &hote);
        let t = t.unwrap();
        assert!(egales(&t, &client) && allers >= 2, "{allers}");
        for cle in [client[10].cle, client[20].cle, u64::MAX - 9] {
            let l = |t: &[Ligne]| t.iter().find(|l| l.cle == cle).unwrap().vars.clone();
            assert_eq!(l(&t), l(&client), "{cle:x}");
        }
        // Tout diffère : la table entière est demandée.
        let autre: Vec<Ligne> = hote.iter().map(|l| Ligne { hachage: l.hachage ^ 0x8000_0000, ..l.clone() }).collect();
        assert!(echange(&autre, &hote).0.is_none());
    }

    /// Un contrôle que le client ne garde plus, une trame inattendue, un joueur parti.
    #[test]
    fn replis() {
        let mut h = Etat::default();
        let paires = regle::paires(&table(50));
        let local = h.inscrire(9, 50, [0; 32], Vec::new());
        assert!(matches!(h.juger(1, local), Suite::Comparer));
        let second = h.inscrire(10, 50, [0; 32], Vec::new());
        assert!(matches!(h.juger(1, second), Suite::Attendre), "dans l'ordre d'arrivée");
        h.demander_esquisse(local, 9, &paires);
        assert!(h.recevoir(2, Trame::NonGarde { id: 9 }).is_none(), "autre joueur");
        let r = h.recevoir(1, Trame::NonGarde { id: 9 }).unwrap();
        assert!(r.termine && matches!(r.demande, Some(Trame::DemandeComplete { id: 9 })));
        assert!(matches!(h.juger(1, local), Suite::Retirer));
        assert!(matches!(h.juger(1, local), Suite::Inconnue));
        assert!(matches!(h.juger(1, second), Suite::Comparer));
        h.demander_esquisse(second, 10, &paires);
        assert_eq!(h.abandonner(1), 1);
        assert_eq!(h.abandonner(1), 0);
        // Client sans rien gardé : rien à répondre ; avec une table, la dernière pour une demande entière.
        let mut c = Etat::default();
        assert!(c.repondre(&Trame::DemandeComplete { id: 5 }).is_none());
        for id in 1..=6 {
            c.garder(Envoi { id, test: 0, lignes: Vec::new(), brut: vec![id as u8] });
        }
        assert_eq!(c.envois.len(), ENVOIS_GARDES);
        assert!(c.repondre(&Trame::DemandeEsquisse { id: 1, debut: 0, fin: 4 }).is_none(), "plus gardée");
        assert_eq!(c.repondre(&Trame::DemandeComplete { id: 1 }).unwrap().1, vec![6]);
        assert_eq!(c.repondre(&Trame::DemandeComplete { id: 4 }).unwrap().1, vec![4]);
        assert_eq!(c.repondre(&Trame::DemandeComplete { id: 0 }).unwrap().1, vec![6]);
    }
}
