//! Évite la deuxième configuration des mods au lancement, dans les langues autres que l'anglais
//! (même réglage que `config_gardee`, qui pose ce module).
//!
//! Dans toute autre langue que l'anglais, le jeu configure deux fois ses mods au lancement
//! (adresses et champs du paquet : exe DX12 1.0.12.58 ; les champs bougent selon la version, de
//! 0x28 en 1.0.12.74, sauf `+0x238`) :
//!
//! - l'étape de configuration (`140243a50`) garde en `+0x238` de l'objet du cadre de mods le
//!   compteur de modifications de la base de localisation. S'il a changé au passage suivant, elle
//!   reconstruit tout, même pour la même liste de mods ;
//! - à l'arrivée au menu, `1400a2570` attend le paquet de contenu téléchargé (carrousel du menu,
//!   panthéon des défis) puis, si ses textes ne sont pas marqués chargés (`+0x311`), appelle
//!   `1400a2b80`, qui les écrit dans la base de localisation ;
//! - les textes anglais du paquet sont des `<Row>` déjà présents : refusés comme doublons, compteur
//!   inchangé. Ceux des autres langues sont des `<Replace>`, toujours acceptés : compteur changé,
//!   donc deuxième configuration.
//!
//! Le détour encadre ce seul appel de `1400a2b80`. Si le compteur valait celui de la dernière
//! configuration juste avant, seuls les textes du paquet ont changé : le module prévient le
//! dictionnaire des textes (`NotifyDatabaseUpdated`) puis range le nouveau compteur en `+0x238`,
//! comme le fait l'étape de configuration, qui rejoue elle-même `1400a2b80`. Sinon il ne touche à
//! rien et le jeu reconfigure comme avant.
//!
//! L'exe d'Epic (1.0.12.54), plus ancien, n'a pas ce paquet : ni l'attente à l'arrivée au menu, ni
//! `1400a2b80`, ni les chaînes `CarouselEntry` et `HallOfFameBadgeEarned`. Aux trois endroits où les
//! étapes de la 1.0.12.58 rejouent `1400a2b80` puis préviennent le dictionnaire, il ne fait que
//! prévenir le dictionnaire. Le module n'y a rien à encadrer (relevé dans
//! `analyses/epic/README.md`).

use crate::config_gardee::{loc_counter, FW_CONFIG_COUNTER, INVALID};
use crate::{exe, log, motifs, win};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Dans `1400a2570` : `cmp byte [rcx+310h],0 ; mov rbx,rcx ; jne ; add rcx,318h ; call ;
/// mov eax,[rbx+368h] ; cmp eax,1 ; jne ; cmp qword [rbx+280h],0 ; je ; cmp byte [rbx+311h],0 ;
/// jne ; mov rcx,rbx ; call 1400a2b80`. Les champs, ceux de la 1.0.12.58, bougent selon la version :
/// ils sont en jokers, et `champs_coherents` les compare à ceux de la cible.
const SIG_APPEL: &str = "80 B9 ?? ?? 00 00 00 48 8B D9 75 49 48 81 C1 ?? ?? 00 00 E8 ?? ?? ?? ?? 8B 83 ?? ?? 00 00 83 F8 01 75 3A 48 83 BB ?? ?? 00 00 00 74 30 80 BB ?? ?? 00 00 00 75 08 48 8B CB E8 ?? ?? ?? ??";
const APPEL: usize = 57;
/// Dans `SIG_APPEL`, les champs `+0x310`, `+0x280` (paquet) et `+0x311` (textes chargés).
const APPEL_PREMIER: usize = 2;
const APPEL_PAQUET: usize = 38;
const APPEL_DRAPEAU: usize = 47;
/// Début de `1400a2b80` : `push rbx ; sub rsp,20h ; mov rbx,rcx ; mov rcx,[rcx+280h] ;
/// test rcx,rcx ; jne ; mov al,1 ; add rsp,20h ; pop rbx ; ret ; call ; mov [rbx+311h],al` (champs
/// de la 1.0.12.58, en jokers eux aussi).
const SIG_TEXTES: &str = "40 53 48 83 EC 20 48 8B D9 48 8B 89 ?? ?? 00 00 48 85 C9 75 08 B0 01 48 83 C4 20 5B C3 E8 ?? ?? ?? ?? 88 83 ?? ?? 00 00";
/// Dans `SIG_TEXTES`, les champs `+0x280` et `+0x311`.
const TEXTES_PAQUET: usize = 12;
const TEXTES_DRAPEAU: usize = 36;
/// `mov rcx,[rip+cadre de mods] ; lea rdx,[rbp+..] ; call`. Plusieurs sites ont cette forme : on
/// garde celui qui appelle l'étape de configuration.
const SIG_CADRE: &str = "48 8B 0D ?? ?? ?? ?? 48 8D 95 ?? ?? ?? ?? E8 ?? ?? ?? ??";
const CADRE_APPEL: usize = 14;

const GET_DICTIONARY: &[u8] = b"?GetStringDictionary@Localization@@YAAEBVStringDictionary@1@XZ\0";
const NOTIFY: &[u8] = b"?NotifyDatabaseUpdated@StringDictionary@Localization@@QEBAXXZ\0";

