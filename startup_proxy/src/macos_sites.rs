//! Fonctions et appels de l'exe pour macos_loyaute.rs et macos_relecture_sur_place.rs : une fonction
//! reconnue à son empreinte, un appel ou un saut direct lu puis dirigé vers un relais proche.
//! Adresses de l'exe (base `0x100000000`) ou de GameCore (base 0), sans le décalage de chargement.

use super::journal::log;
use super::patch;

pub const EST_X86: bool = cfg!(target_arch = "x86_64");
/// Portée d'un branchement direct, avec de la marge (`bl` arm64 : 128 Mo ; rel32 x86_64 : 2 Go).
const PORTEE: usize = if EST_X86 { 1 << 30 } else { 120 << 20 };

#[derive(Clone, Copy)]
pub struct Fonction {
    pub adresse: usize,
    pub taille: usize,
    pub empreinte: u64,
}

pub const fn f(adresse: usize, taille: usize, empreinte: u64) -> Fonction {
    Fonction { adresse, taille, empreinte }
}

/// FNV-1a, 64 bits.
pub fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Les octets de `f` sont-ils ceux du jeu connu ?
pub unsafe fn connue(f: &Fonction, slide: isize) -> bool {
    fnv(std::slice::from_raw_parts(image(f.adresse, slide) as *const u8, f.taille)) == f.empreinte
}

pub fn image(adresse: usize, slide: isize) -> usize {
    (adresse as isize + slide) as usize
}

/// Cible de l'appel ou du saut direct dont `octets` est l'instruction en `at`.
pub fn cible(x86: bool, at: usize, octets: &[u8]) -> Option<usize> {
    if x86 {
        patch::cible_rel32_x86(at, octets)
    } else {
        patch::cible_branche(at, u32::from_le_bytes(octets.get(..4)?.try_into().ok()?))
    }
}

/// La cible de l'appel ou du saut direct en `at`, en mémoire.
pub unsafe fn cible_en(at: usize) -> Option<usize> {
    cible(EST_X86, at, std::slice::from_raw_parts(at as *const u8, if EST_X86 { 5 } else { 4 }))
}

/// L'instruction en `at` (appel ou saut, gardé tel) dirigée vers `vers`, si c'est à portée.
unsafe fn dirigee(at: usize, vers: usize) -> Option<Vec<u8>> {
    if EST_X86 {
        return patch::rel32_x86(*(at as *const u8), at, vers).map(|b| b.to_vec());
    }
    let lien = *(at as *const u32) & 0x8000_0000;
    patch::branche(at, vers).map(|b| (u32::from_le_bytes(b) | lien).to_le_bytes().to_vec())
}

/// Dirige les appels ou sauts `sites` (adresses en mémoire) vers `hook`, par un seul relais proche.
/// Rien n'est écrit dans le jeu si l'un d'eux est hors de portée ; une écriture refusée : tous gardent leur
/// cible d'origine.
pub unsafe fn rediriger(sites: &[usize], hook: usize) -> Result<&'static str, String> {
    let Some(&premier) = sites.first() else { return Err("no call to redirect".into()) };
    let relais = patch::executable_near(&patch::jump(hook), premier, PORTEE)?;
    let codes: Option<Vec<Code>> = sites
        .iter()
        .map(|&s| {
            let code = dirigee(s, relais)?;
            let origine = lu(s, code.len()).to_vec();
            Some((s, code, origine))
        })
        .collect();
    ecrire_tous(&codes.ok_or("relay out of range")?, |at, code| patch::write_code(at, code))
}

/// Adresse, code à écrire, code d'origine.
type Code = (usize, Vec<u8>, Vec<u8>);

unsafe fn lu<'a>(at: usize, n: usize) -> &'a [u8] {
    std::slice::from_raw_parts(at as *const u8, n)
}

