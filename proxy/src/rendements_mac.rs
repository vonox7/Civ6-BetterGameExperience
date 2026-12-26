//! Mémoire du rendement d'une case pour un joueur sous macOS : le pendant de `rendements.rs` (voir
//! son en-tête : on ne mémorise que pendant l'attente des tâches de l'IA, une génération neuve par
//! attente, et seulement les vraies cases de la carte). Même mémoire (`rendements_memo.rs`), même
//! réglage `rendements=off|count|verify|fast|quiet` (quiet par défaut), mêmes lignes de journal.
//!
//! Retrouvé dans GameCore_XP2 (Civ6 Aspyr 1.4.6), adresses relatives à l'image :
//! - le rendement d'une case (`18037ec60`) : `0xaf53b4` en arm64, `0xaff580` en x86_64 ; seule
//!   fonction du binaire à demander la clé `0x877b95f0` en dehors de deux autres, deux appelantes
//!   comme sous Windows. Mêmes arguments (objet, case, rendement, joueur, drapeau) ; la carte vient
//!   de `0x82c80c` / `0x808440`, et la case de coordonnées (`case + 0x28`, `+ 0x2a`) de l'entrée
//!   `+0x78` de sa table virtuelle (Windows `+0x50`) ;
//! - l'attente des tâches de l'IA (`1804a16e0`) : `0x6f21ec` / `0x6fc870`, 18 appels directs dans
//!   chaque tranche comme sous Windows. Elle attend le groupe en `this + 0x428` sous le nom
//!   `<Null Job Name>`, baisse le drapeau « IA en cours », puis notifie le moteur (entrée `+0x40`)
//!   si demandé. Drapeaux en `this + 0x2234` (arm64) et `this + 0x2e74` (x86_64) : les deux
//!   compilations rangent l'objet différemment, chacune relue ici dans son code.
//!
//! L'attente est refaite entièrement, comme sous Windows : la génération se ferme avant la
//! notification au moteur, qui peut modifier l'état de jeu. Le drapeau de rendement n'entre dans la
//! clé que s'il vaut 0 ou 1 (l'originale le range sur 32 bits) ; sinon, l'originale répond.
//!
//! Prologues recopiés sans adresse relative : rendement, `sub sp` et trois `stp` (16 octets) en
//! arm64, `push`… et `sub rsp, 0x88` (20 octets) en x86_64 ; attente, deux `stp`, `add x29` et
//! `mov w8` (16 octets), `push`… `add rdi, 0x428` (16 octets). Empreintes des fonctions entières.

// Les relevés de l'autre architecture ne servent qu'aux tests qui lisent le jeu installé.
#![allow(dead_code)]

use super::journal::log;
use super::patch;
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

#[path = "rendements_memo.rs"]
mod memo;
use memo::{key, lookup, store};

struct Fonction {
    adresse: usize,
    taille: usize,
    empreinte: u64,
    prologue: usize,
}

struct Jeu {
    rendement: Fonction,
    attente: Fonction,
    /// () -> carte
    carte: usize,
    /// (groupe, nom, 0) : attente des tâches (souche vers la bibliothèque des tâches)
    attente_taches: usize,
    /// "<Null Job Name>"
    nom_nul: usize,
    /// Pointeur global vers l'objet moteur.
    moteur: usize,
    /// Drapeaux « IA en cours » (octet) et « notifier » (octet suivant) dans l'objet de l'attente.
    drapeaux: usize,
}

const ARM: Jeu = Jeu {
    rendement: Fonction { adresse: 0xaf53b4, taille: 0x105c, empreinte: 0x17e5_9efa_54b2_d6d7, prologue: 16 },
    attente: Fonction { adresse: 0x6f21ec, taille: 0x5c, empreinte: 0x500c_47ae_5937_8c5a, prologue: 16 },
    carte: 0x82c80c,
    attente_taches: 0xfc9e10,
    nom_nul: 0x10df98f,
    moteur: 0x1390228,
    drapeaux: 0x2234,
};

