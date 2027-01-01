//! Correctifs d'interface sous macOS, le pendant de `ui` (proxy/src/ui.rs) sous Windows : mêmes
//! textes (proxy/src/ui_texte.rs), posés par l'accroche de `luaL_loadbuffer` (macos_lua.rs) et de
//! la lecture XML (macos_xml.rs). Les natives macOS ne rendent qu'une chaîne (macos_options.rs dit
//! pourquoi) : une cale Lua devant chaque bloc rend les fonctions qu'il attend.
//!
//! Réglages lus dans `rollover_proxy.cfg`, comme sous Windows (dernière occurrence) :
//! - `ui_avancement=on|off` (on) : « x/y (+z) » à droite de la technologie et du dogme en cours
//!   (WorldTracker.lua, WorldTrackerResearch.xml, WorldTrackerCivic.xml). L'excédent « (+z) » est
//!   lu dans GameCore par l'export `BgdExcedent` du proxy (proxy/src/avancement_mac.rs), par la
//!   native `Civ6Proxy_MacExcedent(joueur, quoi)` ; sans lui, « x/y » seul.
//! - les correctifs en texte seul de Windows (FIXES, pause, épingles, espions, merveilles, écran
//!   d'accord, bannières, formations, équipes), avec les mêmes réglages et les mêmes défauts ;
//! - `ui_rendements=on|off` (on) : `ui_rendements.lua` à la fin de TopPanel.lua, le bandeau
//!   redessine ses rendements après un gouverneur ou un personnage illustre, dont
//!   proxy/src/rendements_empire_mac.rs refait les instantanés ;
//! - `ui_reduction_quartiers` et `ui_debordement` (on) : badge des quartiers et production en
//!   réserve, lus dans GameCore par `BgdCoutQuartier` et `BgdDebordement` (avancement_mac.rs).

use super::journal::log;
use super::options::{argument_n, lire, publier, rendre, LuaCFn};
use super::salon::PROXY;
use super::ui_texte;
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// Réglage `cle=on|off` de rollover_proxy.cfg (dernière occurrence), `defaut` sans lui.
pub(crate) fn reglage(cfg: &str, cle: &str, defaut: bool) -> bool {
    cfg.lines()
        .filter_map(|l| l.trim().split_once('='))
        .filter(|(k, _)| k.trim() == cle)
        .last()
        .map_or(defaut, |(_, v)| match v.trim() {
            "on" => true,
            "off" => false,
            _ => defaut,
        })
}

fn active(cle: &str, defaut: bool) -> bool {
    lire().map_or(defaut, |cfg| reglage(&cfg, cle, defaut))
}

/// Une fonction exportée par le proxy de GameCore, None sans lui.
pub(crate) unsafe fn export(nom: &str) -> Option<usize> {
    let h = PROXY.load(Ordering::Relaxed) as *mut c_void;
    if h.is_null() {
        return None;
    }
    let c = CString::new(nom).ok()?;
    let p = dlsym(h, c.as_ptr());
    (!p.is_null()).then_some(p as usize)
}

// ---------------------------------------------------------------------------------------------
// Avancement de la technologie et du dogme en cours.

const SCRIPT_AVANCEMENT: &str = "worldtracker.lua";

const CALE_AVANCEMENT: &str = r#"
-- macOS : natives à une seule chaîne (startup_proxy/src/macos_ui.rs).
if Civ6Proxy_MacExcedent ~= nil and BGD_Excedent == nil then
	BGD_Excedent = function(joueur, quoi)
		local s = Civ6Proxy_MacExcedent(string.format("%.0f", tonumber(joueur) or -1), string.format("%.0f", tonumber(quoi) or 0));
		if s == nil or s == "" then return nil; end
		return tonumber(s);
	end
end
"#;

/// `Civ6Proxy_MacExcedent(joueur, quoi)` : l'excédent en points, ou "" si rien n'est lisible.
unsafe extern "C-unwind" fn mac_excedent(l: *mut c_void) -> c_int {
    let (joueur, quoi) = (argument_n(l, 1), argument_n(l, 2));
    let (joueur, quoi) = (joueur.trim().parse::<i32>().unwrap_or(-1), quoi.trim().parse::<i32>().unwrap_or(0));
    let mut v = 0f64;
    let lu = export("BgdExcedent")
        .map(|f| std::mem::transmute::<usize, unsafe extern "C" fn(i32, i32, *mut f64) -> i32>(f)(joueur, quoi, &mut v) == 1)
        .unwrap_or(false);
    rendre(l, &if lu && v.is_finite() { format!("{v}") } else { String::new() })
}

