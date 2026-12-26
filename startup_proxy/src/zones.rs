//! Zones du profileur intégré de l'exe (`profil_zones=on`, diagnostic, désactivé par défaut).
//!
//! L'exe chronomètre environ 1 170 portées nommées (`Civ6App_UpdateFrame`, `UIManager_Update`,
//! `LuaContext::…`, `GameCoreEvent::…`) avec un objet de portée :
//! - `140998450` (DX12 ; `14098a780` en DX11) l'ouvre : `[0]` compteur de la zone, `[1]` son nom,
//!   `[2]` seuil en ms (double), `[3]` QPC de départ ;
//! - `140998480` (DX12 ; `14098a7b0` en DX11) le ferme : elle n'écrit dans `Profile.csv` que les
//!   zones qui dépassent leur seuil, 500 fois au plus par zone.
//!
//! On détourne la fermeture : chaque zone, même courte, est notée (thread, nom, début, fin) dans un
//! tampon circulaire, puis vidée toutes les 100 ms par un thread d'écriture dans
//! `%LOCALAPPDATA%\Civ6RolloverProxy\zones\zones-<pid>-<horodatage>.bin`. Les instants sont des QPC,
//! l'horloge des traces WPR : `rollover/analyze.py` y cale les échantillons CPU.
//!
//! Format du fichier, petit-boutiste : `BGDZONE1`, fréquence QPC (u64), pid (u32), 0 (u32), puis des
//! enregistrements :
//! - `1` nom : identifiant (u32), longueur (u8), octets ;
//! - `2` zone : thread (u32), identifiant du nom (u32), début (u64), fin (u64) ;
//! - `3` perte : nombre de zones écrasées avant d'être écrites (u64).
//!
//! **Le salon.** Avec le profil, le salon multijoueur est chronométré aussi (`bloc_profil`, ajouté
//! par salon.rs, et profil_salon.lua) : chaque fonction globale du salon devient une zone `lua:<nom>`
//! du même fichier, et les appels Lua de plus de 20 ms sont résumés dans le journal
//! (`profil salon : …`). Dans les 5 s qui suivent du Lua du salon, chaque image de plus de 100 ms
//! (`Civ6App_UpdateFrame`), et chaque traitement des entrées (`UIManager_ProcessInput`, où tourne un
//! clic), y est résumé aussi, par temps propre de ses zones (`zones : image de …`, `entrées de …`) :
//! du Lua, ou du natif (GameCore, réseau, rendu) hors de toute zone Lua.

use crate::{exe, log, patch, win};
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// Prologue de la fermeture, identique en DX12 et en DX11 : `push rbp ; push r15 ;
/// lea rbp, [rsp-0x2d8] ; sub rsp, 0x3d8 ; movaps [rsp+0x3a0], xmm6`. Les 19 premiers octets, sans
/// adressage relatif, sont recopiés dans le trampoline.
const PROLOGUE: [u8; 24] = [
    0x40, 0x55, 0x41, 0x57, 0x48, 0x8d, 0xac, 0x24, 0x28, 0xfd, 0xff, 0xff, 0x48, 0x81, 0xec, 0xd8, 0x03, 0x00,
    0x00, 0x0f, 0x29, 0xb4, 0x24, 0xa0,
];
const COPY: usize = 19;

const NAME_MAX: usize = 47;
/// Un clic sur un dirigeant ferme plus de 100 000 zones Lua dans le salon (profil_salon.lua) : le
/// tampon doit tenir entre deux écritures (100 ms). 40 Mo, pages engagées seulement si utilisées.
const RING: usize = 1 << 19;

struct Slot {
    /// Indice d'écriture + 1 une fois la zone complète, 0 avant.
    seq: AtomicU64,
    data: UnsafeCell<Zone>,
}

#[derive(Clone, Copy)]
struct Zone {
    tid: u32,
    len: u8,
    name: [u8; NAME_MAX],
    start: u64,
    end: u64,
}

struct Ring([Slot; RING]);
unsafe impl Sync for Ring {}

static SLOTS: Ring = Ring([const {
    Slot { seq: AtomicU64::new(0), data: UnsafeCell::new(Zone { tid: 0, len: 0, name: [0; NAME_MAX], start: 0, end: 0 }) }
}; RING]);
static HEAD: AtomicU64 = AtomicU64::new(0);
static TRAMP: AtomicUsize = AtomicUsize::new(0);
static WRITER: AtomicBool = AtomicBool::new(false);

