//! Plantages sous macOS : le jeu ne laisse pas de rapport (pas de .ips dans DiagnosticReports).
//! Un gestionnaire de SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGTRAP et SIGABRT écrit dans
//! RolloverProxy.log le signal, l'adresse fautive et la pile (chaîne des pointeurs de cadre),
//! chaque adresse en module + décalage (dladdr), puis rend la main au gestionnaire d'avant
//! (celui du jeu, ou le comportement par défaut) : le plantage suit son cours.
//!
//! Posé au démarrage, puis de nouveau quand GameCore est chargé si le jeu a remplacé le nôtre.
//!
//! En plus de la pile : tous les registres du contexte (arm64 : x0…x28, fp, lr, sp, pc, et l'adresse
//! fautive `far`), puis les objets C++ trouvés en haut de la pile. Chaque valeur est située : code ou
//! données d'un module (dladdr), ou objet C++ dont la table virtuelle est dans un module. Son type
//! vient du RTTI (table virtuelle[-1] → type_info → nom, démanglé si `__cxa_demangle` est chargé).
//! Une table dont des entrées valent `__cxa_pure_virtual` est celle d'une classe abstraite : l'objet
//! est en cours de construction ou de destruction (le plantage `__cxa_pure_virtual` d'une tâche du
//! jeu, décembre 2026, n'avait sinon que l'adresse de l'appel).

use super::journal::log;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};

#[repr(C)]
#[derive(Clone, Copy)]
struct SigAction {
    handler: usize,
    mask: u32,
    flags: c_int,
}

#[repr(C)]
struct DlInfo {
    fname: *const c_char,
    fbase: *mut c_void,
    sname: *const c_char,
    saddr: *mut c_void,
}

extern "C" {
    fn sigaction(sig: c_int, act: *const SigAction, old: *mut SigAction) -> c_int;
    fn raise(sig: c_int) -> c_int;
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn free(p: *mut c_void);
    static mach_task_self_: u32;
    fn mach_vm_read_overwrite(task: u32, addr: u64, size: u64, data: u64, outsize: *mut u64) -> i32;
}

const SA_ONSTACK: c_int = 0x1;
const SA_SIGINFO: c_int = 0x40;
const SIGNAUX: [(c_int, &str); 6] = [(4, "SIGILL"), (5, "SIGTRAP"), (6, "SIGABRT"), (8, "SIGFPE"), (10, "SIGBUS"), (11, "SIGSEGV")];
const MAX_CADRES: usize = 48;
/// `RTLD_DEFAULT` de macOS.
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
/// Mots lus en haut de la pile, et objets C++ journalisés au plus.
const MOTS_PILE: usize = 1024;
/// Mots de la pile où chercher des adresses de module, et adresses journalisées au plus.
const MOTS_PILE_CODE: usize = 512;
const MAX_MOTS_VUS: usize = 24;
const MAX_OBJETS_PILE: usize = 32;
/// Entrées d'une table virtuelle comparées à `__cxa_pure_virtual`.
const ENTREES_VTABLE: usize = 24;
/// Longueur maximale d'un nom de type lu dans le RTTI.
const MAX_NOM: usize = 256;

static mut ANCIENS: [SigAction; 6] = [SigAction { handler: 0, mask: 0, flags: 0 }; 6];
static DEJA: AtomicBool = AtomicBool::new(false);

pub(super) unsafe fn lire_u64(at: usize) -> Option<u64> {
    let mut v = 0u64;
    let mut lu = 0u64;
    (at != 0 && mach_vm_read_overwrite(mach_task_self_, at as u64, 8, &mut v as *mut u64 as u64, &mut lu) == 0 && lu == 8).then_some(v)
}

