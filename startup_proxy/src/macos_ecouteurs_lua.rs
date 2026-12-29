//! L'ordre des écouteurs `LuaEvents` sous macOS : le pendant d'ecouteurs_lua.rs (voir son en-tête
//! pour le défaut et le correctif), avec la même règle (ecouteurs_lua_regle.rs). Correctif POL à bit
//! (`POL_BIT_ECOUTEURS_LUA`), posé par défaut (`MAC_SANS_ESSAI` ; `poser_essais`, macos.rs), pas
//! encore essayé avec un PC, et appliqué seulement avec son bit, en partie réseau
//! (`BgdPartieReseau`). En x86_64 (Mac Intel, Rosetta), jamais essayé dans le jeu : posé seulement
//! avec `macos_essai=on`.
//!
//! Relevé dans Civ6_Exe_Child arm64 (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`), avec
//! leurs pendants dans l'exe Windows DX11 1.0.12.74 (base `0x140000000`). HavokScript y est lié à
//! l'exe, sans table d'imports :
//! - la création d'une liste `0x10090fe40` (`140977660`), inscrite sous le nom
//!   `LuaOnlyEvent::lCreate` (`0x100912630`). Son appel de `hks_obj_objlen` (`0x10094f100`, le
//!   symbole exporté `__Z14hks_obj_objlenP9lua_StatePK9HksObject`) sur la table partagée, sa première
//!   valeur liée : `0x10090fe64` (`140977683`) ;
//! - l'appel de l'événement `0x1009103fc` (`140977850`), la méthode `Call` que la création pose sur
//!   chaque liste, avec la table partagée pour première valeur liée (`lua_upvalueindex(1)`). Il
//!   parcourt cette table avec `next` (`0x1009718f4`, sans symbole) en deux appels : le premier, sur
//!   la clé nil, avant la boucle (`0x100910440`), puis un par pas (`0x1009104a4`). Windows n'en a qu'un
//!   (`1409778ac`). `next` a 31 appelants ; ces deux-là sont les seuls de l'appel de l'événement.
//!
//! En x86_64, le même code : création `0x1009b4e20` (appel de `hks_obj_objlen`, `0x1009f1db0`, en
//! `0x1009b4e3d`), `Call` `0x1009b53b0`, `next` `0x100a18bb0` (appels en `0x1009b53ed` et
//! `0x1009b543d`).
//!
//! Chacun de ces trois `bl` (`call rel32`) devient un `bl` (`call`) vers un saut absolu (par `x16`,
//! libre à un appel ; `jmp [rip]` en x86_64) au relais : `taille` pour la création, `suivant` pour les
//! deux du parcours. Les quatre fonctions sont vérifiées entières (empreinte FNV-1a) avant toute
//! écriture, et tout est posé au démarrage, avant que le jeu n'exécute ce code. Sans le bit, ou hors
//! réseau, les relais appellent l'original avec les mêmes arguments.
//!
//! Journal : `ordre des écouteurs Lua : …`.

use super::ecouteurs_lua_regle::{self as regle, Objet, Pas};
use super::journal::log;
use super::{absent, patch, pol, version};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// Une fonction de l'exe : adresse, taille, empreinte FNV-1a de ses octets.
struct Fonction {
    nom: &'static str,
    adresse: usize,
    taille: usize,
    empreinte: u64,
}

struct Jeu {
    creation: Fonction,
    appel: Fonction,
    objlen: Fonction,
    next: Fonction,
    /// L'appel de `objlen` dans la création, et les deux de `next` dans le parcours.
    inscription: usize,
    parcours: [usize; 2],
}

const ARM: Jeu = Jeu {
    creation: Fonction { nom: "LuaOnlyEvent::lCreate", adresse: 0x1_0090_fe40, taille: 0x27c, empreinte: 0xfa91_468d_8c62_c3c1 },
    appel: Fonction { nom: "Call", adresse: 0x1_0091_03fc, taille: 0x334, empreinte: 0x8773_0b64_46c5_75c6 },
    objlen: Fonction { nom: "hks_obj_objlen", adresse: 0x1_0094_f100, taille: 0xd8, empreinte: 0xba78_30dd_b606_a985 },
    next: Fonction { nom: "next", adresse: 0x1_0097_18f4, taille: 0x6c, empreinte: 0x992b_d058_aada_3ad3 },
    inscription: 0x1_0090_fe64,
    parcours: [0x1_0091_0440, 0x1_0091_04a4],
};

