//! `numeros_serie` sous macOS : le pendant de numeros_serie.rs (voir son en-tête), règle commune
//! (numeros_serie_regle.rs). Correctif à bit (`POL_BIT_NUMEROS_SERIE`, version.rs) : en arm64, posé par
//! défaut (`MAC_SANS_ESSAI` ; `poser_essais`, macos.rs), pas encore essayé avec un PC ; en x86_64, posé
//! seulement avec `macos_essai=on`, jamais essayé dans le jeu.
//!
//! Retrouvé dans GameCore_XP2 arm64 (Civ6 Aspyr 1.4.6), adresses relatives à l'image : les quinze
//! prises de place, comme sous Windows, finissent par
//!
//! ```text
//! ldr w8, [x19, #0x28]        ; le compteur du conteneur
//! add w8, w8, #0x10, lsl #12  ; une série de plus
//! str w8, [x19, #0x28]
//! orr w0, w8, w21             ; le numéro rendu : la série et la place
//! ldp x29, x30, [sp, #0x20]   ; épilogue, jusqu'au ret
//! ```
//!
//! (`w9`, et la place dans `w8`, en `0x825b80`). Aucune autre suite de ce genre, et aucun saut du jeu
//! vers la deuxième ou la troisième instruction. Les trois premières deviennent `bl` vers une page
//! proche (puis le relais de ce registre) et deux `nop` : le relais passe le conteneur à `numero`, rend
//! le compteur dans `w8` ou `w9` et garde `x0`-`x17` ; le `orr` reste. `x30`, que le `bl` écrase, est
//! relu par l'épilogue.
//!
//! Le tour est lu comme sous Windows, dans le jeu : la globale `0x1390218` (`__DATA,__common`), lue par
//! celle des deux fonctions Lua `GetCurrentGameTurn` qui lit le jeu (`0x78df04`), champ `+0xc8`
//! (Windows `+0xc0`). L'autre (`0xe5f08`) lit la copie, `+0x34` de l'objet que rend `0x83748`.
//!
//! En x86_64 (Rosetta, Mac Intel), les quinze mêmes prises, avec les mêmes onze octets, conteneur `rbx` :
//!
//! ```text
//! mov eax, 0x10000
//! add eax, [rbx + 0x28]
//! mov [rbx + 0x28], eax
//! or eax, r12d                ; la place (dans ecx en 0x801a28), puis l'épilogue
//! ```
//!
//! Les trois premières deviennent `call` vers une page proche (puis `relais`) et six `nop` : le relais rend
//! le compteur dans `eax` et garde les autres registres ; le `or` reste, et réécrit les drapeaux. Le tour :
//! globale `0x13dc0b0`, lue par `GetCurrentGameTurn` en `0x7907b0`, même champ `+0xc8`.

use super::journal::log;
use super::numeros_serie_regle as regle;
use super::{absent_reactivation, patch, pol};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Les quatorze prises qui comptent dans `w8` (arm64).
#[cfg(any(target_arch = "aarch64", test))]
const SITES_W8: [usize; 14] = [
    0x7778, 0x335cf4, 0x3da964, 0x745974, 0x81ea58, 0x8530a8, 0x8b4b90, 0x95c968, 0x984018, 0x98ab90, 0xa6523c, 0xa9d154, 0xa9d390,
    0xb43164,
];
/// La prise qui compte dans `w9`.
#[cfg(any(target_arch = "aarch64", test))]
const SITE_W9: usize = 0x825b80;

#[cfg(any(target_arch = "aarch64", test))]
const SUITE_W8: [u32; 5] = [
    0xb940_2a68, // ldr w8, [x19, #0x28]
    0x1140_4108, // add w8, w8, #0x10, lsl #12
    0xb900_2a68, // str w8, [x19, #0x28]
    0x2a15_0100, // orr w0, w8, w21
    0xa942_7bfd, // ldp x29, x30, [sp, #0x20]
];
#[cfg(any(target_arch = "aarch64", test))]
const SUITE_W9: [u32; 5] = [
    0xb940_2a69, // ldr w9, [x19, #0x28]
    0x1140_4129, // add w9, w9, #0x10, lsl #12
    0xb900_2a69, // str w9, [x19, #0x28]
    0x2a08_0120, // orr w0, w9, w8
    0xa941_7bfd, // ldp x29, x30, [sp, #0x10]
];
/// Les instructions remplacées : `ldr`, `add`, `str`.
#[cfg(any(target_arch = "aarch64", test))]
const REMPLACEES: usize = 3 * 4;

