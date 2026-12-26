//! Villes à convertir de l'IA religieuse plus calculées pour les joueurs humains, sous macOS : le
//! pendant de conversions.rs (voir son en-tête : `AI::Religious`, `m_conversionInfo`, pourquoi seul
//! l'IA la lit). Correctif POL : sans lui, un humain sur Mac recalculerait la liste à un autre
//! moment que le PC, et l'hôte la réparerait à chaque tour, comme avant.
//!
//! Retrouvé dans GameCore_XP2 (Civ6 Aspyr 1.4.6), adresses relatives à l'image, depuis la chaîne
//! `m_conversionInfo` (arm64 `0x1148293`, lue en `0xaa043c` par le constructeur `0xa9fc98` ; x86_64
//! `0x1197d11`, lue en `0xaa571b`). La liste est en `+0x1d0` (Windows `+0x1c8`), et les offsets de
//! l'objet religieux sont ceux de Windows plus 8 :
//!
//! - la tâche `1804ec440` est `0xaa4160` (x86_64 `0xaa9b80`), la seule fonction à lire l'octet
//!   « déjà calculé ce tour » `+0x2c0` (Windows `+0x2b8`) dès son entrée. Non nul : elle rend 0 sans
//!   rien toucher (`mov w0, #0` / `xor r15d, r15d`). Sinon elle lit le joueur en `+0xa0` (`+0x98`),
//!   puis `[joueur+0x678] + 0x190` (`+0x670`, `+0x188`), et écrit 1 dans l'octet avant de refaire
//!   la liste en `+0x1d0`. L'abonnement qui remet l'octet à zéro est `0xaad7f0`. La tâche n'est
//!   jamais appelée directement : elle est inscrite par `0xaa1194` (adrp+add).
//! - « joueur humain » (`1802f9820`) est `0x9bed74` (x86_64 `0x9b5e40`) : numéro du joueur en
//!   `+0xe0` (Windows `+0xd8`), configuration par `0x383328([0x1390240], id)` (x86_64
//!   `0x3743b0([0x13dc0d8], id)`, les mêmes que spectateurs_mac.rs), puis saut à `0x38b4a8`
//!   (`0x37c350`), qui lit la clé de `SLOT_STATUS` (`[0x13901c4]`, x86_64 `[0x13dc05c]`, celles du
//!   setter de drop_slot_mac.rs) et
//!   rend « état == 3 ». Ses voisines appellent la même cible puis inversent le résultat
//!   (`0x9bed9c`, `0x9bedcc`), ou visent d'autres clés.
//!
//! Sous arm64 (ABI Itanium), la `std::function` passée en second argument est détruite par
//! l'appelant : la sortie anticipée ne la libère pas, et c'est voulu, comme pour l'appel d'origine.
//!
//! Comme sous Windows, un détour non posé ne retire pas `ST_POL` : la machine garde alors le calcul
//! d'origine, et l'hôte répare comme avant.

// Les relevés de l'autre architecture ne servent qu'aux tests qui lisent le jeu installé.
#![allow(dead_code)]

use super::journal::log;
use super::{patch, pol};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

struct Fonction {
    adresse: usize,
    taille: usize,
    /// FNV-1a 64 du corps entier : offsets et appels de cette version du jeu.
    empreinte: u64,
    /// Octets recopiés dans le trampoline, sans adresse relative (0 : pas de détour).
    prologue: usize,
}

/// La tâche : `sub sp, sp, #0xd0` et trois `stp`.
const TACHE: Fonction = Fonction { adresse: 0xaa4160, taille: 0x9ac, empreinte: 0xde7a_af03_4e4b_ec6f, prologue: 16 };
/// « Joueur humain », et l'état de l'emplacement où il saute.
const HUMAIN: Fonction = Fonction { adresse: 0x9bed74, taille: 0x28, empreinte: 0x9c90_d851_28b5_9cbf, prologue: 0 };
const ETAT: Fonction = Fonction { adresse: 0x38b4a8, taille: 0x70, empreinte: 0x6020_085e_996b_cc66, prologue: 0 };

