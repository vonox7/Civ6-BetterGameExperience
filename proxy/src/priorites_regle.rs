//! Priorités après un passage de tour, règles pures : à qui va une merveille mondiale disputée, et
//! à quel humain un personnage illustre est proposé. Ni adresse, ni pointeur, ni lecture du jeu : ce
//! fichier est fait pour servir aussi à macOS, afin que toutes les machines décident de la même
//! façon. Les accès au jeu sont dans priorites.rs, dont l'en-tête décrit le défaut.
//!
//! Tout est en entiers, sauf `fx`, qui refait en simple précision la conversion du jeu. Aucun
//! résultat ne dépend de l'ordre des tables reçues : les égalités vont au plus petit identifiant.

// ------------------------------------------------------------------ production d'une ville

/// Types de la tête de file que rend `1800fd0e0` (-1 : projet ou file vide).
pub const T_BATIMENT: u32 = 0xd8a3_0267;
pub const T_UNITE: u32 = 0x15d1_1e18;
pub const T_QUARTIER: u32 = 0x080d_3734;

/// Taille de la structure que remplit le calcul de rendement du jeu (`18012ff20`).
pub const TAILLE_RENDEMENT: usize = 0x60;

/// Production en 24.8 lue dans cette structure, comme `1800fc330` : deux valeurs bornées (la base et
/// son pourcentage en 24.8), puis base + base × pourcentage / 25600, tronqué vers zéro.
pub fn rendement(t: &[u8; TAILLE_RENDEMENT]) -> i32 {
    let mot = |o: usize| i32::from_le_bytes([t[o], t[o + 1], t[o + 2], t[o + 3]]);
    // Plancher présent en +0, plancher en +4, plafond présent en +8, plafond en +0xc, valeur en +0x10.
    let borne = |o: usize| {
        let mut v = mot(o + 0x10);
        if t[o + 8] != 0 {
            v = v.min(mot(o + 0xc));
        }
        if t[o] != 0 {
            v = v.max(mot(o + 4));
        }
        v
    };
    let (base, pourcent) = (borne(0), borne(0x30));
    base.wrapping_add((base as i64 * pourcent as i64 / 25600) as i32)
}

/// Un appel d'AddProgress différé : la production d'une ville, à rejouer après le départage. La
/// production dépend du type de l'élément produit : il y a une valeur par type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Differe {
    pub joueur: i32,
    pub ville: u32,
    pub batiment: i32,
    pub unite: i32,
    pub quartier: i32,
    pub reportable: i32,
    pub permis: u8,
}

impl Differe {
    pub fn cle(&self) -> (i32, u32) {
        (self.joueur, self.ville)
    }

    /// Production à passer au jeu quand la tête de file est de ce type.
    pub fn production(&self, type_tete: u32) -> i32 {
        match type_tete {
            T_BATIMENT => self.batiment,
            T_UNITE => self.unite,
            T_QUARTIER => self.quartier,
            _ => self.reportable,
        }
    }

    fn cumuler(&mut self, autre: &Differe) {
        self.batiment = self.batiment.wrapping_add(autre.batiment);
        self.unite = self.unite.wrapping_add(autre.unite);
        self.quartier = self.quartier.wrapping_add(autre.quartier);
        self.reportable = self.reportable.wrapping_add(autre.reportable);
        self.permis |= autre.permis;
    }
}

/// Ajoute un appel à la table, triée par (joueur, ville) : une ville n'y a qu'une ligne.
pub fn differer(table: &mut Vec<Differe>, d: Differe) {
    match table.binary_search_by_key(&d.cle(), Differe::cle) {
        Ok(i) => table[i].cumuler(&d),
        Err(i) => table.insert(i, d),
    }
}

// ------------------------------------------------------------------ excédent

/// Produit de deux 24.8, comme le jeu : `(i64 a × i64 b) >> 8`, gardé sur 32 bits.
pub fn produit(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 8) as i32
}

