//! Cache des hachages d'archives de l'hôte au contrôle de synchro, sous macOS : le pendant de
//! cache_synchro.rs (voir son en-tête : ce qui est gardé, quand une valeur sert, les générations).
//! Mêmes règles (cache_synchro_regle.rs), même réglage (`cache_synchro=on|verify|off`), mêmes
//! lignes de journal. Les messages exécutés par GameCore sont comptés par le proxy de GameCore
//! (proxy/src/executions_mac.rs), qui lit ici `BgdMessagesGameCore` et `BgdSuiviMessages` par
//! `dlsym` : sans lui, aucune valeur gardée ne sert.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`) :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | hachage d'une archive (`calculateDataHash` en `+0x40` de chaque variable, 2 appelants) | `0x1015fcfa8` (`0x1d8` octets) | `0x1016ecee0` (`0x2e0`) |
//! | son appel par le gestionnaire de l'hôte (macos_sync_notes.rs) | `0x100bdbd84` | `0x100c885ee` |
//! | table du gestionnaire : inscription, désinscription (+8), début du contrôle (+0x18) | `0x101b11cd8` | `0x101c4cac8` |
//! | inscription, désinscription, `StartGameSyncCheck` | `0x100bd584c`, `0x100bd64a4`, `0x100bd6d64` | `0x100c80d60`, `0x100c81c40`, `0x100c826e0` |
//!
//! Au site de l'appel, comme sous Windows : l'archive est `[noeud + 8]`, sa clé `[noeud]`, le
//! hachage annoncé par le client `[vérification + 8]` (noeud `x26`/`rbx`, vérification
//! `x27`/`r13`). Le relais charge ces deux derniers dans les 2ᵉ et 3ᵉ arguments puis saute au
//! crochet. Les entrées de la table pointent vers un relais qui augmente un compteur puis saute à
//! la fonction du jeu, sans toucher aux arguments (`x16`, `x17` en arm64, `r11` en x86_64).

use super::journal::log;
use super::options::lire;
use super::salon_texte::actif_off;
use super::{macho, patch};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

#[path = "cache_synchro_regle.rs"]
mod regle;
pub use regle::Generation;
use regle::{mode, Cache, Mode, Stats};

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

struct Exe {
    hachage: Fonction,
    appel: usize,
    /// Le gestionnaire de l'hôte, qui contient l'appel (celui de macos_sync_notes.rs).
    gestionnaire: Fonction,
    table: usize,
    /// Inscription, désinscription, début du contrôle.
    fonctions: [Fonction; 3],
}

const ARM: Exe = Exe {
    hachage: f(0x1_015f_cfa8, 0x1d8, 0x6555_b708_18a9_180a),
    appel: 0x1_00bd_bd84,
    gestionnaire: f(0x1_00bd_bbbc, 0x1350, 0x8c10_8a41_97c5_f1e1),
    table: 0x1_01b1_1cd8,
    fonctions: [f(0x1_00bd_584c, 0, 0), f(0x1_00bd_64a4, 0, 0), f(0x1_00bd_6d64, 0, 0)],
};

const X86: Exe = Exe {
    hachage: f(0x1_016e_cee0, 0x2e0, 0x2a2c_0fd5_7344_5192),
    appel: 0x1_00c8_85ee,
    gestionnaire: f(0x1_00c8_8270, 0x1780, 0x1c9c_88ef_cc8b_eca5),
    table: 0x1_01c4_cac8,
    fonctions: [f(0x1_00c8_0d60, 0, 0), f(0x1_00c8_1c40, 0, 0), f(0x1_00c8_26e0, 0, 0)],
};

const EXE: Exe = if EST_X86 { X86 } else { ARM };
/// Places dans la table, depuis l'inscription.
const CASES: [usize; 3] = [0, 0x8, 0x18];

// ---- générations

static ROUNDS: AtomicU64 = AtomicU64::new(0);
static ARCHIVES: AtomicU64 = AtomicU64::new(0);
static MESSAGES: AtomicU64 = AtomicU64::new(0);
static TRACKED: AtomicBool = AtomicBool::new(false);
/// Relais de la table du gestionnaire en place : les générations sont suivies.
static POSE: AtomicBool = AtomicBool::new(false);

