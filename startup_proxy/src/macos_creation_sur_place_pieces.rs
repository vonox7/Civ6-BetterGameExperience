//! Les pièces de GameCore dont se sert `macos_creation_sur_place.rs` : le pendant de
//! `creation_sur_place_pieces.rs`. GameCore du Mac (Civ6 Aspyr 1.4.6, Gathering Storm) est figé : chaque
//! fonction a son adresse dans chaque architecture, vérifiée par sa taille et son empreinte la première
//! fois que GameCore sert ([`outils`]), avant que rien n'y soit lu ni appelé. L'adresse de l'image vient des
//! fonctions que GameCore inscrit dans la fabrique d'archives de l'exe : toutes doivent tomber à leur place.
//!
//! | Pièce (Windows 1.0.12.72) | arm64 | x86_64 |
//! |---|---|---|
//! | inscription des types dans la fabrique, désinscription | `0x3bdf04`, `0x3bcf18` | `0x3b0a50`, `0x3af990` |
//! | `Unit` : création, retrait (`18064fa80`) | `0x6c1a2c`, `0x6c1a9c` | `0x6c9150`, `0x6c91c0` |
//! | `Formation` | `0x6c1b14`, `0x6c1b68` | `0x6c9220`, `0x6c9280` |
//! | `City::Instance` (`180141240`) | `0x3233bc`, `0x32342c` | `0x30ebd0`, `0x30ec40` |
//! | `AI::CityBuild` (`1803d8e60`) | `0x3365c4`, `0x336878` | `0x321d40`, `0x322000` |
//! | `District::Instance` (`1801412c0`) | `0x3235dc`, `0x323630` | `0x30ee10`, `0x30ee70` |
//! | `Trade::Edge` (`18038df60`) | `0xb5f300`, `0xb5f36c` | `0xb6e590`, `0xb6e5f0` |
//! | `Control::Contract` (`1803fe9f0`) | `0x3d6af0`, `0x3d6c18` | `0x3caec0`, `0x3cb000` |
//! | `AI::Operation` (`1804ce250`) | `0x85a3f4`, `0x85a6a8` | `0x839e10`, `0x83a0d0` |
//! | `BehaviorTree` (`1805637c0`) | `0x81ef1c`, `0x81f1dc` | `0x7fab00`, `0x7fadd0` |
//! | `DynamicModifier` (`18094bc70`) | `0xc6a52c`, `0xc6ac9c` | `0xc840a0`, `0xc84930` |
//! | joueur ; la partie (globale) | `0x3bbecc` ; `0x1390218` | `0x3ae820` ; `0x13dc0b0` |
//! | type d'une unité (`180067b80`), base des types | `0xb91254`, `0x1e4614` | `0xba2430`, `0x1ba570` |
//! | conteneur à places, retrait (`180265d80`) | `0xa654b8` | `0xa67590` |
//! | ville : types de rendements, dimensionnement | `0x1e4828`, `0x2f5d18` | `0x1ba7d0`, `0x2ddb20` |
//! | `AI::CityBuild` : mise en place, chargement, contrats (`1803e64e0`, `1803e7180`, `1803e7580`) | `0x33f134`, `0x341590`, `0x341e0c` | `0x32b280`, `0x32db40`, `0x32e3a0` |
//! | arbre : abonnement, liens, contrats (`180540460`, `180540410`) | `0x30068`, `0x3278c`, `0x301b4` | `0x325b0`, `0x34f40`, `0x326e0` |
//! | entrée de contrôle à une place (`180400200`) | `0x3e3b90` | `0x3d8160` |
//! | contrat neuf, ajouté, poignée reliée (`1803fd8b0`) | `0x3d6848`, `0x3dc9a4`, `0x3d0f24` | `0x3cac00`, `0x3d0e40`, `0x3c4c60` |
//! | formation : unité ôtée (`1801a4450`), unités reliées (`1801a43a0`) | `0x54fee0`, `0x552658` | `0x547650`, `0x54a120` |
//! | contrats des IA d'un joueur au chargement (`1802f9520`) | `0x9c1de4` | `0x9b8f00` |
//! | événements d'un quartier, d'un lieu (deux valeurs, une valeur), d'une unité | `0xab20dc`, `0xab2804`, `0xab2704`, `0xab1948` | `0xab8c50`, `0xab9370`, `0xab9270`, `0xab8510` |
//! | domains of a plot (`180047b80` in the Windows GameCore shipped with the Mac game) | `0x82450c` | `0x8004b0` |
//!
//! Les deux architectures font les mêmes appels dans le même ordre et lisent les mêmes champs, aux mêmes
//! décalages (`creation_sur_place_decalages.rs`).
//!
//! **En ligne sur le Mac**, refait ici ([`donnees_type`], [`dimensionner`], [`valeur`]) :
//! - les données d'un type d'unité (`180067b80` appelle une fonction, `0xb90f40` et `0xba2100` la
//!   contiennent) : un vecteur, et au-delà une liste triée par empreinte (`+0x24` des données) ;
//! - la table d'une ville (`180135370`), au milieu de la lecture d'une partie (`0x2fd1f8` environ en
//!   arm64) : autant d'entrées de 8 octets que de types de rendements, `{0, 0}` ;
//! - la valeur modifiable d'une variable : la fonction de Windows la marque aussi modifiée. Le compteur des
//!   contrats, seul à s'en servir, retrouve sa valeur aussitôt : rien n'est marqué ici.

