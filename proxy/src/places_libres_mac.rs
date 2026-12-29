//! `places_libres` sous macOS : le pendant de places_libres.rs (voir son en-tête), règle commune
//! (places_libres_regle.rs). Correctif à bit (`POL_BIT_PLACES_LIBRES`, version.rs) : en arm64, posé par
//! défaut (`MAC_SANS_ESSAI` ; `poser_essais`, macos.rs), pas encore essayé avec un PC ; en x86_64, posé
//! seulement avec `macos_essai=on`, jamais essayé dans le jeu.
//!
//! Retrouvé dans GameCore_XP2 arm64 (Civ6 Aspyr 1.4.6), adresses relatives à l'image : neuf fonctions
//! de libération (Windows en a huit : `0x8b5ea0` et `0xa654b8` sont identiques, et l'éditeur de liens
//! de Windows a dû les fusionner) finissent par les mêmes douze instructions, conteneur `x19`, numéro
//! `w20`, place `x22 + x21 * 0x18`, puis l'épilogue :
//!
//! ```text
//! ldr w8, [x19, #0x2c]      ; la tête
//! mov w9, #0x18
//! madd x9, x21, x9, x22     ; la place
//! str w8, [x9, #8]          ; sa suivante : l'ancienne tête
//! str w20, [x19, #0x2c]     ; elle devient la tête
//! ldr w8, [x19, #0x30]
//! cmn w8, #1
//! b.ne +8
//! str w20, [x19, #0x30]     ; et la queue, si la liste était vide
//! ldr w8, [x19, #0x20]
//! sub w8, w8, #1
//! str w8, [x19, #0x20]      ; un objet de moins
//! ldp x29, x30, [sp, #0x30] ; épilogue, jusqu'au ret
//! ```
//!
//! Aucune autre suite de ce genre dans `__text`, même avec d'autres registres. Seul le `b.ne` de la
//! suite saute dedans ; ni `x8`, ni `x9`, ni les drapeaux ne servent après. Chaque suite commence
//! désormais par `bl` vers une page proche (puis `relais`) et `b` vers l'épilogue : `x30`, que le
//! `bl` écrase, est relu par l'épilogue. Le relais garde `x0`-`x17` (`x0` : la valeur rendue par la
//! fonction) et passe le conteneur, la place et le numéro à `rendre`.
//!
//! En x86_64 (Rosetta, Mac Intel), les neuf mêmes fonctions, avec les mêmes 25 octets : conteneur `rbx`,
//! numéro `r14d`, place `r15 + 8 * r12` (`r12` : trois fois le rang dans le morceau) :
//!
//! ```text
//! mov ecx, [rbx + 0x2c]
//! mov [r15 + 8*r12 + 8], ecx
//! mov [rbx + 0x2c], r14d
//! cmp dword ptr [rbx + 0x30], -1
//! jne +4
//! mov [rbx + 0x30], r14d
//! dec dword ptr [rbx + 0x20]
//! ```
//!
//! puis l'épilogue. `rax` est déjà la valeur rendue ; ni `ecx` ni les drapeaux ne servent après. Chaque
//! suite commence désormais par `call` vers une page proche (puis `relais`) et `jmp` vers l'épilogue.

use super::journal::log;
use super::places_libres_regle as regle;
use super::{absent_reactivation, patch, pol};

/// Début des douze instructions dans chaque fonction de libération (arm64).
#[cfg(any(target_arch = "aarch64", test))]
const SITES: [usize; 9] = [0x335e5c, 0x3da624, 0x81eb54, 0x825c8c, 0x8531a4, 0x8b5f84, 0x95ce58, 0x98438c, 0xa6559c];

/// Les douze instructions et l'épilogue, les mêmes à chaque site (le `b.ne` est relatif).
#[cfg(any(target_arch = "aarch64", test))]
const SUITE: [u32; 17] = [
    0xb940_2e68, // ldr w8, [x19, #0x2c]
    0x5280_0309, // mov w9, #0x18
    0x9b09_5aa9, // madd x9, x21, x9, x22
    0xb900_0928, // str w8, [x9, #8]
    0xb900_2e74, // str w20, [x19, #0x2c]
    0xb940_3268, // ldr w8, [x19, #0x30]
    0x3100_051f, // cmn w8, #1
    0x5400_0041, // b.ne +8
    0xb900_3274, // str w20, [x19, #0x30]
    0xb940_2268, // ldr w8, [x19, #0x20]
    0x5100_0508, // sub w8, w8, #1
    0xb900_2268, // str w8, [x19, #0x20]
    0xa943_7bfd, // ldp x29, x30, [sp, #0x30]
    0xa942_4ff4, // ldp x20, x19, [sp, #0x20]
    0xa941_57f6, // ldp x22, x21, [sp, #0x10]
    0xa8c4_5ff8, // ldp x24, x23, [sp], #0x40
    0xd65f_03c0, // ret
];
/// Les douze instructions remplacées, avant l'épilogue.
#[cfg(any(target_arch = "aarch64", test))]
const REMPLACEES: usize = 12 * 4;

