//! La loyauté des villes dans le contrôle de synchro sous macOS, le pendant de loyaute.rs (voir son
//! en-tête : pourquoi lui donner une clé, qui la déclare, le refus, les champs dérivés). Mêmes règles
//! (loyaute_regle.rs), même réglage (`loyaute_synchro`), mêmes lignes de journal, mêmes clés et mêmes octets
//! sur le réseau : un Mac et un PC se comparent.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`) :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | construction du contrôle du client `f(gestionnaire, essai)` | `0x100bd7488` (`0x41c` octets) | `0x100c82eb0` (`0x4c0`) |
//! | appelée au début du contrôle | `0x100bd6fe8`, dans `0x100bd6d64` | `0x100c829bf`, dans `0x100c826e0` |
//! | en réponse à l'hôte (saut) | `0x100bdb620`, dans `0x100bdb5cc` | `0x100c87d6f`, dans `0x100c87d30` |
//! | pour un contrôle d'essai (saut) | `0x100bdb634`, dans `0x100bdb630` | `0x100c87d8a`, dans `0x100c87d80` |
//! | parties réseau (pointeur) | `0x10d40b4e0` | `0x10e2296a0` |
//! | recherche d'une partie `f(parties, numéro)` | `0x100be118c` (`0x4c`) | `0x100c8c850` (`0x50`) |
//! | ajout d'une variable `f(archive, variable)` (`FAutoArchive::add`) | `0x1015fca58` (`0x128`) | `0x1016ec8e0` (`0x220`) |
//!
//! La construction n'est pas détournée : ses trois appels vont à un même relais, et ses octets restent à
//! ceux qui en remplacent des parties. Chez l'hôte, macos_sync_notes.rs détourne déjà l'entrée du
//! gestionnaire et appelle [`avant_controle`] et [`apres_controle`] : aucun détour ici.
//!
//! Dans GameCore (base 0), rien n'est écrit ; ces fonctions sont reconnues à leur empreinte dans le
//! GameCore qui a créé la première ville vue, retrouvé par la table virtuelle de son archive :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | constructeur de la ville, l'appel : loyauté = ville `+0x1638` | `0x2f0b9c` | `0x2d8036` |
//! | constructeur de la loyauté, par un saut | `0x2cb438`, `0x2ccb14` | `0x2b1520`, `0x2b2d50` |
//! | place la ville dans la loyauté, `+0x98` | `0x2cc074` | `0x2b2240` |
//! | recalcule le sens `+0x208` et les tours restants `+0x20c` | `0x2ccdb4` | `0x2b30d0` |
//! | enregistre le nom d'une variable (table de l'archive, `+0x18`) | `0x2d2f28` | `0x2b98f0` |
//!
//! Les quatorze variables sont celles de Windows, dans le même ordre, écrites pareil : quatre octets
//! chacune, et la liste des présences en `{nombre, puis par présence : 14, joueur, valeur, un octet}`.
//!
//! Différences avec Windows :
//! - `FAutoArchive::add` ajoute les deux variables et agrandit au besoin le vecteur : la place qu'il a en
//!   plus n'entre pas en compte ;
//! - `creation_sur_place` détourne le gestionnaire de l'instantané du client et donne sa fonction `pret` à
//!   [`brancher`] : rien n'est écrit, ni aucun niveau annoncé, avant cet appel ;
//! - sans la réparation convergente ou le détour du gestionnaire de l'hôte, rien n'est posé : sous Windows,
//!   seul le niveau n'est alors pas annoncé, et le client ne déclare rien non plus.

use super::journal::log;
use super::options::lire;
use super::salon_texte::actif_off;
use super::sites::{cible_en, connue, f, fnv, image, rediriger, Fonction, EST_X86};
use super::{macho, synchro_commune};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[path = "loyaute_regle.rs"]
mod regle;
// `instantane`, `apres_instantane`, `creer` et `sans_cle` : pour `creation_sur_place`.
pub use regle::{apres_instantane, before_digest, client_au_niveau, creer, instantane, nouvelle_partie, oublier_refus, refusees_par, sans_cle, NOM};
use regle::{avant_construction, enabled, log_limited, Fn2, Place, AJOUTER, INSTALLED};

// ------------------------------------------------------------------ exe

struct Exe {
    /// Construction du contrôle.
    construction: Fonction,
    /// Ses trois appels, et la fonction qui contient chacun.
    appels: [(usize, Fonction); 3],
    recherche: Fonction,
    ajout: Fonction,
    /// Le pointeur des parties réseau.
    parties: usize,
}