const NATIVES_AVANCEMENT: [(LuaCFn, &str); 1] = [(mac_excedent, "Civ6Proxy_MacExcedent\0")];

/// Un export du proxy de forme `(i32, i32, *mut f64) -> 1|0`, rendu en texte ("" si rien).
unsafe fn lecture(nom: &str, l: *mut c_void) -> c_int {
    let (a, b) = (argument_n(l, 1), argument_n(l, 2));
    let (a, b) = (a.trim().parse::<i32>().unwrap_or(-1), b.trim().parse::<i32>().unwrap_or(-1));
    let mut v = 0f64;
    let lu = export(nom)
        .map(|f| std::mem::transmute::<usize, unsafe extern "C" fn(i32, i32, *mut f64) -> i32>(f)(a, b, &mut v) == 1)
        .unwrap_or(false);
    rendre(l, &if lu && v.is_finite() { format!("{v}") } else { String::new() })
}

// ---------------------------------------------------------------------------------------------
// Badge des quartiers en réduction (ProductionPanel.lua) : coût enregistré lu dans GameCore.

const CALE_QUARTIERS: &str = r#"
-- macOS : natives à une seule chaîne (startup_proxy/src/macos_ui.rs).
if Civ6Proxy_MacCoutQuartier ~= nil and BGD_CoutQuartier == nil then
	BGD_CoutQuartier = function(joueur, index)
		local s = Civ6Proxy_MacCoutQuartier(string.format("%.0f", tonumber(joueur) or -1), string.format("%.0f", tonumber(index) or -1));
		if s == nil or s == "" then return nil; end
		return tonumber(s);
	end
end
"#;

/// `Civ6Proxy_MacCoutQuartier(joueur, index)` : le coût, ou "".
unsafe extern "C-unwind" fn mac_cout_quartier(l: *mut c_void) -> c_int {
    lecture("BgdCoutQuartier", l)
}

const NATIVES_QUARTIERS: [(LuaCFn, &str); 1] = [(mac_cout_quartier, "Civ6Proxy_MacCoutQuartier\0")];

// ---------------------------------------------------------------------------------------------
// Production en réserve (CityPanel, bannières, ProductionPanel) : lue dans la file de la ville.

const CALE_DEBORDEMENT: &str = r#"
-- macOS : natives à une seule chaîne (startup_proxy/src/macos_ui.rs).
if Civ6Proxy_MacDebordement ~= nil and BGD_Debordement == nil then
	BGD_Debordement = function(joueur, ville)
		local s = Civ6Proxy_MacDebordement(string.format("%.0f", tonumber(joueur) or -1), string.format("%.0f", tonumber(ville) or -1));
		if s == nil or s == "" then return nil; end
		return tonumber(s);
	end
end
"#;

/// `Civ6Proxy_MacDebordement(joueur, ville)` : les points en réserve, ou "".
unsafe extern "C-unwind" fn mac_debordement(l: *mut c_void) -> c_int {
    lecture("BgdDebordement", l)
}

const NATIVES_DEBORDEMENT: [(LuaCFn, &str); 1] = [(mac_debordement, "Civ6Proxy_MacDebordement\0")];

/// Les natives de lecture posées pour le script en cours.
#[derive(Clone, Copy, Default)]
struct Lectures {
    quartiers: bool,
    debordement: bool,
}

/// Bloc de la production en réserve, précédé de sa cale ; seulement avec la native (sans elle, le
/// bloc ne ferait rien, comme sous Windows).
fn debordement(lu: Lectures, blocs: &mut Vec<&'static str>, notes: &mut Vec<String>, ou: &str) {
    if lu.debordement {
        blocs.push(CALE_DEBORDEMENT);
        blocs.push(ui_texte::DEBORDEMENT_BLOCK);
        notes.push(format!("production en réserve{ou}"));
    }
}

/// Pose la native du coût des quartiers ; vrai si le bloc peut lire GameCore.
unsafe fn publier_quartiers(l: *mut c_void) -> bool {
    export("BgdCoutQuartier").is_some() && publier(l, &NATIVES_QUARTIERS)
}