/// La place `p`, de numéro `numero`, redevient libre (places_libres_regle.rs).
unsafe extern "C" fn rendre(conteneur: usize, p: usize, numero: u32) {
    let trie = pol::bit(super::version::POL_BIT_PLACES_LIBRES) && absent_reactivation::partie_reseau();
    regle::rendre(conteneur, p, numero, trie, log);
}

/// arm64 : atteint par le `bl` d'un site (via la page proche, qui ne touche que `x16`) : retour par `ret` à
/// l'instruction suivante, le `b` vers l'épilogue.
#[cfg(target_arch = "aarch64")]
#[unsafe(naked)]
unsafe extern "C" fn relais() {
    core::arch::naked_asm!(
        "sub sp, sp, #0xa0",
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
        "mov w1, #0x18",
        "madd x1, x21, x1, x22",
        "mov w2, w20",
        "bl {rendre}",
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
        "add sp, sp, #0xa0",
        "ret",
        rendre = sym rendre,
    );
}

/// `bl` arm64 de `depuis` vers `vers`, s'il est à portée (±128 Mo).
#[cfg(any(target_arch = "aarch64", test))]
fn appel(depuis: usize, vers: usize) -> Option<[u8; 4]> {
    patch::branche(depuis, vers).map(|b| (u32::from_le_bytes(b) | 0x8000_0000).to_le_bytes())
}

/// Les huit octets écrits en `site` : `bl page`, puis `b` vers l'épilogue.
#[cfg(any(target_arch = "aarch64", test))]
fn remplacement(site: usize, page: usize) -> Option<[u8; 8]> {
    let (bl, b) = (appel(site, page)?, patch::branche(site + 4, site + REMPLACEES)?);
    let mut o = [0u8; 8];
    o[..4].copy_from_slice(&bl);
    o[4..].copy_from_slice(&b);
    Some(o)
}

#[cfg(any(target_arch = "x86_64", test))]
mod x86 {
    use super::patch;

    /// Chaque fonction de libération : début des sept instructions, puis début, taille (bourrage compris)
    /// et empreinte FNV-1a 64 de la fonction, qui calcule `rbx`, `r12`, `r14` et `r15`.
    pub const SITES: [(usize, usize, usize, u64); 9] = [
        (0x32164e, 0x321580, 0x100, 0x2ac1_daec_c9c9_d3b0),
        (0x3ce98e, 0x3ce8c0, 0x100, 0xf013_4484_79db_c1b2),
        (0x7fa77e, 0x7fa6b0, 0x100, 0x11f0_7194_91c7_6a55),
        (0x801b1e, 0x801a40, 0x110, 0x751d_151c_b742_6811),
        (0x8320be, 0x831ff0, 0x100, 0x9cd0_7702_f829_e2f6),
        (0x899c2e, 0x899b60, 0x100, 0xd1f5_0e66_d2ae_fc49),
        (0x94d37e, 0x94d2b0, 0x100, 0xe57e_1de6_c3f1_200e),
        (0x976f7e, 0x976eb0, 0x100, 0xbff1_8e14_9dc6_e146),
        (0xa6765e, 0xa67590, 0x100, 0xd1f5_0e66_d2ae_fc49),
    ];

    /// Les sept instructions remplacées, les mêmes à chaque site (en-tête du module).
    pub const SUITE: [u8; 25] = [
        0x8b, 0x4b, 0x2c, // mov ecx, [rbx + 0x2c]
        0x43, 0x89, 0x4c, 0xe7, 0x08, // mov [r15 + 8*r12 + 8], ecx
        0x44, 0x89, 0x73, 0x2c, // mov [rbx + 0x2c], r14d
        0x83, 0x7b, 0x30, 0xff, // cmp dword ptr [rbx + 0x30], -1
        0x75, 0x04, // jne +4
        0x44, 0x89, 0x73, 0x30, // mov [rbx + 0x30], r14d
        0xff, 0x4b, 0x20, // dec dword ptr [rbx + 0x20]
    ];

