//! Merveilles mondiales et personnages illustres disputés au passage de tour, et victoire culturelle, sous
//! macOS : le pendant de priorites.rs (voir son en-tête : le défaut, les cinq détours, le départage). Correctif
//! POL, soumis à l'option de partie `BGD_PRIORITES_TOUR`, décochée par défaut (`pol::priorites_tour`).
//! Les règles sont communes avec Windows (priorites_regle.rs, priorites_culture.rs) et le déroulé est le même, fonction par
//! fonction : toutes les machines d'une partie doivent décider de la même façon, au même instant.
//!
//! Relevé : analyses/priorites_tour/macos.md et culturelle_macos.md (Civ6 Aspyr 1.4.6, arm64 et x86_64). Ce qui diffère :
//! - `DoTurn` (`18005ca80`) est intégrée à `Player::Processor::Update` ; `TurnManager`, détournée des
//!   deux côtés, existe.
//! - Le type de la tête de file, la condition de rivière, le multiplicateur de quartier et `CanClaim`
//!   sans réclamant sont intégrés à leurs appelantes : refaits ici à partir des mêmes données.
//! - L'accès en écriture `18072a920` est recopié partout. `en_ecriture` (file d'une ville) et
//!   `entree_en_ecriture` (personnages) le contiennent : elles notent la variable modifiée.
//! - Trois fonctions écrivent leur résultat à une adresse reçue à part, `x8` en arm64, `rdi` en
//!   x86_64 : elles passent par `appel_resultat_cache`, qui place les registres.
//! - `18027ea50` (touristes que les autres prennent à un joueur) est intégrée à son appelante : refaite par la
//!   somme des prises. L'exigence est réévaluée sans passer par le foncteur de son abonnement.
//!
//! Tout ou rien : les fonctions détournées, appelées ou lues sont comparées en entier avant le premier
//! détour ; une pose interrompue rend les octets du jeu. Dans les deux cas `installer` échoue, macos.rs
//! ne lève pas `ST_POL`, et le salon n'annonce pas cette machine (startup_proxy/src/macos_salon.rs,
//! `indisponible`) : les correctifs POL sont coupés pour tous, option cochée ou non. Pas de réglage local.

// Les relevés de l'autre architecture ne servent qu'aux tests qui lisent le jeu installé.
#![allow(dead_code)]

use super::journal::log;
use super::priorites_culture::{self as culture, Drapeaux, Suivi};
use super::priorites_regle::{self as regle, Avancement, Candidat, Differe, Issue, Raison, Tete};
use super::{coalesce, patch, pol};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

struct Fonction {
    adresse: usize,
    /// Jusqu'à la fonction suivante, remplissage compris.
    taille: usize,
    /// FNV-1a 64 de cette plage : décalages, données et appels de cette version du jeu.
    empreinte: u64,
}

struct Detour {
    f: Fonction,
    /// Octets recopiés dans le trampoline, sans adresse relative.
    prologue: usize,
}

struct Jeu {
    /// `180344a30` (TurnManager, premier) : tour d'un joueur, `*TurnManager`.
    tour: Detour,
    /// `1800fc330` (file) : production du tour d'une ville.
    production: Detour,
    /// `1800f5080` (file, *i32, *i32, u8) : verse une production à la tête de file.
    progres: Detour,
    /// `18020d530` (personnages, joueur, classe) : désignation du réclamant.
    points: Detour,
    /// `18089dea0` (exigence) -> 0 remplie, 1 non : visiteurs d'un attaquant contre touristes domestiques
    /// d'un défenseur. D'autres exigences ont le même début, pas la même empreinte.
    exigence: Detour,

    /// `18005b3e0` () -> hachage du mode de la phase
    mode_de_tour: Fonction,
    /// `18005e410` (joueur)
    blocage: Fonction,
    /// `180044d60` () -> joueurs vivants en +0x50..+0x58
    gestionnaire: Fonction,
    /// `1802f9820` (joueur) -> bool
    est_humain: Fonction,
    /// `1802610b0` (joueur) -> modificateurs
    modificateurs: Fonction,
    /// `1802610f0` (modificateurs, hachage) -> i32
    modificateur: Fonction,
    /// `1807d04a0` () -> (début, fin) des définitions
    batiments: Fonction,
    /// (ville) -> sa file, notée comme modifiée
    en_ecriture: Fonction,
    /// `1800fd080` (file) -> bâtiment en tête, -1 sinon
    tete: Fonction,
    /// `1800fca00` (file, bâtiment, -1) -> i32
    cout: Fonction,
    /// `180044d40` () -> plan de la carte, dont la méthode +0x48 rend une case
    plan: Fonction,
    /// `1800ff8e0`, résultat caché (file, bâtiment) -> i32
    mult_case: Fonction,
    /// `18012ff20`, résultat caché (ville, rendement, type, 0) -> 0x60 octets
    rendement: Fonction,
    /// `180209af0` (personnages, joueur, individu) -> bool, sans regarder le réclamant
    peut_prendre: Fonction,
    /// `18020a040` (personnages, joueur, individu)
    reserver: Fonction,
    /// (personnages, individu) -> son entrée ; note les entrées comme modifiées
    entree_en_ecriture: Fonction,
    /// `18020a920` () -> Game_GreatPeople
    personnages: Fonction,
    /// `1802e3a90`, résultat caché (points du joueur, classe) -> i32
    total_points: Fonction,
    /// `1802f9860` (joueur) -> bool
    est_majeur: Fonction,
    /// `1802a6be0` (diplomatie, id) -> bool
    a_rencontre: Fonction,
    /// `1802805b0` (culture) -> i32
    visiteurs: Fonction,
    /// `180282cb0` (culture, id de la cible) : recalcule les touristes pris
    paire: Fonction,
    /// `18064a6d0` (variable, *i32) : écrit une variable synchronisée
    ecrire_i32: Fonction,
    /// (exigence, publier) : la teste, puis publie son état s'il change
    reevaluer: Fonction,

    /// `18027ce10` (culture, joueur visé) -> i32. Détournée avant nous par `spectateurs`, qui en vérifie
    /// lui-même l'empreinte et sans lequel les correctifs POL sont coupés : pas revérifiée ici.
    prise: Fonction,

    /// Fonctions seulement lues, dont dépendent les décalages de ce module :
    /// `Player::Processor::Update` (drapeaux, `premier`), `1801049b0` (multiplicateurs, rivière,
    /// quartier), `1803650f0` (villes d'un joueur, leur file), réglage de « simultané » d'un joueur,
    /// `1809755e0` (publication de l'état d'une exigence), foncteur de l'abonnement au début de tour.
    contexte: [Fonction; 6],

    /// Données : drapeaux d'un octet par joueur, puis index de phase (u32).
    tour_a_faire: usize,
    premier_tour: usize,
    phase: usize,
    /// Octet par joueur : le jeu doit encore l'activer. Octet seul : tour de jeu fini.
    a_activer: usize,
    tour_fini: usize,
    /// Pointeurs : partie, paramètres globaux, gestionnaire des joueurs (rendu par `gestionnaire`).
    partie: usize,
    parametres: usize,
    /// Tables virtuelles de l'exigence culturelle et du foncteur qui l'abonne ; ce dernier dans un nœud.
    vt_exigence: usize,
    vt_foncteur: usize,
    noeud_foncteur: usize,
}

const fn f(adresse: usize, taille: usize, empreinte: u64) -> Fonction {
    Fonction { adresse, taille, empreinte }
}

const fn d(adresse: usize, taille: usize, empreinte: u64, prologue: usize) -> Detour {
    Detour { f: f(adresse, taille, empreinte), prologue }
}

