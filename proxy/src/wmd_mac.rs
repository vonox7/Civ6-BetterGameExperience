//! Accélération de l'affichage pendant la visualisation d'une frappe WMD, sous macOS : le pendant
//! de `wmd.rs` (voir son en-tête et nuke/README.md). Même réglage `wmd_accel=<facteur>|off` (20 par
//! défaut), mêmes lignes de journal. Tout est posé depuis le proxy de GameCore, l'exe compris (son
//! décalage par dyld), pour garder l'état (frappes en attente, accélération) en un seul endroit.
//!
//! Relevé dans GameCore_XP2 et Civ6_Exe_Child (Civ6 Aspyr 1.4.6) :
//!
//! | | arm64 | x86_64 | Windows |
//! |---|---|---|---|
//! | vidange de la file (poste `0x9ea4c222`) | `0x848ba0` | `0x826ff0` | `1800372f0` |
//! | résultats d'une attaque (aiguillage sur 6 hachages, 22 appels) | `0x36ef88` | `0x35ded0` (+5) | `180156ae0` |
//! | frappe ICBM (cas `0x61c414a2` de l'aiguillage) | `0x3743f4` | `0x363f60` | `180158af0` |
//! | exe : diffusion de CombatVisBegin | `0x10127f67c` | `0x1013130b0` | `1400ebb70` |
//! | exe : diffusion de CombatVisEnd | `0x10127f8c4` | `0x1013132b0` | `1400ebbd0` |
//! | exe : configuration de l'utilisateur, `IsQuickCombat` | `0x1012c7b88`, `0x1012c4730` | `0x101357c70`, `0x101354ef0` | `140114920`, `140115500` |
//! | exe : objet application (global), échelle de temps | `0x10d41b718`, `+0x67cc` | `0x10e239958`, `+0x67cc` | `1412f62c8`, `+0x559c` |
//!
//! Les diffusions sont les fonctions que l'enregistrement des événements (chaînes
//! « SerialEvent::CombatVis* ») range dans la table, derrière une instruction de saut. La closure
//! Lua `UserConfiguration.IsQuickCombat` appelle les deux fonctions de configuration.
//! L'application est allouée sur 0x6bf0 octets puis rangée dans le global ; son constructeur pose
//! (1.0, 1.0) en `+0x67c8`, l'image multiplie son pas par `+0x67cc` (`0x10127c380` en x86_64).
//! En x86_64, l'aiguillage commence par `test rdi, rdi ; je` (relatif) : détour posé juste après,
//! la pile n'y est pas encore touchée. Le membre d'une visualisation est un identifiant de
//! composant de GameCore, `{i16 joueur, u16 type, i32 id}`, comme sous Windows.

#![allow(dead_code)]

use super::journal::log;
use super::{macho, patch};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

struct Fonction {
    adresse: usize,
    taille: usize,
    empreinte: u64,
    /// Décalage du détour dans la fonction.
    entree: usize,
    prologue: usize,
}

const fn f(adresse: usize, taille: usize, empreinte: u64, entree: usize, prologue: usize) -> Fonction {
    Fonction { adresse, taille, empreinte, entree, prologue }
}

struct Jeu {
    vidange: Fonction,
    attaque: Fonction,
    icbm: Fonction,
    vis_debut: Fonction,
    vis_fin: Fonction,
    config: Fonction,
    combat_rapide: Fonction,
    app: usize,
}

const ARM: Jeu = Jeu {
    vidange: f(0x848ba0, 0xfc, 0x5023_fa09_9029_a65a, 0, 16),
    attaque: f(0x36ef88, 0x4b8, 0x3a5b_8117_9549_de3e, 0, 16),
    icbm: f(0x3743f4, 0x2b8, 0xdbef_72be_9d67_d9d0, 0, 16),
    vis_debut: f(0x1_0127_f67c, 0x1d4, 0xc715_d667_0d6b_684a, 0, 16),
    vis_fin: f(0x1_0127_f8c4, 0x1d4, 0x92db_0ed4_8234_b805, 0, 16),
    config: f(0x1_012c_7b88, 0x90, 0x9c50_dd10_0cb6_f838, 0, 0),
    combat_rapide: f(0x1_012c_4730, 0xd4, 0x4588_71b1_f6b0_045e, 0, 0),
    app: 0x1_0d41_b718,
};