type TextesFn = unsafe extern "system-unwind" fn(usize) -> u8;
type DictionaryFn = unsafe extern "system-unwind" fn() -> usize;
type NotifyFn = unsafe extern "system-unwind" fn(usize);

static ORIG: AtomicUsize = AtomicUsize::new(0);
/// Adresse de la globale qui pointe l'objet du cadre de mods.
static CADRE: AtomicUsize = AtomicUsize::new(0);
static DICTIONARY_FN: AtomicUsize = AtomicUsize::new(0);
static NOTIFY_FN: AtomicUsize = AtomicUsize::new(0);

/// Rien n'a touché aux textes depuis la dernière configuration ? `retenu` : le compteur gardé par
/// l'étape de configuration (`None` sans objet du cadre de mods) ; `avant` : celui de la base.
fn valide(retenu: Option<u32>, avant: Option<u32>) -> bool {
    avant.is_some_and(|a| a != INVALID) && retenu == avant
}

unsafe extern "system-unwind" fn textes_hook(this: usize) -> u8 {
    let fw: usize = exe::rd(CADRE.load(Ordering::Relaxed));
    let avant = loc_counter();
    let retenu = (fw != 0).then(|| exe::rd::<u32>(fw + FW_CONFIG_COUNTER));
    let orig: TextesFn = std::mem::transmute(ORIG.load(Ordering::Relaxed));
    let r = orig(this);
    let apres = loc_counter();
    if apres == avant {
        return r;
    }
    let hex = |v: Option<u32>| v.map_or("?".to_string(), |v| format!("{v:#x}"));
    if !valide(retenu, avant) || apres.is_none() {
        log(&format!(
            "configuration: menu texts loaded (localization {} -> {}), but the last configuration had {}: left to the game",
            hex(avant),
            hex(apres),
            hex(retenu)
        ));
        return r;
    }
    let dictionary: DictionaryFn = std::mem::transmute(DICTIONARY_FN.load(Ordering::Relaxed));
    let notify: NotifyFn = std::mem::transmute(NOTIFY_FN.load(Ordering::Relaxed));
    notify(dictionary());
    // Relu après la notification, comme le fait l'étape de configuration.
    match loc_counter() {
        Some(c) => {
            std::ptr::write_unaligned((fw + FW_CONFIG_COUNTER) as *mut u32, c);
            log(&format!("configuration: menu texts loaded, configuration counter updated (localization {} -> {c:#x})", hex(avant)));
        }
        None => log("configuration: menu texts loaded, localization counter unreadable afterwards: left to the game"),
    }
    r
}

/// L'exe de cette version est-il connu pour ne pas avoir le paquet de contenu téléchargé ? Seulement
/// celui d'Epic, vérifié : dans tout autre exe, un appel introuvable reste une erreur.
fn sans_paquet(version: Option<[u16; 4]>) -> bool {
    version == Some([1, 0, 12, 54])
}

/// Les champs du paquet se répondent-ils ? `appelant` : (premier champ, paquet, drapeau « textes
/// chargés ») lus autour de l'appel ; `cible` : (paquet lu, drapeau écrit) par la fonction appelée.
fn champs_coherents(appelant: (u32, u32, u32), cible: (u32, u32)) -> bool {
    let (premier, paquet, drapeau) = appelant;
    drapeau == premier + 1 && (paquet, drapeau) == cible
}

#[derive(Debug)]
struct Sites {
    /// Le `call` à rediriger, et sa cible.
    appel: usize,
    textes: usize,
    cadre: usize,
}

/// Les sites dans l'exe projeté en `exe_base`, dont l'étape de configuration est `config_fn`.
unsafe fn reperer(exe_base: usize, config_fn: usize) -> Result<Sites, String> {
    let appels = motifs::chercher(exe_base, &motifs::motif(SIG_APPEL));
    let [a] = appels[..] else {
        return Err(format!("menu text call: {} matches instead of 1", appels.len()));
    };
    let appel = a + APPEL;
    let textes = motifs::cible_rel32(appel);
    let (debut, taille) = exe::text_section(exe_base).ok_or(".text not found")?;
    let m = motifs::motif(SIG_TEXTES);
    if textes < debut || textes + m.len() > debut + taille || !motifs::correspond(textes, &m) {
        return Err(format!("menu text call: unexpected target {textes:#x}"));
    }
    let champ = |at: usize| exe::rd::<u32>(at);
    let appelant = (champ(a + APPEL_PREMIER), champ(a + APPEL_PAQUET), champ(a + APPEL_DRAPEAU));
    let cible = (champ(textes + TEXTES_PAQUET), champ(textes + TEXTES_DRAPEAU));
    if !champs_coherents(appelant, cible) {
        return Err(format!("menu text call: fields do not match (caller {appelant:x?}, target {cible:x?})"));
    }
    let cadres: Vec<usize> = motifs::chercher(exe_base, &motifs::motif(SIG_CADRE))
        .into_iter()
        .filter(|&s| motifs::cible_rel32(s + CADRE_APPEL) == config_fn)
        .collect();
    let [c] = cadres[..] else {
        return Err(format!("mod framework global: {} matches instead of 1", cadres.len()));
    };
    let cadre = (c as i64 + 7 + exe::rd::<i32>(c + 3) as i64) as usize;
    Ok(Sites { appel, textes, cadre })
}

