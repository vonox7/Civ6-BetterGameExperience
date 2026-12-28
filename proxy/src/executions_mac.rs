//! Messages exécutés par GameCore comptés, sous macOS : le pendant d'`executions.rs` (voir son
//! en-tête), pour le cache des hachages de l'hôte au contrôle de synchro (`cache_synchro`,
//! startup_proxy/src/macos_cache_synchro.rs). Ne change rien au jeu : le compteur du chargeur est
//! augmenté avant et après chaque exécution.
//!
//! Relevé dans GameCore_XP2 (Civ6 Aspyr 1.4.6). La réception (chaîne « GameCore RECV (%i): %s »)
//! a deux appelants, comme sous Windows : la boucle qui vide la file (`bl`/`call`, la fonction que
//! détourne aussi `wmd_mac.rs` à l'entrée) et la méthode du contexte qui brasse ses arguments puis
//! saute (`b`/`jmp`) :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | réception | `0x848528` (`0x344` octets) | `0x826930` (`0x3a0`) |
//! | appel de la boucle | `0x848c18` (dans `0x848ba0`) | `0x827067` (dans `0x826ff0`) |
//! | saut de la méthode du contexte | `0x522c68` (`mov x0, x1 ; mov x1, x2 ; b`) | `0x51767a` (`mov edi, esi ; mov rsi, rdx ; pop rbp ; jmp`) |
//!
//! Le compteur et l'avis « posé » viennent du chargeur par `dlsym` (`BgdMessagesGameCore`,
//! `BgdSuiviMessages`) : sans eux, rien n'est posé et le cache reste coupé.

use super::journal::log;
use super::patch;
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const EST_X86: bool = cfg!(target_arch = "x86_64");

struct Jeu {
    /// (adresse, taille, empreinte FNV-1a).
    reception: (usize, usize, u64),
    boucle: (usize, usize, u64),
    appel: usize,
    /// Le saut et les octets qui le précèdent dans la méthode du contexte.
    saut: usize,
    avant_saut: &'static [u8],
}

const ARM: Jeu = Jeu {
    reception: (0x848528, 0x344, 0xd0ed_9c0b_950c_b7bc),
    boucle: (0x848ba0, 0xfc, 0xcbbb_01f4_97d4_dffc),
    appel: 0x848c18,
    saut: 0x522c68,
    avant_saut: &[0xe0, 0x03, 0x01, 0xaa, 0xe1, 0x03, 0x02, 0xaa],
};

const X86: Jeu = Jeu {
    reception: (0x826930, 0x3a0, 0x75b8_c6ea_9130_cfb8),
    boucle: (0x826ff0, 0x110, 0x4c41_4c95_aa28_38b6),
    appel: 0x827067,
    saut: 0x51767a,
    avant_saut: &[0x89, 0xf7, 0x48, 0x89, 0xd6, 0x5d],
};

const JEU: Jeu = if EST_X86 { X86 } else { ARM };

/// Les empreintes laissent les premiers octets des deux fonctions, où `absent_reactivation`
/// (réception) et `wmd` (vidange de la file) posent leurs détours avant nous.
const PROLOGUE: usize = 0x20;

static COMPTEUR: AtomicUsize = AtomicUsize::new(0);
static RECEPTION: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Une génération nouvelle du cache de l'hôte.
pub fn bump() {
    let c = COMPTEUR.load(Ordering::Acquire);
    if c != 0 {
        unsafe { &*(c as *const AtomicU64) }.fetch_add(1, Ordering::SeqCst);
    }
}

/// Remplace les deux appels à la réception.
unsafe extern "C-unwind" fn reception(expediteur: i32, flux: usize) {
    let orig: unsafe extern "C-unwind" fn(i32, usize) = std::mem::transmute(RECEPTION.load(Ordering::Relaxed));
    bump();
    orig(expediteur, flux);
    bump();
}

/// `b`/`jmp` (saut) ou `bl`/`call` (appel) de `at` vers `vers`.
fn branchement(at: usize, vers: usize, appel: bool) -> Option<Vec<u8>> {
    if EST_X86 {
        patch::rel32_x86(if appel { 0xe8 } else { 0xe9 }, at, vers).map(|b| b.to_vec())
    } else {
        patch::branche(at, vers).map(|mut b| {
            if appel {
                b[3] |= 0x80;
            }
            b.to_vec()
        })
    }
}

/// La cible du branchement en `at` (appel ou saut selon `appel`), s'il en est un.
unsafe fn cible(at: usize, appel: bool) -> Option<usize> {
    if EST_X86 {
        let o = std::slice::from_raw_parts(at as *const u8, 5);
        (o[0] == if appel { 0xe8 } else { 0xe9 }).then(|| patch::cible_rel32_x86(at, o)).flatten()
    } else {
        let m = std::ptr::read_unaligned(at as *const u32);
        (m >> 26 == if appel { 0x25 } else { 0x05 }).then(|| patch::cible_branche(at, m)).flatten()
    }
}