const X86: Jeu = Jeu {
    vidange: f(0x826ff0, 0x110, 0xe834_b81a_d76d_2582, 0, 15),
    attaque: f(0x35ded0, 0x420, 0x4744_859f_169f_4eca, 5, 17),
    icbm: f(0x363f60, 0x310, 0xc38a_9d87_6f74_6f50, 0, 20),
    vis_debut: f(0x1_0131_30b0, 0x180, 0x9b0f_282d_6258_5ad1, 0, 17),
    vis_fin: f(0x1_0131_32b0, 0x180, 0x82ab_e430_94ec_c27a, 0, 17),
    config: f(0x1_0135_7c70, 0x90, 0xbc87_ce2c_44a2_bafc, 0, 0),
    combat_rapide: f(0x1_0135_4ef0, 0x90, 0x9017_b967_a60d_94de, 0, 0),
    app: 0x1_0e23_9958,
};

const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };
const ECHELLE: usize = 0x67cc;

const PENDING_MS: f64 = 3000.0;
const MAX_ACCEL_MS: f64 = 5000.0;

static FACTOR: AtomicU32 = AtomicU32::new(0x41a0_0000); // 20.0f32
static GC_BASE: AtomicUsize = AtomicUsize::new(0);
static EXE_SLIDE: AtomicUsize = AtomicUsize::new(0);
static T_VIDANGE: AtomicUsize = AtomicUsize::new(0);
static T_ATTAQUE: AtomicUsize = AtomicUsize::new(0);
static T_ICBM: AtomicUsize = AtomicUsize::new(0);
static T_DEBUT: AtomicUsize = AtomicUsize::new(0);
static T_FIN: AtomicUsize = AtomicUsize::new(0);
/// Fil qui vide la file de GameCore en ce moment, 0 hors vidange.
static DRAIN_TID: AtomicU64 = AtomicU64::new(0);

struct State {
    pending: u32,
    last: Option<Instant>,
    accel: Option<(f32, Instant)>,
}

static STATE: Mutex<State> = Mutex::new(State { pending: 0, last: None, accel: None });

extern "C" {
    fn pthread_self() -> usize;
}

fn fil() -> u64 {
    unsafe { pthread_self() as u64 }
}

/// `wmd_accel=<facteur>|off` (dernière occurrence) : 20 par défaut, 1 sans accélération.
pub fn facteur(cfg: &str) -> f32 {
    match cfg.lines().filter_map(|l| l.trim().strip_prefix("wmd_accel=")).last() {
        None => 20.0,
        Some(v) => v.trim().parse::<f32>().ok().filter(|f| f.is_finite() && *f >= 1.0).unwrap_or(1.0),
    }
}

fn factor() -> f32 {
    f32::from_bits(FACTOR.load(Ordering::Relaxed))
}

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn ms(depuis: Instant) -> f64 {
    depuis.elapsed().as_secs_f64() * 1000.0
}

fn exe(a: usize) -> usize {
    a.wrapping_add(EXE_SLIDE.load(Ordering::Relaxed))
}

unsafe fn quick_combat() -> bool {
    let get: unsafe extern "C" fn() -> usize = std::mem::transmute(exe(JEU.config.adresse));
    let is_quick: unsafe extern "C" fn(usize) -> u32 = std::mem::transmute(exe(JEU.combat_rapide.adresse));
    let cfg = get();
    cfg != 0 && is_quick(cfg) as u8 & 1 != 0
}

unsafe fn timescale() -> Option<*mut f32> {
    let app = *(exe(JEU.app) as *const usize);
    (app != 0).then(|| (app + ECHELLE) as *mut f32)
}

unsafe fn restore_timescale(s: &mut State, why: &str) {
    let Some((from, since)) = s.accel.take() else { return };
    s.last = Some(Instant::now());
    if let Some(p) = timescale() {
        *p = from;
    }
    log(&format!("wmd : échelle rendue à {from} ({why}, {:.0} ms)", ms(since)));
}