/// Inscriptions et désinscriptions d'archives comptées, ou `None` tant que les relais de la table du
/// gestionnaire ne sont pas en place : `index_synchro` reconstruit l'index des archives de l'hôte
/// quand ce nombre change.
pub fn inscriptions() -> Option<u64> {
    POSE.load(Ordering::SeqCst).then(|| ARCHIVES.load(Ordering::SeqCst))
}

/// Lu par le proxy de GameCore (executions_mac.rs) : le compteur des messages exécutés.
#[no_mangle]
pub extern "C" fn BgdMessagesGameCore() -> *const AtomicU64 {
    &MESSAGES
}

/// Appelé par le proxy de GameCore : 1 une fois ses détours posés, 0 s'il les retire.
#[no_mangle]
pub extern "C" fn BgdSuiviMessages(on: u32) {
    TRACKED.store(on != 0, Ordering::SeqCst);
    MESSAGES.fetch_add(1, Ordering::SeqCst);
}

fn generation() -> Generation {
    (ROUNDS.load(Ordering::SeqCst), ARCHIVES.load(Ordering::SeqCst), MESSAGES.load(Ordering::SeqCst))
}

/// La génération en cours, quand elle est suivie (détours en place, messages de GameCore comptés) :
/// deux lectures égales encadrent un état des archives inchangé (macos_synchro_compacte.rs).
pub fn generation_suivie() -> Option<Generation> {
    (POSE.load(Ordering::SeqCst) && TRACKED.load(Ordering::SeqCst)).then(generation)
}

// ---- cache

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
static HACHAGE: AtomicUsize = AtomicUsize::new(0);
static MODE: AtomicU32 = AtomicU32::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 2000;

fn log_limited(msg: &str) {
    let n = LOGS.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LOGS {
        log(msg);
    } else if n == MAX_LOGS {
        log("sync hash cache: log limit reached");
    }
}

fn avec_cache<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Cache::default))
}

fn bilan(r: Option<(Stats, String)>) {
    if let Some((s, why)) = r {
        let verify = if MODE.load(Ordering::Relaxed) == Mode::Verify as u32 {
            format!(", verify: {} checked, {} differed", s.checked, s.differed)
        } else {
            String::new()
        };
        log_limited(&format!("sync hash cache: {} reused, {} computed{verify}; closed by {why}", s.reused, s.computed));
    }
}

/// Remplace l'appel du gestionnaire de l'hôte au hachage d'une archive (cache_synchro.rs,
/// `hash_hook`, même logique).
unsafe extern "C-unwind" fn crochet(archive: usize, client: u32, cle: u64) -> u32 {
    let orig: unsafe extern "C-unwind" fn(usize) -> u32 = std::mem::transmute(HACHAGE.load(Ordering::Relaxed));
    if !TRACKED.load(Ordering::SeqCst) || archive == 0 {
        return orig(archive);
    }
    let verify = MODE.load(Ordering::Relaxed) == Mode::Verify as u32;
    let now = generation();
    let (garde, close) = avec_cache(|c| {
        let close = c.roll(now);
        let garde = c.get(cle, archive, client);
        if garde.is_some() {
            if verify {
                c.stats.checked += 1;
            } else {
                c.stats.reused += 1;
            }
        }
        (garde, close)
    });
    bilan(close);
    if let (Some(h), false) = (garde, verify) {
        return h;
    }
    let frais = orig(archive);
    match garde {
        Some(h) if h != frais && generation() == now => {
            avec_cache(|c| c.stats.differed += 1);
            log_limited(&format!("sync hash cache: verify: archive {cle:#x} kept {h:#x}, computed {frais:#x}"));
        }
        Some(_) => {}
        None => avec_cache(|c| {
            c.stats.computed += 1;
            c.put(now, cle, archive, frais);
        }),
    }
    frais
}

// ---- relais

