//! Relecture sur place, la part commune à Windows (relecture_sur_place.rs, voir son en-tête) et à macOS
//! (macos_relecture_sur_place.rs) : la copie de la fonction du jeu qui saute les variables déjà égales à
//! celles de l'hôte, et les DeltaDesyncCallbacks des autres. Les décalages ci-dessous sont ceux de
//! Windows, puis ceux de macOS, relevés dans l'exe des deux architectures :
//!
//! - les tables virtuelles des variables et des flux ont deux destructeurs en tête sous macOS (ABI
//!   Itanium), une entrée de plus : toutes les autres sont à +8 ; celle du gestionnaire a les siens à la fin
//!   et ne bouge pas ;
//! - une callback y est un pointeur de méthode de cette ABI, une entrée fait 0x20 octets (voir `methode`).

use super::log;
use super::super::archives::{
    inscrite, selon, type_de, vfn, wr, AR_KEY, AR_MGR, AR_REGISTERED, AR_VARS, AR_VARS_END, MGR_REGISTER, MGR_UNREGISTER, SANS_CLE,
};
use super::super::exe::rd;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

// Archive : ses DeltaDesyncCallbacks (ses autres champs : `archives`).
const AR_CALLBACKS: usize = 0x20;
const AR_CALLBACKS_END: usize = 0x28;
// Flux reçu : tampon, position, taille.
const ST_BUF: usize = 0x08;
const ST_POS: usize = 0x10;
const ST_SIZE: usize = 0x18;
// Vtables : variable, gestionnaire, flux de travail (tampon en `+0x08`).
const VAR_READ: usize = selon(0x08, 0x10);
const VAR_SKIP: usize = selon(0x18, 0x20);
const VAR_WRITE: usize = selon(0x20, 0x28);
const MGR_SCRATCH: usize = 0x40;
const SCRATCH_SIZE: usize = selon(0x10, 0x18);
const SCRATCH_RESET: usize = selon(0x18, 0x20);
const SCRATCH_BUF: usize = 0x08;
// Entrée de DeltaDesyncCallback : indice de la variable (u32), objet, fonction.
const CB_SIZE: usize = selon(0x18, 0x20);
const CB_OBJ: usize = 0x08;
const CB_FN: usize = 0x10;
/// Ajustement de l'objet, seconde moitié d'un pointeur de méthode Itanium.
#[cfg(target_os = "macos")]
const CB_ADJ: usize = 0x18;

pub(super) type Fn1 = unsafe extern "C-unwind" fn(usize) -> usize;
pub(super) type Fn2 = unsafe extern "C-unwind" fn(usize, usize);
type Register = unsafe extern "C-unwind" fn(usize, usize) -> u8;

/// La lecture d'un en-tête d'archive, `f(clé de l'archive, flux)` ; 0 tant que le module n'est pas posé.
pub(super) static HEADER: AtomicUsize = AtomicUsize::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);
const MAX_LOGS: u32 = 200;

fn log_limited(msg: &str) {
    if LOGS.fetch_add(1, Ordering::Relaxed) < MAX_LOGS {
        log(msg);
    }
}

/// Le réglage `relecture_fidele` (dernière occurrence ; `on` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("relecture_fidele=")).last().map(str::trim) != Some("off")
}

/// Écriture complète de `var` dans le flux de travail du gestionnaire : (tampon, taille).
unsafe fn ecriture(mgr: usize, var: usize) -> Option<(usize, usize)> {
    if mgr == 0 {
        return None;
    }
    let s = vfn::<Fn1>(mgr, MGR_SCRATCH)(mgr);
    if s == 0 {
        return None;
    }
    vfn::<Fn2>(s, SCRATCH_RESET)(s, 0);
    vfn::<Fn2>(var, VAR_WRITE)(var, s);
    let n = vfn::<Fn1>(s, SCRATCH_SIZE)(s);
    let buf = rd::<usize>(s + SCRATCH_BUF);
    (buf != 0 && n != 0).then_some((buf, n))
}

