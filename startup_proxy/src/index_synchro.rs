//! Index des tables du contrôle de synchro (`index_synchro=on|verify|off`, `on` par défaut). Voir
//! `analyses/passage_de_tour_reseau/README.md`, piste 5.
//!
//! **Le constat.** Les tables de hachage du contrôle de synchro rangent une archive dans le seau
//! `(clé & 0xffffffff) % nombre de seaux`. Or presque toutes les clés d'archive valent
//! `(numéro << 32) | 0x0045ffff` : dans une partie de 43 000 archives, 41 700 tombent dans le même
//! seau, et chaque recherche parcourt cette chaîne. Le contrôle en fait des dizaines de milliers à
//! chaque fin de tour : environ 12 s d'image figée chez le client et 18 s chez l'hôte, avec ou sans
//! BGE.
//!
//! **Ce qui change.** Les cinq parcours de chaîne qui coûtent (relevés par échantillonnage des
//! piles pendant le gel) passent par un index clé → nœud, tenu à côté de la table. La table n'est
//! pas modifiée : mêmes seaux, mêmes nœuds, mêmes données envoyées. En DX11 .74 :
//! - construction du contrôle par le client (`1407f7350`) : les deux parcours de sa
//!   recherche-insertion (`1407f1080`) ;
//! - lecture d'un contrôle reçu (`14080afb0`) : le parcours qui précède chaque insertion ;
//! - traitement du contrôle par l'hôte (`1407f53d0`) : chaque archive du client cherchée parmi
//!   celles inscrites chez l'hôte (nœud suivant en +0x10), puis chaque archive de l'hôte parmi
//!   celles du client (+0x28).
//!
//! **Portée.** Un index ne vit que pendant l'une de ces trois fonctions, sur le fil qui l'exécute :
//! construit au premier usage d'une table, jeté à la sortie. Hors de ces fonctions, le relais fait
//! le parcours comme le jeu.
//!
//! **Un index ne sert que s'il décrit la table.** À chaque recherche, il doit retrouver le même
//! tableau de seaux, le même nombre de seaux et d'éléments. Pour les archives de l'hôte, aucune
//! inscription ni désinscription ne doit avoir été comptée par `cache_synchro` depuis (sans ses
//! compteurs, ce parcours reste celui du jeu). Une insertion du jeu juste après une recherche
//! manquée est suivie : un élément de plus, et la clé cherchée en tête de son seau, même après un
//! agrandissement du tableau (les nœuds ne bougent pas). Tout autre changement reconstruit l'index
//! depuis la table. Un nœud rendu par l'index doit porter la clé cherchée.
//!
//! **Sites, sans table d'adresses.** Les quatre parcours sont trouvés par motif (un seul chacun, en
//! DX11 comme en DX12). La construction est la seule fonction qui appelle la recherche-insertion
//! (deux fois) ; la lecture et le traitement sont les fonctions qui contiennent leurs parcours. Leurs
//! premiers octets doivent être ceux attendus : ils sont recopiés dans le trampoline.
//!
//! **Modes** (`rollover_proxy.cfg`) : `index_synchro=on|verify|off`. `verify` fait aussi le parcours
//! du jeu, rend son résultat et note tout écart avec l'index. Une ligne de journal par portée
//! utilisée : recherches, trouvées, insertions suivies, index construits, durée de la fonction.
//! `actif=off` ne pose rien.

use crate::pe::{find_pattern, pattern, Image};
use crate::{log, patch, win};
use std::sync::atomic::{AtomicUsize, Ordering};

// `Portee::File` ne sert que sous macOS.
#[path = "index_synchro_regle.rs"]
#[allow(dead_code)]
mod regle;
use regle::{chercher, etat, lire, mode, poser_mode, Garde, Mode, Portee, Site};

// ---------------------------------------------------------------------------------------------
// Sites