use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Adresses dans GameCore (base 0).
struct Jeu {
    /// La partie, le numéro de l'instance de partie en cours.
    partie: usize,
    instance: usize,
    /// Ce que le proxy de GameCore réécrit dans ces fonctions quand il est posé, avant qu'elles soient
    /// vérifiées ici : adresse de la fonction, octets hors de son empreinte, qui vaut donc avec ou sans lui.
    /// `places_libres` dans `unite_liberer`, les constantes de `hachage_mac` dans une fonction lue.
    reecrits: [(usize, std::ops::Range<usize>); 2],
    /// Création et retrait de chaque type.
    fabrique: [(Genre, Fonction, Fonction); 10],
    joueur: Fonction,
    unite_place: Fonction,
    unite_typer: Fonction,
    unite_base: Fonction,
    unite_inscrire: Fonction,
    unite_afficher: Fonction,
    unite_evenement: Fonction,
    unite_liberer: Fonction,
    ville_place: Fonction,
    ville_inscrire: Fonction,
    ville_afficher: Fonction,
    types_rendements: Fonction,
    table_dimensionner: Fonction,
    ville_retirer: Fonction,
    ia_ville_place: Fonction,
    ia_ville_preparer: Fonction,
    ia_ville_charger: Fonction,
    ia_ville_inscrire: Fonction,
    ia_ville_contrats: Fonction,
    arbre_place: Fonction,
    arbre_liens: Fonction,
    arbre_abonner: Fonction,
    arbre_entree: Fonction,
    arbre_contrats: Fonction,
    operation_place: Fonction,
    formation_quitter: Fonction,
    formation_lier: Fonction,
    contrat_neuf: Fonction,
    contrat_ajouter: Fonction,
    contrat_relier: Fonction,
    quartier_place: Fonction,
    quartier_afficher: Fonction,
    carte: Fonction,
    quartier_evenement: Fonction,
    lieu_domaines: Fonction,
    batiment_ajout: Fonction,
    batiment_lieu: Fonction,
    vue: Fonction,
    modificateur_systeme: Fonction,
    troncon_instances: Fonction,
    /// Celles dont viennent des décalages, sans être appelées d'ici.
    lus: [Fonction; 8],
}

/// Empreintes sans les octets réécrits : `unite_liberer`, puis la fonction lue.
const LIBERER: u64 = 0xfb55_afa1_344b_e965;
const LIBERER_X86: u64 = 0xca47_3354_5bea_26b0;
const LUE: u64 = 0xc891_8bad_e60b_bc99;
const LUE_X86: u64 = 0x04a8_e571_b995_d260;