/// WorldTracker.lua suivi de la cale et de `ui_avancement.lua`.
unsafe fn avancement(l: *mut c_void, src: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    let texte = ui_texte::patch_avancement(src)?;
    let excedent = export("BgdExcedent").is_some() && publier(l, &NATIVES_AVANCEMENT);
    if !excedent {
        log("ui : excédent de science et de culture non lu (proxy de GameCore ou native absents) : « x/y » seul");
    }
    // La cale avant le bloc, après l'original.
    let n = src.len();
    let mut out = texte[..n].to_vec();
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(CALE_AVANCEMENT.as_bytes());
    out.extend_from_slice(&texte[n..]);
    Ok((out, "ui : avancement de la technologie et du dogme en cours"))
}

// ---------------------------------------------------------------------------------------------
// Correctifs en texte seul (proxy/src/ui_texte.rs), les mêmes que sous Windows.

/// CityBannerInstances.xml a reçu les calques des boutons : CityBannerManager.lua peut les déplacer.
static CALQUES: AtomicBool = AtomicBool::new(false);

/// Correctif simple : `quoi` si appliqué, None (journalisé) sinon.
fn appliquer(nom: &str, r: Result<Vec<u8>, String>, quoi: &str, notes: &mut Vec<String>) -> Option<Vec<u8>> {
    match r {
        Ok(t) => {
            notes.push(quoi.into());
            Some(t)
        }
        Err(e) => {
            log(&format!("ui : {nom} : « {quoi} » laissé tel quel : {e}"));
            None
        }
    }
}

/// DiplomacyDealView.lua : bouton d'or, quantités, luxes, pas d'accord vers un humain pendant le
/// passage de tour (`patch_accord_fin`, porte lue par `Civ6RolloverProxy_FinAuto` de la cale du
/// départ).
fn accords(cfg: &str, src: &[u8], notes: &mut Vec<String>) -> Option<Vec<u8>> {
    const NOM: &str = "DiplomacyDealView.lua";
    let mut t = appliquer(NOM, ui_texte::patch_accord_or(src), "bouton d'or disponible réactivé", notes);
    if reglage(cfg, "ui_accord_quantites", true) {
        t = appliquer(NOM, ui_texte::patch_accord_quantites(t.as_deref().unwrap_or(src)), "Maj+clic et Ctrl+clic sur les ressources, l'or et la faveur", notes).or(t);
    }
    if reglage(cfg, "ui_accord_luxes", true) {
        t = appliquer(NOM, ui_texte::patch_accord_luxes(t.as_deref().unwrap_or(src)), "luxes non échangeables grisés", notes).or(t);
    }
    // Pas d'accord vers un humain pendant le passage de tour ; la porte de la fin de tour
    // automatique arrive par la cale du départ (Civ6RolloverProxy_FinAuto, natives posées par `lua`).
    if let Some(mut f) = appliquer(NOM, ui_texte::patch_accord_fin(t.as_deref().unwrap_or(src)), "pas d'accord vers un humain pendant le passage de tour", notes) {
        f.extend_from_slice(b"\r\n");
        f.extend_from_slice(super::depart::cale().as_bytes());
        t = Some(f);
    }
    if reglage(cfg, "ui_diag_accords", false) {
        notes.push("diagnostic des accords".into());
        t = Some(ui_texte::patch_diag_accords(t.as_deref().unwrap_or(src)));
    }
    t
}

