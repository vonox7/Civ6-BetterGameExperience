//! Builds de diagnostic seulement (feature `diag`) : chaque départage de `priorites` est annoncé dans le
//! chat du joueur, avec les excédents ou les points comparés, et ce qu'aurait donné l'ordre du jeu. La
//! release ne contient ni ce module, ni `ui_diag_priorites.lua`, ni leur native, ni leur export.
//!
//! `priorites` ne fait que déposer des données brutes ici ; rien n'est relu par la simulation, et aucun
//! verrou n'est gardé pendant un appel au jeu. `ui_diag_priorites.lua`, à la fin d'InGame.lua, vide la
//! file et écrit les lignes, sur cette machine seulement : toutes calculent la même chose.
//!
//! **L'ordre du salon** est reconstitué, jamais supposé :
//! - merveille : le premier appel différé, dans l'ordre réel des tours, dont la ville atteint le coût.
//!   Pas de réponse (`Salon::Inconnu`) si l'état a bougé depuis : merveille déjà attribuée dans le même
//!   départage, plusieurs merveilles achevables, récupération de 50 %, file changée, ville perdue ;
//! - personnage : à chaque gain de points, le calcul du jeu (`18020d530`) est refait sur l'état du moment,
//!   IA comprises. Le premier joueur qu'il aurait désigné est retenu. Un réclamant déjà en place reste ;
//! - victoire culturelle : au début du tour de chaque majeur, quand le jeu l'aurait testée, le premier
//!   attaquant qui remplit la condition sur l'état du moment.
//!
//! Une ligne : `genre;index;pris;gagnant;ordre du salon;égalité;joueur:valeur,joueur:valeur…`, valeurs en
//! 24.8, la plus grande d'abord. Genre `M` (merveille), `P` (personnage) ou `C` (victoire culturelle : index
//! 0, valeurs en touristes, gagnant -1 si personne ne remplit la condition) ; ordre du salon : un joueur, `v`
//! (une autre ville du gagnant), `-` (personne), `?` (inconnu).

use super::priorites_culture::Bilan;
use super::priorites_regle::{Candidat, Tete};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// Lignes gardées tant que l'interface ne les lit pas : les plus anciennes partent d'abord.
const LIGNES: usize = 32;
/// Joueurs cités au plus par ligne : elle tient dans le tampon de `lua_pushfstring` (512 octets).
const CITES: usize = 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Salon {
    Joueur(i32),
    AutreVille,
    Personne,
    Inconnu,
}

/// Production du tour d'une ville, différée : son rang dans la table est celui des tours.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Appel {
    pub joueur: i32,
    pub ville: u32,
    pub merveille: i32,
}

#[derive(Default)]
struct Etat {
    file: VecDeque<String>,
    /// Depuis le dernier départage.
    appels: Vec<Appel>,
    recuperation: bool,
    attribuee: bool,
    /// Personnages que le jeu aurait réservés ce tour : (individu, joueur, avant tout report).
    reclamations: Vec<(i32, i32, bool)>,
    /// Personnages dont les points ont bougé pendant le départage des merveilles.
    troubles: Vec<i32>,
    /// Joueurs passés depuis la dernière désignation, un bit chacun.
    passes: u64,
    /// Des joueurs du tour précédent n'avaient pas été suivis d'une désignation.
    reste: bool,
    /// Premier à qui le jeu aurait donné la victoire culturelle depuis le dernier test.
    culture: Option<i32>,
}

static ETAT: Mutex<Option<Etat>> = Mutex::new(None);
/// La file n'est pas vide : évite le verrou aux lectures de l'interface, très fréquentes.
static A_LIRE: AtomicBool = AtomicBool::new(false);