/// `module+0xdécalage (symbole)` pour une adresse de code.
unsafe fn situer(a: usize) -> String {
    let mut i: DlInfo = std::mem::zeroed();
    if a == 0 || dladdr(a as *const c_void, &mut i) == 0 || i.fname.is_null() {
        return format!("{a:#x} (?)");
    }
    let f = CStr::from_ptr(i.fname).to_string_lossy();
    let nom = f.rsplit('/').next().unwrap_or(&f).to_string();
    let sym = if i.sname.is_null() {
        String::new()
    } else {
        format!(" {}+{:#x}", CStr::from_ptr(i.sname).to_string_lossy(), a.wrapping_sub(i.saddr as usize))
    };
    format!("{a:#x} {nom}+{:#x}{sym}", a.wrapping_sub(i.fbase as usize))
}

/// Noms des registres de l'état `__ss` du mcontext, dans leur ordre (8 octets chacun).
#[cfg(target_arch = "aarch64")]
const NOMS_REGISTRES: [&str; 33] = [
    "x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11", "x12", "x13", "x14", "x15", "x16", "x17",
    "x18", "x19", "x20", "x21", "x22", "x23", "x24", "x25", "x26", "x27", "x28", "fp", "lr", "sp", "pc",
];
#[cfg(target_arch = "x86_64")]
const NOMS_REGISTRES: [&str; 17] =
    ["rax", "rbx", "rcx", "rdx", "rdi", "rsi", "rbp", "rsp", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15", "rip"];

/// Registres du contexte du signal, et adresse fautive de l'état d'exception.
struct Contexte {
    valeurs: Vec<(&'static str, usize)>,
    /// arm64 : `far` ; x86_64 : `faultvaddr`.
    fautive: usize,
}

impl Contexte {
    fn get(&self, nom: &str) -> usize {
        self.valeurs.iter().find(|(n, _)| *n == nom).map(|(_, v)| *v).unwrap_or(0)
    }
    /// (pc, pointeur de cadre, lr éventuel, sp).
    fn pile(&self) -> (usize, usize, usize, usize) {
        if cfg!(target_arch = "x86_64") {
            (self.get("rip"), self.get("rbp"), 0, self.get("rsp"))
        } else {
            (self.get("pc"), self.get("fp"), self.get("lr"), self.get("sp"))
        }
    }
}

unsafe fn contexte(uc: *const u8) -> Option<Contexte> {
    // ucontext_t : uc_mcontext (pointeur) en +0x30 ; mcontext : état d'exception (16 octets : arm64
    // far puis esr, x86_64 trapno/cpu/err puis faultvaddr), puis état des registres.
    let mc = lire_u64(uc as usize + 0x30)? as usize;
    let fautive = lire_u64(if cfg!(target_arch = "x86_64") { mc + 8 } else { mc })? as usize;
    let ss = mc + 16;
    let mut valeurs = Vec::with_capacity(NOMS_REGISTRES.len());
    for (k, nom) in NOMS_REGISTRES.iter().enumerate() {
        valeurs.push((*nom, lire_u64(ss + k * 8)? as usize));
    }
    Some(Contexte { valeurs, fautive })
}

/// L'adresse est-elle dans un module chargé (code ou données) ?
unsafe fn dans_un_module(a: usize) -> bool {
    let mut i: DlInfo = std::mem::zeroed();
    a != 0 && dladdr(a as *const c_void, &mut i) != 0 && !i.fname.is_null()
}

/// Chaîne terminée par un nul, lue par morceaux de 8 octets (un morceau illisible arrête la lecture).
unsafe fn lire_chaine(at: usize, lire: &dyn Fn(usize) -> Option<u64>) -> Option<Vec<u8>> {
    let mut octets = Vec::new();
    while octets.len() < MAX_NOM {
        let mot = lire(at + octets.len())?.to_le_bytes();
        for b in mot {
            if b == 0 {
                return Some(octets);
            }
            octets.push(b);
        }
    }
    None
}

/// Nom d'un type C++ manglé (`N2AI3JobE`), tel que le RTTI le range : lettres, chiffres, `_`, `$`.
fn nom_mangle_valide(octets: &[u8]) -> bool {
    !octets.is_empty() && octets.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'$')
}

/// Démangle un nom de type avec `__cxa_demangle` s'il est chargé (le jeu charge libc++abi).
unsafe fn demangler(mangle: &[u8]) -> String {
    type Demangle = unsafe extern "C" fn(*const c_char, *mut c_char, *mut usize, *mut c_int) -> *mut c_char;
    let brut = String::from_utf8_lossy(mangle).into_owned();
    let f = dlsym(RTLD_DEFAULT, c"__cxa_demangle".as_ptr());
    if f.is_null() {
        return brut;
    }
    let f: Demangle = std::mem::transmute(f);
    let mut c = mangle.to_vec();
    c.push(0);
    let mut statut: c_int = -1;
    let r = f(c.as_ptr() as *const c_char, std::ptr::null_mut(), std::ptr::null_mut(), &mut statut);
    if r.is_null() {
        return brut;
    }
    let s = if statut == 0 { CStr::from_ptr(r).to_string_lossy().into_owned() } else { brut };
    free(r as *mut c_void);
    s
}

/// Ce que le RTTI dit d'un objet C++ : sa table virtuelle, son type et le nombre d'entrées pure virtual.
#[derive(Debug, PartialEq)]
struct ObjetCpp {
    vtable: usize,
    /// Nom manglé du type, si le RTTI en donne un.
    type_mangle: Option<Vec<u8>>,
    pures: usize,
}

/// `objet` est-il un objet C++ ? Sa table virtuelle doit être dans un module. `lire` lit un mot,
/// `dans_module` dit si une adresse est dans un module chargé (injectés pour les tests).
unsafe fn objet_cpp(
    objet: usize,
    lire: &dyn Fn(usize) -> Option<u64>,
    dans_module: &dyn Fn(usize) -> bool,
    pure_virtual: usize,
) -> Option<ObjetCpp> {
    if objet < 0x1000 || objet % 8 != 0 {
        return None;
    }
    let vtable = lire(objet)? as usize;
    if vtable % 8 != 0 || !dans_module(vtable) {
        return None;
    }
    // Itanium : vtable[-1] = type_info ; type_info + 8 = nom. En arm64, Apple met le bit 63 du
    // pointeur de nom pour un RTTI non unique.
    let type_mangle = lire(vtable.wrapping_sub(8))
        .map(|t| t as usize)
        .filter(|t| *t != 0 && dans_module(*t))
        .and_then(|t| lire(t + 8))
        .map(|n| (n & !(1u64 << 63)) as usize)
        .and_then(|n| lire_chaine(n, lire))
        .filter(|n| nom_mangle_valide(n));
    let mut pures = 0;
    for k in 0..ENTREES_VTABLE {
        match lire(vtable + 8 * k) {
            Some(e) if pure_virtual != 0 && e as usize == pure_virtual => pures += 1,
            Some(e) if dans_module(e as usize) => {}
            _ => break,
        }
    }
    Some(ObjetCpp { vtable, type_mangle, pures })
}

unsafe fn adresse_pure_virtual() -> usize {
    dlsym(RTLD_DEFAULT, c"__cxa_pure_virtual".as_ptr()) as usize
}

/// Description d'un objet C++ pour le journal.
unsafe fn decrire_objet(o: &ObjetCpp) -> String {
    let nom = o.type_mangle.as_deref().map(|m| demangler(m)).unwrap_or_else(|| "type inconnu".to_string());
    let mut s = format!("objet {nom} (vtable {})", situer(o.vtable));
    if o.pures > 0 {
        s += &format!(", {} entrée(s) pure virtual : classe abstraite, objet en construction ou en destruction", o.pures);
    }
    s
}

/// Une valeur de registre : objet C++, sinon adresse d'un module, sinon rien.
unsafe fn decrire_valeur(v: usize, pure_virtual: usize) -> String {
    let lire = |a: usize| lire_u64(a);
    let dans = |a: usize| dans_un_module(a);
    if let Some(o) = objet_cpp(v, &lire, &dans, pure_virtual) {
        return format!(" → {}", decrire_objet(&o));
    }
    if dans_un_module(v) {
        let s = situer(v);
        return format!(" → {}", s.split_once(' ').map(|(_, r)| r).unwrap_or(&s));
    }
    String::new()
}

/// Objets C++ pointés depuis le haut de la pile (sp et au-dessus), sans doublon.
unsafe fn objets_de_la_pile(sp: usize, pure_virtual: usize) -> Vec<String> {
    let lire = |a: usize| lire_u64(a);
    let dans = |a: usize| dans_un_module(a);
    let mut vus = Vec::new();
    let mut lignes = Vec::new();
    for k in 0..MOTS_PILE {
        let Some(v) = lire_u64(sp + 8 * k) else { break };
        let v = v as usize;
        if vus.contains(&v) {
            continue;
        }
        if let Some(o) = objet_cpp(v, &lire, &dans, pure_virtual) {
            vus.push(v);
            let mut ligne = format!("  sp+{:#x} {v:#x} {}", 8 * k, decrire_objet(&o));
            // A game task: the job it runs (at + 8), even destroyed.
            if o.type_mangle.as_deref() == Some(b"N8Platform7JobTaskE") {
                if let Some(t) = lire_u64(v + 8) {
                    ligne += &format!(": {}", super::jobs::describe(t as usize, &lire));
                }
            }
            lignes.push(ligne);
            if lignes.len() == MAX_OBJETS_PILE {
                break;
            }
        }
    }
    lignes
}

extern "C" fn gestionnaire(sig: c_int, info: *const u8, uc: *const u8) {
    unsafe {
        let k = SIGNAUX.iter().position(|(s, _)| *s == sig);
        if !DEJA.swap(true, Ordering::Relaxed) {
            let nom = k.map(|k| SIGNAUX[k].1).unwrap_or("?");
            let adresse = if info.is_null() { 0 } else { lire_u64(info as usize + 24).unwrap_or(0) as usize };
            let mut lignes = vec![format!("plantage : {nom}, adresse {adresse:#x}")];
            if let Some(ctx) = contexte(uc) {
                let (pc, mut fp, lr, sp) = ctx.pile();
                lignes.push(format!("  pc {}", situer(pc)));
                if lr != 0 {
                    lignes.push(format!("  lr {}", situer(lr)));
                }
                for _ in 0..MAX_CADRES {
                    let (Some(suivant), Some(retour)) = (lire_u64(fp), lire_u64(fp + 8)) else { break };
                    if retour == 0 {
                        break;
                    }
                    lignes.push(format!("  {}", situer(retour as usize)));
                    if suivant as usize <= fp {
                        break;
                    }
                    fp = suivant as usize;
                }
                // Mots du haut de la pile qui tombent dans un module : quand le saut est allé hors du
                // code, le premier est l'adresse de retour de l'appelant.
                let mut vus = 0;
                for k in 0..MOTS_PILE_CODE {
                    let Some(v) = lire_u64(sp + 8 * k) else { break };
                    let texte = situer(v as usize);
                    if !texte.ends_with("(?)") {
                        lignes.push(format!("  pile+{:#x} {texte}", 8 * k));
                        vus += 1;
                        if vus == MAX_MOTS_VUS {
                            break;
                        }
                    }
                }
                // Écrit avant la suite : si une lecture plus bas tournait mal, la pile est déjà là.
                log(&lignes.join("\n"));
                lignes.clear();
                let pure = adresse_pure_virtual();
                lignes.push(format!("plantage : registres (adresse fautive {:#x})", ctx.fautive));
                for (nom, v) in &ctx.valeurs {
                    lignes.push(format!("  {nom:>3} {v:#018x}{}", decrire_valeur(*v, pure)));
                }
                lignes.push(super::jobs::current(&|a| lire_u64(a)));
                let objets = objets_de_la_pile(sp, pure);
                lignes.push(format!("plantage : {} objet(s) C++ en haut de la pile", objets.len()));
                lignes.extend(objets);
            }
            log(&lignes.join("\n"));
        }
        // Le gestionnaire d'avant reprend : il est remis, puis le signal repart (faute rejouée en
        // revenant, ou relancé pour SIGABRT/SIGTRAP).
        if let Some(k) = k {
            let ancien = std::ptr::addr_of!(ANCIENS[k]).read();
            sigaction(sig, &ancien, std::ptr::null_mut());
        }
        if sig == 6 || sig == 5 {
            raise(sig);
        }
    }
}

/// Pose le gestionnaire sur chaque signal où il n'est pas déjà.
pub unsafe fn installer(quand: &str) {
    let nouveau = SigAction { handler: gestionnaire as *const () as usize, mask: 0, flags: SA_SIGINFO | SA_ONSTACK };
    let mut poses = Vec::new();
    for (k, (sig, nom)) in SIGNAUX.iter().enumerate() {
        let mut actuel: SigAction = std::mem::zeroed();
        if sigaction(*sig, std::ptr::null(), &mut actuel) != 0 || actuel.handler == gestionnaire as *const () as usize {
            continue;
        }
        if sigaction(*sig, &nouveau, std::ptr::null_mut()) == 0 {
            std::ptr::addr_of_mut!(ANCIENS[k]).write(actuel);
            poses.push(*nom);
        }
    }
    if !poses.is_empty() {
        log(&format!("plantage : gestionnaire posé {quand} ({})", poses.join(", ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    unsafe fn fautif(p: *const u64) -> u64 {
        std::ptr::read_volatile(p)
    }

    /// Le côté qui plante, lancé seulement par `plantage_journalise` (variable BGE_TEST_PLANTAGE) :
    /// gestionnaire posé, lecture à l'adresse 8.
    #[test]
    fn plantage_enfant() {
        if std::env::var_os("BGE_TEST_PLANTAGE").is_none() {
            return;
        }
        unsafe {
            installer("test");
            fautif(8 as *const u64);
        }
    }

    /// Le binaire de test relancé dans un processus neuf (un `fork` d'un processus à plusieurs fils
    /// peut rester bloqué sur un verrou pris ailleurs) : le journal (dossier temporaire) dit le
    /// signal, l'adresse et la pile, et le processus meurt bien du signal.
    #[test]
    fn plantage_journalise() {
        use std::os::unix::process::ExitStatusExt;
        let dir = std::env::temp_dir().join(format!("bge_plantage_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dylib")).unwrap();
        let statut = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "macos::plantage::tests::plantage_enfant", "--test-threads=1", "--nocapture"])
            .env("BGE_TEST_PLANTAGE", "1")
            .env("BGE_DYLIBS", dir.join("dylib"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(statut.signal(), Some(11), "mort par SIGSEGV ({statut:?})");
        let journal = std::fs::read_to_string(dir.join("RolloverProxy.log")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(journal.contains("gestionnaire posé test"), "{journal}");
        assert!(journal.contains("plantage : SIGSEGV, adresse 0x8"), "{journal}");
        assert!(journal.contains("  pc 0x"), "{journal}");
        assert!(journal.contains("  pile+0x"), "{journal}");
        assert!(journal.lines().filter(|l| l.starts_with("  0x")).count() >= 2, "pile : {journal}");
        // Registres : tous, l'adresse fautive (la lecture à 8) et le compte des objets de la pile.
        assert!(journal.contains("plantage : registres (adresse fautive 0x8)"), "{journal}");
        for nom in &NOMS_REGISTRES {
            assert!(journal.lines().any(|l| l.trim_start().starts_with(&format!("{nom} 0x"))), "{nom} : {journal}");
        }
        assert!(journal.contains("objet(s) C++ en haut de la pile"), "{journal}");
    }

    /// Mémoire factice : mots à des adresses données, et une plage tenue pour « module ».
    struct Memoire {
        mots: std::collections::HashMap<usize, u64>,
        module: std::ops::Range<usize>,
    }

    impl Memoire {
        fn lire(&self, a: usize) -> Option<u64> {
            self.mots.get(&a).copied()
        }
        fn chaine(&mut self, a: usize, s: &[u8]) {
            let mut octets = s.to_vec();
            octets.push(0);
            octets.resize(octets.len().div_ceil(8) * 8, 0);
            for (k, mot) in octets.chunks(8).enumerate() {
                self.mots.insert(a + 8 * k, u64::from_le_bytes(mot.try_into().unwrap()));
            }
        }
    }

    const PURE: usize = 0x1_0000_9000;

    /// Objet en 0x5000 : vtable en 0x1_0000_1010 (dans le module), type_info en 0x1_0000_2000, nom
    /// en 0x1_0000_3000. `entrees` : les entrées de la vtable.
    fn memoire(nom: &[u8], bit_non_unique: bool, entrees: &[usize]) -> Memoire {
        let mut m = Memoire { mots: Default::default(), module: 0x1_0000_0000..0x1_0001_0000 };
        let vtable = 0x1_0000_1010;
        m.mots.insert(0x5000, vtable as u64);
        m.mots.insert(vtable - 8, 0x1_0000_2000);
        for (k, e) in entrees.iter().enumerate() {
            m.mots.insert(vtable + 8 * k, *e as u64);
        }
        let n = 0x1_0000_3000u64 | if bit_non_unique { 1 << 63 } else { 0 };
        m.mots.insert(0x1_0000_2008, n);
        m.chaine(0x1_0000_3000, nom);
        m
    }

    fn lire_objet(m: &Memoire, objet: usize) -> Option<ObjetCpp> {
        let lire = |a: usize| m.lire(a);
        let dans = |a: usize| m.module.contains(&a);
        unsafe { objet_cpp(objet, &lire, &dans, PURE) }
    }

    /// Type lu par vtable[-1] → type_info → nom, bit 63 du nom retiré, entrées pure virtual comptées
    /// jusqu'à la première entrée hors module.
    #[test]
    fn objet_cpp_par_le_rtti() {
        let fonction = 0x1_0000_0100;
        for bit in [false, true] {
            let m = memoire(b"N8Platform3JobE", bit, &[fonction, PURE, PURE, fonction, 0]);
            let o = lire_objet(&m, 0x5000).expect("objet");
            assert_eq!(o.vtable, 0x1_0000_1010);
            assert_eq!(o.type_mangle.as_deref(), Some(&b"N8Platform3JobE"[..]), "bit 63 : {bit}");
            assert_eq!(o.pures, 2);
        }
        // Long nom (plusieurs mots) : lu en entier.
        let long = b"N2AI6Detail21CityBuildEvaluatorJobE";
        let m = memoire(long, false, &[fonction]);
        assert_eq!(lire_objet(&m, 0x5000).unwrap().type_mangle.as_deref(), Some(&long[..]));
    }

    /// Pas d'objet : pointeur nul, mal aligné, illisible, ou dont le premier mot n'est pas dans un
    /// module. Pas de type : type_info hors module ou nom invalide, l'objet reste reconnu.
    #[test]
    fn objet_cpp_refuse() {
        let m = memoire(b"N3Foo3BarE", false, &[0x1_0000_0100]);
        assert_eq!(lire_objet(&m, 0), None);
        assert_eq!(lire_objet(&m, 0x5004), None);
        assert_eq!(lire_objet(&m, 0x6000), None);
        let mut hors = memoire(b"N3Foo3BarE", false, &[]);
        hors.mots.insert(0x5000, 0x7000);
        assert_eq!(lire_objet(&hors, 0x5000), None);

        let mut sans_type = memoire(b"N3Foo3BarE", false, &[]);
        sans_type.mots.insert(0x1_0000_1008, 0x8000);
        assert_eq!(lire_objet(&sans_type, 0x5000).unwrap().type_mangle, None);
        let invalide = memoire(b"pas un nom", false, &[]);
        assert_eq!(lire_objet(&invalide, 0x5000).unwrap().type_mangle, None);
    }

    /// `__cxa_demangle` est chargé dans ce processus de test (std Rust ou libc++) ou non : le nom
    /// est démanglé, sinon rendu tel quel.
    #[test]
    fn demangle_ou_brut() {
        let s = unsafe { demangler(b"N8Platform3JobE") };
        assert!(s == "Platform::Job" || s == "N8Platform3JobE", "{s}");
    }
}