/// CityBannerManager.lua : boutons au-dessus des bannières (si les calques sont là), recentrage,
/// clic droit sur la production, alerte de logement.
fn bannieres(cfg: &str, src: &[u8], lu: Lectures, notes: &mut Vec<String>) -> Option<Vec<u8>> {
    let voulu = reglage(cfg, "ui_boutons", true);
    let boutons = voulu && CALQUES.load(Ordering::Relaxed);
    if voulu && !boutons {
        log("ui : calques absents de CityBannerInstances.xml, boutons laissés dans les bannières");
    }
    let recentrage = reglage(cfg, "ui_recentrage", false);
    let (t, n) = ui_texte::patch_lua(src, boutons, recentrage);
    for x in &n {
        log(&format!("ui : CityBannerManager.lua : {x}"));
    }
    if t.is_some() {
        notes.push(format!("boutons {}, recentrage {}", if boutons { "au-dessus" } else { "inchangés" }, if recentrage { "gardé" } else { "retiré" }));
    }
    let mut blocs: Vec<&str> = Vec::new();
    if reglage(cfg, "ui_banniere_annuler", true) {
        blocs.push(ui_texte::ANNULER_BLOCK);
        notes.push("clic droit sur la production du bandeau : retrait".into());
    }
    debordement(lu, &mut blocs, notes, " sur le bandeau");
    if reglage(cfg, "ui_logement", true) {
        blocs.push(ui_texte::LOGEMENT_BLOCK);
        notes.push("alerte de logement sur le bandeau".into());
    }
    if blocs.is_empty() {
        return t;
    }
    Some(ui_texte::append_blocks(t.as_deref().unwrap_or(src), &blocs))
}

/// ProductionPanel.lua après `patch_production_panel` : badge des quartiers en réduction (coût lu
/// dans GameCore, celui du cache sans le proxy) et formation la plus haute sur le bouton principal.
fn production(cfg: &str, src: &[u8], lu: Lectures, notes: &mut Vec<String>) -> Option<Vec<u8>> {
    let quartiers = lu.quartiers;
    let mut blocs: Vec<&str> = Vec::new();
    if reglage(cfg, "ui_reduction_quartiers", true) {
        if quartiers {
            blocs.push(CALE_QUARTIERS);
        }
        blocs.push(ui_texte::QUARTIERS_BLOCK);
        notes.push(if quartiers { "badge des quartiers en réduction (coût lu dans GameCore)" } else { "badge des quartiers en réduction (coût du cache)" }.into());
    }
    if reglage(cfg, "ui_formations", true) {
        blocs.push(ui_texte::FORMATIONS_BLOCK);
        notes.push("formation la plus haute sur le bouton principal".into());
    }
    debordement(lu, &mut blocs, notes, "");
    (!blocs.is_empty()).then(|| ui_texte::append_blocks(src, &blocs))
}

/// Les correctifs en texte seul pour ce script (nom en minuscules) : le texte et ce qui est fait.
/// `lu` : les natives de lecture de GameCore posées.
fn texte_seul(cfg: &str, nom: &str, src: &[u8], lu: Lectures) -> Option<(Vec<u8>, Vec<String>)> {
    let mut notes = Vec::new();
    let opti = reglage(cfg, "ui_epingles", true) && ui_texte::OPTIMIZED.contains(&nom);
    let touches = matches!(nom, ui_texte::TOUCHES_SCRIPT | "mappinpopup.lua")
        && reglage(cfg, "ui_epingles_touches", reglage(cfg, "ui_nouveautes", true));
    let raccourcis = touches && nom == ui_texte::TOUCHES_SCRIPT && !ui_texte::sets_input_handler(src);
    let t = if opti || raccourcis {
        if opti {
            notes.push("épingles allégées".into());
        }
        if raccourcis {
            notes.push("raccourcis des épingles (Maj+A, Maj+D, Maj+S)".into());
        }
        Some(ui_texte::patch_epingles(src, nom, opti, raccourcis, false))
    } else if reglage(cfg, "ui_espions", true) && nom == "espionagesupport.lua" {
        notes.push("taux de succès des espions avec l'évasion".into());
        Some(ui_texte::patch_espions(src))
    } else if reglage(cfg, "ui_merveilles", true) && nom == "productionhelper.lua" {
        notes.push("rattrapage des merveilles".into());
        Some(ui_texte::patch_merveilles(src))
    } else if reglage(cfg, "ui_rendements", true) && nom == "toppanel.lua" {
        // Instantanés refaits par proxy/src/rendements_empire_mac.rs ; sans lui, redessin sans effet.
        appliquer("TopPanel.lua", ui_texte::patch_top_panel(src), "rendements redessinés après gouverneur ou personnage illustre", &mut notes)
    } else if nom == "pausepanel.lua" {
        appliquer("PausePanel.lua", ui_texte::patch_pause(src), "fenêtre de pause mise en file une seule fois", &mut notes)
    } else if nom == "diplomacydealview.lua" {
        accords(cfg, src, &mut notes)
    } else if nom == "citybannermanager.lua" {
        bannieres(cfg, src, lu, &mut notes)
    } else if let Some((fichier, patch, quoi)) = ui_texte::FIXES.iter().find(|(f, _, _)| f.eq_ignore_ascii_case(nom)) {
        if nom == "mappinpopup.lua" {
            ui_texte::TOUCHES.store(touches, Ordering::Relaxed);
        }
        ui_texte::MESURE_MOUVEMENTS.store(reglage(cfg, "ui_mesure_mouvements", false), Ordering::Relaxed);
        let t = appliquer(fichier, patch(src), quoi, &mut notes);
        if nom == "productionpanel.lua" {
            production(cfg, t.as_deref().unwrap_or(src), lu, &mut notes).or(t)
        } else if nom == "citypanel.lua" && lu.debordement {
            let mut blocs = Vec::new();
            debordement(lu, &mut blocs, &mut notes, "");
            Some(ui_texte::append_blocks(t.as_deref().unwrap_or(src), &blocs))
        } else if nom == "diplomacyactionview.lua" {
            appliquer(fichier, ui_texte::patch_delegations(t.as_deref().unwrap_or(src)), ui_texte::DELEGATIONS_DONE, &mut notes).or(t)
        } else {
            t
        }
    } else {
        None
    };
    t.map(|t| (t, notes))
}