const X86: Jeu = Jeu {
    creation: Fonction { nom: "LuaOnlyEvent::lCreate", adresse: 0x1_009b_4e20, taille: 0x250, empreinte: 0xd5cb_2cfe_fcea_bf1f },
    appel: Fonction { nom: "Call", adresse: 0x1_009b_53b0, taille: 0x2f0, empreinte: 0x10e1_c104_f1d0_3efe },
    objlen: Fonction { nom: "hks_obj_objlen", adresse: 0x1_009f_1db0, taille: 0x120, empreinte: 0x59cf_3a52_6190_cb63 },
    next: Fonction { nom: "next", adresse: 0x1_00a1_8bb0, taille: 0x50, empreinte: 0x9f3c_b4b7_0b1f_0474 },
    inscription: 0x1_009b_4e3d,
    parcours: [0x1_009b_53ed, 0x1_009b_543d],
};

const EST_X86: bool = cfg!(target_arch = "x86_64");
const JEU: Jeu = if EST_X86 { X86 } else { ARM };

static SLIDE: AtomicUsize = AtomicUsize::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 20;

/// `hks_obj_objlen(L, t)` : le compte rendu dans `w0` (`eax`), que l'appelant lit seul.
type Taille = unsafe extern "C-unwind" fn(usize, *const Objet) -> u32;
/// `next(L, t, clé, valeur)`.
type Suivant = unsafe extern "C-unwind" fn(usize, *const Objet, *mut Objet, *mut Objet);

fn image(a: usize) -> usize {
    (a as isize + SLIDE.load(Ordering::Relaxed) as isize) as usize
}

fn log_limite(msg: &str) {
    if LOGS.fetch_add(1, Ordering::Relaxed) < MAX_LOGS {
        log(&format!("ordre des écouteurs Lua : {msg}"));
    }
}

fn actif() -> bool {
    pol::BgdPolBits() & version::POL_BIT_ECOUTEURS_LUA != 0 && absent::BgdPartieReseau() != 0
}

unsafe fn originales() -> (Taille, Suivant) {
    (
        std::mem::transmute::<usize, Taille>(image(JEU.objlen.adresse)),
        std::mem::transmute::<usize, Suivant>(image(JEU.next.adresse)),
    )
}

/// Remplace `#t` quand la création range une nouvelle liste (`regle::taille`).
unsafe extern "C-unwind" fn taille(l: usize, t: *const Objet) -> u32 {
    let (objlen, next) = originales();
    let n = objlen(l, t);
    if !actif() {
        return n;
    }
    let (m, ecart) = regle::taille(n as usize, |k, v| next(l, t, k, v));
    if let Some(listes) = ecart {
        log_limite(&format!(
            "la nouvelle liste d'un contexte va à l'indice {}, après la dernière, et non dans un trou en {} ({listes} listes)",
            m + 1,
            n as usize + 1
        ));
    }
    m as u32
}