/// La recherche-insertion du contrôle du client, de son début jusqu'après son second parcours :
/// premier parcours (nœud suivant en `[rax+28h]`) ; si la clé manque, nœud préparé (`call`), second
/// parcours (`[rbx+28h]`), puis l'insertion (`mov r9d,[rdi+14h]`, le nombre d'éléments).
const SIG_A: &str = "40 57 48 81 EC 90 00 00 00 44 8B 41 10 4C 8B D2 4C 8B 49 08 33 D2 48 8B F9 41 8B 02 41 F7 F0 \
    49 8B 04 D1 48 85 C0 74 16 49 8B 0A 0F 1F 44 00 00 48 3B 08 74 0D 48 8B 40 28 48 85 C0 75 F2 4B 8B 04 C1 \
    4B 3B 04 C1 74 0D 48 83 C0 08 48 81 C4 90 00 00 00 5F C3 33 C0 48 89 9C 24 A8 00 00 00 48 89 44 24 40 \
    48 8D 54 24 38 48 89 44 24 48 48 8D 4C 24 68 48 89 44 24 30 49 8B 02 48 89 AC 24 B0 00 00 00 48 89 44 24 58 \
    8B 44 24 30 48 89 B4 24 88 00 00 00 4C 89 BC 24 80 00 00 00 45 33 FF 89 44 24 60 4C 89 7C 24 44 \
    44 89 7C 24 4C 4C 89 7C 24 38 44 89 7C 24 40 E8 ?? ?? ?? ?? 8B 44 24 58 33 D2 44 8B 47 10 48 8B 74 24 58 \
    41 F7 F0 48 8B 47 08 8B EA 48 8B 1C D0 48 85 DB 74 15 0F 1F 00 48 3B 33 0F 84 ?? ?? ?? ?? 48 8B 5B 28 \
    48 85 DB 75 EE 44 8B 4F 14 48 8D";
/// Premier parcours : table `rdi`, clé `[r10]`, nombre de seaux `r8`, seaux `r9` ; rend dans `rax`
/// le nœud ou la fin (`[r9+r8*8]`), comparé ensuite à la fin.
const A1: (u32, u32) = (0x1f, 0x42);
/// Second parcours : table `rdi`, clé `rsi` ; `rbx` vaut le nœud (saut `je` vers la suite) ou 0
/// (l'insertion). `r8` (nombre de seaux) reste un argument de l'appel qui suit.
const A2: (u32, u32) = (0xd4, 0xf2);
const A2_SAUT: u32 = 0xe3;

/// Lecture d'un contrôle reçu : clé lue (`rdi`), seau calculé dans la table `rsi`, parcours
/// (`[r9+28h]`), puis l'insertion (`mov r9d,[rsi+14h]`).
const SIG_B: &str = "48 8B 7D EF 44 8B 65 EF 33 D2 44 8B 46 10 41 8B C4 41 F7 F0 48 8B 46 08 44 89 75 0F 44 8B F2 \
    4C 8B 0C D0 4D 85 C9 74 12 49 3B 39 0F 84 ?? ?? ?? ?? 4D 8B 49 28 4D 85 C9 75 EE 44 8B 4E 14";
/// `r9` vaut le nœud (saut `je`) ou 0 (l'insertion). `r8` reste un argument de l'appel qui suit.
const B: (u32, u32) = (0x1f, 0x3a);
const B_SAUT: u32 = 0x2b;

/// Traitement par l'hôte : la clé d'une archive du client (`[r14]`) cherchée parmi les archives
/// inscrites chez le gestionnaire `rsi` (seaux `[rsi+18h]`, nombre `[rsi+20h]`, nœud suivant en
/// +0x10).
const SIG_C: &str = "8B 4E 20 33 D2 41 8B 06 4C 8B 46 18 F7 F1 49 8B 1C D0 48 85 DB 74 16 49 8B 06 0F 1F 44 00 00 \
    48 3B 03 74 0D 48 8B 5B 10 48 85 DB 75 F2 49 8B 1C C8 8B 4E 20 49 3B 1C C8 0F 85 ?? ?? ?? ??";
/// `rbx` vaut le nœud ou la fin (`[r8+rcx*8]`). La suite relit le nombre de seaux et compare.
const C: (u32, u32) = (0x0e, 0x31);

/// Traitement par l'hôte : la clé d'une archive de l'hôte (`[rdi]`) cherchée parmi celles du client,
/// table en `rbx+40h` (seaux `[rbx+48h]`, nombre `[rbx+50h]`, nœud suivant en +0x28).
const SIG_D: &str = "48 8B 9D ?? ?? ?? ?? 44 8B 43 50 33 D2 8B 07 4C 8B 4B 48 41 F7 F0 49 8B 14 D1 48 85 D2 74 15 \
    48 8B 07 0F 1F 40 00 48 3B 02 74 0D 48 8B 52 28 48 85 D2 75 F2 4B 8B 14 C1 4B 3B 14 C1 0F 85 ?? ?? ?? ??";
