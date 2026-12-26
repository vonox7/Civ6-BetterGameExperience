//! Rendements d'empire de l'interface rafraîchis après un gouverneur ou un personnage illustre,
//! sous macOS : le pendant de `rendements_empire.rs` (voir son en-tête). Même réglage
//! `ui_rendements=on|off` (on), mêmes lignes de journal. Le joueur local est noté quand une action
//! le concerne ; à la sortie de l'action la plus externe hors d'une passe, ou à la fin de la passe
//! (`coalesce::apres_passe`), on refait pour lui l'instantané des villes et on appelle les quatre
//! gestionnaires de cache de `0xc2f385c0` (culture, foi, sciences, trésor). Lecture seule.
//!
//! Retrouvé dans GameCore_XP2 (Civ6 Aspyr 1.4.6), adresses relatives à l'image :
//!
//! | | arm64 | x86_64 | Windows |
//! |---|---|---|---|
//! | promotion (« Governor Promoted ») | `0x98abb0` | `0x97dc90` | `1802df340` |
//! | retrait (notification « GOVERNOR_IDLE », appelle l'établissement à 0) | `0x98bf8c` | `0x97f040` | `1802df800` |
//! | établissement (« Governor Established ») | `0x709a48` | `0x7133a0` | `180259b10` |
//! | personnage illustre (« Great Person Activated ») | `0xb7bd94` | `0xb8c4b0` | `180655560` |
//! | gestionnaire culture (`0x3afc843a`) | `0x26ac54` | `0x24aad0` | `1800b42e0` |
//! | gestionnaire foi (`0x08618ce6`) | `0x27c014` | `0x25d700` | `1800c0da0` |
//! | gestionnaire sciences (`0x3a22caec`) | `0x2813bc` | `0x263650` | `1800c4b40` |
//! | gestionnaire trésor (`0xcdf04e2f`, ville en `+0x1c`) | `0x2844c0` | `0x266f00` | `1800c6e90` |
//! | partie (global) | `0x1390218` | `0x13dc0b0` | `180b8aa68` |
//!
//! Décalages du Mac : gouverneurs d'un joueur, joueur en `+0x68` (Windows `+0x70`) et son numéro
//! en `+0xe0` (`+0xd8`) ; propriétaire d'une unité en `+0x130` (`+0x128`) ; joueur local en
//! `[[partie + 0x248] + 0x2da8]` (`+0x240`, getter `0x42d27c` arm64, `0x4257e4` x86_64). Le
//! gouverneur garde sa disposition (`+0x10`, `+0x14`, `+0x18`, `+0x34`). Chaque gestionnaire
//! cherché parmi les fonctions qui postent son hachage est le seul à lire le joueur en `+0x18`
//! de l'enregistrement. Le personnage illustre est appelé par table, comme sous Windows.

#![allow(dead_code)]

use super::journal::log;
use super::patch;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

struct Fonction {
    adresse: usize,
    taille: usize,
    empreinte: u64,
    prologue: usize,
}

struct Jeu {
    promotion: Fonction,
    retrait: Fonction,
    etablissement: Fonction,
    illustre: Fonction,
    gestionnaires: [Fonction; 4],
    partie: usize,
}

const ARM: Jeu = Jeu {
    promotion: Fonction { adresse: 0x98abb0, taille: 0x168, empreinte: 0x9ae9_99a6_12d0_9ba5, prologue: 16 },
    retrait: Fonction { adresse: 0x98bf8c, taille: 0x430, empreinte: 0xcb90_e04b_3579_1b00, prologue: 16 },
    etablissement: Fonction { adresse: 0x709a48, taille: 0x308, empreinte: 0x59ec_f43a_d298_51fe, prologue: 16 },
    illustre: Fonction { adresse: 0xb7bd94, taille: 0x32c, empreinte: 0xca66_754a_12ab_09e3, prologue: 16 },
    gestionnaires: [
        Fonction { adresse: 0x26ac54, taille: 0xbc, empreinte: 0x3b6f_bd11_055d_8c60, prologue: 0 },
        Fonction { adresse: 0x27c014, taille: 0xa4, empreinte: 0x878d_0491_df3a_dbf2, prologue: 0 },
        Fonction { adresse: 0x2813bc, taille: 0x84, empreinte: 0x9fee_1610_7afd_6cc1, prologue: 0 },
        Fonction { adresse: 0x2844c0, taille: 0x98, empreinte: 0xe268_c21a_0d4a_5031, prologue: 0 },
    ],
    partie: 0x1390218,
};