const ARM: Jeu = Jeu {
    tour: d(0xa5a1d8, 0x50c, 0xaa47_e4bc_5ad7_3745, 16),
    production: d(0x2a9c38, 0x494, 0x23be_289c_9822_f0a8, 16),
    progres: d(0x2aa188, 0x598, 0xa11b_8781_a3d8_98fa, 16),
    points: d(0x5faa34, 0x184, 0x2eb1_422a_0587_e692, 16),
    exigence: d(0xd1753c, 0x150, 0xa6d1_2007_aa9f_101a, 16),
    mode_de_tour: f(0x8ae6d0, 0x3c, 0x194f_ad58_7554_b4b7),
    blocage: f(0x9f5f84, 0xb8, 0x37a3_c15f_8971_3209),
    gestionnaire: f(0x3bbe9c, 0x10, 0x213d_b14a_f936_b83f),
    est_humain: f(0x9bed74, 0x28, 0x9c90_d851_28b5_9cbf),
    modificateurs: f(0x8af530, 0xc, 0xbeeb_350d_8e1d_570e),
    modificateur: f(0x8afc84, 0x4c, 0xdae7_d91e_203b_9f1d),
    batiments: f(0x1e33c8, 0x18, 0x534e_5c56_04c4_a4a8),
    en_ecriture: f(0x95f0e4, 0xcc, 0xd59a_0af8_c547_33aa),
    tete: f(0x2aa754, 0x38, 0x1988_ae3c_e38c_b2ac),
    cout: f(0x2b0304, 0x2b8, 0x9b4f_997f_3772_5ea3),
    plan: f(0x3bbe1c, 0x1c, 0xee0d_f415_5c57_fe05),
    mult_case: f(0x2ae060, 0x28c, 0x3113_8cf0_df89_7c04),
    rendement: f(0x2f6d04, 0x1164, 0x12de_4832_43da_a90f),
    peut_prendre: f(0x5f4ed0, 0x12c, 0xf993_c3c1_94f2_e7f7),
    reserver: f(0x5f63e0, 0x130, 0x6a56_ca80_6d02_78aa),
    entree_en_ecriture: f(0x5f6510, 0xf0, 0x5f5d_f1c7_cafc_131a),
    personnages: f(0x5f3d14, 0x54, 0xc251_b195_deea_6615),
    total_points: f(0x993aa0, 0x38, 0x305a_4f78_435d_b407),
    est_majeur: f(0x9bee9c, 0x3c, 0xfcd0_a204_4460_2263),
    a_rencontre: f(0x91fb20, 0x6c, 0xc291_d8eb_c1d3_4406),
    visiteurs: f(0x8dd390, 0x90, 0xf919_dd7e_964f_47ec),
    paire: f(0x8e8acc, 0x1ac, 0xf178_a77c_0343_61df),
    ecrire_i32: f(0x4f3950, 0xcc, 0x68ad_1ca0_d303_9662),
    reevaluer: f(0xc7b210, 0x4c, 0x05a6_bf86_81fa_0f6b),
    prise: f(0x8e8c78, 0x100, 0x9277_f3e8_e731_8705),
    contexte: [
        f(0x9f6578, 0x1dc, 0x3d50_9baa_d3a3_c23b),
        f(0x2abf48, 0x4e0, 0x83a3_b6db_df58_5c48),
        f(0xad2ae0, 0xa34, 0x4b6f_e587_fc8d_79cb),
        f(0x9f6048, 0x27c, 0x57c4_8dbc_13af_fc1b),
        f(0xc7b458, 0x12c, 0x6e05_ebde_433a_6c80),
        f(0xeace88, 0xc8, 0x81d3_a301_42b0_4ed7),
    ],
    tour_a_faire: 0x1394150,
    premier_tour: 0x1394190,
    phase: 0x138e460,
    a_activer: 0x13941d0,
    tour_fini: 0x13936e5,
    partie: 0x1390218,
    parametres: 0x1390220,
    vt_exigence: 0x132a2f0,
    vt_foncteur: 0x1366440,
    noeud_foncteur: 0x28,
};

const X86: Jeu = Jeu {
    tour: d(0xa5b170, 0x5e0, 0xa1e0_8e0f_77df_6ca1, 17),
    production: d(0x28f170, 0x4c0, 0x8b3a_23c2_3645_9a27, 20),
    progres: d(0x28f6d0, 0x600, 0x5aef_e696_c2f3_675b, 20),
    points: d(0x5f8740, 0x1b0, 0x05db_60aa_cd62_d177, 17),
    exigence: d(0xd2df20, 0x110, 0x5603_8c50_8f55_755d, 15),
    mode_de_tour: f(0x891b50, 0x40, 0xac99_951e_a51c_e9c0),
    blocage: f(0x9ef150, 0xc0, 0xd2f6_8dfd_3a27_cf37),
    gestionnaire: f(0x3ae7c0, 0x20, 0x2914_a887_2e12_ab2d),
    est_humain: f(0x9b5e40, 0x30, 0xf4fd_d187_b8c6_e22f),
    modificateurs: f(0x892ab0, 0x10, 0xe28c_1650_41ac_5314),
    modificateur: f(0x893270, 0x50, 0x2a42_29f1_9472_3e6c),
    batiments: f(0x1b8f90, 0x20, 0xa9fb_e101_1883_1924),
    en_ecriture: f(0x94f740, 0xc0, 0x301e_879a_3b18_543a),
    tete: f(0x28fd00, 0x30, 0x5246_bab8_e751_0eb0),
    cout: f(0x2962e0, 0x2f0, 0xf014_9227_2552_1b76),
    plan: f(0x3ae6f0, 0x20, 0xa986_3289_9213_8b6f),
    mult_case: f(0x293d90, 0x2a0, 0xb669_4b7b_4d86_7e35),
    rendement: f(0x2dea60, 0x1370, 0xb919_6489_c0c2_3530),
    peut_prendre: f(0x5f2640, 0x110, 0x5f65_5d38_ebbb_db67),
    reserver: f(0x5f3ae0, 0x100, 0xad09_ba6d_ac8d_46ec),
    entree_en_ecriture: f(0x5f3be0, 0x100, 0x01ee_dc33_f698_0df0),
    personnages: f(0x5f13a0, 0x40, 0x3f61_a033_42e8_8221),
    total_points: f(0x987570, 0x40, 0xd095_1c67_5513_94f5),
    est_majeur: f(0x9b5f60, 0x30, 0xbad0_5d00_bd01_b861),
    a_rencontre: f(0x90c9a0, 0x60, 0x809e_95b6_7252_5599),
    visiteurs: f(0x8c40d0, 0x90, 0x8e13_62aa_c43c_a361),
    paire: f(0x8d0430, 0x1d0, 0xe948_340d_7247_b16e),
    ecrire_i32: f(0x4e5500, 0xc0, 0xcb23_a040_0bb6_ff0d),
    reevaluer: f(0xc95970, 0x40, 0x4dd6_33c2_668f_9f3e),
    prise: f(0x8d0600, 0x110, 0x578b_f926_14c4_93f6),
    contexte: [
        f(0x9ef7a0, 0x1e0, 0xad7e_cd16_9656_1d58),
        f(0x291880, 0x580, 0x2809_f9d7_d440_d8e5),
        f(0xadaf00, 0xb30, 0xaf58_52ab_5fd6_a0a4),
        f(0x9ef220, 0x2f0, 0x7fee_3c2e_b80b_febf),
        f(0xc95c10, 0x110, 0xdd10_4857_7bea_ecf5),
        f(0xee5140, 0xa0, 0x63f2_5d5a_8c76_e3aa),
    ],
    tour_a_faire: 0x13e0118,
    premier_tour: 0x13e0158,
    phase: 0x13da2f0,
    a_activer: 0x13e0198,
    tour_fini: 0x13df675,
    partie: 0x13dc0b0,
    parametres: 0x13dc0b8,
    vt_exigence: 0x1377bc0,
    vt_foncteur: 0x13b3d10,
    noeud_foncteur: 0x30,
};

const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

impl Jeu {
    fn detours(&self) -> [&Detour; 5] {
        [&self.tour, &self.production, &self.progres, &self.points, &self.exigence]
    }

    /// Fonctions appelées (`APPELEES`), puis lues.
    fn autres(&self) -> [&Fonction; 30] {
        let [c0, c1, c2, c3, c4, c5] = &self.contexte;
        [
            &self.mode_de_tour,
            &self.blocage,
            &self.gestionnaire,
            &self.est_humain,
            &self.modificateurs,
            &self.modificateur,
            &self.batiments,
            &self.en_ecriture,
            &self.tete,
            &self.cout,
            &self.plan,
            &self.mult_case,
            &self.rendement,
            &self.peut_prendre,
            &self.reserver,
            &self.entree_en_ecriture,
            &self.personnages,
            &self.total_points,
            &self.est_majeur,
            &self.a_rencontre,
            &self.visiteurs,
            &self.paire,
            &self.ecrire_i32,
            &self.reevaluer,
            c0,
            c1,
            c2,
            c3,
            c4,
            c5,
        ]
    }
}

const APPELEES: usize = 24;

// Modificateurs de production d'un joueur, en pourcentage : bâtiments, merveilles.
const MOD_BATIMENTS: u32 = 0xc1a0_05d2;
const MOD_MERVEILLES: u32 = 0x5953_bf98;