/// `push rbp` / `mov rbp, rsp` / `push r15`…`push rbx` / `sub rsp, 0x98`.
const X86_TACHE: Fonction = Fonction { adresse: 0xaa9b80, taille: 0xbb0, empreinte: 0x0772_36a0_d605_3ac4, prologue: 20 };
const X86_HUMAIN: Fonction = Fonction { adresse: 0x9b5e40, taille: 0x30, empreinte: 0xf4fd_d187_b8c6_e22f, prologue: 0 };
const X86_ETAT: Fonction = Fonction { adresse: 0x37c350, taille: 0x50, empreinte: 0x187a_6d78_b15a_4734, prologue: 0 };

/// Le joueur, dans l'objet religieux.
const JOUEUR: usize = 0xa0;
/// « Déjà calculé ce tour », dans l'objet religieux.
const CALCULE: usize = 0x2c0;
/// Numéro du joueur, dans `Player`.
const NUMERO: usize = 0xe0;

static TRAMP: AtomicUsize = AtomicUsize::new(0);
static F_HUMAIN: AtomicUsize = AtomicUsize::new(0);
/// Joueurs déjà notés au journal (un bit par joueur).
static NOTES: AtomicU64 = AtomicU64::new(0);

unsafe fn rd<T: Copy>(addr: usize) -> T {
    std::ptr::read_unaligned(addr as *const T)
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

unsafe extern "C" fn hook(religieux: usize, suite: usize) -> u32 {
    let original: unsafe extern "C" fn(usize, usize) -> u32 = std::mem::transmute(TRAMP.load(Ordering::Acquire));
    let joueur: usize = if religieux == 0 { 0 } else { rd(religieux + JOUEUR) };
    if joueur == 0 || !pol::actifs() {
        return original(religieux, suite);
    }
    let humain: unsafe extern "C" fn(usize) -> u32 = std::mem::transmute(F_HUMAIN.load(Ordering::Relaxed));
    if humain(joueur) & 0xff == 0 {
        return original(religieux, suite);
    }
    let calcule = (religieux + CALCULE) as *mut u8;
    let avant = *calcule;
    *calcule = 1;
    let r = original(religieux, suite);
    *calcule = avant;
    let numero: i32 = rd(joueur + NUMERO);
    let bit = if (0..64).contains(&numero) { 1u64 << numero } else { 0 };
    if bit != 0 && NOTES.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        log(&format!("conversions : villes à convertir non calculées pour le joueur humain {numero} (POL)"));
    }
    r
}