    pub fn fnv(octets: &[u8]) -> u64 {
        octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
    }

    /// Les sept octets écrits en `site` : `call page`, puis `jmp` court vers l'épilogue.
    pub fn remplacement(site: usize, page: usize) -> Option<[u8; 7]> {
        let c = patch::rel32_x86(0xe8, site, page)?;
        Some([c[0], c[1], c[2], c[3], c[4], 0xeb, (SUITE.len() - 7) as u8])
    }
}

/// x86_64 : atteint par le `call` d'un site (via la page proche, qui ne touche aucun registre), avec
/// `rsp` aligné sur 16 avant ce `call`. Garde tous les registres volatils, `rax` compris.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
unsafe extern "C" fn relais() {
    core::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "sub rsp, 0x100",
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
        "lea rsi, [r15 + 8*r12]",
        "mov edx, r14d",
        "call {rendre}",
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
        "add rsp, 0x100",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "ret",
        rendre = sym rendre,
    );
}

/// Vérifie tout, alloue la page proche et rend les octets à écrire à chaque site ; n'écrit rien dans le jeu.
#[cfg(target_arch = "aarch64")]
unsafe fn preparer(base: usize) -> Result<Vec<(usize, [u8; 8])>, String> {
    for &s in &SITES {
        if std::slice::from_raw_parts((base + s) as *const u32, SUITE.len()) != SUITE {
            return Err(format!("version inattendue (fin de libération en {s:#x}), aucun détour"));
        }
    }
    let milieu = base + (SITES[0] + SITES[SITES.len() - 1]) / 2;
    let page = patch::executable_near(&patch::jump(relais as *const () as usize), milieu, 120 << 20)?;
    let octets = SITES.iter().map(|&s| remplacement(base + s, page).map(|o| (s, o))).collect::<Option<Vec<_>>>();
    octets.ok_or_else(|| "relais hors de portée, aucun détour".into())
}

#[cfg(target_arch = "x86_64")]
unsafe fn preparer(base: usize) -> Result<Vec<(usize, [u8; 7])>, String> {
    let octets = |a: usize, n: usize| std::slice::from_raw_parts((base + a) as *const u8, n);
    for &(s, debut, taille, empreinte) in &x86::SITES {
        if octets(s, x86::SUITE.len()) != x86::SUITE || x86::fnv(octets(debut, taille)) != empreinte {
            return Err(format!("version inattendue (fin de libération en {s:#x}), aucun détour"));
        }
    }
    let page = patch::executable_near(&patch::jump(relais as *const () as usize), base + x86::SITES[0].0, 1 << 30)?;
    let octets = x86::SITES.iter().map(|&(s, ..)| x86::remplacement(base + s, page).map(|o| (s, o))).collect::<Option<Vec<_>>>();
    octets.ok_or_else(|| "relais hors de portée, aucun détour".into())
}