// Joueur : identifiant, vivant, actif, simultané en mode dynamique, villes, points de personnages.
const J_ID: usize = 0xe0;
const J_VIVANT: usize = 0x260;
const J_ACTIF: usize = 0x290;
const J_SIMULTANE: usize = 0x2a8;
const J_VILLES: usize = 0x6d8;
const J_POINTS: usize = 0x748;
const J_DIPLOMATIE: usize = 0x6e8;
const J_CULTURE: usize = 0x6f8;
// Liste des villes : premier nœud ; nœud : ville en +0, suivant.
const VILLES_PREMIER: usize = 0xd8;
const NOEUD_SUIVANT: usize = 0x10;
// Ville : identifiant, propriétaire, file de production.
const V_ID: usize = 0xb0;
const V_PROPRIETAIRE: usize = 0xe0;
const V_FILE: usize = 0x10d8;
// File : éléments (0x38 octets) et leur nombre, ville, index du rendement « production », report,
// progression par bâtiment, case d'un bâtiment posé (i16) et nombre, multiplicateur par bâtiment,
// multiplicateurs des merveilles et des rivières, couples (quartier, pourcentage).
const F_ELEMENTS: usize = 0x1d0;
const F_NOMBRE: usize = 0x1e0;
const F_VILLE: usize = 0x1e8;
const F_RENDEMENT: usize = 0x1f0;
const F_REPORT: usize = 0x1f4;
const F_PROGRESSIONS: usize = 0x218;
const F_CASES: usize = 0x290;
const F_CASES_NOMBRE: usize = 0x2a0;
const F_MULTIPLICATEURS: usize = 0x2a8;
const F_MERVEILLES: usize = 0x308;
const F_RIVIERES: usize = 0x30c;
const F_QUARTIERS: usize = 0x3b8;
// Élément de file : unité, bâtiment, quartier, genre (0, 1, 2 dans le même ordre).
const L_UNITE: usize = 0xc;
const L_BATIMENT: usize = 0x10;
const L_QUARTIER: usize = 0x14;
const L_GENRE: usize = 0x2c;
// Plan : méthode « case » de sa table ; case : nombre de rivières (i8).
const P_CASE: usize = 0x48;
const C_RIVIERES: usize = 0x37;
// Définition d'un bâtiment : exemplaires au monde, présence et adresse du quartier, drapeaux.
const D_MAX_MONDE: usize = 0x40;
const D_QUARTIER_LU: usize = 0xf8;
const D_QUARTIER_REQUIS: usize = 0x100;
const D_DRAPEAUX: usize = 0x158;
const D_QUARTIER: usize = 0x218;
const D_MERVEILLE: u8 = 0x40;
// Personnages : début et fin du tableau des entrées ; entrée : individu,
// classe, ère, réclamant.
const G_ENTREES: usize = 0x108;
const E_TAILLE: usize = 0x18;
const E_CLASSE: usize = 4;
const E_ERE: usize = 8;
const E_RECLAMANT: usize = 0x10;

// Culture d'un joueur : accumulée (24.8), touristes domestiques (variable synchronisée, puis valeur).
const C_ACCUMULEE: usize = 0x5a0;
const C_DOMESTIQUES_VAR: usize = 0x5a8;
const C_DOMESTIQUES: usize = 0x5b8;
// Majeurs vivants [début, fin) ; culture par touriste domestique (TOURISM_CULTURE_PER_CITIZEN).
const GJ_MAJEURS_VIVANTS: usize = 0xb50;
const P_CULTURE_PAR_TOURISTE: usize = 0x6d0;
// Signaux de la partie ; sentinelle de la liste des abonnés au début de tour ; nœud : suivant en +0 ;
// foncteur : table en +0, exigence ; exigence : attaquant, défenseur, son test dans sa table.
const PARTIE_SIGNAUX: usize = 0x288;
const S_DEBUT_DE_TOUR: usize = 0x998;
const FO_EXIGENCE: usize = 8;
const X_ATTAQUANT: usize = 0x30;
const X_DEFENSEUR: usize = 0x40;
const VT_EXIGENCE_TEST: usize = 0xb8;
/// Appel du foncteur, dans sa table : `contexte[5]`.
const VT_FONCTEUR_APPEL: usize = 0x30;
/// Clé d'interface des objets d'une exigence (méthode +0x18).
const CLE_OBJET: [u8; 16] = [0x49, 0x4c, 0xca, 0x3b, 0x22, 0xf4, 0xae, 0x44, 0x8a, 0x10, 0x85, 0x7b, 0x3e, 0xce, 0xfd, 0x3a];

/// Garde-fou du parcours des abonnés.
const ABONNES_MAX: usize = 100_000;
/// Le jeu a 64 emplacements de joueurs : les drapeaux sont lus dans ces bornes.
const JOUEURS: i32 = 64;
/// Garde-fou du parcours des villes d'un joueur.
const VILLES_MAX: usize = 10_000;
/// Lignes de journal au plus par partie.
const MAX_LOGS: u32 = 60;

/// Les cinq détours sont posés. Tant que c'est faux, ils passent tous à l'originale : une pose
/// interrompue dont le retrait échouerait ne change rien au jeu.
static POSE: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMP_TOUR: AtomicUsize = AtomicUsize::new(0);
static TRAMP_PRODUCTION: AtomicUsize = AtomicUsize::new(0);
static TRAMP_PROGRES: AtomicUsize = AtomicUsize::new(0);
static TRAMP_POINTS: AtomicUsize = AtomicUsize::new(0);
static TRAMP_EXIGENCE: AtomicUsize = AtomicUsize::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);

/// Premiers tours d'humains en cours, sous POL et l'option cochée. Un compteur : l'élimination
/// d'un humain peut lancer une passe complète à l'intérieur d'un tour ; seul le tour le plus externe départage.
static REPORT: AtomicU32 = AtomicU32::new(0);
/// Passe lancée par un tour parti hors d'elle : rien n'y est différé, personne ne départagerait.
static SANS_DIFFERER: AtomicBool = AtomicBool::new(false);
static PHASE_REPORT: AtomicU8 = AtomicU8::new(NORMAL);
const NORMAL: u8 = 0;
/// Départage : toute production d'un humain sur une merveille mondiale est différée.
const DEPARTAGE: u8 = 1;
/// Plafond atteint : tout est rejoué par l'originale, plus rien n'est différé.
const VIDANGE: u8 = 2;

/// Victoire culturelle : tours de majeurs en cours, IA comprises. Distinct de `REPORT`, réservé aux humains.
static SUIVI: Suivi = Suivi::new();

struct Etat {
    /// Triée par (joueur, ville).
    differes: Vec<Differe>,
    /// Joueurs dont la file a bougé pendant le départage, un bit par identifiant.
    touches: u64,
    /// Production du tour en cours : (file, valeur pour une unité, pour un quartier).
    rendements: Option<(usize, i32, i32)>,
}

/// Verrou jamais gardé pendant un appel au jeu : ses fonctions repassent par nos détours.
static ETAT: Mutex<Etat> = Mutex::new(Etat { differes: Vec::new(), touches: 0, rendements: None });

fn etat() -> MutexGuard<'static, Etat> {
    ETAT.lock().unwrap_or_else(|e| e.into_inner())
}

// "C-unwind", comme sous Windows. Le proxy est compilé avec `panic = "abort"` : rien n'est
// remis en place ici si une exception C++ du jeu traversait ces cadres.
type TourFn = unsafe extern "C-unwind" fn(usize, u32);
type ProductionFn = unsafe extern "C-unwind" fn(usize);
type ProgresFn = unsafe extern "C-unwind" fn(usize, *const i32, *const i32, u32);
type PointsFn = unsafe extern "C-unwind" fn(usize, usize, i32);
type ExigenceFn = unsafe extern "C-unwind" fn(usize) -> u32;