/// Conversion d'un flottant en 24.8, comme le jeu : partie entière, puis fraction tronquée.
pub fn fx(x: f32) -> i32 {
    let entier = x.floor();
    ((entier as i32) << 8) | (((x - entier) * 256.0) as i32 & 0xff)
}

/// Ce que `1801049b0` lit pour ajouter la production du tour à une merveille en tête de file.
#[derive(Clone, Copy, Debug)]
pub struct Avancement {
    /// Déjà accumulé sur la merveille (24.8).
    pub progression: i32,
    /// Production du tour pour un bâtiment, puis production reportée de la ville (24.8).
    pub production: i32,
    pub reserve: i32,
    /// Coût, entier.
    pub cout: i32,
    /// Multiplicateurs en 24.8 ; `None` : la condition du jeu n'est pas remplie.
    pub merveilles: i32,
    pub riviere: Option<i32>,
    pub case: i32,
    pub propre: i32,
    pub quartier: Option<i32>,
    /// Modificateurs du joueur, en pourcentage entier (bâtiments, merveilles).
    pub joueur_batiments: i32,
    pub joueur_merveilles: i32,
}

/// Progression après la production du tour, moins le coût (24.8). Positif ou nul : la merveille est
/// achevée (`coût × 256 <= progression`). Mêmes opérations, dans le même ordre, que `1801049b0`.
pub fn excedent(a: &Avancement) -> i32 {
    let mut m = produit(0x100, a.merveilles);
    if let Some(r) = a.riviere {
        m = produit(m, r);
    }
    if a.case > 0x100 {
        m = produit(m, a.case);
    }
    // Deux opérations, pas de multiplication-addition fusionnée : comme sous Windows.
    let k = fx(a.joueur_batiments as f32 * 0.01 + 1.0).wrapping_add(fx(a.joueur_merveilles as f32 * 0.01));
    m = produit(produit(a.propre, k), m);
    if let Some(q) = a.quartier {
        m = produit(m, q);
    }
    let ajout = produit(a.production.wrapping_add(a.reserve), m);
    a.progression.wrapping_add(ajout).wrapping_sub(a.cout.wrapping_shl(8))
}

// ------------------------------------------------------------------ merveilles

/// La merveille `w`, en tête chez `joueur`, est-elle disputée ? Oui si un appel est déjà différé
/// pour elle (`differes` : bâtiment en tête de chaque ville différée), ou si un autre humain vivant,
/// qu'il ait déjà produit ou non, l'a en tête (`humains` : joueur, bâtiment en tête d'une de ses
/// villes).
pub fn disputee(w: i32, joueur: i32, differes: &[i32], humains: &[(i32, i32)]) -> bool {
    differes.contains(&w) || humains.iter().any(|&(j, t)| j != joueur && t == w)
}

/// Tête de file d'une ville dont l'appel est différé.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tete {
    /// Autre chose qu'une merveille mondiale, ou file vide.
    Autre,
    Merveille { index: i32, excedent: i32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Candidat {
    pub joueur: i32,
    pub ville: u32,
    pub tete: Tete,
}

/// Pourquoi un appel différé est rejoué maintenant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Raison {
    /// La ville produit autre chose : elle a perdu la merveille.
    AutreTete,
    /// Plus gros excédent sur cette merveille.
    Gagnant(i32),
    /// Aucune merveille n'atteint son coût : production ordinaire.
    SousLeCout,
}

