//! Vidage de la file des messages entrants après un chargement, sous macOS : le pendant de
//! `flush.rs` (voir son en-tête : un message en file n'est jamais ajouté à un message en morceaux qui
//! arrive encore de la même connexion). Mêmes lignes de journal (`queue flush:`), même réglage
//! (`queue_flush=off`).
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6), adresses de l'exe (base `0x100000000`) :
//!
//! | rôle | arm64 | x86_64 |
//! |---|---|---|
//! | fabrique des messages (flux, connexion, joueur) | `0x100bfcabc` | `0x100caaf50` |
//! | vidage de la file, son appel à la fabrique | `0x100c09904`, `0x100c09d6c` | `0x100cb8890`, `0x100cb8dc6` |
//! | table des morceaux : seaux, nombre de seaux | `0x10d40b560`, `0x10d40b568` | `0x10e229720`, `0x10e229728` |
//!
//! L'identifiant de connexion est sur 64 bits sous macOS (32 sous Windows) : clé de l'entrée en + 0
//! sur 8 octets, seau choisi par sa partie basse modulo le nombre de seaux ; morceaux encore attendus
//! en + 0x20 et entrée suivante en + 0x28, comme sous Windows. Le message créé reçoit la connexion en
//! + 0x10 (8 octets) ; son type est en + 0x1c (Windows + 0x18).
//!
//! L'appel du vidage à la fabrique (`bl` en arm64, `call rel32` en x86_64) est redirigé vers
//! `flush_factory` par une page proche. Tout est vérifié au démarrage (empreinte FNV-1a de la
//! fabrique et du vidage entiers), avant que le jeu n'exécute ce code.

use super::journal::log;
use super::options::lire;
use super::salon_texte::actif_off;
use super::{macho, patch};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fonction {
    nom: &'static str,
    adresse: usize,
    taille: usize,
    empreinte: u64,
}

const fn f(nom: &'static str, adresse: usize, taille: usize, empreinte: u64) -> Fonction {
    Fonction { nom, adresse, taille, empreinte }
}

struct Exe {
    factory: Fonction,
    flush: Fonction,
    /// L'appel du vidage à la fabrique.
    call: usize,
    buckets: usize,
    count: usize,
}

const ARM: Exe = Exe {
    factory: f("fabrique des messages", 0x1_00bf_cabc, 0x1048, 0x3ec1_199d_e58b_4334),
    flush: f("vidage de la file", 0x1_00c0_9904, 0x74c, 0x6184_4474_975b_2394),
    call: 0x1_00c0_9d6c,
    buckets: 0x1_0d40_b560,
    count: 0x1_0d40_b568,
};

const X86: Exe = Exe {
    factory: f("fabrique des messages", 0x1_00ca_af50, 0x12e0, 0x8e87_53ae_6242_4789),
    flush: f("vidage de la file", 0x1_00cb_8890, 0x880, 0xab0e_93a7_5303_9d2b),
    call: 0x1_00cb_8dc6,
    buckets: 0x1_0e22_9720,
    count: 0x1_0e22_9728,
};

const EST_X86: bool = cfg!(target_arch = "x86_64");
const EXE: Exe = if EST_X86 { X86 } else { ARM };

/// Entrée de la table : connexion, morceaux encore attendus, entrée suivante du seau.
const ENTRY_KEY: usize = 0;
const ENTRY_LEFT: usize = 0x20;
const ENTRY_NEXT: usize = 0x28;
/// Message créé : connexion (écrite par la fabrique après la lecture), type du message.
const MSG_CONN: usize = 0x10;
const MSG_TYPE: usize = 0x1c;
/// Une connexion sans entrée : la fabrique construit alors un nouveau message.
const NO_CONNECTION: u64 = 0x7fff_fff1;
/// Plus longue chaîne parcourue (la table a une entrée par connexion dont un message est ouvert).
const MAX_CHAIN: usize = 256;

static SLIDE: AtomicUsize = AtomicUsize::new(0);

type Factory = unsafe extern "C-unwind" fn(*mut c_void, u64, i32) -> *mut u8;

