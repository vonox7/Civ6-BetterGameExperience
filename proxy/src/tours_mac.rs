//! Compteur de tours de production affiché sous macOS : le pendant de `tours.rs` (voir son en-tête :
//! les prédicteurs de `City_BuildQueue` oublient le facteur `1 + 0,01 × GetFlatBonus` que la
//! progression applique ; on ne corrige que ce que lit le cache de l'interface, jamais l'IA).
//! Réglage `tours_production=on|off` (on par défaut).
//!
//! Sous Windows, les quatre appels du cache visent des réécritures de la tête de file et de la
//! recherche par hachage. Sous macOS, la recherche par hachage met en ligne ses quatre recherches de
//! règles : plutôt que la réécrire, on garde les deux fonctions d'origine et on relaie :
//! - les quatre appels du cache (construction, `GetTurnsLeft()`, `GetTurnsLeft(hash[, formation])`
//!   deux fois) : un drapeau « interface » est levé, pour ce fil, le temps de l'appel ;
//! - les huit appels des prédicteurs dans ces deux fonctions : drapeau levé, le bonus (ou le
//!   multiplicateur) que l'appelant a mis à 0 reçoit la valeur que `tours.rs` calcule ; sinon,
//!   l'appel passe tel quel. L'IA, qui appelle les mêmes fonctions hors du cache, n'est pas touchée.
//!
//! Retrouvé dans GameCore_XP2 (Civ6 Aspyr 1.4.6), adresses relatives à l'image :
//!
//! | | arm64 | x86_64 | Windows |
//! |---|---|---|---|
//! | tête de file | `0x2b07d4` | `0x2967f0` | `1800fe9b0` |
//! | par hachage | `0x2bc0a0` | `0x2a2ec0` | `1800fe300` |
//! | prédicteurs (unité, bâtiment, district, projet) | `0x2b0894`, `0x2b0978`, `0x2b0bb0`, `0x2b0d28` | `0x2968b0`, `0x2969a0`, `0x296c30`, `0x296da0` | `1800fe8b0`… |
//! | cache : construction, `GetTurnsLeft()` | `0x72284`, `0x73864` | `0x76c08`, `0x7835f` | `18006b8dc`, `18006c8d3` |
//! | cache : par hachage | `0x73910`, `0x73a74` | `0x783eb`, `0x78502` | `18006c6ad`, `18006c7b5` |
//!
//! Lus dans la progression réelle du Mac (`0x2ab988`, `0x2abf74`… ; x86_64 `0x2911f0`…) : joueurs
//! `0x9ebaa8` / `0x9e4ef0` (+0x20 : tableau), joueur par identifiant `0x3bbebc` / `0x3ae800`, bonus
//! du joueur `0x8af530` / `0x892ab0`, `GetFlatBonus` `0x8afc84` / `0x893270`, bâtiments `0x1e33c8` /
//! `0x1b8f90` ; propriétaire en `ville + 0xe0` (Windows `+0xd8`), bonus par unité du joueur en
//! `joueur + 0x6d0`, compte en `+0x228`, tableau en `+0x218` (Windows `+0x6c8`, `+0x220`, `+0x210`) ;
//! modificateurs de la file en `+0x2c0` (unités) et `+0x2a8` (bâtiments), drapeau merveille en
//! `ligne + 0x158` (bit 0x40), comme sous Windows. Le facteur est converti comme le jeu : en arm64,
//! `fmadd` (multiplication et addition arrondies une fois), en x86_64 `mulss` puis `addss` ; puis
//! partie entière (`floorf`) et fraction tronquée à 8 bits.

// Les relevés de l'autre architecture ne servent qu'aux tests qui lisent le jeu installé.
#![allow(dead_code)]

use super::patch;
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy)]
enum Pred {
    Unite,
    Batiment,
    District,
    Projet,
}

struct Jeu {
    tete: (usize, usize, u64),
    par_hachage: (usize, usize, u64),
    /// Prédicteurs, dans l'ordre de `Pred`.
    predicteurs: [usize; 4],
    /// Appels des prédicteurs : dans la tête de file, puis dans la recherche par hachage.
    appels_pred: [[usize; 2]; 4],
    /// Appels du cache : vers la tête de file (2), vers la recherche par hachage (2).
    cache_tete: [usize; 2],
    cache_hachage: [usize; 2],
    joueurs: usize,
    joueur: usize,
    bonus: usize,
    bonus_plat: usize,
    batiments: usize,
}