const ARM: Jeu = Jeu {
    partie: 0x139_0218,
    instance: 0x138_e728,
    reecrits: [(0xa6_54b8, 0xe4..0xec), (0xc6_910c, 0xa4..0xb8)],
    fabrique: [
        (Genre::Unite, f(0x6c_1a2c, 0x70, 0xb022_588b_2cdc_6890), f(0x6c_1a9c, 0x78, 0xde2b_4ea9_7fd7_1af2)),
        (Genre::Formation, f(0x6c_1b14, 0x54, 0x834a_0179_553d_ed81), f(0x6c_1b68, 0x50, 0x397b_f417_d337_7df6)),
        (Genre::Ville, f(0x32_33bc, 0x70, 0x2861_2db2_3c09_8849), f(0x32_342c, 0x58, 0x19fd_5e4d_0eea_3697)),
        (Genre::IaVille, f(0x33_65c4, 0x58, 0x79bd_ec44_eaa8_1780), f(0x33_6878, 0x98, 0x1d23_c05a_97ba_e0ff)),
        (Genre::Quartier, f(0x32_35dc, 0x54, 0x6d1c_62de_dd95_17f2), f(0x32_3630, 0x58, 0xcd2b_2317_78f5_b1dd)),
        (Genre::Route, f(0xb5_f300, 0x6c, 0x7fec_6237_d007_068f), f(0xb5_f36c, 0x64, 0x813f_8e2d_b0ba_85ca)),
        (Genre::Contrat, f(0x3d_6af0, 0x128, 0x72e4_81d9_4c83_7779), f(0x3d_6c18, 0x44, 0x119d_e087_2da1_3280)),
        (Genre::Operation, f(0x85_a3f4, 0x58, 0x2f33_ba7e_ed61_f04e), f(0x85_a6a8, 0x98, 0x8af5_85e5_88ba_f623)),
        (Genre::Arbre, f(0x81_ef1c, 0x64, 0x9469_4995_9672_15f5), f(0x81_f1dc, 0x9c, 0xbf74_365d_b97e_c95a)),
        (Genre::Modificateur, f(0xc6_a52c, 0x550, 0xc06a_bdfc_12a2_f705), f(0xc6_ac9c, 0x140, 0xcbd3_d7d2_ce6f_a627)),
    ],
    joueur: f(0x3b_becc, 0x10, 0x6373_d64a_77af_83e4),
    unite_place: f(0xa6_57e0, 0x8, 0xed7e_fa3d_9c06_fd7e),
    unite_typer: f(0xb9_1254, 0x8, 0x6cb6_1a34_f78a_0fce),
    unite_base: f(0x1e_4614, 0x1c, 0xb767_59f3_8577_cb04),
    unite_inscrire: f(0xba_7e0c, 0x11c, 0x82a8_2186_20e1_b6b0),
    unite_afficher: f(0xba_a74c, 0x1a8, 0xefdb_983e_c979_e20a),
    unite_evenement: f(0xab_1948, 0xbc, 0x5a48_0caf_0748_c023),
    unite_liberer: f(0xa6_54b8, 0x128, LIBERER),
    ville_place: f(0x8b_5c3c, 0x8, 0x29a2_e866_764e_b139),
    ville_inscrire: f(0x2f_c7bc, 0x54, 0xfd83_edc8_72d1_8e80),
    ville_afficher: f(0x2f_c054, 0x39c, 0x95e5_870a_6f70_a6aa),
    types_rendements: f(0x1e_4828, 0x1c, 0x1b08_fc36_bcc6_7246),
    table_dimensionner: f(0x2f_5d18, 0x150, 0x763c_5ed3_128d_4709),
    ville_retirer: f(0x8b_5538, 0x6bc, 0x3a70_421a_ed57_974d),
    ia_ville_place: f(0x33_661c, 0x25c, 0xd0f8_e769_6367_9423),
    ia_ville_preparer: f(0x33_f134, 0x161c, 0xff8d_73ce_4043_2812),
    ia_ville_charger: f(0x34_1590, 0x188, 0x0436_556a_25b6_92f8),
    ia_ville_inscrire: f(0x34_54cc, 0x64, 0xf1e1_1ef3_6b34_e83f),
    ia_ville_contrats: f(0x34_1e0c, 0x18c, 0x2ff2_0bfb_0e18_a41a),
    arbre_place: f(0x81_ef80, 0x25c, 0xd079_fc52_b838_4406),
    arbre_liens: f(0x3_278c, 0x1b4, 0x1a3d_fca3_0cd1_93fc),
    arbre_abonner: f(0x3_0068, 0x14c, 0xa25d_c5b6_1eb8_5562),
    arbre_entree: f(0x3e_3b90, 0x25c, 0x3c90_214c_c810_6c08),
    arbre_contrats: f(0x3_01b4, 0xf0, 0xb0f3_72ab_7bf6_2df4),
    operation_place: f(0x85_a44c, 0x25c, 0x7bd1_c1d8_cad1_ea76),
    formation_quitter: f(0x54_fee0, 0x494, 0x4dc1_382f_7a52_2fef),
    formation_lier: f(0x55_2658, 0x88, 0x1dbd_e748_eea0_a7f1),
    contrat_neuf: f(0x3d_6848, 0x2a8, 0x01d2_2d54_fc5e_f3fb),
    contrat_ajouter: f(0x3d_c9a4, 0x2c, 0xad77_b27b_bb7a_c435),
    contrat_relier: f(0x3d_0f24, 0x90, 0x4b30_2505_18d5_e546),
    quartier_place: f(0x95_cb04, 0x8, 0x29a2_e866_764e_b139),
    quartier_afficher: f(0x4e_6f18, 0xf8, 0x0bff_1f43_58a8_b20a),
    carte: f(0x3b_be38, 0x1c, 0xee0d_f415_5c57_fe05),
    quartier_evenement: f(0xab_20dc, 0x130, 0x0925_3ef1_6e53_ac95),
    lieu_domaines: f(0x82_450c, 0xb0, 0x3542_cb42_76b7_ba38),
    batiment_ajout: f(0xab_2804, 0x120, 0xbdaa_44fa_7bc8_4ffd),
    batiment_lieu: f(0xab_2704, 0x100, 0xc1ca_5da8_bfe8_b71f),
    vue: f(0x3b_bfdc, 0x74, 0xbbb4_dc58_f017_7325),
    modificateur_systeme: f(0x42_d3dc, 0x8, 0x85a7_330e_f026_50a7),
    troncon_instances: f(0x42_aea8, 0x10, 0x30db_9628_01ec_f108),
    lus: [
        f(0xb9_0f40, 0x218, 0xfd08_24f5_87d5_0227),
        f(0x33_e020, 0xb58, 0x370f_b404_fd64_7d38),
        f(0x3d_0cb4, 0xc4, 0x2d06_a8cf_b530_4bae),
        f(0xc6_910c, 0x5d0, LUE),
        f(0xb4_e8a4, 0x3e0, 0x711b_1095_ca8b_612d),
        f(0xb4_edf4, 0x8, 0x2f0a_8c27_5eb8_2ea6),
        f(0xb4_f670, 0x500, 0x49f7_e6b6_f5f1_cb52),
        f(0x9c_1de4, 0x244, 0x92bc_9801_18d5_f9c5),
    ],
};