/// Zone d'une image entière du thread principal.
const IMAGE: &[u8] = b"Civ6App_UpdateFrame";
/// Zone du traitement des entrées (clics, touches), hors de l'image : un clic du salon y tourne.
const ENTREES: &[u8] = b"UIManager_ProcessInput";
/// Images plus longues résumées dans le journal (100 ms, en QPC ; posé par `install`).
static SEUIL_IMAGE: AtomicU64 = AtomicU64::new(u64::MAX);
static FREQ: AtomicU64 = AtomicU64::new(0);
/// Fin du dernier appel Lua chronométré du salon (QPC), 0 avant : les images lentes ne sont résumées
/// que dans les 5 s qui suivent, pas pendant les chargements de partie.
static DERNIER_LUA: AtomicU64 = AtomicU64::new(0);

/// Le réglage `profil_zones` de `rollover_proxy.cfg` (dernière occurrence ; `off` par défaut).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("profil_zones=")).last().is_some_and(|v| v.trim() == "on")
}

/// Début de la fermeture de zone dans `.text`, si la signature y est une seule fois.
pub fn find_close(text: &[u8]) -> Result<usize, String> {
    let hits: Vec<usize> = text.windows(PROLOGUE.len()).enumerate().filter(|(_, w)| *w == PROLOGUE).map(|(i, _)| i).collect();
    match hits[..] {
        [i] => Ok(i),
        [] => Err("fermeture de zone introuvable".into()),
        _ => Err(format!("fermeture de zone ambiguë ({} occurrences)", hits.len())),
    }
}

unsafe fn record(scope: *const u64, end: u64) {
    let name = *scope.add(1) as *const u8;
    let mut len = 0;
    if !name.is_null() {
        // Octet par octet jusqu'au zéro : jamais au-delà de la fin de la chaîne.
        while len < NAME_MAX && *name.add(len) != 0 {
            len += 1;
        }
    }
    let nom = if len == 0 { &[][..] } else { std::slice::from_raw_parts(name, len) };
    let start = *scope.add(3);
    ecrire(win::GetCurrentThreadId(), nom, start, end);
    if end.saturating_sub(start) > SEUIL_IMAGE.load(Ordering::Relaxed) && (nom == IMAGE || nom == ENTREES) {
        image_lente(if nom == IMAGE { "image" } else { "entrées" }, start, end);
    }
}

fn ecrire(tid: u32, nom: &[u8], start: u64, end: u64) {
    let mut z = Zone { tid, len: 0, name: [0; NAME_MAX], start, end };
    let len = nom.len().min(NAME_MAX);
    z.name[..len].copy_from_slice(&nom[..len]);
    z.len = len as u8;
    let i = HEAD.fetch_add(1, Ordering::Relaxed);
    let slot = &SLOTS.0[(i as usize) % RING];
    slot.seq.store(0, Ordering::Relaxed);
    unsafe { std::ptr::write_volatile(slot.data.get(), z) };
    slot.seq.store(i + 1, Ordering::Release);
}

/// Une image, ou un traitement des entrées, de plus de 100 ms juste après du Lua du salon : ses zones
/// (celles du thread principal encore dans le tampon), par temps propre, dans le journal.
fn image_lente(quoi: &str, start: u64, end: u64) {
    let freq = FREQ.load(Ordering::Relaxed);
    let dernier = DERNIER_LUA.load(Ordering::Relaxed);
    if freq == 0 || dernier == 0 || end.saturating_sub(dernier) > 5 * freq {
        return;
    }
    let tid = unsafe { win::GetCurrentThreadId() };
    let head = HEAD.load(Ordering::Acquire);
    let mut zones = Vec::new();
    // Du plus récent au plus ancien : les zones de l'image se ferment avant elle.
    for i in (head.saturating_sub(RING as u64 / 2)..head).rev() {
        let slot = &SLOTS.0[(i as usize) % RING];
        let seq = slot.seq.load(Ordering::Acquire);
        if seq != i + 1 {
            continue;
        }
        let z = unsafe { std::ptr::read_volatile(slot.data.get()) };
        if slot.seq.load(Ordering::Acquire) != seq || z.tid != tid {
            continue;
        }
        if z.end < start {
            break;
        }
        if z.start >= start && z.end <= end && !(z.start == start && z.end == end) {
            zones.push((z.start, z.end, z.name[..z.len as usize].to_vec()));
        }
    }
    let ms = |t: u64| t as f64 * 1000.0 / freq as f64;
    let mut lignes = format!("zones : {quoi} de {:.0} ms (fin QPC {end}) ; propre :", ms(end - start));
    for (nom, (propre, n)) in temps_propres(start, end, zones).into_iter().take(12) {
        lignes += &format!(" {} {:.1} ms x{n},", String::from_utf8_lossy(&nom), ms(propre));
    }
    lignes.pop();
    log(&lignes);
}