unsafe fn rd<T: Copy>(addr: usize) -> T {
    std::ptr::read_unaligned(addr as *const T)
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Nouvelle partie (`drop_slot`, `DllCreateGameContext`) : l'état de la précédente ne vaut plus.
pub fn reset() {
    let mut e = etat();
    e.differes.clear();
    e.touches = 0;
    e.rendements = None;
    drop(e);
    REPORT.store(0, Ordering::Relaxed);
    PHASE_REPORT.store(NORMAL, Ordering::Relaxed);
    SUIVI.reset();
    LOGS.store(0, Ordering::Relaxed);
    #[cfg(feature = "diag")]
    super::priorites_diag::reset();
}

fn journal(ligne: impl FnOnce() -> String) {
    let n = LOGS.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LOGS {
        log(&format!("turn priority: {}", ligne()));
    } else if n == MAX_LOGS {
        log("turn priority: further lines omitted for this game");
    }
}

fn gc(f: &Fonction) -> usize {
    donnee(f.adresse)
}

fn donnee(adresse: usize) -> usize {
    BASE.load(Ordering::Relaxed) + adresse
}

/// Appelle `f(a, b, c, d)`, fonction du jeu qui écrit son résultat à l'adresse `resultat`, reçue à part :
/// `x8` en arm64, `rdi` en x86_64, où les autres arguments se décalent d'un registre. Un saut, pas un
/// appel : ni pile ni cadre, `f` revient directement à l'appelant. Le tampon est à l'appelant, donc
/// déjà rempli comme sous Windows, et de la taille que `f` écrit.
#[unsafe(naked)]
unsafe extern "C-unwind" fn appel_resultat_cache(f: usize, resultat: *mut u8, a: usize, b: usize, c: usize, d: usize) {
    #[cfg(target_arch = "aarch64")]
    core::arch::naked_asm!(
        "mov x16, x0",
        "mov x8, x1",
        "mov x0, x2",
        "mov x1, x3",
        "mov x2, x4",
        "mov x3, x5",
        "br x16",
    );
    #[cfg(target_arch = "x86_64")]
    core::arch::naked_asm!(
        "mov rax, rdi",
        "mov rdi, rsi",
        "mov rsi, rdx",
        "mov rdx, rcx",
        "mov rcx, r8",
        "mov r8, r9",
        "jmp rax",
    );
}

// ------------------------------------------------------------------ joueurs

/// Joueurs du jeu, dans l'ordre de leurs identifiants.
unsafe fn joueurs() -> Vec<usize> {
    let f: unsafe extern "C-unwind" fn() -> usize = std::mem::transmute(gc(&JEU.gestionnaire));
    let g = f();
    if g == 0 {
        return Vec::new();
    }
    let (debut, fin): (usize, usize) = (rd(g + 0x50), rd(g + 0x58));
    if debut == 0 {
        return Vec::new();
    }
    (debut..fin).step_by(8).map(|p| rd::<usize>(p)).filter(|&j| j != 0).collect()
}

unsafe fn id(joueur: usize) -> i32 {
    rd(joueur + J_ID)
}

unsafe fn vivant(joueur: usize) -> bool {
    rd::<u8>(joueur + J_VIVANT) != 0
}

unsafe fn actif(joueur: usize) -> bool {
    rd::<u8>(joueur + J_ACTIF) != 0
}

unsafe fn humain(joueur: usize) -> bool {
    // Booléen rendu dans l'octet bas.
    let f: unsafe extern "C-unwind" fn(usize) -> u32 = std::mem::transmute(gc(&JEU.est_humain));
    f(joueur) & 0xff != 0
}

unsafe fn joueur_par_id(cherche: i32) -> Option<usize> {
    joueurs().into_iter().find(|&j| id(j) == cherche)
}

/// Humains vivants et actifs qui n'ont pas encore fait leur premier tour de production.
unsafe fn attendus() -> Vec<usize> {
    let (a_faire, premier) = (donnee(JEU.tour_a_faire), donnee(JEU.premier_tour));
    joueurs()
        .into_iter()
        .filter(|&j| {
            let i = id(j);
            (0..JOUEURS).contains(&i)
                && vivant(j)
                && actif(j)
                && rd::<u8>(a_faire + i as usize) != 0
                && rd::<u8>(premier + i as usize) != 0
                && humain(j)
        })
        .collect()
}

/// Recalcule ce qui bloque la fin de tour de ces joueurs (un bit par identifiant), comme le jeu juste
/// après leur tour : notifications, choix de production, personnage à prendre.
unsafe fn rafraichir(touches: u64) {
    if touches == 0 {
        return;
    }
    let f: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(gc(&JEU.blocage));
    for j in joueurs() {
        let i = id(j);
        if (0..JOUEURS).contains(&i) && touches & (1 << i) != 0 && vivant(j) && actif(j) {
            f(j);
        }
    }
}

fn bit(joueur: i32) -> u64 {
    if (0..JOUEURS).contains(&joueur) { 1 << joueur } else { 0 }
}

// ------------------------------------------------------------------ villes et files

unsafe fn villes(joueur: usize) -> Vec<usize> {
    let mut v = Vec::new();
    let liste: usize = rd(joueur + J_VILLES);
    if liste == 0 {
        return v;
    }
    let mut noeud: usize = rd(liste + VILLES_PREMIER);
    while noeud != 0 && v.len() < VILLES_MAX {
        let ville: usize = rd(noeud);
        if ville != 0 {
            v.push(ville);
        }
        noeud = rd(noeud + NOEUD_SUIVANT);
    }
    v
}

/// La ville d'un appel différé, si elle existe encore et n'a pas changé de main.
unsafe fn ville_de(joueur: i32, ville: u32) -> Option<usize> {
    villes(joueur_par_id(joueur)?).into_iter().find(|&v| rd::<u32>(v + V_ID) == ville && rd::<i32>(v + V_PROPRIETAIRE) == joueur)
}

unsafe fn batiment_en_tete(file: usize) -> i32 {
    let f: unsafe extern "C-unwind" fn(usize) -> i32 = std::mem::transmute(gc(&JEU.tete));
    f(file)
}

/// Type de la tête de file (`1800fd0e0`, intégrée à ses appelantes) : -1 pour un projet ou une file vide.
unsafe fn type_tete(file: usize) -> u32 {
    let tete: usize = if rd::<u32>(file + F_NOMBRE) == 0 { 0 } else { rd(file + F_ELEMENTS) };
    if tete == 0 {
        return u32::MAX;
    }
    let (index, hachage) = match rd::<i32>(tete + L_GENRE) {
        1 => (L_BATIMENT, regle::T_BATIMENT),
        0 => (L_UNITE, regle::T_UNITE),
        2 => (L_QUARTIER, regle::T_QUARTIER),
        _ => return u32::MAX,
    };
    if rd::<i32>(tete + index) == -1 { u32::MAX } else { hachage }
}

/// Le bâtiment `w` de cette file est-il posé au bord d'une rivière ? (`1800ff870`, intégrée.)
unsafe fn riviere(file: usize, w: i32) -> bool {
    if w as u32 >= rd::<u32>(file + F_CASES_NOMBRE) {
        return false;
    }
    let plan: unsafe extern "C-unwind" fn() -> usize = std::mem::transmute(gc(&JEU.plan));
    let plan = plan();
    if plan == 0 {
        return false;
    }
    let index: i16 = rd(rd::<usize>(file + F_CASES) + 2 * w as usize);
    let case_de: unsafe extern "C-unwind" fn(usize, isize) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(plan) + P_CASE));
    let case = case_de(plan, index as isize);
    case != 0 && rd::<i8>(case + C_RIVIERES) >= 1
}

/// Multiplicateur (24.8) des bâtiments de ce quartier (`1800fe1e0`, intégrée).
unsafe fn mult_quartier(file: usize, quartier: i32) -> i32 {
    let (mut p, fin): (usize, usize) = (rd(file + F_QUARTIERS), rd(file + F_QUARTIERS + 8));
    let mut m = 0x100i32;
    while p < fin {
        if rd::<i32>(p) == quartier {
            m = m.wrapping_add(regle::fx(rd::<i32>(p + 4) as f32 * 0.01));
        }
        p += 8;
    }
    m
}

/// Définition du bâtiment `w` si c'est une merveille mondiale.
unsafe fn merveille_mondiale(w: i32) -> Option<usize> {
    if w < 0 {
        return None;
    }
    let f: unsafe extern "C-unwind" fn() -> usize = std::mem::transmute(gc(&JEU.batiments));
    let table = f();
    if table == 0 {
        return None;
    }
    let (debut, fin): (usize, usize) = (rd(table), rd(table + 8));
    let entree = debut + 8 * w as usize;
    if debut == 0 || entree >= fin {
        return None;
    }
    let def: usize = rd(entree);
    (def != 0 && rd::<u8>(def + D_DRAPEAUX) & D_MERVEILLE != 0 && rd::<i32>(def + D_MAX_MONDE) == 1).then_some(def)
}

/// Production du tour de la ville pour ce type d'élément. Lecture seule : sans dernier argument, le
/// calcul du jeu ne remplit que la structure.
unsafe fn rendement(ville: usize, file: usize, type_tete: u32) -> i32 {
    #[repr(C, align(16))]
    struct Resultat([u8; regle::TAILLE_RENDEMENT]);
    let mut t = Resultat([0; regle::TAILLE_RENDEMENT]);
    let index: u32 = rd(file + F_RENDEMENT);
    appel_resultat_cache(gc(&JEU.rendement), (&mut t as *mut Resultat).cast(), ville, index as usize, type_tete as usize, 0);
    regle::rendement(&t.0)
}

/// Excédent de la merveille `w`, en tête de cette file, si `production` y était versée maintenant.
unsafe fn excedent(joueur: usize, file: usize, w: i32, def: usize, production: i32) -> Option<i32> {
    let (progressions, multiplicateurs): (usize, usize) = (rd(file + F_PROGRESSIONS), rd(file + F_MULTIPLICATEURS));
    if progressions == 0 || multiplicateurs == 0 {
        return None;
    }
    let cout: unsafe extern "C-unwind" fn(usize, i32, i32) -> i32 = std::mem::transmute(gc(&JEU.cout));
    let modificateurs: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(gc(&JEU.modificateurs));
    let modificateur: unsafe extern "C-unwind" fn(usize, u32) -> i32 = std::mem::transmute(gc(&JEU.modificateur));

    let mut case = 0i32;
    appel_resultat_cache(gc(&JEU.mult_case), (&mut case as *mut i32).cast(), file, w as u32 as usize, 0, 0);
    let quartier: usize = rd(def + D_QUARTIER);
    let quartier = (rd::<u8>(def + D_QUARTIER_LU) != 0 && rd::<usize>(def + D_QUARTIER_REQUIS) != 0 && quartier != 0)
        .then(|| mult_quartier(file, rd(quartier + 0x14)));
    let mods = modificateurs(joueur);
    Some(regle::excedent(&Avancement {
        progression: rd(progressions + 4 * w as usize),
        production,
        reserve: rd(file + F_REPORT),
        cout: cout(file, w, -1),
        merveilles: rd(file + F_MERVEILLES),
        riviere: riviere(file, w).then(|| rd(file + F_RIVIERES)),
        case,
        propre: rd(multiplicateurs + 4 * w as usize),
        quartier,
        joueur_batiments: modificateur(mods, MOD_BATIMENTS),
        joueur_merveilles: modificateur(mods, MOD_MERVEILLES),
    }))
}