/// `GetCurrentGameTurn` qui lit le jeu.
#[cfg(any(target_arch = "aarch64", test))]
const LECTURE: usize = 0x78df04;
#[cfg(any(target_arch = "aarch64", test))]
const LECTURE_MOTS: [u32; 5] = [
    0xf000_6008, // adrp x8, #0x1390000
    0x9108_6108, // add x8, x8, #0x218
    0xf940_0108, // ldr x8, [x8] : le jeu
    0xf940_2409, // ldr x9, [x0, #0x48]
    0xbd40_c900, // ldr s0, [x8, #0xc8] : le tour
];
#[cfg(any(target_arch = "aarch64", test))]
const ARM_JEU: usize = 0x1390218;
/// La globale du jeu, et la place du tour dans le jeu (la même dans les deux tranches).
#[cfg(target_arch = "aarch64")]
const JEU: usize = ARM_JEU;
#[cfg(target_arch = "x86_64")]
const JEU: usize = x86::JEU;
const CHAMP_TOUR: usize = 0xc8;

/// Adresse de la globale du jeu, une fois les prises détournées.
static GLOBALE: AtomicUsize = AtomicUsize::new(0);

/// Le tour du jeu ; rien tant que le jeu n'existe pas.
unsafe fn tour() -> Option<i32> {
    let g = GLOBALE.load(Ordering::Relaxed);
    if g == 0 {
        return None;
    }
    let jeu = std::ptr::read_unaligned(g as *const usize);
    if jeu == 0 {
        return None;
    }
    Some(std::ptr::read_unaligned((jeu + CHAMP_TOUR) as *const i32))
}

/// À la place de la lecture, de l'ajout et de l'écriture : le compteur du conteneur après cette prise
/// (numeros_serie_regle.rs).
unsafe extern "C" fn numero(conteneur: usize) -> u32 {
    let t = if pol::bit(super::version::POL_BIT_NUMEROS_SERIE) && absent_reactivation::partie_reseau() { tour() } else { None };
    regle::numero(conteneur, t, log)
}

/// Relais arm64 d'un registre : atteint par le `bl` d'une prise (via la page proche, qui ne touche que
/// `x16`), il rend le compteur dans ce registre et revient par `ret` aux deux `nop`.
#[cfg(target_arch = "aarch64")]
macro_rules! relais {
    ($nom:ident, $reg:literal) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $nom() {
            core::arch::naked_asm!(
                "sub sp, sp, #0xb0",
                "stp x0, x1, [sp, #0x00]",
                "stp x2, x3, [sp, #0x10]",
                "stp x4, x5, [sp, #0x20]",
                "stp x6, x7, [sp, #0x30]",
                "stp x8, x9, [sp, #0x40]",
                "stp x10, x11, [sp, #0x50]",
                "stp x12, x13, [sp, #0x60]",
                "stp x14, x15, [sp, #0x70]",
                "stp x16, x17, [sp, #0x80]",
                "stp x29, x30, [sp, #0x90]",
                "add x29, sp, #0x90",
                "mov x0, x19",
                "bl {numero}",
                "str w0, [sp, #0xa0]",
                "ldp x0, x1, [sp, #0x00]",
                "ldp x2, x3, [sp, #0x10]",
                "ldp x4, x5, [sp, #0x20]",
                "ldp x6, x7, [sp, #0x30]",
                "ldp x8, x9, [sp, #0x40]",
                "ldp x10, x11, [sp, #0x50]",
                "ldp x12, x13, [sp, #0x60]",
                "ldp x14, x15, [sp, #0x70]",
                "ldp x16, x17, [sp, #0x80]",
                "ldp x29, x30, [sp, #0x90]",
                concat!("ldr ", $reg, ", [sp, #0xa0]"),
                "add sp, sp, #0xb0",
                "ret",
                numero = sym numero,
            );
        }
    };
}
#[cfg(target_arch = "aarch64")]
relais!(relais_w8, "w8");
#[cfg(target_arch = "aarch64")]
relais!(relais_w9, "w9");

/// Les douze octets écrits en `site` : `bl page`, puis deux `nop`.
#[cfg(any(target_arch = "aarch64", test))]
fn remplacement(site: usize, page: usize) -> Option<[u8; REMPLACEES]> {
    let bl = u32::from_le_bytes(patch::branche(site, page)?) | 0x8000_0000;
    let mut o = [0u8; REMPLACEES];
    for (k, m) in [bl, 0xd503_201f, 0xd503_201f].into_iter().enumerate() {
        o[4 * k..4 * k + 4].copy_from_slice(&m.to_le_bytes());
    }
    Some(o)
}