struct Garde(MutexGuard<'static, Option<Etat>>);

impl Garde {
    fn e(&mut self) -> &mut Etat {
        self.0.get_or_insert_with(Etat::default)
    }
}

fn etat() -> Garde {
    Garde(ETAT.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn reset() {
    *etat().0 = None;
    A_LIRE.store(false, Ordering::Relaxed);
}

/// Prochaine ligne pour l'interface.
pub fn prendre() -> Option<String> {
    if !A_LIRE.load(Ordering::Relaxed) {
        return None;
    }
    let mut g = etat();
    let ligne = g.e().file.pop_front();
    A_LIRE.store(!g.e().file.is_empty(), Ordering::Relaxed);
    ligne
}

fn deposer(ligne: String) {
    let mut g = etat();
    let file = &mut g.e().file;
    if file.len() == LIGNES {
        file.pop_front();
    }
    file.push_back(ligne);
    A_LIRE.store(true, Ordering::Relaxed);
}

// ------------------------------------------------------------------ règles

/// À qui l'ordre du salon aurait donné la merveille `w` : le premier appel, dans l'ordre des tours, dont
/// la ville atteint le coût. `trouble` : l'état n'est plus celui que ces appels auraient trouvé.
pub fn salon_merveille(w: i32, candidats: &[Candidat], appels: &[Appel], trouble: bool) -> Option<(i32, u32)> {
    let excedent = |a: &Appel| {
        candidats.iter().find(|c| (c.joueur, c.ville) == (a.joueur, a.ville)).and_then(|c| match c.tete {
            Tete::Merveille { index, excedent } if index == a.merveille => Some(excedent),
            _ => None,
        })
    };
    let autre = candidats.iter().any(|c| matches!(c.tete, Tete::Merveille { index, excedent } if index != w && excedent >= 0));
    if trouble || autre || candidats.len() != appels.len() || appels.iter().any(|a| excedent(a).is_none()) {
        return None;
    }
    appels.iter().find(|a| a.merveille == w && excedent(a).is_some_and(|e| e >= 0)).map(|a| (a.joueur, a.ville))
}

/// Le joueur que désignerait le jeu : le plus de points, strictement, dans l'ordre reçu (`18020d530`).
pub fn meilleur_du_jeu(eligibles: &[(i32, i32)]) -> Option<i32> {
    let mut meilleur = (None, -0x100);
    for &(j, t) in eligibles {
        if t > meilleur.1 {
            meilleur = (Some(j), t);
        }
    }
    meilleur.0
}

fn ligne(genre: char, index: i32, pris: bool, gagnant: i32, salon: Salon, mut valeurs: Vec<(i32, i32)>) -> String {
    valeurs.sort_by_key(|v| (std::cmp::Reverse(v.1), v.0));
    let egalite = valeurs.len() > 1 && valeurs[0].1 == valeurs[1].1;
    let salon = match salon {
        Salon::Joueur(j) => j.to_string(),
        Salon::AutreVille => "v".into(),
        Salon::Personne => "-".into(),
        Salon::Inconnu => "?".into(),
    };
    let sur: Vec<String> = valeurs.iter().take(CITES).map(|v| format!("{}:{}", v.0, v.1)).collect();
    format!("{genre};{index};{};{gagnant};{salon};{};{}", pris as u8, egalite as u8, sur.join(","))
}

// ------------------------------------------------------------------ merveilles

/// Un appel vient d'être différé pendant le tour d'un joueur. `du_tour` : la production du tour de la
/// ville, et non une récupération.
pub fn appel_differe(joueur: i32, ville: u32, merveille: i32, du_tour: bool) {
    let mut g = etat();
    let e = g.e();
    if du_tour {
        e.appels.push(Appel { joueur, ville, merveille });
    } else {
        e.recuperation = true;
    }
}

/// La merveille `w` va être versée à `gagnant` (joueur, ville). Rend la suite à donner une fois la
/// production versée, `None` si une seule ville atteint le coût : il n'y a pas eu de départage.
pub fn merveille(w: i32, candidats: &[Candidat], gagnant: (i32, u32)) -> Option<impl FnOnce(bool)> {
    let mut g = etat();
    let e = g.e();
    let salon = match salon_merveille(w, candidats, &e.appels, e.recuperation || e.attribuee) {
        None => Salon::Inconnu,
        Some(s) if s != gagnant && s.0 == gagnant.0 => Salon::AutreVille,
        Some(s) => Salon::Joueur(s.0),
    };
    e.attribuee = true;
    drop(g);
    let valeurs: Vec<(i32, i32)> = candidats
        .iter()
        .filter_map(|c| match c.tete {
            Tete::Merveille { index, excedent } if index == w => Some((c.joueur, excedent)),
            _ => None,
        })
        .collect();
    (valeurs.iter().filter(|v| v.1 >= 0).count() > 1).then(|| move |pris: bool| deposer(ligne('M', w, pris, gagnant.0, salon, valeurs)))
}

pub fn fin_departage() {
    let mut g = etat();
    let e = g.e();
    e.appels.clear();
    e.recuperation = false;
    e.attribuee = false;
}

// ------------------------------------------------------------------ personnages illustres

/// Premier tour d'un humain. Déjà passé sans désignation depuis : c'est un autre tour de jeu.
pub fn debut_tour(joueur: i32) {
    let bit = if (0..64).contains(&joueur) { 1u64 << joueur } else { 0 };
    let mut g = etat();
    let e = g.e();
    if e.passes & bit != 0 {
        e.reclamations.clear();
        e.troubles.clear();
        e.passes = 0;
        e.reste = true;
    }
    e.passes |= bit;
}

/// Les points de `joueur` ont bougé. `meilleur` : celui que le jeu désignerait à cet instant ; il ne le
/// fait que si c'est ce joueur. `departage` : gain venu du départage des merveilles, hors de son ordre.
pub fn points(individu: i32, joueur: i32, meilleur: Option<i32>, departage: bool) {
    let mut g = etat();
    let e = g.e();
    if departage {
        e.troubles.push(individu);
    } else if meilleur == Some(joueur) && !e.reclamations.iter().any(|r| r.0 == individu) {
        let avant_report = e.appels.is_empty() && !e.recuperation;
        e.reclamations.push((individu, joueur, avant_report));
    }
}

/// Un personnage vient d'être comparé entre humains. `ancien` : son réclamant d'avant, -1 sans.
pub fn personnage(individu: i32, ancien: i32, eligibles: &[(i32, i32)], gagnant: i32, pris: bool) {
    if eligibles.len() < 2 {
        return;
    }
    let mut g = etat();
    let e = g.e();
    let trouble = e.troubles.contains(&individu);
    let salon = match e.reclamations.iter().find(|r| r.0 == individu) {
        _ if ancien != -1 => Salon::Joueur(ancien),
        _ if e.reste => Salon::Inconnu,
        Some(&(_, j, avant_report)) if avant_report || !trouble => Salon::Joueur(j),
        None if !trouble => Salon::Personne,
        _ => Salon::Inconnu,
    };
    drop(g);
    deposer(ligne('P', individu, pris, gagnant, salon, eligibles.to_vec()));
}

pub fn fin_designation() {
    let mut g = etat();
    let e = g.e();
    e.reclamations.clear();
    e.troubles.clear();
    e.passes = 0;
    e.reste = false;
}

// ------------------------------------------------------------------ victoire culturelle

/// Début du tour d'un majeur : `vainqueur` que le jeu d'origine désignerait à cet instant.
pub fn culture_avant_tour(vainqueur: Option<i32>) {
    let mut g = etat();
    let e = g.e();
    e.culture = e.culture.or(vainqueur);
}

/// Test final. Rien à dire si personne n'a gagné et que le jeu d'origine n'aurait désigné personne.
pub fn culture(b: &Bilan) {
    let salon = etat().e().culture.take();
    if b.gagnant().is_none() && salon.is_none() {
        return;
    }
    let valeurs = b.marges.iter().map(|m| (m.joueur, m.marge)).collect();
    deposer(ligne('C', 0, b.victoire, b.gagnant().unwrap_or(-1), salon.map_or(Salon::Personne, Salon::Joueur), valeurs));
}

// ------------------------------------------------------------------ interface

/// Windows : la native et le bloc, ajoutés à InGame.lua (`ui::hook_loadbuffer`).
#[cfg(windows)]
mod interface {
    use crate::win;
    use std::ffi::{c_char, c_void};
    use std::sync::OnceLock;

    pub const NATIVE: &[u8] = b"Civ6RolloverProxy_DiagPriorites\0";
    const BLOC: &str = include_str!("ui_diag_priorites.lua");
    const LUA_GLOBALSINDEX: i32 = -10002;
    type LuaCFn = unsafe extern "C-unwind" fn(*mut c_void) -> i32;

    struct Hks {
        push_fstring: unsafe extern "C-unwind" fn(*mut c_void, *const c_char, ...) -> *const c_char,
        push_closure: unsafe extern "C-unwind" fn(*mut c_void, LuaCFn, i32, *const c_char, i32),
        set_field: unsafe extern "C-unwind" fn(*mut c_void, i32, *const c_char),
        cpcall: unsafe extern "C-unwind" fn(*mut c_void, LuaCFn, *mut c_void) -> i32,
        set_top: unsafe extern "C-unwind" fn(*mut c_void, i32),
    }

    static HKS: OnceLock<Option<Hks>> = OnceLock::new();

    unsafe fn hks() -> Option<&'static Hks> {
        HKS.get_or_init(|| {
            let m = win::GetModuleHandleW(win::wide("HavokScript_FinalRelease.dll").as_ptr());
            if m.is_null() {
                return None;
            }
            let get = |name: &[u8]| {
                let p = win::GetProcAddress(m, name.as_ptr());
                (!p.is_null()).then_some(p)
            };
            Some(Hks {
                push_fstring: std::mem::transmute(get(b"?lua_pushfstring@@YAPEBDPEAUlua_State@@PEBDZZ\0")?),
                push_closure: std::mem::transmute(get(b"?hks_pushnamedcclosure@@YAXPEAUlua_State@@P6AH0@ZHPEBDH@Z\0")?),
                set_field: std::mem::transmute(get(b"?lua_setfield@@YAXPEAUlua_State@@HPEBD@Z\0")?),
                cpcall: std::mem::transmute(get(b"?lua_cpcall@@YAHPEAUlua_State@@P6AH0@ZPEAX@Z\0")?),
                set_top: std::mem::transmute(get(b"?lua_settop@@YAXPEAUlua_State@@H@Z\0")?),
            })
        })
        .as_ref()
    }

    /// `Civ6RolloverProxy_DiagPriorites()` → la prochaine ligne, rien si la file est vide.
    unsafe extern "C-unwind" fn native(l: *mut c_void) -> i32 {
        let Some(h) = hks() else { return 0 };
        let Some(ligne) = super::prendre().and_then(|t| std::ffi::CString::new(t).ok()) else { return 0 };
        (h.push_fstring)(l, c"%s".as_ptr(), ligne.as_ptr());
        1
    }

    unsafe extern "C-unwind" fn poser(l: *mut c_void) -> i32 {
        if let Some(h) = hks() {
            (h.push_closure)(l, native, 0, NATIVE.as_ptr() as *const c_char, 0);
            (h.set_field)(l, LUA_GLOBALSINDEX, NATIVE.as_ptr() as *const c_char);
        }
        0
    }

    /// InGame.lua suivi du bloc ; `None` pour un autre script, ou sans la native.
    pub unsafe fn ajouter(l: *mut c_void, chunk: &str, src: &[u8]) -> Option<Vec<u8>> {
        if !chunk.rsplit(['/', '\\']).next().is_some_and(|n| n.eq_ignore_ascii_case("InGame.lua")) {
            return None;
        }
        let h = hks()?;
        if (h.cpcall)(l, poser, std::ptr::null_mut()) != 0 {
            (h.set_top)(l, -2);
            crate::log("turn priority: diagnostic native not set, no chat message");
            return None;
        }
        Some([src, b"\r\n", BLOC.as_bytes()].concat())
    }
}
#[cfg(windows)]
pub use interface::ajouter;

/// macOS : le chargeur (startup_proxy/src/macos_priorites_diag.rs) lit la file par cet export. Copie la
/// prochaine ligne dans `sortie` et rend sa longueur, 0 si la file est vide.
#[cfg(target_os = "macos")]
#[no_mangle]
pub unsafe extern "C" fn BgdPrioritesDiag(sortie: *mut u8, taille: usize) -> usize {
    if sortie.is_null() {
        return 0;
    }
    let Some(ligne) = prendre() else { return 0 };
    let n = ligne.len().min(taille);
    std::ptr::copy_nonoverlapping(ligne.as_ptr(), sortie, n);
    n
}

#[cfg(test)]
mod tests {
    use super::super::priorites_culture::Marge;
    use super::*;

    fn c(joueur: i32, index: i32, excedent: i32) -> Candidat {
        Candidat { joueur, ville: 1, tete: if index < 0 { Tete::Autre } else { Tete::Merveille { index, excedent } } }
    }
    fn a(joueur: i32, merveille: i32) -> Appel {
        Appel { joueur, ville: 1, merveille }
    }

    #[test]
    fn ordre_du_salon_d_une_merveille() {
        // Le premier dans l'ordre des tours, pas dans celui de la table ni des identifiants.
        assert_eq!(salon_merveille(7, &[c(0, 7, 5), c(1, 7, 9)], &[a(1, 7), a(0, 7)], false), Some((1, 1)));
        // Le premier passé n'atteint pas le coût : c'est le suivant.
        assert_eq!(salon_merveille(7, &[c(0, 7, -1), c(1, 7, 0), c(2, 7, 9)], &[a(0, 7), a(1, 7), a(2, 7)], false), Some((1, 1)));
        // Une autre merveille disputée, mais sous son coût : sans effet.
        assert_eq!(salon_merveille(7, &[c(0, 7, 1), c(1, 7, 2), c(2, 8, -5)], &[a(0, 7), a(1, 7), a(2, 8)], false), Some((0, 1)));
    }

    #[test]
    fn ordre_du_salon_inconnu() {
        let (cs, aa) = ([c(0, 7, 5), c(1, 7, 9)], [a(0, 7), a(1, 7)]);
        assert_eq!(salon_merveille(7, &cs, &aa, true), None, "état déjà changé");
        assert_eq!(salon_merveille(7, &cs[1..], &aa, false), None, "ville perdue ou déjà versée");
        assert_eq!(salon_merveille(7, &cs, &[a(0, 7), a(1, 8)], false), None, "file changée");
        assert_eq!(salon_merveille(7, &[cs[0], cs[1], c(2, -1, 0)], &[aa[0], aa[1], a(2, 7)], false), None);
        assert_eq!(salon_merveille(7, &[cs[0], cs[1], c(2, 8, 0)], &[aa[0], aa[1], a(2, 8)], false), None, "deux merveilles achevables");
    }

    #[test]
    fn designation_du_jeu() {
        assert_eq!(meilleur_du_jeu(&[(2, 300), (1, 300), (3, 299)]), Some(2), "égalité au premier de la liste");
        assert_eq!(meilleur_du_jeu(&[(0, 1), (1, 2)]), Some(1));
        assert_eq!(meilleur_du_jeu(&[(0, -0x100)]), None);
    }

    /// Un seul test pour l'état commun : les tests tournent en parallèle.
    #[test]
    fn file_et_lignes() {
        reset();
        assert_eq!(prendre(), None);
        // Merveille : le second du salon gagne, un troisième est sous le coût.
        for j in 0..3 {
            appel_differe(j, 1, 7, true);
        }
        let cs = [c(0, 7, 3072), c(1, 7, 11597), c(2, 7, -5120)];
        merveille(7, &cs, (1, 1)).unwrap()(true);
        assert_eq!(prendre().unwrap(), "M;7;1;1;0;0;1:11597,0:3072,2:-5120");
        // Dans le même départage, une seconde merveille : l'ordre du salon n'est plus connu.
        merveille(7, &cs, (1, 1)).unwrap()(false);
        assert_eq!(prendre().unwrap(), "M;7;0;1;?;0;1:11597,0:3072,2:-5120");
        fin_departage();
        // Une seule ville au coût : pas de départage. Égalité.
        assert!(merveille(7, &[cs[0], cs[2]], (0, 1)).is_none());
        fin_departage();
        appel_differe(0, 1, 7, true);
        appel_differe(1, 1, 7, true);
        merveille(7, &[c(0, 7, 5), c(1, 7, 5)], (0, 1)).unwrap()(true);
        assert_eq!(prendre().unwrap(), "M;7;1;0;0;1;0:5,1:5");
        fin_departage();
        // Deux villes du même joueur ; puis une récupération.
        let deux = [c(0, 7, 5), Candidat { ville: 2, ..c(0, 7, 9) }];
        appel_differe(0, 1, 7, true);
        appel_differe(0, 2, 7, true);
        merveille(7, &deux, (0, 2)).unwrap()(true);
        assert_eq!(prendre().unwrap(), "M;7;1;0;v;0;0:9,0:5");
        fin_departage();
        appel_differe(0, 1, 7, false);
        merveille(7, &deux, (0, 2)).unwrap()(true);
        assert_eq!(prendre().unwrap(), "M;7;1;0;?;0;0:9,0:5");
        fin_departage();

        // Personnage : le jeu n'aurait désigné que celui dont les points viennent de bouger.
        let e = [(0, 100), (1, 200)];
        debut_tour(0);
        points(70, 0, Some(0), false);
        debut_tour(1);
        points(70, 1, Some(1), false);
        personnage(70, -1, &e, 1, true);
        assert_eq!(prendre().unwrap(), "P;70;1;1;0;0;1:200,0:100");
        fin_designation();
        points(70, 0, Some(1), false);
        personnage(70, -1, &e, 1, true);
        assert_eq!(prendre().unwrap(), "P;70;1;1;-;0;1:200,0:100");
        personnage(70, 0, &e, 1, true);
        assert_eq!(prendre().unwrap(), "P;70;1;1;0;0;1:200,0:100", "un réclamant en place reste");
        personnage(70, -1, &e[..1], 0, true);
        assert_eq!(prendre(), None, "un seul éligible");
        // Points gagnés pendant le départage : seule une désignation d'avant tout report est sûre.
        points(70, 1, Some(1), true);
        personnage(70, -1, &e, 1, true);
        assert_eq!(prendre().unwrap(), "P;70;1;1;?;0;1:200,0:100");
        fin_designation();
        // Un joueur repasse sans désignation entre-temps : autre tour de jeu.
        debut_tour(0);
        points(70, 0, Some(0), false);
        debut_tour(0);
        personnage(70, -1, &e, 1, true);
        assert_eq!(prendre().unwrap(), "P;70;1;1;?;0;1:200,0:100");
        fin_designation();

        // Victoire culturelle : le premier que le jeu aurait désigné est gardé jusqu'au test final.
        let b = |marges: &[(i32, i32)], victoire| Bilan { marges: marges.iter().map(|&(joueur, marge)| Marge { joueur, marge }).collect(), victoire };
        culture_avant_tour(None);
        culture(&b(&[(0, -3)], false));
        assert_eq!(prendre(), None, "personne, des deux côtés");
        culture_avant_tour(None);
        culture_avant_tour(Some(0));
        culture_avant_tour(Some(1));
        culture(&b(&[(1, 0), (0, -3)], false));
        assert_eq!(prendre().unwrap(), "C;0;0;-1;0;0;1:0,0:-3");
        culture(&b(&[(1, 4), (0, 2)], true));
        assert_eq!(prendre().unwrap(), "C;0;1;1;-;0;1:4,0:2", "oublié après chaque test");

        // File bornée, les plus anciennes perdues ; lignes assez courtes pour le tampon de Lua.
        for i in 0..LIGNES as i32 + 3 {
            personnage(i, -1, &e, 1, true);
        }
        assert!(prendre().unwrap().starts_with("P;3;"));
        reset();
        assert_eq!(prendre(), None);
        let tous: Vec<(i32, i32)> = (0..64).map(|j| (j, i32::MIN + j)).collect();
        personnage(i32::MAX, -1, &tous, 63, true);
        assert!(prendre().unwrap().len() < 400);
        reset();
    }
}
