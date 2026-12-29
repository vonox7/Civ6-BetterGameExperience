//! Regroupement des instantanés de l'interface sous macOS : le pendant de `coalesce.rs` (voir son
//! en-tête : villes d'un joueur et diplomatie d'un joueur, notées pendant une portée puis rejouées
//! une fois chacune, dans l'ordre de première apparition, à la fermeture de la plus externe).
//! Mêmes réglages : `mode=off|count|coalesce` (coalesce par défaut), `portee=cascade|message`
//! (message par défaut). Le détour de la passe sert aussi à `rendements_empire` (`ui_rendements`) et à
//! `priorites`, correctif POL : il est donc posé quels que soient ces réglages, comme sous Windows.
//!
//! Retrouvé dans GameCore_XP2 (Civ6 Aspyr 1.4.6), adresses relatives à l'image :
//!
//! | | arm64 | x86_64 | Windows |
//! |---|---|---|---|
//! | villes d'un joueur (événement, joueur) | `0x7b418` | `0x809d0` | `180072f80` |
//! | diplomatie d'un joueur (événement, joueur) | `0x26d24c` | `0x24d230` | `1800b7630` |
//! | gestionnaire : diplomatie des deux joueurs d'un événement | `0x26cf90` | `0x24cfc0` | (appel) |
//! | gestionnaire : diplomatie de chaque joueur en jeu | `0x26d174` | `0x24d160` | (appel) |
//! | DeclareWar | `0x91e038` | `0x90ac30` | `1802a1f90` |
//! | passe de `Game::Processor::Update` | `0x642e9c` | `0x642c80` | `18004afc0` |
//!
//! Les deux instantanés se reconnaissent à leur hachage (`0xe431107f` villes, `0x233209fd`
//! diplomatie) ; l'instantané des villes est le seul des gestionnaires à parcourir les villes du
//! joueur (19 appels, comme sous Windows). Le compilateur du Mac a mis l'instantané diplomatique en
//! ligne dans deux gestionnaires : ils sont détournés à leur tour et refaits en demandes de la
//! fonction autonome, au corps identique (joueurs en `événement + 0x50` et `+0x54` ; joueurs en jeu
//! en `+0x278..+0x280` de `0x27a1b8()` / `0x25b250()`). DeclareWar se reconnaît à sa structure
//! (`cmp w1, -1`, équipe en `this + 0x98`, parcours des joueurs en jeu puis de tous les joueurs,
//! `+0x6e8`), 10 appels comme sous Windows. Prologues recopiés sans adresse relative ; empreintes
//! des fonctions entières.

// Les relevés de l'autre architecture ne servent qu'aux tests qui lisent le jeu installé.
#![allow(dead_code)]

use super::journal::log;
use super::patch;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Mutex;

struct Fonction {
    adresse: usize,
    taille: usize,
    empreinte: u64,
    prologue: usize,
}

struct Jeu {
    villes: Fonction,
    diplo: Fonction,
    diplo_paire: Fonction,
    diplo_tous: Fonction,
    declare: Fonction,
    passe: Fonction,
    /// () -> objet dont `+0x278..+0x280` liste les joueurs en jeu (u32)
    en_jeu: usize,
}

const ARM: Jeu = Jeu {
    villes: Fonction { adresse: 0x7b418, taille: 0xf4, empreinte: 0x0897_95ca_7e62_392b, prologue: 16 },
    diplo: Fonction { adresse: 0x26d24c, taille: 0xac, empreinte: 0x3150_1729_af4d_5950, prologue: 16 },
    diplo_paire: Fonction { adresse: 0x26cf90, taille: 0x13c, empreinte: 0x4a27_05d7_bb41_c037, prologue: 16 },
    diplo_tous: Fonction { adresse: 0x26d174, taille: 0xd8, empreinte: 0xa399_799c_5246_13dd, prologue: 16 },
    declare: Fonction { adresse: 0x91e038, taille: 0x1c0, empreinte: 0x4123_679d_a116_3ee1, prologue: 16 },
    passe: Fonction { adresse: 0x642e9c, taille: 0x914, empreinte: 0x698b_205e_c8a3_d58f, prologue: 16 },
    en_jeu: 0x27a1b8,
};