/// Where the relay of this site starts in the page: the one for `w9` comes second. By the site, never by
/// the address of `SUITE_W9`: a constant has none of its own, the compiler may keep it once or twice. Twice,
/// the site got the relay for `w8`, and each natural wonder of several tiles the number below its own.
#[cfg(any(target_arch = "aarch64", test))]
fn relay_of(site: usize, second: usize) -> usize {
    if site == SITE_W9 { second } else { 0 }
}

#[cfg(any(target_arch = "x86_64", test))]
mod x86 {
    use super::patch;

    /// Chaque prise : début des trois instructions, puis début et empreinte FNV-1a 64 de la fonction.
    pub const SITES: [(usize, usize, u64); 15] = [
        (0x7d5e, 0x7bd0, 0xe92a_95ef_7818_4448),
        (0x3214ee, 0x321360, 0x1da0_2779_fe98_ee96),
        (0x3cec9e, 0x3ceb10, 0x83ae_6013_b6d9_181f),
        (0x75328e, 0x753100, 0x1a61_4859_36b9_e595),
        (0x7fa68e, 0x7fa500, 0x8521_2060_0840_fd65),
        (0x801a28, 0x801890, 0xebd5_a64b_c213_8bf8),
        (0x831fce, 0x831e40, 0x344d_9f0e_998f_e9ed),
        (0x89872e, 0x8985a0, 0xb28d_b194_f66b_ff85),
        (0x94ce5e, 0x94ccd0, 0xf035_bc87_0712_c2d0),
        (0x976bfe, 0x976a70, 0xd7a5_adf3_933c_791b),
        (0x97dc6e, 0x97dae0, 0x41c9_5290_0596_adb9),
        (0xa6730e, 0xa67180, 0xa440_dbd5_954f_ee6a),
        (0xaa22ae, 0xaa2120, 0xb3d9_3987_805c_29a0),
        (0xaa24ee, 0xaa2360, 0x412c_ec12_7333_8477),
        (0xb5071e, 0xb50590, 0xe3d0_4e75_b674_a606),
    ];
    /// Taille de chacune de ces fonctions, bourrage compris.
    pub const TAILLE: usize = 0x1b0;

    /// Les trois instructions remplacées, les mêmes à chaque site.
    pub const SUITE: [u8; 11] = [
        0xb8, 0x00, 0x00, 0x01, 0x00, // mov eax, 0x10000
        0x03, 0x43, 0x28, // add eax, [rbx + 0x28]
        0x89, 0x43, 0x28, // mov [rbx + 0x28], eax
    ];

    /// `GetCurrentGameTurn` qui lit le jeu.
    pub const LECTURE: usize = 0x7907b0;
    pub const LECTURE_OCTETS: [u8; 26] = [
        0x55, // push rbp
        0x48, 0x89, 0xe5, // mov rbp, rsp
        0x48, 0x8d, 0x05, 0xf5, 0xb8, 0xc4, 0x00, // lea rax, [rip + 0xc4b8f5] : la globale
        0x48, 0x8b, 0x00, // mov rax, [rax] : le jeu
        0x48, 0x8b, 0x4f, 0x48, // mov rcx, [rdi + 0x48]
        0xf2, 0x0f, 0x2a, 0x80, 0xc8, 0x00, 0x00, 0x00, // cvtsi2sd xmm0, dword ptr [rax + 0xc8] : le tour
    ];
    pub const JEU: usize = 0x13dc0b0;

    pub fn fnv(octets: &[u8]) -> u64 {
        octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
    }

    /// Les onze octets écrits en `site` : `call page`, puis six `nop`.
    pub fn remplacement(site: usize, page: usize) -> Option<[u8; SUITE.len()]> {
        let mut o = [0x90; SUITE.len()];
        o[..5].copy_from_slice(&patch::rel32_x86(0xe8, site, page)?);
        Some(o)
    }
}