/// Temps propre par nom (sans les zones filles), du plus long au plus court ; le temps de l'image hors
/// de toute zone sous le nom « (hors zones) ».
fn temps_propres(start: u64, end: u64, mut zones: Vec<(u64, u64, Vec<u8>)>) -> Vec<(Vec<u8>, (u64, u32))> {
    zones.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut propres: HashMap<Vec<u8>, (u64, u32)> = HashMap::new();
    // Pile : (fin, indice) ; temps propre de chaque zone = durée - durée des filles directes.
    let mut pile: Vec<(u64, usize)> = Vec::new();
    let mut propre: Vec<u64> = zones.iter().map(|z| z.1 - z.0).collect();
    let mut hors = end - start;
    for (i, z) in zones.iter().enumerate() {
        while pile.last().is_some_and(|&(f, _)| f <= z.0) {
            pile.pop();
        }
        match pile.last() {
            Some(&(_, parent)) => propre[parent] = propre[parent].saturating_sub(z.1 - z.0),
            None => hors = hors.saturating_sub(z.1 - z.0),
        }
        pile.push((z.1, i));
    }
    for (z, p) in zones.into_iter().zip(propre) {
        let e = propres.entry(z.2).or_default();
        e.0 += p;
        e.1 += 1;
    }
    propres.insert(b"(hors zones)".to_vec(), (hors, 1));
    let mut v: Vec<_> = propres.into_iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    v
}