const X86: Jeu = Jeu {
    villes: Fonction { adresse: 0x809d0, taille: 0xf0, empreinte: 0x23b4_4e77_ad73_7a39, prologue: 14 },
    diplo: Fonction { adresse: 0x24d230, taille: 0xa0, empreinte: 0x5e32_fc8f_d534_ddb7, prologue: 15 },
    diplo_paire: Fonction { adresse: 0x24cfc0, taille: 0x110, empreinte: 0x1b06_6a9a_188a_9699, prologue: 15 },
    diplo_tous: Fonction { adresse: 0x24d160, taille: 0xd0, empreinte: 0xedfb_e7cd_03bd_464f, prologue: 14 },
    declare: Fonction { adresse: 0x90ac30, taille: 0x1d0, empreinte: 0x79fa_3d2c_e733_fab7, prologue: 17 },
    passe: Fonction { adresse: 0x642c80, taille: 0xac0, empreinte: 0xc14c_01d2_e375_3624, prologue: 20 },
    en_jeu: 0x25b250,
};

const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    Count = 1,
    Coalesce = 2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Scope {
    Cascade = 0,
    Message = 1,
}

static MODE: AtomicU8 = AtomicU8::new(Mode::Coalesce as u8);
static SCOPE: AtomicU8 = AtomicU8::new(Scope::Message as u8);
static BASE: AtomicUsize = AtomicUsize::new(0);
static T_VILLES: AtomicUsize = AtomicUsize::new(0);
static T_DIPLO: AtomicUsize = AtomicUsize::new(0);
static T_PAIRE: AtomicUsize = AtomicUsize::new(0);
static T_TOUS: AtomicUsize = AtomicUsize::new(0);
static T_DECLARE: AtomicUsize = AtomicUsize::new(0);
static T_PASSE: AtomicUsize = AtomicUsize::new(0);
/// Le détour de la passe est écrit (`T_PASSE` est rempli avant, même si l'écriture échoue).
static PASSE_POSEE: AtomicBool = AtomicBool::new(false);
/// Appelée à la fin de la passe la plus externe (`rendements_empire::after_step`), 0 : aucune.
static APRES_PASSE: AtomicUsize = AtomicUsize::new(0);

fn mode() -> Mode {
    match MODE.load(Ordering::Relaxed) {
        0 => Mode::Off,
        1 => Mode::Count,
        _ => Mode::Coalesce,
    }
}

fn scope() -> Scope {
    if SCOPE.load(Ordering::Relaxed) == 1 { Scope::Message } else { Scope::Cascade }
}

/// Les réglages `mode` et `portee` de `rollover_proxy.cfg` (dernières occurrences).
pub fn reglages(cfg: &str) -> (Mode, Scope) {
    let dernier = |cle: &str| cfg.lines().filter_map(|l| l.trim().strip_prefix(cle)).last().map(str::trim);
    let mode = match dernier("mode=") {
        Some("off") => Mode::Off,
        Some("count") => Mode::Count,
        _ => Mode::Coalesce,
    };
    let scope = if dernier("portee=") == Some("cascade") { Scope::Cascade } else { Scope::Message };
    (mode, scope)
}

/// L'instantané des villes d'un joueur, par son adresse : détourné, il passe par `request`.
pub unsafe fn villes(base: usize, event: usize, player: u32) {
    let f: unsafe extern "C" fn(usize, u32) = std::mem::transmute(base + JEU.villes.adresse);
    f(event, player)
}

/// `rendements_empire` : la fonction à appeler à la fin de la passe la plus externe.
pub fn apres_passe(f: unsafe fn()) {
    APRES_PASSE.store(f as usize, Ordering::Relaxed);
}

