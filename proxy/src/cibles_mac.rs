//! Tests seulement : cibles des appels directs du proxy macOS dans le jeu installé (Civ6 Aspyr
//! 1.4.6), relues dans les deux tranches des binaires universels, quelle que soit l'architecture
//! des tests. Commun au proxy de GameCore et au chargeur.
//!
//! Une fonction du jeu appelée depuis Rust par une adresse codée en dur (pas un site patché, déjà
//! couvert par les tests de chaque module) n'est vue par aucun autre test : en x86_64, une adresse
//! arm64 reprise telle quelle tombe au milieu d'une fonction et le jeu plante (SIGBUS sous Rosetta,
//! commit f6339d8). Pour chaque paire `(arm64, x86_64)`, on vérifie donc :
//! - que chaque adresse est un début de fonction de sa tranche (`LC_FUNCTION_STARTS`) ;
//! - que les deux fonctions ont à peu près le même nombre d'appels directs (`bl`/`b` en arm64,
//!   `call`/`jmp rel32` en x86_64) : deux fonctions différentes ont rarement le même. Les deux
//!   compilations n'inlinent pas tout à fait pareil : écart toléré de 10 % (au moins 3).
//!
//! Le binaire manquant (`$HOME/…/Civ6.app/Contents/MacOS`), le test est sauté, comme les autres.

use std::collections::HashMap;

const DOSSIER: &str = "Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS";
const CPU_ARM64: u32 = 0x0100_000c;
const CPU_X86_64: u32 = 0x0100_0007;
const LC_SEGMENT_64: u32 = 0x19;
const LC_FUNCTION_STARTS: u32 = 0x26;

/// Le binaire `nom` du jeu installé, ou `None` (message, test sauté).
pub fn binaire(nom: &str) -> Option<Vec<u8>> {
    let p = std::path::Path::new(&std::env::var_os("HOME")?).join(DOSSIER).join(nom);
    let r = std::fs::read(&p).ok();
    if r.is_none() {
        eprintln!("absent, test sauté : {}", p.display());
    }
    r
}

/// Tranche `cpu` d'un binaire universel (ou le binaire mince lui-même).
fn tranche(b: &[u8], cpu: u32) -> Option<&[u8]> {
    let be = |o: usize| b.get(o..o + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap()));
    if be(0)? != 0xcafe_babe {
        return (u32::from_le_bytes(b.get(4..8)?.try_into().ok()?) == cpu).then_some(b);
    }
    (0..be(4)? as usize).find_map(|i| {
        let e = 8 + 20 * i;
        (be(e)? == cpu).then(|| b.get(be(e + 8)? as usize..(be(e + 8)? + be(e + 12)?) as usize)).flatten()
    })
}

/// Une tranche lue : `__text` (adresse, octets) et débuts de fonctions triés.
pub struct Image<'a> {
    pub texte: (usize, &'a [u8]),
    pub debuts: Vec<usize>,
}