thread_local! {
    static DEBUTS: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
    static MARQUE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// `Civ6Proxy_ProfilDebut()` : début d'un appel chronométré (profil_salon.lua).
unsafe extern "C-unwind" fn lua_debut(_l: *mut c_void) -> i32 {
    DEBUTS.with(|d| d.borrow_mut().push(win::qpc() as u64));
    0
}

/// `Civ6Proxy_ProfilFin(nom)` → durée en microsecondes de l'appel ouvert le dernier, noté comme zone
/// « lua:<nom> ».
unsafe extern "C-unwind" fn lua_fin(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    let end = win::qpc() as u64;
    let start = DEBUTS.with(|d| d.borrow_mut().pop()).unwrap_or(end);
    let nom = crate::salon::arg_str(l, 1).unwrap_or_default();
    ecrire(win::GetCurrentThreadId(), format!("lua:{nom}").as_bytes(), start, end);
    DERNIER_LUA.store(end, Ordering::Relaxed);
    let freq = FREQ.load(Ordering::Relaxed).max(1);
    (h.push_integer)(l, ((end - start) as u128 * 1_000_000 / freq as u128).min(i32::MAX as u128) as i32);
    1
}

/// `Civ6Proxy_ProfilMarque([nom])` : sans nom, pose une marque ; avec un nom, note la zone
/// « lua:<nom> » depuis la marque précédente, rend sa durée en microsecondes et pose une nouvelle
/// marque. Pour les étapes que SetupParameters.lua signale (`BeginProfiling`, `ProfileStep`).
unsafe extern "C-unwind" fn lua_marque(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    let end = win::qpc() as u64;
    let start = MARQUE.with(|m| m.replace(end));
    let Some(nom) = crate::salon::arg_str(l, 1) else { return 0 };
    if start == 0 {
        return 0;
    }
    ecrire(win::GetCurrentThreadId(), format!("lua:{nom}").as_bytes(), start, end);
    let freq = FREQ.load(Ordering::Relaxed).max(1);
    (h.push_integer)(l, ((end - start) as u128 * 1_000_000 / freq as u128).min(i32::MAX as u128) as i32);
    1
}

pub(crate) const NATIVES: crate::options::Natives = &[
    (lua_debut, b"Civ6Proxy_ProfilDebut\0"),
    (lua_fin, b"Civ6Proxy_ProfilFin\0"),
    (lua_marque, b"Civ6Proxy_ProfilMarque\0"),
];

/// Le profil des zones est posé : le salon peut être chronométré.
pub fn actif() -> bool {
    TRAMP.load(Ordering::Relaxed) != 0
}

/// Fonctions globales des fichiers que le salon inclut (PlayerSetupLogic, GameSetupLogic du jeu et de
/// MPH, SetupParameters), relevées le 2026-12-07 ; celles du salon sont lues dans son source.
const NOMS_INCLUS: &[&str] = &[
    "BroadcastGameConfigChanges", "BuildGameSetup", "BuildHeadlessGameSetup", "CachedQuery", "CanShowCivAbility",
    "CanShowLeaderAbility", "CheckExternalEnabled", "CreatePlayerParameters", "DisplayCivLeaderToolTip",
    "GameParameters_PostProcess", "GameParameters_SyncAuxConfigurationValues", "GameParameters_UI_AfterRefresh",
    "GameParameters_UI_CreateParameter", "GameParameters_UI_DefaultCreateParameterDriver",
    "GameParameters_WriteAuxParameterValues", "GameSetup_ConfigurationChanged", "GameSetup_RefreshParameters",
    "GameSetup_RefreshPlayerParameter", "GenerateToolTipFromPlayerInfo", "GetControlStack", "GetGameModeInfo",
    "GetGameParametersError", "GetPlayerCivilization", "GetPlayerIcons", "GetPlayerInfo", "GetPlayerParameterError",
    "GetPlayerParameters", "GetRelevantParameters", "HideControl", "HideGameSetup", "MapSize_ValueChanged",
    "MapSize_ValueNeedsChanging", "Parameters_Config_EndWrite", "PlayerConfigurationValuesToUI",
    "Player_ReadParameterValues", "Player_UI_CreateParameter", "Player_UI_DestroyParameter",
    "Player_WriteParameterValues", "RebuildPlayerParameters", "RefreshPlayerParameters", "ReleasePlayerParameters",
    "SetUniqueCivLeaderData", "SetupHandicapPulldown", "SetupLeaderPulldown", "ShowControl", "SyncPlayerOverrides",
    "UI_DestroyParameter", "UI_SetParameterEnabled", "UI_SetParameterPossibleValues", "UI_SetParameterValue",
    "UI_SetParameterVisible", "UpdateCivLeaderToolTip", "UpdatePlayerEntry", "ValuesMatch",
    "VisualizePlayerParameters",
];

/// Début d'une définition de fonction (constante : le test `cles_communes_avec_le_proxy` lit les
/// `strip_prefix` littéraux comme des clés de réglage).
const MOT_FUNCTION: &str = "function ";

fn ident(s: &str) -> Option<(&str, &str)> {
    let n = s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(s.len());
    (n > 0 && !s.as_bytes()[0].is_ascii_digit()).then(|| (&s[..n], &s[n..]))
}

/// Noms des fonctions globales définies dans `src` : `function Nom(` ou `Nom = function(`, hors
/// `local`, méthodes et champs.
fn noms_globaux(src: &str) -> Vec<String> {
    let mut noms = Vec::new();
    for ligne in src.lines() {
        let l = ligne.trim_start();
        if let Some(reste) = l.strip_prefix(MOT_FUNCTION) {
            if let Some((nom, apres)) = ident(reste.trim_start()) {
                if apres.trim_start().starts_with('(') {
                    noms.push(nom.to_string());
                }
            }
        } else if let Some((nom, apres)) = ident(l) {
            if nom != "local" {
                if let Some(v) = apres.trim_start().strip_prefix('=') {
                    if !v.starts_with('=') && v.trim_start().starts_with("function") {
                        noms.push(nom.to_string());
                    }
                }
            }
        }
    }
    noms
}

/// Inscriptions `Events.X.Add(Nom)` / `LuaEvents.X.Add(Nom)` de `src` : (« Events.X », Nom).
fn inscriptions(src: &str) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for (i, _) in src.match_indices(".Add(") {
        let avant = &src[..i];
        let debut = avant.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')).map_or(0, |p| p + 1);
        let evenement = &avant[debut..];
        let table = evenement.split('.').next().unwrap_or("");
        if !(table == "Events" || table == "LuaEvents") || evenement.split('.').count() != 2 {
            continue;
        }
        let Some((nom, reste)) = ident(src[i + 5..].trim_start()) else { continue };
        if reste.trim_start().starts_with(')') {
            v.push((evenement.to_string(), nom.to_string()));
        }
    }
    v
}