extern "C" {
    fn pthread_self() -> usize;
}

fn fil() -> u64 {
    unsafe { pthread_self() as u64 }
}

fn maintenant() -> i64 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_nanos() as i64 + 1
}

fn ms(n: i64) -> f64 {
    n as f64 / 1e6
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    City = 0,
    Diplo = 1,
}

#[derive(Default)]
struct Pending {
    depth: u32,
    max_depth: u32,
    start: i64,
    declare_calls: u32,
    calls: [u32; 2],
    pending: Vec<(u8, usize, u32)>,
}

impl Pending {
    fn unique(&self, kind: Kind) -> u32 {
        self.pending.iter().filter(|p| p.0 == kind as u8).count() as u32
    }
}

static OWNER: AtomicU64 = AtomicU64::new(0);
static PENDING: Mutex<Pending> =
    Mutex::new(Pending { depth: 0, max_depth: 0, start: 0, declare_calls: 0, calls: [0; 2], pending: Vec::new() });

fn pending() -> std::sync::MutexGuard<'static, Pending> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

unsafe fn call_snapshot(kind: u8, event: usize, player: u32) {
    let tramp = if kind == Kind::City as u8 { &T_VILLES } else { &T_DIPLO };
    let f: unsafe extern "C" fn(usize, u32) = std::mem::transmute(tramp.load(Ordering::Relaxed));
    f(event, player)
}

/// L'événement est un pointeur (rendu tel quel à l'envoi) ; le joueur, `w1`/`esi` : 32 bits.
unsafe fn request(kind: Kind, event: usize, player: u32) {
    let mut defer = false;
    if OWNER.load(Ordering::Relaxed) == fil() {
        let mut p = pending();
        p.calls[kind as usize] += 1;
        let key = (kind as u8, event, player);
        if !p.pending.contains(&key) {
            p.pending.push(key);
        }
        defer = mode() == Mode::Coalesce;
    }
    if !defer {
        call_snapshot(kind as u8, event, player);
    }
}

unsafe extern "C" fn hook_villes(event: usize, player: u32) {
    request(Kind::City, event, player)
}

unsafe extern "C" fn hook_diplo(event: usize, player: u32) {
    request(Kind::Diplo, event, player)
}

/// Le gestionnaire qui met en ligne deux instantanés diplomatiques : joueurs en `+0x50` et `+0x54`.
unsafe extern "C" fn hook_paire(event: usize, donnees: usize) {
    if donnees == 0 {
        let f: unsafe extern "C" fn(usize, usize) = std::mem::transmute(T_PAIRE.load(Ordering::Relaxed));
        return f(event, donnees);
    }
    let (a, b) = (*((donnees + 0x50) as *const u32), *((donnees + 0x54) as *const u32));
    request(Kind::Diplo, event, a);
    request(Kind::Diplo, event, b);
}

/// Le gestionnaire qui met en ligne un instantané diplomatique par joueur en jeu, dans l'ordre de
/// la liste (relue à chaque tour de boucle, comme l'originale).
unsafe extern "C" fn hook_tous(event: usize) {
    let en_jeu: unsafe extern "C" fn() -> usize = std::mem::transmute(BASE.load(Ordering::Relaxed) + JEU.en_jeu);
    let mut i = 0usize;
    loop {
        let o = en_jeu();
        let (debut, fin) = (*((o + 0x278) as *const usize), *((o + 0x280) as *const usize));
        let p = debut + 4 * i;
        if p >= fin {
            break;
        }
        request(Kind::Diplo, event, *(p as *const u32));
        i += 1;
    }
}

unsafe fn enter(declare: bool) -> bool {
    let tid = fil();
    let owner = OWNER.load(Ordering::Relaxed);
    if owner != 0 && owner != tid {
        return false;
    }
    let mut p = pending();
    if p.depth == 0 {
        *p = Pending { start: maintenant(), ..Pending::default() };
        OWNER.store(tid, Ordering::Relaxed);
    }
    p.depth += 1;
    p.max_depth = p.max_depth.max(p.depth);
    p.declare_calls += declare as u32;
    true
}