const X86: Jeu = Jeu {
    rendement: Fonction { adresse: 0xaff580, taille: 0x1130, empreinte: 0xd9a2_2d03_4e86_d358, prologue: 20 },
    attente: Fonction { adresse: 0x6fc870, taille: 0x50, empreinte: 0x2455_a94b_fb7f_4108, prologue: 16 },
    carte: 0x808440,
    attente_taches: 0x101a3e7,
    nom_nul: 0x1130005,
    moteur: 0x13dc0c0,
    drapeaux: 0x2e74,
};

const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

/// Groupe de tâches attendu, dans l'objet de l'attente.
const GROUPE: usize = 0x428;
/// Entrée de la table virtuelle de la carte : case de coordonnées (x, y).
const CARTE_CASE: usize = 0x78;
/// Case : coordonnées (i16).
const CASE_X: usize = 0x28;
const CASE_Y: usize = 0x2a;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    Count = 1,
    Verify = 2,
    Fast = 3,
    Quiet = 4,
}

static MODE: AtomicU8 = AtomicU8::new(Mode::Quiet as u8);
static BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMP: AtomicUsize = AtomicUsize::new(0);
static TRAMP_ATTENTE: AtomicUsize = AtomicUsize::new(0);

fn mode() -> Mode {
    match MODE.load(Ordering::Relaxed) {
        1 => Mode::Count,
        2 => Mode::Verify,
        3 => Mode::Fast,
        4 => Mode::Quiet,
        _ => Mode::Off,
    }
}

/// Le réglage `rendements` de `rollover_proxy.cfg` (dernière occurrence ; quiet par défaut).
pub fn mode_du_reglage(cfg: &str) -> Mode {
    match cfg.lines().filter_map(|l| l.trim().strip_prefix("rendements=")).last().map(str::trim) {
        Some("count") => Mode::Count,
        Some("verify") => Mode::Verify,
        Some("fast") => Mode::Fast,
        Some("off") => Mode::Off,
        _ => Mode::Quiet,
    }
}

unsafe fn rd<T: Copy>(addr: usize) -> T {
    std::ptr::read_unaligned(addr as *const T)
}

fn gc(addr: usize) -> usize {
    BASE.load(Ordering::Relaxed) + addr
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

static IN_WAIT: AtomicU32 = AtomicU32::new(0);
static GENERATION: AtomicU32 = AtomicU32::new(1);

/// L'attente des tâches de l'IA, refaite : génération ouverte pendant l'attente seule.
unsafe extern "C" fn hook_wait(this: usize) {
    GENERATION.fetch_add(1, Ordering::AcqRel);
    IN_WAIT.fetch_add(1, Ordering::AcqRel);
    let wait: unsafe extern "C" fn(usize, usize, usize) = std::mem::transmute(gc(JEU.attente_taches));
    wait(this + GROUPE, gc(JEU.nom_nul), 0);
    IN_WAIT.fetch_sub(1, Ordering::AcqRel);
    GENERATION.fetch_add(1, Ordering::AcqRel);
    let drapeaux = this + JEU.drapeaux;
    *(drapeaux as *mut u8) = 0;
    if rd::<u8>(drapeaux + 1) != 0 {
        let moteur = rd::<usize>(gc(JEU.moteur));
        let f: unsafe extern "C" fn(usize) = std::mem::transmute(rd::<usize>(rd::<usize>(moteur) + 0x40));
        f(moteur);
    }
    *((drapeaux + 1) as *mut u8) = 0;
}

/// La case est-elle celle que la carte rend pour ses coordonnées ?
unsafe fn is_map_plot(plot: usize) -> bool {
    let carte: unsafe extern "C" fn() -> usize = std::mem::transmute(gc(JEU.carte));
    let map = carte();
    if map == 0 {
        return false;
    }
    let xy: [i32; 2] = [rd::<i16>(plot + CASE_X) as i32, rd::<i16>(plot + CASE_Y) as i32];
    let get: unsafe extern "C" fn(usize, *const [i32; 2]) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(map) + CARTE_CASE));
    get(map, &xy) == plot
}