/// `rdx` vaut le nœud ou la fin (`[r9+r8*8]`), comparé ensuite à la fin.
const D: (u32, u32) = (0x16, 0x38);

/// Premiers octets des trois fonctions, recopiés dans leur trampoline : aucun n'est relatif à RIP.
/// Construction : `mov [rsp+10h],rbx` puis sept `push`.
const PRO_CONSTRUCTION: [u8; 16] = [0x48, 0x89, 0x5C, 0x24, 0x10, 0x55, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57];
/// Lecture : `mov [rsp+8],rcx`, cinq `push`, `lea rbp,[rsp-37h]`.
const PRO_LECTURE: [u8; 17] = [0x48, 0x89, 0x4C, 0x24, 0x08, 0x55, 0x53, 0x56, 0x41, 0x55, 0x41, 0x56, 0x48, 0x8D, 0x6C, 0x24, 0xC9];
/// Traitement : `mov [rsp+10h],rdx`, `mov [rsp+8],rcx`, quatre `push`.
const PRO_GESTIONNAIRE: [u8; 15] = [0x48, 0x89, 0x54, 0x24, 0x10, 0x48, 0x89, 0x4C, 0x24, 0x08, 0x55, 0x56, 0x57, 0x41, 0x56];

/// Ce que la recherche a trouvé, en adresses relatives.
#[derive(Debug, PartialEq)]
pub struct Sites {
    /// Début des motifs : recherche-insertion, lecture, archives de l'hôte, archives du client.
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub d: u32,
    /// Suite quand le second parcours trouve la clé : après l'insertion.
    pub a2_trouve: u32,
    pub b_trouve: u32,
    pub construction: u32,
    pub lecture: u32,
    pub gestionnaire: u32,
}

pub fn locate(img: &Image) -> Result<Sites, String> {
    let text = img.section(".text").ok_or(".text introuvable")?;
    let code = img.data(&text);
    let un = |nom: &str, sig: &str| -> Result<u32, String> {
        let hits = find_pattern(code, &pattern(sig));
        let [h] = hits[..] else { return Err(format!("{nom} : {} motifs au lieu de 1", hits.len())) };
        Ok(text.rva + h as u32)
    };
    let a = un("recherche-insertion", SIG_A)?;
    let b = un("lecture", SIG_B)?;
    let c = un("archives de l'hôte", SIG_C)?;
    let d = un("archives du client", SIG_D)?;
    // Cible d'un `jcc rel32` (0F 8x).
    let cible = |site: u32| -> Option<u32> {
        let rel = i32::from_le_bytes(img.at(site + 2, 4)?.try_into().ok()?);
        Some((site as i64 + 6 + rel as i64) as u32)
    };
    let a2_trouve = cible(a + A2_SAUT).ok_or("recherche-insertion : saut illisible")?;
    let b_trouve = cible(b + B_SAUT).ok_or("lecture : saut illisible")?;
    if img.function_start(a) != Some(a) {
        return Err(format!("recherche-insertion {a:#x} : pas un début de fonction"));
    }
    let appels: Vec<Option<u32>> = img.rel32_sites(a).iter().filter(|s| s.1 == 0xe8).map(|s| img.function_start(s.0)).collect();
    let construction = match appels[..] {
        [Some(f), Some(g)] if f == g => f,
        _ => return Err(format!("recherche-insertion : {} appels au lieu de 2, d'une même fonction", appels.len())),
    };
    let lecture = img.function_start(b).ok_or("lecture : fonction introuvable")?;
    let gestionnaire = img.function_start(c).ok_or("traitement : fonction introuvable")?;
    if img.function_start(d) != Some(gestionnaire) {
        return Err(format!("archives du client {d:#x} hors du traitement {gestionnaire:#x}"));
    }
    for (nom, f, pro) in [
        ("construction", construction, &PRO_CONSTRUCTION[..]),
        ("lecture", lecture, &PRO_LECTURE[..]),
        ("traitement", gestionnaire, &PRO_GESTIONNAIRE[..]),
    ] {
        if img.at(f, pro.len()) != Some(pro) {
            return Err(format!("{nom} {f:#x} : premiers octets inattendus"));
        }
    }
    Ok(Sites { a, b, c, d, a2_trouve, b_trouve, construction, lecture, gestionnaire })
}

