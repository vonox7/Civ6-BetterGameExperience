//! Mods d'interface du Workshop repris dans le proxy (analyse et plan : mods_ui/README.md). Chaque
//! reprise a son réglage, on par défaut ; activée, elle **prime** sur le mod s'il est encore actif :
//! les fichiers du mod sont neutralisés au moment où l'exe les compile ou les lit.
//!
//! - `ui_charges` : charges des bâtisseurs sur leur drapeau (Better Builder Charges Tracking, wltk) ;
//! - `ui_routes` : tours avant la fin de la route d'un négociant, sur son drapeau, et, dans l'écran
//!   de choix des routes, l'or que reçoit la destination d'une route intérieure (Poundmaker) ;
//! - `ui_notifications` : bouton « tout effacer » des notifications (NotificationClear, 336tarot) ;
//! - `ui_bandeau` : nourriture, production, population, activités moyennes par ville et luxes dans
//!   le bandeau (TopPanel Extension Pro, 号码菌 / Azukii) ;
//! - `ui_politiques` : effet chiffré des cartes de politique (Extended Policy Cards, Aristos) ;
//! - `ui_rapports` : écran des rapports de Better Report Screen (Infixo) ;
//! - `ui_ressources_equipe` : ressources vues par un coéquipier, en icône pâle sur la carte (Team
//!   Resource Visibility Sharing, 号码菌).
//!
//! Les scripts passent par l'accroche `luaL_loadbuffer` de `ui` en trois étapes : `remplacer` (le
//! texte entier : fichier du mod neutralisé, ou fichier du jeu remplacé par le nôtre), les correctifs
//! de `ui`, puis `ajouter` (blocs ajoutés ou insérés). Les XML passent par `xml`.
//!
//! Deux fonctions natives sont posées dans la table globale de chaque contexte dont on change un
//! script (`publier`) :
//! - `Civ6Proxy_Charger(nom)` compile un fichier embarqué (`EMBARQUES`) par le vrai
//!   `luaL_loadbuffer`, et rend la fonction, ou le texte d'erreur ;
//! - `Civ6Proxy_FinRoute(joueur origine, ville, joueur destination, ville, joueur négociant, unité)`
//!   rend la fin de la durée minimale de la route commerciale et son tour de départ, lus dans
//!   GameCore (voir `fin_route`), ou rien. La route finit ensuite au retour du négociant chez lui.

use crate::bsm_texte::{dans_bsm, patch_spectateur_data, patch_spectateur_ui};
use crate::exe::is_file;
pub(crate) use crate::mods_texte::{prendre_entree_bandeau, Reprises};
#[allow(unused_imports)]
pub(crate) use crate::mods_texte::*;
use crate::{log, win};
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;

static CHARGES: AtomicBool = AtomicBool::new(true);
static ROUTES: AtomicBool = AtomicBool::new(true);
static NOTIFICATIONS: AtomicBool = AtomicBool::new(true);
static BANDEAU: AtomicBool = AtomicBool::new(true);
static POLITIQUES: AtomicBool = AtomicBool::new(true);
static RAPPORTS: AtomicBool = AtomicBool::new(true);
static RESSOURCES_EQUIPE: AtomicBool = AtomicBool::new(true);

pub fn set_charges(on: bool) {
    CHARGES.store(on, Ordering::Relaxed);
}
pub fn set_routes(on: bool) {
    ROUTES.store(on, Ordering::Relaxed);
}
pub fn set_notifications(on: bool) {
    NOTIFICATIONS.store(on, Ordering::Relaxed);
}
pub fn set_bandeau(on: bool) {
    BANDEAU.store(on, Ordering::Relaxed);
}
pub fn set_politiques(on: bool) {
    POLITIQUES.store(on, Ordering::Relaxed);
}
pub fn set_rapports(on: bool) {
    RAPPORTS.store(on, Ordering::Relaxed);
}
pub fn set_ressources_equipe(on: bool) {
    RESSOURCES_EQUIPE.store(on, Ordering::Relaxed);
}

fn on(flag: &AtomicBool) -> bool {
    flag.load(Ordering::Relaxed)
}

/// Une reprise au moins est active : l'accroche Lua doit être posée.
pub fn any() -> bool {
    [&CHARGES, &ROUTES, &NOTIFICATIONS, &BANDEAU, &POLITIQUES, &RAPPORTS, &RESSOURCES_EQUIPE].iter().any(|f| on(f))
}