/// La clé, si le drapeau (32 bits) vaut 0 ou 1.
fn cle(plot: usize, yield_type: u32, player: u32, flag: u32) -> Option<u64> {
    if flag > 1 {
        return None;
    }
    key(plot, yield_type as usize, player as usize, flag as usize)
}

type YieldFn = unsafe extern "C" fn(usize, usize, u32, u32, u32) -> u32;

unsafe fn original(this: usize, plot: usize, yield_type: u32, player: u32, flag: u32) -> u32 {
    let f: YieldFn = std::mem::transmute(TRAMP.load(Ordering::Relaxed));
    f(this, plot, yield_type, player, flag)
}

static CALLS: AtomicU64 = AtomicU64::new(0);
static IN_WAIT_CALLS: AtomicU64 = AtomicU64::new(0);
static KEYED: AtomicU64 = AtomicU64::new(0);
static HITS: AtomicU64 = AtomicU64::new(0);
static MISMATCHES: AtomicU64 = AtomicU64::new(0);
static NANOS: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicI64 = AtomicI64::new(0);

fn maintenant() -> i64 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_nanos() as i64 + 1
}

fn flush() {
    let calls = CALLS.swap(0, Ordering::Relaxed);
    let in_wait = IN_WAIT_CALLS.swap(0, Ordering::Relaxed);
    let keyed = KEYED.swap(0, Ordering::Relaxed);
    let hits = HITS.swap(0, Ordering::Relaxed);
    let mismatches = MISMATCHES.swap(0, Ordering::Relaxed);
    let nanos = NANOS.swap(0, Ordering::Relaxed);
    if calls > 0 {
        log(&format!(
            "rendements mode={:?} appels={calls} dans_attente={in_wait} cases_carte={keyed} trouves={hits} \
             ecarts={mismatches} ms={:.1}",
            mode(),
            nanos as f64 / 1e6,
        ));
    }
}