/// Nom d'un script déjà corrigé ailleurs (salon, départ) auquel s'ajoute un correctif de FIXES :
/// InGame.lua (raccourcis), ActionPanel.lua (touche Entrée), ChatPanel.lua (liste des joueurs).
const ENCHAINES: [&str; 3] = ["ingame.lua", "actionpanel.lua", "chatpanel.lua"];

// ---------------------------------------------------------------------------------------------
// Aiguillage.

/// Script Lua de l'interface (nom en minuscules) : le texte corrigé, une erreur, ou None.
pub unsafe fn lua(l: *mut c_void, nom: &str, src: &[u8]) -> Option<Result<(Vec<u8>, &'static str), String>> {
    let cfg = lire().unwrap_or_default();
    if nom == SCRIPT_AVANCEMENT && reglage(&cfg, "ui_avancement", true) {
        return Some(avancement(l, src));
    }
    if ENCHAINES.contains(&nom) {
        return None;
    }
    if nom == "diplomacydealview.lua" && !super::depart::publier_natives(l) {
        log("ui : DiplomacyDealView.lua : native du départ non posée, accords bloqués au minuteur écoulé seul");
    }
    let lu = Lectures {
        quartiers: nom == "productionpanel.lua" && reglage(&cfg, "ui_reduction_quartiers", true) && publier_quartiers(l),
        debordement: matches!(nom, "productionpanel.lua" | "citypanel.lua" | "citybannermanager.lua")
            && reglage(&cfg, "ui_debordement", true)
            && export("BgdDebordement").is_some()
            && publier(l, &NATIVES_DEBORDEMENT),
    };
    texte_seul(&cfg, nom, src, lu).map(|(t, notes)| {
        log(&format!("ui : {nom} : {}", notes.join(" ; ")));
        Ok((t, "ui : correctifs d'interface"))
    })
}

/// Dernière passe sur tout script compilé (nom en minuscules), corrigé ou non (`texte` None) :
/// le correctif de FIXES d'InGame.lua et d'ActionPanel.lua après celui du départ, les blocs des
/// reprises de mods (macos_mods.rs), puis les équipes absentes de `Teams` tolérées. Some si le texte change, avec ce qui est fait.
pub unsafe fn finir(l: *mut c_void, chunk: &str, nom: &str, src: &[u8], texte: Option<&[u8]>, entree_bandeau: bool) -> Option<(Vec<u8>, Vec<String>)> {
    let mut notes = Vec::new();
    let mut t: Option<Vec<u8>> = None;
    if ENCHAINES.contains(&nom) {
        if let Some((fichier, patch, quoi)) = ui_texte::FIXES.iter().find(|(f, _, _)| f.eq_ignore_ascii_case(nom)) {
            t = appliquer(fichier, patch(texte.unwrap_or(src)), quoi, &mut notes);
        }
    }
    // Signaux d'équipe (POL actifs) à la place des reprises de mods, comme sous Windows.
    if super::signaux::concerne(nom) && super::signaux::actifs() {
        t = Some(super::signaux::lua(l, nom, t.as_deref().or(texte).unwrap_or(src)));
        notes.push("signaux d’équipe (POL)".into());
    // Reprises de mods, étape 3 : nos blocs (drapeaux, notifications, bandeau, politiques…).
    } else if let Some((m, quoi)) = super::mods::ajouter(l, chunk, t.as_deref().or(texte).unwrap_or(src), entree_bandeau) {
        notes.push(quoi);
        t = Some(m);
    }
    if let Some(e) = ui_texte::patch_equipes(t.as_deref().or(texte).unwrap_or(src)) {
        notes.push("équipes absentes de Teams tolérées".into());
        t = Some(e);
    }
    t.map(|t| (t, notes))
}

