//! Création sur place sous macOS : le pendant de creation_sur_place.rs (voir son en-tête : ce que le jeu
//! ne fait pas, ce que ce module refait, quand il recharge). Même réglage (`creation_sur_place=on|off`),
//! mêmes types d'objets, mêmes lignes de journal : le relevé, les créations, les retraits, les contrats
//! et la décision sont le code de Windows (`creation_sur_place_{suivi,chantier,contrats,outils,regle}.rs`),
//! les décalages du Mac étant dans `creation_sur_place_decalages.rs`. Ici, le détour du gestionnaire ;
//! `macos_creation_sur_place_pieces.rs` a les fonctions de GameCore.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`) :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | gestionnaire de l'instantané `f(gestionnaire de synchro, instantané)` | `0x100bd7c10` (`0x3560` octets) | `0x100c836f0` (`0x41b0`) |
//! | sa case, seule à le tenir | `0x101b11d00` | `0x101c4caf0` |
//! | décision, toutes les archives appliquées : l'instruction remplacée | `0x100bda98c` `ldrb w8, [x19, #0x3d]` | `0x100c86f3a` `mov rax, [rbp-0x340]` |
//! | fabrique d'archives (pointeur) ; ce qui la rend | `0x10e42a180` ; `0x10140e094` | `0x10f248418` ; `0x1014c03d0` |
//! | flux : constructeur, écriture, position, destructeur | `0x10089b790`, `0x10089b8b0`, `0x10089b8f0`, `0x10089b850` | `0x10093c950`, `0x10093ca20`, `0x10093ca90`, `0x10093c9d0` |
//! | `FAutoArchive::load`, `FAutoArchive::SetID` | `0x1015fcc00`, `0x1015fe61c` | `0x1016ecb60`, `0x1016ee9e0` |
//! | message « instantané complet » `f(message, joueur, 0)` | `0x100c2584c` | `0x100cd7d70` |
//!
//! La case de la table virtuelle est remplacée : aucune instruction à l'entrée du gestionnaire. Au site de
//! la décision, un relais appelle [`au_choix`] puis refait l'instruction :
//! - arm64 : `x19` est le gestionnaire de synchro. Le code qui suit, sur ses deux branches, recharge tous
//!   ses registres volatils et ses drapeaux : seul `w8`, que l'instruction pose, vit ;
//! - x86_64 : l'instruction charge le gestionnaire de synchro dans `rax`, lu juste après ; rien d'autre de
//!   volatil ne vit, ni les drapeaux (`cmp` suit). La pile y est alignée comme à tout appel de la fonction.
//!
//! Aucun saut du gestionnaire ne tombe après l'instruction remplacée, qui est entière.
//!
//! Différences avec Windows :
//! - la demande de l'instantané complet est en ligne dans le gestionnaire (`0x100bdac04`, `0x100c87206`) :
//!   [`demander`] la refait. Elle ne sert que si le gestionnaire est sorti avant la décision ;
//! - que le gestionnaire l'ait demandé se sait à la décision : il le fait toujours quand elle laisse
//!   « instantané complet demandé » (`+0x3d`), et ne le fait jamais avant elle ;
//! - les adresses sont fixes, vérifiées avant toute écriture ([`verifier`]).

use super::journal::log;
use super::options::lire;
use super::salon_texte::actif_off;
use super::synchro_commune::partie_de;
use super::{archives, loyaute, patch, relecture_sur_place, synchro_commune};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[path = "creation_sur_place_regle.rs"]
mod regle;
use regle::*;
#[path = "creation_sur_place_decalages.rs"]
mod decalages;
use decalages::*;
#[path = "creation_sur_place_suivi.rs"]
mod suivi;
use suivi::*;
#[path = "creation_sur_place_outils.rs"]
mod outils;
use outils::*;
#[path = "macos_creation_sur_place_pieces.rs"]
mod pieces;
use pieces::*;
#[path = "creation_sur_place_chantier.rs"]
mod chantier;
use chantier::*;
#[path = "creation_sur_place_contrats.rs"]
mod contrats;