/// Remplace `next` dans le parcours des listes d'un événement (`regle::suivant`).
unsafe extern "C-unwind" fn suivant(l: usize, t: *const Objet, k: *mut Objet, v: *mut Objet) {
    let (_, next) = originales();
    if actif() {
        if let Pas::Fait { desordre } = regle::suivant(k, v, |a, b| next(l, t, a, b)) {
            if let Some(listes) = desordre {
                log_limite(&format!("les {listes} listes d'un événement appelées dans l'ordre de leur création, et non dans celui de la table"));
            }
            return;
        }
    }
    next(l, t, k, v)
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Les quatre fonctions, entières, dans l'image chargée à `slide`.
unsafe fn verifier(j: &Jeu, slide: isize) -> Result<(), String> {
    for f in [&j.creation, &j.appel, &j.objlen, &j.next] {
        let a = (f.adresse as isize + slide) as usize;
        if fnv(std::slice::from_raw_parts(a as *const u8, f.taille)) != f.empreinte {
            return Err(format!("exe inattendu ({} en {:#x}), rien posé", f.nom, f.adresse));
        }
    }
    Ok(())
}

/// `bl` arm64 (±128 Mo) ou `call rel32` x86_64 (±2 Go) de `depuis` vers `vers`, s'il est à portée.
fn appel(depuis: usize, vers: usize) -> Option<Vec<u8>> {
    if EST_X86 {
        patch::rel32_x86(0xe8, depuis, vers).map(|b| b.to_vec())
    } else {
        patch::branche(depuis, vers).map(|b| (u32::from_le_bytes(b) | 0x8000_0000).to_le_bytes().to_vec())
    }
}

/// Distance de la page aux sites : 120 Mo en arm64 ; 1 Go en x86_64, où 240 Mo de l'exe suivent les sites.
const PORTEE: usize = if EST_X86 { 1 << 30 } else { 120 << 20 };

/// Place de chaque saut dans la page : vers `taille`, puis vers `suivant`.
const PLACE: usize = 0x10;

/// Appelé au démarrage par `poser_essais` (macos.rs), avant que le jeu n'exécute ce code.
pub unsafe fn installer(slide: isize) -> Result<String, String> {
    verifier(&JEU, slide)?;
    SLIDE.store(slide as usize, Ordering::Relaxed);
    let mut page = patch::jump(taille as Taille as usize);
    page.resize(PLACE, 0);
    page.extend(patch::jump(suivant as Suivant as usize));
    let p = patch::executable_near(&page, image(JEU.inscription), PORTEE)?;
    let hors = || "page hors de portée, rien posé".to_string();
    // Le parcours d'abord : la création seule ne ferait que changer des indices.
    let mut ecritures = Vec::new();
    for site in JEU.parcours {
        ecritures.push((site, appel(image(site), p + PLACE).ok_or_else(hors)?));
    }
    ecritures.push((JEU.inscription, appel(image(JEU.inscription), p).ok_or_else(hors)?));
    let mut methode = "";
    for (site, octets) in &ecritures {
        methode = patch::write_code(image(*site), octets).map_err(|e| format!("écriture en {site:#x} : {e}"))?;
    }
    Ok(format!(
        "listes appelées dans l'ordre de leur création, correctifs POL actifs en réseau (création {:#x}, parcours {:#x} et {:#x}) ({methode})",
        JEU.inscription, JEU.parcours[0], JEU.parcours[1]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home)
            .join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child");
        std::fs::read(p).ok()
    }

    fn mot(t: &[u8], a: usize) -> u32 {
        let o = a - 0x1_0000_0000;
        u32::from_le_bytes(t[o..o + 4].try_into().unwrap())
    }

    /// Les fonctions de l'exe 1.4.6, les trois appels redirigés, et `objlen` sous son symbole. Dans la
    /// tranche arm64, une adresse de `__TEXT` moins `0x100000000` est son décalage.
    #[test]
    fn sites_de_l_exe_arm64() {
        let Some(b) = exe() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        unsafe { verifier(&ARM, t.as_ptr() as isize - 0x1_0000_0000) }.unwrap();
        assert_eq!(patch::cible_branche(ARM.inscription, mot(t, ARM.inscription)), Some(ARM.objlen.adresse));
        for site in ARM.parcours {
            assert_eq!(patch::cible_branche(site, mot(t, site)), Some(ARM.next.adresse));
            assert_eq!(mot(t, site) >> 26, 0x25, "bl");
        }
        let nom = b"__Z14hks_obj_objlenP9lua_StatePK9HksObject\0";
        assert!(t.windows(nom.len()).any(|w| w == nom));
        // Le nom inscrit, et la création désignée juste avant lui (`adrp x1 ; add x1, #0xe40`).
        let o = t.windows(23).position(|w| w == b"\0LuaOnlyEvent::lCreate\0").unwrap() + 1;
        assert_eq!(o, 0x195_e259);
        assert_eq!((mot(t, 0x1_0091_2624), mot(t, 0x1_0091_2628)), (0xb0ff_ffe1, 0x9139_0021), "adrp x1, 0x10090f000 ; add x1, x1, #0xe40");
    }

    /// Tranche x86_64 d'un binaire universel (macho.rs n'a que `tranche_arm64`). Là aussi, une adresse
    /// de `__TEXT` moins `0x100000000` est son décalage.
    fn tranche_x86_64(b: &[u8]) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let e = (0..be(4)).map(|i| 8 + 20 * i).find(|&e| be(e) == 0x0100_0007).expect("tranche x86_64");
        &b[be(e + 8)..be(e + 8) + be(e + 12)]
    }

    /// Les mêmes fonctions en x86_64 : les deux de la création et du parcours n'appellent `objlen` et
    /// `next` qu'aux trois sites, et aucun `call`/`jmp rel32` du jeu n'arrive dans une instruction remplacée.
    #[test]
    fn sites_de_l_exe_x86_64() {
        let Some(b) = exe() else { return };
        let t = tranche_x86_64(&b);
        unsafe { verifier(&X86, t.as_ptr() as isize - 0x1_0000_0000) }.unwrap();
        let o = |a: usize| a - 0x1_0000_0000;
        assert_eq!(t[o(X86.inscription)..][..5], [0xe8, 0x6e, 0xcf, 0x03, 0x00]);
        assert_eq!(t[o(X86.parcours[0])..][..5], [0xe8, 0xbe, 0x37, 0x06, 0x00]);
        assert_eq!(t[o(X86.parcours[1])..][..5], [0xe8, 0x6e, 0x37, 0x06, 0x00]);
        let appels = |f: &Fonction, vers: usize| -> Vec<usize> {
            (f.adresse..f.adresse + f.taille - 4)
                .filter(|&a| t[o(a)] == 0xe8 && patch::cible_rel32_x86(a, &t[o(a)..o(a) + 5]) == Some(vers))
                .collect()
        };
        assert_eq!(appels(&X86.creation, X86.objlen.adresse), [X86.inscription]);
        assert_eq!(appels(&X86.appel, X86.next.adresse), X86.parcours);
        let sites = [X86.inscription, X86.parcours[0], X86.parcours[1]];
        for a in 0x1_0000_0000..0x1_0192_2000 {
            if let Some(c) = patch::cible_rel32_x86(a, &t[o(a)..o(a) + 5]) {
                assert!(!sites.iter().any(|s| (s + 1..s + 5).contains(&c)), "{a:#x} arrive en {c:#x}");
            }
        }
        // La création inscrite sous son nom : `lea rsi, création ; lea rcx, nom`.
        let lea = |a: usize| (a as i64 + 7 + i32::from_le_bytes(t[o(a) + 3..][..4].try_into().unwrap()) as i64) as usize;
        assert_eq!((lea(0x1_009b_791e), lea(0x1_009b_7925)), (X86.creation.adresse, 0x1_01b0_bfbf));
        assert_eq!(&t[o(0x1_01b0_bfbf)..][..22], b"LuaOnlyEvent::lCreate\0");
    }

    /// Fonctions du jeu appelées par adresse : voir cibles_mac.rs.
    #[test]
    fn cibles_des_appels_directs() {
        super::super::cibles::verifier(
            "Civ6_Exe_Child",
            &[("hks_obj_objlen", ARM.objlen.adresse, X86.objlen.adresse), ("next", ARM.next.adresse, X86.next.adresse)],
        );
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn page() {
        assert!(patch::jump(0).len() <= PLACE);
        assert_eq!(appel(0x1000, 0x2000), Some(vec![0xe8, 0xfb, 0x0f, 0, 0]));
        assert_eq!(appel(0x1000, 0x1000 + (3 << 30)), None);
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn page() {
        assert_eq!(patch::jump(0).len(), PLACE);
        assert_eq!(appel(0x1000, 0x2000), Some(0x9400_0400u32.to_le_bytes().to_vec()));
        assert_eq!(appel(0x1000, 0x1000 + (200 << 20)), None);
    }
}
