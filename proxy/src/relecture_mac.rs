//! Une variable relue sur place redevient ce que l'hôte a écrit, sous macOS : le pendant de
//! relecture.rs (voir son en-tête : pourquoi trois lectures d'AutoArchive, écrites pour un objet
//! neuf, ne rendent pas ce que l'hôte a écrit quand le client les relit dans un objet en service,
//! par un delta ou des données de création). Même réglage (`relecture_fidele=off` pour couper),
//! mêmes lignes de journal ; le client seulement, pas un correctif POL.
//!
//! Relevé dans GameCore_XP2 de Civ6 Aspyr 1.4.6, les deux tranches. Chaque variable est trouvée par
//! son nom (chaîne en arm64, immédiat en x86_64) dans le constructeur de son objet, puis sa table :
//! entrée `+0x10` (lecture complète ; `+0x18`, le delta, y saute) = lecture(flux, variable + 0x10).
//! - **Opérations d'une unité** (`m_kOperations`, lecture `0xbd4520` / `0xbe96a0`) : tableau du jeu,
//!   données en `+0xb0`, nombre (u32) en `+0xc0`, éléments de 0x28 octets avec un `std::shared_ptr`
//!   en `+0x08` (bloc de contrôle en `+0x10`). La lecture ajoute sans vider ; nous relâchons chaque
//!   référence (comme la libc++ : compte en `+0x08` du bloc, `__on_zero_shared` en entrée `+0x10`
//!   de sa table, puis `__release_weak`), puis mettons le nombre à zéro.
//! - **Gestionnaires de boosts** (`m_boostManager` d'`AI::Research` et d'`AI::CultureAi`, la même
//!   lecture `0x595ec` / `0x5d9b0`) : paires d'entiers en `+0x08`, nombre en `+0x18` (comme sous
//!   Windows), mis à zéro avant la lecture.
//! - **Analyseurs de résolutions** (`m_resolutionAnalyzers`, vecteur lu par `0x40bb64` /
//!   `0x403760`, nombre en `+0x10`, chaque analyseur par `0x3ea4ac` / `0x3df390`). La fin de la
//!   lecture d'un analyseur remet `+0x10..+0x20` à 0, -1, 0, 0 (`0x3ea5f8` / `0x3df4c7`) : un
//!   relais la saute pendant la relecture d'un vecteur en service.
//!
//! Chaque correction ne s'applique qu'à un objet en service (nombre non nul avant la lecture) : le
//! chargement d'une partie reste celui du jeu d'origine. Les quatre fonctions sont vérifiées par
//! leur empreinte avant d'en détourner une seule.
//!
//! Except the analyzers, a POL fix of its own (`analyseurs_charges`, sources.rs): the game empties
//! the last four fields also while it loads a save, so the player who comes back has 0, -1, 0, 0
//! where the host still has the values it wrote. They are kept while loading too, on every machine.
//! `resume` says once per loaded game what was read, also with the fix off.

use super::journal::log;
use super::{patch, pol, sources};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::Mutex;

const EST_X86: bool = cfg!(target_arch = "x86_64");

/// (adresse, taille, empreinte FNV-1a 64, octets du prologue recopiés dans le trampoline).
type Fonction = (usize, usize, u64, usize);

struct Jeu {
    operations: Fonction,
    boosts: Fonction,
    analyseurs: Fonction,
    analyseur: Fonction,
    /// Remise à zéro des champs lus d'un analyseur, et ses octets.
    remise: usize,
    remise_octets: &'static [u8],
}

const ARM: Jeu = Jeu {
    operations: (0xbd4520, 0x274, 0x4d7b_fbc4_3588_da61, 16),
    boosts: (0x595ec, 0x344, 0xa7df_7343_e950_3128, 16),
    analyseurs: (0x40bb64, 0x110, 0xeb72_a13e_dff5_e7a2, 16),
    analyseur: (0x3ea4ac, 0x170, 0x5025_e7fc_c7a9_4295, 0),
    remise: 0x3ea5f8,
    // mov x8, #-0x100000000 ; stp x21, x8, [x20, #8] ; str xzr, [x20, #0x18]
    remise_octets: &[0xe8, 0x7f, 0x60, 0xb2, 0x95, 0xa2, 0x00, 0xa9, 0x9f, 0x0e, 0x00, 0xf9],
};

