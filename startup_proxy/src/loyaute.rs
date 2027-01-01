//! La loyauté des villes entre dans le contrôle de synchro (`loyaute_synchro=on`, par défaut). Jeu
//! 1.0.12.58, 1.0.12.74 et 1.0.12.54 (Epic Games), exes DX11 et DX12 ; tout est trouvé par motif (tests `sites_in_installed_exes` et
//! `offset_in_installed_gamecore`) ; les adresses citées ici viennent de la 1.0.12.72.
//!
//! La loyauté d'une ville est une archive, `City::CulturalIdentity` (`180112100`, ville +0x1630), avec
//! le gestionnaire de synchro de la partie. Mais rien ne lui donne de clé : elle n'est jamais inscrite,
//! donc jamais comparée ni réparée. Un écart dans ce dont elle dépend (population, gouverneurs, âges),
//! réparé au tour suivant, y reste jusqu'au prochain rechargement complet, et peut faire basculer une
//! ville d'un seul côté.
//!
//! Ce module lui donne une clé, celle de sa ville avec le type [`TYPE_LOYAUTE`]. Une archive que
//! l'hôte n'attend pas coûterait un rechargement complet à chaque tour, d'où trois règles :
//!
//! - **le client** ne les déclare que si l'hôte les connaît (`synchro_commune`) : avant de construire
//!   son contrôle (`1407f6640`), il donne leur clé à toutes, ou la retire à toutes ;
//! - **l'hôte** compare ce que ce client déclare : avant de traiter un contrôle (`1407f46c0`), il donne
//!   leur clé à celles que le contrôle contient et la retire aux autres. À un client qui en déclare, il
//!   donne aussi la leur aux loyautés des villes que ce client n'a pas : il lui en envoie les données de
//!   création, que le client lit dans la ville qu'il crée (`creation_sur_place`) ;
//! - **refus** : si un instantané dit qu'une de ces archives n'existe pas chez l'hôte alors que sa ville
//!   y est, le client retire toutes les clés avant que le gestionnaire d'origine ne le lise, et ne les
//!   déclare plus à cet hôte.
//!
//! Une ville fondée, prise, perdue ou relue par un chargement est donc vue au contrôle suivant, des deux
//! côtés. Une ville qui manque au client lui arrive avec sa loyauté ; une ville en trop chez lui part
//! avec la sienne, que le destructeur de l'archive désinscrit.
//!
//! **Champs dérivés.** Deux champs de la loyauté ne sont pas des variables de l'archive : le sens du
//! changement (`+0x200` : 1 en baisse, 2 en hausse, 0 sinon) et les tours restants (`+0x204`). Le jeu ne
//! les recalcule (`180118400`) qu'au tour de la ville : après une réparation, un client garderait ceux de
//! l'écart jusque-là. Or l'IA compte les villes en baisse, les siennes et celles des autres, pour choisir
//! ses stratégies (`180451d80`) : elle pourrait créer d'un seul côté un objet qui forcerait un
//! rechargement complet. Les recalculer sur place ne suffit pas : ils dépendent du monde au moment du
//! calcul de l'hôte. Ils deviennent donc deux variables de plus à la fin de l'archive, du même type que
//! `m_xLoyalty`, copiées du jeu avant chaque contrôle et rendues au jeu quand un delta les change. Le jeu
//! ne les marque pas modifiées : `reparation_synchro` envoie toujours toutes les variables de cette
//! archive. Le sens et les tours restants sont dans la sauvegarde, donc justes après un rechargement.
//!
//! Pas un correctif POL : il ne change que ce que le contrôle compare.

use crate::pe::{find_pattern, pattern, Image};
use crate::{log, patch, synchro_commune, win};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[path = "loyaute_regle.rs"]
mod regle;
pub use regle::{apres_instantane, before_digest, client_au_niveau, creer, instantane, nouvelle_partie, oublier_refus, refusees_par, sans_cle, NOM};
use regle::{apres_controle, avant_construction, avant_controle, enabled, log_limited, Fn2, Place, INSTALLED};