/// Appelée par les relais des sites : le nœud de `cle` dans `table`, ou ce que le jeu attend quand
/// elle manque (0, ou la fin de la table).
unsafe extern "system" fn requete(site: usize, table: usize, cle: u64) -> usize {
    let Some(site) = Site::de(site) else { return 0 };
    let inscriptions = if site == Site::C { crate::cache_synchro::inscriptions() } else { Some(0) };
    let noeud = chercher(site, table, cle, inscriptions);
    if noeud == 0 && site.fin_si_absente() {
        let e = etat(table, 0);
        lire(e.seaux + 8 * e.nb as usize)
    } else {
        noeud
    }
}

// ---------------------------------------------------------------------------------------------
// Relais des sites

/// Relais d'un site : garde les registres volatils (et xmm0-5), appelle `requete(site, table, clé)`
/// selon `$charge`, range le résultat selon `$sortie`, rend tout le reste intact. La pile arrive
/// alignée comme à l'entrée d'une fonction (le site est dans le corps d'une fonction du jeu).
macro_rules! relais_site {
    ($nom:literal, $charge:literal, $sortie:literal) => {
        std::arch::global_asm!(
            ".text",
            concat!(".globl ", $nom),
            concat!(".seh_proc ", $nom),
            concat!($nom, ":"),
            "    sub rsp, 0xb8",
            "    .seh_stackalloc 0xb8",
            "    .seh_endprologue",
            "    mov qword ptr [rsp + 0x80], rax",
            "    mov qword ptr [rsp + 0x88], rcx",
            "    mov qword ptr [rsp + 0x90], rdx",
            "    mov qword ptr [rsp + 0x98], r8",
            "    mov qword ptr [rsp + 0xa0], r9",
            "    mov qword ptr [rsp + 0xa8], r10",
            "    mov qword ptr [rsp + 0xb0], r11",
            "    movups xmmword ptr [rsp + 0x20], xmm0",
            "    movups xmmword ptr [rsp + 0x30], xmm1",
            "    movups xmmword ptr [rsp + 0x40], xmm2",
            "    movups xmmword ptr [rsp + 0x50], xmm3",
            "    movups xmmword ptr [rsp + 0x60], xmm4",
            "    movups xmmword ptr [rsp + 0x70], xmm5",
            $charge,
            "    call {requete}",
            $sortie,
            "    movups xmm0, xmmword ptr [rsp + 0x20]",
            "    movups xmm1, xmmword ptr [rsp + 0x30]",
            "    movups xmm2, xmmword ptr [rsp + 0x40]",
            "    movups xmm3, xmmword ptr [rsp + 0x50]",
            "    movups xmm4, xmmword ptr [rsp + 0x60]",
            "    movups xmm5, xmmword ptr [rsp + 0x70]",
            "    mov r11, qword ptr [rsp + 0xb0]",
            "    mov r10, qword ptr [rsp + 0xa8]",
            "    mov r9, qword ptr [rsp + 0xa0]",
            "    mov r8, qword ptr [rsp + 0x98]",
            "    mov rdx, qword ptr [rsp + 0x90]",
            "    mov rcx, qword ptr [rsp + 0x88]",
            "    mov rax, qword ptr [rsp + 0x80]",
            "    add rsp, 0xb8",
            "    ret",
            ".seh_endproc",
            requete = sym requete,
        );
    };
}