/// Fichier XML de l'interface (nom en minuscules) : le texte corrigé et ce qui est fait, ou None.
pub fn xml(nom: &str, texte: &[u8]) -> Option<(Result<Vec<u8>, String>, &'static str)> {
    match nom {
        "worldtrackerresearch.xml" | "worldtrackercivic.xml" if active("ui_avancement", true) => {
            Some((ui_texte::patch_avancement_xml(texte), "ui"))
        }
        "genvfx.xml" if super::signaux::actifs() => Some((super::pings_texte::xml(texte), "signaux sur la carte")),
        "citybannerinstances.xml" => {
            CALQUES.store(false, Ordering::Relaxed);
            if !active("ui_boutons", true) {
                return None;
            }
            let r = ui_texte::patch_xml(texte);
            CALQUES.store(r.is_ok(), Ordering::Relaxed);
            Some((r, "ui"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raccourcis_epingles() {
        let patch = |cfg| texte_seul(cfg, "mappinmanager.lua", b"", Lectures { quartiers: false, debordement: false });
        assert!(patch("ui_epingles=off\nui_nouveautes=off").is_none());
        let (t, _) = patch("ui_epingles=off\nui_nouveautes=off\nui_epingles_touches=on").unwrap();
        assert!(t.ends_with(ui_texte::TOUCHES_BLOCK.as_bytes()));
    }

    #[test]
    fn delegations_of_teammates() {
        let src = b"local ms_bIsViewInitialized\nfunction OnOpenDiplomacyActionView(a) end\nfunction Close() end\nfunction OnDiplomacyStatement(a) end\n";
        let (t, notes) = texte_seul("", "diplomacyactionview.lua", src, Lectures::default()).unwrap();
        let t = String::from_utf8(t).unwrap();
        // Both fixes of the file, in the order of Windows.
        assert!(t.find("src/ui_diplomatie.lua").unwrap() < t.find("src/ui_delegations.lua").unwrap());
        assert_eq!(notes, [ui_texte::DIPLOMATIE_DONE, ui_texte::DELEGATIONS_DONE]);
        // An unknown version of the file: each fix for itself.
        let (t, notes) = texte_seul("", "diplomacyactionview.lua", b"\nfunction OnDiplomacyStatement(a) end\n", Lectures::default()).unwrap();
        assert!(String::from_utf8(t).unwrap().contains("src/ui_delegations.lua"));
        assert_eq!(notes, [ui_texte::DELEGATIONS_DONE]);
    }

    #[test]
    fn reglages() {
        assert!(reglage("", "ui_avancement", true));
        assert!(!reglage("ui_avancement=off\n", "ui_avancement", true));
        assert!(reglage("ui_avancement=off\r\nui_avancement = on \r\n", "ui_avancement", false));
        assert!(!reglage("ui_avancement_x=on\n", "ui_avancement", false));
        assert!(reglage("ui_avancement=peut-être\n", "ui_avancement", true));
    }

    #[test]
    fn cale_et_bloc() {
        let src = b"function UpdateResearchPanel() end\nfunction UpdateCivicsPanel() end\nm_researchInstance = 1 m_civicsInstance = 2";
        let texte = ui_texte::patch_avancement(src).unwrap();
        assert!(texte.starts_with(src));
        assert!(CALE_AVANCEMENT.contains("BGD_Excedent = function"));
    }

    /// NotificationPanel.lua only, not the NotificationPanel_ files it includes, nor another script;
    /// left alone without the functions the block needs.
    #[test]
    fn notifications_videes_en_entier() {
        let panel = b"local m_notifications = {};\nfunction ReleaseNotificationEntry( a, b, c )\nend\nfunction ClearNotifications()\nend\n";
        let patched = |nom: &str, src: &[u8]| texte_seul("", nom, src, Lectures::default()).map(|(t, _)| t);
        let new = patched("notificationpanel.lua", panel).unwrap();
        assert!(new.starts_with(panel) && new.ends_with(ui_texte::NOTIFICATIONS_VIDAGE_BLOCK.as_bytes()));
        assert!(patched("notificationpanel.lua", &new).is_none(), "pas deux fois");
        assert!(patched("notificationpanel.lua", b"function ClearNotifications() end").is_none());
        for autre in ["notificationpanel_expansion2.lua", "notificationpanel_babylon_heroes.lua", "mynotificationpanel.lua", "worldtracker.lua"] {
            assert!(patched(autre, panel).is_none(), "{autre}");
        }
    }

    /// Chaque correctif sur les fichiers du jeu Mac installé (ignoré sans le jeu) : appliqué, et
    /// le texte obtenu passe `luac -p` quand l'original le passe.
    #[test]
    fn fichiers_du_jeu() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let racine = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/Assets");
        if !racine.is_dir() {
            return;
        }
        let mut fichiers = Vec::new();
        let mut pile = vec![racine];
        while let Some(d) = pile.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    pile.push(p);
                } else {
                    fichiers.push(p);
                }
            }
        }
        let attendus = [
            "pausepanel.lua", "diplomacydealview.lua", "citybannermanager.lua", "espionagesupport.lua", "productionhelper.lua",
            "mappinmanager.lua", "mappinpopup.lua", "mappinlistpanel.lua", "diplomacyactionview.lua", "minimappanel.lua", "selectedunit.lua", "citystates.lua", "citypanel.lua",
            "unitflagmanager.lua", "productionpanel.lua", "greatpeoplepopup.lua", "civilopediapage_greatperson.lua",
            "notificationpanel.lua",
        ];
        let luac = std::process::Command::new("luac").arg("-v").output().is_ok();
        let compile = |t: &[u8]| {
            let f = std::env::temp_dir().join(format!("bge_ui_{}.lua", std::process::id()));
            std::fs::write(&f, t).unwrap();
            let ok = std::process::Command::new("luac").arg("-p").arg(&f).output().map(|o| o.status.success()).unwrap_or(true);
            let _ = std::fs::remove_file(&f);
            ok
        };
        let mut vus = std::collections::BTreeSet::new();
        CALQUES.store(true, Ordering::Relaxed);
        for p in &fichiers {
            let nom = p.file_name().unwrap().to_string_lossy().to_ascii_lowercase();
            if !attendus.contains(&nom.as_str()) {
                continue;
            }
            let src = std::fs::read(p).unwrap();
            let (t, notes) = texte_seul("", &nom, &src, Lectures { quartiers: true, debordement: true }).unwrap_or_else(|| panic!("{} : rien appliqué", p.display()));
            assert!(!notes.is_empty(), "{}", p.display());
            if nom == "diplomacydealview.lua" {
                let has = |m: &str| t.windows(m.len()).any(|w| w == m.as_bytes());
                assert!(has("ui_accord_fin.lua") && has("Civ6RolloverProxy_FinAuto = function"), "{} : porte des accords", p.display());
            }
            if luac && compile(&src) {
                assert!(compile(&t), "{} : ne compile plus ({notes:?})", p.display());
            }
            vus.insert(nom);
        }
        for a in attendus {
            assert!(vus.contains(a), "{a} absent du jeu");
        }
        // Les calques visent les cadres de Gathering Storm (le jeu de base ne les a pas).
        let xml = std::fs::read(fichiers.iter().find(|p| p.ends_with("DLC/Expansion2/UI/CityBanners/CityBannerInstances.xml")).unwrap()).unwrap();
        ui_texte::patch_xml(&xml).unwrap();
        for nom in ENCHAINES {
            let p = fichiers.iter().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(nom))).unwrap();
            let src = std::fs::read(p).unwrap();
            let (t, notes) = unsafe { finir(std::ptr::null_mut(), nom, nom, &src, Some(&src), false) }.unwrap();
            assert!(notes.len() >= 1, "{nom}");
            if luac && compile(&src) {
                assert!(compile(&t), "{nom} ne compile plus");
            }
        }
    }
}