const EST_X86: bool = cfg!(target_arch = "x86_64");

#[derive(Clone, Copy)]
struct Fonction {
    adresse: usize,
    taille: usize,
    empreinte: u64,
}

const fn f(adresse: usize, taille: usize, empreinte: u64) -> Fonction {
    Fonction { adresse, taille, empreinte }
}

/// FNV-1a 64 des octets hors de `sauf`.
fn empreinte(octets: &[u8], sauf: &std::ops::Range<usize>) -> u64 {
    let gardes = octets.iter().enumerate().filter(|(i, _)| !sauf.contains(i));
    gardes.fold(0xcbf2_9ce4_8422_2325, |h, (_, &b)| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

// ------------------------------------------------------------------ exe

struct Exe {
    gestionnaire: Fonction,
    /// La case de sa table virtuelle.
    case: usize,
    decision: usize,
    /// L'instruction remplacée.
    origine: &'static [u8],
    /// Constructeur, écriture, retour à une position, destructeur.
    flux: [Fonction; 4],
    /// `FAutoArchive::load`, `FAutoArchive::SetID`.
    lire: Fonction,
    donner_cle: Fonction,
    /// Rend la fabrique, dont voici le pointeur.
    lecteur: Fonction,
    fabrique: usize,
    /// Constructeur du message qui demande l'instantané complet.
    demande: Fonction,
}

const ARM: Exe = Exe {
    gestionnaire: f(0x1_00bd_7c10, 0x3560, 0x3a5c_22e2_a467_17d7),
    case: 0x1_01b1_1d00,
    decision: 0x1_00bd_a98c,
    origine: &[0x68, 0xf6, 0x40, 0x39],
    flux: [
        f(0x1_0089_b790, 0x30, 0x7ad3_366e_2af1_913d),
        f(0x1_0089_b8b0, 0xc, 0xba73_7c9e_4b95_2ce2),
        f(0x1_0089_b8f0, 0x8, 0xb9c7_2e58_f1cf_9453),
        f(0x1_0089_b850, 0x30, 0xfba2_78a9_6521_5e0e),
    ],
    lire: f(0x1_015f_cc00, 0xb8, 0xcd25_f8bf_b07c_68f8),
    donner_cle: f(0x1_015f_e61c, 0x80, 0xa343_88bd_bdd7_58d1),
    lecteur: f(0x1_0140_e094, 0x10, 0xcc98_1a05_ab08_82e1),
    fabrique: 0x1_0e42_a180,
    demande: f(0x1_00c2_584c, 0x44, 0x5ce5_7f11_0bbb_a994),
};

const X86: Exe = Exe {
    gestionnaire: f(0x1_00c8_36f0, 0x41b0, 0xfef6_ae29_6dd7_1228),
    case: 0x1_01c4_caf0,
    decision: 0x1_00c8_6f3a,
    origine: &[0x48, 0x8b, 0x85, 0xc0, 0xfc, 0xff, 0xff],
    flux: [
        f(0x1_0093_c950, 0x20, 0x03b6_f826_c7ee_2704),
        f(0x1_0093_ca20, 0x20, 0xa2be_8360_4755_1d5e),
        f(0x1_0093_ca90, 0x10, 0xc2d8_47f7_cb12_c03a),
        f(0x1_0093_c9d0, 0x20, 0x5dad_8135_8489_7d96),
    ],
    lire: f(0x1_016e_cb60, 0xa0, 0x34db_99aa_59a2_96c2),
    donner_cle: f(0x1_016e_e9e0, 0x60, 0x1231_9f0d_7a5f_d164),
    lecteur: f(0x1_014c_03d0, 0x10, 0xa44c_815d_6e6c_3879),
    fabrique: 0x1_0f24_8418,
    demande: f(0x1_00cd_7d70, 0x40, 0x056e_fae0_ab63_0963),
};

const EXE: Exe = if EST_X86 { X86 } else { ARM };

impl Exe {
    fn fonctions(&self) -> Vec<Fonction> {
        let mut v = vec![self.gestionnaire, self.lire, self.donner_cle, self.lecteur, self.demande];
        v.extend(self.flux);
        v
    }
}

fn image(adresse: usize, slide: isize) -> usize {
    (adresse as isize + slide) as usize
}

/// Le code d'origine : à vérifier avant que `relecture_sur_place` ne réécrive son appel, dans le même
/// gestionnaire (macos.rs l'appelle avant de poser l'un ou l'autre).
pub unsafe fn verifier(slide: isize) -> Result<(), String> {
    let e = &EXE;
    for g in e.fonctions() {
        let octets = std::slice::from_raw_parts(image(g.adresse, slide) as *const u8, g.taille);
        if empreinte(octets, &(0..0)) != g.empreinte {
            return Err(format!("unknown exe (function at {:#x})", g.adresse));
        }
    }
    if rd::<usize>(image(e.case, slide)) != image(e.gestionnaire.adresse, slide) {
        return Err(format!("unknown exe (handler table at {:#x})", e.case));
    }
    Ok(())
}

// ------------------------------------------------------------------ demande et décision

static LIRE: AtomicUsize = AtomicUsize::new(0);
static DONNER_CLE: AtomicUsize = AtomicUsize::new(0);
static DEMANDE: AtomicUsize = AtomicUsize::new(0);
/// Le gestionnaire d'origine demande l'instantané complet pendant l'instantané en cours.
static DEMANDEE: AtomicBool = AtomicBool::new(false);

/// Une partie se charge : ses contrôles repartent de zéro, et le journal retrouve toutes ses lignes.
pub fn nouvelle_partie() {
    recommencer();
}

/// Avant l'appel au gestionnaire d'origine : voir [`demandee`].
fn avant_l_appel() {
    DEMANDEE.store(false, Ordering::Relaxed);
}

/// Le gestionnaire d'origine a demandé l'instantané complet.
unsafe fn demandee(_mgr: usize) -> bool {
    DEMANDEE.load(Ordering::Relaxed)
}

/// Appelé par le relais de la décision.
unsafe extern "C-unwind" fn au_choix(mgr: usize) {
    decision(mgr);
    if rd::<u8>(mgr + MGR_FULL) != 0 {
        DEMANDEE.store(true, Ordering::Relaxed);
    }
}

// Partie réseau : numéro du joueur local, envoi d'un message à l'hôte.
const NET_JOUEUR: usize = 0x150;
const NET_ENVOYER: usize = 0xc0;
/// Gestionnaire de synchro : l'instantané complet est attendu.
const MGR_ATTENDU: usize = 0x38;

/// Demande l'instantané complet, comme le gestionnaire. Le message (`0x48` octets) n'a rien à détruire.
unsafe fn demander(mgr: usize) -> usize {
    let Some((_, net)) = partie_de(mgr) else {
        log("in-place creation: no network game, the full reload could not be requested");
        return 0;
    };
    wr::<u8>(mgr + MGR_ATTENDU, 1);
    let joueur = vfn::<unsafe extern "C-unwind" fn(usize) -> i32>(net, NET_JOUEUR)(net);
    let mut message = [0u64; 16];
    let construire: unsafe extern "C-unwind" fn(*mut u64, i32, i32) = fonction(DEMANDE.load(Ordering::Relaxed));
    construire(message.as_mut_ptr(), joueur, 0);
    vfn::<unsafe extern "C-unwind" fn(usize, *mut u64, i32, i32) -> usize>(net, NET_ENVOYER)(net, message.as_mut_ptr(), 1, 0)
}

/// Le relais de la décision : appelle `appel` avec le gestionnaire de synchro, refait l'instruction
/// d'origine et revient en `retour`, juste après elle.
fn relais_decision(x86: bool, origine: &[u8], appel: u64, retour: u64) -> Vec<u8> {
    let mut c = Vec::new();
    if x86 {
        c.extend_from_slice(origine); // mov rax, [rbp-0x340]
        c.extend_from_slice(&[0x48, 0x89, 0xc7]); // mov rdi, rax
        c.extend_from_slice(&[0x48, 0xb8]); // movabs rax, appel
        c.extend_from_slice(&appel.to_le_bytes());
        c.extend_from_slice(&[0xff, 0xd0]); // call rax
        c.extend_from_slice(origine);
        c.extend_from_slice(&[0xff, 0x25, 0, 0, 0, 0]); // jmp [rip]
        c.extend_from_slice(&retour.to_le_bytes());
        return c;
    }
    for m in [
        0xaa13_03e0u32, // mov x0, x19
        0x5800_00b0,    // ldr x16, appel
        0xd63f_0200,    // blr x16
        u32::from_le_bytes(origine.try_into().unwrap()),
        0x5800_0090, // ldr x16, retour
        0xd61f_0200, // br x16
    ] {
        c.extend_from_slice(&m.to_le_bytes());
    }
    c.extend_from_slice(&appel.to_le_bytes());
    c.extend_from_slice(&retour.to_le_bytes());
    c
}

/// Le saut qui remplace l'instruction en `site`, s'il est à portée.
fn saut(x86: bool, site: usize, relais: usize, long: usize) -> Option<Vec<u8>> {
    if !x86 {
        return patch::branche(site, relais).map(|b| b.to_vec());
    }
    let mut c = patch::rel32_x86(0xe9, site, relais)?.to_vec();
    c.resize(long, 0x90);
    Some(c)
}

// ------------------------------------------------------------------ installation

/// `verifie` : ce que [`verifier`] a rendu sur le code d'origine. À poser après `loyaute`.
pub unsafe fn installer(slide: isize, verifie: Result<(), String>) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        log("in-place creation: not installed (actif=off)");
        return Ok(());
    }
    verifie.map_err(|e| format!("{e}, not installed"))?;
    let on = enabled(&cfg);
    let e = &EXE;
    let at = |a: usize| image(a, slide);
    let site = at(e.decision);
    if std::slice::from_raw_parts(site as *const u8, e.origine.len()) != e.origine {
        return Err(format!("unexpected bytes at {:#x}, not installed", e.decision));
    }
    let code = relais_decision(EST_X86, e.origine, au_choix as *const () as u64, (site + e.origine.len()) as u64);
    let relais = patch::executable_near(&code, site, if EST_X86 { 1 << 30 } else { 120 << 20 })?;
    let saut = saut(EST_X86, site, relais, e.origine.len()).ok_or("decision relay out of range, not installed")?;
    HANDLER_FN.store(at(e.gestionnaire.adresse), Ordering::Relaxed);
    FACTORY_PTR.store(at(e.fabrique), Ordering::Relaxed);
    for (s, g) in FLUX_FNS.iter().zip(e.flux) {
        s.store(at(g.adresse), Ordering::Relaxed);
    }
    LIRE.store(at(e.lire.adresse), Ordering::Relaxed);
    DONNER_CLE.store(at(e.donner_cle.adresse), Ordering::Relaxed);
    DEMANDE.store(at(e.demande.adresse), Ordering::Relaxed);
    // Inerte tant que la case n'est pas remplacée (`FIN` à 0) : un échec ne laisse rien d'autre.
    let methode = patch::write_code(site, &saut).map_err(|e| format!("{e}, not installed"))?;
    if !super::reload::poser_case(at(e.case), gestionnaire as Fn2 as usize) {
        return Err("handler table not writable, not installed".into());
    }
    ACTIVE.store(on, Ordering::Relaxed);
    log(&match on {
        true => format!(
            "in-place creation: objects on one side only are built or removed on the client (macOS {}, handler {:#x}, slot {:#x}, decision {:#x}, {methode})",
            std::env::consts::ARCH,
            e.gestionnaire.adresse,
            e.case,
            e.decision
        ),
        false => "in-place creation: an object on one side only needs a full reload (creation_sur_place=off)".into(),
    });
    // Réglée sur `off` aussi : la loyauté n'a besoin que du détour.
    loyaute::brancher(pret);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::cibles;
    use super::*;

    pub(super) const CPU: [u32; 2] = [0x0100_000c, 0x0100_0007];

    /// `n` octets à l'adresse `a` de la tranche `cpu` du binaire universel `b`.
    pub(super) fn octets(b: &[u8], cpu: u32, a: usize, n: usize) -> Vec<u8> {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let t = (0..be(4)).map(|i| 8 + 20 * i).find(|&o| be(o) as u32 == cpu).map(|o| &b[be(o + 8)..be(o + 8) + be(o + 12)]).unwrap();
        let u32_ = |o: usize| u32::from_le_bytes(t[o..o + 4].try_into().unwrap()) as usize;
        let u64_ = |o: usize| u64::from_le_bytes(t[o..o + 8].try_into().unwrap()) as usize;
        let mut o = 32;
        for _ in 0..u32_(16) {
            if u32_(o) == 0x19 {
                let (vm, fo, fs) = (u64_(o + 24), u64_(o + 40), u64_(o + 48));
                if (vm..vm + fs).contains(&a) {
                    return t[fo + a - vm..fo + a - vm + n].to_vec();
                }
            }
            o += u32_(o + 4);
        }
        panic!("{a:#x} hors des segments");
    }

    /// Chaque fonction a sa taille et son empreinte, et la décision son instruction, dans les deux tranches.
    #[test]
    fn exe_installe() {
        let Some(b) = cibles::binaire("Civ6_Exe_Child") else { return };
        for (cpu, e) in CPU.into_iter().zip([&ARM, &X86]) {
            for g in e.fonctions() {
                assert_eq!(empreinte(&octets(&b, cpu, g.adresse, g.taille), &(0..0)), g.empreinte, "{cpu:#x} {:#x}", g.adresse);
            }
            assert_eq!(octets(&b, cpu, e.decision, e.origine.len()), e.origine);
            assert!((e.gestionnaire.adresse..e.gestionnaire.adresse + e.gestionnaire.taille).contains(&e.decision));
        }
    }

    #[test]
    fn fonctions_de_l_exe_en_paires() {
        let paires: Vec<(&str, usize, usize)> =
            ARM.fonctions().iter().zip(X86.fonctions()).map(|(a, x)| ("creation_sur_place", a.adresse, x.adresse)).collect();
        cibles::verifier("Civ6_Exe_Child", &paires);
    }

    #[test]
    fn relais_de_la_decision() {
        let (appel, retour) = (0x1122_3344_5566_7788u64, 0x99aa_bbcc_ddee_ff00u64);
        let a = relais_decision(false, ARM.origine, appel, retour);
        assert_eq!(a.len(), 40);
        let mot = |i: usize| u32::from_le_bytes(a[4 * i..4 * i + 4].try_into().unwrap());
        // `ldr x16, <étiquette>` : imm19 en mots, depuis l'instruction.
        let lu = |i: usize| {
            assert_eq!(mot(i) & 0xff00_001f, 0x5800_0010);
            let o = 4 * i + 4 * (mot(i) >> 5 & 0x7ffff) as usize;
            u64::from_le_bytes(a[o..o + 8].try_into().unwrap())
        };
        assert_eq!((lu(1), lu(4)), (appel, retour));
        assert_eq!(mot(3).to_le_bytes(), ARM.origine);
        let x = relais_decision(true, X86.origine, appel, retour);
        assert_eq!((&x[..7], &x[22..29]), (X86.origine, X86.origine));
        assert_eq!((x[12..20].to_vec(), x[35..].to_vec()), (appel.to_le_bytes().to_vec(), retour.to_le_bytes().to_vec()));
        assert_eq!(x[29..35], [0xff, 0x25, 0, 0, 0, 0]);
        // Le saut couvre l'instruction, ni plus ni moins.
        assert_eq!(saut(true, 0x1000, 0x2000, 7).unwrap(), [0xe9, 0xfb, 0x0f, 0, 0, 0x90, 0x90]);
        assert_eq!(saut(false, 0x1000, 0x2000, 4).unwrap(), 0x1400_0400u32.to_le_bytes());
    }
}
