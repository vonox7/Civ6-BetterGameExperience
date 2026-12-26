//! « Ce joueur peut-il construire cette amélioration ? » sous macOS : le pendant de
//! `improvements.rs` (voir son en-tête : le parcours par `strcmp` de la liste des règles, fait une
//! fois par amélioration, et la civilisation et le dirigeant mémorisés par joueur). Même mémoire
//! (`improvements_memo.rs`), même réglage `ameliorations=off|count|verify|fast|quiet` (quiet par
//! défaut), mêmes lignes de journal.
//!
//! Retrouvé dans GameCore_XP2 (Civ6 Aspyr 1.4.6), adresses relatives à l'image : `0x73ed48` en arm64,
//! `0x74c030` en x86_64, même déroulé que `180260720`. Différences avec Windows :
//! - joueur : technologies en `+0x6f8`, dogmes en `+0x720`, identifiant en `+0xe0` (Windows `+0x6f0`,
//!   `+0x718`, `+0xd8`) ; configuration des joueurs en `[configuration] + 0xd40` (Windows `+0xd80`) ;
//! - la recherche d'une ligne de civilisation ou de dirigeant par son type (`1802209a0` sous Windows)
//!   est en ligne : index direct dans le premier vecteur de la table si le type y tient, sinon
//!   intervalle des lignes de clé égale (clé en `ligne + 0x18`) dans le vecteur trié en
//!   `table + 0x18`, et la première ; aucune : réponse non. Refaite ici à l'identique (`ligne`) ;
//! - les tests des prérequis : arm64 regarde `w0` entier (`cbnz w0`, puis `eor w0, w0, #1`),
//!   x86_64 seulement `al` ; refait tel quel.
//!
//! La mémoire est abandonnée à chaque nouvelle partie par le détour de `DllCreateGameContext`
//! (drop_slot_mac.rs) ; sans lui, elle se revérifie seule (adresse et taille de la liste, nom de
//! l'amélioration, configuration du joueur), comme sous Windows entre deux parties.
//!
//! Le prologue recopié dans le trampoline (arm64 : quatre `stp`, 16 octets ; x86_64 : `push` et
//! `sub rsp, 0x18`, 17 octets) n'a aucune adresse relative. Empreinte de la fonction entière.

// Les relevés de l'autre architecture ne servent qu'aux tests qui lisent le jeu installé.
#![allow(dead_code)]

use super::journal::log;
use super::patch;
use std::sync::atomic::{AtomicI64, AtomicU64, AtomicU8, AtomicUsize, Ordering};

#[path = "improvements_memo.rs"]
mod memo;
pub use memo::reset;
use memo::*;

struct Fonction {
    adresse: usize,
    taille: usize,
    empreinte: u64,
    prologue: usize,
}

/// Fonctions et données de l'originale, adresses relatives à l'image.
struct Jeu {
    can_build: Fonction,
    /// (id joueur) -> joueur
    player: usize,
    /// (technologies du joueur, index) -> bool
    has_tech: usize,
    /// (dogmes du joueur, index) -> bool
    has_civic: usize,
    /// () -> &[début, fin) des entrées (nom, trait)
    list: usize,
    /// (configuration + 0xd40, id) -> configuration du joueur
    player_config: usize,
    /// (configuration du joueur) -> type de civilisation, de dirigeant
    civ_type: usize,
    leader_type: usize,
    /// () -> table des civilisations, des dirigeants
    civs: usize,
    leaders: usize,
    /// Pointeur global vers la configuration, relu à chaque entrée trouvée.
    config: usize,
}

const ARM: Jeu = Jeu {
    can_build: Fonction { adresse: 0x73ed48, taille: 0x350, empreinte: 0x2a9b_b5f3_3c30_83f9, prologue: 16 },
    player: 0x3bbebc,
    has_tech: 0x8dea3c,
    has_civic: 0xa387e0,
    list: 0x1e3848,
    player_config: 0x383328,
    civ_type: 0x3892d8,
    leader_type: 0x38a0cc,
    civs: 0x1e3518,
    leaders: 0x1e3cc8,
    config: 0x1390210,
};