/// x86_64 : atteint par le `call` d'une prise (via la page proche, qui ne touche aucun registre), avec
/// `rsp` aligné sur 16 avant ce `call`. Rend le compteur dans `eax`, garde les autres registres volatils
/// (`rcx` est la place en `0x801a28`).
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
unsafe extern "C" fn relais() {
    core::arch::naked_asm!(
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "sub rsp, 0x108",
        "movups [rsp + 0x00], xmm0",
        "movups [rsp + 0x10], xmm1",
        "movups [rsp + 0x20], xmm2",
        "movups [rsp + 0x30], xmm3",
        "movups [rsp + 0x40], xmm4",
        "movups [rsp + 0x50], xmm5",
        "movups [rsp + 0x60], xmm6",
        "movups [rsp + 0x70], xmm7",
        "movups [rsp + 0x80], xmm8",
        "movups [rsp + 0x90], xmm9",
        "movups [rsp + 0xa0], xmm10",
        "movups [rsp + 0xb0], xmm11",
        "movups [rsp + 0xc0], xmm12",
        "movups [rsp + 0xd0], xmm13",
        "movups [rsp + 0xe0], xmm14",
        "movups [rsp + 0xf0], xmm15",
        "mov rdi, rbx",
        "call {numero}",
        "movups xmm0, [rsp + 0x00]",
        "movups xmm1, [rsp + 0x10]",
        "movups xmm2, [rsp + 0x20]",
        "movups xmm3, [rsp + 0x30]",
        "movups xmm4, [rsp + 0x40]",
        "movups xmm5, [rsp + 0x50]",
        "movups xmm6, [rsp + 0x60]",
        "movups xmm7, [rsp + 0x70]",
        "movups xmm8, [rsp + 0x80]",
        "movups xmm9, [rsp + 0x90]",
        "movups xmm10, [rsp + 0xa0]",
        "movups xmm11, [rsp + 0xb0]",
        "movups xmm12, [rsp + 0xc0]",
        "movups xmm13, [rsp + 0xd0]",
        "movups xmm14, [rsp + 0xe0]",
        "movups xmm15, [rsp + 0xf0]",
        "add rsp, 0x108",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "ret",
        numero = sym numero,
    );
}