const ARM: Jeu = Jeu {
    tete: (0x2b07d4, 0xc0, 0x110b_e246_252f_d3ab),
    par_hachage: (0x2bc0a0, 0x3ac, 0xbe77_9c13_d904_ddee),
    predicteurs: [0x2b0894, 0x2b0978, 0x2b0bb0, 0x2b0d28],
    appels_pred: [[0x2b0830, 0x2bc264], [0x2b0850, 0x2bc188], [0x2b0870, 0x2bc344], [0x2b0884, 0x2bc418]],
    cache_tete: [0x72284, 0x73864],
    cache_hachage: [0x73910, 0x73a74],
    joueurs: 0x9ebaa8,
    joueur: 0x3bbebc,
    bonus: 0x8af530,
    bonus_plat: 0x8afc84,
    batiments: 0x1e33c8,
};

const X86: Jeu = Jeu {
    tete: (0x2967f0, 0xc0, 0x6cf7_2306_429f_7cd8),
    par_hachage: (0x2a2ec0, 0x3e0, 0xb909_2610_95a1_2476),
    predicteurs: [0x2968b0, 0x2969a0, 0x296c30, 0x296da0],
    appels_pred: [[0x29683f, 0x2a3097], [0x296859, 0x2a2fac], [0x29687b, 0x2a3183], [0x296890, 0x2a3270]],
    cache_tete: [0x76c08, 0x7835f],
    cache_hachage: [0x783eb, 0x78502],
    joueurs: 0x9e4ef0,
    joueur: 0x3ae800,
    bonus: 0x892ab0,
    bonus_plat: 0x893270,
    batiments: 0x1b8f90,
};

const EST_X86: bool = cfg!(target_arch = "x86_64");
const JEU: Jeu = if EST_X86 { X86 } else { ARM };

// Hachages des bonus plats lus par la progression (les mêmes que sous Windows).
const OVERALL: u32 = 0xc1a0_05d2;
const UNIT: u32 = 0x3d5f_f1a2;
const WONDER: u32 = 0x5953_bf98;
const DISTRICT: u32 = 0x0112_d393;

static BASE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Appel en cours depuis le cache de l'interface, sur ce fil.
    static INTERFACE: Cell<bool> = const { Cell::new(false) };
}

/// Le réglage `tours_production` (dernière occurrence ; on par défaut).
pub fn demande(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("tours_production=")).last().map(str::trim) != Some("off")
}

fn gc(addr: usize) -> usize {
    BASE.load(Ordering::Relaxed) + addr
}