const X86: Jeu = Jeu {
    operations: (0xbe96a0, 0x260, 0x4edc_7eef_36c0_abb3, 17),
    boosts: (0x5d9b0, 0x340, 0x408b_8e2d_19a9_3818, 17),
    analyseurs: (0x403760, 0x100, 0xe80b_4296_70ae_54d0, 16),
    analyseur: (0x3df390, 0x160, 0x452e_0461_ef21_b8a2, 0),
    remise: 0x3df4c7,
    // movaps xmm0, [rip+…] (0, -1, 0, 0) ; movups [r14+0x10], xmm0
    remise_octets: &[0x0f, 0x28, 0x05, 0xd2, 0x0d, 0xc5, 0x00, 0x41, 0x0f, 0x11, 0x46, 0x10],
};

const JEU: Jeu = if EST_X86 { X86 } else { ARM };

const OPS_DONNEES: usize = 0xb0;
const OPS_NOMBRE: usize = 0xc0;
const OPS_TAILLE: usize = 0x28;
const OPS_CONTROLE: usize = 0x10;
const BOOSTS_NOMBRE: usize = 0x18;
const ANALYSEURS_NOMBRE: usize = 0x10;
const ANALYSEUR_TAILLE: usize = 0x20;
const ANALYSEUR_CHAMPS: usize = 0x10;
/// The last four fields as the game leaves them after reading.
const VIDES: [i32; 4] = [0, -1, 0, 0];

static TRAMPOLINES: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
/// Non nul pendant la relecture d'un vecteur d'analyseurs en service : le relais saute la remise.
static GARDER: AtomicU8 = AtomicU8::new(0);
static RELACHE_FAIBLE: AtomicUsize = AtomicUsize::new(0);
/// Bits of sources.rs whose hooks are in place.
static SOURCES: AtomicU32 = AtomicU32::new(0);
/// While a game loads: lists, analyzers, those with values, and the first of them (kind, fields).
static CHARGES: Mutex<(u32, u32, u32, Option<(i32, [i32; 4])>)> = Mutex::new((0, 0, 0, None));
static ACTIF: AtomicBool = AtomicBool::new(false);
static LIGNES: AtomicU32 = AtomicU32::new(0);
const MAX_LIGNES: u32 = 200;

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn dire(msg: String) {
    let n = LIGNES.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LIGNES {
        log(&msg);
    } else if n == MAX_LIGNES {
        log("re-read: log limit reached, further corrections not logged");
    }
}

/// `relecture_fidele=on|off`, on par défaut (la dernière ligne l'emporte).
pub fn demande(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("relecture_fidele=")).last().map(str::trim) != Some("off")
}

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

type Lecture = unsafe extern "C-unwind" fn(usize, usize) -> usize;

fn trampoline(i: usize) -> Lecture {
    unsafe { std::mem::transmute(TRAMPOLINES[i].load(Ordering::Acquire)) }
}

/// `std::__shared_weak_count::__release_shared` de la libc++, comme le jeu le fait en ligne.
unsafe fn relacher(controle: usize) {
    let compte = &*((controle + 8) as *const AtomicI64);
    if compte.fetch_sub(1, Ordering::AcqRel) == 0 {
        let table: usize = rd(controle);
        let sur_zero: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(rd::<usize>(table + 0x10));
        sur_zero(controle);
        let faible: unsafe extern "C-unwind" fn(usize) = std::mem::transmute(RELACHE_FAIBLE.load(Ordering::Relaxed));
        faible(controle);
    }
}

unsafe extern "C-unwind" fn sur_operations(flux: usize, ops: usize) -> usize {
    if ACTIF.load(Ordering::Relaxed) && ops != 0 {
        let n: u32 = rd(ops + OPS_NOMBRE);
        let donnees: usize = rd(ops + OPS_DONNEES);
        if n != 0 && donnees != 0 {
            for i in 0..n as usize {
                let controle: usize = rd(donnees + i * OPS_TAILLE + OPS_CONTROLE);
                if controle != 0 {
                    relacher(controle);
                }
            }
            *((ops + OPS_NOMBRE) as *mut u32) = 0;
            dire(format!("re-read: {n} unit operation(s) released before reading them again"));
        }
    }
    trampoline(0)(flux, ops)
}

unsafe extern "C-unwind" fn sur_boosts(flux: usize, gestionnaire: usize) -> usize {
    if ACTIF.load(Ordering::Relaxed) && gestionnaire != 0 {
        let n: u32 = rd(gestionnaire + BOOSTS_NOMBRE);
        if n != 0 {
            *((gestionnaire + BOOSTS_NOMBRE) as *mut u32) = 0;
            dire(format!("re-read: boost list of {n} pair(s) emptied before reading it again"));
        }
    }
    trampoline(1)(flux, gestionnaire)
}