unsafe fn expire(s: &mut State) {
    if let Some((_, since)) = s.accel {
        if ms(since) > MAX_ACCEL_MS {
            restore_timescale(s, "délai dépassé");
        }
    }
}

type Fn6 = unsafe extern "C" fn(usize, usize, usize, usize, usize, usize) -> usize;

unsafe extern "C" fn hook_vidange(a: usize, b: usize, c: usize, d: usize, e: usize, g: usize) -> usize {
    let tid = fil();
    let outer = DRAIN_TID.load(Ordering::Relaxed) != tid;
    if outer {
        DRAIN_TID.store(tid, Ordering::Relaxed);
        expire(&mut state());
    }
    let real: Fn6 = std::mem::transmute(T_VIDANGE.load(Ordering::Relaxed));
    let r = real(a, b, c, d, e, g);
    if outer {
        DRAIN_TID.store(0, Ordering::Relaxed);
    }
    r
}

fn on_strike() {
    if DRAIN_TID.load(Ordering::Relaxed) == fil() {
        let mut s = state();
        s.pending += 1;
        s.last = Some(Instant::now());
    }
}

unsafe extern "C" fn hook_icbm(a: usize, b: usize, c: usize, d: usize, e: usize, g: usize) -> usize {
    on_strike();
    let real: Fn6 = std::mem::transmute(T_ICBM.load(Ordering::Relaxed));
    real(a, b, c, d, e, g)
}

unsafe extern "C" fn hook_attaque(a: usize, b: usize, c: usize, d: usize, e: usize, g: usize) -> usize {
    on_strike();
    let real: Fn6 = std::mem::transmute(T_ATTAQUE.load(Ordering::Relaxed));
    real(a, b, c, d, e, g)
}

/// Membres d'une visualisation : 4 identifiants de 8 octets, joueur -1 pour un membre vide.
unsafe fn members(data: usize) -> usize {
    (0..4).filter(|i| *((data + i * 8) as *const i16) != -1).count()
}

unsafe extern "C" fn hook_vis_debut(data: usize, b: usize) {
    {
        let mut s = state();
        expire(&mut s);
        let fresh = s.pending > 0 && s.last.is_some_and(|t| ms(t) < PENDING_MS);
        if !fresh {
            s.pending = 0;
        }
        if fresh && s.accel.is_none() && data != 0 && members(data) == 1 {
            s.pending -= 1;
            match timescale().filter(|_| quick_combat()) {
                Some(p) if *p > 0.05 && *p < 20.0 => {
                    let from = *p;
                    *p = from * factor();
                    s.accel = Some((from, Instant::now()));
                    log(&format!("wmd : visualisation accélérée, échelle {from} → {}", *p));
                }
                Some(p) => log(&format!("wmd : échelle de temps inattendue ({}), pas d'accélération", *p)),
                None => log("wmd : combat rapide désactivé, visualisation à vitesse normale"),
            }
        }
    }
    let real: unsafe extern "C" fn(usize, usize) = std::mem::transmute(T_DEBUT.load(Ordering::Relaxed));
    real(data, b)
}

unsafe extern "C" fn hook_vis_fin(data: usize, b: usize) {
    restore_timescale(&mut state(), "fin de visualisation");
    let real: unsafe extern "C" fn(usize, usize) = std::mem::transmute(T_FIN.load(Ordering::Relaxed));
    real(data, b)
}