// ------------------------------------------------------------------ merveilles : report

/// Un appel peut-il être différé en ce moment ? (Premier tour d'un humain, dans une passe.)
fn report_possible() -> bool {
    REPORT.load(Ordering::Relaxed) != 0 && !SANS_DIFFERER.load(Ordering::Relaxed) && coalesce::in_step()
}

/// Tous les humains vivants comptent, même celui dont c'est le tour (ses villes n'ont pas toutes
/// produit) et ceux qui sont passés : l'achèvement d'une autre merveille peut encore leur rendre 50 %.
/// Différer sans concurrent réel ne fait que retarder la production jusqu'au départage.
unsafe fn disputee(w: i32, joueur: i32) -> bool {
    // Copie sous verrou, lectures du jeu hors verrou.
    let cles: Vec<(i32, u32)> = etat().differes.iter().map(Differe::cle).collect();
    let differes: Vec<i32> = cles.iter().filter_map(|&(j, v)| ville_de(j, v)).map(|v| batiment_en_tete(v + V_FILE)).collect();
    let mut tetes = Vec::new();
    for j in joueurs().into_iter().filter(|&j| vivant(j) && humain(j)) {
        let i = id(j);
        tetes.extend(villes(j).into_iter().map(|v| (i, batiment_en_tete(v + V_FILE))));
    }
    regle::disputee(w, joueur, &differes, &tetes)
}

unsafe extern "C-unwind" fn hook_production(file: usize) {
    let original: ProductionFn = std::mem::transmute(TRAMP_PRODUCTION.load(Ordering::Acquire));
    if file == 0 || PHASE_REPORT.load(Ordering::Relaxed) != NORMAL || !report_possible() {
        return original(file);
    }
    let ville: usize = rd(file + F_VILLE);
    if ville == 0 || merveille_mondiale(batiment_en_tete(file)).is_none() {
        return original(file);
    }
    let (unite, quartier) = (rendement(ville, file, regle::T_UNITE), rendement(ville, file, regle::T_QUARTIER));
    let avant = etat().rendements.replace((file, unite, quartier));
    original(file);
    etat().rendements = avant;
}

unsafe extern "C-unwind" fn hook_progres(file: usize, production: *const i32, reportable: *const i32, permis: u32) {
    let original: ProgresFn = std::mem::transmute(TRAMP_PROGRES.load(Ordering::Acquire));
    let phase = PHASE_REPORT.load(Ordering::Relaxed);
    if phase == VIDANGE || (phase == NORMAL && !report_possible()) || file == 0 || production.is_null() || reportable.is_null() {
        return original(file, production, reportable, permis);
    }
    // Valeurs de la production du tour de cette ville : pour ce seul appel.
    let rendements = {
        let mut e = etat();
        if e.rendements.is_some_and(|r| r.0 == file) { e.rendements.take() } else { None }
    };
    let ville: usize = rd(file + F_VILLE);
    let joueur = if ville == 0 { -1 } else { rd::<i32>(ville + V_PROPRIETAIRE) };
    if phase == DEPARTAGE {
        etat().touches |= bit(joueur);
    }
    let w = batiment_en_tete(file);
    let differer = ville != 0
        && merveille_mondiale(w).is_some()
        && joueur_par_id(joueur).is_some_and(|j| humain(j))
        // La file d'une ville suivie, pas celle d'une copie : le rejeu repart de la ville.
        && file == ville + V_FILE
        && ville_de(joueur, rd(ville + V_ID)) == Some(ville)
        && (phase == DEPARTAGE || disputee(w, joueur));
    if !differer {
        return original(file, production, reportable, permis);
    }
    let p = *production;
    // Hors production du tour, c'est une récupération : elle ne dépend pas du type.
    let (unite, quartier) = rendements.map_or((p, p), |r| (r.1, r.2));
    let d = Differe { joueur, ville: rd(ville + V_ID), batiment: p, unite, quartier, reportable: *reportable, permis: permis as u8 };
    #[cfg(feature = "diag")]
    if phase == NORMAL {
        super::priorites_diag::appel_differe(joueur, d.ville, w, rendements.is_some());
    }
    regle::differer(&mut etat().differes, d);
}

// ------------------------------------------------------------------ merveilles : départage

/// Rejoue un appel différé par l'originale. La file est reprise par son accès en écriture, comme le
/// fait le jeu.
unsafe fn rejouer(d: &Differe, ville: usize) {
    let en_ecriture: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(gc(&JEU.en_ecriture));
    let original: ProgresFn = std::mem::transmute(TRAMP_PROGRES.load(Ordering::Acquire));
    let file = en_ecriture(ville);
    if file == 0 {
        return;
    }
    let production = d.production(type_tete(file));
    etat().touches |= bit(d.joueur);
    original(file, &production, &d.reportable, d.permis as u32);
}

/// État présent d'un appel différé ; `None` si la ville est perdue.
unsafe fn candidat(d: &Differe) -> Option<Candidat> {
    let ville = ville_de(d.joueur, d.ville)?;
    let file = ville + V_FILE;
    let w = batiment_en_tete(file);
    let tete = match merveille_mondiale(w) {
        Some(def) => {
            let joueur = joueur_par_id(d.joueur)?;
            // Sans progression lisible, la production suit son cours.
            excedent(joueur, file, w, def, d.batiment).map_or(Tete::Autre, |e| Tete::Merveille { index: w, excedent: e })
        }
        None => Tete::Autre,
    };
    Some(Candidat { joueur: d.joueur, ville: d.ville, tete })
}

fn retirer(cle: (i32, u32)) -> Option<Differe> {
    let mut e = etat();
    let i = e.differes.binary_search_by_key(&cle, Differe::cle).ok()?;
    Some(e.differes.remove(i))
}

/// Verse toutes les productions différées, le plus gros excédent d'abord sur chaque merveille.
unsafe fn departager() {
    PHASE_REPORT.store(DEPARTAGE, Ordering::Relaxed);
    let mut tours = 0;
    loop {
        let differes = etat().differes.clone();
        if differes.is_empty() {
            break;
        }
        if tours == regle::PLAFOND {
            journal(|| format!("{} replays reached, {} left to the game in lobby order", tours, differes.len()));
            break;
        }
        tours += 1;
        let mut candidats = Vec::with_capacity(differes.len());
        for d in &differes {
            match candidat(d) {
                Some(c) => candidats.push(c),
                None => {
                    retirer(d.cle());
                    journal(|| format!("player {}, city {}: lost during the turn, its production is dropped", d.joueur, d.ville));
                }
            }
        }
        // Rien de jouable : toutes les villes étaient perdues, elles viennent d'être retirées.
        let Some((c, raison)) = regle::suivant(&candidats).and_then(|(i, r)| Some((*candidats.get(i)?, r))) else { continue };
        if let Raison::Gagnant(w) = raison {
            journal(|| {
                let sur: Vec<String> = candidats
                    .iter()
                    .filter_map(|c| match c.tete {
                        Tete::Merveille { index, excedent } if index == w => {
                            Some(format!("player {} city {} {:+.1}", c.joueur, c.ville, regle::lisible(excedent)))
                        }
                        _ => None,
                    })
                    .collect();
                format!("wonder {w}: production over cost [{}], goes to player {}", sur.join(", "), c.joueur)
            });
        }
        #[cfg(feature = "diag")]
        let annonce = match raison {
            Raison::Gagnant(w) => super::priorites_diag::merveille(w, &candidats, (c.joueur, c.ville)).map(|dire| (w, dire)),
            _ => None,
        };
        // La ville est cherchée de nouveau : rien n'a été rejoué depuis, mais aucun pointeur n'est gardé.
        if let (Some(d), Some(ville)) = (retirer((c.joueur, c.ville)), ville_de(c.joueur, c.ville)) {
            rejouer(&d, ville);
        }
        // Achevée : elle n'est plus en tête de la file du gagnant.
        #[cfg(feature = "diag")]
        if let Some((w, dire)) = annonce {
            dire(ville_de(c.joueur, c.ville).is_some_and(|v| batiment_en_tete(v + V_FILE) != w));
        }
    }
    PHASE_REPORT.store(VIDANGE, Ordering::Relaxed);
    let reste = std::mem::take(&mut etat().differes);
    for d in &reste {
        if let Some(ville) = ville_de(d.joueur, d.ville) {
            rejouer(d, ville);
        }
    }
    PHASE_REPORT.store(NORMAL, Ordering::Relaxed);
    #[cfg(feature = "diag")]
    super::priorites_diag::fin_departage();
    let touches = std::mem::take(&mut etat().touches);
    rafraichir(touches);
}

// ------------------------------------------------------------------ personnages illustres

unsafe extern "C-unwind" fn hook_points(personnages: usize, joueur: usize, classe: i32) {
    if joueur != 0 && REPORT.load(Ordering::Relaxed) != 0 && humain(joueur) {
        #[cfg(feature = "diag")]
        noter_points(personnages, joueur, classe);
        return; // `designer_tous` relira les points de tous.
    }
    let original: PointsFn = std::mem::transmute(TRAMP_POINTS.load(Ordering::Acquire));
    original(personnages, joueur, classe)
}