/// Appelé par `config_gardee::install`, une fois ses accesseurs rangés (`loc_counter`).
pub unsafe fn install(exe_base: usize, config_fn: usize) {
    if sans_paquet(exe::module_version(exe_base)) {
        log("configuration: no downloaded menu texts in this version of the game, nothing to hook");
        return;
    }
    let sites = match reperer(exe_base, config_fn) {
        Ok(s) => s,
        Err(e) => {
            log(&format!("configuration: menu texts not hooked ({e})"));
            return;
        }
    };
    let dll = win::GetModuleHandleW(win::wide("Localization_FinalRelease.dll").as_ptr());
    if dll.is_null() {
        log("configuration: menu texts not hooked (Localization_FinalRelease.dll not loaded)");
        return;
    }
    let dictionary = win::GetProcAddress(dll, GET_DICTIONARY.as_ptr()) as usize;
    let notify = win::GetProcAddress(dll, NOTIFY.as_ptr()) as usize;
    if dictionary == 0 || notify == 0 {
        log("configuration: menu texts not hooked (Localization_FinalRelease.dll exports not found)");
        return;
    }
    // Tout est rangé avant la redirection : le crochet peut servir dès qu'elle est écrite.
    ORIG.store(sites.textes, Ordering::Relaxed);
    CADRE.store(sites.cadre, Ordering::Relaxed);
    DICTIONARY_FN.store(dictionary, Ordering::Relaxed);
    NOTIFY_FN.store(notify, Ordering::Relaxed);
    match motifs::rediriger_appel(sites.appel, textes_hook as TextesFn as usize) {
        Ok(_) => log(&format!(
            "configuration: menu text call hooked (call {:#x})",
            sites.appel - exe_base + 0x1_4000_0000
        )),
        Err(e) => log(&format!("configuration: menu texts not hooked ({e})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision() {
        assert!(valide(Some(5), Some(5)));
        assert!(!valide(Some(4), Some(5)));
        assert!(!valide(Some(INVALID), Some(5)));
        assert!(!valide(Some(INVALID), Some(INVALID)));
        assert!(!valide(Some(5), None));
        assert!(!valide(None, Some(5)));
        assert!(!valide(None, None));
    }

    #[test]
    fn champs() {
        assert!(champs_coherents((0x310, 0x280, 0x311), (0x280, 0x311)));
        assert!(champs_coherents((0x338, 0x2a8, 0x339), (0x2a8, 0x339)));
        assert!(!champs_coherents((0x310, 0x280, 0x312), (0x280, 0x312)));
        assert!(!champs_coherents((0x310, 0x280, 0x311), (0x288, 0x311)));
        assert!(!champs_coherents((0x310, 0x280, 0x311), (0x280, 0x312)));
    }

    #[test]
    fn versions_sans_paquet() {
        assert!(sans_paquet(Some([1, 0, 12, 54])));
        assert!(!sans_paquet(Some([1, 0, 12, 58])));
        assert!(!sans_paquet(Some([1, 0, 12, 74])));
        assert!(!sans_paquet(None));
    }

    /// Les sites dans chaque exe connu qui est là (DX12 et DX11). Dans ceux d'Epic, ni l'appel ni
    /// la fonction : c'est ce qui permet à `install` de ne rien y chercher.
    #[test]
    fn sites_dans_les_exes() {
        use crate::config_gardee::{SIG_CONFIG, SIG_CONFIG_CALL};
        motifs::pour_chaque_exe(|chemin, _, image| unsafe {
            if sans_paquet(exe::module_version(image)) {
                for sig in [SIG_APPEL, SIG_TEXTES] {
                    assert!(motifs::chercher(image, &motifs::motif(sig)).is_empty(), "{chemin}: {sig}");
                }
                eprintln!("{chemin}: no downloaded menu texts");
                return;
            }
            let config = motifs::chercher(image, &motifs::motif(SIG_CONFIG));
            let [c] = config[..] else { panic!("{chemin}: {} configuration step calls", config.len()) };
            let config_fn = motifs::cible_rel32(c + SIG_CONFIG_CALL);
            let s = reperer(image, config_fn).unwrap_or_else(|e| panic!("{chemin}: {e}"));
            assert_eq!(exe::rd::<u8>(s.appel), 0xe8, "{chemin}");
            // La globale est dans l'image, hors du code.
            let (debut, taille) = exe::text_section(image).unwrap();
            assert!(s.cadre >= debut + taille, "{chemin}: {:#x}", s.cadre);
            eprintln!("{chemin}: call {:#x}, texts {:#x}", s.appel - image + 0x1_4000_0000, s.textes - image + 0x1_4000_0000);
        });
    }
}