/// Gestionnaires du contexte `ContextPtr:SetXxxHandler(Nom[, …])` et `SetUpdate(Nom)` : (méthode,
/// Nom, suite des arguments). Pas `SetInitHandler` : l'init a déjà eu lieu, la reposer pourrait la
/// relancer.
fn gestionnaires(src: &str) -> Vec<(String, String, String)> {
    let mut v = Vec::new();
    for (i, _) in src.match_indices("ContextPtr:Set") {
        let reste = &src[i + "ContextPtr:".len()..];
        let Some((methode, apres)) = ident(reste) else { continue };
        if !(methode.ends_with("Handler") || methode == "SetUpdate") || methode == "SetInitHandler" {
            continue;
        }
        let Some(args) = apres.strip_prefix('(') else { continue };
        let Some((nom, suite)) = ident(args.trim_start()) else { continue };
        let Some(fin) = suite.find(')') else { continue };
        let suite = suite[..fin].trim();
        if suite.is_empty() || (suite.starts_with(',') && !suite.contains('(')) {
            v.push((methode.to_string(), nom.to_string(), suite.to_string()));
        }
    }
    v
}

/// Le bloc ajouté à la fin du salon quand le profil est actif : profil_salon.lua, puis une
/// enveloppe pour chaque fonction globale relevée, et les réinscriptions.
pub fn bloc_profil(src: &[u8]) -> String {
    let src = String::from_utf8_lossy(src);
    let mut noms: Vec<String> = noms_globaux(&src);
    noms.extend(NOMS_INCLUS.iter().map(|s| s.to_string()));
    noms.sort();
    noms.dedup();
    let mut b = String::from("\r\n(function()\r\n");
    b += include_str!("profil_salon.lua");
    for n in &noms {
        b += &format!("if type({n}) == \"function\" then {n} = Envelopper(\"{n}\", {n}); end\r\n");
    }
    for (ev, n) in inscriptions(&src) {
        b += &format!("Evenement(function() return {ev}; end, {n});\r\n");
    }
    for (m, n, suite) in gestionnaires(&src) {
        b += &format!("Gestionnaire(function(f) ContextPtr:{m}(f{suite}); end, {n});\r\n");
    }
    b += &format!("journal(\"profil salon : posé, {} noms relevés\");\r\nend)();\r\n", noms.len());
    b
}

unsafe extern "C" fn hook_close(scope: *const u64) {
    if !scope.is_null() {
        record(scope, win::qpc() as u64);
        if !WRITER.swap(true, Ordering::Relaxed) {
            std::thread::spawn(writer);
        }
    }
    let real: unsafe extern "C" fn(*const u64) = std::mem::transmute(TRAMP.load(Ordering::Relaxed));
    real(scope)
}

fn out_path() -> Option<std::path::PathBuf> {
    let dir = std::path::Path::new(&std::env::var_os("LOCALAPPDATA")?).join("Civ6RolloverProxy").join("zones");
    std::fs::create_dir_all(&dir).ok()?;
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Some(dir.join(format!("zones-{}-{secs}.bin", std::process::id())))
}