const X86: Jeu = Jeu {
    partie: 0x13d_c0b0,
    instance: 0x13d_a5b8,
    reecrits: [(0xa6_7590, 0xce..0xd5), (0xc8_2d00, 0x85..0x9d)],
    fabrique: [
        (Genre::Unite, f(0x6c_9150, 0x70, 0xf8a4_a6e9_ebd0_626d), f(0x6c_91c0, 0x60, 0x9882_fe91_b736_f133)),
        (Genre::Formation, f(0x6c_9220, 0x60, 0xe3b3_be44_975d_f93d), f(0x6c_9280, 0x50, 0x0d8e_cc85_583a_4ac1)),
        (Genre::Ville, f(0x30_ebd0, 0x70, 0xc676_93d4_385a_6291), f(0x30_ec40, 0x50, 0x7366_2eb7_bf42_c08f)),
        (Genre::IaVille, f(0x32_1d40, 0x60, 0xff5e_cf05_8a2c_e01e), f(0x32_2000, 0x90, 0xb3b6_13d0_e4e3_f7ef)),
        (Genre::Quartier, f(0x30_ee10, 0x60, 0xfab2_686b_b634_38f5), f(0x30_ee70, 0x50, 0x2014_4b10_8759_0d69)),
        (Genre::Route, f(0xb6_e590, 0x60, 0x20be_2ca8_fced_2ca5), f(0xb6_e5f0, 0x60, 0x040f_40e9_b0b2_2047)),
        (Genre::Contrat, f(0x3c_aec0, 0x140, 0x7912_0b36_49bb_54c6), f(0x3c_b000, 0x40, 0x71db_0cb7_201b_6427)),
        (Genre::Operation, f(0x83_9e10, 0x60, 0x5e2f_8880_a187_fc7a), f(0x83_a0d0, 0x90, 0x1d45_c7ed_314a_292f)),
        (Genre::Arbre, f(0x7f_ab00, 0x70, 0xb671_97e5_9edc_050d), f(0x7f_add0, 0x90, 0x6b00_b0e6_c3a2_c66c)),
        (Genre::Modificateur, f(0xc8_40a0, 0x5f0, 0x7b81_99aa_6b61_1e16), f(0xc8_4930, 0x120, 0x3b2f_be40_68a0_2617)),
    ],
    joueur: f(0x3a_e820, 0x20, 0xb76a_3f45_82cb_8f2c),
    unite_place: f(0xa6_78c0, 0x20, 0x701c_6e0a_0042_e271),
    unite_typer: f(0xba_2430, 0x10, 0x8033_3ef5_61fb_9d40),
    unite_base: f(0x1b_a570, 0x20, 0xbe9d_72e7_a41e_a6fb),
    unite_inscrire: f(0xbb_aa50, 0x130, 0xa262_3f96_f2be_42df),
    unite_afficher: f(0xbb_d380, 0x180, 0x7487_7b01_b7ce_4ad5),
    unite_evenement: f(0xab_8510, 0xb0, 0xc24c_5820_7d84_df58),
    unite_liberer: f(0xa6_7590, 0x100, LIBERER_X86),
    ville_place: f(0x89_98e0, 0x20, 0x0131_2c7d_eb9e_caa5),
    ville_inscrire: f(0x2e_4cd0, 0x70, 0x3e53_5d3a_2fdd_a175),
    ville_afficher: f(0x2e_44d0, 0x3e0, 0x2bcd_5b64_1386_e3d3),
    types_rendements: f(0x1b_a7d0, 0x20, 0xc83e_0bcd_cb57_e886),
    table_dimensionner: f(0x2d_db20, 0x110, 0xc2b7_d4ec_9110_c550),
    ville_retirer: f(0x89_9080, 0x820, 0xe0f8_84cc_8898_0f17),
    ia_ville_place: f(0x32_1da0, 0x260, 0x4e99_5c2c_31a8_d8f1),
    ia_ville_preparer: f(0x32_b280, 0x19c0, 0xd5fc_bdcd_61aa_ff39),
    ia_ville_charger: f(0x32_db40, 0x1b0, 0xec4c_33ef_833f_2c2e),
    ia_ville_inscrire: f(0x33_1e40, 0x70, 0xfcdb_d978_1a94_db2d),
    ia_ville_contrats: f(0x32_e3a0, 0x1a0, 0xce17_0c5b_14ab_e49d),
    arbre_place: f(0x7f_ab70, 0x260, 0x7983_6c81_48c5_2d0c),
    arbre_liens: f(0x3_4f40, 0x1e0, 0xa7db_2694_3183_3c5f),
    arbre_abonner: f(0x3_25b0, 0x130, 0x097c_da84_8281_95a0),
    arbre_entree: f(0x3d_8160, 0x250, 0x1eb5_2248_c07c_25fe),
    arbre_contrats: f(0x3_26e0, 0xf0, 0x3ddd_c7a3_3e7f_a4f6),
    operation_place: f(0x83_9e70, 0x260, 0x70d6_77a4_0cb4_703a),
    formation_quitter: f(0x54_7650, 0x500, 0x2103_190e_c09c_190e),
    formation_lier: f(0x54_a120, 0xa0, 0x564d_3096_7da7_b1b8),
    contrat_neuf: f(0x3c_ac00, 0x2c0, 0x6e75_060f_8466_b650),
    contrat_ajouter: f(0x3d_0e40, 0x30, 0x4969_2668_349b_76a3),
    contrat_relier: f(0x3c_4c60, 0x90, 0xcfa5_a35b_2294_fdcb),
    quartier_place: f(0x94_d010, 0x20, 0x0131_2c7d_eb9e_caa5),
    quartier_afficher: f(0x4d_7ca0, 0xe0, 0xb71e_32bc_4fe2_4758),
    carte: f(0x3a_e710, 0x20, 0x70ae_2d63_db0a_5e8f),
    quartier_evenement: f(0xab_8c50, 0x140, 0xad62_82ab_6e0f_b6a1),
    lieu_domaines: f(0x80_04b0, 0xa6, 0xa837_ccc2_d17f_f224),
    batiment_ajout: f(0xab_9370, 0x130, 0xde70_8502_4895_66f4),
    batiment_lieu: f(0xab_9270, 0x100, 0x4725_45aa_da53_defc),
    vue: f(0x3a_e980, 0x70, 0x6e12_3da7_481f_667f),
    modificateur_systeme: f(0x42_5a00, 0x10, 0x1b0c_4743_a289_08d4),
    troncon_instances: f(0x42_3240, 0x10, 0xed1c_6de3_86d7_194f),
    lus: [
        f(0xba_2100, 0x240, 0x0f3f_2320_63b8_fe02),
        f(0x32_9ef0, 0xe70, 0xa8ad_bec0_22bf_c498),
        f(0x3c_4a20, 0xb0, 0xdad3_8a8d_4cfc_d933),
        f(0xc8_2d00, 0x560, LUE_X86),
        f(0xb5_c4c0, 0x420, 0x581d_2992_a277_f367),
        f(0xb5_ca50, 0x10, 0x3ab6_e691_f7ab_c2c6),
        f(0xb5_d310, 0x570, 0x5b8a_088a_101a_60ba),
        f(0x9b_8f00, 0x2b0, 0x3a70_3241_ca57_0d73),
    ],
};