const X86: Jeu = Jeu {
    can_build: Fonction { adresse: 0x74c030, taille: 0x3b0, empreinte: 0x0598_4ce0_eb51_fc0e, prologue: 17 },
    player: 0x3ae800,
    has_tech: 0x8c5af0,
    has_civic: 0xa36cc0,
    list: 0x1b9590,
    player_config: 0x3743b0,
    civ_type: 0x37a820,
    leader_type: 0x37b370,
    civs: 0x1b9150,
    leaders: 0x1b9ad0,
    config: 0x13dc0a8,
};

const EST_X86: bool = cfg!(target_arch = "x86_64");
const JEU: Jeu = if EST_X86 { X86 } else { ARM };

/// Joueur : technologies, dogmes, identifiant.
const P_TECHS: usize = 0x6f8;
const P_CIVICS: usize = 0x720;
const P_ID: usize = 0xe0;
/// Configuration : configurations des joueurs.
const C_PLAYERS: usize = 0xd40;
/// Ligne : clé de tri.
const L_KEY: usize = 0x18;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    Count = 1,
    Verify = 2,
    Fast = 3,
    Quiet = 4,
}

static MODE: AtomicU8 = AtomicU8::new(Mode::Quiet as u8);
static BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMP: AtomicUsize = AtomicUsize::new(0);

fn mode() -> Mode {
    match MODE.load(Ordering::Relaxed) {
        1 => Mode::Count,
        2 => Mode::Verify,
        3 => Mode::Fast,
        4 => Mode::Quiet,
        _ => Mode::Off,
    }
}

/// Le réglage `ameliorations` de `rollover_proxy.cfg` (dernière occurrence ; quiet par défaut).
pub fn mode_du_reglage(cfg: &str) -> Mode {
    match cfg.lines().filter_map(|l| l.trim().strip_prefix("ameliorations=")).last().map(str::trim) {
        Some("count") => Mode::Count,
        Some("verify") => Mode::Verify,
        Some("fast") => Mode::Fast,
        Some("off") => Mode::Off,
        _ => Mode::Quiet,
    }
}

unsafe fn rd<T: Copy>(addr: usize) -> T {
    std::ptr::read_unaligned(addr as *const T)
}