/// Vide le tampon dans le fichier, toutes les 100 ms, jusqu'à la fin du processus.
fn writer() {
    let Some(path) = out_path() else {
        log("zones : dossier de sortie introuvable, rien n'est écrit");
        return;
    };
    let Ok(file) = std::fs::File::create(&path) else {
        log(&format!("zones : création de {} impossible", path.display()));
        return;
    };
    log(&format!("zones : écriture dans {}", path.display()));
    let mut out = std::io::BufWriter::with_capacity(1 << 20, file);
    let mut freq = 0i64;
    unsafe { win::QueryPerformanceFrequency(&mut freq) };
    let _ = out.write_all(b"BGDZONE1");
    let _ = out.write_all(&(freq as u64).to_le_bytes());
    let _ = out.write_all(&std::process::id().to_le_bytes());
    let _ = out.write_all(&0u32.to_le_bytes());
    let mut names: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut tail = 0u64;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let head = HEAD.load(Ordering::Acquire);
        let mut lost = 0u64;
        if head - tail > RING as u64 {
            lost += head - tail - RING as u64;
            tail = head - RING as u64;
        }
        while tail < head {
            let slot = &SLOTS.0[(tail as usize) % RING];
            let seq = slot.seq.load(Ordering::Acquire);
            // 0 ou l'indice du tour précédent : la zone est réservée mais pas encore écrite.
            if seq < tail + 1 && HEAD.load(Ordering::Relaxed) - tail < RING as u64 {
                break; // au prochain tour
            }
            let z = unsafe { std::ptr::read_volatile(slot.data.get()) };
            // Écrasée pendant la lecture, ou déjà par une zone plus récente : perdue.
            if seq != tail + 1 || slot.seq.load(Ordering::Acquire) != seq {
                lost += 1;
                tail += 1;
                continue;
            }
            let key = z.name[..z.len as usize].to_vec();
            let next = names.len() as u32;
            let id = *names.entry(key).or_insert_with(|| {
                let _ = out.write_all(&[1]);
                let _ = out.write_all(&next.to_le_bytes());
                let _ = out.write_all(&[z.len]);
                let _ = out.write_all(&z.name[..z.len as usize]);
                next
            });
            let _ = out.write_all(&[2]);
            let _ = out.write_all(&z.tid.to_le_bytes());
            let _ = out.write_all(&id.to_le_bytes());
            let _ = out.write_all(&z.start.to_le_bytes());
            let _ = out.write_all(&z.end.to_le_bytes());
            tail += 1;
        }
        if lost > 0 {
            let _ = out.write_all(&[3]);
            let _ = out.write_all(&lost.to_le_bytes());
        }
        let _ = out.flush();
    }
}

