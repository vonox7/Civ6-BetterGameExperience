//! Réparation convergente des archives désynchronisées, hôte seulement, sous macOS : le pendant de
//! reparation_synchro.rs (voir son en-tête : pourquoi le delta d'origine ne converge pas, ce que
//! fait `fulldelta`). Mêmes règles (reparation_synchro_regle.rs), mêmes lignes de journal ; la
//! release fait toujours `fulldelta`, les builds de diagnostic (feature `diag`) lisent les mêmes
//! clés `reparation_synchro*`.
//!
//! Pas de détour à lui : macos_sync_notes.rs redirige déjà l'entrée du gestionnaire de l'hôte et
//! son appel à l'ajout d'une archive par delta, et appelle `debut`, `fin` et `delta` d'ici. Le
//! delta part donc de son relais, et les notes comptent ce qui est vraiment envoyé.
//!
//! Relevé dans Civ6_Exe_Child (Civ6 Aspyr 1.4.6) :
//! - l'ajout par delta (`0x100bdcf0c` arm64, `0x100c899f0` x86_64) prend les mêmes arguments que
//!   sous Windows (gestionnaire, réparation, flux, liste des variables modifiées du client, clé,
//!   archive) et copie la liste (données en `+0`, taille u32 en `+0x10`) avant de sérialiser ;
//! - l'archive : variables en `[+0x08, +0x10)` (comme Windows), ensemble des variables modifiées
//!   chez l'hôte en `+0x38`, un `std::set` de libc++ (début, racine, taille) : sa taille en `+0x48`
//!   (Windows `+0x40`, ensemble MSVC plus court) ; nom du type en `[+0x68, +0x70)`.
//!
//! Un client au niveau de synchro (macos_loyaute.rs, synchro_commune.rs) reçoit comme de Windows ses
//! modificateurs qui diffèrent en données de création, et la loyauté d'une ville avec toutes ses variables.
//! Une différence : les notes comptent tous les octets d'un modificateur ; Windows en retire ce que le flux
//! contenait avant, alors que l'ajout d'une création le vide d'abord.
//!
//! Pas de banc de synchro (`banc_synchro`, diagnostic de Windows seulement).

use super::journal::log;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[path = "reparation_synchro_regle.rs"]
mod regle;
use regle::{decide, parse_config, Action, Config, Mode, State, Track};

const AR_VARS: usize = 0x08;
const AR_VARS_END: usize = 0x10;
const AR_DIRTY_LEN: usize = 0x48;
const AR_TYPE: usize = 0x68;
const AR_TYPE_END: usize = 0x70;

/// Liste d'indices de variables telle que le jeu la passe : données, capacité, taille (u32, +0x10).
#[repr(C)]
pub struct VarList {
    data: *const u32,
    cap: u32,
    _pad0: u32,
    len: u32,
    _pad1: u32,
}

pub type DeltaFn = unsafe extern "C" fn(usize, usize, usize, *const VarList, u64, usize);
pub type CreateFn = unsafe extern "C" fn(usize, usize, usize, u64, usize);

static LOGS: AtomicU32 = AtomicU32::new(0);
/// Modificateurs envoyés comme données de création pendant le contrôle en cours.
static MODIFICATEURS: AtomicU32 = AtomicU32::new(0);
/// Le nom de leur type (`creation_sur_place::Genre::Modificateur`).
const MODIFICATEUR: &str = "DynamicModifier";
const MAX_LOGS: u32 = 400;

fn log_limited(msg: &str) {
    let n = LOGS.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LOGS {
        log(msg);
    } else if n == MAX_LOGS {
        log("sync repair: log limit reached, further escalations are not logged");
    }
}

static CONFIG: Mutex<Option<(Config, Instant)>> = Mutex::new(None);

fn config(refresh: bool) -> Config {
    let mut g = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    let stale = g.as_ref().map_or(true, |(_, t)| refresh && t.elapsed() > Duration::from_secs(3));
    if stale {
        let text = if cfg!(feature = "diag") { super::options::lire().unwrap_or_default() } else { String::new() };
        *g = Some((parse_config(&text), Instant::now()));
    }
    g.as_ref().map(|(c, _)| c.clone()).unwrap_or_default()
}

/// Posée : cette machine, hôte, envoie aux clients qui le déclarent les modificateurs à refaire.
pub fn installed() -> bool {
    super::sync_notes::appels_poses() && active()
}