pub unsafe fn installer(base: usize) -> Result<String, String> {
    let octets = preparer(base)?;
    // Une écriture qui échoue en laisse d'autres posées : le bit est alors refusé, et sans lui
    // `rendre` fait comme le jeu d'origine.
    let mut methode = "";
    for (s, o) in &octets {
        methode = patch::write_code(base + s, o).map_err(|e| format!("écriture en {s:#x} : {e}"))?;
    }
    Ok(format!("{} fins de libération détournées, place rendue à son rang (POL, en réseau) ({methode})", octets.len()))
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
    fn octets_ecrits() {
        // bl +0x1000, puis b +0x2c (de site + 4 à site + 0x30).
        let o = remplacement(0x10_0000, 0x10_1000).unwrap();
        assert_eq!(u32::from_le_bytes(o[..4].try_into().unwrap()), 0x9400_0400);
        assert_eq!(u32::from_le_bytes(o[4..].try_into().unwrap()), 0x1400_000b);
        assert_eq!(patch::cible_branche(0x10_0004, 0x1400_000b), Some(0x10_0000 + REMPLACEES));
        assert!(remplacement(0x10_0000, 0x10_0000 + (200 << 20)).is_none(), "hors de portée");
    }

    /// Les neuf suites, ni plus ni moins dans `__text`, et aucun saut du jeu vers leur intérieur sauf
    /// leur propre `b.ne`.
    #[test]
    fn suites_du_jeu_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        const TEXTE: (usize, usize) = (0xcb8, 0xfc93a8);
        let trouvees: Vec<usize> =
            (TEXTE.0 / 4..TEXTE.1 / 4).map(|i| 4 * i).filter(|&a| (0..12).all(|k| mot(a + 4 * k) == SUITE[k])).collect();
        assert_eq!(trouvees, SITES);
        for &s in &SITES {
            assert!((0..SUITE.len()).all(|k| mot(s + 4 * k) == SUITE[k]), "épilogue en {s:#x}");
        }
        // Cibles des b, bl, b.cond, cbz/cbnz et tbz/tbnz.
        let cible = |a: usize, m: u32| -> Option<usize> {
            let rel = |bits: u32, largeur: u32| ((bits << (32 - largeur)) as i32 >> (32 - largeur)) as i64 * 4;
            if let Some(c) = patch::cible_branche(a, m) {
                Some(c)
            } else if m & 0xff00_0010 == 0x5400_0000 || m & 0x7e00_0000 == 0x3400_0000 {
                Some((a as i64 + rel((m >> 5) & 0x7_ffff, 19)) as usize)
            } else if m & 0x7e00_0000 == 0x3600_0000 {
                Some((a as i64 + rel((m >> 5) & 0x3fff, 14)) as usize)
            } else {
                None
            }
        };
        for a in (TEXTE.0 / 4..TEXTE.1 / 4).map(|i| 4 * i) {
            let Some(c) = cible(a, mot(a)) else { continue };
            for &s in &SITES {
                assert!(!(s < c && c < s + REMPLACEES) || (a, c) == (s + 0x1c, s + 0x24), "saut de {a:#x} vers {c:#x}");
            }
        }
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
        // call +0x1000, puis jmp vers site + 25.
        let o = x86::remplacement(0x10_0000, 0x10_1000).unwrap();
        assert_eq!(o, [0xe8, 0xfb, 0x0f, 0, 0, 0xeb, 0x12]);
        assert_eq!(patch::cible_rel32_x86(0x10_0000, &o), Some(0x10_1000));
        assert_eq!(o.len() + o[6] as usize, x86::SUITE.len());
        assert!(x86::remplacement(0x10_0000, 0x10_0000 + (3 << 30)).is_none(), "hors de portée");
    }

    /// Les neuf suites x86_64, ni plus ni moins dans `__text`, leur fonction, leur épilogue, et aucun saut
    /// vers leur intérieur sauf leur propre `jne`.
    #[test]
    fn suites_du_jeu_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = tranche_x86_64(&b).expect("tranche x86_64");
        let n = x86::SUITE.len();
        let trouvees: Vec<usize> = (0x1020..0x1019ead - n).filter(|&a| t[a..a + n] == x86::SUITE).collect();
        assert_eq!(trouvees, x86::SITES.map(|s| s.0));
        for (s, debut, taille, empreinte) in x86::SITES {
            let e = x86::fnv(&t[debut..debut + taille]);
            assert_eq!(e, empreinte, "{debut:#x} : empreinte {e:#x}");
            assert!(debut < s && s + n < debut + taille);
            // add rsp, 8 ; pop rbx, r12, r13, r14, r15, rbp ; ret (sans l'add ni r13 en 0x801b1e).
            let epilogue: &[u8] = if s == 0x801b1e {
                &[0x5b, 0x41, 0x5c, 0x41, 0x5e, 0x41, 0x5f, 0x5d, 0xc3]
            } else {
                &[0x48, 0x83, 0xc4, 0x08, 0x5b, 0x41, 0x5c, 0x41, 0x5d, 0x41, 0x5e, 0x41, 0x5f, 0x5d, 0xc3]
            };
            assert!(t[s + n..].starts_with(epilogue), "épilogue en {s:#x}");
        }
        for (a, c) in sauts_x86_64(t, x86::SITES.iter().map(|s| (s.1, s.2))) {
            for (s, ..) in x86::SITES {
                assert!(!(s < c && c < s + n) || (s..s + n).contains(&a), "saut de {a:#x} vers {c:#x}");
            }
        }
    }
}