unsafe extern "C-unwind" fn sur_analyseurs(flux: usize, vecteur: usize) -> usize {
    let n: u32 = if vecteur != 0 { rd(vecteur + ANALYSEURS_NOMBRE) } else { 0 };
    let garder = ACTIF.load(Ordering::Relaxed) && n != 0;
    // An empty list: a game that loads. Read it whole, then keep or empty it here.
    let charge = vecteur != 0 && n == 0;
    GARDER.store((garder || charge) as u8, Ordering::Relaxed);
    let r = trampoline(2)(flux, vecteur);
    GARDER.store(0, Ordering::Relaxed);
    if garder {
        dire(format!("re-read: {} resolution analyzer(s) kept the values they read", rd::<u32>(vecteur + ANALYSEURS_NOMBRE)));
    }
    if charge {
        apres_chargement(rd(vecteur), rd::<u32>(vecteur + ANALYSEURS_NOMBRE) as usize, fidele_au_chargement());
    }
    r
}

fn fidele_au_chargement() -> bool {
    SOURCES.load(Ordering::Relaxed) & sources::ANALYSEURS.1 != 0 && pol::actifs()
}

/// `n` analyzers just read: counts them, and without the fix empties them as the game does.
unsafe fn apres_chargement(donnees: usize, n: usize, garder: bool) {
    let mut c = CHARGES.lock().unwrap_or_else(|e| e.into_inner());
    c.0 += 1;
    c.1 += n as u32;
    for i in 0..n {
        let at = donnees + i * ANALYSEUR_TAILLE;
        let champs = (at + ANALYSEUR_CHAMPS) as *mut [i32; 4];
        let lus = std::ptr::read_unaligned(champs);
        if lus != VIDES {
            c.2 += 1;
            c.3.get_or_insert((rd(at), lus));
        }
        if !garder {
            std::ptr::write_unaligned(champs, VIDES);
        }
    }
}

/// End of the load (partie_chargee_mac.rs): what `m_resolutionAnalyzers` held in the save.
pub fn resume() {
    let (listes, n, pleins, premier) = std::mem::take(&mut *CHARGES.lock().unwrap_or_else(|e| e.into_inner()));
    if listes == 0 {
        return;
    }
    let premier = premier.map(|(genre, v)| format!(" (first: {genre:#x} with {v:?}, the game empties to {VIDES:?})")).unwrap_or_default();
    let sort = if fidele_au_chargement() { "kept" } else { "emptied as the game does" };
    log(&format!("loaded game: m_resolutionAnalyzers of {listes} player(s), {n} analyzer(s), {pleins} with values{premier}: {sort}"));
}

/// The bits of sources.rs in service.
pub fn sources() -> u32 {
    SOURCES.load(Ordering::Relaxed)
}