fn gc(addr: usize) -> usize {
    BASE.load(Ordering::Relaxed) + addr
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

macro_rules! call {
    ($addr:expr, fn($($t:ty),*) -> $r:ty, $($a:expr),*) => {{
        let f: unsafe extern "C" fn($($t),*) -> $r = std::mem::transmute(gc($addr));
        f($($a),*)
    }};
}

/// Un booléen rendu par le jeu, tel que l'originale le lit : `w0` entier en arm64, `al` en x86_64.
fn booleen(r: u32) -> u32 {
    if EST_X86 { r & 0xff } else { r }
}

/// La recherche en ligne de l'originale : la ligne de type `ty` dans `table`, ou 0.
/// - `ty` < taille du vecteur `[table, table + 8)` : son élément (peut être nul) ;
/// - sinon : premier élément de l'intervalle des lignes de clé `ty` dans le vecteur trié
///   `[table + 0x18, table + 0x20)` (borne basse, puis borne haute depuis elle) ; vide : 0.
unsafe fn ligne(table: usize, ty: u32) -> usize {
    let (debut, fin): (usize, usize) = (rd(table), rd(table + 8));
    let n = ((fin as isize - debut as isize) >> 3) as usize;
    if (ty as usize) < n {
        return rd(debut + 8 * ty as usize);
    }
    let cle = |p: usize| rd::<u32>(rd::<usize>(p) + L_KEY);
    let (mut bas, haut): (usize, usize) = (rd(table + 0x18), rd(table + 0x20));
    // Borne basse : premier élément de clé >= ty.
    let mut compte = (haut as isize - bas as isize) >> 3;
    while compte > 0 {
        let moitie = (compte as usize) >> 1;
        let p = bas + 8 * moitie;
        if cle(p) < ty {
            bas = p + 8;
            compte -= moitie as isize + 1;
        } else {
            compte = moitie as isize;
        }
    }
    // Borne haute depuis la borne basse : premier élément de clé > ty.
    let mut sup = bas;
    let mut compte = ((haut - bas) >> 3) as isize;
    while compte > 0 {
        let moitie = (compte as usize) >> 1;
        let p = sup + 8 * moitie;
        if cle(p) <= ty {
            sup = p + 8;
            compte -= moitie as isize + 1;
        } else {
            compte = moitie as isize;
        }
    }
    if bas == sup { 0 } else { rd(bas) }
}

/// Lignes de civilisation et de dirigeant du joueur, mémorisées par joueur et revérifiées par la
/// configuration du joueur (comme sous Windows).
unsafe fn civ_and_leader(m: &'static Memo, player: usize) -> (usize, usize) {
    let id = rd::<u32>(player + P_ID);
    let config = rd::<usize>(gc(JEU.config));
    let pc = call!(JEU.player_config, fn(usize, u32) -> usize, config + C_PLAYERS, id);
    let cached = m.players.get(id as usize);
    if let Some(p) = cached.map(|c| c.load(Ordering::Acquire)).filter(|p| !p.is_null()) {
        if (*p).pc == pc {
            return ((*p).civ, (*p).leader);
        }
    }
    let civ = ligne(call!(JEU.civs, fn() -> usize,), call!(JEU.civ_type, fn(usize) -> u32, pc));
    let leader = ligne(call!(JEU.leaders, fn() -> usize,), call!(JEU.leader_type, fn(usize) -> u32, pc));
    if let Some(c) = cached {
        let rows: &'static PlayerRows = Box::leak(Box::new(PlayerRows { pc, civ, leader }));
        c.store(rows as *const PlayerRows as *mut PlayerRows, Ordering::Release);
    }
    (civ, leader)
}

/// Même réponse que l'originale.
unsafe fn fast(player_id: u32, imp: usize) -> u32 {
    let player = call!(JEU.player, fn(u32) -> usize, player_id);
    if rd::<i32>(imp + 0x1c) == 0 {
        return 0;
    }
    let tech = |t: usize| booleen(call!(JEU.has_tech, fn(usize, u32) -> u32, rd::<usize>(player + P_TECHS), rd::<u32>(t + 0x14)));
    let civic = |c: usize| booleen(call!(JEU.has_civic, fn(usize, u32) -> u32, rd::<usize>(player + P_CIVICS), rd::<u32>(c + 0x14)));
    // Technologie requise (non nulle : acquise), puis technologie qui rend obsolète (1 : acquise).
    let t = rd::<usize>(imp + 0xf0);
    if t != 0 && tech(t) == 0 {
        return 0;
    }
    let t = rd::<usize>(imp + 0xe0);
    if t != 0 && tech(t) ^ 1 == 0 {
        return 0;
    }
    let c = rd::<usize>(imp + 0xf8);
    if c != 0 && civic(c) == 0 {
        return 0;
    }
    let c = rd::<usize>(imp + 0xe8);
    if c != 0 && civic(c) ^ 1 == 0 {
        return 0;
    }
    let list_ptr = call!(JEU.list, fn() -> usize,);
    let m = memo((rd::<usize>(list_ptr), rd::<usize>(list_ptr + 8)));
    let traits = traits_of(m, imp);
    if traits.is_empty() {
        return 1;
    }
    let (civ, leader) = civ_and_leader(m, player);
    if civ == 0 || leader == 0 {
        return 0;
    }
    for &tr in traits.iter() {
        if contains(rd(civ + 0x108), rd(civ + 0x110), tr) || contains(rd(leader + 0xb8), rd(leader + 0xc0), tr) {
            return 0;
        }
    }
    1
}

unsafe fn original(a1: usize, player: u32, imp: usize) -> u32 {
    let f: unsafe extern "C" fn(usize, u32, usize) -> u32 = std::mem::transmute(TRAMP.load(Ordering::Relaxed));
    // L'originale ne pose que le bit bas (`and w0, w23, #1` ; `and r15b, 1`) : en x86_64, le haut
    // de `eax` est celui de `r15`.
    f(a1, player, imp) & 0xff
}

// Statistiques par rafale d'appels, comme sous Windows.
static CALLS: AtomicU64 = AtomicU64::new(0);
static NANOS: AtomicU64 = AtomicU64::new(0);
static MISMATCHES: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicI64 = AtomicI64::new(0);

fn maintenant() -> i64 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_nanos() as i64 + 1
}