unsafe extern "C" fn hook(this: usize, plot: usize, yield_type: u32, player: u32, flag: u32) -> u32 {
    let m = mode();
    let quiet = m == Mode::Quiet;
    let t0 = if quiet { 0 } else { maintenant() };
    if !quiet {
        let last = LAST.swap(t0, Ordering::Relaxed);
        if last != 0 && t0 - last > 1_000_000_000 {
            flush();
        }
        CALLS.fetch_add(1, Ordering::Relaxed);
    }
    let generation = GENERATION.load(Ordering::Acquire);
    let k = if IN_WAIT.load(Ordering::Acquire) == 0 {
        None
    } else {
        if !quiet {
            IN_WAIT_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        cle(plot, yield_type, player, flag).filter(|_| matches!(m, Mode::Fast | Mode::Quiet) || is_map_plot(plot))
    };
    let r = match (m, k) {
        (_, None) => original(this, plot, yield_type, player, flag),
        (Mode::Count, Some(_)) => {
            KEYED.fetch_add(1, Ordering::Relaxed);
            original(this, plot, yield_type, player, flag)
        }
        (Mode::Verify, Some(k)) => {
            KEYED.fetch_add(1, Ordering::Relaxed);
            let o = original(this, plot, yield_type, player, flag);
            match lookup(k, generation) {
                Some(v) => {
                    HITS.fetch_add(1, Ordering::Relaxed);
                    if v != o {
                        MISMATCHES.fetch_add(1, Ordering::Relaxed);
                    }
                }
                None => store(k, generation, o),
            }
            o
        }
        (_, Some(k)) => match lookup(k, generation) {
            Some(v) => {
                if !quiet {
                    KEYED.fetch_add(1, Ordering::Relaxed);
                    HITS.fetch_add(1, Ordering::Relaxed);
                }
                v
            }
            None => {
                let o = original(this, plot, yield_type, player, flag);
                if is_map_plot(plot) {
                    if !quiet {
                        KEYED.fetch_add(1, Ordering::Relaxed);
                    }
                    store(k, generation, o);
                }
                o
            }
        },
    };
    if !quiet {
        NANOS.fetch_add((maintenant() - t0) as u64, Ordering::Relaxed);
    }
    r
}

unsafe fn conforme(base: usize, f: &Fonction) -> Result<(), String> {
    if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
        return Err(format!("version inattendue ({:#x}), aucun détour", f.adresse));
    }
    Ok(())
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    let m = mode_du_reglage(cfg);
    MODE.store(m as u8, Ordering::Relaxed);
    if m == Mode::Off {
        return Ok("rendements=off, rien n'est posé".into());
    }
    conforme(base, &JEU.rendement)?;
    conforme(base, &JEU.attente)?;
    BASE.store(base, Ordering::Relaxed);
    // L'attente d'abord : sans elle, la mémoire ne s'ouvrirait jamais.
    let a = &JEU.attente;
    patch::hook_with_trampoline_publie(base + a.adresse, a.prologue, hook_wait as *const () as usize, &TRAMP_ATTENTE)?;
    let r = &JEU.rendement;
    let methode = patch::hook_with_trampoline_publie(base + r.adresse, r.prologue, hook as *const () as usize, &TRAMP)?;
    Ok(format!("détours posés en {:#x} et {:#x}, mode {m:?} ({methode})", r.adresse, a.adresse))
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
    fn reglage() {
        assert_eq!(mode_du_reglage(""), Mode::Quiet);
        assert_eq!(mode_du_reglage("rendements=verify"), Mode::Verify);
        assert_eq!(mode_du_reglage("rendements=off\nrendements=count\n"), Mode::Count);
        assert_eq!(mode_du_reglage("rendements=off"), Mode::Off);
    }

    #[test]
    fn drapeau_hors_cle() {
        assert!(cle(0x1000, 2, 3, 0).is_some());
        assert_ne!(cle(0x1000, 2, 3, 0), cle(0x1000, 2, 3, 1));
        assert_eq!(cle(0x1000, 2, 3, 2), None, "l'originale lit le drapeau sur 32 bits");
        assert_eq!(cle(0x1000, 2, 3, 0x100), None);
    }

    #[test]
    fn fonctions_du_jeu_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        for f in [&ARM.rendement, &ARM.attente] {
            assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte, "{:#x}", f.adresse);
            for k in 0..f.prologue / 4 {
                let m = mot(f.adresse + 4 * k);
                let relatif = m & 0x9f00_0000 == 0x9000_0000 || m & 0x9f00_0000 == 0x1000_0000 || m & 0x7c00_0000 == 0x1400_0000 || m & 0x3b00_0000 == 0x1800_0000;
                assert!(!relatif, "{:#x} : instruction relative en +{}", f.adresse, 4 * k);
            }
            assert!(f.prologue >= patch::jump(0).len());
        }
        // Rendement : arguments rangés, carte, case de coordonnées par l'entrée +0x78.
        let mots = [
            (0xaf53d4, 0xb900_27e4, "str w4, [sp, #0x24] : drapeau sur 32 bits"),
            (0xaf5414, 0x79c0_5288, "ldrsh w8, [x20, #0x28]"),
            (0xaf5418, 0x79c0_5689, "ldrsh w9, [x20, #0x2a]"),
            (0xaf5424, 0xf940_3d08, "ldr x8, [x8, #0x78]"),
            (0xaf59a8, 0x5292_be01, "mov w1, #0x95f0"),
        ];
        for (a, m, quoi) in mots {
            assert_eq!(mot(a), m, "{quoi}");
        }
        assert_eq!(patch::cible_branche(0xaf53f4, mot(0xaf53f4)), Some(ARM.carte));
        // Attente : groupe, nom, souche, drapeaux, moteur.
        assert_eq!(mot(0x6f21f8), 0x5284_4688, "mov w8, #0x2234");
        assert_eq!(mot(0x6f2200), 0x9110_a000, "add x0, x0, #0x428");
        assert_eq!(patch::cible_branche(0x6f2210, mot(0x6f2210)), Some(ARM.attente_taches));
        let page = |a: usize| {
            let m = mot(a);
            (a & !0xfff) + (((((m >> 5) & 0x7_ffff) << 2 | (m >> 29) & 3) as usize) << 12)
        };
        assert_eq!(page(0x6f2204) + ((mot(0x6f2208) >> 10) & 0xfff) as usize, ARM.nom_nul);
        assert_eq!(page(0x6f2220) + ((mot(0x6f2224) >> 10) & 0xfff) as usize, ARM.moteur);
        assert_eq!(&t[ARM.nom_nul..ARM.nom_nul + 16], b"<Null Job Name>\0");
        // 18 appels directs à l'attente, comme sous Windows ; deux appelantes du rendement.
        const TEXTE: (usize, usize) = (0xcb8, 0xfc93a8);
        // `bl` (0x94…) ou saut terminal `b` (0x14…).
        let appels = |cible: usize, op: u32| {
            (TEXTE.0 / 4..TEXTE.1 / 4).map(|i| 4 * i).filter(|&a| mot(a) & 0xfc00_0000 == op && patch::cible_branche(a, mot(a)) == Some(cible)).count()
        };
        assert_eq!(appels(ARM.attente.adresse, 0x9400_0000), 18);
        assert_eq!(appels(ARM.rendement.adresse, 0x1400_0000), 2, "deux appelantes, par saut terminal");
    }

    #[test]
    fn fonctions_du_jeu_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::spectateurs::tranche_x86_64(&b).expect("tranche x86_64");
        for f in [&X86.rendement, &X86.attente] {
            assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte, "{:#x}", f.adresse);
            assert!(f.prologue >= 14);
        }
        assert_eq!(
            &t[X86.rendement.adresse..X86.rendement.adresse + 20],
            &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0x88, 0, 0, 0]
        );
        assert_eq!(
            &t[X86.attente.adresse..X86.attente.adresse + 16],
            &[0x55, 0x48, 0x89, 0xe5, 0x53, 0x50, 0x48, 0x89, 0xfb, 0x48, 0x81, 0xc7, 0x28, 0x04, 0, 0]
        );
        let rip = |a: usize, n: usize| (a + n) as isize + i32::from_le_bytes(t[a + n - 4..a + n].try_into().unwrap()) as isize;
        assert_eq!(rip(0x6fc880, 7) as usize, X86.nom_nul, "lea rsi, <Null Job Name>");
        assert_eq!(&t[X86.nom_nul..X86.nom_nul + 16], b"<Null Job Name>\0");
        assert_eq!(patch::cible_rel32_x86(0x6fc889, &t[0x6fc889..0x6fc88e]), Some(X86.attente_taches));
        assert_eq!(&t[0x6fc88e..0x6fc895], &[0xc6, 0x83, 0x74, 0x2e, 0, 0, 0], "mov byte [rbx+0x2e74], 0");
        assert_eq!(rip(0x6fc89e, 7) as usize, X86.moteur);
        assert_eq!(&t[0x6fc8ab..0x6fc8ae], &[0xff, 0x50, 0x40], "call [rax+0x40]");
        assert_eq!(&t[0xaff594..0xaff598], &[0x44, 0x89, 0x45, 0x80], "mov [rbp-0x80], r8d : drapeau sur 32 bits");
        assert_eq!(patch::cible_rel32_x86(0xaff5af, &t[0xaff5af..0xaff5b4]), Some(X86.carte));
        assert_eq!(&t[0xaff5c8..0xaff5d2], &[0x41, 0x0f, 0xbf, 0x47, 0x28, 0x41, 0x0f, 0xbf, 0x4f, 0x2a]);
        assert_eq!(&t[0xaff5e2..0xaff5e5], &[0xff, 0x50, 0x78], "call [rax+0x78]");
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        super::super::cibles::verifier("GameCore_XP2.dll", &[("carte", ARM.carte, X86.carte)]);
    }
}