/// Prochain appel à rejouer : d'abord les villes qui produisent autre chose, puis le plus gros
/// excédent de la merveille achevable de plus petit index (égalité : plus petit joueur, puis plus
/// petite ville), enfin les villes sous le coût. À rappeler après chaque rejeu, sur l'état relu : un
/// achèvement change les files des perdants.
pub fn suivant(candidats: &[Candidat]) -> Option<(usize, Raison)> {
    let rang = |&(_, c): &(usize, &Candidat)| (c.joueur, c.ville);
    let numerotes = || candidats.iter().enumerate();
    if let Some((i, _)) = numerotes().filter(|(_, c)| c.tete == Tete::Autre).min_by_key(rang) {
        return Some((i, Raison::AutreTete));
    }
    let gagnant = numerotes()
        .filter_map(|(i, c)| match c.tete {
            Tete::Merveille { index, excedent } if excedent >= 0 => Some((index, std::cmp::Reverse(excedent), c.joueur, c.ville, i)),
            _ => None,
        })
        .min();
    if let Some((index, .., i)) = gagnant {
        return Some((i, Raison::Gagnant(index)));
    }
    numerotes().min_by_key(rang).map(|(i, _)| (i, Raison::SousLeCout))
}

/// Rejeux au plus par départage : au-delà, ce qui reste est rejoué par le jeu d'origine, dans l'ordre
/// de la table. Un départage n'en fait normalement que quelques-uns.
pub const PLAFOND: u32 = 1000;

// ------------------------------------------------------------------ personnages illustres

/// Modes de tour d'une phase (`+0x1c`) : `~CRC32` de `TURNMODE_SIMULTANEOUS` et `TURNMODE_DYNAMIC`.
pub const MODE_SIMULTANE: u32 = 0xfd4a_f2d1;
pub const MODE_DYNAMIQUE: u32 = 0xbe90_88c4;

/// Un personnage déjà réservé à un humain peut-il être réattribué ? Seulement si tous les humains
/// vivants jouent ensemble la phase 0 : sinon il a pu être proposé pour de bon. `simultanes` :
/// `joueur+0x2a0` de chaque humain vivant, faux en mode dynamique s'il est en guerre avec un humain.
pub fn reattribution(phase: u32, mode: u32, simultanes: &[bool]) -> bool {
    phase == 0 && (mode == MODE_SIMULTANE || (mode == MODE_DYNAMIQUE && simultanes.iter().all(|&s| s)))
}

/// Faut-il examiner un personnage ? `ancien` : son réclamant, -1 sans réclamant. Un personnage
/// réservé à un joueur non humain n'est jamais touché.
pub fn examiner(ancien: i32, ancien_humain: bool, reattribution: bool) -> bool {
    ancien == -1 || (ancien_humain && reattribution)
}