impl<'a> Image<'a> {
    pub fn new(t: &'a [u8]) -> Self {
        let u32_ = |o: usize| u32::from_le_bytes(t[o..o + 4].try_into().unwrap());
        let u64_ = |o: usize| u64::from_le_bytes(t[o..o + 8].try_into().unwrap()) as usize;
        let nom = |o: usize| String::from_utf8_lossy(&t[o..o + 16]).trim_end_matches('\0').to_string();
        let (mut base, mut texte, mut starts, mut off) = (0, None, None, 32);
        for _ in 0..u32_(16) {
            let (cmd, size) = (u32_(off), u32_(off + 4) as usize);
            if cmd == LC_SEGMENT_64 {
                let (vmaddr, fileoff) = (u64_(off + 24), u64_(off + 40));
                if nom(off + 8) == "__TEXT" {
                    base = vmaddr;
                }
                for k in 0..u32_(off + 64) as usize {
                    let s = off + 72 + 80 * k;
                    if nom(s) == "__text" && nom(s + 16) == "__TEXT" {
                        let (a, n) = (u64_(s + 32), u64_(s + 40));
                        let o = a - vmaddr + fileoff;
                        texte = Some((a, &t[o..o + n]));
                    }
                }
            } else if cmd == LC_FUNCTION_STARTS {
                starts = Some((u32_(off + 8) as usize, u32_(off + 12) as usize));
            }
            off += size;
        }
        let (o, n) = starts.expect("LC_FUNCTION_STARTS");
        let (mut debuts, mut a, mut i) = (Vec::new(), base, o);
        while i < o + n {
            let (mut d, mut decalage) = (0usize, 0);
            loop {
                let x = t[i];
                i += 1;
                d |= ((x & 0x7f) as usize) << decalage;
                decalage += 7;
                if x < 0x80 {
                    break;
                }
            }
            if d == 0 {
                break;
            }
            a += d;
            debuts.push(a);
        }
        Image { texte: texte.expect("__TEXT,__text"), debuts }
    }

    pub fn est_un_debut(&self, a: usize) -> bool {
        self.debuts.binary_search(&a).is_ok()
    }

    /// Nombre d'appels et de sauts directs vers chacune des `cibles`.
    pub fn appels(&self, x86: bool, cibles: &[usize]) -> HashMap<usize, usize> {
        let mut n: HashMap<usize, usize> = cibles.iter().map(|&c| (c, 0)).collect();
        let (debut, t) = self.texte;
        if x86 {
            for i in 0..t.len().saturating_sub(5) {
                if matches!(t[i], 0xe8 | 0xe9) {
                    let c = (debut + i + 5).wrapping_add(i32::from_le_bytes(t[i + 1..i + 5].try_into().unwrap()) as isize as usize);
                    if let Some(k) = n.get_mut(&c) {
                        *k += 1;
                    }
                }
            }
        } else {
            for i in (0..t.len() - 3).step_by(4) {
                let m = u32::from_le_bytes(t[i..i + 4].try_into().unwrap());
                if m & 0x7c00_0000 == 0x1400_0000 {
                    let c = (debut + i).wrapping_add((((m << 6) as i32 >> 6) as isize * 4) as usize);
                    if let Some(k) = n.get_mut(&c) {
                        *k += 1;
                    }
                }
            }
        }
        n
    }
}

/// Vérifie chaque paire `(nom, arm64, x86_64)` de fonctions appelées par adresse dans le binaire
/// `fichier` : deux débuts de fonction, au même nombre d'appelants (à 10 % près).
pub fn verifier(fichier: &str, paires: &[(&str, usize, usize)]) {
    let Some(b) = binaire(fichier) else { return };
    let arm = Image::new(tranche(&b, CPU_ARM64).expect("tranche arm64"));
    let x86 = Image::new(tranche(&b, CPU_X86_64).expect("tranche x86_64"));
    let na = arm.appels(false, &paires.iter().map(|p| p.1).collect::<Vec<_>>());
    let nx = x86.appels(true, &paires.iter().map(|p| p.2).collect::<Vec<_>>());
    let mut fautes = Vec::new();
    for &(nom, a, x) in paires {
        if !arm.est_un_debut(a) {
            fautes.push(format!("{nom} : arm64 {a:#x} n'est pas un début de fonction"));
        }
        if !x86.est_un_debut(x) {
            fautes.push(format!("{nom} : x86_64 {x:#x} n'est pas un début de fonction"));
        }
        let (ca, cx) = (na[&a], nx[&x]);
        if ca.abs_diff(cx) > (ca.max(cx) / 10).max(3) {
            fautes.push(format!("{nom} : {ca} appels de arm64 {a:#x}, {cx} de x86_64 {x:#x}"));
        }
    }
    assert!(fautes.is_empty(), "{fichier} :\n{}", fautes.join("\n"));
}