// ------------------------------------------------------------------ exe

/// Constructeur du contrôle du client : `… ; movzx ebx,dl ; mov r13,rcx ; mov edx,[rcx+8] ;
/// mov rcx,[parties réseau] ; call recherche ; mov r12,rax ; test rax,rax ; jnz`.
const BUILDER: &str = "48 89 5C 24 10 55 56 57 41 54 41 55 41 56 41 57 48 8D AC 24 ?? ?? ?? ?? 48 81 EC ?? ?? ?? ?? \
                       0F B6 DA 4C 8B E9 8B 51 08 48 8B 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 4C 8B E0 48 85 C0 0F 85";
const BUILDER_FIND: usize = 0x2f;
/// Début du contrôle, réponse à l'hôte, contrôle d'essai (un saut).
const BUILDER_SITES: usize = 3;
/// Ses champs du gestionnaire de synchro : `mov ecx,[r13+20h]`, `mov rax,[r13+18h]`.
const BUILDER_MARKS: [&[u8]; 2] = [&[0x41, 0x8b, 0x4d, 0x20], &[0x49, 0x8b, 0x45, 0x18]];

/// En adresses relatives.
#[derive(Debug, PartialEq)]
pub struct Sites {
    pub builder: u32,
    pub builder_sites: Vec<u32>,
    pub check_call: u32,
    pub net_find: u32,
}

pub fn locate(img: &Image) -> Result<Sites, String> {
    let text = img.section(".text").ok_or(".text not found")?;
    let code = img.data(&text);
    let one = |p: &str, what: &str| -> Result<u32, String> {
        match find_pattern(code, &pattern(p))[..] {
            [h] => Ok(text.rva + h as u32),
            ref hits => Err(format!("{what}: {} matches instead of 1", hits.len())),
        }
    };
    let builder = one(BUILDER, "check builder")?;
    let body = img.at(builder, 0x400).ok_or("check builder: unreadable")?;
    if BUILDER_MARKS.iter().any(|m| !body.windows(m.len()).any(|w| w == *m)) {
        return Err("check builder: unexpected fields".into());
    }
    let builder_sites: Vec<u32> = img.rel32_sites(builder).into_iter().map(|s| s.0).collect();
    if builder_sites.len() != BUILDER_SITES {
        return Err(format!("check builder: {} calls instead of {BUILDER_SITES}", builder_sites.len()));
    }
    let check = one(crate::reparation_synchro::SIG_CHECK, "host check call")?;
    Ok(Sites {
        builder,
        builder_sites,
        check_call: check + crate::reparation_synchro::SIG_CHECK_CALL as u32,
        net_find: img.rel32_target(builder + BUILDER_FIND as u32).ok_or("check builder: unreadable network game call")?,
    })
}

// ------------------------------------------------------------------ GameCore

/// Recalcul des champs dérivés : `cmp dword [rcx+disp],0 ; mov rbx,rcx ; mov esi,[rcx+sens] ;
/// mov r14d,2 ; mov edi,[rcx+tours]`.
const DERIVES: &str = "83 B9 ?? ?? 00 00 00 48 8B D9 8B B1 ?? ?? 00 00 41 BE 02 00 00 00 8B B9 ?? ?? 00 00";
const DERIVES_DISP: [usize; 2] = [12, 24];