/// Humain à qui proposer un personnage, parmi les éligibles (joueur, points en 24.8) : le plus de
/// points, égalité au plus petit identifiant. Même plancher que le jeu (`18020d530`).
pub fn reclamant(eligibles: &[(i32, i32)]) -> Option<i32> {
    eligibles.iter().filter(|e| e.1 > -0x100).min_by_key(|e| (std::cmp::Reverse(e.1), e.0)).map(|e| e.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Issue {
    /// Le réclamant (ou son absence) reste tel quel : remis par simple écriture s'il a été effacé.
    Inchange,
    /// Réservé à ce joueur.
    Designer(i32),
}

pub fn issue(ancien: i32, meilleur: Option<i32>) -> Issue {
    match meilleur {
        Some(j) if j != ancien => Issue::Designer(j),
        _ => Issue::Inchange,
    }
}

/// 24.8 lisible pour le journal.
pub fn lisible(v: i32) -> f64 {
    v as f64 / 256.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(joueur: i32, ville: u32, tete: Tete) -> Candidat {
        Candidat { joueur, ville, tete }
    }
    fn m(index: i32, excedent: i32) -> Tete {
        Tete::Merveille { index, excedent }
    }

    #[test]
    fn plus_gros_excedent() {
        // Le second du salon gagne.
        assert_eq!(suivant(&[c(0, 1, m(7, 100)), c(1, 1, m(7, 101))]), Some((1, Raison::Gagnant(7))));
        assert_eq!(suivant(&[c(0, 1, m(7, 101)), c(1, 1, m(7, 100))]), Some((0, Raison::Gagnant(7))));
        // Le coût atteint tout juste compte.
        assert_eq!(suivant(&[c(0, 1, m(7, -1)), c(1, 1, m(7, 0))]), Some((1, Raison::Gagnant(7))));
    }

    #[test]
    fn egalite_a_l_ordre_du_salon() {
        // Quel que soit l'ordre de la table.
        assert_eq!(suivant(&[c(3, 1, m(7, 50)), c(2, 9, m(7, 50))]), Some((1, Raison::Gagnant(7))));
        assert_eq!(suivant(&[c(2, 9, m(7, 50)), c(2, 4, m(7, 50))]), Some((1, Raison::Gagnant(7))));
    }

    #[test]
    fn un_seul_candidat_ou_personne_au_cout() {
        assert_eq!(suivant(&[]), None);
        assert_eq!(suivant(&[c(4, 1, m(7, 3))]), Some((0, Raison::Gagnant(7))));
        assert_eq!(suivant(&[c(4, 1, m(7, -3))]), Some((0, Raison::SousLeCout)));
        // Personne au coût : ordre du salon, sans égard à l'excédent.
        assert_eq!(suivant(&[c(2, 1, m(7, -1)), c(1, 1, m(7, -900))]), Some((1, Raison::SousLeCout)));
    }

    #[test]
    fn autre_tete_et_plusieurs_merveilles() {
        let t = [c(0, 1, m(9, 500)), c(1, 1, m(4, 2)), c(2, 1, m(4, 8)), c(3, 1, Tete::Autre)];
        // Un perdant dont la file est passée à autre chose reçoit sa production d'abord.
        assert_eq!(suivant(&t), Some((3, Raison::AutreTete)));
        // Puis la merveille de plus petit index, puis l'autre.
        assert_eq!(suivant(&t[..3]), Some((2, Raison::Gagnant(4))));
        assert_eq!(suivant(&t[..1]), Some((0, Raison::Gagnant(9))));
    }

    /// Maquette du jeu : (joueur, file de merveilles, progression de chacune, production). Un
    /// achèvement retire la merveille des autres files et leur rend 50 % sur la tête suivante.
    struct Ville {
        joueur: i32,
        file: Vec<usize>,
        progression: [i32; 3],
        production: Option<i32>,
    }

    fn derouler(villes: &mut [Ville], cout: i32) -> Vec<(i32, usize)> {
        let mut gagnees = Vec::new();
        for _ in 0..PLAFOND {
            let en_attente: Vec<usize> = (0..villes.len()).filter(|&i| villes[i].production.is_some()).collect();
            let candidats: Vec<Candidat> = en_attente
                .iter()
                .map(|&i| {
                    let v = &villes[i];
                    let tete = v.file.first().map_or(Tete::Autre, |&w| m(w as i32, v.progression[w] + v.production.unwrap() - cout));
                    c(v.joueur, 0, tete)
                })
                .collect();
            let Some((i, _)) = suivant(&candidats) else { return gagnees };
            let i = en_attente[i];
            let production = villes[i].production.take().unwrap();
            let Some(&w) = villes[i].file.first() else { continue };
            villes[i].progression[w] += production;
            if villes[i].progression[w] < cout {
                continue;
            }
            gagnees.push((villes[i].joueur, w));
            villes[i].file.remove(0);
            for v in villes.iter_mut() {
                if let Some(p) = v.file.iter().position(|&x| x == w) {
                    v.file.remove(p);
                    // Récupération : ajoutée à l'appel différé de la ville.
                    v.production = Some(v.production.unwrap_or(0) + v.progression[w] / 2);
                }
            }
        }
        panic!("départage sans fin");
    }

    #[test]
    fn perdants_departages_sur_la_merveille_suivante() {
        // 0, 1 et 2 visent la merveille 1 ; 0 et 1 ont ensuite la 2 en file, presque finie. 2 gagne
        // la 1 ; la 2 va alors au plus gros excédent, au joueur 1 malgré l'ordre du salon.
        let mut v = [
            Ville { joueur: 0, file: vec![1, 2], progression: [0, 90, 80], production: Some(20) },
            Ville { joueur: 1, file: vec![1, 2], progression: [0, 85, 95], production: Some(20) },
            Ville { joueur: 2, file: vec![1], progression: [0, 95, 0], production: Some(40) },
        ];
        assert_eq!(derouler(&mut v, 100), [(2, 1), (1, 2)]);
        // Plus aucun appel en attente : rien n'est perdu.
        assert!(v.iter().all(|v| v.production.is_none()));
    }

    #[test]
    fn merveille_disputee() {
        // Un autre humain l'a en tête.
        assert!(disputee(7, 0, &[], &[(1, 3), (1, 7)]));
        // Le joueur lui-même ne compte pas.
        assert!(!disputee(7, 1, &[], &[(1, 7), (2, 3)]));
        // Un appel déjà différé pour elle.
        assert!(disputee(7, 1, &[3, 7], &[]));
        assert!(!disputee(7, 1, &[3, -1], &[]));
    }

    #[test]
    fn table_des_appels_differes() {
        let d = |joueur, ville, p| Differe { joueur, ville, batiment: p, unite: p + 1, quartier: p + 2, reportable: p + 3, permis: 0 };
        let mut t = Vec::new();
        for x in [d(2, 5, 10), d(0, 9, 20), d(2, 3, 30), Differe { permis: 1, ..d(2, 5, 100) }] {
            differer(&mut t, x);
        }
        assert_eq!(t.iter().map(Differe::cle).collect::<Vec<_>>(), [(0, 9), (2, 3), (2, 5)]);
        assert_eq!(t[2], Differe { joueur: 2, ville: 5, batiment: 110, unite: 112, quartier: 114, reportable: 116, permis: 1 });
        assert_eq!([T_BATIMENT, T_UNITE, T_QUARTIER, u32::MAX].map(|x| t[2].production(x)), [110, 112, 114, 116]);
        // Pas de panique, même sur des valeurs absurdes.
        differer(&mut t, Differe { batiment: i32::MAX, ..d(2, 5, 0) });
    }

    /// Deux valeurs bornées : [plancher présent, plancher, plafond présent, plafond, valeur].
    fn structure(a: [i32; 5], p: [i32; 5]) -> [u8; TAILLE_RENDEMENT] {
        let mut t = [0u8; TAILLE_RENDEMENT];
        for (o, v) in [(0, a), (0x30, p)] {
            t[o] = v[0] as u8;
            t[o + 8] = v[2] as u8;
            for (d, x) in [(4, v[1]), (0xc, v[3]), (0x10, v[4])] {
                t[o + d..o + d + 4].copy_from_slice(&x.to_le_bytes());
            }
        }
        t
    }

    #[test]
    fn rendement_d_une_ville() {
        // 40 de production, +25 % (25 × 256 = 6400), plancher de -100 % comme le pose le jeu.
        let plancher = |v| [1, -25600, 0, 0, v];
        assert_eq!(rendement(&structure([0, 0, 0, 0, 40 * 256], plancher(6400))), 50 * 256);
        assert_eq!(rendement(&structure([0, 0, 0, 0, 40 * 256], plancher(-60000))), 0);
        // Plafond, puis plancher ; bornes absentes ignorées.
        assert_eq!(rendement(&structure([0, 99999, 1, 512, 1000], plancher(0))), 512);
        assert_eq!(rendement(&structure([1, 700, 1, 512, 1000], plancher(0))), 700);
        // Division tronquée vers zéro : -3 × 50 % = -1,5, soit -1.
        assert_eq!(rendement(&structure([0, 0, 0, 0, -3], plancher(12800))), -4);
    }

    fn simple(progression: i32, production: i32, cout: i32) -> Avancement {
        Avancement {
            progression,
            production,
            reserve: 0,
            cout,
            merveilles: 0x100,
            riviere: None,
            case: 0,
            propre: 0x100,
            quartier: None,
            joueur_batiments: 0,
            joueur_merveilles: 0,
        }
    }

    #[test]
    fn excedent_comme_le_jeu() {
        // BGE-141E15, Paris, Kilwa : 499,9 sur 400.
        assert_eq!(excedent(&simple(127974, 0, 400)), 127974 - 102400);
        assert_eq!(excedent(&Avancement { reserve: 256, ..simple(0, 512, 3) }), 0);
        // +15 % aux merveilles : fx(1,0) + fx(0,15) = 256 + 38.
        assert_eq!(excedent(&Avancement { joueur_merveilles: 15, ..simple(0, 25600, 0) }), 29400);
        // Rivière et quartier s'appliquent s'ils sont présents, la case seulement au-dessus de 1.
        let a = Avancement { riviere: Some(0x180), case: 0x80, quartier: Some(0x200), ..simple(0, 25600, 0) };
        assert_eq!(excedent(&a), 76800);
        assert_eq!(excedent(&Avancement { case: 0x200, ..a }), 153600);
        // Aucune panique aux extrêmes.
        let x = i32::MAX;
        excedent(&Avancement {
            progression: x,
            production: x,
            reserve: x,
            cout: x,
            merveilles: x,
            riviere: Some(x),
            case: x,
            propre: x,
            quartier: Some(x),
            joueur_batiments: x,
            joueur_merveilles: i32::MIN,
        });
    }

    #[test]
    fn conversions_24_8() {
        assert_eq!([fx(0.0), fx(1.0), fx(1.5), fx(0.15), fx(-0.5)], [0, 256, 384, 38, -128]);
        assert_eq!([produit(0x180, 0x200), produit(-1, 0x80)], [0x300, -1]);
    }

    #[test]
    fn personnage_au_plus_de_points() {
        // Le second du salon.
        assert_eq!(reclamant(&[(0, 100 * 256), (1, 100 * 256 + 1)]), Some(1));
        assert_eq!(reclamant(&[(5, 300), (3, 300)]), Some(3));
        assert_eq!(reclamant(&[(4, 1)]), Some(4));
        assert_eq!(reclamant(&[]), None);
        assert_eq!(reclamant(&[(4, -0x100)]), None);
    }

    #[test]
    fn reservation_provisoire() {
        assert_eq!(issue(0, Some(1)), Issue::Designer(1)); // remplacée
        assert_eq!(issue(1, Some(1)), Issue::Inchange); // gardée
        assert_eq!(issue(1, None), Issue::Inchange); // aucun éligible
        assert_eq!(issue(-1, None), Issue::Inchange);
        assert_eq!(issue(-1, Some(2)), Issue::Designer(2));
        assert!(examiner(-1, false, false) && examiner(2, true, true));
        assert!(!examiner(2, true, false) && !examiner(2, false, true));
    }

    #[test]
    fn phases_ou_reattribuer() {
        assert!(reattribution(0, MODE_SIMULTANE, &[false, true]));
        assert!(reattribution(0, MODE_DYNAMIQUE, &[true, true]));
        assert!(!reattribution(0, MODE_DYNAMIQUE, &[true, false]));
        // TURNMODE_SEQUENTIAL.
        assert!(!reattribution(0, 0x5681_fb60, &[true]));
        // Congrès, ou IA avant la phase 0.
        assert!(!reattribution(1, MODE_SIMULTANE, &[true]) && !reattribution(u32::MAX, MODE_SIMULTANE, &[true]));
    }

    #[test]
    fn hachages_des_modes() {
        let h = |s: &str| {
            !s.bytes().fold(!0u32, |c, b| (0..8).fold(c ^ b as u32, |c, _| if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 }))
        };
        assert_eq!(!h("TURNMODE_SIMULTANEOUS"), MODE_SIMULTANE);
        assert_eq!(!h("TURNMODE_DYNAMIC"), MODE_DYNAMIQUE);
    }
}