/// Diagnostic : refait la désignation du jeu (`18020d530`) au moment d'un gain de points, sans rien écrire.
#[cfg(feature = "diag")]
unsafe fn noter_points(gp: usize, joueur: usize, classe: i32) {
    let peut_prendre: unsafe extern "C-unwind" fn(usize, i32, i32) -> u32 = std::mem::transmute(gc(&JEU.peut_prendre));
    let (debut, fin): (usize, usize) = (rd(gp + G_ENTREES), rd(gp + G_ENTREES + 8));
    // Une entrée par classe, rangée à son index.
    let entree = debut + classe.max(0) as usize * E_TAILLE;
    if debut == 0 || classe < 0 || entree + E_TAILLE > fin || rd::<i32>(entree) == -1 {
        return;
    }
    let individu: i32 = rd(entree);
    let mut eligibles = Vec::new();
    // `180209220` est intégrée à ses appelantes : entrée valide, sans réclamant, et `CanClaim`.
    if rd::<i32>(entree + E_CLASSE) != -1 && rd::<i32>(entree + E_ERE) != -1 && rd::<i32>(entree + E_RECLAMANT) == -1 {
        for j in joueurs() {
            let points: usize = rd(j + J_POINTS);
            if points != 0 && peut_prendre(gp, id(j), individu) & 0xff != 0 {
                let mut t = i32::MIN;
                appel_resultat_cache(gc(&JEU.total_points), (&mut t as *mut i32).cast(), points, classe as u32 as usize, 0, 0);
                eligibles.push((id(j), t));
            }
        }
    }
    let departage = PHASE_REPORT.load(Ordering::Relaxed) != NORMAL;
    super::priorites_diag::points(individu, id(joueur), super::priorites_diag::meilleur_du_jeu(&eligibles), departage);
}

unsafe fn reattribution() -> bool {
    let mode: unsafe extern "C-unwind" fn() -> u32 = std::mem::transmute(gc(&JEU.mode_de_tour));
    let mut simultanes = Vec::new();
    for j in joueurs() {
        if vivant(j) && humain(j) {
            simultanes.push(rd::<u8>(j + J_SIMULTANE) != 0);
        }
    }
    regle::reattribution(rd(donnee(JEU.phase)), mode(), &simultanes)
}

/// Propose chaque personnage à l'humain qui a le plus de points, tous les gains du tour étant faits.
unsafe fn designer_tous() {
    let instance: unsafe extern "C-unwind" fn() -> usize = std::mem::transmute(gc(&JEU.personnages));
    let en_ecriture: unsafe extern "C-unwind" fn(usize, i32) -> usize = std::mem::transmute(gc(&JEU.entree_en_ecriture));
    let peut_prendre: unsafe extern "C-unwind" fn(usize, i32, i32) -> u32 = std::mem::transmute(gc(&JEU.peut_prendre));
    let reserver: unsafe extern "C-unwind" fn(usize, i32, i32) = std::mem::transmute(gc(&JEU.reserver));
    let gp = instance();
    if gp == 0 {
        return;
    }
    // Adresse de l'entrée `i`, relue à chaque usage : le jeu peut déplacer le tableau.
    let entree = |i: usize| {
        let (debut, fin): (usize, usize) = (rd(gp + G_ENTREES), rd(gp + G_ENTREES + 8));
        let e = debut + i * E_TAILLE;
        (debut != 0 && e + E_TAILLE <= fin).then_some(e)
    };
    // Écriture simple du réclamant, comme le refus d'un personnage : la variable est d'abord notée
    // comme modifiée. L'appel ne sert qu'à cela : comme sous Windows, l'entrée est reprise par son rang.
    let ecrire = |i: usize, individu: i32, joueur: i32| {
        en_ecriture(gp, individu);
        if let Some(e) = entree(i) {
            *((e + E_RECLAMANT) as *mut i32) = joueur;
        }
    };
    // `180209220`, intégrée à ses appelantes : première entrée de l'individu, valide et sans réclamant.
    let eligible = |joueur: i32, individu: i32| {
        let mut rang = 0;
        while let Some(e) = entree(rang) {
            if rd::<i32>(e) == individu {
                return individu != -1
                    && rd::<i32>(e + E_CLASSE) != -1
                    && rd::<i32>(e + E_ERE) != -1
                    && peut_prendre(gp, joueur, individu) & 0xff != 0
                    && rd::<i32>(e + E_RECLAMANT) == -1;
            }
            rang += 1;
        }
        false
    };
    let reattribution = reattribution();
    let mut touches = 0;
    let mut i = 0;
    while let Some(e) = entree(i) {
        let rang = i;
        i += 1;
        let (individu, classe, ere): (i32, i32, i32) = (rd(e), rd(e + E_CLASSE), rd(e + E_ERE));
        let ancien: i32 = rd(e + E_RECLAMANT);
        if individu == -1 || classe == -1 || ere == -1 {
            continue;
        }
        let ancien_humain = ancien != -1 && joueur_par_id(ancien).is_some_and(|j| humain(j));
        if !regle::examiner(ancien, ancien_humain, reattribution) {
            continue;
        }
        if ancien != -1 {
            // Tant qu'il a un réclamant, le jeu refuse les autres.
            ecrire(rang, individu, -1);
        }
        let mut eligibles = Vec::new();
        for j in joueurs() {
            if vivant(j) && humain(j) && eligible(id(j), individu) {
                let points: usize = rd(j + J_POINTS);
                if points != 0 {
                    let mut t = i32::MIN;
                    appel_resultat_cache(gc(&JEU.total_points), (&mut t as *mut i32).cast(), points, classe as u32 as usize, 0, 0);
                    eligibles.push((id(j), t));
                }
            }
        }
        match regle::issue(ancien, regle::reclamant(&eligibles)) {
            Issue::Inchange => {
                if ancien != -1 {
                    ecrire(rang, individu, ancien);
                    #[cfg(feature = "diag")]
                    super::priorites_diag::personnage(individu, ancien, &eligibles, ancien, true);
                }
            }
            Issue::Designer(j) => {
                reserver(gp, j, individu);
                let pris = entree(rang).is_some_and(|e| rd::<i32>(e) == individu && rd::<i32>(e + E_RECLAMANT) == j);
                #[cfg(feature = "diag")]
                super::priorites_diag::personnage(individu, ancien, &eligibles, j, pris);
                if !pris {
                    // Refusé par le jeu : la réservation d'avant est remise.
                    if ancien != -1 && entree(rang).is_some_and(|e| rd::<i32>(e) == individu && rd::<i32>(e + E_RECLAMANT) == -1) {
                        ecrire(rang, individu, ancien);
                    }
                    journal(|| format!("great person {individu}: the game refused player {j}"));
                    continue;
                }
                touches |= bit(j) | bit(ancien);
                if ancien != -1 || eligibles.len() > 1 {
                    journal(|| {
                        let sur: Vec<String> = eligibles.iter().map(|e| format!("player {} {:.1}", e.0, regle::lisible(e.1))).collect();
                        let avant = if ancien == -1 { String::new() } else { format!(" instead of player {ancien}") };
                        format!("great person {individu} (class {classe}): points [{}], offered to player {j}{avant}", sur.join(", "))
                    });
                }
            }
        }
    }
    #[cfg(feature = "diag")]
    super::priorites_diag::fin_designation();
    rafraichir(touches);
}

// ------------------------------------------------------------------ victoire culturelle

/// Les règles s'appliquent-elles ? POL et l'option de partie : ils ne changent rien au milieu d'un tour.
fn applique() -> bool {
    POSE.load(Ordering::Relaxed) && pol::actifs() && pol::priorites_tour()
}

unsafe fn majeur(joueur: usize) -> bool {
    let f: unsafe extern "C-unwind" fn(usize) -> u32 = std::mem::transmute(gc(&JEU.est_majeur));
    f(joueur) & 0xff != 0
}

/// Joueur désigné par une exigence ; 0 s'il n'existe plus. Mêmes appels que le test du jeu.
unsafe fn joueur_vise(reference: usize) -> usize {
    if reference == 0 {
        return 0;
    }
    let cle = CLE_OBJET;
    let objet: unsafe extern "C-unwind" fn(usize, *const [u8; 16], u32) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(reference) + 0x18));
    let o = objet(reference, &cle, 1);
    if o == 0 {
        return 0;
    }
    let joueur: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(o) + 8));
    joueur(o)
}

/// Accès de priorites_culture.rs au jeu.
struct Acces;

impl culture::Jeu for Acces {
    unsafe fn majeurs(&self) -> Vec<usize> {
        let f: unsafe extern "C-unwind" fn() -> usize = std::mem::transmute(gc(&JEU.gestionnaire));
        let g = f();
        if g == 0 {
            return Vec::new();
        }
        let (debut, fin): (usize, usize) = (rd(g + GJ_MAJEURS_VIVANTS), rd(g + GJ_MAJEURS_VIVANTS + 8));
        if debut == 0 {
            return Vec::new();
        }
        (debut..fin).step_by(8).map(|p| rd::<usize>(p)).filter(|&j| j != 0 && vivant(j) && (0..JOUEURS).contains(&id(j))).collect()
    }