/// Place de la loyauté dans la ville, d'après le seul appel à son constructeur, celui du constructeur de
/// la ville (`lea rcx,[ville+place] ; call`), et de ses champs dérivés.
pub fn place(img: &Image) -> Result<Place, String> {
    let ctor = img.function_of_string(NOM)?;
    let calls: Vec<u32> = img.rel32_sites(ctor).into_iter().filter(|s| s.1 == 0xe8).map(|s| s.0).collect();
    let [call] = calls[..] else { return Err(format!("loyalty constructor: {} calls instead of 1", calls.len())) };
    let lea = img.at(call - 7, 7).ok_or("loyalty constructor call: unreadable")?;
    if lea[0] & 0xfe != 0x48 || lea[1] != 0x8d || !(0x88..=0x8f).contains(&lea[2]) {
        return Err("loyalty constructor call: unexpected bytes".into());
    }
    let at = i32::from_le_bytes(lea[3..].try_into().unwrap());
    if !(0x100..0x4000).contains(&at) {
        return Err(format!("loyalty at {at:#x} in its city"));
    }
    let text = img.section(".text").ok_or(".text not found")?;
    let code = img.data(&text);
    let [h] = find_pattern(code, &pattern(DERIVES))[..] else { return Err("loyalty direction: not 1 match".into()) };
    let derives = DERIVES_DISP.map(|d| u32::from_le_bytes(code[h + d..h + d + 4].try_into().unwrap()) as usize);
    if derives.iter().any(|d| !(0x100..0x1000).contains(d)) {
        return Err(format!("loyalty direction at {derives:x?}"));
    }
    Ok(Place { loyaute: at as usize, derives })
}

/// Le GameCore qui a créé la dernière ville vue : (table virtuelle de son archive, place).
static PLACE: Mutex<(usize, Option<Place>)> = Mutex::new((0, None));

/// `place` dans le GameCore de cette table virtuelle, cherchée une fois. Un autre GameCore à la même
/// adresse aurait une autre table ; les contrôles de `loyaute_de` restent dans tous les cas.
unsafe fn place_pour(table: usize) -> Option<Place> {
    let mut p = PLACE.lock().unwrap_or_else(|e| e.into_inner());
    if p.0 != table {
        let r = match crate::motifs::module_de(table).and_then(|m| Image::mapped(m)) {
            Some(img) => place(&img),
            None => Err("no module".into()),
        };
        match &r {
            Ok(p) => log_limited(&format!("city loyalty at {:#x} in its city, direction and turns left at {:x?}", p.loyaute, p.derives)),
            Err(e) => log_limited(&format!("GameCore not recognised ({e}), city loyalty stays out of the sync check")),
        }
        *p = (table, r.ok());
    }
    p.1
}

// ------------------------------------------------------------------ détours

static BUILDER_FN: AtomicUsize = AtomicUsize::new(0);
static CHECK_FN: AtomicUsize = AtomicUsize::new(0);

/// Remplace les appels au constructeur du contrôle du client.
unsafe extern "C-unwind" fn construire(mgr: usize, essai: usize) -> usize {
    avant_construction(mgr, || crate::creation_sur_place::pret());
    let f: Fn2 = std::mem::transmute(BUILDER_FN.load(Ordering::Relaxed));
    f(mgr, essai)
}

/// Remplace l'appel au gestionnaire du contrôle d'un client.
unsafe extern "C-unwind" fn controler(mgr: usize, msg: usize) -> usize {
    avant_controle(mgr, msg);
    let f: Fn2 = std::mem::transmute(CHECK_FN.load(Ordering::Relaxed));
    let r = f(mgr, msg);
    apres_controle();
    r
}

// ------------------------------------------------------------------ installation