const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

/// Toutes les fonctions, avec les octets hors de l'empreinte.
fn fonctions(j: &'static Jeu) -> Vec<(&'static Fonction, std::ops::Range<usize>)> {
    let mut v: Vec<&Fonction> = j.fabrique.iter().flat_map(|(_, c, r)| [c, r]).collect();
    v.extend(
        [
            &j.joueur,
            &j.unite_place,
            &j.unite_typer,
            &j.unite_base,
            &j.unite_inscrire,
            &j.unite_afficher,
            &j.unite_evenement,
            &j.unite_liberer,
            &j.ville_place,
            &j.ville_inscrire,
            &j.ville_afficher,
            &j.types_rendements,
            &j.table_dimensionner,
            &j.ville_retirer,
            &j.ia_ville_place,
            &j.ia_ville_preparer,
            &j.ia_ville_charger,
            &j.ia_ville_inscrire,
            &j.ia_ville_contrats,
            &j.arbre_place,
            &j.arbre_liens,
            &j.arbre_abonner,
            &j.arbre_entree,
            &j.arbre_contrats,
            &j.operation_place,
            &j.formation_quitter,
            &j.formation_lier,
            &j.contrat_neuf,
            &j.contrat_ajouter,
            &j.contrat_relier,
            &j.quartier_place,
            &j.quartier_afficher,
            &j.carte,
            &j.quartier_evenement,
            &j.lieu_domaines,
            &j.batiment_ajout,
            &j.batiment_lieu,
            &j.vue,
            &j.modificateur_systeme,
            &j.troncon_instances,
        ]
        .into_iter()
        .chain(&j.lus),
    );
    let reecrits = |f: &Fonction| j.reecrits.iter().find(|r| r.0 == f.adresse).map_or(0..0, |r| r.1.clone());
    v.into_iter().map(|f| (f, reecrits(f))).collect()
}