pub fn journal_reglages() -> String {
    let s = |f: &AtomicBool| if on(f) { "on" } else { "off" };
    format!(
        "charges {}, routes {}, notifications {}, bandeau {}, politiques {}, rapports {}, ressources d'équipe {}",
        s(&CHARGES),
        s(&ROUTES),
        s(&NOTIFICATIONS),
        s(&BANDEAU),
        s(&POLITIQUES),
        s(&RAPPORTS),
        s(&RESSOURCES_EQUIPE)
    )
}

// ---------------------------------------------------------------------------------------------
// Fichiers embarqués.


/// Les reprises actives.
pub(crate) fn reprises() -> Reprises {
    Reprises {
        charges: on(&CHARGES),
        routes: on(&ROUTES),
        notifications: on(&NOTIFICATIONS),
        bandeau: on(&BANDEAU),
        politiques: on(&POLITIQUES),
        rapports: on(&RAPPORTS),
        ressources_equipe: on(&RESSOURCES_EQUIPE),
    }
}

/// Le script entier à compiler à la place de celui de l'exe, et ce qu'on a fait (journal).
pub fn remplacer(chunk: &str, src: &[u8]) -> Option<Result<(Vec<u8>, String), String>> {
    // Better Spectator Mod : deux corrections ciblées, correctifs POL (la première change la
    // simulation). Elles ne dépendent d'aucun réglage local : seulement des correctifs POL, fixés par
    // le verdict de l'hôte avant le chargement de la partie, les mêmes partout. Le reste de BSM est
    // compilé tel quel.
    if dans_bsm(chunk) && crate::pol::actifs() {
        if is_file(chunk, "Spectator.lua") {
            return Some(patch_spectateur_data(src).map(|t| (t, "Better Spectator Mod : SPEC_LAST_ID plus écrit par Spectator.lua".into())));
        }
        if is_file(chunk, "Spectator_UI.lua") {
            return Some(patch_spectateur_ui(src).map(|t| (t, "Better Spectator Mod : dernier joueur observé gardé dans l'interface, tour repassé après une pause".into())));
        }
    }
    crate::mods_texte::remplacer(&reprises(), chunk, src, &fichier_du_jeu)
}

/// Le script avec nos blocs, et ce qu'on a fait. `entree_bandeau` : c'est le script du contexte
/// TopPanel, le premier compilé après TopPanel.xml (voir `xml_lu`).
pub fn ajouter(chunk: &str, src: &[u8], entree_bandeau: bool) -> Option<Result<(Vec<u8>, String), String>> {
    if let Some(text) = crate::pings::lua(chunk, src) {
        return Some(Ok((text, "signaux d’équipe (POL)".into())));
    }
    crate::mods_texte::ajouter(&reprises(), chunk, src, entree_bandeau)
}

/// À chaque XML lu, avant `xml`.
pub fn xml_lu(name: &str) {
    crate::mods_texte::xml_lu(&reprises(), name);
}

/// Le XML à mettre à la place de celui que l'exe vient de lire, et ce qu'on a fait.
pub unsafe fn xml(name: &str, src: &[u8]) -> Option<Result<(Vec<u8>, String), String>> {
    if is_file(name, "GenVFX.xml") && crate::pol::actifs() {
        return Some(crate::pings::xml(src).map(|t| (t, "signaux sur la carte".into())));
    }
    crate::mods_texte::xml(&reprises(), name, src, &|| langue(), &fichier_du_jeu)
}

/// Dossier du jeu : l'exe est dans Base\Binaries\Win64Steam.
fn game_dir() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.parent()?.parent()?.parent()?.to_path_buf())
}

/// Fichier du jeu relu sur le disque, pour remplacer celui d'un mod du même nom.
fn fichier_du_jeu(rel: &str) -> Result<Vec<u8>, String> {
    let path = game_dir().ok_or("dossier du jeu introuvable")?.join(rel);
    std::fs::read(&path).map_err(|e| format!("{} illisible : {e}", path.display()))
}


// ---------------------------------------------------------------------------------------------
// Étape 1 : texte entier remplacé.

// ---------------------------------------------------------------------------------------------
// Étape 3 : blocs ajoutés.

// ---------------------------------------------------------------------------------------------
// XML.

/// Langue du jeu (`fr_FR`…), lue dans Localization_FinalRelease.dll.
unsafe fn langue() -> String {
    let m = win::GetModuleHandleW(win::wide("Localization_FinalRelease.dll").as_ptr());
    if m.is_null() {
        return "en_US".into();
    }
    let current = win::GetProcAddress(m, b"?GetCurrentLanguage@Localization@@YAAEBVLanguage@1@XZ\0".as_ptr());
    let get_type = win::GetProcAddress(m, b"?GetType@Language@Localization@@QEBAPEBDXZ\0".as_ptr());
    if current.is_null() || get_type.is_null() {
        return "en_US".into();
    }
    let current: unsafe extern "C" fn() -> *const c_void = std::mem::transmute(current);
    let get_type: unsafe extern "C" fn(*const c_void) -> *const c_char = std::mem::transmute(get_type);
    let l = current();
    let t = if l.is_null() { std::ptr::null() } else { get_type(l) };
    if t.is_null() {
        return "en_US".into();
    }
    CStr::from_ptr(t).to_string_lossy().into_owned()
}