/// Appelé par DllMain, après `reparation_synchro` (qui redirige le même appel) et
/// `creation_sur_place` (dont le détour appelle `instantane`).
pub fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("loyalty check: not installed (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("loyalty check: city loyalty stays out of the sync check, no sync level announced (loyaute_synchro=off)");
        return;
    }
    let Some((_, net_find)) = crate::creation_sur_place::partie_reseau() else {
        log("loyalty check: snapshot handler not hooked, not installed");
        return;
    };
    unsafe {
        let module = win::GetModuleHandleW(std::ptr::null()) as usize;
        let Some(img) = Image::mapped(module) else { return };
        let s = match locate(&img) {
            Ok(s) => s,
            Err(e) => {
                log(&format!("loyalty check: unknown exe ({e}), not installed"));
                return;
            }
        };
        let Some(page) = patch::alloc_near(module) else {
            log("loyalty check: no memory within 2 GB of the exe, not installed");
            return;
        };
        // Deux relais : jmp [rip+0] ; dq détour.
        for (k, hook) in [(0usize, construire as Fn2 as usize), (16, controler as Fn2 as usize)] {
            let mut code = vec![0xff, 0x25, 0, 0, 0, 0];
            code.extend_from_slice(&(hook as u64).to_le_bytes());
            std::ptr::copy_nonoverlapping(code.as_ptr(), (page + k) as *mut u8, code.len());
        }
        let at = |r: u32| module + r as usize;
        if at(s.net_find) != net_find {
            log("loyalty check: two searches of the network game, not installed");
            return;
        }
        let mut sites: Vec<(usize, usize)> = s.builder_sites.iter().map(|&r| (at(r), page)).collect();
        sites.push((at(s.check_call), page + 16));
        let rels: Option<Vec<(usize, i32)>> = sites.iter().map(|&(site, to)| Some((site, patch::rel32(site, to)?))).collect();
        let Some(rels) = rels else {
            log("loyalty check: relay out of range, not installed");
            return;
        };
        BUILDER_FN.store(at(s.builder), Ordering::Relaxed);
        // Ce que l'appel atteint maintenant : `reparation_synchro` et `sync_notes` voient toujours
        // chaque contrôle.
        CHECK_FN.store(crate::motifs::cible_rel32(at(s.check_call)), Ordering::Relaxed);
        for (site, rel) in rels {
            patch::write_rel32(site, rel);
        }
        INSTALLED.store(true, Ordering::Relaxed);
        // Hôte, cette machine compare la loyauté de ce que déclare un client et lui envoie les
        // modificateurs à refaire (`reparation_synchro`) : sans lui, elle n'annonce pas de niveau.
        if crate::reparation_synchro::installed() {
            synchro_commune::poser();
        } else {
            log("loyalty check: sync repair not installed, no sync level announced");
        }
        let ghidra = |r: u32| r as u64 + 0x1_4000_0000;
        log(&format!(
            "loyalty check: installed, sync level {} (check builder {:#x}, host check call {:#x})",
            synchro_commune::NIVEAU_SYNCHRO,
            ghidra(s.builder),
            ghidra(s.check_call)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE_DIR: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam";

    /// Chaque exe installé a les sites, et le constructeur cherche sa partie comme `creation_sur_place`.
    #[test]
    fn sites_in_installed_exes() {
        for (i, name) in ["CivilizationVI_DX12.exe", "CivilizationVI.exe"].iter().cycle().take(6).enumerate() {
            let path = crate::test_exe(EXE_DIR, i, name);
            let Ok(file) = std::fs::read(&path) else {
                eprintln!("{path} missing, skipped");
                continue;
            };
            let img = Image::file(&file).unwrap();
            let s = locate(&img).unwrap_or_else(|e| panic!("{path}: {e}"));
            eprintln!("{path}: {s:x?}");
            assert_eq!(s.builder_sites.len(), BUILDER_SITES);
            let c = crate::creation_sur_place::locate(&img).unwrap_or_else(|e| panic!("{path}: {e}"));
            assert_eq!(s.net_find, c.net_find, "{path}");
        }
    }

    #[test]
    fn offset_in_installed_gamecore() {
        let path = &crate::test_gamecore();
        let Ok(file) = std::fs::read(path) else {
            eprintln!("{path} missing, skipped");
            return;
        };
        let img = Image::file(&file).unwrap();
        assert_eq!(place(&img), Ok(Place { loyaute: 0x1630, derives: [0x200, 0x204] }));
    }
}