const ARM: Exe = Exe {
    construction: f(0x1_00bd_7488, 0x41c, 0x2525_2e98_8e6d_e0c7),
    appels: [
        (0x1_00bd_6fe8, f(0x1_00bd_6d64, 0x2c8, 0x9ad1_929b_caed_ca07)),
        (0x1_00bd_b620, f(0x1_00bd_b5cc, 0x64, 0x92ea_c63d_6ca1_c9e8)),
        (0x1_00bd_b634, f(0x1_00bd_b630, 0x8, 0x98aa_d3f7_cee5_38b4)),
    ],
    recherche: f(0x1_00be_118c, 0x4c, 0x9d09_9cff_90c5_ac42),
    ajout: f(0x1_015f_ca58, 0x128, 0x6b29_7bf4_efa5_497e),
    parties: 0x1_0d40_b4e0,
};

const X86: Exe = Exe {
    construction: f(0x1_00c8_2eb0, 0x4c0, 0xb47d_bb13_8ef6_ae5d),
    appels: [
        (0x1_00c8_29bf, f(0x1_00c8_26e0, 0x310, 0xb5b6_9db6_00a0_d1e0)),
        (0x1_00c8_7d6f, f(0x1_00c8_7d30, 0x50, 0x8c59_7a52_2cde_239c)),
        (0x1_00c8_7d8a, f(0x1_00c8_7d80, 0x10, 0x3104_b9ba_25ab_27c9)),
    ],
    recherche: f(0x1_00c8_c850, 0x50, 0x2ea5_1695_3069_c68a),
    ajout: f(0x1_016e_c8e0, 0x220, 0xd68b_8ccc_3322_2b00),
    parties: 0x1_0e22_96a0,
};

const EXE: Exe = if EST_X86 { X86 } else { ARM };

impl Exe {
    const fn fonctions(&self) -> [Fonction; 6] {
        [self.construction, self.appels[0].1, self.appels[1].1, self.appels[2].1, self.recherche, self.ajout]
    }
}