const X86: Jeu = Jeu {
    promotion: Fonction { adresse: 0x97dc90, taille: 0x150, empreinte: 0xdf2b_dc40_96e8_14c8, prologue: 14 },
    retrait: Fonction { adresse: 0x97f040, taille: 0x510, empreinte: 0xe431_2d82_1333_fbf1, prologue: 20 },
    etablissement: Fonction { adresse: 0x7133a0, taille: 0x370, empreinte: 0xabd5_c568_33e4_0d7b, prologue: 16 },
    illustre: Fonction { adresse: 0xb8c4b0, taille: 0x340, empreinte: 0x70ae_a077_d249_889a, prologue: 17 },
    gestionnaires: [
        Fonction { adresse: 0x24aad0, taille: 0xa0, empreinte: 0x8331_0298_5058_7928, prologue: 0 },
        Fonction { adresse: 0x25d700, taille: 0x90, empreinte: 0x7342_4cf9_4c72_f782, prologue: 0 },
        Fonction { adresse: 0x263650, taille: 0x70, empreinte: 0xbeeb_8a3f_7d96_8178, prologue: 0 },
        Fonction { adresse: 0x266f00, taille: 0x80, empreinte: 0xd0ce_33b0_52f7_e360, prologue: 0 },
    ],
    partie: 0x13dc0b0,
};

const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

/// L'événement d'un changement de citoyen, que les gestionnaires repassent à l'interface.
const EVENT: usize = 0xc2f3_85c0;

static BASE: AtomicUsize = AtomicUsize::new(0);
static POSE: AtomicBool = AtomicBool::new(false);
static T_PROMOTION: AtomicUsize = AtomicUsize::new(0);
static T_RETRAIT: AtomicUsize = AtomicUsize::new(0);
static T_ETABLISSEMENT: AtomicUsize = AtomicUsize::new(0);
static T_ILLUSTRE: AtomicUsize = AtomicUsize::new(0);
static PENDING: AtomicU64 = AtomicU64::new(0);
static LOGGED: AtomicU32 = AtomicU32::new(0);
static ACTION_DEPTH: AtomicU32 = AtomicU32::new(0);

/// `ui_rendements=on|off` (dernière occurrence), on par défaut.
pub fn demande(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("ui_rendements=")).last().map_or(true, |v| v.trim() != "off")
}

/// Nouvelle partie : rien à rafraîchir, journal remis à zéro.
pub fn reset() {
    PENDING.store(0, Ordering::Relaxed);
    ACTION_DEPTH.store(0, Ordering::Relaxed);
    LOGGED.store(0, Ordering::Relaxed);
}

unsafe fn joueur_local() -> i32 {
    let partie = *((BASE.load(Ordering::Relaxed) + JEU.partie) as *const usize);
    if partie == 0 {
        return -1;
    }
    let p = *((partie + 0x248) as *const usize);
    if p == 0 { -1 } else { *((p + 0x2da8) as *const i32) }
}

unsafe fn mark(player: i32, cause: &str) {
    if (0..64).contains(&player) && player == joueur_local() {
        PENDING.fetch_or(1 << player, Ordering::Relaxed);
        if LOGGED.load(Ordering::Relaxed) < 10 {
            let when = if super::coalesce::in_step() { "fin de passe" } else { "fin de l'action" };
            log(&format!("rendements d'empire : {cause} du joueur {player}, rafraîchi en {when}"));
        }
    }
}

fn enter() {
    ACTION_DEPTH.fetch_add(1, Ordering::Relaxed);
}

unsafe fn leave() {
    if ACTION_DEPTH.fetch_sub(1, Ordering::Relaxed) == 1 && !super::coalesce::in_step() {
        after_step();
    }
}

/// Joueur des gouverneurs d'un joueur : joueur en +0x68, son numéro en +0xe0.
unsafe fn governors_player(governors: usize) -> i32 {
    let player = *((governors + 0x68) as *const usize);
    if player == 0 { -1 } else { *((player + 0xe0) as *const i32) }
}

unsafe extern "C" fn hook_promotion(governors: usize, governor: usize, promotion: usize) -> usize {
    let f: unsafe extern "C" fn(usize, usize, usize) -> usize = std::mem::transmute(T_PROMOTION.load(Ordering::Relaxed));
    enter();
    let r = f(governors, governor, promotion);
    if r as u8 & 1 != 0 {
        mark(governors_player(governors), "promotion de gouverneur");
    }
    leave();
    r
}