/// Écrit tous les `codes`, ou aucun : un refus rend leur code d'origine à ceux qui sont changés, celui du
/// refus compris (`patch::write_code` peut échouer après avoir écrit). Rend la méthode employée.
unsafe fn ecrire_tous(codes: &[Code], ecrire: impl Fn(usize, &[u8]) -> Result<&'static str, String>) -> Result<&'static str, String> {
    let mut methode = "";
    for (k, (site, code, _)) in codes.iter().enumerate() {
        match ecrire(*site, code) {
            Ok(m) => methode = m,
            Err(raison) => {
                for (site, _, origine) in &codes[..=k] {
                    if lu(*site, origine.len()) == &origine[..] {
                        continue;
                    }
                    if let Err(e) = ecrire(*site, origine) {
                        log(&format!("call at {site:#x} not restored ({e})"));
                    }
                }
                return Err(raison);
            }
        }
    }
    Ok(methode)
}

#[cfg(test)]
pub mod essais {
    use super::*;
    use super::super::cibles;

    pub const CPU: [u32; 2] = [0x0100_000c, 0x0100_0007];

    /// `n` octets à l'adresse `a` de la tranche `cpu` du binaire universel `b`.
    pub fn octets(b: &[u8], cpu: u32, a: usize, n: usize) -> Vec<u8> {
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

    /// Chaque fonction a son empreinte dans le binaire installé `nom` ; `None` s'il manque.
    pub fn empreintes(nom: &str, tranches: [&[Fonction]; 2]) -> Option<Vec<u8>> {
        let b = cibles::binaire(nom)?;
        for (cpu, fonctions) in CPU.into_iter().zip(tranches) {
            for g in fonctions {
                assert_eq!(fnv(&octets(&b, cpu, g.adresse, g.taille)), g.empreinte, "{cpu:#x} {:#x}", g.adresse);
            }
        }
        Some(b)
    }

    /// Une écriture refusée, avant ou après avoir écrit : tous les appels retrouvent leur code, et la raison
    /// est rendue. Un code intact n'est pas récrit.
    #[test]
    fn tous_ou_aucun() {
        use std::cell::RefCell;
        for (refus, ecrit) in [(0, false), (0, true), (1, false), (1, true), (2, false), (2, true), (3, false)] {
            let memoire = [[1u8; 5], [2; 5], [3; 5]].map(|c| Box::leak(Box::new(c)).as_mut_ptr() as usize);
            let origine = |i: usize| vec![i as u8 + 1; 5];
            let codes: Vec<Code> = (0..3).map(|i| (memoire[i], vec![0xe8 + i as u8; 5], origine(i))).collect();
            let ecritures = RefCell::new(Vec::new());
            let r = unsafe {
                ecrire_tous(&codes, |at, code| {
                    let n = ecritures.borrow().len();
                    ecritures.borrow_mut().push(at);
                    if n != refus || ecrit {
                        std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len());
                    }
                    if n == refus { Err("refus".into()) } else { Ok("essai") }
                })
            };
            let lus: Vec<Vec<u8>> = memoire.iter().map(|&a| unsafe { lu(a, 5) }.to_vec()).collect();
            if refus == 3 {
                assert_eq!(r, Ok("essai"));
                assert_eq!(lus, codes.iter().map(|c| c.1.clone()).collect::<Vec<_>>());
                continue;
            }
            assert_eq!(r, Err("refus".into()));
            assert_eq!(lus, (0..3).map(origine).collect::<Vec<_>>(), "refus {refus}, écrit {ecrit}");
            assert_eq!(ecritures.borrow().len(), refus + 1 + refus + ecrit as usize, "refus {refus}, écrit {ecrit}");
        }
    }

    #[test]
    fn directions() {
        // `bl 0x100bd7488` en 0x100bd6fe8, `b 0x100bd7488` en 0x100bdb634 ; `call` et `jmp` en x86_64.
        assert_eq!(cible(false, 0x1_00bd_6fe8, &[0x28, 0x01, 0x00, 0x94]), Some(0x1_00bd_7488));
        assert_eq!(cible(false, 0x1_00bd_b634, &[0x95, 0xef, 0xff, 0x17]), Some(0x1_00bd_7488));
        assert_eq!(cible(true, 0x1_00c8_29bf, &[0xe8, 0xec, 0x04, 0, 0]), Some(0x1_00c8_2eb0));
        assert_eq!(cible(true, 0x1_00c8_7d8a, &[0xe9, 0x21, 0xb1, 0xff, 0xff]), Some(0x1_00c8_2eb0));
        assert_eq!(cible(false, 0, &[0xc0, 0x03, 0x5f, 0xd6]), None);
        // Un appel reste un appel, un saut un saut.
        let code = if EST_X86 { [[0xe8u8, 0, 0, 0, 0, 0, 0, 0], [0xe9, 0, 0, 0, 0, 0, 0, 0]] } else { [[0, 0, 0, 0x94, 0, 0, 0, 0], [0, 0, 0, 0x14, 0, 0, 0, 0]] };
        for c in &code {
            let c = Box::new(u64::from_le_bytes(*c));
            let at = &*c as *const u64 as usize;
            let d = unsafe { dirigee(at, at + 0x1000) }.unwrap();
            assert_eq!(cible(EST_X86, at, &d), Some(at + 0x1000));
            if EST_X86 {
                assert_eq!(d[0], c.to_le_bytes()[0]);
            } else {
                assert_eq!(d[3] & 0xfc, c.to_le_bytes()[3]);
            }
        }
    }
}