/// Relais de la remise à zéro, posé à sa place par un saut : `GARDER` non nul -> reprise après
/// elle ; sinon ses instructions, puis la reprise.
fn relais_remise(garder: usize, reprise: usize, constante: &[u8; 16]) -> Vec<u8> {
    let mut v = Vec::new();
    if EST_X86 {
        v.extend_from_slice(&[0x48, 0xb8]); // movabs rax, garder
        v.extend_from_slice(&(garder as u64).to_le_bytes());
        v.extend_from_slice(&[0x80, 0x38, 0x00]); // cmp byte [rax], 0
        v.extend_from_slice(&[0x75, 0x0c]); // jne +0x0c -> 0x1b
        v.extend_from_slice(&[0x0f, 0x10, 0x05, 0x12, 0, 0, 0]); // movups xmm0, [rip+0x12] -> 0x28
        v.extend_from_slice(&[0x41, 0x0f, 0x11, 0x46, 0x10]); // movups [r14+0x10], xmm0
        v.extend_from_slice(&[0xff, 0x25, 0x17, 0, 0, 0]); // jmp [rip+0x17] -> 0x38
        v.resize(0x28, 0xcc);
        v.extend_from_slice(constante);
        v.extend_from_slice(&(reprise as u64).to_le_bytes());
    } else {
        let mots: [u32; 8] = [
            0x5800_0109, // ldr x9, #0x20 (garder)
            0x3940_0129, // ldrb w9, [x9]
            0x3500_0089, // cbnz w9, #0x18
            0xb260_7fe8, // mov x8, #-0x100000000
            0xa900_a295, // stp x21, x8, [x20, #8]
            0xf900_0e9f, // str xzr, [x20, #0x18]
            0x5800_0089, // ldr x9, #0x28 (reprise)
            0xd61f_0120, // br x9
        ];
        v.extend(mots.iter().flat_map(|m| m.to_le_bytes()));
        v.extend_from_slice(&(garder as u64).to_le_bytes());
        v.extend_from_slice(&(reprise as u64).to_le_bytes());
    }
    v
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    let charges = sources::demandes(cfg) & sources::ANALYSEURS.1;
    if !demande(cfg) && charges == 0 {
        return Ok("relecture_fidele=off, aucun détour".into());
    }
    let j = &JEU;
    for (a, n, e, _) in [j.operations, j.boosts, j.analyseurs, j.analyseur] {
        if fnv(std::slice::from_raw_parts((base + a) as *const u8, n)) != e {
            return Err(format!("GameCore inattendu ({a:#x}), aucun détour"));
        }
    }
    let remise = base + j.remise;
    if std::slice::from_raw_parts(remise as *const u8, j.remise_octets.len()) != j.remise_octets {
        return Err("remise à zéro d'un analyseur inattendue, aucun détour".into());
    }
    let faible = dlsym(RTLD_DEFAULT, c"_ZNSt3__119__shared_weak_count14__release_weakEv".as_ptr());
    if faible.is_null() {
        return Err("libc++ sans __release_weak, aucun détour".into());
    }
    RELACHE_FAIBLE.store(faible as usize, Ordering::Relaxed);
    // La constante (0, -1, 0, 0) de la remise x86_64, lue où le jeu la lit.
    let mut constante = [0u8; 16];
    if EST_X86 {
        let disp = i32::from_le_bytes(j.remise_octets[3..7].try_into().unwrap());
        let at = (remise as i64 + 7 + disp as i64) as usize;
        constante.copy_from_slice(std::slice::from_raw_parts(at as *const u8, 16));
        if constante != [0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0] {
            return Err("constante de la remise à zéro inattendue, aucun détour".into());
        }
    }
    // La remise d'abord : son relais doit être là avant que la lecture du vecteur règle GARDER.
    let reprise = remise + j.remise_octets.len();
    let relais = relais_remise(&GARDER as *const AtomicU8 as usize, reprise, &constante);
    let portee = if EST_X86 { 1usize << 30 } else { 120 << 20 };
    let page = patch::executable_near(&relais, remise, portee)?;
    let saut = if EST_X86 {
        let mut s = patch::rel32_x86(0xe9, remise, page).ok_or("relais hors de portée, aucun détour")?.to_vec();
        s.resize(j.remise_octets.len(), 0x90);
        s
    } else {
        patch::branche(remise, page).ok_or("relais hors de portée, aucun détour")?.to_vec()
    };
    ACTIF.store(demande(cfg), Ordering::Relaxed);
    let methode = patch::write_code(remise, &saut)?;
    let crochets = [sur_operations as *const () as usize, sur_boosts as *const () as usize, sur_analyseurs as *const () as usize];
    for (i, ((a, _, _, prologue), crochet)) in [j.operations, j.boosts, j.analyseurs].into_iter().zip(crochets).enumerate() {
        if let Err(e) = patch::hook_with_trampoline_publie(base + a, prologue, crochet, &TRAMPOLINES[i]) {
            // Les détours déjà posés restent, sans effet : ACTIF les rend transparents.
            ACTIF.store(false, Ordering::Relaxed);
            return Err(format!("détour de {a:#x} : {e} ; relecture d'origine"));
        }
    }
    SOURCES.store(charges, Ordering::Relaxed);
    log("re-read: 4 hooks installed");
    Ok(format!("posé ({methode}){}", if charges != 0 { ", analyzers of a loaded game kept" } else { ", analyseurs_charges=off" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gamecore() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        std::fs::read(p).ok()
    }

    fn tranche(b: &[u8], cpu: u32) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| &b[be(16 + 20 * i)..be(16 + 20 * i) + be(20 + 20 * i)])).unwrap()
    }

    /// Les fonctions, la remise et les champs lus, dans les deux tranches du GameCore installé.
    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(b) = gamecore() else { return };
        for (cpu, j) in [(0x0100_000cu32, &ARM), (0x0100_0007, &X86)] {
            let t = tranche(&b, cpu);
            for (a, n, e, _) in [j.operations, j.boosts, j.analyseurs, j.analyseur] {
                assert_eq!(fnv(&t[a..a + n]), e, "{cpu:#x} {a:#x}");
            }
            assert!((j.analyseur.0..j.analyseur.0 + j.analyseur.1).contains(&j.remise));
            assert_eq!(&t[j.remise..j.remise + j.remise_octets.len()], j.remise_octets, "{cpu:#x}");
            let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
            if cpu == 0x0100_0007 {
                // Opérations : données +0xb0, nombre +0xc0 (incrémenté à l'ajout).
                assert_eq!(&t[0xbe9846..0xbe984d], &[0x49, 0x8b, 0x86, 0xb0, 0, 0, 0]);
                assert_eq!(&t[0xbe9892..0xbe9899], &[0x41, 0xff, 0x86, 0xc0, 0, 0, 0]);
                // Boosts : nombre +0x18 ; analyseurs : nombre +0x10 mis à 0 d'entrée.
                assert_eq!(&t[0x5db7f..0x5db83], &[0x41, 0x89, 0x46, 0x18]);
                assert_eq!(&t[0x403773..0x40377a], &[0xc7, 0x46, 0x10, 0, 0, 0, 0]);
                // Prologues : push rbp ; mov rbp, rsp ; push … ; sub rsp, imm8, sans adresse relative.
                for (a, _, _, p) in [j.operations, j.boosts, j.analyseurs] {
                    assert_eq!(&t[a..a + 4], &[0x55, 0x48, 0x89, 0xe5], "{a:#x}");
                    assert!(!t[a..a + p].windows(2).any(|w| w == [0x8b, 0x05] || w == [0x8d, 0x05]), "{a:#x}");
                }
            } else {
                assert_eq!(mot(0xbd46c8), 0xf940_5a89, "ldr x9, [x20, #0xb0]");
                assert_eq!(mot(0xbd4728), 0xb900_c288, "str w8, [x20, #0xc0]");
                // Élément : bloc de contrôle du shared_ptr en +0x10, compte en +0x08 du bloc.
                assert_eq!(mot(0xbd46e8), 0xf900_094b, "str x11, [x10, #0x10]");
                assert_eq!(mot(0xbd46f0), 0x9100_216b, "add x11, x11, #8");
                assert_eq!(mot(0xbd46f8), 0xf82c_016b, "ldadd x12, x11, [x11]");
                assert_eq!(mot(0x597d4), 0xb900_1a89, "str w9, [x20, #0x18]");
                assert_eq!(mot(0x40bb84), 0xb900_103f, "str wzr, [x1, #0x10]");
                for (a, _, _, _) in [j.operations, j.boosts, j.analyseurs] {
                    assert_eq!(mot(a) & 0xffc0_03ff, 0xd100_03ff, "{a:#x}: sub sp, sp, #imm");
                    for k in 1..4 {
                        assert_eq!(mot(a + 4 * k) & 0xffc0_0000, 0xa900_0000, "{a:#x}+{k}: stp");
                    }
                }
            }
        }
    }

    #[test]
    fn relais() {
        let r = relais_remise(0x1111, 0x2222, &[7; 16]);
        if EST_X86 {
            assert_eq!(&r[..2], &[0x48, 0xb8]);
            assert_eq!(u64::from_le_bytes(r[2..10].try_into().unwrap()), 0x1111);
            assert_eq!(&r[0x28..0x38], &[7; 16]);
            assert_eq!(u64::from_le_bytes(r[0x38..0x40].try_into().unwrap()), 0x2222);
        } else {
            assert_eq!(r.len(), 0x30);
            assert_eq!(u64::from_le_bytes(r[0x20..0x28].try_into().unwrap()), 0x1111);
            assert_eq!(u64::from_le_bytes(r[0x28..0x30].try_into().unwrap()), 0x2222);
            assert_eq!(&r[0x0c..0x18], ARM.remise_octets);
        }
    }

    #[test]
    fn analyseurs_d_une_partie_chargee() {
        let plein = [7i32, 0, 0, 0, 5, 2, 1, 9];
        for garder in [true, false] {
            let mut v = [plein, [8, 0, 0, 0, 0, -1, 0, 0]];
            unsafe { apres_chargement(v.as_mut_ptr() as usize, 2, garder) };
            assert_eq!(v[0][4..], if garder { [5, 2, 1, 9] } else { VIDES });
            assert_eq!(v[1][4..], VIDES);
            assert_eq!(v[0][0], 7);
        }
        assert_eq!(std::mem::take(&mut *CHARGES.lock().unwrap()), (2, 4, 2, Some((7, [5, 2, 1, 9]))));
    }

    #[test]
    fn reglage() {
        assert!(demande(""));
        assert!(!demande("relecture_fidele=off\n"));
        assert!(demande("relecture_fidele=off\nrelecture_fidele=on\n"));
    }
}