/// La réparation est-elle demandée (toujours en release) ?
pub fn active() -> bool {
    config(false).mode != Mode::Off
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

unsafe fn var_count(archive: usize) -> usize {
    let (b, e) = (rd::<usize>(archive + AR_VARS), rd::<usize>(archive + AR_VARS_END));
    if b == 0 || e < b { 0 } else { (e - b) / 8 }
}

unsafe fn type_name(archive: usize) -> String {
    let (b, e) = (rd::<usize>(archive + AR_TYPE), rd::<usize>(archive + AR_TYPE_END));
    if b == 0 || e <= b || e - b > 128 {
        return String::from("?");
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(b as *const u8, e - b)).trim_end_matches('\0').to_string()
}

/// Début du gestionnaire de l'hôte pour le contrôle d'un client.
pub fn debut(joueur: i32, test: bool) {
    if active() {
        MODIFICATEURS.store(0, Ordering::Relaxed);
        with_state(|s| s.begin(joueur, test));
    }
}

/// Fin du gestionnaire : `traite`, ce qu'il rend.
pub fn fin(traite: bool) {
    let cfg = config(true);
    if cfg.mode == Mode::Off {
        return;
    }
    if let Some((p, t, n, created, full)) = with_state(|s| s.end(traite)) {
        if n > 0 {
            log_limited(&format!(
                "sync repair: player {p}{}: {n} archive(s) out of sync, {created} sent as creation data, {full} as full delta{}",
                if t { " (testSync)" } else { "" },
                if cfg.mode == Mode::Count { " (count mode: would have been)" } else { "" }
            ));
        }
        let m = MODIFICATEURS.swap(0, Ordering::Relaxed);
        if m > 0 {
            log_limited(&format!("sync repair: player {p}: {m} modifier(s) sent as creation data, for the client to build again"));
        }
    }
}

/// À la place de l'ajout d'une archive par delta : décide et appelle `delta` (avec la liste de
/// toutes les variables pour `fulldelta`) ou `creation`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn delta(delta: DeltaFn, creation: Option<CreateFn>, mgr: usize, snap: usize, stream: usize, vars: *const VarList, key: u64, archive: usize) {
    let n_vars = if archive == 0 { 0 } else { var_count(archive) };
    let cfg = config(false);
    if cfg.mode == Mode::Off || vars.is_null() || n_vars == 0 || n_vars > 1 << 20 {
        return delta(mgr, snap, stream, vars, key, archive);
    }
    let list = &*vars;
    let client = if list.data.is_null() || list.len > 1 << 20 {
        0
    } else {
        std::slice::from_raw_parts(list.data, list.len as usize).iter().filter(|&&i| (i as usize) < n_vars).count()
    };
    let host = rd::<u64>(archive + AR_DIRTY_LEN);
    let nom = type_name(archive);
    let mode_reel = cfg.mode != Mode::Count;
    if let (true, true, Some(creer)) = (nom == MODIFICATEUR && mode_reel, super::loyaute::client_au_niveau(), creation) {
        // Refait `attempts` contrôles de suite au plus, puis comme les autres archives.
        let track = with_state(|s| s.mismatch(key));
        if track.streak <= cfg.attempts {
            MODIFICATEURS.fetch_add(1, Ordering::Relaxed);
            return creer(mgr, snap, stream, key, archive);
        }
        if track.streak == cfg.attempts + 1 {
            log_limited(&format!("sync repair: {nom}#{key:x} out of sync after {} rebuilds -> stock delta", cfg.attempts));
        }
    }
    let loyaute = nom.as_bytes() == super::loyaute::NOM;
    // Ses deux variables de plus ne sont jamais marquées : toujours toutes, hors du budget des escalades.
    if loyaute && mode_reel {
        with_state(|s| s.mismatch(key));
        let all: Vec<u32> = (0..n_vars as u32).collect();
        let full = VarList { data: all.as_ptr(), cap: n_vars as u32, _pad0: 0, len: n_vars as u32, _pad1: 0 };
        return delta(mgr, snap, stream, &full, key, archive);
    }
    let empty = host == 0 && client == 0 || loyaute;
    let gave_up = |t: &Track| t.escalated >= cfg.attempts;
    let (action, why, track, say) = with_state(|s| {
        let track = s.mismatch(key);
        let (mut action, why) = decide(cfg.mode, track.streak, track.escalated, empty, cfg.attempts, s.escalations() < cfg.max_per_check);
        if action == Action::Create && creation.is_none() {
            action = Action::FullDelta;
        }
        if action != Action::Stock {
            s.escalate(key, action);
        }
        let say = why.is_some() && (action != Action::Stock || !gave_up(&track) || s.quiet(key));
        (action, why, track, say)
    });
    if let (Some(why), true) = (why, say) {
        let what = match (action, cfg.mode) {
            (Action::Stock, _) if gave_up(&track) => format!("stock delta (gave up after {} escalations)", track.escalated),
            (Action::Stock, _) => "stock delta (escalation budget for this check used up)".to_string(),
            (a, Mode::Count) => format!("{a:?} (count mode, not sent)"),
            (a, _) => format!("{a:?}"),
        };
        log_limited(&format!(
            "sync repair: {nom}#{key:x} out of sync {} check(s) in a row ({why:?}; {host} host + {client} client modified of {n_vars}) -> {what}",
            track.streak
        ));
    }
    match (action, cfg.mode) {
        (Action::Stock, _) | (_, Mode::Count) => delta(mgr, snap, stream, vars, key, archive),
        (Action::FullDelta, _) => {
            // L'ajout copie la liste avant de sérialiser : la nôtre reste à nous.
            let all: Vec<u32> = (0..n_vars as u32).collect();
            let full = VarList { data: all.as_ptr(), cap: n_vars as u32, _pad0: 0, len: n_vars as u32, _pad1: 0 };
            delta(mgr, snap, stream, &full, key, archive);
        }
        (Action::Create, _) => match creation {
            Some(c) => c(mgr, snap, stream, key, archive),
            None => delta(mgr, snap, stream, vars, key, archive),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child");
        std::fs::read(p).ok()
    }

    fn octets(b: &[u8], cpu: u32, a: usize, n: usize) -> Vec<u8> {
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

    /// Les champs lus ici, dans le code du jeu des deux architectures.
    #[test]
    fn champs_dans_l_exe() {
        let Some(b) = exe() else { return };
        let mot = |a: usize| u32::from_le_bytes(octets(&b, 0x0100_000c, a, 4).try_into().unwrap());
        // L'ajout par delta lit la liste du client : données en +0, taille en +0x10.
        assert_eq!(mot(0x1_00bd_cf5c), 0xf940_02d7, "ldr x23, [x22]");
        assert_eq!(mot(0x1_00bd_cf60), 0xb940_12d6, "ldr w22, [x22, #0x10]");
        assert_eq!(octets(&b, 0x0100_0007, 0x1_00c8_9a38, 6), [0x4c, 0x8b, 0x33, 0x8b, 0x5b, 0x10], "mov r14, [rbx] ; mov ebx, [rbx+0x10]");
        // L'ensemble des variables modifiées vidé : racine et taille à 0 en +0x40 et +0x48, début
        // sur le noeud de fin (+0x40).
        assert_eq!(mot(0x1_015f_cf44), 0xa904_7e7f, "stp xzr, xzr, [x19, #0x40]");
        assert_eq!(mot(0x1_015f_cf48), 0xf900_1e75, "str x21, [x19, #0x38]");
        assert_eq!(octets(&b, 0x0100_0007, 0x1_016e_ce6b, 4), [0x4c, 0x89, 0x7b, 0x38], "mov [rbx+0x38], r15");
        assert_eq!(octets(&b, 0x0100_0007, 0x1_016e_ce72, 4), [0x0f, 0x11, 0x43, 0x40], "movups [rbx+0x40], xmm0");
        // Une insertion augmente la taille en +0x48 ; le hachage parcourt les variables en +0x08.
        assert_eq!(octets(&b, 0x0100_0007, 0x1_016e_d490, 4), [0x49, 0xff, 0x47, 0x48], "inc qword [r15+0x48]");
        assert_eq!(octets(&b, 0x0100_0007, 0x1_016e_cef1, 4), [0x4c, 0x8b, 0x77, 0x08], "mov r14, [rdi+8]");
        assert_eq!((AR_VARS, AR_DIRTY_LEN, AR_TYPE), (0x08, 0x48, 0x68));
    }
}