// ---------------------------------------------------------------------------------------------
// Fonctions natives.

type LuaCFn = unsafe extern "C-unwind" fn(*mut c_void) -> i32;

struct Hks {
    push_closure: unsafe extern "C-unwind" fn(*mut c_void, LuaCFn, i32, *const c_char, i32),
    set_field: unsafe extern "C-unwind" fn(*mut c_void, i32, *const c_char),
    cpcall: unsafe extern "C-unwind" fn(*mut c_void, LuaCFn, *mut c_void) -> i32,
    set_top: unsafe extern "C-unwind" fn(*mut c_void, i32),
    to_lstring: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut usize) -> *const c_char,
    to_integer: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    push_integer: unsafe extern "C-unwind" fn(*mut c_void, i32),
    push_fstring: unsafe extern "C-unwind" fn(*mut c_void, *const c_char, ...) -> *const c_char,
}

static HKS: OnceLock<Option<Hks>> = OnceLock::new();

unsafe fn hks() -> Option<&'static Hks> {
    HKS.get_or_init(|| {
        let m = win::GetModuleHandleW(win::wide("HavokScript_FinalRelease.dll").as_ptr());
        if m.is_null() {
            return None;
        }
        let get = |name: &[u8]| {
            let p = win::GetProcAddress(m, name.as_ptr());
            (!p.is_null()).then_some(p)
        };
        Some(Hks {
            push_closure: std::mem::transmute(get(b"?hks_pushnamedcclosure@@YAXPEAUlua_State@@P6AH0@ZHPEBDH@Z\0")?),
            set_field: std::mem::transmute(get(b"?lua_setfield@@YAXPEAUlua_State@@HPEBD@Z\0")?),
            cpcall: std::mem::transmute(get(b"?lua_cpcall@@YAHPEAUlua_State@@P6AH0@ZPEAX@Z\0")?),
            set_top: std::mem::transmute(get(b"?lua_settop@@YAXPEAUlua_State@@H@Z\0")?),
            to_lstring: std::mem::transmute(get(b"?lua_tolstring@@YAPEBDPEAUlua_State@@HPEA_K@Z\0")?),
            to_integer: std::mem::transmute(get(b"?lua_tointeger@@YAHPEAUlua_State@@H@Z\0")?),
            push_integer: std::mem::transmute(get(b"?lua_pushinteger@@YAXPEAUlua_State@@H@Z\0")?),
            push_fstring: std::mem::transmute(get(b"?lua_pushfstring@@YAPEBDPEAUlua_State@@PEBDZZ\0")?),
        })
    })
    .as_ref()
}

const LUA_GLOBALSINDEX: i32 = -10002;

unsafe extern "C-unwind" fn lua_charger(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let p = (h.to_lstring)(l, 1, std::ptr::null_mut());
    let nom = if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
    let Some(&(_, text)) = EMBARQUES.iter().find(|(n, _)| n.eq_ignore_ascii_case(&nom)) else {
        let msg = format!("fichier embarqué inconnu : {nom}\0");
        (h.push_fstring)(l, b"%s\0".as_ptr() as *const c_char, msg.as_ptr() as *const c_char);
        return 1;
    };
    let Some(real) = crate::ui::real_loadbuffer() else {
        (h.push_fstring)(l, b"%s\0".as_ptr() as *const c_char, b"luaL_loadbuffer absent\0".as_ptr() as *const c_char);
        return 1;
    };
    let chunk = format!("@BetterGameDLLs\\{nom}.lua\0");
    // Fonction compilée, ou texte d'erreur : les deux restent sur la pile.
    real(l, text.as_ptr(), text.len(), chunk.as_ptr() as *const c_char);
    1
}

unsafe extern "C-unwind" fn lua_fin_route(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let a: [i32; 6] = std::array::from_fn(|i| (h.to_integer)(l, i as i32 + 1));
    match fin_route(a) {
        Some((depart, fin)) => {
            (h.push_integer)(l, fin);
            (h.push_integer)(l, depart);
            2
        }
        None => 0,
    }
}