unsafe fn leave() {
    let done = {
        let mut p = pending();
        p.depth -= 1;
        (p.depth == 0).then(|| std::mem::take(&mut *p))
    };
    if let Some(p) = done {
        OWNER.store(0, Ordering::Relaxed);
        finish(p);
    }
}

type DeclareFn = unsafe extern "C" fn(usize, usize, usize, usize, usize, usize);

unsafe extern "C" fn hook_declare(this: usize, target: usize, reason: usize, force: usize, a5: usize, a6: usize) {
    let f: DeclareFn = std::mem::transmute(T_DECLARE.load(Ordering::Relaxed));
    if !enter(true) {
        return f(this, target, reason, force, a5, a6);
    }
    f(this, target, reason, force, a5, a6);
    leave();
}

static STEP_DEPTH: AtomicU32 = AtomicU32::new(0);

/// Vrai pendant une passe de `Game::Processor::Update` (détour posé).
pub fn in_step() -> bool {
    STEP_DEPTH.load(Ordering::Relaxed) != 0
}

/// Le détour de la passe est posé : `in_step` est fiable.
pub fn passe_posee() -> bool {
    PASSE_POSEE.load(Ordering::Relaxed)
}

unsafe extern "C-unwind" fn hook_passe(a: usize, b: usize, c: usize, d: usize) -> usize {
    let f: unsafe extern "C-unwind" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_PASSE.load(Ordering::Relaxed));
    let scoped = T_VILLES.load(Ordering::Relaxed) != 0 && mode() != Mode::Off && scope() == Scope::Message && enter(false);
    if STEP_DEPTH.fetch_add(1, Ordering::Relaxed) == 0 {
        super::priorites::avant_passe();
    }
    let r = f(a, b, c, d);
    // Encore dans la passe et dans la portée : ce qui y est fait suit le même chemin que le reste.
    if STEP_DEPTH.load(Ordering::Relaxed) == 1 {
        super::priorites::apres_passe();
    }
    if scoped {
        leave();
    }
    if STEP_DEPTH.fetch_sub(1, Ordering::Relaxed) == 1 {
        let apres = APRES_PASSE.load(Ordering::Relaxed);
        if apres != 0 {
            let apres: unsafe fn() = std::mem::transmute(apres);
            apres();
        }
    }
    r
}

static BURST: Mutex<[u64; 7]> = Mutex::new([0; 7]);
static LAST: AtomicI64 = AtomicI64::new(0);

fn flush_burst() {
    let b = std::mem::take(&mut *BURST.lock().unwrap_or_else(|e| e.into_inner()));
    if b[0] > 0 && (b[1] > 0 || b[3] > 0) {
        log(&format!(
            "passes mode={:?} portee={:?} passes={} villes_demandees={} villes_uniques={} diplo_demandees={} \
             diplo_uniques={} portee_ms={:.1} rejeu_ms={:.1}",
            mode(),
            scope(),
            b[0],
            b[1],
            b[2],
            b[3],
            b[4],
            ms(b[5] as i64),
            ms(b[6] as i64),
        ));
    }
}

