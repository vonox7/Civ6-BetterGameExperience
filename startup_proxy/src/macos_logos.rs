//! Passer les logos au démarrage sous macOS (`sauter_logos`), le pendant de logos.rs.
//!
//! Sous macOS, l'exe lie `libBink2MacArm64.dylib` / `libBink2Macx64.dylib` et ouvre ses vidéos par
//! les imports `_BinkOpen` et `_BinkOpenWithOptions`. Leurs cases d'import sont remplacées (comme
//! `_dlopen`, macos.rs) : pour les deux logos, l'ouverture échoue comme pour un fichier absent, et
//! l'exe passe à la suite.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr, dépôt Steam 26407122), x86_64 `0x10097e150`, arm64 un
//! seul appel de chaque import (`0x1008da318`, `0x1008da548`) : la routine d'ouverture du lecteur
//! (CivTech `Movie_API_Bink.cpp`) résout le chemin demandé en UTF-32 (0x104 caractères), le convertit
//! en UTF-8 dans un tampon de pile et le passe en premier argument de `BinkOpen(nom, drapeaux | 0x4000)`
//! ou de `BinkOpenWithOptions(nom, options, drapeaux)`. Un retour nul libère la case du lecteur et
//! rend un échec, sans autre effet.
//!
//! L'écran de démarrage enchaîne les vidéos (`suite`, état en `+0x448`) : Aspyr, 2K (état 0), puis
//! l'introduction (état 1) ou le menu. La mise à jour de chaque image appelle `suite` quand le compteur
//! `+0x434` arrive à 0 ; la fin d'une vidéo, un échec d'Aspyr et un échec de l'introduction l'arment.
//! Un échec de 2K ne l'arme pas : il pose seulement `+0x43b`, lu à partir de l'état 2, et l'écran
//! « chargement » attend sans fin (joueurs bloqués avec `sauter_logos=on`, 2026-12-09 à 2026-12-21).
//! La branche de cet échec est réécrite sur place pour armer aussi le compteur, comme celle d'Aspyr :
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | `suite` | `0x10139447c` | `0x10143c170` |
//! | échec de 2K | `0x1013947cc` | `0x10143c506` |
//! | échec d'Aspyr (le modèle) | `0x1013943d4` | `0x10143c08f` |
//!
//! La place vient de la remise à 0 de `+0x454` (image à dessiner), déjà nul : la fin d'Aspyr le remet
//! à 0, et son échec le laisse à la valeur du constructeur. Sans cette réécriture, les logos sont joués.
//!
//! Les vidéos de démarrage sont listées dans l'exe : `Bink2_Aspyr_Logo_Black_White_1080P_30FPS.bk2`,
//! `LOGO_2KFiraxis.bk2`, puis les introductions (`XP2_Opening.bk2`, `Expansion1Intro.bk2`,
//! `civ6_cinematic.bk2`), qui gardent leur réglage `PlayIntroVideo`. Pas de `logos.bk2` sous macOS :
//! le logo d'Aspyr en tient lieu.

use super::journal::log;
use super::{macho, patch};
use super::options::lire;
use super::salon_texte::actif_off;
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicUsize, Ordering};

type OpenFn = unsafe extern "C" fn(*const c_char, u32) -> *mut c_void;
type OpenOptionsFn = unsafe extern "C" fn(*const c_char, *const c_void, u32) -> *mut c_void;

static OPEN: AtomicUsize = AtomicUsize::new(0);
static OPEN_OPTIONS: AtomicUsize = AtomicUsize::new(0);

/// La branche « 2K ne s'ouvre pas » de `suite`.
struct Echec {
    suite: usize,
    taille: usize,
    /// FNV-1a 64 de `suite`.
    empreinte: u64,
    site: usize,
    /// Octets d'origine, contrôlés par les tests (en jeu, `empreinte` les couvre).
    #[cfg_attr(not(test), allow(dead_code))]
    avant: &'static [u8],
    apres: &'static [u8],
}