/// Relais d'une entrée de la table : le compteur augmenté, puis la fonction du jeu.
fn relais_compteur(compteur: &'static AtomicU64, cible: usize) -> Vec<u8> {
    let c = compteur as *const AtomicU64 as u64;
    if EST_X86 {
        // mov r11, compteur ; lock inc qword [r11] ; jmp [rip+0] ; cible
        let mut v = vec![0x49, 0xbb];
        v.extend_from_slice(&c.to_le_bytes());
        v.extend_from_slice(&[0xf0, 0x49, 0xff, 0x03, 0xff, 0x25, 0, 0, 0, 0]);
        v.extend_from_slice(&(cible as u64).to_le_bytes());
        v
    } else {
        // ldr x16, #24 ; mov x17, #1 ; ldaddal x17, x17, [x16] ; ldr x16, #20 ; br x16 ; nop ;
        // compteur ; cible
        let mut v: Vec<u8> = [0x5800_00d0u32, 0xd280_0031, 0xf8f1_0211, 0x5800_00b0, 0xd61f_0200, 0xd503_201f].iter().flat_map(|m| m.to_le_bytes()).collect();
        v.extend_from_slice(&c.to_le_bytes());
        v.extend_from_slice(&(cible as u64).to_le_bytes());
        v
    }
}