/// Nouvelle partie : rien de la précédente ne doit rester accéléré.
pub fn reset() {
    let mut s = state();
    s.pending = 0;
    unsafe { restore_timescale(&mut s, "nouvelle partie") };
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

unsafe fn conforme(at: usize, f: &Fonction) -> Result<(), String> {
    let mut octets = std::slice::from_raw_parts(at as *const u8, f.taille).to_vec();
    if f.adresse == JEU.vidange.adresse {
        super::messages_retenus::rendre_test(&mut octets);
    }
    if fnv(&octets) != f.empreinte {
        return Err(format!("version inattendue ({:#x}), aucun détour", f.adresse));
    }
    Ok(())
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    let k = facteur(cfg);
    FACTOR.store(k.to_bits(), Ordering::Relaxed);
    if k <= 1.0 {
        return Ok("wmd_accel=off, rien n'est posé".into());
    }
    let (_, slide) = macho::executable().ok_or("exécutable principal introuvable")?;
    EXE_SLIDE.store(slide as usize, Ordering::Relaxed);
    let gc = |f: &Fonction| base + f.adresse;
    for f in [&JEU.vidange, &JEU.attaque, &JEU.icbm] {
        conforme(gc(f), f)?;
    }
    for f in [&JEU.vis_debut, &JEU.vis_fin, &JEU.config, &JEU.combat_rapide] {
        conforme(exe(f.adresse), f).map_err(|e| format!("exe : {e}"))?;
    }
    GC_BASE.store(base, Ordering::Relaxed);
    // L'exe d'abord : la fin de visualisation doit pouvoir rendre l'échelle avant qu'une frappe
    // ne puisse l'accélérer.
    let poses: [(usize, &Fonction, usize, &'static AtomicUsize); 5] = [
        (exe(JEU.vis_fin.adresse), &JEU.vis_fin, hook_vis_fin as *const () as usize, &T_FIN),
        (exe(JEU.vis_debut.adresse), &JEU.vis_debut, hook_vis_debut as *const () as usize, &T_DEBUT),
        (gc(&JEU.vidange), &JEU.vidange, hook_vidange as *const () as usize, &T_VIDANGE),
        (gc(&JEU.icbm), &JEU.icbm, hook_icbm as *const () as usize, &T_ICBM),
        (gc(&JEU.attaque), &JEU.attaque, hook_attaque as *const () as usize, &T_ATTAQUE),
    ];
    let mut methode = "";
    for (at, f, hook, tramp) in poses {
        methode = patch::hook_with_trampoline_publie(at + f.entree, f.prologue, hook, tramp)?;
    }
    Ok(format!("détours posés (macOS {}, {methode}), accélération ×{k}", std::env::consts::ARCH))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fichier(nom: &str) -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS").join(nom);
        std::fs::read(p).ok()
    }

    /// Tranche `cpu` d'un binaire universel, et l'adresse → octets par les segments.
    fn octets(b: &[u8], cpu: u32, a: usize, n: usize) -> Vec<u8> {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let t = (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| &b[be(16 + 20 * i)..be(16 + 20 * i) + be(20 + 20 * i)])).unwrap();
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

    #[test]
    fn reglage() {
        assert_eq!(facteur(""), 20.0);
        assert_eq!(facteur("wmd_accel=off"), 1.0);
        assert_eq!(facteur("wmd_accel=8"), 8.0);
    }

    fn verifier(cpu: u32, j: &Jeu, gc: &[u8], exe: &[u8]) {
        for f in [&j.vidange, &j.attaque, &j.icbm] {
            assert_eq!(fnv(&octets(gc, cpu, f.adresse, f.taille)), f.empreinte, "{:#x}", f.adresse);
        }
        for f in [&j.vis_debut, &j.vis_fin, &j.config, &j.combat_rapide] {
            assert_eq!(fnv(&octets(exe, cpu, f.adresse, f.taille)), f.empreinte, "{:#x}", f.adresse);
        }
    }

    #[test]
    fn binaires_arm64() {
        let (Some(gc), Some(exe)) = (fichier("GameCore_XP2.dll"), fichier("Civ6_Exe_Child")) else { return };
        let cpu = 0x0100_000c;
        verifier(cpu, &ARM, &gc, &exe);
        let mot = |b: &[u8], a: usize| u32::from_le_bytes(octets(b, cpu, a, 4).try_into().unwrap());
        // Prologues sans instruction relative (stp / sub sp).
        for (b, f) in [(&gc, &ARM.vidange), (&gc, &ARM.attaque), (&gc, &ARM.icbm), (&exe, &ARM.vis_debut), (&exe, &ARM.vis_fin)] {
            for k in 0..4 {
                let m = mot(b, f.adresse + 4 * k);
                assert!(m >> 22 & 0x1ff == 0x0a6 || m >> 22 & 0x1ff == 0x0a4 || m & 0xff00_03ff == 0xd100_03ff, "{:#x}+{} : {m:#x}", f.adresse, 4 * k);
            }
        }
        // Vidange : poste 0x9ea4c222 ; ICBM : appelé au cas 0x61c414a2 de l'aiguillage.
        assert_eq!((mot(&gc, 0x848c58), mot(&gc, 0x848c5c)), (0x5298_4440, 0x72b3_d480));
        assert_eq!((mot(&gc, 0x36f080), mot(&gc, 0x36f084)), (0x5282_9449, 0x72ac_3889));
        assert_eq!(patch::cible_branche(0x36f0a4, mot(&gc, 0x36f0a4)), Some(ARM.icbm.adresse));
        // Les entrées de la table sautent aux diffusions.
        assert_eq!(patch::cible_branche(0x1_0127_f608, mot(&exe, 0x1_0127_f608)), Some(ARM.vis_debut.adresse));
        assert_eq!(patch::cible_branche(0x1_0127_f850, mot(&exe, 0x1_0127_f850)), Some(ARM.vis_fin.adresse));
        // IsQuickCombat : configuration puis lecture.
        assert_eq!(patch::cible_branche(0x1_012b_bf34, mot(&exe, 0x1_012b_bf34)), Some(ARM.config.adresse));
        assert_eq!(patch::cible_branche(0x1_012b_bf38, mot(&exe, 0x1_012b_bf38)), Some(ARM.combat_rapide.adresse));
        // Constructeur : (1.0, 1.0) en +0x66e0 + 0xe8 = +0x67c8.
        assert_eq!(mot(&exe, 0x1_011d_67e0), 0xa90e_aaa9, "stp x9, x10, [x21, #0xe8]");
    }

    #[test]
    fn binaires_x86_64() {
        let (Some(gc), Some(exe)) = (fichier("GameCore_XP2.dll"), fichier("Civ6_Exe_Child")) else { return };
        let cpu = 0x0100_0007;
        verifier(cpu, &X86, &gc, &exe);
        let push13 = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53];
        let attendu: [(&[u8], &Fonction, &[u8]); 5] = [
            (&gc, &X86.vidange, &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x30]),
            (&gc, &X86.attaque, &[&push13[..], &[0x48, 0x83, 0xec, 0x28][..]].concat()),
            (&gc, &X86.icbm, &[&push13[..], &[0x48, 0x81, 0xec, 0x08, 0x01, 0, 0][..]].concat()),
            (&exe, &X86.vis_debut, &[&push13[..], &[0x48, 0x83, 0xec, 0x18][..]].concat()),
            (&exe, &X86.vis_fin, &[&push13[..], &[0x48, 0x83, 0xec, 0x18][..]].concat()),
        ];
        // L'aiguillage : test rdi, rdi ; je, puis push rbp, mov rbp, rsp…
        assert_eq!(octets(&gc, cpu, X86.attaque.adresse, 6), [0x48, 0x85, 0xff, 0x74, 0x74, 0x55]);
        for (b, f, p) in attendu {
            assert_eq!(f.prologue, p.len());
            assert_eq!(octets(b, cpu, f.adresse + f.entree, p.len()), p, "{:#x}", f.adresse);
        }
        // Pas de l'image : dt × [App + 0x67cc] ; App allouée sur 0x6bf0 puis rangée dans le global.
        assert_eq!(octets(&exe, cpu, 0x1_0127_c3fd, 8), [0xf3, 0x0f, 0x59, 0x83, 0xcc, 0x67, 0, 0]);
        assert_eq!(octets(&exe, cpu, 0x1_0128_fce8, 5), [0xbf, 0xf0, 0x6b, 0, 0]);
        assert_eq!(patch::cible_rel32_x86(0x1_0128_fd08, &octets(&exe, cpu, 0x1_0128_fd08, 5)), Some(0x1_0126_df70));
        let lea = octets(&exe, cpu, 0x1_0128_fd0d, 7);
        assert_eq!(0x1_0128_fd14 + i32::from_le_bytes(lea[3..7].try_into().unwrap()) as usize, X86.app);
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        super::super::cibles::verifier(
            "Civ6_Exe_Child",
            &[("configuration", ARM.config.adresse, X86.config.adresse), ("combat rapide", ARM.combat_rapide.adresse, X86.combat_rapide.adresse)],
        );
    }
}