#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
const ARM: Echec = Echec {
    suite: 0x1_0139_447c,
    taille: 0x3d4,
    empreinte: 0x54dd_0cb3_32c8_d6df,
    site: 0x1_0139_47cc,
    // strh wzr, [x19, #0x454] ; add x8, x19, #0x43b ; mov w9, #1 ; strh w9, [x8]
    avant: &[0x7f, 0xaa, 0x08, 0x79, 0x68, 0xee, 0x10, 0x91, 0x29, 0x00, 0x80, 0x52, 0x09, 0x01, 0x00, 0x79],
    // add x8, x19, #0x43b ; mov w9, #1 ; strh w9, [x8] ; str w9, [x19, #0x434]
    apres: &[0x68, 0xee, 0x10, 0x91, 0x29, 0x00, 0x80, 0x52, 0x09, 0x01, 0x00, 0x79, 0x69, 0x36, 0x04, 0xb9],
};

#[cfg_attr(target_arch = "aarch64", allow(dead_code))]
const X86: Echec = Echec {
    suite: 0x1_0143_c170,
    taille: 0x424,
    empreinte: 0x8b06_6ba5_c664_ceb9,
    site: 0x1_0143_c506,
    // movw $0, 0x454(%rbx) ; movw $1, 0x43b(%rbx)
    avant: &[0x66, 0xc7, 0x83, 0x54, 0x04, 0, 0, 0, 0, 0x66, 0xc7, 0x83, 0x3b, 0x04, 0, 0, 1, 0],
    // xorl %eax, %eax ; incl %eax ; movw %ax, 0x43b(%rbx) ; movl %eax, 0x434(%rbx) ; nop
    apres: &[0x31, 0xc0, 0xff, 0xc0, 0x66, 0x89, 0x83, 0x3b, 0x04, 0, 0, 0x89, 0x83, 0x34, 0x04, 0, 0, 0x90],
};

const EXE: &Echec = if cfg!(target_arch = "x86_64") { &X86 } else { &ARM };

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Fait enchaîner l'exe après un échec d'ouverture du logo de 2K.
unsafe fn enchainer(slide: isize) -> Result<&'static str, String> {
    let image = |a: usize| (a as isize + slide) as usize;
    if fnv(std::slice::from_raw_parts(image(EXE.suite) as *const u8, EXE.taille)) != EXE.empreinte {
        return Err(format!("exe inattendu (fonction en {:#x}), logos joués", EXE.suite));
    }
    patch::write_code(image(EXE.site), EXE.apres).map_err(|e| format!("{e}, logos joués"))
}

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// Un des deux logos de démarrage, d'après le nom du fichier.
fn nom_logo(chemin: &[u8]) -> bool {
    let nom = chemin.rsplit(|&c| c == b'/').next().unwrap_or(chemin);
    nom.eq_ignore_ascii_case(b"Bink2_Aspyr_Logo_Black_White_1080P_30FPS.bk2") || nom.eq_ignore_ascii_case(b"LOGO_2KFiraxis.bk2")
}

unsafe fn logo(nom: *const c_char) -> bool {
    !nom.is_null() && nom_logo(CStr::from_ptr(nom).to_bytes())
}

unsafe extern "C" fn ouvrir(nom: *const c_char, drapeaux: u32) -> *mut c_void {
    if logo(nom) {
        return std::ptr::null_mut();
    }
    let original: OpenFn = std::mem::transmute(OPEN.load(Ordering::Relaxed));
    original(nom, drapeaux)
}

unsafe extern "C" fn ouvrir_options(nom: *const c_char, options: *const c_void, drapeaux: u32) -> *mut c_void {
    if logo(nom) {
        return std::ptr::null_mut();
    }
    let original: OpenOptionsFn = std::mem::transmute(OPEN_OPTIONS.load(Ordering::Relaxed));
    original(nom, options, drapeaux)
}

/// On by default, as on Windows (logos.rs); `sauter_logos=off` plays the logos. It was off by default
/// on macOS up to 0.17.0, because it could hang the start (see the header).
fn active(cfg: &str) -> bool {
    !actif_off(cfg) && cfg.lines().filter_map(|l| l.trim().strip_prefix("sauter_logos=")).last().map(str::trim) != Some("off")
}