/// Le code d'origine, avant toute écriture dans l'exe.
pub unsafe fn verifier(slide: isize) -> Result<(), String> {
    let e = &EXE;
    if let Some(g) = e.fonctions().iter().find(|g| !connue(g, slide)) {
        return Err(format!("unknown exe (function at {:#x})", g.adresse));
    }
    for (site, _) in &e.appels {
        if cible_en(image(*site, slide)) != Some(image(e.construction.adresse, slide)) {
            return Err(format!("unexpected call at {site:#x}"));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ partie réseau

static PARTIES: AtomicUsize = AtomicUsize::new(0);
static CHERCHER: AtomicUsize = AtomicUsize::new(0);
/// Gestionnaire de synchro : le numéro de sa partie réseau.
const MGR_SESSION: usize = 0x08;

/// La partie réseau du gestionnaire de synchro `mgr` : (son numéro, la partie), exe reconnu.
pub unsafe fn partie_de(mgr: usize) -> Option<(u32, usize)> {
    let (parties, chercher) = (PARTIES.load(Ordering::Relaxed), CHERCHER.load(Ordering::Relaxed));
    if parties == 0 || chercher == 0 {
        return None;
    }
    let parties = super::exe::rd::<usize>(parties);
    if parties == 0 {
        return None;
    }
    let id = super::exe::rd::<u32>(mgr + MGR_SESSION);
    let chercher: unsafe extern "C-unwind" fn(usize, u32) -> usize = std::mem::transmute(chercher);
    match chercher(parties, id) {
        0 => None,
        net => Some((id, net)),
    }
}

// ------------------------------------------------------------------ GameCore

/// L'appel du constructeur de la loyauté dans celui de la ville, le saut vers lui, lui-même, la fonction
/// qui place la ville, le recalcul des champs dérivés, l'enregistrement d'un nom.
const GAMECORE_ARM: [Fonction; 6] = [
    f(0x2f_0b9c, 0x10, 0xbc17_91a0_4c8d_6915),
    f(0x2c_cb14, 0x4, 0x7a64_15cf_6b8f_6298),
    f(0x2c_b438, 0xc3c, 0x9758_5204_29f1_065e),
    f(0x2c_c074, 0x92c, 0xa770_7b03_b5be_239e),
    f(0x2c_cdb4, 0x118, 0x8b59_2240_34cc_f492),
    f(0x2d_2f28, 0x194, 0x14f9_8ec4_a96b_c3f8),
];
const GAMECORE_X86: [Fonction; 6] = [
    f(0x2d_8036, 0x13, 0xf3bb_7582_6b54_04c6),
    f(0x2b_2d50, 0x10, 0xfe18_4409_ddd4_2d05),
    f(0x2b_1520, 0xd20, 0xceba_3c9e_4815_c333),
    f(0x2b_2240, 0x9a0, 0x7ea4_b5b1_9697_988d),
    f(0x2b_30d0, 0x120, 0x4a6b_f6ba_24f5_7155),
    f(0x2b_98f0, 0x180, 0x6a20_9903_0817_048b),
];
const GAMECORE: [Fonction; 6] = if EST_X86 { GAMECORE_X86 } else { GAMECORE_ARM };
const PLACE_GAMECORE: Place = Place { loyaute: 0x1638, derives: [0x208, 0x20c] };

/// Le GameCore dont l'image commence en `base` est-il celui relevé ? Son adresse de base est 0 : `base`
/// est aussi son décalage.
unsafe fn place(base: usize) -> Result<Place, String> {
    let (debut, taille) = macho::text_section(base as *const _, base as isize).ok_or("no __text")?;
    for g in &GAMECORE {
        let a = base + g.adresse;
        if a < debut || a + g.taille > debut + taille || fnv(std::slice::from_raw_parts(a as *const u8, g.taille)) != g.empreinte {
            return Err(format!("function at {:#x}", g.adresse));
        }
    }
    Ok(PLACE_GAMECORE)
}

/// Le GameCore qui a créé la dernière ville vue : (table virtuelle de son archive, place).
static PLACE: Mutex<(usize, Option<Place>)> = Mutex::new((0, None));

/// La place de la loyauté dans le GameCore de cette table virtuelle, vérifiée une fois. Un autre GameCore à
/// la même adresse aurait une autre table ; les contrôles de `loyaute_de` restent dans tous les cas.
unsafe fn place_pour(table: usize) -> Option<Place> {
    let mut p = PLACE.lock().unwrap_or_else(|e| e.into_inner());
    if p.0 != table {
        let mut info: super::DlInfo = std::mem::zeroed();
        let trouvee = table != 0 && super::dladdr(table as *const _, &mut info) != 0 && !info.dli_fbase.is_null();
        let r = if trouvee { place(info.dli_fbase as usize) } else { Err("no module".into()) };
        match &r {
            Ok(p) => log_limited(&format!("city loyalty at {:#x} in its city, direction and turns left at {:x?}", p.loyaute, p.derives)),
            Err(e) => log_limited(&format!("GameCore not recognised ({e}), city loyalty stays out of the sync check")),
        }
        *p = (table, r.ok());
    }
    p.1
}

// ------------------------------------------------------------------ détours

static CONSTRUCTION: AtomicUsize = AtomicUsize::new(0);
/// `creation_sur_place` peut-elle refaire les objets que l'hôte envoie ? 0 tant qu'elle n'est pas posée.
static PRET: AtomicUsize = AtomicUsize::new(0);

unsafe fn creation_prete() -> bool {
    match PRET.load(Ordering::Relaxed) {
        0 => false,
        p => std::mem::transmute::<usize, fn() -> bool>(p)(),
    }
}

/// Remplace les appels à la construction du contrôle du client.
unsafe extern "C-unwind" fn construire(mgr: usize, essai: usize) -> usize {
    avant_construction(mgr, || creation_prete());
    let f: Fn2 = std::mem::transmute(CONSTRUCTION.load(Ordering::Relaxed));
    f(mgr, essai)
}

/// Hôte : appelé par macos_sync_notes.rs avant les notes, la réparation et le gestionnaire d'origine,
/// pour tout contrôle d'un client, d'essai compris.
pub unsafe fn avant_controle(mgr: usize, msg: usize) {
    if INSTALLED.load(Ordering::Relaxed) {
        regle::avant_controle(mgr, msg);
    }
}

/// Hôte : appelé après le gestionnaire d'origine.
pub fn apres_controle() {
    regle::apres_controle();
}

// ------------------------------------------------------------------ installation

/// Exe reconnu et réglage actif : (décalage) de l'exe, pour [`brancher`].
static PRETE: Mutex<Option<isize>> = Mutex::new(None);

/// `verifie` : ce que [`verifier`] a rendu sur le code d'origine. N'écrit rien : [`brancher`] pose.
pub unsafe fn installer(slide: isize, verifie: Result<(), String>) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if verifie.is_ok() {
        // `creation_sur_place` cherche aussi sa partie ainsi, quel que soit ce réglage.
        PARTIES.store(image(EXE.parties, slide), Ordering::Relaxed);
        CHERCHER.store(image(EXE.recherche.adresse, slide), Ordering::Relaxed);
    }
    if actif_off(&cfg) {
        log("loyalty check: not installed (actif=off)");
        return Ok(());
    }
    if !enabled(&cfg) {
        log("loyalty check: city loyalty stays out of the sync check, no sync level announced (loyaute_synchro=off)");
        return Ok(());
    }
    verifie.map_err(|e| format!("{e}, not installed"))?;
    *PRETE.lock().unwrap_or_else(|e| e.into_inner()) = Some(slide);
    Ok(())
}

/// Appelé par `creation_sur_place` quand son détour du gestionnaire de l'instantané, qui appelle
/// [`instantane`] et [`apres_instantane`], est posé, même réglée sur `off`. `pret` : peut-elle refaire les
/// objets que l'hôte lui envoie ? Rappelée à chaque contrôle.
pub fn brancher(pret: fn() -> bool) {
    let Some(slide) = PRETE.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    PRET.store(pret as usize, Ordering::Relaxed);
    if let Err(e) = unsafe { poser(slide) } {
        log(&format!("loyalty check: {e}, not installed"));
    }
}

/// À la fin de l'installation : `creation_sur_place` ne s'est pas branchée.
pub fn conclure() {
    if PRETE.lock().unwrap_or_else(|e| e.into_inner()).take().is_some() {
        log("loyalty check: snapshot handler not hooked, not installed");
    }
}

unsafe fn poser(slide: isize) -> Result<(), String> {
    // Hôte, cette machine compare la loyauté de ce que déclare un client et lui envoie les modificateurs à
    // refaire (`reparation_synchro`) : sans lui, elle n'annonce pas de niveau, et ne déclare rien.
    if !super::reparation_synchro::installed() {
        log("loyalty check: sync repair not installed, no sync level announced");
        return Ok(());
    }
    let e = &EXE;
    CONSTRUCTION.store(image(e.construction.adresse, slide), Ordering::Relaxed);
    AJOUTER.store(image(e.ajout.adresse, slide), Ordering::Relaxed);
    let sites = e.appels.map(|(s, _)| image(s, slide));
    let methode = rediriger(&sites, construire as Fn2 as usize)?;
    INSTALLED.store(true, Ordering::Relaxed);
    synchro_commune::poser();
    log(&format!(
        "loyalty check: installed, sync level {} (macOS {}, check builder {:#x}, {methode})",
        synchro_commune::NIVEAU_SYNCHRO,
        std::env::consts::ARCH,
        e.construction.adresse
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::sites::{cible, essais};
    use super::*;

    /// Les fonctions, les appels et les champs lus ici, dans le code de l'exe des deux architectures.
    #[test]
    fn exe_des_deux_architectures() {
        let Some(b) = essais::empreintes("Civ6_Exe_Child", [&ARM.fonctions(), &X86.fonctions()]) else { return };
        for (cpu, e) in essais::CPU.into_iter().zip([&ARM, &X86]) {
            for (site, g) in &e.appels {
                assert!((g.adresse..g.adresse + g.taille).contains(site));
                let x86 = cpu == essais::CPU[1];
                assert_eq!(cible(x86, *site, &essais::octets(&b, cpu, *site, 5)[..]), Some(e.construction.adresse), "{cpu:#x} {site:#x}");
            }
        }
        // Le numéro de la partie : `ldr w1, [x20, #8]` ; le joueur hôte : `call [rax+0x158]`.
        assert_eq!(essais::octets(&b, essais::CPU[0], 0x1_00bd_74c8, 4), [0x81, 0x0a, 0x40, 0xb9]);
        assert_eq!(essais::octets(&b, essais::CPU[1], 0x1_00c8_3030, 6), [0xff, 0x90, 0x58, 0x01, 0, 0]);
    }

    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(b) = essais::empreintes("GameCore_XP2.dll", [&GAMECORE_ARM, &GAMECORE_X86]) else { return };
        // `mov w8, #0x1638` ; `lea rdi, [rbx+0x1638]`.
        assert_eq!(essais::octets(&b, essais::CPU[0], 0x2f_0b9c, 4), [0x08, 0xc7, 0x82, 0x52]);
        assert_eq!(essais::octets(&b, essais::CPU[1], 0x2d_8036, 7), [0x48, 0x8d, 0xbb, 0x38, 0x16, 0, 0]);
    }
}