unsafe extern "C" fn hook_retrait(governors: usize, governor: usize, silent: usize, flag: usize) {
    let f: unsafe extern "C" fn(usize, usize, usize, usize) = std::mem::transmute(T_RETRAIT.load(Ordering::Relaxed));
    enter();
    f(governors, governor, silent, flag);
    mark(governors_player(governors), "retrait de gouverneur");
    leave();
}

unsafe extern "C" fn hook_etablissement(governor: usize, established: usize) {
    let f: unsafe extern "C" fn(usize, usize) = std::mem::transmute(T_ETABLISSEMENT.load(Ordering::Relaxed));
    enter();
    f(governor, established);
    if governor != 0 {
        mark(*((governor + 0x18) as *const i32), "établissement de gouverneur");
    }
    leave();
}

unsafe extern "C" fn hook_illustre(a: usize, unit: usize, c: usize, d: usize) -> usize {
    let f: unsafe extern "C" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_ILLUSTRE.load(Ordering::Relaxed));
    // Propriétaire en +0x130, lu avant l'appel (l'unité peut être consommée).
    let player = if unit == 0 { -1 } else { *((unit + 0x130) as *const i32) };
    enter();
    let r = f(a, unit, c, d);
    mark(player, "personnage illustre");
    leave();
    r
}

/// Enregistrement d'événement, comme sous Windows : les gestionnaires n'y lisent que le joueur
/// (`+0x18`) et la ville (`+0x1c`, seulement comparée à -1).
fn record(player: i32) -> [u8; 0x60] {
    let mut r = [0u8; 0x60];
    r[..8].copy_from_slice(&0x6447_c33du64.to_le_bytes());
    for (i, kind) in [1i16, 1, 2, 2, 3, 3, 0, 0].iter().enumerate() {
        let at = 8 + i * 8;
        r[at..at + 2].copy_from_slice(&(-1i16).to_le_bytes());
        r[at + 2..at + 4].copy_from_slice(&kind.to_le_bytes());
        r[at + 4..at + 8].copy_from_slice(&(-1i32).to_le_bytes());
    }
    r[0x18..0x1a].copy_from_slice(&(player as i16).to_le_bytes());
    r[0x1c..0x20].copy_from_slice(&0i32.to_le_bytes());
    r
}

/// Sur le thread de GameCore, une fois les actions appliquées : rafraîchit les joueurs notés.
pub unsafe fn after_step() {
    let mut pending = PENDING.swap(0, Ordering::Relaxed);
    if pending == 0 || !POSE.load(Ordering::Relaxed) {
        return;
    }
    let base = BASE.load(Ordering::Relaxed);
    while pending != 0 {
        let player = pending.trailing_zeros() as i32;
        pending &= pending - 1;
        // Par l'instantané des villes, détourné ou non par `coalesce` : hors portée, aussitôt.
        super::coalesce::villes(base, EVENT, player as u32);
        let rec = record(player);
        for h in &JEU.gestionnaires {
            let f: unsafe extern "C" fn(usize, *const u8) = std::mem::transmute(base + h.adresse);
            f(EVENT, rec.as_ptr());
        }
        if LOGGED.fetch_add(1, Ordering::Relaxed) < 10 {
            log(&format!("rendements d'empire : instantanés refaits pour le joueur {player}"));
        }
    }
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

unsafe fn conforme(base: usize, f: &Fonction) -> Result<(), String> {
    if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
        return Err(format!("version inattendue ({:#x}), aucun détour", f.adresse));
    }
    Ok(())
}