/// Remplace les deux imports, au chargement, avant toute vidéo.
pub unsafe fn installer(mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    if !active(&lire().unwrap_or_default()) {
        return Ok(());
    }
    // La bibliothèque Bink est une dépendance de l'exe : déjà chargée quand ce constructeur tourne.
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    let open = dlsym(RTLD_DEFAULT, c"BinkOpen".as_ptr());
    let open_options = dlsym(RTLD_DEFAULT, c"BinkOpenWithOptions".as_ptr());
    if open.is_null() || open_options.is_null() {
        return Err("BinkOpen ou BinkOpenWithOptions introuvable, logos joués".into());
    }
    let methode = enchainer(slide)?;
    OPEN.store(open as usize, Ordering::Relaxed);
    OPEN_OPTIONS.store(open_options as usize, Ordering::Relaxed);
    let mut cases = 0;
    for (nom, accroche) in [("_BinkOpen", ouvrir as OpenFn as usize), ("_BinkOpenWithOptions", ouvrir_options as OpenOptionsFn as usize)] {
        let n = macho::hook_import(mh, slide, nom, accroche).map_err(|e| format!("import {nom} non modifiable ({e})"))?;
        if n == 0 {
            log(&format!("logos : import {nom} introuvable dans l'exe"));
        }
        cases += n;
    }
    if cases == 0 {
        return Err("aucun import Bink dans l'exe, logos joués".into());
    }
    log(&format!("logos : ouverture des deux vidéos de démarrage détournée (BinkOpen), suite après échec en {:#x} ({methode})", EXE.site));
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

    /// `n` octets à l'adresse `a` de __TEXT (décalage de fichier = adresse - base).
    fn octets(b: &[u8], cpu: u32, a: usize, n: usize) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let debut = (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| be(16 + 20 * i))).unwrap();
        &b[debut + a - 0x1_0000_0000..][..n]
    }

    #[test]
    fn echec_de_2k_dans_l_exe() {
        for e in [&ARM, &X86] {
            assert_eq!(e.avant.len(), e.apres.len());
            assert!((e.suite..e.suite + e.taille).contains(&e.site));
        }
        let Some(b) = exe() else { return };
        for (cpu, e) in [(0x0100_000c, &ARM), (0x0100_0007, &X86)] {
            let f = fnv(octets(&b, cpu, e.suite, e.taille));
            assert_eq!(f, e.empreinte, "{cpu:#x} : empreinte {f:#x}");
            assert_eq!(octets(&b, cpu, e.site, e.avant.len()), e.avant, "{cpu:#x}");
        }
        // L'échec d'Aspyr arme déjà le compteur : `str w9, [x19, #0x434]` ; `movl $1, 0x434(%rbx)`.
        assert_eq!(octets(&b, 0x0100_000c, 0x1_0139_43e0, 4), &ARM.apres[12..]);
        assert_eq!(octets(&b, 0x0100_0007, 0x1_0143_c098, 10), [0xc7, 0x83, 0x34, 0x04, 0, 0, 1, 0, 0, 0]);
    }

    #[test]
    fn seuls_les_deux_logos() {
        assert!(nom_logo(b"/Users/a/Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/Assets/Base/Platforms/MacOS/Movies/LOGO_2KFiraxis.bk2"));
        assert!(nom_logo(b"../../..//Bink2_Aspyr_Logo_Black_White_1080P_30FPS.bk2"));
        assert!(nom_logo(b"logo_2kfiraxis.BK2"));
        for autre in [&b"../../../civ6_cinematic.bk2"[..], b"../../../DLC/Expansion2/Platforms/Windows/Movies/XP2_Opening.bk2", b"TitleBG.bk2", b"logos.bk2", b"LOGO_2KFiraxis.bk2.old", b""] {
            assert!(!nom_logo(autre), "{}", String::from_utf8_lossy(autre));
        }
    }

    #[test]
    fn reglage() {
        assert!(active(""), "on by default, as on Windows");
        assert!(active("maj_auto=off\n"));
        assert!(active("sauter_logos=on\n"));
        assert!(!active("sauter_logos=off\n"));
        assert!(!active("sauter_logos=on\r\n sauter_logos=off \r\n"));
        assert!(!active("actif=off\n"));
        assert!(active("sauter_logos=off\nsauter_logos=on\n"));
    }
}