pub unsafe fn installer(base: usize) -> Result<String, String> {
    let compteur = dlsym(RTLD_DEFAULT, c"BgdMessagesGameCore".as_ptr());
    let suivi = dlsym(RTLD_DEFAULT, c"BgdSuiviMessages".as_ptr());
    if compteur.is_null() || suivi.is_null() {
        return Ok("chargeur sans cache des contrôles de synchro, rien n'est posé".into());
    }
    let j = &JEU;
    for (a, n, e) in [j.reception, j.boucle] {
        let mut code = std::slice::from_raw_parts((base + a + PROLOGUE) as *const u8, n - PROLOGUE).to_vec();
        if !EST_X86 {
            // `messages_retenus` replaces a test in the loop before us; it does not touch the call we replace.
            super::messages_retenus::restore_test(a + PROLOGUE, &mut code);
        }
        if fnv(&code) != e {
            return Err(format!("GameCore inattendu ({a:#x}), rien n'est posé, le cache des contrôles de synchro reste coupé"));
        }
    }
    let avant = std::slice::from_raw_parts((base + j.saut - j.avant_saut.len()) as *const u8, j.avant_saut.len());
    let recue = base + j.reception.0;
    if avant != j.avant_saut || cible(base + j.saut, false) != Some(recue) || cible(base + j.appel, true) != Some(recue) {
        return Err("appels de la réception inattendus, rien n'est posé".into());
    }
    let (relais, portee) = if EST_X86 {
        (patch::jump(reception as *const () as usize), 1usize << 30)
    } else {
        (patch::relais(&[], reception as *const () as usize), 120 << 20)
    };
    let page = patch::executable_near(&relais, base + j.appel, portee)?;
    let (Some(c_appel), Some(c_saut)) = (branchement(base + j.appel, page, true), branchement(base + j.saut, page, false)) else {
        return Err("relais hors de portée, rien n'est posé".into());
    };
    let f: unsafe extern "C" fn() -> *const AtomicU64 = std::mem::transmute(compteur);
    COMPTEUR.store(f() as usize, Ordering::Release);
    RECEPTION.store(recue, Ordering::Relaxed);
    let methode = patch::write_code(base + j.appel, &c_appel)?;
    patch::write_code(base + j.saut, &c_saut)?;
    // Posé : le cache peut servir, à partir d'une génération nouvelle.
    bump();
    let suivi: unsafe extern "C" fn(u32) = std::mem::transmute(suivi);
    suivi(1);
    log(&format!("executions : messages exécutés par GameCore comptés (réception {:#x})", j.reception.0));
    Ok(format!("posé ({methode})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gamecore() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        std::fs::read(p).ok()
    }

    /// Tranche `cpu` d'un binaire universel (GameCore : adresses = décalages dans la tranche).
    fn tranche(b: &[u8], cpu: u32) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| &b[be(16 + 20 * i)..be(16 + 20 * i) + be(20 + 20 * i)])).unwrap()
    }

    #[test]
    fn gamecore_des_deux_architectures() {
        let Some(b) = gamecore() else { return };
        for (cpu, j) in [(0x0100_000cu32, &ARM), (0x0100_0007, &X86)] {
            let t = tranche(&b, cpu);
            for (a, n, e) in [j.reception, j.boucle] {
                assert_eq!(fnv(&t[a + PROLOGUE..a + n]), e, "{cpu:#x} {a:#x}");
            }
            assert!((j.boucle.0..j.boucle.0 + j.boucle.1).contains(&j.appel));
            assert_eq!(&t[j.saut - j.avant_saut.len()..j.saut], j.avant_saut, "{cpu:#x}");
            let cibles: Vec<Option<usize>> = if cpu == 0x0100_0007 {
                [(j.appel, 0xe8), (j.saut, 0xe9)].iter().map(|&(a, op)| (t[a] == op).then(|| patch::cible_rel32_x86(a, &t[a..a + 5])).flatten()).collect()
            } else {
                let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
                [(j.appel, 0x25), (j.saut, 0x05)].iter().map(|&(a, op)| (mot(a) >> 26 == op).then(|| patch::cible_branche(a, mot(a))).flatten()).collect()
            };
            assert_eq!(cibles, [Some(j.reception.0), Some(j.reception.0)], "{cpu:#x}");
            // Le format de la réception, désigné depuis elle.
            let fmt = b"GameCore RECV (%i): %s\r\n";
            assert!(t.windows(fmt.len()).any(|w| w == fmt));
        }
    }
}
