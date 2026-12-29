//! `messages_retenus` (messages_retenus.rs, voir son en-tête) sous macOS : la boucle qui vide la file
//! des messages de GameCore s'arrête tant que l'export `BgdEvenementsEnAttente` du chargeur
//! (startup_proxy/src/macos_attente_ecouteurs.rs) le demande. Correctif POL à bit
//! (`POL_BIT_ATTENTE_ECOUTEURS`, version.rs) posé par défaut (`MAC_SANS_ESSAI` ; `poser_essais`,
//! macos.rs), pas encore essayé avec un PC, et appliqué d'après le chargeur, qui ne retient rien sans ce bit ou hors réseau.
//! En x86_64 (Mac Intel, Rosetta), jamais essayé dans le jeu : posé seulement avec `macos_essai=on`.
//!
//! Retrouvé dans GameCore_XP2 arm64 (Civ6 Aspyr 1.4.6), adresses relatives à l'image :
//! `ProcessMessages` `0x848ba0` (Windows `1800372f0`, même constante `0x9ea4c222` après chaque
//! message). Elle compte les messages de la liste, puis `cbnz w8` (`0x848bec`) va au traitement du
//! premier (`0x848bfc`), ou à la sortie (`0x848c70`, l'épilogue). Ce `cbnz` devient un `b` vers un
//! relais qui refait le test, demande au chargeur s'il faut retenir le message, et sort si oui : le
//! message reste en tête, la tâche suivante le prendra. Aucun registre volatil n'est vivant à ce
//! point (le traitement recharge les siens, l'épilogue ne lit que la pile) ; `x30`, que l'appel
//! écrase, a été rangé par le prologue. La fonction est vérifiée entière (empreinte FNV-1a) avant
//! l'écriture. `wmd_mac.rs` et `executions_mac.rs`, posés ensuite, la vérifient aussi : `rendre_test`
//! leur rend le test d'origine.
//!
//! En x86_64, `ProcessMessages` `0x826ff0` : `test eax, eax ; je sortie` (`0x82704a`, vers `0x8270c8`)
//! ne font que 4 octets, un de moins qu'un `jmp rel32`. L'instruction suivante, `mov rsi, [r15+0x18]`,
//! part avec eux : le relais la rejoue avant de rendre la main en `0x827052`. Seuls `eax`, à tester, et
//! les registres préservés par l'appelé sont vivants là, et `rsp` y est aligné sur 16.
//!
//! Les comptes du chargeur repartent de zéro à chaque nouvelle partie (`nouvelle_partie`, appelée par
//! le détour de `DllCreateGameContext`, drop_slot_mac.rs) : le correctif demande ce détour. Journal : `messages retenus : …`.

use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

struct Jeu {
    /// `ProcessMessages`, entière.
    boucle: usize,
    taille: usize,
    empreinte: u64,
    /// Le test remplacé et ses octets, le traitement d'un message, et la sortie de la boucle.
    test: usize,
    octets: &'static [u8],
    suite: usize,
    sortie: usize,
}

const ARM: Jeu = Jeu {
    boucle: 0x84_8ba0,
    taille: 0xfc,
    empreinte: 0x5023_fa09_9029_a65a,
    test: 0x84_8bec,
    octets: &0x3500_0088u32.to_le_bytes(), // cbnz w8, #0x848bfc
    suite: 0x84_8bfc,
    sortie: 0x84_8c70,
};

const X86: Jeu = Jeu {
    boucle: 0x82_6ff0,
    taille: 0x110,
    empreinte: 0xe834_b81a_d76d_2582,
    test: 0x82_704a,
    octets: &[0x85, 0xc0, 0x74, 0x7a, 0x49, 0x8b, 0x77, 0x18], // test eax, eax ; je #0x8270c8 ; mov rsi, [r15+0x18]
    suite: 0x82_7052,
    sortie: 0x82_70c8,
};

const EST_X86: bool = cfg!(target_arch = "x86_64");
const JEU: Jeu = if EST_X86 { X86 } else { ARM };

/// Le test est remplacé.
static POSE: AtomicBool = AtomicBool::new(false);