unsafe fn finish(p: Pending) {
    let scope_end = maintenant();
    if mode() == Mode::Coalesce {
        for &(kind, event, player) in &p.pending {
            call_snapshot(kind, event, player);
        }
    }
    let flush_end = maintenant();
    if p.declare_calls > 1 || (p.declare_calls == 1 && p.calls[0] + p.calls[1] > 0) {
        let players: Vec<String> = p
            .pending
            .iter()
            .map(|&(k, e, pl)| format!("{}{}:{:#x}", if k == Kind::City as u8 { "v" } else { "d" }, pl as i32, e))
            .collect();
        log(&format!(
            "cascade mode={:?} declarewar={} profondeur_max={} instantanes_demandes={} uniques={} \
             diplo_demandes={} diplo_uniques={} cascade_ms={:.1} rejeu_ms={:.1} joueurs=[{}]",
            mode(),
            p.declare_calls,
            p.max_depth,
            p.calls[0],
            p.unique(Kind::City),
            p.calls[1],
            p.unique(Kind::Diplo),
            ms(scope_end - p.start),
            ms(flush_end - scope_end),
            players.join(" "),
        ));
        return;
    }
    if p.declare_calls > 0 {
        return;
    }
    let last = LAST.swap(flush_end, Ordering::Relaxed);
    if last != 0 && ms(p.start - last) > 1000.0 {
        flush_burst();
    }
    let mut b = BURST.lock().unwrap_or_else(|e| e.into_inner());
    b[0] += 1;
    b[1] += p.calls[0] as u64;
    b[2] += p.unique(Kind::City) as u64;
    b[3] += p.calls[1] as u64;
    b[4] += p.unique(Kind::Diplo) as u64;
    b[5] += (scope_end - p.start) as u64;
    b[6] += (flush_end - scope_end) as u64;
}

unsafe fn conforme(base: usize, f: &Fonction) -> Result<(), String> {
    if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
        return Err(format!("version inattendue ({:#x}), aucun détour", f.adresse));
    }
    Ok(())
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

unsafe fn poser(base: usize, f: &Fonction, hook: usize, tramp: &'static AtomicUsize) -> Result<&'static str, String> {
    patch::hook_with_trampoline_publie(base + f.adresse, f.prologue, hook, tramp)
}

unsafe fn poser_passe(base: usize) -> Result<&'static str, String> {
    let methode = poser(base, &JEU.passe, hook_passe as *const () as usize, &T_PASSE)?;
    PASSE_POSEE.store(true, Ordering::Relaxed);
    Ok(methode)
}