/// Les octets suivants du flux reçu sont-ils `n` octets égaux à ceux de `buf` ?
unsafe fn memes_octets(stream: usize, buf: usize, n: usize) -> bool {
    let (data, pos, size) = (rd::<usize>(stream + ST_BUF), rd::<usize>(stream + ST_POS), rd::<usize>(stream + ST_SIZE));
    data != 0
        && pos <= size
        && n <= size - pos
        && std::slice::from_raw_parts(buf as *const u8, n) == std::slice::from_raw_parts((data + pos) as *const u8, n)
}

/// La copie de la relecture du jeu, qui saute les variables déjà égales à celles de l'hôte. Rend les
/// indices des variables relues et le nombre de sautées.
pub(super) unsafe fn relire(archive: usize, stream: usize) -> (Vec<u32>, u32) {
    if rd::<u8>(archive + AR_REGISTERED) != 0 {
        let mgr = rd::<usize>(archive + AR_MGR);
        vfn::<Fn2>(mgr, MGR_UNREGISTER)(mgr, archive);
        wr::<u8>(archive + AR_REGISTERED, 0);
    }
    let header: Fn2 = std::mem::transmute::<usize, Fn2>(HEADER.load(Ordering::Relaxed));
    header(archive + AR_KEY, stream);
    let mgr = rd::<usize>(archive + AR_MGR);
    let (mut relues, mut sautees) = (Vec::new(), 0);
    let mut p = rd::<usize>(archive + AR_VARS);
    let mut i = 0u32;
    while p != rd::<usize>(archive + AR_VARS_END) {
        let var = rd::<usize>(p);
        p += 8;
        i += 1;
        let pos = rd::<usize>(stream + ST_POS);
        if let Some((buf, n)) = ecriture(mgr, var) {
            if memes_octets(stream, buf, n) {
                vfn::<Fn2>(var, VAR_SKIP)(var, stream);
                if rd::<usize>(stream + ST_POS) == pos + n {
                    sautees += 1;
                    continue;
                }
                log_limited(&format!(
                    "in-place re-read: {}: the skip of a variable stopped {} byte(s) after it instead of {n}, read instead",
                    type_name(archive),
                    rd::<usize>(stream + ST_POS).wrapping_sub(pos)
                ));
                wr::<usize>(stream + ST_POS, pos);
            }
        }
        vfn::<Fn2>(var, VAR_READ)(var, stream);
        relues.push(i - 1);
    }
    let mgr = rd::<usize>(archive + AR_MGR);
    if mgr != 0 && rd::<u64>(archive + AR_KEY) != SANS_CLE && vfn::<Register>(mgr, MGR_REGISTER)(mgr, archive) != 0 {
        wr::<u8>(archive + AR_REGISTERED, 1);
    }
    (relues, sautees)
}

/// Relecture sur place sans callback, pour `creation_sur_place` : indices des variables relues ; None
/// si ce module n'est pas posé (le gestionnaire d'origine relit alors tout, sans callback).
pub unsafe fn relire_sans_rappel(archive: usize, stream: usize) -> Option<Vec<u32>> {
    if HEADER.load(Ordering::Relaxed) == 0 {
        return None;
    }
    Some(relire(archive, stream).0)
}

/// Ce qu'appelle l'entrée `c` : (objet, fonction).
#[cfg(not(target_os = "macos"))]
unsafe fn cible(c: usize) -> Option<(usize, usize)> {
    Some((rd::<usize>(c + CB_OBJ), rd::<usize>(c + CB_FN))).filter(|&(_, f)| f != 0)
}

#[cfg(target_os = "macos")]
unsafe fn cible(c: usize) -> Option<(usize, usize)> {
    methode(rd::<usize>(c + CB_OBJ), rd::<usize>(c + CB_FN), rd::<isize>(c + CB_ADJ), cfg!(target_arch = "aarch64"))
}