// ------------------------------------------------------------------ en ligne sur le Mac

/// Où GameCore est chargé, une fois vérifié : rien n'est appelé avant.
static BASE: AtomicUsize = AtomicUsize::new(0);

fn image(a: usize) -> usize {
    BASE.load(Ordering::Relaxed) + a
}

// Base des types d'unités : données par index {début, fin}, données triées par empreinte {début, fin} ;
// données : l'empreinte de leur type.
const TYPES_TRIES: usize = 0x18;
const TYPE_EMPREINTE: usize = 0x24;

/// Les données d'un type d'unité, 0 sans elles, comme la fonction qui les pose (`unite_typer`).
unsafe extern "C-unwind" fn donnees_type(base: usize, t: u32) -> usize {
    let (debut, fin) = (rd::<usize>(base), rd::<usize>(base + 8));
    if (t as usize) < fin.wrapping_sub(debut) / 8 {
        return rd::<usize>(debut + 8 * t as usize);
    }
    let (debut, fin) = (rd::<usize>(base + TYPES_TRIES), rd::<usize>(base + TYPES_TRIES + 8));
    let de = |i: usize| rd::<usize>(debut + 8 * i);
    let n = fin.wrapping_sub(debut) / 8;
    let (mut a, mut b) = (0, n);
    while a < b {
        let m = (a + b) / 2;
        if rd::<u32>(de(m) + TYPE_EMPREINTE) < t {
            a = m + 1;
        } else {
            b = m;
        }
    }
    if a < n && rd::<u32>(de(a) + TYPE_EMPREINTE) == t { de(a) } else { 0 }
}

/// Table d'une ville que le chargement d'une partie dimensionne après la lecture : {données, places, nombre}.
const CITY_TABLE: usize = 0x1960;

/// Une entrée vide pour chaque type de rendement.
unsafe extern "C-unwind" fn dimensionner(ville: usize) -> usize {
    let types = fonction::<Fn0>(image(JEU.types_rendements.adresse))();
    let n = (rd::<usize>(types + 8) - rd::<usize>(types)) / 8;
    let vide = 0u64;
    let redimensionner: unsafe extern "C-unwind" fn(usize, u32, *const u64) = fonction(image(JEU.table_dimensionner.adresse));
    redimensionner(ville + CITY_TABLE, n as u32, &vide);
    ville
}