unsafe extern "C-unwind" fn lua_ping_sound(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let name = (h.to_lstring)(l, 1, std::ptr::null_mut());
    if name.is_null() {
        crate::pings::stop();
    } else if crate::pol::actifs() {
        crate::pings::play(CStr::from_ptr(name).to_bytes(), (h.to_integer)(l, 2), (h.to_integer)(l, 3) != 0);
    }
    0
}

/// `Civ6Proxy_PingPref(key)` → the integer saved for this `ping_*` key, or nothing.
unsafe extern "C-unwind" fn lua_ping_pref(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let key = (h.to_lstring)(l, 1, std::ptr::null_mut());
    if key.is_null() {
        return 0;
    }
    match crate::pings::read_pref(&CStr::from_ptr(key).to_string_lossy()) {
        Some(v) => {
            (h.push_integer)(l, v);
            1
        }
        None => 0,
    }
}

/// `Civ6Proxy_PingPrefsSave(lines)`, lines `ping_*=integer` → 1, or nothing (error logged).
unsafe extern "C-unwind" fn lua_ping_prefs_save(l: *mut c_void) -> i32 {
    let Some(h) = hks() else { return 0 };
    let mut len = 0usize;
    let p = (h.to_lstring)(l, 1, &mut len);
    if p.is_null() {
        return 0;
    }
    match crate::pings::save_prefs(&String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, len))) {
        Ok(()) => {
            (h.push_integer)(l, 1);
            1
        }
        Err(e) => {
            log(&format!("pings : {e}"));
            0
        }
    }
}

unsafe extern "C-unwind" fn installer(l: *mut c_void) -> i32 {
    if let Some(h) = hks() {
        for (name, f) in [(&b"Civ6Proxy_Charger\0"[..], lua_charger as LuaCFn), (&b"Civ6Proxy_FinRoute\0"[..], lua_fin_route as LuaCFn),
                          (&b"Civ6Proxy_PingSound\0"[..], lua_ping_sound as LuaCFn),
                          (&b"Civ6Proxy_PingPref\0"[..], lua_ping_pref as LuaCFn),
                          (&b"Civ6Proxy_PingPrefsSave\0"[..], lua_ping_prefs_save as LuaCFn)] {
            (h.push_closure)(l, f, 0, name.as_ptr() as *const c_char, 0);
            (h.set_field)(l, LUA_GLOBALSINDEX, name.as_ptr() as *const c_char);
        }
    }
    0
}

static PUBLIE_LOG: AtomicBool = AtomicBool::new(false);

/// Pose les fonctions natives dans la table globale du contexte qui compile le script.
pub unsafe fn publier(l: *mut c_void) {
    let Some(h) = hks() else {
        if !PUBLIE_LOG.swap(true, Ordering::Relaxed) {
            log("mods : fonctions HavokScript introuvables, fichiers embarqués indisponibles");
        }
        return;
    };
    let r = (h.cpcall)(l, installer, std::ptr::null_mut());
    if r != 0 {
        (h.set_top)(l, -2);
    }
    if !PUBLIE_LOG.swap(true, Ordering::Relaxed) {
        log(&if r == 0 { "mods : fonctions natives posées (Civ6Proxy_Charger, Civ6Proxy_FinRoute)".to_string() } else { format!("mods : fonctions natives non posées ({r})") });
    }
}

// ---------------------------------------------------------------------------------------------
// Fin d'une route commerciale, lue dans GameCore.
//
// - `18038f6c0()` rend le gestionnaire de commerce (composant du jeu).
// - `180386480(gestionnaire + 0xc0, &origine, &destination)` cherche la route entre deux villes
//   (clés { 0, joueur, ville } de 12 octets) et rend sa fiche, ou 0 si elle n'est pas active. La
//   fiche porte le négociant en +0x8 (joueur, 16 bits) et +0xc (unité), et le tour de départ en
//   +0x4 : à la création (`1803913f0`), `180394510` y écrit le tour courant, et en +0x0 un numéro
//   d'ordre des routes. Premier essai en jeu (3 novembre 2026) : +0x20 valait -1.
// - `18038f720(gestionnaire, départ)` rend la fin de la durée minimale : départ +
//   ⌊TRADE_ROUTE_TURN_DURATION_BASE × CostMultiplier / 100⌋ + ⌊TradeRouteMinimumEndTurnChange de
//   l'ère courante (Eras_XP2) × CostMultiplier / 100⌋, au moins départ + 1 (mods_ui/README.md).
// Lecture seule, depuis le thread de l'interface : les mêmes fonctions que le jeu, sans rien écrire.

struct Site {
    address: usize,
    expected: [u8; 10],
}

