//! Contrôles de synchro périmés sous macOS, le pendant de controles_perimes.rs (voir son en-tête : ce
//! qui reste dans la file en quittant une partie, pourquoi une empreinte égale ne trompe pas, le fil du
//! départ). Mêmes règles (controles_perimes_regle.rs), même réglage (`controles_perimes=off`), mêmes
//! lignes de journal.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`) :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | départ de la partie (« Network manager leaving game. », un argument) | `0x1013f39f0` (`0x308` octets) | `0x1014a3210` (`0x320`) |
//! | gestionnaire `FGameSyncManager` (pointeur global, macos_reload.rs) | `0x10d40b4d8` | `0x10e229698` |
//! | contrôle reçu : rangé dans la file, puis boucle sur la file | `0x100bd78a4` | `0x100c83370` |
//! | même boucle, à chaque mise à jour | `0x100bdb7dc` | `0x100c87e70` |
//! | ajout à la file avec agrandissement | `0x100bddc24` | `0x100c8a2b0` |
//! | retrait d'une entrée, les suivantes recopiées une case plus bas | `0x100bdd45c` | `0x100c8a0b0` |
//!
//! La file est au même endroit que sous Windows (données en `+0x40`, nombre en `+0x50`, entrées de
//! `0x68` octets), l'entrée non : joueur en `+0x28`, contrôle de test en `+0x39`. Ajout,
//! agrandissement et retrait recopient tels quels les octets `+8` à `+0x39` (trois fois seize, puis
//! deux) et le nombre d'archives de la table en `+0x40` (`+0x54`) : c'est l'empreinte. La table
//! virtuelle, les seaux (`+0x48`) et leur nombre (`+0x50`) sont propres à la case.
//!
//! Différences avec Windows :
//! - la boucle est écrite deux fois (à la réception d'un contrôle, et à chaque mise à jour) : les deux
//!   partent du début de la file, dans l'ordre, et n'en retirent un contrôle que si le gestionnaire
//!   rend vrai. Le raisonnement sur l'ordre des empreintes tient pour les deux ;
//! - pas d'appel redirigé : `sur_controle` (macos_sync_notes.rs), à l'entrée du gestionnaire de
//!   l'hôte, demande d'abord `perime`. Un contrôle périmé n'atteint aucun autre module ;
//! - la file est copiée par `mach_vm_read_overwrite`, qui rend une erreur au lieu d'une faute sur une
//!   mémoire rendue entre-temps (`ReadProcessMemory` sous Windows).

use super::journal::log;
use super::options::lire;
use super::patch;
use super::salon_texte::actif_off;
use std::ffi::c_int;
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "controles_perimes_regle.rs"]
mod regle;
use regle::{enabled, Releve, FILE_MAX};

const EST_X86: bool = cfg!(target_arch = "x86_64");

struct Exe {
    /// Départ de la partie : adresse, taille, empreinte FNV-1a.
    depart: (usize, usize, u64),
    /// Octets recopiés dans le trampoline.
    prologue: usize,
    gestionnaire: usize,
}

/// Prologue : `stp` × 4.
const ARM: Exe = Exe { depart: (0x1_013f_39f0, 0x308, 0x32ec_1e4b_fb45_ee3b), prologue: 16, gestionnaire: 0x1_0d40_b4d8 };
/// Prologue : `push` × 6 et `mov rbp, rsp`, puis `sub rsp, 0x2058`.
const X86: Exe = Exe { depart: (0x1_014a_3210, 0x320, 0x17a6_c10d_8441_5043), prologue: 20, gestionnaire: 0x1_0e22_9698 };
const EXE: Exe = if EST_X86 { X86 } else { ARM };

const FILE_DONNEES: usize = 0x40;
const FILE_NOMBRE: usize = 0x50;
const ENTREE: usize = 0x68;
/// En-tête du message recopié d'une case à l'autre (place, longueur), puis nombre d'archives de sa
/// table.
const EN_TETE: (usize, usize) = (0x08, 0x32);
const ARCHIVES: usize = 0x54;
const JOUEUR: usize = 0x28;

type Empreinte = [u8; 0x36];