fn flush() {
    let calls = CALLS.swap(0, Ordering::Relaxed);
    let nanos = NANOS.swap(0, Ordering::Relaxed);
    let mismatches = MISMATCHES.swap(0, Ordering::Relaxed);
    if calls > 0 {
        let m = MEMO.load(Ordering::Acquire);
        let cached = if m.is_null() { 0 } else { unsafe { (*m).entries.load(Ordering::Relaxed) } };
        log(&format!("ameliorations mode={:?} appels={calls} ms={:.1} ecarts={mismatches} table={cached}", mode(), nanos as f64 / 1e6));
    }
}

unsafe extern "C" fn hook(a1: usize, player: u32, imp: usize) -> u32 {
    if imp == 0 {
        return 0;
    }
    let m = mode();
    if m == Mode::Quiet {
        return fast(player, imp);
    }
    let t0 = maintenant();
    let last = LAST.swap(t0, Ordering::Relaxed);
    if last != 0 && t0 - last > 1_000_000_000 {
        flush();
    }
    let r = match m {
        Mode::Fast => fast(player, imp),
        Mode::Verify => {
            let o = original(a1, player, imp);
            if fast(player, imp) != o {
                MISMATCHES.fetch_add(1, Ordering::Relaxed);
            }
            o
        }
        _ => original(a1, player, imp),
    };
    CALLS.fetch_add(1, Ordering::Relaxed);
    NANOS.fetch_add((maintenant() - t0) as u64, Ordering::Relaxed);
    r
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    let m = mode_du_reglage(cfg);
    MODE.store(m as u8, Ordering::Relaxed);
    if m == Mode::Off {
        return Ok("ameliorations=off, rien n'est posé".into());
    }
    let f = &JEU.can_build;
    if fnv(std::slice::from_raw_parts((base + f.adresse) as *const u8, f.taille)) != f.empreinte {
        return Err(format!("version inattendue ({:#x}), aucun détour", f.adresse));
    }
    BASE.store(base, Ordering::Relaxed);
    let methode = patch::hook_with_trampoline_publie(base + f.adresse, f.prologue, hook as *const () as usize, &TRAMP)?;
    Ok(format!("détour posé en {:#x}, mode {m:?} ({methode})", f.adresse))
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

    /// Une table du jeu en mémoire : vecteur direct, puis vecteur trié par clé, des lignes `[u8; 0x20]`.
    struct Table {
        _lignes: Vec<Box<[u8; 0x20]>>,
        direct: Vec<usize>,
        trie: Vec<usize>,
        tete: [usize; 5],
    }

    fn table(direct: &[Option<u32>], trie: &[u32]) -> Table {
        let mut lignes = Vec::new();
        let mut ligne_de = |cle: u32| {
            let mut l = Box::new([0u8; 0x20]);
            l[L_KEY..L_KEY + 4].copy_from_slice(&cle.to_le_bytes());
            let p = &*l as *const [u8; 0x20] as usize;
            lignes.push(l);
            p
        };
        let direct: Vec<usize> = direct.iter().map(|c| c.map_or(0, &mut ligne_de)).collect();
        let trie: Vec<usize> = trie.iter().map(|&c| ligne_de(c)).collect();
        let mut t = Table { _lignes: lignes, direct, trie, tete: [0; 5] };
        let (d, s) = (t.direct.as_ptr_range(), t.trie.as_ptr_range());
        t.tete = [d.start as usize, d.end as usize, 0, s.start as usize, s.end as usize];
        t
    }

    /// La recherche telle que l'originale la fait, écrite naïvement.
    unsafe fn ligne_naive(t: &Table, ty: u32) -> usize {
        if (ty as usize) < t.direct.len() {
            return t.direct[ty as usize];
        }
        let cle = |p: usize| rd::<u32>(p + L_KEY);
        t.trie.iter().copied().find(|&p| cle(p) == ty).unwrap_or(0)
    }

    #[test]
    fn recherche_des_lignes() {
        let mut graine = 0x2545_f491_4f6c_dd1du64;
        let mut hasard = move |n: u32| {
            graine ^= graine << 13;
            graine ^= graine >> 7;
            graine ^= graine << 17;
            (graine % n as u64) as u32
        };
        for _ in 0..2000 {
            let nd = hasard(6) as usize;
            let direct: Vec<Option<u32>> = (0..nd).map(|i| (hasard(4) != 0).then_some(i as u32)).collect();
            let mut trie: Vec<u32> = (0..hasard(12)).map(|_| hasard(20)).collect();
            trie.sort();
            let t = table(&direct, &trie);
            for ty in 0..24 {
                let (a, b) = unsafe { (ligne(t.tete.as_ptr() as usize, ty), ligne_naive(&t, ty)) };
                assert_eq!(a, b, "type {ty}, direct {direct:?}, trié {trie:?}");
            }
        }
    }

    #[test]
    fn reglage() {
        assert_eq!(mode_du_reglage(""), Mode::Quiet);
        assert_eq!(mode_du_reglage("ameliorations=verify\n"), Mode::Verify);
        assert_eq!(mode_du_reglage("ameliorations=off\nameliorations=fast\n"), Mode::Fast);
        assert_eq!(mode_du_reglage("ameliorations=count"), Mode::Count);
        assert_eq!(mode_du_reglage("ameliorations=off"), Mode::Off);
    }

    #[test]
    fn fonction_du_jeu_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        let f = &ARM.can_build;
        assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte);
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        // Prologue : quatre `stp` (pré-indexé puis décalage signé), sans adresse relative.
        for k in 0..f.prologue / 4 {
            let m = mot(f.adresse + 4 * k);
            assert!(m & 0xffc0_0000 == 0xa980_0000 || m & 0xffc0_0000 == 0xa900_0000, "stp en +{}", 4 * k);
        }
        assert!(f.prologue >= patch::jump(0).len());
        // Appels : joueur, technologies, dogmes, liste, configuration du joueur, types, tables.
        let appels = [
            (0x73ed70, ARM.player),
            (0x73ed90, ARM.has_tech),
            (0x73edb4, ARM.has_tech),
            (0x73edd0, ARM.has_civic),
            (0x73edf4, ARM.has_civic),
            (0x73ee00, ARM.list),
            (0x73ee84, ARM.player_config),
            (0x73ee88, ARM.civ_type),
            (0x73ee90, ARM.civs),
            (0x73ef88, ARM.player_config),
            (0x73ef8c, ARM.leader_type),
            (0x73ef94, ARM.leaders),
        ];
        for (a, cible) in appels {
            assert_eq!(patch::cible_branche(a, mot(a)), Some(cible), "bl en {a:#x}");
        }
        // Le pointeur de configuration : adrp x26 + add x26, x26, #0x210.
        let adrp = mot(0x73ee18);
        let page = ((((adrp >> 5) & 0x7_ffff) << 2 | (adrp >> 29) & 3) as usize) << 12;
        assert_eq!((0x73ee18 & !0xfff) + page + ((mot(0x73ee1c) >> 10) & 0xfff) as usize, ARM.config);
        let mots = [
            (0x73ed74, 0xb940_1e68, "ldr w8, [x19, #0x1c]"),
            (0x73ed80, 0xf940_7a68, "ldr x8, [x19, #0xf0]"),
            (0x73ed8c, 0xf943_7e80, "ldr x0, [x20, #0x6f8]"),
            (0x73edcc, 0xf943_9280, "ldr x0, [x20, #0x720]"),
            (0x73ee60, 0xf940_12a0, "ldr x0, [x21, #0x20] : nom de l'entrée"),
            (0x73ee64, 0xf940_1a61, "ldr x1, [x19, #0x30] : nom de l'amélioration"),
            (0x73ee70, 0xf940_16bb, "ldr x27, [x21, #0x28] : trait"),
            (0x73ee78, 0x9135_0115, "add x21, x8, #0xd40"),
            (0x73ee7c, 0xb940_e281, "ldr w1, [x20, #0xe0]"),
            (0x73eed0, 0xb940_19ce, "ldr w14, [x14, #0x18] : clé"),
            (0x73eee0, 0x9a8c_316b, "csel x11, x11, x12, lo : borne basse"),
            (0x73ef28, 0x9a8a_818a, "csel x10, x12, x10, hi : borne haute"),
            (0x73ef40, 0xa950_a109, "ldp x9, x8, [x8, #0x108] : traits de la civilisation"),
            (0x73f044, 0xa94b_a109, "ldp x9, x8, [x8, #0xb8] : traits du dirigeant"),
            (0x73ee28, 0x1200_02e0, "and w0, w23, #0x1"),
        ];
        for (a, m, quoi) in mots {
            assert_eq!(mot(a), m, "{quoi}");
        }
    }

    #[test]
    fn fonction_du_jeu_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::spectateurs::tranche_x86_64(&b).expect("tranche x86_64");
        let f = &X86.can_build;
        assert_eq!(fnv(&t[f.adresse..f.adresse + f.taille]), f.empreinte);
        assert_eq!(&t[f.adresse..f.adresse + f.prologue], &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x18]);
        let cible = |a: usize| patch::cible_rel32_x86(a, &t[a..a + 5]);
        let appels = [
            (0x74c04f, X86.player),
            (0x74c077, X86.has_tech),
            (0x74c09e, X86.has_tech),
            (0x74c0bf, X86.has_civic),
            (0x74c0e6, X86.has_civic),
            (0x74c10a, X86.list),
            (0x74c175, X86.player_config),
            (0x74c17d, X86.civ_type),
            (0x74c185, X86.civs),
            (0x74c29c, X86.player_config),
            (0x74c2a4, X86.leader_type),
            (0x74c2ac, X86.leaders),
        ];
        for (a, c) in appels {
            assert_eq!(t[a], 0xe8, "call en {a:#x}");
            assert_eq!(cible(a), Some(c), "call en {a:#x}");
        }
        // lea rax, [rip + d] : le pointeur de configuration.
        let d = i32::from_le_bytes(t[0x74c15b..0x74c15f].try_into().unwrap());
        assert_eq!((0x74c15f + d as isize) as usize, X86.config);
        let octets: [(usize, &[u8], &str); 8] = [
            (0x74c054, &[0x83, 0x7b, 0x1c, 0x00], "cmp dword [rbx+0x1c], 0"),
            (0x74c162, &[0xb8, 0x40, 0x0d, 0, 0], "mov eax, 0xd40"),
            (0x74c16a, &[0x41, 0x8b, 0xb5, 0xe0, 0, 0, 0], "mov esi, [r13+0xe0]"),
            (0x74c141, &[0x49, 0x8b, 0x7c, 0x24, 0x20, 0x48, 0x8b, 0x73, 0x30], "noms de l'entrée et de l'amélioration"),
            (0x74c1df, &[0x41, 0x39, 0x48, 0x18], "cmp [r8+0x18], ecx : clé"),
            (0x74c21f, &[0x41, 0x39, 0x48, 0x18], "cmp [r8+0x18], ecx : clé"),
            (0x74c24a, &[0x48, 0x8b, 0x88, 0x08, 0x01, 0, 0, 0x48, 0x8b, 0x80, 0x10, 0x01, 0, 0], "traits de la civilisation"),
            (0x74c386, &[0x48, 0x8b, 0x88, 0xb8, 0, 0, 0, 0x48, 0x8b, 0x80, 0xc0, 0, 0, 0], "traits du dirigeant"),
        ];
        for (a, o, quoi) in octets {
            assert_eq!(&t[a..a + o.len()], o, "{quoi}");
        }
        // Technologies et dogmes du joueur.
        assert_eq!(&t[0x74c070..0x74c077], &[0x49, 0x8b, 0xbd, 0xf8, 0x06, 0, 0]);
        assert_eq!(&t[0x74c0b8..0x74c0bf], &[0x49, 0x8b, 0xbd, 0x20, 0x07, 0, 0]);
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        let champs = |j: &Jeu| [j.player, j.has_tech, j.has_civic, j.list, j.player_config, j.civ_type, j.leader_type, j.civs, j.leaders];
        let noms = ["joueur", "technologie", "dogme", "liste", "configuration du joueur", "type de civilisation", "type de dirigeant", "civilisations", "dirigeants"];
        let (a, x) = (champs(&ARM), champs(&X86));
        let paires: Vec<_> = (0..noms.len()).map(|i| (noms[i], a[i], x[i])).collect();
        super::super::cibles::verifier("GameCore_XP2.dll", &paires);
    }
}