fn image(a: usize) -> usize {
    (a as isize + SLIDE.load(Ordering::Relaxed) as isize) as usize
}

unsafe fn read<T: Copy>(address: usize) -> T {
    std::ptr::read_unaligned(address as *const T)
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// L'entrée de `conn` dans une table de morceaux (`buckets`, `count`), s'il y en a une. Le seau est
/// choisi par la partie basse de la connexion (`udiv w` / `divl`).
unsafe fn find(buckets: usize, count: u32, conn: u64) -> Option<usize> {
    if buckets == 0 || count == 0 {
        return None;
    }
    let mut e: usize = read(buckets + 8 * ((conn as u32) % count) as usize);
    for _ in 0..MAX_CHAIN {
        if e == 0 {
            return None;
        }
        if read::<u64>(e + ENTRY_KEY) == conn {
            return Some(e);
        }
        e = read(e + ENTRY_NEXT);
    }
    None
}

unsafe fn open_entry(conn: u64) -> Option<usize> {
    find(read(image(EXE.buckets)), read(image(EXE.count)), conn)
}

/// Remplace l'appel du vidage à la fabrique (mêmes arguments : flux, connexion, joueur).
unsafe extern "C-unwind" fn flush_factory(stream: *mut c_void, conn: u64, player: i32) -> *mut u8 {
    let factory: Factory = std::mem::transmute(image(EXE.factory.adresse));
    let Some(entry) = open_entry(conn) else { return factory(stream, conn, player) };
    if open_entry(NO_CONNECTION).is_some() {
        return factory(stream, conn, player);
    }
    let left: u32 = read(entry + ENTRY_LEFT);
    let msg = factory(stream, NO_CONNECTION, player);
    if msg.is_null() {
        log(&format!("queue flush: queued message from connection {conn} unreadable ({left} chunks still expected)"));
        return msg;
    }
    std::ptr::write_unaligned(msg.add(MSG_CONN) as *mut u64, conn);
    let kind: u32 = read(msg as usize + MSG_TYPE);
    log(&format!("queue flush: message {kind:#x} from connection {conn} kept out of a chunked message ({left} chunks still expected)"));
    msg
}

/// L'appel réécrit : `bl` (arm64) ou `call rel32` (x86_64) de `at` vers `vers`, s'il est à portée.
fn appel(at: usize, vers: usize) -> Option<Vec<u8>> {
    if EST_X86 {
        patch::rel32_x86(0xe8, at, vers).map(|b| b.to_vec())
    } else {
        patch::branche(at, vers).map(|b| (u32::from_le_bytes(b) | 0x8000_0000).to_le_bytes().to_vec())
    }
}

/// Pose le correctif. Appelée au démarrage, avant que le jeu n'exécute ce code. `Err` : rien n'est
/// posé.
pub unsafe fn installer(_mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    if cfg.lines().filter_map(|l| l.trim().strip_prefix("queue_flush=")).last().map(str::trim) == Some("off") {
        log("queue flush: turned off (queue_flush=off)");
        return Ok(());
    }
    SLIDE.store(slide as usize, Ordering::Relaxed);
    let e = &EXE;
    for f in [&e.factory, &e.flush] {
        if fnv(std::slice::from_raw_parts(image(f.adresse) as *const u8, f.taille)) != f.empreinte {
            return Err(format!("unknown exe ({} at {:#x}), fix not installed", f.nom, f.adresse));
        }
    }
    let call = image(e.call);
    let portee = if EST_X86 { 1 << 30 } else { 120 << 20 };
    let page = patch::executable_near(&patch::jump(flush_factory as Factory as usize), call, portee)?;
    let code = appel(call, page).ok_or("relay out of range, fix not installed")?;
    let methode = patch::write_code(call, &code)?;
    log(&format!("queue flush: queued messages kept out of chunked messages (macOS {}, {methode})", std::env::consts::ARCH));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une table de 3 seaux, une chaîne de deux entrées dans le seau 1 (clés 4 et 7), et la marque de
    /// fin.
    #[test]
    fn finds_entries_by_connection() {
        let mut e7 = [0u8; 0x30];
        e7[..8].copy_from_slice(&7u64.to_le_bytes());
        let mut e4 = [0u8; 0x30];
        e4[..8].copy_from_slice(&4u64.to_le_bytes());
        e4[ENTRY_NEXT..ENTRY_NEXT + 8].copy_from_slice(&(e7.as_ptr() as u64).to_le_bytes());
        let buckets: [u64; 4] = [0, e4.as_ptr() as u64, 0, u64::MAX];
        unsafe {
            let p = buckets.as_ptr() as usize;
            assert_eq!(find(p, 3, 4), Some(e4.as_ptr() as usize));
            assert_eq!(find(p, 3, 7), Some(e7.as_ptr() as usize));
            assert_eq!(find(p, 3, 1), None);
            assert_eq!(find(p, 3, 0), None);
            assert_eq!(find(p, 0, 4), None);
            assert_eq!(find(0, 3, 4), None);
            assert_eq!(find(p, 3, (1 << 32) | 4), None, "la clé entière compte, pas seulement sa partie basse");
        }
    }

    #[test]
    fn appel_relatif() {
        if EST_X86 {
            assert_eq!(appel(0x1000, 0x2000).unwrap(), [0xe8, 0xfb, 0x0f, 0, 0]);
        } else {
            assert_eq!(appel(0x1000, 0x2000).unwrap(), 0x9400_0400u32.to_le_bytes());
        }
    }

    fn exe() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child");
        std::fs::read(p).ok()
    }

    fn tranche(b: &[u8], cpu: u32) -> Option<&[u8]> {
        let be = |o: usize| b.get(o..o + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap()));
        if be(0)? != 0xcafe_babe {
            return None;
        }
        (0..be(4)? as usize).find_map(|i| {
            let e = 8 + 20 * i;
            (be(e)? == cpu).then(|| b.get(be(e + 8)? as usize..(be(e + 8)? + be(e + 12)?) as usize)).flatten()
        })
    }

    fn decalage(t: &[u8], a: usize) -> usize {
        let u32_ = |o: usize| u32::from_le_bytes(t[o..o + 4].try_into().unwrap()) as usize;
        let u64_ = |o: usize| u64::from_le_bytes(t[o..o + 8].try_into().unwrap()) as usize;
        let mut o = 32;
        for _ in 0..u32_(16) {
            if u32_(o) == 0x19 {
                let (vm, fo, fs) = (u64_(o + 24), u64_(o + 40), u64_(o + 48));
                if (vm..vm + fs).contains(&a) {
                    return fo + a - vm;
                }
            }
            o += u32_(o + 4);
        }
        panic!("{a:#x} hors des segments");
    }

    fn octets(t: &[u8], a: usize, n: usize) -> &[u8] {
        &t[decalage(t, a)..decalage(t, a) + n]
    }

    fn mot(t: &[u8], a: usize) -> u32 {
        u32::from_le_bytes(octets(t, a, 4).try_into().unwrap())
    }

    fn empreintes(t: &[u8], e: &Exe) {
        for f in [&e.factory, &e.flush] {
            assert_eq!(fnv(octets(t, f.adresse, f.taille)), f.empreinte, "{} en {:#x}", f.nom, f.adresse);
        }
        assert!((e.flush.adresse..e.flush.adresse + e.flush.taille).contains(&e.call));
    }

    #[test]
    fn exe_arm64() {
        let Some(b) = exe() else { return };
        let t = tranche(&b, 0x0100_000c).expect("tranche arm64");
        empreintes(t, &ARM);
        // L'appel : bl fabrique, connexion 64 bits et joueur de l'entrée de la file juste avant.
        let m = mot(t, ARM.call);
        assert_eq!(m & 0xfc00_0000, 0x9400_0000, "bl");
        assert_eq!(ARM.call as i64 + (((m << 6) as i32 >> 6) as i64) * 4, ARM.factory.adresse as i64);
        assert_eq!(mot(t, ARM.call - 0xc), 0xf940_1341, "ldr x1, [x26, #0x20]");
        assert_eq!(mot(t, ARM.call - 0x8), 0xb940_2b42, "ldr w2, [x26, #0x28]");
        // La fabrique : seaux et nombre (adrp x27 ; add x27, #0x560 ; ldr w8, [x27, #8] ; ldr x9, [x27]).
        let adrp = mot(t, ARM.factory.adresse + 0x48);
        let page = ((((adrp >> 5) & 0x7_ffff) << 2 | (adrp >> 29) & 3) as usize) << 12;
        let base = ((ARM.factory.adresse + 0x48) & !0xfff) + page + ((mot(t, ARM.factory.adresse + 0x4c) >> 10) & 0xfff) as usize;
        assert_eq!(base, ARM.buckets);
        assert_eq!(base + 8, ARM.count);
        assert_eq!(mot(t, ARM.factory.adresse + 0x50), 0xb940_0b68, "ldr w8, [x27, #8]");
        // Clé 64 bits en + 0, suivante en + 0x28 ; morceaux attendus en + 0x20 ; connexion du message en + 0x10.
        assert_eq!(mot(t, 0x1_00bf_cb28), 0xf940_02aa, "ldr x10, [x21]");
        assert_eq!(mot(t, 0x1_00bf_cb34), 0xf940_16b5, "ldr x21, [x21, #0x28]");
        assert_eq!(mot(t, 0x1_00bf_d5a4), 0xb940_22a8, "ldr w8, [x21, #0x20]");
        assert_eq!(mot(t, 0x1_00bf_d6a8), 0xf900_0a68, "str x8, [x19, #0x10]");
    }

    #[test]
    fn exe_x86_64() {
        let Some(b) = exe() else { return };
        let t = tranche(&b, 0x0100_0007).expect("tranche x86_64");
        empreintes(t, &X86);
        let c = octets(t, X86.call, 5);
        assert_eq!(c[0], 0xe8);
        assert_eq!((X86.call as i64 + 5 + i32::from_le_bytes(c[1..5].try_into().unwrap()) as i64) as usize, X86.factory.adresse);
        // movq 0x20(%r15,%r12), %rsi ; movl 0x28(%r15,%r12), %edx
        assert_eq!(octets(t, 0x1_00cb_8db9, 5), [0x4b, 0x8b, 0x74, 0x27, 0x20]);
        assert_eq!(octets(t, 0x1_00cb_8dbe, 5), [0x43, 0x8b, 0x54, 0x27, 0x28]);
        // Nombre de seaux et seaux, rip-relatifs.
        let rip = |at: usize, n: usize| (at as i64 + n as i64 + i32::from_le_bytes(octets(t, at + n - 4, 4).try_into().unwrap()) as i64) as usize;
        assert_eq!(octets(t, 0x1_00ca_af99, 2), [0x8b, 0x0d]);
        assert_eq!(rip(0x1_00ca_af99, 6), X86.count);
        assert_eq!(octets(t, 0x1_00ca_afa5, 3), [0x48, 0x8b, 0x05]);
        assert_eq!(rip(0x1_00ca_afa5, 7), X86.buckets);
        // cmp %rbx,(%r15) (clé 64 bits) ; mov 0x28(%r15),%r15 ; decl 0x20(%r15) ; mov %rax,0x10(%rbx).
        assert_eq!(octets(t, 0x1_00ca_afc0, 3), [0x49, 0x39, 0x1f]);
        assert_eq!(octets(t, 0x1_00ca_afc9, 4), [0x4d, 0x8b, 0x7f, 0x28]);
        assert_eq!(octets(t, 0x1_00ca_bc6e, 4), [0x41, 0xff, 0x4f, 0x20]);
        assert_eq!(octets(t, 0x1_00ca_bd70, 4), [0x48, 0x89, 0x43, 0x10]);
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        super::super::cibles::verifier("Civ6_Exe_Child", &[("fabrique des messages", ARM.factory.adresse, X86.factory.adresse)]);
    }
}