const TRADE_MANAGER: Site = Site { address: 0x1_8038_f6c0, expected: [0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x8b, 0x1d, 0x44, 0x59] };
const FIND_ROUTE: Site = Site { address: 0x1_8038_6480, expected: [0x48, 0x89, 0x5c, 0x24, 0x10, 0x57, 0x48, 0x83, 0xec, 0x60] };
const ROUTE_END: Site = Site { address: 0x1_8038_f720, expected: [0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x74, 0x24, 0x10] };

static GAMECORE: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
struct CityKey {
    zero: u32,
    player: i32,
    id: i32,
}

/// Tour de départ de la route et fin de sa durée minimale ; `a` = joueur et ville d'origine, de
/// destination, joueur et unité du négociant. None si GameCore n'est pas celui attendu, ou si la route n'est pas celle du négociant.
unsafe fn fin_route(a: [i32; 6]) -> Option<(i32, i32)> {
    let base = GAMECORE.load(Ordering::Relaxed);
    if base == 0 {
        return None;
    }
    let at = |s: &Site| base + crate::patch::rva(s.address as u64);
    let manager: unsafe extern "system" fn() -> usize = std::mem::transmute(at(&TRADE_MANAGER));
    let find: unsafe extern "system" fn(usize, *const CityKey, *const CityKey) -> usize = std::mem::transmute(at(&FIND_ROUTE));
    let end: unsafe extern "system" fn(usize, i32) -> i32 = std::mem::transmute(at(&ROUTE_END));
    // Les premiers appels de chaque partie vont au journal, pour vérifier la lecture en jeu.
    let n = APPELS_ROUTE.fetch_add(1, Ordering::Relaxed);
    let trace = |quoi: String| {
        if n < MAX_TRACES_ROUTE {
            log(&format!("mods : fin de route {a:?} : {quoi}"));
        }
    };
    let mgr = manager();
    if mgr == 0 {
        trace("pas de gestionnaire de commerce".into());
        return None;
    }
    let origine = CityKey { zero: 0, player: a[0], id: a[1] };
    let destination = CityKey { zero: 0, player: a[2], id: a[3] };
    let route = find(mgr + 0xc0, &origine, &destination);
    if route == 0 {
        trace(format!("route introuvable (gestionnaire {mgr:#x})"));
        return None;
    }
    let (joueur, unite, depart) = (*((route + 0x8) as *const i16), *((route + 0xc) as *const i32), *((route + 0x4) as *const i32));
    if joueur as i32 != a[4] || unite != a[5] || depart < 0 {
        let octets = std::slice::from_raw_parts(route as *const u8, 0x40);
        trace(format!("fiche {route:#x} d'un autre négociant ({joueur}, {unite}), départ {depart}, octets {octets:02x?}"));
        return None;
    }
    let fin = end(mgr, depart);
    trace(format!("départ {depart}, fin {fin}"));
    Some((depart, fin))
}

static APPELS_ROUTE: AtomicUsize = AtomicUsize::new(0);
const MAX_TRACES_ROUTE: usize = 30;