/// Pointeur de méthode de l'ABI Itanium, comme le jeu l'appelle après un delta (`0x1015fd328` en arm64,
/// `0x100c85fe7` en x86_64) : (objet ajusté, fonction). Une méthode virtuelle est un décalage dans la table
/// virtuelle de l'objet ajusté, que marque le bit 0 : de l'ajustement en arm64, qui vaut alors le double, de
/// la fonction en x86_64.
#[cfg(target_os = "macos")]
unsafe fn methode(objet: usize, f: usize, ajustement: isize, arm: bool) -> Option<(usize, usize)> {
    let (virtuelle, objet, place) = if arm {
        (ajustement & 1 != 0, objet.wrapping_add_signed(ajustement >> 1), f)
    } else {
        (f & 1 != 0, objet.wrapping_add_signed(ajustement), f.wrapping_sub(1))
    };
    if virtuelle {
        return Some((objet, rd::<usize>(rd::<usize>(objet) + place)));
    }
    (f != 0).then_some((objet, f))
}

/// La DeltaDesyncCallback de la variable `i` : (objet, fonction) de la première entrée à cet indice.
unsafe fn rappel(archive: usize, i: u32) -> Option<(usize, usize)> {
    let (b, e) = (rd::<usize>(archive + AR_CALLBACKS), rd::<usize>(archive + AR_CALLBACKS_END));
    if b == 0 || e <= b {
        return None;
    }
    (b..e).step_by(CB_SIZE).find(|&c| rd::<u32>(c) == i).and_then(|c| cible(c))
}

/// Lance la DeltaDesyncCallback de chaque variable relue, comme le chemin de delta, tant que
/// l'archive est inscrite sous sa clé (une callback peut la retirer). Rend le nombre lancé.
unsafe fn rappeler(archive: usize, nom: &str, relues: &[u32]) -> u32 {
    let (mgr, key) = (rd::<usize>(archive + AR_MGR), rd::<u64>(archive + AR_KEY));
    let mut lancees = 0;
    for &i in relues {
        // Celle d'un modificateur le détruit et le refait : rien de l'archive n'est lu avant ce contrôle.
        if mgr == 0 || inscrite(mgr, key) != Some(archive) {
            if lancees == 0 {
                log_limited(&format!("in-place re-read: {nom}: not registered, its callbacks skipped"));
            }
            break;
        }
        let Some((obj, f)) = rappel(archive, i) else { continue };
        let vars = rd::<usize>(archive + AR_VARS);
        let n = (rd::<usize>(archive + AR_VARS_END) - vars) / 8;
        if (i as usize) < n {
            std::mem::transmute::<usize, Fn2>(f)(obj, rd::<usize>(vars + i as usize * 8));
            lancees += 1;
        }
    }
    lancees
}

unsafe fn type_name(archive: usize) -> String {
    format!("{} {:x}", type_de(archive).unwrap_or_else(|| "?".into()), rd::<u64>(archive + AR_KEY))
}

/// Remplace l'appel du gestionnaire du client à la relecture du jeu.
pub(super) unsafe extern "C-unwind" fn relecture_hook(archive: usize, stream: usize) {
    let (relues, sautees) = relire(archive, stream);
    if relues.is_empty() {
        return;
    }
    let nom = type_name(archive);
    let lancees = rappeler(archive, &nom, &relues);
    let indices: Vec<String> = relues.iter().map(u32::to_string).collect();
    log_limited(&format!(
        "in-place re-read: {nom}: {} variable(s) read again (index {}), {sautees} already the host's, {lancees} callback(s) run",
        relues.len(),
        indices.join(", ")
    ));
}