extern "C" {
    static mach_task_self_: u32;
    fn mach_vm_read_overwrite(task: u32, addr: u64, size: u64, data: u64, lus: *mut u64) -> c_int;
}

static RELEVE: Releve<Empreinte> = Releve::new();
static GLOBAL: AtomicUsize = AtomicUsize::new(0);
static DEPART: AtomicUsize = AtomicUsize::new(0);

unsafe fn rd<T: Copy>(a: usize) -> T {
    std::ptr::read_unaligned(a as *const T)
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Empreinte d'une entrée de la file (ses `ARCHIVES + 4` premiers octets au moins).
fn empreinte(entree: &[u8]) -> Empreinte {
    let mut e = [0u8; 0x36];
    let (en_tete, archives) = e.split_at_mut(EN_TETE.1);
    en_tete.copy_from_slice(&entree[EN_TETE.0..EN_TETE.0 + EN_TETE.1]);
    archives.copy_from_slice(&entree[ARCHIVES..ARCHIVES + 4]);
    e
}

/// Copie de `n` octets en `adresse`, sans faute de page sur une mémoire rendue entre-temps ; `None` si
/// elle n'est pas lisible en entier.
unsafe fn copier(adresse: usize, n: usize) -> Option<Vec<u8>> {
    let mut v = vec![0u8; n];
    let mut lus = 0u64;
    let kr = mach_vm_read_overwrite(mach_task_self_, adresse as u64, n as u64, v.as_mut_ptr() as u64, &mut lus);
    (kr == 0 && lus == n as u64).then_some(v)
}

/// Les contrôles dans la file du gestionnaire, maintenant.
unsafe fn file_actuelle() -> Vec<Empreinte> {
    let global = GLOBAL.load(Ordering::Relaxed);
    if global == 0 {
        return Vec::new();
    }
    let gestionnaire = rd::<usize>(global);
    if gestionnaire == 0 {
        return Vec::new();
    }
    let (donnees, nombre) = (rd::<usize>(gestionnaire + FILE_DONNEES), rd::<u32>(gestionnaire + FILE_NOMBRE));
    if donnees == 0 || nombre == 0 || nombre > FILE_MAX {
        return Vec::new();
    }
    let Some(file) = copier(donnees, nombre as usize * ENTREE) else {
        log("stale sync checks: the queue changed while it was read, nothing recorded");
        return Vec::new();
    };
    file.chunks_exact(ENTREE).map(empreinte).collect()
}

/// Remplace le début de la fonction de départ : relève la file, puis le jeu quitte la partie.
unsafe extern "C-unwind" fn depart(reseau: usize) -> usize {
    if let Some(ligne) = RELEVE.depart(file_actuelle()) {
        log(&ligne);
    }
    let original: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(DEPART.load(Ordering::Acquire));
    original(reseau)
}

/// Le contrôle `message`, qui arrive au gestionnaire de l'hôte, vient-il d'une partie quittée ?
/// Appelé en premier par `sur_controle` (macos_sync_notes.rs), qui rend alors « traité ».
pub unsafe fn perime(message: usize) -> bool {
    if message == 0 || !RELEVE.en_attente() {
        return false;
    }
    let e = empreinte(std::slice::from_raw_parts(message as *const u8, ENTREE));
    let (perime, ligne) = RELEVE.arrivee(&e, rd::<i32>(message + JOUEUR));
    if let Some(ligne) = ligne {
        log(&ligne);
    }
    perime
}

/// Après macos_sync_notes.rs, dont le détour appelle `perime`.
pub unsafe fn installer(slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        log("stale sync checks: not installed (actif=off)");
        return Ok(());
    }
    if !enabled(&cfg) {
        log("stale sync checks: turned off (controles_perimes=off)");
        return Ok(());
    }
    let image = |a: usize| (a as isize + slide) as usize;
    let e = &EXE;
    let (quitter, taille, attendue) = e.depart;
    if fnv(std::slice::from_raw_parts(image(quitter) as *const u8, taille)) != attendue {
        return Err(format!("unknown exe (function at {quitter:#x}), not installed"));
    }
    if !super::sync_notes::installed() {
        return Err("no hook on the host's check handler, not installed".into());
    }
    GLOBAL.store(image(e.gestionnaire), Ordering::Relaxed);
    let methode = patch::hook_with_trampoline_publie(image(quitter), e.prologue, depart as *const () as usize, &DEPART)?;
    log(&format!(
        "stale sync checks: installed (macOS {}, leave {quitter:#x}, manager global {:#x}, {methode})",
        std::env::consts::ARCH,
        e.gestionnaire
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` octets de l'exe à l'adresse `a`, dans la tranche `cpu`.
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
        let Some(b) = super::super::cibles::binaire("Civ6_Exe_Child") else { return };
        for (cpu, e) in [(0x0100_000cu32, &ARM), (0x0100_0007, &X86)] {
            let (a, taille, attendue) = e.depart;
            assert_eq!(fnv(&octets(&b, cpu, a, taille)), attendue, "{cpu:#x} {a:#x}");
        }
        let mot = |a: usize| u32::from_le_bytes(octets(&b, 0x0100_000c, a, 4).try_into().unwrap());
        let x = |a: usize, n: usize| octets(&b, 0x0100_0007, a, n);
        // Prologues recopiés : `stp` × 4 ; `push` × 6, `sub rsp, 0x2058`.
        assert_eq!([0, 4, 8, 12].map(|k| mot(ARM.depart.0 + k)), [0xa9bc_5ff8, 0xa901_57f6, 0xa902_4ff4, 0xa903_7bfd]);
        assert_eq!(x(X86.depart.0, 20), [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0x58, 0x20, 0, 0]);
        // Retrait d'une entrée, arm64 : `ldp q0, q1, [x25, #0x70]` → `stur` en +8 et +0x18 ;
        // `ldr q0, [x25, #0x90]` → +0x28 ; `ldrh w8, [x25, #0xa0]` → `strh` en +0x38.
        assert_eq!(
            [0, 4, 8, 12, 16, 20, 24].map(|k| mot(0x1_00bd_d4fc + k)),
            [0xad43_8720, 0x3c80_8320, 0x3c81_8321, 0x3dc0_2720, 0x3c82_8320, 0x7941_4328, 0x7900_7328]
        );
        // Les deux boucles appellent le gestionnaire de l'hôte.
        for site in [0x1_00bd_b868, 0x1_00bd_7b2c] {
            assert_eq!(patch::cible_branche(site, mot(site)), Some(0x1_00bd_bbbc), "{site:#x}");
        }
        for site in [0x1_00c8_361a, 0x1_00c8_7eea] {
            assert_eq!(patch::cible_rel32_x86(site, &x(site, 5)), Some(0x1_00c8_8270), "{site:#x}");
        }
        super::super::cibles::verifier("Civ6_Exe_Child", &[("départ de la partie", ARM.depart.0, X86.depart.0)]);
    }

    fn entree(joueur: u8, tour: u8, archives: u8) -> [u8; ENTREE] {
        let mut b = [0u8; ENTREE];
        b[0x1c] = 7;
        b[JOUEUR] = joueur;
        b[0x30] = tour;
        b[ARCHIVES] = archives;
        b
    }

    #[test]
    fn fingerprint_ignores_slot_storage() {
        let a = entree(1, 50, 30);
        let mut b = a;
        // Table virtuelle, seaux et leur nombre : propres à la case.
        b[0x00] = 0xaa;
        b[0x48] = 0xcc;
        b[0x50] = 0xdd;
        assert_eq!(empreinte(&a), empreinte(&b), "autre case, même contrôle");
        let mut test = a;
        test[0x39] = 1;
        for (autre, quoi) in [(entree(2, 50, 30), "joueur"), (entree(1, 51, 30), "tour"), (entree(1, 50, 31), "archives"), (test, "contrôle de test")] {
            assert_ne!(empreinte(&a), empreinte(&autre), "{quoi}");
        }
    }

    #[test]
    fn copie_sans_faute() {
        let b: Vec<u8> = (0..=255).collect();
        assert_eq!(unsafe { copier(b.as_ptr() as usize, b.len()) }, Some(b.clone()));
        assert_eq!(unsafe { copier(0x10, 8) }, None, "page nulle : pas de faute, rien de copié");
    }
}