pub unsafe fn on_gamecore_loaded(base: usize) {
    if !on(&ROUTES) {
        return;
    }
    for s in [&TRADE_MANAGER, &FIND_ROUTE, &ROUTE_END] {
        let at = base + crate::patch::rva(s.address as u64);
        let have = crate::patch::as_known(s.address as u64, std::slice::from_raw_parts(at as *const u8, s.expected.len()));
        if have != s.expected {
            log(&format!("mods : octets inattendus en {:#x} ({have:02x?}), pas de tours des routes commerciales", s.address));
            return;
        }
    }
    GAMECORE.store(base, Ordering::Relaxed);
    log("mods : fin des routes commerciales lue dans GameCore (18038f6c0, 180386480, 18038f720)");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bsm_texte::{SPECTATEUR_UI_BLOC, SPECTATEUR_UI_PAUSE, SPEC_LAST_ID};

    const GAME: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI";

    fn read(path: String) -> Option<Vec<u8>> {
        let r = std::fs::read(&path).ok();
        if r.is_none() {
            eprintln!("absent, test sauté : {path}");
        }
        r
    }

    #[test]
    fn textes_lus() {
        let t = textes();
        assert!(t.len() > 500, "{}", t.len());
        assert_eq!(t.get(&("LOC_HUD_REPORTS_TAB_DEALS", "en_US")), Some(&"Deals"));
        assert!(t.contains_key(&("LOC_TOPPANEL_FOOD_TOOLTIP_HEADER", "fr_FR")));
    }

    #[test]
    fn xml_des_rapports_traduit() {
        let fr = traduire_xml(RAPPORTS_XML, "fr_FR");
        let en = traduire_xml(RAPPORTS_XML, "en_US");
        // Aucune clé du mod ne reste ; les clés du jeu, elles, restent.
        for (k, _) in textes().keys() {
            assert!(!fr.contains(&format!("\"{k}\"")), "{k} non traduit");
        }
        assert!(en.contains("\"LOC_HUD_REPORTS_") || en.contains("\"LOC_"), "plus aucune clé du jeu ?");
        assert!(fr.len() > 100_000 && en.len() > 100_000);
        assert_eq!(traduire_xml(r#"<A String="LOC_X_INCONNUE" B="LOC_HUD_REPORTS_TAB_DEALS"/>"#, "en_US"), r#"<A String="LOC_X_INCONNUE" B="Deals"/>"#);
        assert_eq!(xml_escape(r#"a<b>&"c""#), "a&lt;b&gt;&amp;&quot;c&quot;");
    }

    #[test]
    fn notifications_du_jeu() {
        let Some(src) = read(format!(r"{GAME}\Base\Assets\UI\Panels\NotificationPanel.lua")) else { return };
        let out = patch_notifications(&src).unwrap();
        let joker = find(&out, "include(\"NotificationPanel_\", true);")[0];
        let bloc = find(&out, "BetterGameDLLs (src/mods/notifications.lua)")[0];
        let init = out.len() - find(&out, "Initialize();").iter().map(|&i| out.len() - i).min().unwrap();
        assert!(joker < bloc && bloc < init);
        assert!(patch_notifications(b"x = 1").is_err());
    }

    #[test]
    fn politiques_du_jeu() {
        let Some(src) = read(format!(r"{GAME}\Base\Assets\UI\Screens\GovernmentScreen.lua")) else { return };
        let out = String::from_utf8(patch_politiques(&src).unwrap()).unwrap();
        assert!(out.starts_with(POL_ENTETE));
        assert!(out.contains("BGD_ChargerRMA()") && !out.contains("cardName .. \"[NEWLINE][NEWLINE]\" .. policy.Description);"));
        let Some(xml) = read(format!(r"{GAME}\Base\Assets\UI\Screens\GovernmentScreen.xml")) else { return };
        let out = String::from_utf8(patch_xml_politiques(&xml).unwrap()).unwrap();
        let (icon, effet) = (out.find("ID=\"NewIcon\"").unwrap(), out.find("ID=\"EffectContainer\"").unwrap());
        assert!(icon < effet && effet < out.find("</Drag>").unwrap());
        assert!(patch_xml_politiques(out.as_bytes()).is_err());
    }

    #[test]
    fn bandeau_du_jeu() {
        let Some(xml) = read(format!(r"{GAME}\Base\Assets\UI\TopPanel.xml")) else { return };
        let out = String::from_utf8(patch_xml_bandeau(&xml).unwrap()).unwrap();
        assert!(out.find("BGD_TooltipType_TopPanel_Food").unwrap() < out.rfind("</Context>").unwrap());
        assert!(patch_xml_bandeau(out.as_bytes()).is_err());
    }

    #[test]
    fn choix_des_routes() {
        set_routes(true);
        for chunk in [r"C:\x\Base\Assets\UI\Choosers\TradeRouteChooser.lua", "ui/replacements/compatibility/traderoutechooser.lua"] {
            let Some(Ok((out, _))) = ajouter(chunk, b"Initialize();", false) else { panic!("{chunk} : pas de bloc") };
            let out = String::from_utf8(out).unwrap();
            assert!(out.starts_with("Initialize();\r\n") && out.ends_with(include_str!("mods/routes_choix.lua")));
            assert!(out.contains("LOC_BGD_ROUTE_OR_DESTINATION = {"));
            assert!(matches!(ajouter(chunk, out.as_bytes(), false), Some(Err(_))), "pas deux fois");
        }
        assert!(ajouter("TradeOverview.lua", b"x", false).is_none());
    }

    /// Le bloc est ajouté au fichier du jeu comme à celui de BSM, après leur Initialize(), une fois.
    #[test]
    fn ressources_equipe() {
        set_ressources_equipe(true);
        const BSM: &str = r"C:\Program Files (x86)\Steam\steamapps\workshop\content\289070\1916397407\UI\WorldViewIconsManager.lua";
        for path in [format!(r"{GAME}\Base\Assets\UI\WorldViewIconsManager.lua"), BSM.to_string()] {
            let Some(src) = read(path.clone()) else { continue };
            // Les fonctions globales dont le bloc se sert.
            for f in ["GetNonEmptyAt(", "GetPlotIndex(", "GetInstanceAt(", "SetResourceIcon(", "UnloadResourceIconAt(", "ChangeToMidFog(", "ChangeToVisible(", "Rebuild("] {
                assert!(has(&src, &format!("function {f}")), "{path} : {f}");
            }
            let Some(Ok((out, _))) = ajouter(&path, &src, false) else { panic!("{path} : pas de bloc") };
            let t = String::from_utf8_lossy(&out);
            assert!(t.ends_with(RESSOURCES_EQUIPE_LUA));
            assert!(t.rfind("Initialize();").unwrap() < t.find("BetterGameDLLs (src/mods/ressources_equipe.lua)").unwrap());
            assert!(matches!(ajouter(&path, &out, false), Some(Err(_))), "pas deux fois");
        }
        // Le fichier du mod n'est pas celui du jeu ; sans sa marque, il n'est pas neutralisé.
        assert!(ajouter("WorldViewIconsManager_STR.lua", b"x", false).is_none());
        assert!(remplacer("WorldViewIconsManager_STR.lua", b"x").is_none());
        set_ressources_equipe(false);
        assert!(ajouter("WorldViewIconsManager.lua", b"x", false).is_none());
        assert!(remplacer("WorldViewIconsManager_STR.lua", b"m_TeamVisibleResources").is_none());
        set_ressources_equipe(true);
    }

    #[test]
    fn drapeaux_regles() {
        let out = String::from_utf8(patch_drapeaux(b"x = 1", true, false)).unwrap();
        assert!(out.starts_with("x = 1\r\nlocal BGD_Charges, BGD_Routes = true, false;\r\n"));
    }

    #[test]
    fn mods_neutralises() {
        set_rapports(true);
        set_bandeau(true);
        set_notifications(true);
        set_charges(true);
        let w = r"C:\Program Files (x86)\Steam\steamapps\workshop\content\289070";
        let cas = [
            (format!(r"{w}\1312585482\ReportScreen.lua"), "Better Report Screen du proxy (fichier du mod neutralisé)"),
            (format!(r"{w}\1312585482\RealModifierAnalysis.lua"), "Real Modifier Analysis du mod neutralisé"),
            (format!(r"{w}\1312585482\RLL\ReportsListLoader.lua"), "ReportsList Loader neutralisé, liste du proxy"),
            (format!(r"{w}\2997927787\TPE\UI\TopPanelExtension.lua"), "TopPanel Extension Pro neutralisé"),
            (format!(r"{w}\2997927787\TPE\UI\TopPanel_TT.lua"), "infobulles de TopPanel Extension Pro neutralisé"),
            (format!(r"{w}\3063966792\NotificationPanel_QuickClear.lua"), "NotificationClear neutralisé"),
            (format!(r"{w}\2409116842\UnitFlagManager_BuilderCharges.lua"), "Better Builder Charges Tracking neutralisé"),
            (format!(r"{w}\3139749709\STR\UI\WorldViewIconsManager_STR.lua"), "Team Resource Visibility Sharing neutralisé"),
        ];
        for (path, quoi) in cas {
            let Some(src) = read(path.clone()) else { continue };
            let (_, w) = remplacer(&path, &src).unwrap().unwrap();
            assert_eq!(w, quoi, "{path}");
        }
        // Notre propre RMA, chargé par Civ6Proxy_Charger, n'est jamais neutralisé (il porte la marque).
        assert!(remplacer("RealModifierAnalysis.lua", EMBARQUES[2].1).is_none());
        // Fichiers du jeu sans le mod : rien à neutraliser.
        assert!(remplacer(r"C:\x\NotificationPanel_Expansion2.lua", b"x").is_none());
    }

    /// Les octets que `on_gamecore_loaded` vérifie, lus dans le GameCore d'origine.
    #[test]
    fn sites_de_commerce() {
        let Some(d) = read(crate::patch::test_gamecore()) else { return };
        let u32_at = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) as usize;
        let pe = u32_at(0x3c);
        let count = u16::from_le_bytes([d[pe + 6], d[pe + 7]]) as usize;
        let first = pe + 24 + u16::from_le_bytes([d[pe + 20], d[pe + 21]]) as usize;
        let offset = |rva: usize| {
            (0..count).map(|i| first + 40 * i).find_map(|s| {
                let (va, raw, ptr) = (u32_at(s + 12), u32_at(s + 16), u32_at(s + 20));
                (va <= rva && rva < va + raw).then(|| rva - va + ptr)
            })
        };
        for s in [&TRADE_MANAGER, &FIND_ROUTE, &ROUTE_END] {
            let o = offset(crate::patch::rva(s.address as u64)).unwrap();
            assert_eq!(crate::patch::as_known(s.address as u64, &d[o..o + s.expected.len()]), s.expected, "{:#x}", s.address);
        }
    }

    #[test]
    fn embarques_complets() {
        for (nom, text) in EMBARQUES {
            assert!(!text.is_empty(), "{nom}");
            assert!(std::str::from_utf8(text).is_ok(), "{nom}");
        }
        let lua = String::from_utf8_lossy(RAPPORTS_LUA);
        // Chaque page incluse est embarquée, et plus aucun include de page ne reste.
        for page in lua.split("BGD_Inclure(\"").skip(1).map(|s| s.split('"').next().unwrap()) {
            assert!(EMBARQUES.iter().any(|(n, _)| *n == page), "{page}");
        }
        assert!(!lua.contains("include(\"BRSPage_") && !lua.contains("GlobalParameters.BRS_"));
    }
    /// SPEC_LAST_ID : gardé dans l'interface seulement.
    #[test]
    fn spectateur_dernier_observe() {
        let src = b"UIEvents = ExposedMembers.LuaEvents;\r\nif ( Game:GetProperty(\"SPEC_LAST_ID\") ~= nil) then\r\n\tspecid = Game:GetProperty(\"SPEC_LAST_ID\")\r\nend";
        let out = patch_spectateur_ui(src).unwrap();
        let t = String::from_utf8(out.clone()).unwrap();
        assert!(t.starts_with(SPECTATEUR_UI_BLOC) && !t.contains(SPEC_LAST_ID));
        assert!(t.ends_with(SPECTATEUR_UI_PAUSE), "tour repassé après une pause");
        assert!(t.contains("if ( BGD_SpecDernier ~= nil) then") && t.contains("specid = BGD_SpecDernier\r\nend"));
        assert!(patch_spectateur_ui(&out).is_err(), "pas deux fois");
        assert!(patch_spectateur_ui(b"-- x").is_err());
        const BSM: &str = r"C:\Program Files (x86)\Steam\steamapps\workshop\content\289070\1916397407";
        if let Some(src) = read(format!(r"{BSM}\UI\Spectator_UI.lua")) {
            let out = patch_spectateur_ui(&src).unwrap();
            assert!(find(&out, SPEC_LAST_ID).is_empty());
            assert_eq!(find(&out, "BGD_SpecDernier = ").len(), 2, "déclaration et écouteur");
        }
    }

    /// Data/Spectator.lua de BSM : seule l'écriture de SPEC_LAST_ID est retirée.
    #[test]
    fn spectateur_data_sans_spec_last_id() {
        let ecrit = |t: &str| t.lines().any(|l| !l.trim_start().starts_with("--") && l.contains("SetProperty(\"SPEC_LAST_ID\""));
        let src = b"\t\tend\r\n\t\tGame:SetProperty(\"SPEC_LAST_ID\",id)\r\n\tend\r\n\tGame:SetProperty(\"SPEC_LAST_ID\",id)\r\n";
        let out = patch_spectateur_data(src).unwrap();
        let t = String::from_utf8(out.clone()).unwrap();
        assert!(!ecrit(&t));
        assert_eq!(t.lines().count(), 4, "numéros de ligne inchangés");
        assert_eq!(patch_spectateur_data(&out).unwrap_err(), "déjà corrigé");
        assert!(patch_spectateur_data(b"-- x").is_err());
        const BSM: &str = r"C:\Program Files (x86)\Steam\steamapps\workshop\content\289070\1916397407";
        assert!(dans_bsm(&format!(r"{BSM}\Data\Spectator.lua")));
        assert!(!dans_bsm(r"C:\x\Base\Assets\UI\Spectator.lua"));
        // Sans les correctifs POL, rien n'est touché.
        for f in [r"Data\Spectator.lua", r"UI\Spectator_UI.lua"] {
            assert!(remplacer(&format!(r"{BSM}\{f}"), b"-- x").is_none(), "{f} touché sans POL");
        }
        if let Some(src) = read(format!(r"{BSM}\Data\Spectator.lua")) {
            let out = patch_spectateur_data(&src).unwrap();
            let (avant, apres) = (String::from_utf8_lossy(&src), String::from_utf8_lossy(&out));
            assert!(ecrit(&avant) && !ecrit(&apres));
            assert_eq!(find(&out, "-- BGE : SPEC_LAST_ID").len(), 2);
            assert_eq!(avant.lines().count(), apres.lines().count());
        }
    }
}