// A1 : table rdi, clé [r10] ; résultat dans rax.
relais_site!("bgd_index_a1", "    mov rdx, rdi\n    mov r8, qword ptr [r10]\n    xor ecx, ecx", "    mov qword ptr [rsp + 0x80], rax");
// A2 : table rdi, clé rsi ; résultat dans rbx (non volatil : rendu tel quel).
relais_site!("bgd_index_a2", "    mov rdx, rdi\n    mov r8, rsi\n    mov ecx, 1", "    mov rbx, rax");
// B : table rsi, clé rdi ; résultat dans r9.
relais_site!("bgd_index_b", "    mov rdx, rsi\n    mov r8, rdi\n    mov ecx, 2", "    mov qword ptr [rsp + 0xa0], rax");
// C : archives inscrites en rsi+10h, clé [r14] ; résultat dans rbx.
relais_site!("bgd_index_c", "    lea rdx, [rsi + 0x10]\n    mov r8, qword ptr [r14]\n    mov ecx, 3", "    mov rbx, rax");
// D : table du client en rbx+40h, clé [rdi] ; résultat dans rdx.
relais_site!("bgd_index_d", "    lea rdx, [rbx + 0x40]\n    mov r8, qword ptr [rdi]\n    mov ecx, 4", "    mov qword ptr [rsp + 0x90], rax");

extern "C" {
    fn bgd_index_a1();
    fn bgd_index_a2();
    fn bgd_index_b();
    fn bgd_index_c();
    fn bgd_index_d();
}

/// Octets posés sur un site, de `at` à `fin` : `call relais` ; pour un parcours suivi d'une
/// insertion, `test` du registre résultat et `jnz trouve` ; puis `jmp short fin`. Le reste : `int3`.
fn code_site(at: usize, fin: usize, relais: usize, test: Option<([u8; 3], usize)>) -> Option<Vec<u8>> {
    let mut c = vec![0xe8];
    c.extend_from_slice(&patch::rel32(at, relais)?.to_le_bytes());
    if let Some((t, trouve)) = test {
        c.extend_from_slice(&t);
        let ici = at + c.len();
        c.extend_from_slice(&[0x0f, 0x85]);
        c.extend_from_slice(&i32::try_from(trouve as i64 - (ici as i64 + 6)).ok()?.to_le_bytes());
    }
    let saut = fin.checked_sub(at + c.len() + 2)?;
    if saut > 0x7f {
        return None;
    }
    c.extend_from_slice(&[0xeb, saut as u8]);
    c.resize(fin - at, 0xcc);
    Some(c)
}

unsafe fn ecrire(at: usize, octets: &[u8]) -> bool {
    let mut old = 0u32;
    if win::VirtualProtect(at as *mut _, octets.len(), win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return false;
    }
    std::ptr::copy_nonoverlapping(octets.as_ptr(), at as *mut u8, octets.len());
    win::VirtualProtect(at as *mut _, octets.len(), old, &mut old);
    win::FlushInstructionCache(win::GetCurrentProcess(), at as *const _, octets.len());
    true
}

// ---------------------------------------------------------------------------------------------
// Portées : détours des trois fonctions

type Fonction = unsafe extern "system-unwind" fn(usize, usize, usize, usize) -> usize;

static T_CONSTRUCTION: AtomicUsize = AtomicUsize::new(0);
static T_LECTURE: AtomicUsize = AtomicUsize::new(0);
static T_GESTIONNAIRE: AtomicUsize = AtomicUsize::new(0);

/// Appelle la fonction d'origine (deux arguments, rendus tels quels avec les deux suivants) dans
/// une portée.
unsafe fn dans(portee: Portee, trampoline: &AtomicUsize, a: usize, b: usize, c: usize, d: usize) -> usize {
    let _g = Garde::ouvrir(portee);
    let f: Fonction = std::mem::transmute(trampoline.load(Ordering::Relaxed));
    f(a, b, c, d)
}

unsafe extern "system-unwind" fn portee_construction(a: usize, b: usize, c: usize, d: usize) -> usize {
    dans(Portee::Construction, &T_CONSTRUCTION, a, b, c, d)
}

unsafe extern "system-unwind" fn portee_lecture(a: usize, b: usize, c: usize, d: usize) -> usize {
    dans(Portee::Lecture, &T_LECTURE, a, b, c, d)
}

unsafe extern "system-unwind" fn portee_gestionnaire(a: usize, b: usize, c: usize, d: usize) -> usize {
    dans(Portee::Gestionnaire, &T_GESTIONNAIRE, a, b, c, d)
}

// ---------------------------------------------------------------------------------------------
// Installation