/// Relais de l'appel du hachage : le hachage annoncé et la clé en 2ᵉ et 3ᵉ arguments, puis le
/// crochet.
fn relais_hachage(crochet: usize) -> Vec<u8> {
    if EST_X86 {
        // mov esi, [r13+8] ; mov rdx, [rbx] ; jmp [rip+0] ; crochet
        let mut v = vec![0x41, 0x8b, 0x75, 0x08, 0x48, 0x8b, 0x13, 0xff, 0x25, 0, 0, 0, 0];
        v.extend_from_slice(&(crochet as u64).to_le_bytes());
        v
    } else {
        // ldr w1, [x27, #8] ; ldr x2, [x26]
        patch::relais(&[0xb940_0b61, 0xf940_0342], crochet)
    }
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

unsafe fn rd<T: Copy>(a: usize) -> T {
    std::ptr::read_unaligned(a as *const T)
}

/// L'appel en `at` vise-t-il `cible` ?
unsafe fn vise(at: usize, cible: usize) -> bool {
    if EST_X86 {
        rd::<u8>(at) == 0xe8 && patch::cible_rel32_x86(at, std::slice::from_raw_parts(at as *const u8, 5)) == Some(cible)
    } else {
        let m = rd::<u32>(at);
        m >> 26 == 0x25 && patch::cible_branche(at, m) == Some(cible)
    }
}

fn appel(at: usize, vers: usize) -> Option<Vec<u8>> {
    if EST_X86 {
        patch::rel32_x86(0xe8, at, vers).map(|b| b.to_vec())
    } else {
        patch::branche(at, vers).map(|b| (u32::from_le_bytes(b) | 0x8000_0000).to_le_bytes().to_vec())
    }
}

/// Avant macos_sync_notes.rs, qui détourne l'entrée du même gestionnaire (pas l'appel).
pub unsafe fn installer(_mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        log("sync hash cache: not installed (actif=off)");
        return Ok(());
    }
    let m = mode(&cfg);
    if m == Mode::Off {
        log("sync hash cache: turned off (cache_synchro=off)");
        return Ok(());
    }
    let image = |a: usize| (a as isize + slide) as usize;
    let e = &EXE;
    for g in [&e.hachage, &e.gestionnaire] {
        if fnv(std::slice::from_raw_parts(image(g.adresse) as *const u8, g.taille)) != g.empreinte {
            return Err(format!("unknown exe (function at {:#x}), not installed", g.adresse));
        }
    }
    if !vise(image(e.appel), image(e.hachage.adresse)) {
        return Err(format!("unexpected call at {:#x}, not installed", e.appel));
    }
    let cases = CASES.map(|c| image(e.table + c));
    for (case, g) in cases.iter().zip(&e.fonctions) {
        if rd::<usize>(*case) != image(g.adresse) {
            return Err(format!("manager table entry {case:#x} unexpected, not installed"));
        }
    }
    let portee = if EST_X86 { 1 << 30 } else { 120 << 20 };
    let page = patch::executable_near(&relais_hachage(crochet as *const () as usize), image(e.appel), portee)?;
    let code = appel(image(e.appel), page).ok_or("relay out of range, not installed")?;
    let compteurs: [&'static AtomicU64; 3] = [&ARCHIVES, &ARCHIVES, &ROUNDS];
    let mut relais = [0usize; 3];
    for k in 0..3 {
        relais[k] = patch::executable_near(&relais_compteur(compteurs[k], image(e.fonctions[k].adresse)), image(e.table), portee)?;
    }
    MODE.store(m as u32, Ordering::Relaxed);
    HACHAGE.store(image(e.hachage.adresse), Ordering::Relaxed);
    for k in 0..3 {
        if !super::reload::poser_case(cases[k], relais[k]) {
            for j in 0..k {
                super::reload::poser_case(cases[j], image(e.fonctions[j].adresse));
            }
            return Err("manager table not writable, not installed".into());
        }
    }
    POSE.store(true, Ordering::SeqCst);
    let methode = patch::write_code(image(e.appel), &code)?;
    log(&format!(
        "sync hash cache: installed, mode {m:?} (macOS {}, hash call {:#x} -> {:#x}, manager table {:#x}, {methode})",
        std::env::consts::ARCH,
        e.appel,
        e.hachage.adresse,
        e.table
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child");
        std::fs::read(p).ok()
    }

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
    fn exe_des_deux_architectures() {
        let Some(b) = exe() else { return };
        for (cpu, e) in [(0x0100_000cu32, &ARM), (0x0100_0007, &X86)] {
            for g in [&e.hachage, &e.gestionnaire] {
                assert_eq!(fnv(&octets(&b, cpu, g.adresse, g.taille)), g.empreinte, "{cpu:#x} {:#x}", g.adresse);
            }
            assert!((e.gestionnaire.adresse..e.gestionnaire.adresse + e.gestionnaire.taille).contains(&e.appel));
            let cible = if cpu == 0x0100_0007 {
                patch::cible_rel32_x86(e.appel, &octets(&b, cpu, e.appel, 5))
            } else {
                patch::cible_branche(e.appel, u32::from_le_bytes(octets(&b, cpu, e.appel, 4).try_into().unwrap()))
            };
            assert_eq!(cible, Some(e.hachage.adresse), "{cpu:#x}");
            for (c, g) in CASES.iter().zip(&e.fonctions) {
                assert_eq!(u64::from_le_bytes(octets(&b, cpu, e.table + c, 8).try_into().unwrap()) as usize, g.adresse, "{cpu:#x} +{c:#x}");
            }
        }
        // Avant et après l'appel, arm64 : `ldr x0, [x26, #8]` ; `ldr w8, [x27, #8]` (hachage
        // annoncé). La clé : `ldp x4, x5, [x26]` à l'ajout d'une réparation.
        let mot = |a: usize| u32::from_le_bytes(octets(&b, 0x0100_000c, a, 4).try_into().unwrap());
        assert_eq!(mot(0x1_00bd_bd80), 0xf940_0740);
        assert_eq!(mot(0x1_00bd_bd8c), 0xb940_0b68);
        assert_eq!(mot(0x1_00bd_c59c), 0xa940_1744, "ldp x4, x5, [x26]");
        // x86_64 : `mov rdi, [rbx+8]` ; `cmp [r13+8], r12d` ; `mov r8, [rbx]` (clé).
        assert_eq!(octets(&b, 0x0100_0007, 0x1_00c8_85ea, 4), [0x48, 0x8b, 0x7b, 0x08]);
        assert_eq!(octets(&b, 0x0100_0007, 0x1_00c8_85fa, 4), [0x45, 0x39, 0x65, 0x08]);
        assert_eq!(octets(&b, 0x0100_0007, 0x1_00c8_8e91, 3), [0x4c, 0x8b, 0x03]);
        // Les chaînes qui désignent les trois fonctions de la table.
        for t in [&b"Attempted to register an autoarchive without an ID"[..], b"Attempted to unregister an autoarchive without an ID", b"StartGameSyncCheck()"] {
            assert!(b.windows(t.len()).any(|w| w == t));
        }
    }

    #[test]
    fn relais() {
        let r = relais_compteur(&ROUNDS, 0x1122_3344_5566_7788);
        assert_eq!(&r[r.len() - 8..], &0x1122_3344_5566_7788u64.to_le_bytes());
        if EST_X86 {
            assert_eq!(r.len(), 28);
            assert_eq!(relais_hachage(0).len(), 21);
        } else {
            assert_eq!(r.len(), 40);
            // Les littéraux : le compteur en +24, la cible en +32 (lus par `ldr` en +0 et +12).
            assert_eq!(u64::from_le_bytes(r[24..32].try_into().unwrap()), &ROUNDS as *const AtomicU64 as u64);
            assert_eq!(relais_hachage(0).len(), 24);
        }
    }
}