/// Remet le test d'origine dans `boucle`, une copie de `ProcessMessages` entière, si ce correctif l'a
/// remplacé : sans cela, les modules posés après lui ne reconnaîtraient plus la fonction.
pub fn rendre_test(boucle: &mut [u8]) {
    if POSE.load(Ordering::Relaxed) {
        rendre(&JEU, boucle);
    }
}

fn rendre(j: &Jeu, boucle: &mut [u8]) {
    boucle[j.test - j.boucle..][..j.octets.len()].copy_from_slice(j.octets);
}

/// Un export du chargeur (injecté par `DYLD_INSERT_LIBRARIES`, donc visible de tous), ou 0.
fn export(nom: &CStr) -> usize {
    unsafe { dlsym(RTLD_DEFAULT, nom.as_ptr()) as usize }
}

/// Nouvelle partie (le détour de `DllCreateGameContext`) : les comptes du chargeur repartent de zéro.
/// Sans l'export (chargeur plus ancien), rien.
pub fn nouvelle_partie() {
    let f = export(c"BgdEvenementsNouvellePartie");
    if f != 0 {
        let f: extern "C" fn() = unsafe { std::mem::transmute(f) };
        f();
    }
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Le relais arm64 : `cbz w8, sortie ; ldr x16, =retenir ; blr x16 ; cbnz w0, sortie ; ldr x16, =suite ;
/// br x16 ; sortie: ldr x16, =sortie ; br x16`, puis les trois adresses.
fn relais_arm64(retenir: u64, suite: u64, sortie: u64) -> Vec<u8> {
    const LDR_X16: u32 = 0x5800_0010; // ldr x16, #(imm19 × 4)
    let mots: [u32; 8] = [
        0x3400_0008 | 6 << 5, // cbz w8, +0x18
        LDR_X16 | 7 << 5,     // ldr x16, [+0x20]
        0xd63f_0200,          // blr x16
        0x3500_0000 | 3 << 5, // cbnz w0, +0x18
        LDR_X16 | 6 << 5,     // ldr x16, [+0x28]
        0xd61f_0200,          // br x16
        LDR_X16 | 6 << 5,     // ldr x16, [+0x30]
        0xd61f_0200,          // br x16
    ];
    let mut v: Vec<u8> = mots.iter().flat_map(|m| m.to_le_bytes()).collect();
    for a in [retenir, suite, sortie] {
        v.extend_from_slice(&a.to_le_bytes());
    }
    v
}

/// Le relais x86_64 : `test eax, eax ; je sortie ; mov rax, retenir ; call rax ; test eax, eax ;
/// jne sortie ; mov rsi, [r15+0x18] ; jmp suite ; sortie: jmp sortie`, chaque `jmp [rip]` suivi de son adresse.
fn relais_x86(retenir: u64, suite: u64, sortie: u64) -> Vec<u8> {
    let mut v = vec![0x85, 0xc0, 0x74, 0x22, 0x48, 0xb8];
    v.extend(retenir.to_le_bytes());
    v.extend([0xff, 0xd0, 0x85, 0xc0, 0x75, 0x12, 0x49, 0x8b, 0x77, 0x18]);
    for a in [suite, sortie] {
        v.extend([0xff, 0x25, 0, 0, 0, 0]);
        v.extend(a.to_le_bytes());
    }
    v
}

pub unsafe fn installer(base: usize) -> Result<String, String> {
    let j = &JEU;
    if !super::drop_slot::nouvelle_partie_suivie() {
        return Err("détour de DllCreateGameContext absent (drop_slot), rien posé".into());
    }
    let retenir = export(c"BgdEvenementsEnAttente");
    if retenir == 0 {
        return Err("chargeur sans l'export BgdEvenementsEnAttente, rien posé".into());
    }
    if fnv(std::slice::from_raw_parts((base + j.boucle) as *const u8, j.taille)) != j.empreinte {
        return Err(format!("GameCore inattendu (ProcessMessages en {:#x}), rien posé", j.boucle));
    }
    let site = base + j.test;
    let relais = if EST_X86 { relais_x86 } else { relais_arm64 };
    let code = relais(retenir as u64, (base + j.suite) as u64, (base + j.sortie) as u64);
    // Le saut arm64 porte à 128 Mo, celui de x86_64 à 2 Go.
    let p = super::patch::executable_near(&code, site, if EST_X86 { 1 << 30 } else { 120 << 20 })?;
    let saut = saut(site, p).ok_or("page hors de portée, rien posé")?;
    let methode = super::patch::write_code(site, &saut)?;
    POSE.store(true, Ordering::Relaxed);
    Ok(format!("la file des messages attend les écouteurs Lua des événements suivis (test {:#x}) ({methode})", j.test))
}

/// Le saut de `site` au relais, sur toute la place du test : `b`, ou `jmp rel32` et trois `nop`.
fn saut(site: usize, relais: usize) -> Option<Vec<u8>> {
    if EST_X86 {
        super::patch::rel32_x86(0xe9, site, relais).map(|b| [&b[..], &[0x90; 3]].concat())
    } else {
        super::patch::branche(site, relais).map(|b| b.to_vec())
    }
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

    /// Les branchements du relais, depuis sa propre adresse.
    #[test]
    fn relais_du_test_arm64() {
        let c = relais_arm64(0x1111, 0x2222, 0x3333);
        assert_eq!(c.len(), 0x38);
        let mot = |o: usize| u32::from_le_bytes(c[o..o + 4].try_into().unwrap());
        let cible = |o: usize| o + ((mot(o) >> 5) & 0x7_ffff) as usize * 4;
        let adresse = |o: usize| u64::from_le_bytes(c[o..o + 8].try_into().unwrap());
        assert_eq!((mot(0) & 0xff00_001f, cible(0)), (0x3400_0008, 0x18), "cbz w8");
        assert_eq!((mot(0xc) & 0xff00_001f, cible(0xc)), (0x3500_0000, 0x18), "cbnz w0");
        assert_eq!(adresse(cible(4)), 0x1111);
        assert_eq!(adresse(cible(0x10)), 0x2222);
        assert_eq!(adresse(cible(0x18)), 0x3333);
        assert_eq!((mot(8), mot(0x14), mot(0x1c)), (0xd63f_0200, 0xd61f_0200, 0xd61f_0200));
    }

    /// La boucle, son test, la constante qui suit chaque message, et la sortie (l'épilogue).
    #[test]
    fn boucle_du_gamecore_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        let j = &ARM;
        assert_eq!(fnv(&t[j.boucle..j.boucle + j.taille]), j.empreinte);
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        assert_eq!(&t[j.test..j.test + 4], j.octets);
        assert_eq!(j.test + ((mot(j.test) >> 5) & 0x7_ffff) as usize * 4, j.suite);
        assert_eq!((mot(0x84_8c58), mot(0x84_8c5c)), (0x5298_4440, 0x72b3_d480), "mov w0, #0x9ea4c222");
        assert_eq!(mot(j.sortie), 0xa945_7bfd, "ldp x29, x30, [sp, #0x50]");
        assert_eq!(mot(0x84_8bf8), 0x3400_03c8, "cbz w8, sortie (liste vide)");
        rendu(j, t);
    }

    /// Le test remplacé, puis rendu aux modules posés ensuite.
    fn rendu(j: &Jeu, t: &[u8]) {
        let mut boucle = t[j.boucle..j.boucle + j.taille].to_vec();
        boucle[j.test - j.boucle..][..j.octets.len()].fill(0x90);
        assert_ne!(fnv(&boucle), j.empreinte);
        rendre(j, &mut boucle);
        assert_eq!(fnv(&boucle), j.empreinte);
    }

    /// `rendre_test` ne rend rien tant que le correctif n'est pas posé.
    #[test]
    fn test_rendu_une_fois_pose() {
        let mut boucle = vec![0u8; JEU.taille];
        rendre_test(&mut boucle);
        assert!(boucle.iter().all(|&o| o == 0), "pas posé : rien n'est rendu");
        POSE.store(true, Ordering::Relaxed);
        rendre_test(&mut boucle);
        POSE.store(false, Ordering::Relaxed);
        let o = JEU.test - JEU.boucle;
        assert_eq!(&boucle[o..o + JEU.octets.len()], JEU.octets);
        assert_eq!(boucle.iter().filter(|&&o| o != 0).count(), JEU.octets.iter().filter(|&&o| o != 0).count());
    }

    /// Les branchements du relais x86_64, depuis sa propre adresse.
    #[test]
    fn relais_du_test_x86_64() {
        let c = relais_x86(0x1111, 0x2222, 0x3333);
        assert_eq!(c.len(), 52);
        let adresse = |o: usize| u64::from_le_bytes(c[o..o + 8].try_into().unwrap());
        assert_eq!(&c[..4], [0x85, 0xc0, 0x74, 0x22], "test eax, eax ; je sortie");
        assert_eq!((c[4], c[5], adresse(6)), (0x48, 0xb8, 0x1111), "mov rax, retenir");
        assert_eq!(&c[0xe..0x14], [0xff, 0xd0, 0x85, 0xc0, 0x75, 0x12], "call rax ; test eax, eax ; jne sortie");
        assert_eq!(&c[0x14..0x18], &X86.octets[4..], "l'instruction emportée");
        assert_eq!((4 + c[3] as usize, 0x14 + c[0x13] as usize), (0x26, 0x26), "les deux sauts vont à la sortie");
        for (o, a) in [(0x18, 0x2222), (0x26, 0x3333)] {
            assert_eq!((&c[o..o + 6], adresse(o + 6)), (&[0xff, 0x25, 0, 0, 0, 0][..], a));
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn saut_au_relais() {
        assert_eq!(saut(0x1000, 0x2000), Some(vec![0xe9, 0xfb, 0x0f, 0, 0, 0x90, 0x90, 0x90]));
        assert_eq!(saut(0x1000, 0x2000).unwrap().len(), X86.octets.len());
        assert_eq!(saut(0x1000, 0x1000 + (3 << 30)), None);
    }

    /// La même boucle en x86_64. Aucun saut n'arrive dans les 8 octets remplacés : ni court dans la
    /// fonction, ni `call`/`jmp rel32`, ni `jcc rel32`, de tout le code.
    #[test]
    fn boucle_du_gamecore_x86_64() {
        let Some(b) = gamecore() else { return };
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let e = (0..be(4)).map(|i| 8 + 20 * i).find(|&e| be(e) == 0x0100_0007).expect("tranche x86_64");
        let t = &b[be(e + 8)..be(e + 8) + be(e + 12)];
        let j = &X86;
        assert_eq!(fnv(&t[j.boucle..j.boucle + j.taille]), j.empreinte);
        assert_eq!(&t[j.test..j.suite], j.octets);
        assert_eq!(j.test + 4 + j.octets[3] as usize, j.sortie);
        assert_eq!(t[0x82_70b1..0x82_70b6], [0xbf, 0x22, 0xc2, 0xa4, 0x9e], "mov edi, #0x9ea4c222");
        assert_eq!(t[j.sortie..j.sortie + 4], [0x48, 0x83, 0xc4, 0x30], "add rsp, 0x30");
        let dedans = j.test + 1..j.suite;
        for a in j.boucle..j.boucle + j.taille - 1 {
            if t[a] == 0xeb || t[a] & 0xf0 == 0x70 {
                assert!(!dedans.contains(&((a + 2) as i64 + t[a + 1] as i8 as i64).try_into().unwrap()), "{a:#x}");
            }
        }
        for a in 0x1000..0x101_9000 {
            let rel = |o: usize| (o as i64 + 4 + i32::from_le_bytes(t[o..o + 4].try_into().unwrap()) as i64) as usize;
            let saut = matches!(t[a], 0xe8 | 0xe9) && dedans.contains(&rel(a + 1));
            assert!(!saut && !(t[a] == 0x0f && t[a + 1] & 0xf0 == 0x80 && dedans.contains(&rel(a + 2))), "{a:#x}");
        }
        rendu(j, t);
    }
}