/// Pose le détour si `profil_zones=on`. Appelée par DllMain : aucun code de l'exe n'a encore tourné,
/// la fermeture de zone n'est donc exécutée par aucun thread pendant qu'on l'écrase.
pub unsafe fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if !enabled(&cfg) {
        return;
    }
    let exe = win::GetModuleHandleW(std::ptr::null()) as usize;
    let Some((text, size)) = exe::text_section(exe) else {
        log("zones : section .text de l'exe introuvable, pas de profil");
        return;
    };
    let at = match find_close(std::slice::from_raw_parts(text as *const u8, size)) {
        Ok(off) => text + off,
        Err(e) => {
            log(&format!("zones : {e}, pas de profil"));
            return;
        }
    };
    match patch::install_at("fermeture de zone", at, &PROLOGUE[..COPY], at + COPY, hook_close as *const () as usize) {
        Ok(t) => {
            TRAMP.store(t, Ordering::Relaxed);
            let mut freq = 0i64;
            win::QueryPerformanceFrequency(&mut freq);
            FREQ.store(freq as u64, Ordering::Relaxed);
            SEUIL_IMAGE.store(freq as u64 / 10, Ordering::Relaxed);
            log(&format!("zones : détour posé en exe+{:#x}", at - exe));
        }
        Err(e) => log(&format!("zones : {e}, pas de profil")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE_DIR: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam";

    #[test]
    fn releve_du_salon() {
        let src = "function OnGameConfigChanged()\r\nlocal function Cachee() end\r\n\tfunction Interne( a )\r\n\
                   function SetupParameters:Methode() end\r\nfunction t.Champ() end\r\nAutre = function() end\r\n\
                   x = 3;\r\nlocal y = function() end\r\nz == function\r\n\
                   \tEvents.GameConfigChanged.Add(OnGameConfigChanged);\r\n\tLuaEvents.Foo_Bar.Add( OnRaise );\r\n\
                   Controls.X:RegisterCallback(Mouse.eLClick, OnX);\r\nEvents.Y.Add(function() end);\r\n\
                   ContextPtr:SetInputHandler( OnInput, true );\r\nContextPtr:SetShowHandler(OnShow);\r\n\
                   ContextPtr:SetUpdate(function() end);\r\nContextPtr:SetHide(false);\r\nContextPtr:SetInitHandler(OnInit);\r\n";
        assert_eq!(noms_globaux(src), ["OnGameConfigChanged", "Interne", "Autre"]);
        assert_eq!(
            inscriptions(src),
            [("Events.GameConfigChanged".to_string(), "OnGameConfigChanged".to_string()), ("LuaEvents.Foo_Bar".into(), "OnRaise".into())]
        );
        assert_eq!(
            gestionnaires(src),
            [("SetInputHandler".to_string(), "OnInput".to_string(), ", true".to_string()), ("SetShowHandler".into(), "OnShow".into(), String::new())]
        );
        let b = bloc_profil(src.as_bytes());
        assert!(b.contains("if type(OnGameConfigChanged) == \"function\" then OnGameConfigChanged = Envelopper(\"OnGameConfigChanged\", OnGameConfigChanged); end"));
        assert!(b.contains("if type(UI_SetParameterPossibleValues) == \"function\""), "fonctions des fichiers inclus");
        assert!(b.contains("Evenement(function() return Events.GameConfigChanged; end, OnGameConfigChanged);"));
        assert!(b.contains("Gestionnaire(function(f) ContextPtr:SetInputHandler(f, true); end, OnInput);"));
        assert!(b.starts_with("\r\n(function()\r\n") && b.ends_with("end)();\r\n"));
    }

    /// Le salon de MPH installé : ses gestionnaires sont relevés.
    #[test]
    fn releve_du_salon_de_mph() {
        let chemin = r"C:\Program Files (x86)\Steam\steamapps\workshop\content\289070\3307282026\ui\stagingroom.lua";
        let Ok(src) = std::fs::read(chemin) else { return };
        let src = String::from_utf8_lossy(&src);
        let noms = noms_globaux(&src);
        for n in ["OnGameConfigChanged", "OnPlayerInfoChanged", "SetupSplitLeaderPulldown", "UpdatePlayerEntry"] {
            assert!(noms.iter().any(|x| x == n), "{n}");
        }
        let ins = inscriptions(&src);
        assert!(ins.iter().any(|(e, n)| e == "Events.GameConfigChanged" && n == "OnGameConfigChanged"));
        assert!(ins.iter().any(|(e, n)| e == "Events.PlayerInfoChanged" && n == "OnPlayerInfoChanged"));
    }

    #[test]
    fn temps_propres_d_une_image() {
        // Image 0..100 : A 10..60 contient B 20..30 et C 40..45 ; D 70..85 ; B 85..90.
        let z = |a, b, n: &str| (a, b, n.as_bytes().to_vec());
        let v = temps_propres(0, 100, vec![z(40, 45, "C"), z(20, 30, "B"), z(10, 60, "A"), z(70, 85, "D"), z(85, 90, "B")]);
        let m: HashMap<_, _> = v.iter().map(|(n, t)| (String::from_utf8_lossy(n).into_owned(), *t)).collect();
        assert_eq!(m["A"], (35, 1));
        assert_eq!(m["B"], (15, 2));
        assert_eq!(m["C"], (5, 1));
        assert_eq!(m["D"], (15, 1));
        assert_eq!(m["(hors zones)"], (30, 1));
        assert_eq!(String::from_utf8_lossy(&v[0].0), "A");
    }

    #[test]
    fn reglage() {
        assert!(!enabled(""));
        assert!(!enabled("profil_zones=off\r\n"));
        assert!(enabled("mode=coalesce\r\nprofil_zones=on\r\n"));
        assert!(!enabled("profil_zones=on\nprofil_zones=off\n"), "la dernière occurrence compte");
    }

    /// La signature est unique dans les deux exes du jeu, et la recopie du prologue s'arrête à une
    /// frontière d'instruction (`movaps` commence en 19).
    #[test]
    fn signature_dans_les_exes() {
        // Installed game, and the 1.0.12.54 (Epic) exes kept in `binaires_jeu`.
        let dirs = [EXE_DIR, concat!(env!("CARGO_MANIFEST_DIR"), r"\..\binaires_jeu\1.0.12.54")];
        for (dir, name) in dirs.iter().flat_map(|d| ["CivilizationVI_DX12.exe", "CivilizationVI.exe"].map(|n| (d, n))) {
            let Ok(file) = std::fs::read(format!(r"{dir}\{name}")) else {
                eprintln!("absent, test sauté : {name}");
                continue;
            };
            assert!(find_close(&file).is_ok(), "{name}");
            assert_eq!(&PROLOGUE[COPY..COPY + 3], &[0x0f, 0x29, 0xb4]);
        }
    }
}