unsafe fn rd<T: Copy>(addr: usize) -> T {
    std::ptr::read_unaligned(addr as *const T)
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Flottant → virgule fixe 24.8, comme le jeu : partie entière (`floorf`), fraction tronquée à 8 bits.
fn fixed(x: f32) -> i32 {
    let whole = x.floor();
    (((x - whole) * 256.0) as i32 & 0xff) | (whole as i32) << 8
}

/// 1 + 0,01 × bonus, arrondi comme la progression de cette architecture.
fn factor_arch(bonus: i32, fusionne: bool) -> i32 {
    let b = bonus as f32;
    fixed(if fusionne { b.mul_add(0.01, 1.0) } else { b * 0.01 + 1.0 })
}

fn factor(bonus: i32) -> i32 {
    factor_arch(bonus, !EST_X86)
}

fn scale(m: i32, f: i32) -> i32 {
    ((m as i64 * f as i64) >> 8) as i32
}

unsafe fn call0(f: usize) -> usize {
    let f: unsafe extern "C" fn() -> usize = std::mem::transmute(gc(f));
    f()
}

unsafe fn call1(f: usize, a: usize) -> usize {
    let f: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(gc(f));
    f(a)
}

struct Owner {
    id: i32,
    bonuses: usize,
}

impl Owner {
    unsafe fn of(queue: usize) -> Option<Owner> {
        let city = rd::<usize>(queue + 0x1e8);
        if city == 0 {
            return None;
        }
        let id = rd::<i32>(city + 0xe0);
        let players = call0(JEU.joueurs);
        if id < 0 || players == 0 {
            return None;
        }
        let player = rd::<usize>(rd::<usize>(players + 0x20) + id as usize * 8);
        if player == 0 {
            return None;
        }
        Some(Owner { id, bonuses: call1(JEU.bonus, player) })
    }

    unsafe fn flat(&self, hash: u32) -> i32 {
        let f: unsafe extern "C" fn(usize, u32) -> i32 = std::mem::transmute(gc(JEU.bonus_plat));
        f(self.bonuses, hash)
    }
}

unsafe fn row(table: usize, index: i32) -> usize {
    let (begin, end) = (rd::<usize>(table), rd::<usize>(table + 8));
    if index < 0 || (index as usize) >= (end - begin) / 8 {
        return 0;
    }
    rd::<usize>(begin + index as usize * 8)
}

/// La valeur que `tours.rs` passe au prédicteur, ou `None` (la valeur de l'appelant reste).
unsafe fn valeur(p: Pred, queue: usize, index: i32) -> Option<i32> {
    match p {
        Pred::Unite => {
            if index < 0 {
                return None;
            }
            let o = Owner::of(queue)?;
            let f = factor(o.flat(UNIT) + o.flat(OVERALL));
            if f == 256 {
                return None;
            }
            let per_unit = rd::<usize>(call1(JEU.joueur, o.id as usize) + 0x6d0);
            let player_bonus = if (index as u32) < rd::<u32>(per_unit + 0x228) {
                rd::<i32>(rd::<usize>(per_unit + 0x218) + index as usize * 4)
            } else {
                0
            };
            let m = rd::<i32>(rd::<usize>(queue + 0x2c0) + index as usize * 4) + player_bonus;
            Some(scale(m, f) - m)
        }
        Pred::Batiment => {
            let def = row(call0(JEU.batiments), index);
            if def == 0 {
                return None;
            }
            let o = Owner::of(queue)?;
            let mut f = factor(o.flat(OVERALL));
            if rd::<u16>(def + 0x158) & 0x40 != 0 {
                f += fixed(o.flat(WONDER) as f32 * 0.01);
            }
            if f == 256 {
                return None;
            }
            let m = rd::<i32>(rd::<usize>(queue + 0x2a8) + index as usize * 4);
            Some(scale(m, f) - m)
        }
        Pred::District => {
            let o = Owner::of(queue)?;
            let f = factor(o.flat(DISTRICT) + o.flat(OVERALL));
            (f != 256).then_some(f)
        }
        Pred::Projet => {
            let o = Owner::of(queue)?;
            Some(factor(o.flat(OVERALL)) - 256)
        }
    }
}

type Predicteur = unsafe extern "C" fn(usize, usize, usize, usize, usize, usize) -> i32;

/// Un appel de prédicteur : la valeur posée dans l'argument `pointeur` si le cache le demande.
unsafe fn predire(p: Pred, a: [usize; 6]) -> i32 {
    let pointeur = match p {
        Pred::Unite => a[3],
        Pred::Batiment | Pred::Projet => a[2],
        Pred::District => a[4],
    };
    if INTERFACE.with(|c| c.get()) && pointeur != 0 {
        if let Some(v) = valeur(p, a[0], a[1] as i32) {
            *(pointeur as *mut i32) = v;
        }
    }
    let f: Predicteur = std::mem::transmute(gc(JEU.predicteurs[p as usize]));
    f(a[0], a[1], a[2], a[3], a[4], a[5])
}

unsafe extern "C" fn unite(a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> i32 {
    predire(Pred::Unite, [a0, a1, a2, a3, a4, a5])
}
unsafe extern "C" fn batiment(a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> i32 {
    predire(Pred::Batiment, [a0, a1, a2, a3, a4, a5])
}
unsafe extern "C" fn district(a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> i32 {
    predire(Pred::District, [a0, a1, a2, a3, a4, a5])
}
unsafe extern "C" fn projet(a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> i32 {
    predire(Pred::Projet, [a0, a1, a2, a3, a4, a5])
}

/// Le drapeau levé le temps d'un appel du cache (remis à sa valeur d'avant : appel imbriqué).
unsafe fn depuis_le_cache<R>(f: impl FnOnce() -> R) -> R {
    let avant = INTERFACE.with(|c| c.replace(true));
    let r = f();
    INTERFACE.with(|c| c.set(avant));
    r
}

unsafe extern "C" fn cache_tete(queue: usize) -> i32 {
    depuis_le_cache(|| {
        let f: unsafe extern "C" fn(usize) -> i32 = std::mem::transmute(gc(JEU.tete.0));
        f(queue)
    })
}

unsafe extern "C" fn cache_hachage(queue: usize, hash: usize, formation: usize) -> i32 {
    depuis_le_cache(|| {
        let f: unsafe extern "C" fn(usize, usize, usize) -> i32 = std::mem::transmute(gc(JEU.par_hachage.0));
        f(queue, hash, formation)
    })
}

/// Cible de l'appel en `at` (`bl` ou `call rel32`).
unsafe fn cible(at: usize) -> Option<usize> {
    if EST_X86 {
        patch::cible_rel32_x86(at, std::slice::from_raw_parts(at as *const u8, 5))
    } else {
        let m = rd::<u32>(at);
        (m >> 26 == 0x25).then(|| patch::cible_branche(at, m)).flatten()
    }
}

/// Remplace l'appel en `at` par un appel à un relais qui saute à `vers`.
unsafe fn rediriger(at: usize, vers: usize) -> Result<&'static str, String> {
    if EST_X86 {
        let page = patch::executable_near(&patch::jump(vers), at, 1 << 30)?;
        let call = patch::rel32_x86(0xe8, at, page).ok_or("relais hors de portée")?;
        patch::write_code(at, &call)
    } else {
        let page = patch::executable_near(&patch::relais(&[], vers), at, 120 << 20)?;
        let mut bl = patch::branche(at, page).ok_or("relais hors de portée")?;
        bl[3] |= 0x80; // b → bl
        patch::write_code(at, &bl)
    }
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    if !demande(cfg) {
        return Ok("tours_production=off, rien n'est posé".into());
    }
    for (a, n, e) in [JEU.tete, JEU.par_hachage] {
        if fnv(std::slice::from_raw_parts((base + a) as *const u8, n)) != e {
            return Err(format!("version inattendue ({a:#x}), aucun appel redirigé"));
        }
    }
    // Chaque site doit être un appel vers la fonction attendue.
    let mut sites: Vec<(usize, usize, usize)> = Vec::new();
    let relais_pred = [unite as *const () as usize, batiment as *const () as usize, district as *const () as usize, projet as *const () as usize];
    for (p, appels) in JEU.appels_pred.iter().enumerate() {
        for &s in appels {
            sites.push((s, JEU.predicteurs[p], relais_pred[p]));
        }
    }
    for s in JEU.cache_tete {
        sites.push((s, JEU.tete.0, cache_tete as *const () as usize));
    }
    for s in JEU.cache_hachage {
        sites.push((s, JEU.par_hachage.0, cache_hachage as *const () as usize));
    }
    for &(s, attendu, _) in &sites {
        if cible(base + s) != Some(base + attendu) {
            return Err(format!("appel inattendu en {s:#x}, aucun appel redirigé"));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    // Les prédicteurs d'abord : sans le drapeau, ils laissent passer.
    let mut methode = "";
    for &(s, _, vers) in &sites {
        methode = rediriger(base + s, vers)?;
    }
    Ok(format!("compteur de tours de production corrigé (4 appels du cache, 8 appels des prédicteurs, {methode})"))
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
    fn facteurs() {
        for fusionne in [false, true] {
            assert_eq!(factor_arch(0, fusionne), 256);
            assert_eq!(factor_arch(50, fusionne), 384);
        }
        // République marchande : 1,15 ; Windows et x86_64 (mulss, addss) donnent 1,1499999.
        assert_eq!(factor_arch(15, false), 294);
        assert_eq!(fixed(10.0 * 0.01), 25);
        assert_eq!(scale(1000, 384) - 1000, 500);
        assert_eq!(demande(""), true);
        assert_eq!(demande("tours_production=off"), false);
    }

    #[test]
    fn appels_arm64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        let mot = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        for (a, n, e) in [ARM.tete, ARM.par_hachage] {
            assert_eq!(fnv(&t[a..a + n]), e, "{a:#x}");
        }
        let bl = |a: usize| (mot(a) >> 26 == 0x25).then(|| patch::cible_branche(a, mot(a))).flatten();
        for (p, appels) in ARM.appels_pred.iter().enumerate() {
            for &s in appels {
                assert_eq!(bl(s), Some(ARM.predicteurs[p]), "{s:#x}");
            }
        }
        for s in ARM.cache_tete {
            assert_eq!(bl(s), Some(ARM.tete.0));
        }
        for s in ARM.cache_hachage {
            assert_eq!(bl(s), Some(ARM.par_hachage.0));
        }
        let mots = [
            // Progression des unités : bonus plats, facteur par fmadd, bonus du joueur.
            (0x2aba74, 0x1f01_0800, "fmadd s0, s0, s1, s2"),
            (0x2aba78, 0x1e25_4001, "frintm s1, s0"),
            (0x2aba84, 0x1e18_e019, "fcvtzs w25, s0, #8"),
            (0x2aba90, 0xb940_e100, "ldr w0, [x8, #0xe0] : propriétaire"),
            (0x2aba98, 0xf943_6808, "ldr x8, [x0, #0x6d0]"),
            (0x2aba9c, 0xb942_2909, "ldr w9, [x8, #0x228]"),
            (0x2abaa8, 0xf941_0d08, "ldr x8, [x8, #0x218]"),
            (0x2abafc, 0xf941_6269, "ldr x9, [x19, #0x2c0]"),
            // Bâtiments : merveille, modificateur.
            (0x2ac02c, 0x7942_b2e8, "ldrh w8, [x23, #0x158]"),
            (0x2ac030, 0x3730_0248, "tbnz w8, #6"),
            (0x2ac140, 0xf941_5688, "ldr x8, [x20, #0x2a8]"),
        ];
        for (a, m, quoi) in mots {
            assert_eq!(mot(a), m, "{quoi}");
        }
        for (a, f) in [(0x2abf8c, ARM.joueurs), (0x2aba94, ARM.joueur), (0x2aba34, ARM.bonus), (0x2aba40, ARM.bonus_plat), (0x2abfa8, ARM.batiments)] {
            assert_eq!(bl(a), Some(f), "{a:#x}");
        }
    }

    #[test]
    fn appels_x86_64() {
        let Some(b) = gamecore() else { return };
        let t = super::super::spectateurs::tranche_x86_64(&b).expect("tranche x86_64");
        for (a, n, e) in [X86.tete, X86.par_hachage] {
            assert_eq!(fnv(&t[a..a + n]), e, "{a:#x}");
        }
        let call = |a: usize| patch::cible_rel32_x86(a, &t[a..a + 5]).filter(|_| t[a] == 0xe8);
        for (p, appels) in X86.appels_pred.iter().enumerate() {
            for &s in appels {
                assert_eq!(call(s), Some(X86.predicteurs[p]), "{s:#x}");
            }
        }
        for s in X86.cache_tete {
            assert_eq!(call(s), Some(X86.tete.0));
        }
        for s in X86.cache_hachage {
            assert_eq!(call(s), Some(X86.par_hachage.0));
        }
        // Progression des unités : mulss puis addss (pas de fma), floorf, bonus du joueur.
        assert_eq!(&t[0x2912c8..0x2912cc], &[0xf3, 0x0f, 0x59, 0x05]);
        assert_eq!(&t[0x2912d0..0x2912d4], &[0xf3, 0x0f, 0x58, 0x05]);
        assert_eq!(&t[0x29130c..0x291312], &[0x8b, 0xb8, 0xe0, 0, 0, 0], "propriétaire");
        assert_eq!(&t[0x291317..0x29131e], &[0x48, 0x8b, 0x80, 0xd0, 0x06, 0, 0]);
        assert_eq!(&t[0x291322..0x291329], &[0x44, 0x39, 0xb0, 0x28, 0x02, 0, 0]);
        assert_eq!(&t[0x29133a..0x291341], &[0x48, 0x8b, 0x83, 0xc0, 0x02, 0, 0]);
        assert_eq!(&t[0x29196f..0x291977], &[0x41, 0xf6, 0x85, 0x58, 0x01, 0, 0, 0x40], "merveille");
        for (a, f) in [(0x2918ae, X86.joueurs), (0x291312, X86.joueur), (0x291297, X86.bonus), (0x2912a4, X86.bonus_plat), (0x2918d6, X86.batiments)] {
            assert_eq!(call(a), Some(f), "{a:#x}");
        }
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        let champs = |j: &Jeu| {
            let p = j.predicteurs;
            [j.tete.0, j.par_hachage.0, p[0], p[1], p[2], p[3], j.joueurs, j.joueur, j.bonus, j.bonus_plat, j.batiments]
        };
        let noms = ["tête", "par hachage", "prédicteur 0", "prédicteur 1", "prédicteur 2", "prédicteur 3", "joueurs", "joueur", "bonus", "bonus plat", "bâtiments"];
        let (a, x) = (champs(&ARM), champs(&X86));
        let paires: Vec<_> = (0..noms.len()).map(|i| (noms[i], a[i], x[i])).collect();
        super::super::cibles::verifier("GameCore_XP2.dll", &paires);
    }
}