#[cfg(test)]
mod tests {
    use super::super::super::archives::{AR_TYPE, AR_TYPE_END, MGR_BUCKETS};
    use super::*;

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(!enabled("relecture_fidele=off\n"));
        assert!(enabled("relecture_fidele=off\nrelecture_fidele=on\n"));
    }

    // Faux objets du jeu, aux mêmes offsets. Une variable s'écrit `[n][n octets]`.

    #[repr(C)]
    struct Flux {
        vt: usize,
        buf: usize,
        pos: usize,
        size: usize,
    }

    #[repr(C)]
    struct Travail {
        vt: usize,
        buf: usize,
        data: Vec<u8>,
    }

    #[repr(C)]
    struct Gestionnaire {
        vt: usize,
        travail: *mut Travail,
        inscriptions: u32,
        desinscriptions: u32,
    }

    #[repr(C)]
    struct Variable {
        vt: usize,
        valeur: Vec<u8>,
        lectures: u32,
        /// Un saut qui s'arrête un octet trop loin.
        saut_faux: bool,
    }

    unsafe extern "C-unwind" fn lire(var: usize, s: usize) {
        let (v, f) = (&mut *(var as *mut Variable), &mut *(s as *mut Flux));
        let n = rd::<u8>(f.buf + f.pos) as usize;
        v.valeur = std::slice::from_raw_parts((f.buf + f.pos + 1) as *const u8, n).to_vec();
        v.lectures += 1;
        f.pos += 1 + n;
    }

    unsafe extern "C-unwind" fn sauter(var: usize, s: usize) {
        let (v, f) = (&*(var as *const Variable), &mut *(s as *mut Flux));
        f.pos += 1 + rd::<u8>(f.buf + f.pos) as usize + v.saut_faux as usize;
    }

    unsafe extern "C-unwind" fn ecrire(var: usize, s: usize) {
        let (v, t) = (&*(var as *const Variable), &mut *(s as *mut Travail));
        t.data.push(v.valeur.len() as u8);
        t.data.extend_from_slice(&v.valeur);
        t.buf = t.data.as_ptr() as usize;
    }

    unsafe extern "C-unwind" fn travail(mgr: usize) -> usize {
        (*(mgr as *const Gestionnaire)).travail as usize
    }

    unsafe extern "C-unwind" fn vider(s: usize, _: usize) {
        (*(s as *mut Travail)).data.clear();
    }

    unsafe extern "C-unwind" fn taille(s: usize) -> usize {
        (*(s as *const Travail)).data.len()
    }

    unsafe extern "C-unwind" fn inscrire(mgr: usize, _: usize) -> u8 {
        (*(mgr as *mut Gestionnaire)).inscriptions += 1;
        1
    }

    unsafe extern "C-unwind" fn desinscrire(mgr: usize, _: usize) {
        (*(mgr as *mut Gestionnaire)).desinscriptions += 1;
    }

    /// En-tête : la clé, 8 octets.
    unsafe extern "C-unwind" fn entete(cle: usize, s: usize) {
        let f = &mut *(s as *mut Flux);
        wr::<u64>(cle, rd::<u64>(f.buf + f.pos));
        f.pos += 8;
    }

    fn vtable(slots: &[(usize, usize)]) -> Vec<usize> {
        let mut vt = vec![0usize; 0x50 / 8];
        for &(at, f) in slots {
            vt[at / 8] = f;
        }
        vt
    }

    /// Égale : sautée. Différente : relue. Égale mais au saut faux : relue après retour en
    /// arrière. Désinscrite et réinscrite une fois, flux lu jusqu'au bout.
    #[test]
    fn only_differing_variables_are_read() {
        let vt_var = vtable(&[(VAR_READ, lire as Fn2 as usize), (VAR_SKIP, sauter as Fn2 as usize), (VAR_WRITE, ecrire as Fn2 as usize)]);
        let vt_travail = vtable(&[(SCRATCH_SIZE, taille as Fn1 as usize), (SCRATCH_RESET, vider as Fn2 as usize)]);
        let vt_mgr = vtable(&[
            (MGR_REGISTER, inscrire as Register as usize),
            (MGR_UNREGISTER, desinscrire as Fn2 as usize),
            (MGR_SCRATCH, travail as Fn1 as usize),
        ]);
        let mut trav = Travail { vt: vt_travail.as_ptr() as usize, buf: 0, data: Vec::new() };
        let mut mgr = Gestionnaire { vt: vt_mgr.as_ptr() as usize, travail: &mut trav, inscriptions: 0, desinscriptions: 0 };
        let var = |v: &[u8], saut_faux| Variable { vt: vt_var.as_ptr() as usize, valeur: v.to_vec(), lectures: 0, saut_faux };
        let mut vars = [var(b"aa", false), var(b"b", false), var(b"c", true)];
        let ptrs: Vec<usize> = vars.iter_mut().map(|v| v as *mut Variable as usize).collect();
        let type_name = b"AI::Test";
        let mut archive = [0u8; 0x80];
        let a = archive.as_mut_ptr() as usize;
        unsafe {
            wr(a + AR_VARS, ptrs.as_ptr() as usize);
            wr(a + AR_VARS_END, ptrs.as_ptr() as usize + 8 * ptrs.len());
            wr(a + AR_REGISTERED, 1u8);
            wr(a + AR_MGR, &mut mgr as *mut Gestionnaire as usize);
            wr(a + AR_TYPE, type_name.as_ptr() as usize);
            wr(a + AR_TYPE_END, type_name.as_ptr() as usize + type_name.len());
        }
        let mut donnees = 0x1234u64.to_le_bytes().to_vec();
        donnees.extend_from_slice(b"\x02aa\x03bbb\x01c");
        let mut flux = Flux { vt: 0, buf: donnees.as_ptr() as usize, pos: 0, size: donnees.len() };
        HEADER.store(entete as Fn2 as usize, Ordering::Relaxed);
        let (relues, sautees) = unsafe { relire(a, &mut flux as *mut Flux as usize) };
        assert_eq!((relues, sautees), (vec![1, 2], 1));
        assert_eq!(flux.pos, donnees.len());
        assert_eq!(vars[0].lectures, 0);
        assert_eq!((vars[1].lectures, vars[1].valeur.as_slice()), (1, &b"bbb"[..]));
        assert_eq!((vars[2].lectures, vars[2].valeur.as_slice()), (1, &b"c"[..]));
        assert_eq!((mgr.desinscriptions, mgr.inscriptions), (1, 1));
        assert_eq!(unsafe { (rd::<u8>(a + AR_REGISTERED), rd::<u64>(a + AR_KEY)) }, (1, 0x1234));
    }

    unsafe extern "C-unwind" fn noter(obj: usize, var: usize) {
        (*(obj as *mut Vec<usize>)).push(var);
    }

    /// Seules les variables relues lancent leur callback, `f(objet, variable)`, et seulement tant que
    /// l'archive est inscrite sous sa clé (deuxième nœud de son seau).
    #[test]
    fn callbacks_of_read_variables() {
        let mut vus: Vec<usize> = Vec::new();
        let obj = &mut vus as *mut Vec<usize> as usize;
        let vars = [0x100usize, 0x200, 0x300];
        // Les variables 0 et 2, rien pour la 1.
        let mut table = vec![0usize; 2 * CB_SIZE / 8];
        for (k, i) in [0usize, 2].into_iter().enumerate() {
            table[k * CB_SIZE / 8] = i;
            table[(k * CB_SIZE + CB_OBJ) / 8] = obj;
            table[(k * CB_SIZE + CB_FN) / 8] = noter as Fn2 as usize;
        }
        let mut archive = [0u8; 0x80];
        let a = archive.as_mut_ptr() as usize;
        let key = 0x1235u64;
        let autre: [usize; 3] = [0x1231, 0x9999, 0];
        let mut noeud: [usize; 3] = [key as usize, a, 0];
        let mut seaux = [0usize; 4];
        let sx = seaux.as_mut_ptr() as usize;
        let mut mgr = [0u8; 0x30];
        let m = mgr.as_mut_ptr() as usize;
        unsafe {
            wr(a + AR_VARS, vars.as_ptr() as usize);
            wr(a + AR_VARS_END, vars.as_ptr() as usize + 8 * vars.len());
            wr(a + AR_CALLBACKS, table.as_ptr() as usize);
            wr(a + AR_CALLBACKS_END, table.as_ptr() as usize + 8 * table.len());
            wr(a + AR_MGR, m);
            wr(a + AR_KEY, key);
            noeud[1] = a;
            let mut autre = autre;
            autre[2] = noeud.as_mut_ptr() as usize;
            wr(sx + 8, autre.as_ptr() as usize);
            wr(m + MGR_BUCKETS, sx);
            wr(m + MGR_BUCKETS + 8, 4u32);
            assert_eq!(rappeler(a, "Essai", &[1, 2]), 1);
            assert_eq!(vus, [0x300]);
            wr(sx + 8, 0usize);
            assert_eq!(rappeler(a, "Essai", &[0, 2]), 0);
            assert_eq!(vus, [0x300]);
        }
    }

    /// Une archive dont la clé est `SANS_CLE` n'est pas réinscrite, comme dans l'original.
    #[test]
    fn no_key_not_registered() {
        let vt_mgr = vtable(&[(MGR_REGISTER, inscrire as Register as usize), (MGR_UNREGISTER, desinscrire as Fn2 as usize)]);
        let mut mgr = Gestionnaire { vt: vt_mgr.as_ptr() as usize, travail: std::ptr::null_mut(), inscriptions: 0, desinscriptions: 0 };
        let mut archive = [0u8; 0x80];
        let a = archive.as_mut_ptr() as usize;
        unsafe {
            wr(a + AR_MGR, &mut mgr as *mut Gestionnaire as usize);
            wr(a + AR_VARS, a);
            wr(a + AR_VARS_END, a);
        }
        let donnees = SANS_CLE.to_le_bytes();
        let mut flux = Flux { vt: 0, buf: donnees.as_ptr() as usize, pos: 0, size: 8 };
        HEADER.store(entete as Fn2 as usize, Ordering::Relaxed);
        assert_eq!(unsafe { relire(a, &mut flux as *mut Flux as usize) }, (vec![], 0));
        assert_eq!((mgr.desinscriptions, mgr.inscriptions), (0, 0));
        assert_eq!(unsafe { rd::<u8>(a + AR_REGISTERED) }, 0);
    }

    /// Pointeurs de méthode Itanium : fonction directe, virtuelle, nulle, objet ajusté, dans les deux
    /// encodages.
    #[cfg(target_os = "macos")]
    #[test]
    fn member_pointers() {
        let table = [0x1111usize, 0x2222, 0x3333];
        let objet = [0usize, table.as_ptr() as usize];
        let o = objet.as_ptr() as usize;
        unsafe {
            assert_eq!(methode(o, 0x5000, 0, true), Some((o, 0x5000)));
            assert_eq!(methode(o, 0x5000, 0, false), Some((o, 0x5000)));
            assert_eq!(methode(o, 0x5000, 0x20, true), Some((o + 0x10, 0x5000)));
            assert_eq!(methode(o, 0x5000, 0x10, false), Some((o + 0x10, 0x5000)));
            // Troisième entrée de la table de l'objet en +8.
            assert_eq!(methode(o, 0x10, 0x11, true), Some((o + 8, 0x3333)));
            assert_eq!(methode(o, 0x11, 8, false), Some((o + 8, 0x3333)));
            assert_eq!(methode(o, 0, 0, true), None);
            assert_eq!(methode(o, 0, 0, false), None);
        }
    }
}