/// Vérifie tout, alloue la page proche et rend les octets à écrire à chaque site ; n'écrit rien dans le jeu.
#[cfg(target_arch = "aarch64")]
unsafe fn preparer(base: usize) -> Result<Vec<(usize, [u8; REMPLACEES])>, String> {
    let mots = |a: usize, n: usize| std::slice::from_raw_parts((base + a) as *const u32, n);
    if mots(LECTURE, LECTURE_MOTS.len()) != LECTURE_MOTS {
        return Err(format!("version inattendue (lecture du tour en {LECTURE:#x}), aucun détour"));
    }
    let suites = SITES_W8.iter().map(|&s| (s, &SUITE_W8)).chain([(SITE_W9, &SUITE_W9)]);
    if let Some((s, _)) = suites.clone().find(|&(s, suite)| mots(s, suite.len()) != suite) {
        return Err(format!("version inattendue (prise de place en {s:#x}), aucun détour"));
    }
    let mut sauts = patch::jump(relais_w8 as *const () as usize);
    let page_w9 = sauts.len();
    sauts.extend(patch::jump(relais_w9 as *const () as usize));
    let page = patch::executable_near(&sauts, base + (SITES_W8[0] + SITES_W8[SITES_W8.len() - 1]) / 2, 120 << 20)?;
    suites
        .map(|(s, _)| remplacement(base + s, page + relay_of(s, page_w9)).map(|o| (s, o)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "relais hors de portée, aucun détour".into())
}

#[cfg(target_arch = "x86_64")]
unsafe fn preparer(base: usize) -> Result<Vec<(usize, [u8; x86::SUITE.len()])>, String> {
    let octets = |a: usize, n: usize| std::slice::from_raw_parts((base + a) as *const u8, n);
    if octets(x86::LECTURE, x86::LECTURE_OCTETS.len()) != x86::LECTURE_OCTETS {
        return Err(format!("version inattendue (lecture du tour en {:#x}), aucun détour", x86::LECTURE));
    }
    for &(s, debut, empreinte) in &x86::SITES {
        if octets(s, x86::SUITE.len()) != x86::SUITE || x86::fnv(octets(debut, x86::TAILLE)) != empreinte {
            return Err(format!("version inattendue (prise de place en {s:#x}), aucun détour"));
        }
    }
    let page = patch::executable_near(&patch::jump(relais as *const () as usize), base + x86::SITES[0].0, 1 << 30)?;
    let octets = x86::SITES.iter().map(|&(s, ..)| x86::remplacement(base + s, page).map(|o| (s, o))).collect::<Option<Vec<_>>>();
    octets.ok_or_else(|| "relais hors de portée, aucun détour".into())
}

pub unsafe fn installer(base: usize) -> Result<String, String> {
    let octets = preparer(base)?;
    GLOBALE.store(base + JEU, Ordering::Relaxed);
    // Une écriture qui échoue en laisse d'autres posées : le bit est alors refusé, et sans lui
    // `numero` fait comme le jeu d'origine.
    let mut methode = "";
    for (s, o) in &octets {
        methode = patch::write_code(base + s, o).map_err(|e| format!("écriture en {s:#x} : {e}"))?;
    }
    Ok(format!(
        "{} prises de place détournées, série au moins à la base du tour ({} par tour ; tour lu en {JEU:#x}, champ +{CHAMP_TOUR:#x}) (POL, en réseau) ({methode})",
        octets.len(),
        regle::PAR_TOUR
    ))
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

    /// The site that counts in `w9` gets the second relay, the fourteen others the first.
    #[test]
    fn relay_by_site() {
        assert_eq!(relay_of(SITE_W9, 16), 16);
        assert!(SITES_W8.iter().all(|&s| relay_of(s, 16) == 0));
    }

    #[test]
    fn octets_ecrits() {
        let o = remplacement(0x10_0000, 0x10_1000).unwrap();
        let m = |k: usize| u32::from_le_bytes(o[4 * k..4 * k + 4].try_into().unwrap());
        assert_eq!((m(0), m(1), m(2)), (0x9400_0400, 0xd503_201f, 0xd503_201f));
        assert!(remplacement(0x10_0000, 0x10_0000 + (200 << 20)).is_none(), "hors de portée");
    }

    /// Les quinze prises, ni plus ni moins (`ldr wN, [xM, #0x28]` puis `add wN, wN, #0x10, lsl #12`,
    /// quels que soient les registres), aucun saut vers leur intérieur, et la lecture du tour.
    #[test]
    fn prises_et_tour_du_jeu_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        const TEXTE: (usize, usize) = (0xcb8, 0xfc93a8);
        let ajout = |m: u32| m & 0xffff_fc00 == 0x1140_4000 && (m >> 5) & 31 == m & 31;
        let lecture = |m: u32, r: u32| m & 0xffff_fc00 == 0xb940_2800 && m & 31 == r;
        let mut trouvees: Vec<usize> =
            (TEXTE.0 / 4 + 1..TEXTE.1 / 4).map(|i| 4 * i).filter(|&a| ajout(mot(a)) && lecture(mot(a - 4), mot(a) & 31)).map(|a| a - 4).collect();
        trouvees.sort();
        let mut attendues: Vec<usize> = SITES_W8.iter().copied().chain([SITE_W9]).collect();
        attendues.sort();
        assert_eq!(trouvees, attendues);
        for &s in &SITES_W8 {
            assert!((0..5).all(|k| mot(s + 4 * k) == SUITE_W8[k]), "{s:#x}");
        }
        assert!((0..5).all(|k| mot(SITE_W9 + 4 * k) == SUITE_W9[k]));
        for a in (TEXTE.0 / 4..TEXTE.1 / 4).map(|i| 4 * i) {
            let m = mot(a);
            let c = patch::cible_branche(a, m).or_else(|| {
                let rel19 = (((m >> 5) & 0x7_ffff) << 13) as i32 >> 13;
                (m & 0xff00_0010 == 0x5400_0000 || m & 0x7e00_0000 == 0x3400_0000).then(|| (a as i64 + rel19 as i64 * 4) as usize)
            });
            if let Some(c) = c {
                assert!(!attendues.iter().any(|&s| s < c && c < s + REMPLACEES), "saut de {a:#x} vers {c:#x}");
            }
        }
        // La lecture du tour : adrp + add donnent la globale, le ldr le champ.
        assert!((0..5).all(|k| mot(LECTURE + 4 * k) == LECTURE_MOTS[k]));
        let adrp = mot(LECTURE);
        let imm = ((((adrp >> 5) & 0x7_ffff) << 2 | (adrp >> 29) & 3) << 11) as i32 >> 11;
        let page = (LECTURE & !0xfff) as i64 + ((imm as i64) << 12);
        assert_eq!(page as usize + ((mot(LECTURE + 4) >> 10) & 0xfff) as usize, ARM_JEU);
        assert_eq!(((mot(LECTURE + 16) >> 10) & 0xfff) as usize * 4, CHAMP_TOUR);
    }

    /// Tranche x86_64 d'un binaire universel.
    fn tranche_x86_64(b: &[u8]) -> Option<&[u8]> {
        let be = |o: usize| b.get(o..o + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap()));
        if be(0)? != 0xcafe_babe {
            return None;
        }
        (0..be(4)? as usize).find_map(|i| {
            let e = 8 + 20 * i;
            (be(e)? == 0x0100_0007).then(|| b.get(be(e + 8)? as usize..(be(e + 8)? + be(e + 12)?) as usize)).flatten()
        })
    }

    /// Sauts (départ, cible) : tout `call`, `jmp` ou `jcc rel32` possible de `__text`, à chaque octet, et tout
    /// `jmp` ou `jcc rel8` possible de `fonctions` (début, taille).
    fn sauts_x86_64(t: &[u8], fonctions: impl Iterator<Item = (usize, usize)>) -> Vec<(usize, usize)> {
        const TEXTE: (usize, usize) = (0x1020, 0x1019ead);
        let mut v = Vec::new();
        for a in TEXTE.0..TEXTE.1 - 6 {
            let q = match (t[a], t[a + 1]) {
                (0xe8 | 0xe9, _) => a + 1,
                (0x0f, 0x80..=0x8f) => a + 2,
                _ => continue,
            };
            let c = (q + 4) as i64 + i32::from_le_bytes(t[q..q + 4].try_into().unwrap()) as i64;
            v.push((a, c as usize));
        }
        for (debut, taille) in fonctions {
            let courts = (debut..debut + taille).filter(|&a| matches!(t[a], 0xeb | 0x70..=0x7f));
            v.extend(courts.map(|a| (a, (a as i64 + 2 + t[a + 1] as i8 as i64) as usize)));
        }
        v
    }

    #[test]
    fn octets_ecrits_x86_64() {
        let o = x86::remplacement(0x10_0000, 0x10_1000).unwrap();
        assert_eq!(o, [0xe8, 0xfb, 0x0f, 0, 0, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90]);
        assert_eq!(patch::cible_rel32_x86(0x10_0000, &o), Some(0x10_1000));
        assert!(x86::remplacement(0x10_0000, 0x10_0000 + (3 << 30)).is_none(), "hors de portée");
    }

    /// Les quinze prises x86_64, ni plus ni moins, leur fonction, le `or` qui suit, aucun saut vers leur
    /// intérieur, et la lecture du tour.
    #[test]
    fn prises_et_tour_du_jeu_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = tranche_x86_64(&b).expect("tranche x86_64");
        let n = x86::SUITE.len();
        let trouvees: Vec<usize> = (0x1020..0x1019ead - n).filter(|&a| t[a..a + n] == x86::SUITE).collect();
        assert_eq!(trouvees, x86::SITES.map(|s| s.0));
        for (s, debut, empreinte) in x86::SITES {
            let e = x86::fnv(&t[debut..debut + x86::TAILLE]);
            assert_eq!(e, empreinte, "{debut:#x} : empreinte {e:#x}");
            assert!(debut < s && s + n < debut + x86::TAILLE);
            // or eax, ecx, ou or eax, r12d.
            let ou: &[u8] = if s == 0x801a28 { &[0x09, 0xc8] } else { &[0x44, 0x09, 0xe0] };
            assert!(t[s + n..].starts_with(ou), "{s:#x}");
        }
        for (a, c) in sauts_x86_64(t, x86::SITES.iter().map(|s| (s.1, x86::TAILLE))) {
            // En 0x8019eb, pas un saut : le troisième octet de mov rsi, [rbx + 0x40] (48 8b 73 40).
            let faux = a == 0x8019eb && t[a - 2..a + 2] == [0x48, 0x8b, 0x73, 0x40];
            assert!(faux || !x86::SITES.iter().any(|&(s, ..)| s < c && c < s + n), "saut de {a:#x} vers {c:#x}");
        }
        let l = x86::LECTURE;
        assert_eq!(t[l..l + x86::LECTURE_OCTETS.len()], x86::LECTURE_OCTETS);
        // Le lea (7 octets en +4) donne la globale, le cvtsi2sd le champ.
        assert_eq!(l + 11 + u32::from_le_bytes(t[l + 7..l + 11].try_into().unwrap()) as usize, x86::JEU);
        assert_eq!(u32::from_le_bytes(t[l + 22..l + 26].try_into().unwrap()) as usize, CHAMP_TOUR);
    }
}