/// Pose les détours. Celui de la passe l'est toujours : `priorites` (POL) et `rendements_empire` en ont
/// besoin même en mode off ou avec `portee=cascade`.
pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    let (mode, scope) = reglages(cfg);
    MODE.store(mode as u8, Ordering::Relaxed);
    SCOPE.store(scope as u8, Ordering::Relaxed);
    BASE.store(base, Ordering::Relaxed);
    if mode == Mode::Off {
        conforme(base, &JEU.passe)?;
        poser_passe(base)?;
        return Ok("mode=off : seule la passe est détournée (rendements d'empire, priorités du tour)".into());
    }
    for f in [&JEU.villes, &JEU.diplo, &JEU.diplo_paire, &JEU.diplo_tous, &JEU.declare, &JEU.passe] {
        conforme(base, f)?;
    }
    // Les instantanés d'abord : les gestionnaires et les portées les appellent par leur trampoline.
    poser(base, &JEU.villes, hook_villes as *const () as usize, &T_VILLES)?;
    poser(base, &JEU.diplo, hook_diplo as *const () as usize, &T_DIPLO)?;
    poser(base, &JEU.diplo_paire, hook_paire as *const () as usize, &T_PAIRE)?;
    poser(base, &JEU.diplo_tous, hook_tous as *const () as usize, &T_TOUS)?;
    poser(base, &JEU.declare, hook_declare as *const () as usize, &T_DECLARE)?;
    let methode = poser_passe(base)?;
    Ok(format!("détours posés, mode {mode:?}, portée {scope:?} ({methode})"))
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

    fn toutes(j: &Jeu) -> [&Fonction; 6] {
        [&j.villes, &j.diplo, &j.diplo_paire, &j.diplo_tous, &j.declare, &j.passe]
    }

    #[test]
    fn reglage() {
        assert_eq!(reglages(""), (Mode::Coalesce, Scope::Message));
        assert_eq!(reglages("mode=count\nportee=cascade\n"), (Mode::Count, Scope::Cascade));
        assert_eq!(reglages("mode=off"), (Mode::Off, Scope::Message));
    }

    #[test]
    fn fonctions_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        for f in toutes(&ARM) {
            assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte, "{:#x}", f.adresse);
            for k in 0..f.prologue / 4 {
                let m = mot(f.adresse + 4 * k);
                let relatif = m & 0x9f00_0000 == 0x9000_0000 || m & 0x9f00_0000 == 0x1000_0000 || m & 0x7c00_0000 == 0x1400_0000 || m & 0x3b00_0000 == 0x1800_0000 || m & 0x7e00_0000 == 0x3400_0000 || m & 0x7e00_0000 == 0x3600_0000 || m & 0xff00_0010 == 0x5400_0000;
                assert!(!relatif, "{:#x} : instruction relative en +{}", f.adresse, 4 * k);
            }
        }
        // Hachages des deux instantanés (mov w2 / movk).
        assert_eq!((mot(0x7b4d0), mot(0x7b4d4)), (0x5282_0fe2, 0x72bc_8622), "0xe431107f");
        assert_eq!((mot(0x26d2c4), mot(0x26d2c8)), (0x5281_3fa2, 0x72a4_6642), "0x233209fd");
        // Gestionnaire des deux joueurs : +0x50 et +0x54 ; liste des joueurs en jeu : +0x278.
        assert_eq!(mot(0x26cfa8), 0xb940_5035, "ldr w21, [x1, #0x50]");
        assert_eq!(mot(0x26d02c), 0xb940_5694, "ldr w20, [x20, #0x54]");
        assert_eq!(patch::cible_branche(0x26d18c, mot(0x26d18c)), Some(ARM.en_jeu));
        assert_eq!(mot(0x26d190), 0xf941_3c14, "ldr x20, [x0, #0x278]");
        // DeclareWar : 10 appels comme sous Windows (9 `bl` et un `b` en fin de fonction).
        let appels = (0xcb8 / 4..0xfc93a8 / 4).map(|i| 4 * i).filter(|&a| mot(a) >> 26 & 0x1f == 0x05 && patch::cible_branche(a, mot(a)) == Some(ARM.declare.adresse)).count();
        assert_eq!(appels, 10);
    }

    #[test]
    fn fonctions_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::spectateurs::tranche_x86_64(&b).expect("tranche x86_64");
        for f in toutes(&X86) {
            assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte, "{:#x}", f.adresse);
            assert!(f.prologue >= 14);
        }
        let prologues: [(&Fonction, &[u8]); 6] = [
            (&X86.villes, &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x50]),
            (&X86.diplo, &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x50, 0x41, 0x89, 0xf6, 0x89, 0xfb]),
            (&X86.diplo_paire, &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x50, 0x49, 0x89, 0xf6, 0x89, 0xfb]),
            (&X86.diplo_tous, &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x50]),
            (&X86.declare, &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x28]),
            (&X86.passe, &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0x68, 0x05, 0, 0]),
        ];
        for (f, p) in prologues {
            assert_eq!(&t[f.adresse..f.adresse + f.prologue], p, "{:#x}", f.adresse);
        }
        assert_eq!(&t[0x24cfcf..0x24cfd3], &[0x44, 0x8b, 0x7e, 0x50], "mov r15d, [rsi+0x50]");
        assert_eq!(patch::cible_rel32_x86(0x24d170, &t[0x24d170..0x24d175]), Some(X86.en_jeu));
        assert_eq!(&t[0x24d175..0x24d17c], &[0x4c, 0x8b, 0xb0, 0x78, 0x02, 0, 0], "mov r14, [rax+0x278]");
        assert_eq!(&t[0x90ac48..0x90ac4b], &[0x83, 0xfe, 0xff], "cmp esi, -1");
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        super::super::cibles::verifier(
            "GameCore_XP2.dll",
            &[("villes", ARM.villes.adresse, X86.villes.adresse), ("en jeu", ARM.en_jeu, X86.en_jeu)],
        );
    }
}