pub unsafe fn installer(base: usize) -> Result<String, String> {
    #[cfg(target_arch = "aarch64")]
    let (tache, humain, etat) = (TACHE, HUMAIN, ETAT);
    #[cfg(target_arch = "x86_64")]
    let (tache, humain, etat) = (X86_TACHE, X86_HUMAIN, X86_ETAT);
    for f in [&tache, &humain, &etat] {
        if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
            return Err(format!("version inattendue (fonction en {:#x}), aucun détour", f.adresse));
        }
    }
    F_HUMAIN.store(base + humain.adresse, Ordering::Relaxed);
    // Le trampoline est publié avant que le saut ne soit écrit.
    let methode = patch::hook_with_trampoline_publie(base + tache.adresse, tache.prologue, hook as *const () as usize, &TRAMP)?;
    Ok(format!("villes à convertir de l'IA plus calculées pour les joueurs humains ({methode})"))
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

    /// Mots arm64 relus : (adresse, mot, ce qu'il montre).
    const MOTS: &[(usize, u32, &str)] = &[
        (0xaa4180, 0x394b_0008, "ldrb w8, [x0, #0x2c0] : déjà calculé ?"),
        (0xaa4188, 0x5280_0000, "mov w0, #0 : sortie sans calcul"),
        (0xaa4198, 0xf940_5008, "ldr x8, [x0, #0xa0] : le joueur"),
        (0xaa4208, 0x5280_0028, "mov w8, #1"),
        (0xaa420c, 0x390b_0288, "strb w8, [x20, #0x2c0] : calculé"),
        (0xaa423c, 0x9107_4295, "add x21, x20, #0x1d0 : m_conversionInfo"),
        (0x9bed88, 0xb940_e001, "ldr w1, [x0, #0xe0] : numéro du joueur"),
        (0x38b4fc, 0x7100_0d1f, "cmp w8, #3 : emplacement pris"),
    ];

    /// Octets x86_64 relus.
    const X86_OCTETS: &[(usize, &[u8], &str)] = &[
        (0xaa9b94, &[0x45, 0x31, 0xff], "xor r15d, r15d : 0 rendu par la sortie"),
        (0xaa9b97, &[0x80, 0xbf, 0xc0, 0x02, 0, 0, 0], "cmp byte [rdi+0x2c0], 0 : déjà calculé ?"),
        (0xaa9baa, &[0x48, 0x8b, 0x87, 0xa0, 0, 0, 0], "mov rax, [rdi+0xa0] : le joueur"),
        (0xaaa6b6, &[0x44, 0x89, 0xf8], "mov eax, r15d : la sortie"),
        (0x9b5e4e, &[0x8b, 0xb7, 0xe0, 0, 0, 0], "mov esi, [rdi+0xe0] : numéro du joueur"),
        (0x37c386, &[0x83, 0x79, 0x08, 0x03], "cmp dword [rcx+8], 3 : emplacement pris"),
    ];

    #[test]
    fn fonctions_du_jeu_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        for f in [&TACHE, &HUMAIN, &ETAT] {
            let e = fnv(&t[f.adresse..f.adresse + f.taille]);
            assert_eq!(e, f.empreinte, "{:#x} : empreinte {e:#x}", f.adresse);
        }
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        for k in 0..TACHE.prologue / 4 {
            let m = mot(TACHE.adresse + 4 * k);
            let relatif = m & 0x9f00_0000 == 0x9000_0000 || m & 0x9f00_0000 == 0x1000_0000 || m & 0x7c00_0000 == 0x1400_0000 || m & 0x3b00_0000 == 0x1800_0000;
            assert!(!relatif, "instruction relative en +{}", 4 * k);
        }
        assert!(TACHE.prologue >= patch::jump(0).len());
        for &(a, m, quoi) in MOTS {
            assert_eq!(mot(a), m, "{quoi}");
        }
        // « Joueur humain » finit par un saut vers l'état de l'emplacement.
        let fin = HUMAIN.adresse + HUMAIN.taille - 4;
        assert_eq!(patch::cible_branche(fin, mot(fin)), Some(ETAT.adresse));
    }

    #[test]
    fn fonctions_du_jeu_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::spectateurs::tranche_x86_64(&b).expect("tranche x86_64");
        for f in [&X86_TACHE, &X86_HUMAIN, &X86_ETAT] {
            let e = fnv(&t[f.adresse..f.adresse + f.taille]);
            assert_eq!(e, f.empreinte, "x86_64 {:#x} : empreinte {e:#x}", f.adresse);
        }
        let prologue = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0x98, 0, 0, 0];
        assert_eq!(&t[X86_TACHE.adresse..X86_TACHE.adresse + X86_TACHE.prologue], &prologue[..]);
        assert!(X86_TACHE.prologue >= 14, "prologue plus court que le saut");
        for &(a, o, quoi) in X86_OCTETS {
            assert_eq!(&t[a..a + o.len()], o, "{quoi}");
        }
        // `jmp rel32` final de « joueur humain », après `pop rbp`.
        assert_eq!(patch::cible_rel32_x86(0x9b5e60, &t[0x9b5e60..0x9b5e65]), Some(X86_ETAT.adresse));
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        super::super::cibles::verifier("GameCore_XP2.dll", &[("joueur humain", HUMAIN.adresse, X86_HUMAIN.adresse)]);
    }
}