/// Pose les détours. `coalesce` doit avoir détourné la passe (`coalesce::installer(.., true)`).
pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    if !demande(cfg) {
        return Ok("ui_rendements=off, rien n'est posé".into());
    }
    let actions = [&JEU.promotion, &JEU.retrait, &JEU.etablissement, &JEU.illustre];
    for f in actions.iter().copied().chain(JEU.gestionnaires.iter()) {
        conforme(base, f)?;
    }
    BASE.store(base, Ordering::Relaxed);
    super::coalesce::apres_passe(after_step);
    let crochets: [(&Fonction, usize, &'static AtomicUsize); 4] = [
        (&JEU.promotion, hook_promotion as *const () as usize, &T_PROMOTION),
        (&JEU.retrait, hook_retrait as *const () as usize, &T_RETRAIT),
        (&JEU.etablissement, hook_etablissement as *const () as usize, &T_ETABLISSEMENT),
        (&JEU.illustre, hook_illustre as *const () as usize, &T_ILLUSTRE),
    ];
    let mut methode = "";
    for (f, hook, tramp) in crochets {
        methode = patch::hook_with_trampoline_publie(base + f.adresse, f.prologue, hook, tramp)?;
        POSE.store(true, Ordering::Relaxed);
    }
    Ok(format!("détours posés (gouverneurs, personnages illustres) ({methode})"))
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

    #[test]
    fn enregistrement() {
        let r = record(6);
        assert_eq!(i16::from_le_bytes([r[0x18], r[0x19]]), 6);
        assert_ne!(i32::from_le_bytes(r[0x1c..0x20].try_into().unwrap()), -1, "le trésor exige une ville");
    }

    #[test]
    fn reglage() {
        assert!(demande(""));
        assert!(!demande("ui_rendements=off"));
        assert!(demande("ui_rendements=off\nui_rendements=on"));
    }

    fn verifier(t: &[u8], j: &Jeu) {
        for f in [&j.promotion, &j.retrait, &j.etablissement, &j.illustre].into_iter().chain(j.gestionnaires.iter()) {
            assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte, "{:#x}", f.adresse);
        }
    }

    #[test]
    fn fonctions_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        verifier(&t, &ARM);
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        for f in [&ARM.promotion, &ARM.retrait, &ARM.etablissement, &ARM.illustre] {
            for k in 0..f.prologue / 4 {
                let m = mot(f.adresse + 4 * k);
                let relatif = m & 0x1f00_0000 == 0x1000_0000 || m & 0x7c00_0000 == 0x1400_0000 || m & 0x3b00_0000 == 0x1800_0000 || m & 0x7e00_0000 == 0x3400_0000 || m & 0x7e00_0000 == 0x3600_0000 || m & 0xff00_0010 == 0x5400_0000;
                assert!(!relatif, "{:#x} +{}", f.adresse, 4 * k);
            }
        }
        // Le retrait commence par établissement(gouverneur, 0).
        assert_eq!(patch::cible_branche(0x98bfc0, mot(0x98bfc0)), Some(ARM.etablissement.adresse));
        // Gouverneurs : joueur en +0x68, numéro en +0xe0 ; unité : propriétaire en +0x130.
        assert_eq!(mot(0x98ac8c), 0xf940_3688, "ldr x8, [x20, #0x68]");
        assert_eq!(mot(0x98ac90), 0xb940_e101, "ldr w1, [x8, #0xe0]");
        assert_eq!(mot(0xb7bdc8), 0xb941_3280, "ldr w0, [x20, #0x130]");
        // Joueur local : [[partie + 0x248] + 0x2da8].
        assert_eq!((mot(0x42d27c), mot(0x42d280)), (0xf941_2408, 0xb96d_a900));
        // Gestionnaires : joueur en +0x18 (ldrsh).
        for (f, at) in ARM.gestionnaires.iter().zip([0x26ac94, 0x27c048, 0x2813fc, 0x2844f4]) {
            assert!(at > f.adresse && at < f.adresse + f.taille);
            assert_eq!(mot(at) & 0xffbf_fc00, 0x7980_3000, "ldrsh [.., #0x18] en {at:#x}");
        }
    }

    #[test]
    fn fonctions_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::spectateurs::tranche_x86_64(&b).expect("tranche x86_64");
        verifier(&t, &X86);
        let pousse13 = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53];
        assert_eq!(&t[0x97dc90..0x97dc9e], &[&pousse13[..], &[0x50]].concat()[..]);
        assert_eq!(&t[0x97f040..0x97f054], &[&pousse13[..], &[0x48, 0x81, 0xec, 0xd8, 0x03, 0, 0]].concat()[..]);
        assert_eq!(&t[0x7133a0..0x7133b0], &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x81, 0xec, 0x18, 0x03, 0, 0]);
        assert_eq!(&t[0xb8c4b0..0xb8c4c1], &[&pousse13[..], &[0x48, 0x83, 0xec, 0x48]].concat()[..]);
        assert_eq!(patch::cible_rel32_x86(0x97f066, &t[0x97f066..0x97f06b]), Some(X86.etablissement.adresse));
        // Joueur local : mov rax, [rdi+0x248] ; mov eax, [rax+0x2da8].
        assert_eq!(&t[0x4257e4..0x4257f1], &[0x48, 0x8b, 0x87, 0x48, 0x02, 0, 0, 0x8b, 0x80, 0xa8, 0x2d, 0, 0]);
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        let paires: Vec<_> = ARM.gestionnaires.iter().zip(&X86.gestionnaires).map(|(a, x)| ("gestionnaire", a.adresse, x.adresse)).collect();
        super::super::cibles::verifier("GameCore_XP2.dll", &paires);
    }
}