/// La valeur d'une variable, sans la marquer modifiée.
unsafe extern "C-unwind" fn valeur(variable: usize) -> usize {
    variable + VAR_VALUE
}

// ------------------------------------------------------------------ pièces de GameCore

/// (champ du joueur, décalage de la variable) des IA du joueur dont le chargement relie les contrats, et
/// celui de la variable des IA religieuses (`ia_joueur_charger`).
const IA_JOUEUR: [(usize, usize); 4] = [(0x660, 0x220), (0x668, 0x6160), (0x670, 0x270), (0x690, 0x180)];
const IA_RELIGIEUSES: usize = 0x188;

/// Les pièces, si la fabrique en service est bien celle attendue pour tous nos types. Chaque appel relit la
/// fabrique ; les empreintes, une fois par image chargée.
pub(super) unsafe fn outils() -> Result<Outils, String> {
    let f = rd::<usize>(FACTORY_PTR.load(Ordering::Relaxed));
    if f == 0 {
        return Err("no archive factory".into());
    }
    let mut fabrique = HashMap::new();
    let mut base = None;
    for (g, creer, detruire) in &JEU.fabrique {
        let Some(nom) = g.nom_fabrique() else { continue };
        let e = dans_la_fabrique(f, nom).ok_or_else(|| format!("{nom} not in the archive factory"))?;
        let ici = e.creer.wrapping_sub(creer.adresse);
        if ici % 0x1000 != 0 || e.detruire.wrapping_sub(detruire.adresse) != ici || base.is_some_and(|b| b != ici) {
            return Err(format!("{}: functions of another module", g.nom()));
        }
        base = Some(ici);
        fabrique.insert(*g, e);
    }
    let base = base.ok_or("no archive factory")?;
    if BASE.load(Ordering::Relaxed) != base {
        verifier(base)?;
        BASE.store(base, Ordering::Relaxed);
    }
    Ok(pieces(fabrique))
}

unsafe fn verifier(base: usize) -> Result<(), String> {
    for (f, sauf) in fonctions(&JEU) {
        let octets = std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille);
        if empreinte(octets, &sauf) != f.empreinte {
            return Err(format!("unexpected bytes at {:#x}", f.adresse));
        }
    }
    Ok(())
}

fn pieces(fabrique: HashMap<Genre, Fabrique>) -> Outils {
    let j = &JEU;
    let a = |f: &Fonction| image(f.adresse);
    Outils {
        fabrique,
        joueur: a(&j.joueur),
        lire: LIRE.load(Ordering::Relaxed),
        donner_cle: DONNER_CLE.load(Ordering::Relaxed),
        unite: Unites {
            place: a(&j.unite_place),
            typer: a(&j.unite_typer),
            base: a(&j.unite_base),
            donnees: donnees_type as FnU32 as usize,
            inscrire: a(&j.unite_inscrire),
            afficher: a(&j.unite_afficher),
            evenement: a(&j.unite_evenement),
            liberer: a(&j.unite_liberer),
        },
        ville: Villes {
            place: a(&j.ville_place),
            inscrire: a(&j.ville_inscrire),
            table: dimensionner as Fn1 as usize,
            afficher: a(&j.ville_afficher),
        },
        ia_ville: IaVilles {
            place: a(&j.ia_ville_place),
            preparer: a(&j.ia_ville_preparer),
            charger: a(&j.ia_ville_charger),
            inscrire: a(&j.ia_ville_inscrire),
            contrats: a(&j.ia_ville_contrats),
        },
        arbre: Arbres {
            place: a(&j.arbre_place),
            liens: a(&j.arbre_liens),
            abonner: a(&j.arbre_abonner),
            entree: a(&j.arbre_entree),
            contrats: a(&j.arbre_contrats),
        },
        operation_place: a(&j.operation_place),
        quitter_formation: a(&j.formation_quitter),
        lier_formation: a(&j.formation_lier),
        contrat: Contrats {
            partie: image(j.partie),
            variable: valeur as Fn1 as usize,
            neuf: a(&j.contrat_neuf),
            ajouter: a(&j.contrat_ajouter),
        },
        poignees: Poignees {
            relier: a(&j.contrat_relier),
            ia_joueur: IA_JOUEUR.to_vec(),
            religieuses: Some((image(j.partie), IA_RELIGIEUSES)),
        },
        quartier: Quartiers {
            place: a(&j.quartier_place),
            afficher: a(&j.quartier_afficher),
            carte: a(&j.carte),
            evenement: a(&j.quartier_evenement),
            domaines: a(&j.lieu_domaines),
        },
        batiment: Batiments { ajout: a(&j.batiment_ajout), lieu: a(&j.batiment_lieu), vue: a(&j.vue) },
        modificateur: Modificateurs { partie: image(j.partie), systeme: a(&j.modificateur_systeme) },
        troncon: Troncons { partie: image(j.instance), instances: a(&j.troncon_instances), compteur_vu: true },
    }
}