    unsafe fn id(&self, joueur: usize) -> i32 {
        id(joueur)
    }

    unsafe fn drapeaux(&self, joueur: usize) -> Drapeaux {
        let lu = |table: usize| rd::<u8>(donnee(table) + id(joueur) as usize) != 0;
        Drapeaux { premier: lu(JEU.premier_tour), actif: actif(joueur), a_faire: lu(JEU.tour_a_faire), a_activer: lu(JEU.a_activer) }
    }

    unsafe fn tour_fini(&self) -> bool {
        rd::<u8>(donnee(JEU.tour_fini)) != 0
    }

    unsafe fn a_rencontre(&self, joueur: usize, autre: i32) -> bool {
        let f: unsafe extern "C-unwind" fn(usize, u32) -> u32 = std::mem::transmute(gc(&JEU.a_rencontre));
        f(rd(joueur + J_DIPLOMATIE), autre as u32) & 0xff != 0
    }

    unsafe fn recalculer(&self, joueur: usize, cible: i32) {
        let f: unsafe extern "C-unwind" fn(usize, u32) = std::mem::transmute(gc(&JEU.paire));
        f(rd(joueur + J_CULTURE), cible as u32)
    }

    unsafe fn culture(&self, joueur: usize) -> i32 {
        rd(rd::<usize>(joueur + J_CULTURE) + C_ACCUMULEE)
    }

    unsafe fn diviseur(&self) -> i32 {
        rd(rd::<usize>(donnee(JEU.parametres)) + P_CULTURE_PAR_TOURISTE)
    }

    unsafe fn pris(&self, joueur: usize) -> i32 {
        let prise: unsafe extern "C-unwind" fn(usize, usize) -> i32 = std::mem::transmute(gc(&JEU.prise));
        let mut somme = 0i32;
        for a in self.majeurs() {
            if a != joueur && self.a_rencontre(joueur, id(a)) {
                somme = somme.wrapping_add(prise(rd(a + J_CULTURE), joueur));
            }
        }
        somme
    }

    unsafe fn domestiques(&self, joueur: usize) -> i32 {
        rd(rd::<usize>(joueur + J_CULTURE) + C_DOMESTIQUES)
    }

    unsafe fn ecrire_domestiques(&self, joueur: usize, valeur: i32) {
        let f: unsafe extern "C-unwind" fn(usize, *const i32) -> usize = std::mem::transmute(gc(&JEU.ecrire_i32));
        f(rd::<usize>(joueur + J_CULTURE) + C_DOMESTIQUES_VAR, &valeur);
    }

    unsafe fn visiteurs(&self, joueur: usize) -> i32 {
        let f: unsafe extern "C-unwind" fn(usize) -> i32 = std::mem::transmute(gc(&JEU.visiteurs));
        f(rd(joueur + J_CULTURE))
    }

    unsafe fn exigences(&self) -> Vec<usize> {
        let mut v = Vec::new();
        let partie: usize = rd(donnee(JEU.partie));
        let signaux: usize = if partie == 0 { 0 } else { rd(partie + PARTIE_SIGNAUX) };
        let sentinelle: usize = if signaux == 0 { 0 } else { rd(signaux + S_DEBUT_DE_TOUR) };
        if sentinelle == 0 {
            return v;
        }
        let (foncteur, exigence) = (donnee(JEU.vt_foncteur), donnee(JEU.vt_exigence));
        let mut noeud: usize = rd(sentinelle);
        for _ in 0..ABONNES_MAX {
            if noeud == sentinelle || noeud == 0 {
                break;
            }
            let f: usize = rd(noeud + JEU.noeud_foncteur);
            if f != 0 && rd::<usize>(f) == foncteur {
                let e: usize = rd(f + FO_EXIGENCE);
                if e != 0 && rd::<usize>(e) == exigence {
                    v.push(e);
                }
            }
            noeud = rd(noeud);
        }
        v
    }

    unsafe fn couple(&self, exigence: usize) -> Option<(usize, usize)> {
        let (a, d) = (joueur_vise(rd(exigence + X_ATTAQUANT)), joueur_vise(rd(exigence + X_DEFENSEUR)));
        (a != 0 && d != 0 && a != d && majeur(d)).then_some((a, d))
    }

    unsafe fn reevaluer(&self, exigence: usize, _joueur: usize) {
        let f: unsafe extern "C-unwind" fn(usize, u32) = std::mem::transmute(gc(&JEU.reevaluer));
        f(exigence, 1)
    }
}

unsafe extern "C-unwind" fn hook_exigence(exigence: usize) -> u32 {
    if applique() && SUIVI.suspendu(&Acces) {
        return 1;
    }
    let original: ExigenceFn = std::mem::transmute(TRAMP_EXIGENCE.load(Ordering::Acquire));
    original(exigence)
}

fn bilan(b: Option<culture::Bilan>) {
    let Some(b) = b else { return };
    // Chaque tour a son test : seuls ceux où quelqu'un remplit la condition sont journalisés.
    if b.victoire || b.gagnant().is_some() {
        if let Some(ligne) = culture::resume(&b) {
            journal(|| ligne);
        }
    }
    #[cfg(feature = "diag")]
    super::priorites_diag::culture(&b);
}

// ------------------------------------------------------------------ tour d'un joueur et passe

unsafe extern "C-unwind" fn hook_tour(tour: usize, premier: u32) {
    let original: TourFn = std::mem::transmute(TRAMP_TOUR.load(Ordering::Acquire));
    let joueur: usize = if premier & 0xff == 0 || tour == 0 { 0 } else { rd(tour) };
    // Lu une fois par tour. Sinon `REPORT` reste à 0, et les autres détours passent la main à l'originale.
    if joueur == 0 || !applique() {
        return original(tour, premier);
    }
    if !majeur(joueur) {
        return tour_du_joueur(original, tour, premier, joueur);
    }
    #[cfg(feature = "diag")]
    super::priorites_diag::culture_avant_tour(culture::vainqueur_du_jeu(&Acces));
    SUIVI.entrer();
    tour_du_joueur(original, tour, premier, joueur);
    // Après les merveilles et les personnages : ils peuvent changer la culture ou le tourisme.
    bilan(SUIVI.sortir(&Acces));
}

/// Merveilles et personnages : le tour d'un humain est entouré par `REPORT`.
unsafe fn tour_du_joueur(original: TourFn, tour: usize, premier: u32, joueur: usize) {
    if !humain(joueur) {
        return original(tour, premier);
    }
    #[cfg(feature = "diag")]
    super::priorites_diag::debut_tour(id(joueur));
    REPORT.fetch_add(1, Ordering::Relaxed);
    original(tour, premier);
    // Les merveilles d'abord, points encore reportés : l'une d'elles peut en donner.
    let fini = REPORT.load(Ordering::Relaxed) == 1 && attendus().is_empty();
    if fini && !etat().differes.is_empty() {
        departager();
    }
    REPORT.fetch_sub(1, Ordering::Relaxed);
    if fini {
        designer_tous();
    }
}

/// Entrée de la passe la plus externe de `Game::Processor::Update` (`coalesce::hook_passe`).
pub fn avant_passe() {
    SANS_DIFFERER.store(REPORT.load(Ordering::Relaxed) != 0, Ordering::Relaxed);
}

/// Sortie de la passe la plus externe, encore dedans : aucun appel différé ne doit lui survivre.
pub unsafe fn apres_passe() {
    let restes = etat().differes.len();
    if restes != 0 {
        journal(|| format!("{restes} productions still held at the end of the pass, settled now"));
        departager();
    }
    if applique() {
        bilan(SUIVI.fin_passe(&Acces));
    }
}

// ------------------------------------------------------------------ pose

unsafe fn conforme(base: usize, f: &Fonction) -> Result<(), String> {
    if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
        return Err(format!("version inattendue (fonction en {:#x}), aucun détour", f.adresse));
    }
    Ok(())
}