/// Après les autres modules du contrôle : leurs recherches lisent ces fonctions intactes.
pub unsafe fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("sync table index: not installed (actif=off)");
        return;
    }
    let m = mode(&cfg);
    if m == Mode::Off {
        log("sync table index: turned off (index_synchro=off)");
        return;
    }
    let module = win::GetModuleHandleW(std::ptr::null()) as usize;
    let Some(img) = Image::mapped(module) else { return };
    let s = match locate(&img) {
        Ok(s) => s,
        Err(e) => {
            log(&format!("sync table index: unknown exe ({e}), not installed"));
            return;
        }
    };
    let Some(page) = patch::alloc_near(module) else {
        log("sync table index: no memory within 2 GB of the exe, not installed");
        return;
    };
    // Un relais par site dans la page proche : jmp [rip+0] ; stub.
    let stubs = [bgd_index_a1 as *const () as usize, bgd_index_a2 as *const () as usize, bgd_index_b as *const () as usize, bgd_index_c as *const () as usize, bgd_index_d as *const () as usize];
    for (k, &stub) in stubs.iter().enumerate() {
        let mut r = vec![0xff, 0x25, 0, 0, 0, 0];
        r.extend_from_slice(&(stub as u64).to_le_bytes());
        std::ptr::copy_nonoverlapping(r.as_ptr(), (page + 0x10 * k) as *mut u8, r.len());
    }
    let m_ = |r: u32| module + r as usize;
    let sites = [
        (m_(s.a + A1.0), m_(s.a + A1.1), None),
        (m_(s.a + A2.0), m_(s.a + A2.1), Some(([0x48, 0x85, 0xdb], m_(s.a2_trouve)))),
        (m_(s.b + B.0), m_(s.b + B.1), Some(([0x4d, 0x85, 0xc9], m_(s.b_trouve)))),
        (m_(s.c + C.0), m_(s.c + C.1), None),
        (m_(s.d + D.0), m_(s.d + D.1), None),
    ];
    let mut codes = Vec::new();
    for (k, &(at, fin, test)) in sites.iter().enumerate() {
        match code_site(at, fin, page + 0x10 * k, test) {
            Some(c) => codes.push((at, c)),
            None => {
                log(&format!("sync table index: site {:?} out of range, not installed", Site::de(k)));
                return;
            }
        }
    }
    // Les portées d'abord : un site posé sans elles ferait le parcours du jeu, rien de plus.
    let portees: [(&str, u32, &[u8], usize, &AtomicUsize); 3] = [
        ("construction du contrôle", s.construction, &PRO_CONSTRUCTION, portee_construction as *const () as usize, &T_CONSTRUCTION),
        ("lecture du contrôle", s.lecture, &PRO_LECTURE, portee_lecture as *const () as usize, &T_LECTURE),
        ("traitement du contrôle", s.gestionnaire, &PRO_GESTIONNAIRE, portee_gestionnaire as *const () as usize, &T_GESTIONNAIRE),
    ];
    let mut posees: Vec<(usize, &[u8])> = Vec::new();
    for (nom, rva, pro, hook, trampoline) in portees {
        let at = m_(rva);
        match patch::install_at(nom, at, pro, at + pro.len(), hook) {
            Ok(t) => {
                trampoline.store(t, Ordering::Relaxed);
                posees.push((at, pro));
            }
            Err(e) => {
                for (at, pro) in posees {
                    patch::restore_at(at, pro);
                }
                log(&format!("sync table index: {e}, not installed"));
                return;
            }
        }
    }
    poser_mode(m);
    for (at, code) in &codes {
        if !ecrire(*at, code) {
            log(&format!("sync table index: site {at:#x} not writable, the game's walk stays there"));
        }
    }
    let ghidra = |r: u32| r as u64 + 0x1_4000_0000;
    log(&format!(
        "sync table index: installed, mode {m:?} (lookup-insert {:#x}, read {:#x}, host lookups {:#x} {:#x}; scopes {:#x} {:#x} {:#x}){}",
        ghidra(s.a),
        ghidra(s.b),
        ghidra(s.c),
        ghidra(s.d),
        ghidra(s.construction),
        ghidra(s.lecture),
        ghidra(s.gestionnaire),
        if crate::cache_synchro::inscriptions().is_some() { "" } else { ", host registry walk kept (no cache_synchro counters)" }
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_cover_the_sites() {
        assert_eq!(pattern(SIG_A).len(), 0xf8);
        assert_eq!(pattern(SIG_B).len(), 0x3e);
        assert_eq!(pattern(SIG_C).len(), 0x3e);
        assert_eq!(pattern(SIG_D).len(), 0x42);
        for (sig, (debut, fin)) in [(SIG_A, A1), (SIG_A, A2), (SIG_B, B), (SIG_C, C), (SIG_D, D)] {
            assert!(debut < fin && fin as usize <= pattern(sig).len());
        }
    }

    #[test]
    fn site_code() {
        let at = 0x1_4000_1000usize;
        let c = code_site(at, at + 0x23, at + 0x10_0000, None).unwrap();
        assert_eq!(c.len(), 0x23);
        assert_eq!(c[0], 0xe8);
        assert_eq!(i32::from_le_bytes(c[1..5].try_into().unwrap()), 0x10_0000 - 5);
        assert_eq!(&c[5..7], &[0xeb, 0x23 - 7]);
        assert!(c[7..].iter().all(|&b| b == 0xcc));
        // Parcours suivi d'une insertion : test rbx,rbx ; jnz trouvé ; jmp fin.
        let c = code_site(at, at + 0x1e, at + 0x10_0000, Some(([0x48, 0x85, 0xdb], at + 0xc2))).unwrap();
        assert_eq!(&c[5..8], &[0x48, 0x85, 0xdb]);
        assert_eq!(&c[8..10], &[0x0f, 0x85]);
        assert_eq!(i32::from_le_bytes(c[10..14].try_into().unwrap()), 0xc2 - 14);
        assert_eq!(&c[14..16], &[0xeb, 0x1e - 16]);
        assert!(code_site(at, at + 4, at + 0x100, None).is_none(), "site trop court");
        assert!(code_site(at, at + 0x200, at + 0x100, None).is_none(), "fin hors d'un saut court");
    }

    const EXE_DIR: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam";
    /// (recherche-insertion, lecture, archives de l'hôte, archives du client, construction, lecture,
    /// traitement) attendus, dans l'ordre de `crate::test_exe` (1.0.12.74, 1.0.12.58, puis 1.0.12.54
    /// d'Epic Games).
    const EXPECTED: [(&str, [u32; 7]); 6] = [
        ("CivilizationVI_DX12.exe", [0x7f_2280, 0x80_c1cd, 0x7f_6901, 0x7f_722a, 0x7f_8560, 0x80_c010, 0x7f_65e0]),
        ("CivilizationVI.exe", [0x7f_1080, 0x80_b16d, 0x7f_56f1, 0x7f_601a, 0x7f_7350, 0x80_afb0, 0x7f_53d0]),
        ("CivilizationVI_DX12.exe", [0x7e_c8a0, 0x80_69bd, 0x7f_0e91, 0x7f_17ba, 0x7f_2af0, 0x80_6800, 0x7f_0b70]),
        ("CivilizationVI.exe", [0x7e_c2f0, 0x80_617d, 0x7f_0951, 0x7f_127a, 0x7f_25b0, 0x80_5fc0, 0x7f_0630]),
        ("CivilizationVI_DX12.exe", [0x7c_5010, 0x7d_620d, 0x7c_9831, 0x7c_a15a, 0x7c_b490, 0x7d_6050, 0x7c_9510]),
        ("CivilizationVI.exe", [0x7c_2580, 0x7d_34fd, 0x7c_6ac1, 0x7c_73ea, 0x7c_8720, 0x7d_3340, 0x7c_67a0]),
    ];

    #[test]
    fn sites_in_known_exes() {
        let mut seen = 0;
        for (i, &(name, expected)) in EXPECTED.iter().enumerate() {
            let path = crate::test_exe(EXE_DIR, i, name);
            let Ok(file) = std::fs::read(&path) else {
                eprintln!("{path} missing, skipped");
                continue;
            };
            seen += 1;
            let img = Image::file(&file).unwrap();
            let s = locate(&img).unwrap_or_else(|e| panic!("{path}: {e}"));
            eprintln!("{path}: {s:x?}");
            assert_eq!([s.a, s.b, s.c, s.d, s.construction, s.lecture, s.gestionnaire], expected, "{path}");
            assert_eq!((s.a2_trouve - s.a, s.b_trouve - s.b), (0x196, 0xd2), "{path}");
        }
        if seen == 0 {
            eprintln!("no game exe found, test skipped");
        }
    }
}