#[cfg(test)]
#[path = "../../proxy/src/hachage_sites.rs"]
mod hachage_sites;

#[cfg(test)]
mod tests {
    use super::super::super::cibles;
    use super::super::tests::{octets, CPU};
    use super::*;

    /// Chaque fonction a sa taille et son empreinte dans le GameCore installé, des deux architectures.
    #[test]
    fn pieces_du_gamecore_installe() {
        let Some(b) = cibles::binaire("GameCore_XP2.dll") else { return };
        for (cpu, j) in CPU.into_iter().zip([&ARM, &X86]) {
            for (g, sauf) in fonctions(j) {
                let mut o = octets(&b, cpu, g.adresse, g.taille);
                assert_eq!(empreinte(&o, &sauf), g.empreinte, "{cpu:#x} {:#x}", g.adresse);
                // Avec ou sans ce que le proxy de GameCore y réécrit.
                o[sauf.clone()].fill(0x90);
                assert_eq!(empreinte(&o, &sauf), g.empreinte, "{cpu:#x} {:#x}", g.adresse);
            }
        }
    }

    /// Les constantes que `hachage_mac` (proxy de GameCore) réécrit par défaut, avant notre vérification, sont
    /// hors des empreintes ; les octets ôtés sont bien dans une fonction vérifiée.
    #[test]
    fn hors_des_constantes_reecrites() {
        for (j, sites) in [(&ARM, &hachage_sites::ARM64[..]), (&X86, &hachage_sites::X86_64[..])] {
            let l = fonctions(j);
            let mut dedans = 0;
            for &(a, ..) in sites {
                for o in a as usize..a as usize + 4 {
                    if let Some((f, sauf)) = l.iter().find(|(f, _)| (f.adresse..f.adresse + f.taille).contains(&o)) {
                        assert!(sauf.contains(&(o - f.adresse)), "{o:#x} dans {:#x}", f.adresse);
                        dedans += 1;
                    }
                }
            }
            assert!(dedans > 0);
            for (a, plage) in &j.reecrits {
                assert_eq!(l.iter().filter(|(f, s)| f.adresse == *a && s == plage && s.end <= f.taille).count(), 1, "{a:#x}");
            }
        }
    }

    /// Les fonctions appelées se répondent d'une architecture à l'autre.
    #[test]
    fn fonctions_en_paires() {
        let (a, x) = (fonctions(&ARM), fonctions(&X86));
        let paires: Vec<(&str, usize, usize)> = a.iter().zip(&x).map(|(a, x)| ("GameCore", a.0.adresse, x.0.adresse)).collect();
        cibles::verifier("GameCore_XP2.dll", &paires);
    }

    /// Types d'unités : par index, puis par empreinte dans la liste triée.
    #[test]
    fn donnees_d_un_type() {
        let mut donnees = [[0u8; 0x28]; 3];
        for (d, h) in donnees.iter_mut().zip([0x100u32, 0x2000, 0x9000_0000]) {
            d[TYPE_EMPREINTE..].copy_from_slice(&h.to_le_bytes());
        }
        let at = |i: usize| donnees[i].as_ptr() as usize;
        let par_index = [at(2), 0];
        let triees = [at(0), at(1), at(2)];
        let base = [par_index.as_ptr() as usize, par_index.as_ptr() as usize + 16, 0, triees.as_ptr() as usize, triees.as_ptr() as usize + 24];
        let de = |t: u32| unsafe { donnees_type(base.as_ptr() as usize, t) };
        assert_eq!([de(0), de(1), de(2)], [at(2), 0, 0]);
        assert_eq!([de(0x100), de(0x2000), de(0x9000_0000)], [at(0), at(1), at(2)]);
        assert_eq!([de(0xff), de(0x101), de(u32::MAX)], [0, 0, 0]);
    }
}