/// Appelé après `coalesce::installer`, dont la passe sert ici. Une erreur prive cette machine de
/// `ST_POL` (macos.rs) : sans ces détours, elle jouerait autrement que les autres, l'option cochée.
pub unsafe fn installer(base: usize) -> Result<String, String> {
    if !coalesce::passe_posee() {
        return Err("passe de Game::Processor::Update non détournée, aucun détour".into());
    }
    let sites = JEU.detours();
    for f in sites.iter().map(|d| &d.f).chain(JEU.autres()) {
        conforme(base, f)?;
    }
    if rd::<usize>(base + JEU.vt_exigence + VT_EXIGENCE_TEST) != base + JEU.exigence.f.adresse {
        return Err("l'exigence de la victoire culturelle n'utilise pas la fonction attendue, aucun détour".into());
    }
    // Sans cette table, aucune exigence ne serait trouvée : plus de victoire culturelle, sans un mot.
    if rd::<usize>(base + JEU.vt_foncteur + VT_FONCTEUR_APPEL) != base + JEU.contexte[5].adresse {
        return Err("l'abonnement de la victoire culturelle n'utilise pas la fonction attendue, aucun détour".into());
    }
    BASE.store(base, Ordering::Relaxed);
    let poses: [(&'static AtomicUsize, usize); 5] = [
        (&TRAMP_TOUR, hook_tour as *const () as usize),
        (&TRAMP_PRODUCTION, hook_production as *const () as usize),
        (&TRAMP_PROGRES, hook_progres as *const () as usize),
        (&TRAMP_POINTS, hook_points as *const () as usize),
        (&TRAMP_EXIGENCE, hook_exigence as *const () as usize),
    ];
    let avant = sites.map(|d| std::slice::from_raw_parts((base + d.f.adresse) as *const u8, d.prologue).to_vec());
    let mut methode = "";
    for (i, (site, (tramp, hook))) in sites.iter().zip(poses).enumerate() {
        // Le trampoline est publié avant que le saut ne soit écrit.
        match patch::hook_with_trampoline_publie(base + site.f.adresse, site.prologue, hook, tramp) {
            Ok(m) => methode = m,
            Err(e) => return Err(format!("échec du détour en {:#x} ({e}), {}", site.f.adresse, remettre(base, &sites[..=i], &avant))),
        }
    }
    POSE.store(true, Ordering::Release);
    Ok(format!("merveille disputée au plus gros excédent, personnage illustre au plus de points, victoire culturelle testée après le tour de tous ({methode})"))
}

/// Pose interrompue : remet les octets du jeu, y compris au site en échec, dont l'écriture a pu avoir
/// lieu. Les trampolines restent valides : un détour qu'on ne peut pas retirer passe à l'originale.
unsafe fn remettre(base: usize, sites: &[&Detour], avant: &[Vec<u8>]) -> String {
    let mut restes = Vec::new();
    for (site, octets) in sites.iter().zip(avant).rev() {
        let at = base + site.f.adresse;
        if std::slice::from_raw_parts(at as *const u8, octets.len()) == &octets[..] {
            continue;
        }
        if let Err(e) = patch::write_code(at, octets) {
            restes.push(format!("{:#x} : {e}", site.f.adresse));
        }
    }
    if restes.is_empty() { "détours retirés".into() } else { format!("détours sans effet, non retirés ({})", restes.join(", ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gamecore() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home)
            .join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        std::fs::read(p).ok()
    }

    fn empreintes(t: &[u8], j: &Jeu) {
        for f in j.detours().iter().map(|d| &d.f).chain(j.autres()).chain([&j.prise]) {
            let e = fnv(&t[f.adresse..f.adresse + f.taille]);
            assert_eq!(e, f.empreinte, "{:#x} : empreinte {e:#x}", f.adresse);
        }
        for d in j.detours() {
            assert!(d.prologue < d.f.taille);
        }
        // Tables virtuelles : pointeurs bruts dans le fichier (rebase de dyld), décalage = adresse.
        for (table, case, f) in [(j.vt_exigence, VT_EXIGENCE_TEST, &j.exigence.f), (j.vt_foncteur, VT_FONCTEUR_APPEL, &j.contexte[5])] {
            let a = table + case;
            assert_eq!(usize::from_le_bytes(t[a..a + 8].try_into().unwrap()), f.adresse, "table {table:#x}");
        }
    }

    #[test]
    fn sites_du_jeu_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        empreintes(t, &ARM);
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        for d in ARM.detours() {
            assert!(d.prologue >= 16, "{:#x} : place pour le saut", d.f.adresse);
            // Prologue sans adresse relative (adr/adrp, b/bl, cbz/tbz, b.cond, ldr littéral).
            for k in 0..d.prologue / 4 {
                let m = mot(d.f.adresse + 4 * k);
                let relatif = m & 0x1f00_0000 == 0x1000_0000
                    || m & 0x7c00_0000 == 0x1400_0000
                    || m & 0x7c00_0000 == 0x3400_0000
                    || m & 0xfe00_0000 == 0x5400_0000
                    || m & 0x3b00_0000 == 0x1800_0000;
                assert!(!relatif, "{:#x} : instruction relative en +{}", d.f.adresse, 4 * k);
            }
        }
        // Appel de TurnManager, puis des trois fonctions à résultat caché (`add x8, sp` ou `sub x8`).
        for (site, cible) in [(0x9f6610, &ARM.tour.f), (0x2a9d0c, &ARM.rendement), (0x2ac098, &ARM.plan)] {
            assert_eq!(patch::cible_branche(site, mot(site)), Some(cible.adresse), "appel en {site:#x}");
        }
        for (a, m, quoi) in [
            (0x9f65e0, 0xb980_e268, "ldrsw x8, [x19, #0xe0] : joueur"),
            (0x9f6608, 0xf943_ca60, "ldr x0, [x19, #0x790] : TurnManager"),
            (0x2a9d00, 0x9102_03e8, "add x8, sp, #0x80 : résultat caché"),
            (0x2ac0a8, 0xf940_2508, "ldr x8, [x8, #0x48] : méthode case"),
            (0x2ac0b4, 0x39c0_dc08, "ldrsb w8, [x0, #0x37] : rivières"),
            (0xad2b58, 0xf943_6d08, "ldr x8, [x8, #0x6d8] : villes"),
            (0xad2b5c, 0xf940_6d16, "ldr x22, [x8, #0xd8] : premier nœud"),
            (0x993aa4, 0xa94a_a809, "ldp x9, x10, [x0, #0xa8] : points"),
            (0x993abc, 0xb900_011f, "str wzr, [x8] : résultat caché"),
        ] {
            assert_eq!(mot(a), m, "{a:#x} : {quoi}");
        }
    }

    #[test]
    fn sites_du_jeu_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::spectateurs::tranche_x86_64(&b).expect("tranche x86_64");
        empreintes(t, &X86);
        // push rbp ; mov rbp, rsp ; push r15, r14, r13, r12, rbx, puis sub rsp (imm8 ou imm32).
        let debut = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48];
        // L'exigence n'enregistre que r15, r14, r12, rbx.
        for d in X86.detours().into_iter().filter(|d| d.f.adresse != X86.exigence.f.adresse) {
            let o = &t[d.f.adresse..d.f.adresse + d.prologue];
            assert!(d.prologue >= 14, "{:#x} : place pour le saut", d.f.adresse);
            assert_eq!(o[..14], debut, "{:#x}", d.f.adresse);
            assert_eq!(o[14..16], if d.prologue == 17 { [0x83, 0xec] } else { [0x81, 0xec] }, "{:#x}", d.f.adresse);
        }
        let e = X86.exigence.f.adresse;
        assert_eq!(t[e..e + 15], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x20]);
        for (site, cible) in [(0x9ef845, &X86.tour.f), (0x28f228, &X86.rendement), (0x2919e8, &X86.plan)] {
            assert_eq!(patch::cible_rel32_x86(site, &t[site..site + 5]), Some(cible.adresse), "appel en {site:#x}");
        }
        for (a, o, quoi) in [
            (0x9ef83b, &[0x48, 0x8b, 0xbb, 0x90, 0x07, 0, 0][..], "mov rdi, [rbx+0x790] : TurnManager"),
            (0x28f21b, &[0x48, 0x8d, 0xbd, 0xf8, 0xfe, 0xff, 0xff], "lea rdi, [rbp-0x108] : résultat caché"),
            (0x2919fe, &[0xff, 0x51, 0x48], "call [rcx+0x48] : méthode case"),
            (0xadaf86, &[0x48, 0x8b, 0x80, 0xd8, 0x06, 0, 0, 0x4c, 0x8b, 0xa8, 0xd8, 0, 0, 0], "villes, premier nœud"),
        ] {
            assert_eq!(&t[a..a + o.len()], o, "{a:#x} : {quoi}");
        }
    }

    /// Fonctions du jeu appelées par adresse : débuts de fonction des deux tranches, au même nombre
    /// d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        let paires: Vec<_> = ARM.autres()[..APPELEES].iter().zip(&X86.autres()[..APPELEES]).map(|(a, x)| ("priorités", a.adresse, x.adresse)).collect();
        super::super::cibles::verifier("GameCore_XP2.dll", &paires);
    }

    #[repr(C)]
    struct Quarante([usize; 5]);

    extern "C-unwind" fn quatre_arguments(a: usize, b: usize, c: usize, d: usize) -> Quarante {
        Quarante([a, b, c, d, 0x55])
    }

    /// Une fonction qui rend 40 octets reçoit son résultat par le même registre que le jeu.
    #[test]
    fn appel_a_resultat_cache() {
        let mut r = [0usize; 5];
        unsafe { appel_resultat_cache(quatre_arguments as *const () as usize, r.as_mut_ptr().cast(), 1, 2, 3, 4) };
        assert_eq!(r, [1, 2, 3, 4, 0x55]);
    }
}
