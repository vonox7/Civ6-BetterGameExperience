//! Science et culture en excédent du joueur local sous macOS, le pendant d'avancement.rs : lues
//! pour le compteur « x/y (+z) » de la technologie et du dogme en cours (`ui_avancement.lua`, posé
//! par le chargeur, startup_proxy/src/macos_ui.rs). Lecture seule, rien n'est modifié dans le jeu.
//!
//! Relevé sur Civ6 Aspyr 1.4.6 (GameCore_XP2), même chemin que sous Windows :
//! - gestionnaire des joueurs : pointeur global lu par les accesseurs du Lua de jeu
//!   (arm64 `0x9eba90` → `[0x1394118]`, x86_64 `0x9e4ed0` → `[0x13e00e0]`) ; pointeurs de joueurs
//!   en `+0x20`, table de validité en `+0x2b48` (i32, -1 si absent), comme `lGetTechs` ;
//! - `PlayerTechs` en `joueur + 0x720` (`lGetTechs`, arm64 `0x7cd00c`, x86_64 `0x7c1010`),
//!   `PlayerCulture` en `joueur + 0x6f8` (`lGetCulture`, arm64 `0x7cd2fc`, x86_64 `0x7c1310`) ;
//!   Windows : `0x718` et `0x6f0` ;
//! - champs sérialisés `{vtable, propriétaire, valeur 24.8}` : `m_xResearchOverflow` en
//!   `PlayerTechs + 0x100` (constructeur arm64 `0xa37488`, x86_64 vers `0xa35a7f`),
//!   `m_xCulturalOverflow` en `PlayerCulture + 0x428` (arm64 `0x8d66a0`, x86_64 vers `0x8bd886`).
//!   Windows : `+0xf8` et `+0x420`. Les deux champs n'ont pas la même vtable ici (Windows les
//!   confond) : chacun est contrôlé avec la sienne.
//!
//! Les octets des accesseurs et des constructeurs sont vérifiés au chargement ; à chaque lecture, le
//! champ doit porter sa vtable et pointer vers son objet. Sinon, rien n'est rendu.
//!
//! Même module, `BgdCoutQuartier` : coût enregistré d'un type de quartier, lu dans `PlayerDistricts`
//! (`joueur + 0x6f0`, vecteur d'i32 en `+0x128`/`+0x130` ; accesseur arm64 `0x95cef4`, x86_64
//! `0x94d400` ; Windows `0x6e8`/`+0x120`).
//!
//! Et `BgdDebordement` : production en réserve d'une ville, lue sans détour (voir `reserve`).

use super::journal::log;
use std::sync::atomic::{AtomicUsize, Ordering};

static BASE: AtomicUsize = AtomicUsize::new(0);

const J_POINTEURS: usize = 0x20;
const J_VALIDES: usize = 0x2b48;
const J_MAX: i32 = 0x41;
const JOUEUR_TECHS: usize = 0x720;
const JOUEUR_CULTURE: usize = 0x6f8;
const TECHS_EXCEDENT: usize = 0x100;
const CULTURE_EXCEDENT: usize = 0x428;
/// `PlayerDistricts` du joueur, et son vecteur des coûts enregistrés par type de quartier
/// (début, fin). Windows : `0x6e8`, `+0x120`.
const JOUEUR_QUARTIERS: usize = 0x6f0;
const QUARTIERS_COUTS: usize = 0x128;
/// `PlayerCities` du joueur (`lGetCities`), son conteneur paginé (`FindID` : pages de 8 entrées
/// de 0x18 octets, la ville en tête), la file de production de la ville (`lGetBuildQueue` ;
/// Windows `0x10d0`), puis dans la file la ville et la réserve 24.8 (`m_xProductionOverflow`,
/// comme sous Windows), et le propriétaire de la ville (Windows `0xd8`).
const JOUEUR_VILLES: usize = 0x6d8;
const VILLES_PAGES: usize = 0xa0;
const VILLE_FILE: usize = 0x10d8;
const FILE_VILLE: usize = 0x1e8;
const FILE_RESERVE: usize = 0x1f4;
const VILLE_JOUEUR: usize = 0xe0;

struct Releve {
    /// Pointeur global du gestionnaire des joueurs.
    gestion: usize,
    /// Vtables des champs `m_xResearchOverflow` et `m_xCulturalOverflow`.
    vt_techs: usize,
    vt_culture: usize,
    /// Commerce : partie (pointeur global) et indice de son contexte, d'où le gestionnaire est lu
    /// comme le fait le jeu ; fin de la durée minimale (fonction du jeu, ne lit que des globales).
    jeu: usize,
    indice: usize,
    fin_route: usize,
    /// Octets attendus : (adresse, octets).
    octets: &'static [(usize, &'static [u8])],
}

#[cfg_attr(not(test), allow(dead_code))]
const OCTETS_ARM64: &[(usize, &[u8])] = &[
    // adrp x8, 0x1394000 ; ldr x0, [x8, #0x118] ; ret
    (0x9eba90, &[0x48, 0x4d, 0x00, 0xb0, 0x00, 0x8d, 0x40, 0xf9, 0xc0, 0x03, 0x5f, 0xd6]),
    // ldr x1, [x8, #0x720] (lGetTechs) ; ldr x1, [x8, #0x6f8] (lGetCulture)
    (0x7cd0a0, &[0x01, 0x91, 0x43, 0xf9]),
    (0x7cd390, &[0x01, 0x7d, 0x43, 0xf9]),
    // adrp+add de la vtable, +0x10, stp x8, x19, [x19, #0x100]
    (0xa376fc, &[0xf8, 0x45, 0x00, 0x90, 0x18, 0xa3, 0x25, 0x91, 0x08, 0x43, 0x00, 0x91, 0x68, 0x4e, 0x10, 0xa9]),
    // adrp+add de la vtable, +0x10, str x8, [x19, #0x428]
    (0x8d7780, &[0x97, 0x50, 0x00, 0xf0, 0xf7, 0xc2, 0x25, 0x91, 0xe8, 0x42, 0x00, 0x91, 0x68, 0x16, 0x02, 0xf9]),
    // coût d'un type de quartier : ldr x8, [x0, #0x128] ; ldr w0, [x8, w1, sxtw #2] ; ret
    (0x95cef4, &[0x08, 0x94, 0x40, 0xf9, 0x00, 0xd9, 0x61, 0xb8, 0xc0, 0x03, 0x5f, 0xd6]),
    // un appelant : ldr x0, [x21, #0x6f0]
    (0x2af1e4, &[0xa0, 0x7a, 0x43, 0xf9]),
    // PlayerCities::FindID : cmn w1, #1 ; b.eq ; ubfx w8, w1, #3, #13 ; ldp x10, x9, [x0, #0xa0]
    (0x8b5fc8, &[0x3f, 0x04, 0x00, 0x31, 0x60, 0x02, 0x00, 0x54, 0x28, 0x3c, 0x03, 0x53, 0x0a, 0x24, 0x4a, 0xa9]),
    // lGetBuildQueue : mov w8, #0x10d8 ; add x1, x20, x8
    (0x752b78, &[0x08, 0x1b, 0x82, 0x52, 0x81, 0x02, 0x08, 0x8b]),
    // lGetCities : ldr x1, [x8, #0x6d8]
    (0x7cce6c, &[0x01, 0x6d, 0x43, 0xf9]),
    // vidage de la file : ldr w10, [x20, #0x1f4] (m_xProductionOverflow)
    (0x2bb07c, &[0x8a, 0xf6, 0x41, 0xb9]),
    // gestionnaire du commerce : … ldr w8, [x8, #0x728] ; ldp x9, x10, [x0, #8] … (fiches de 0x120)
    (0xb57bf0, &[0xfd, 0x7b, 0xbf, 0xa9, 0xfd, 0x03, 0x00, 0x91, 0xac, 0x4c, 0xe3, 0x97, 0xa8, 0x41, 0x00, 0xf0, 0x08, 0x29, 0x47, 0xb9, 0x09, 0xa8, 0x40, 0xa9]),
    // route existante ? : add x0, x0, #0xc8 (conteneur des routes)
    (0xb5ed08, &[0x00, 0x20, 0x03, 0x91]),
    // … clés {0, joueur} et ville, bl recherche ; cbz ; ldrb w8, [x0, #0x140] ; add x9, x0, #0xc0
    (0xb4e60c, &[0x21, 0x7d, 0x60, 0xd3, 0x43, 0x7d, 0x60, 0xd3, 0xe2, 0x03, 0x08, 0xaa, 0x70, 0x03, 0x00, 0x94, 0xe0, 0x00, 0x00, 0xb4, 0x08, 0x00, 0x45, 0x39, 0x09, 0x00, 0x03, 0x91]),
    // partie : adrp x8 ; add x8, x8, #0x218 ; ldr x0, [x8]
    (0x42aea8, &[0x28, 0x7b, 0x00, 0xd0, 0x08, 0x61, 0x08, 0x91, 0x00, 0x01, 0x40, 0xf9]),
    // recherche (relue en Rust) : ldr w12, [x0, #0x108] ; udiv ; msub ; ldr x13, [x0, #0x100] ; ldr x10, [x13, w10, uxtw #3]
    (0xb4f440, &[0x0c, 0x08, 0x41, 0xb9, 0xaa, 0x09, 0xcc, 0x1a, 0x4a, 0xb5, 0x0c, 0x1b, 0x0d, 0x80, 0x40, 0xf9, 0xaa, 0x59, 0x6a, 0xf8]),
    // chaîne : ldr x10, [x10, #0x38]
    (0xb4f460, &[0x4a, 0x1d, 0x40, 0xf9]),
    // table interne : ldr w8, [x0] ; ldr x9, [x0, #0x10] ; … mul par 0x7f4a7c15 ; ldr x13, [x0, #0x18]
    (0xb5677c, &[0x08, 0x00, 0x40, 0xb9, 0x09, 0x08, 0x40, 0xf9]),
    (0xb56794, &[0xaa, 0x82, 0x8f, 0x52, 0x4a, 0xe9, 0xaf, 0x72, 0x2a, 0x7c, 0x0a, 0x1b]),
    (0xb56880, &[0x0d, 0x0c, 0x40, 0xf9]),
    // fin de route : mov x19, x1 ; bl ; adrp/add/ldr ; ldr w1, [x8, #0x714] (TRADE_ROUTE_TURN_DURATION_BASE)
    (0xb5f124, &[0xf6, 0x57, 0xbd, 0xa9, 0xf4, 0x4f, 0x01, 0xa9, 0xfd, 0x7b, 0x02, 0xa9, 0xfd, 0x83, 0x00, 0x91, 0xf3, 0x03, 0x01, 0xaa, 0xef, 0xfb, 0xfd, 0x97, 0x88, 0x41, 0x00, 0xb0, 0x08, 0x81, 0x08, 0x91, 0x08, 0x01, 0x40, 0xf9, 0x01, 0x15, 0x47, 0xb9]),
    // fiche de route : stp w1, w2, [x0] (tour de départ en +4)
    (0xb73fa8, &[0xf3, 0x03, 0x00, 0xaa, 0x01, 0x08, 0x00, 0x29]),
];

#[cfg(target_arch = "aarch64")]
const R: Releve = Releve {
    gestion: 0x1394118,
    vt_techs: 0x12f3978,
    vt_culture: 0x12ea980,
    jeu: 0x1390218,
    indice: 0x138e728,
    fin_route: 0xb5f124,
    octets: OCTETS_ARM64,
};

#[cfg_attr(not(test), allow(dead_code))]
const OCTETS_X86_64: &[(usize, &[u8])] = &[
    // push rbp ; mov rbp,rsp ; mov rax,[rip+…] (0x13e00e0) ; pop rbp ; ret
    (0x9e4ed0, &[0x55, 0x48, 0x89, 0xe5, 0x48, 0x8b, 0x05, 0x05, 0xb2, 0x9f, 0x00, 0x5d, 0xc3]),
    // mov rsi,[rax+0x720] (lGetTechs) ; mov rsi,[rax+0x6f8] (lGetCulture)
    (0x7c109e, &[0x48, 0x8b, 0xb0, 0x20, 0x07, 0x00, 0x00]),
    (0x7c139e, &[0x48, 0x8b, 0xb0, 0xf8, 0x06, 0x00, 0x00]),
    // lea r14,[rip+…] (vtable) ; add r14,0x10 ; mov [rbx+…],r14
    (0xa35aac, &[0x4c, 0x8d, 0x35, 0x15, 0xb8, 0x90, 0x00, 0x49, 0x83, 0xc6, 0x10, 0x4c, 0x89, 0xb3]),
    (0x8bd8b6, &[0x4c, 0x8d, 0x35, 0x13, 0xaa, 0xa7, 0x00, 0x49, 0x83, 0xc6, 0x10, 0x4c, 0x89, 0xb3]),
    // coût d'un type de quartier : push rbp ; mov rbp,rsp ; movsxd rax,esi ; mov rcx,[rdi+0x128] ; mov eax,…
    (0x94d400, &[0x55, 0x48, 0x89, 0xe5, 0x48, 0x63, 0xc6, 0x48, 0x8b, 0x8f, 0x28, 0x01, 0x00, 0x00, 0x8b]),
    // un appelant : mov rdi,[r15+0x6f0]
    (0x294fde, &[0x49, 0x8b, 0xbf, 0xf0, 0x06, 0x00, 0x00]),
    // PlayerCities::FindID : cmp esi,-1 ; je ; push rbp ; … ; mov r9,[rdi+0xa0]
    (0x899c60, &[0x83, 0xfe, 0xff, 0x74, 0x43, 0x55, 0x48, 0x89, 0xe5, 0x44, 0x0f, 0xb7, 0xc6, 0x44, 0x89, 0xc1, 0xc1, 0xe9, 0x03, 0x4c, 0x8b, 0x8f, 0xa0, 0x00]),
    // lGetBuildQueue : add r14,0x10d8
    (0x75cbe8, &[0x49, 0x81, 0xc6, 0xd8, 0x10, 0x00, 0x00]),
    // lGetCities : mov rsi,[rax+0x6d8]
    (0x7c0e5e, &[0x48, 0x8b, 0xb0, 0xd8, 0x06, 0x00, 0x00]),
    // vidage de la file : mov r9d,[r14+0x1f4] (m_xProductionOverflow)
    (0x2a1d77, &[0x45, 0x8b, 0x8e, 0xf4, 0x01, 0x00, 0x00]),
    // gestionnaire du commerce (fiches de 0x120 : imul 0x38e38e39, lea (rcx,rcx,8), shl 5)
    (0xb66160, &[0x55, 0x48, 0x89, 0xe5, 0xe8, 0xd7, 0xd0, 0x8b, 0xff, 0x8b, 0x0d, 0x49, 0x44, 0x87, 0x00, 0x48, 0x8b, 0x50, 0x08, 0x48, 0x8b, 0x40, 0x10, 0x48, 0x29, 0xd0, 0x48, 0xc1, 0xe8, 0x05, 0x69, 0xc0, 0x39, 0x8e, 0xe3, 0x38]),
    // route existante ? : add rdi, 0xc8 (conteneur des routes)
    (0xb6dea8, &[0x48, 0x81, 0xc7, 0xc8, 0x00, 0x00, 0x00]),
    // … call recherche ; test rax ; je ; mov rdx, rax ; add rdx, 0xc0 ; xor ecx ; cmp byte [rax+0x140], 0
    (0xb5c207, &[0xe8, 0x74, 0x0e, 0x00, 0x00, 0x48, 0x85, 0xc0, 0x74, 0x1e, 0x48, 0x89, 0xc2, 0x48, 0x81, 0xc2, 0xc0, 0x00, 0x00, 0x00, 0x31, 0xc9, 0x80, 0xb8, 0x40, 0x01, 0x00, 0x00, 0x00]),
    // partie : lea rax, [rip+…] (0x13dc0b0) ; mov rax, [rax]
    (0x423240, &[0x55, 0x48, 0x89, 0xe5, 0x48, 0x8d, 0x05, 0x65, 0x8e, 0xfb, 0x00, 0x48, 0x8b, 0x00, 0x5d]),
    // recherche (relue en Rust) : mov ecx, [rdi+0x108] ; mov rax, [rdi+0x100] ; mov rdi, [rdi+0x38]
    (0xb5d0e4, &[0x8b, 0x8f, 0x08, 0x01, 0x00, 0x00]),
    (0xb5d0ee, &[0x48, 0x8b, 0x87, 0x00, 0x01, 0x00, 0x00]),
    (0xb5d100, &[0x48, 0x8b, 0x7f, 0x38]),
    // table interne : imul r14d, esi, 0x7f4a7c15 ; mov r9, [rdi+0x18]
    (0xb64cc2, &[0x44, 0x69, 0xf6, 0x15, 0x7c, 0x4a, 0x7f]),
    (0xb64db9, &[0x4c, 0x8b, 0x4f, 0x18]),
    // fin de route : mov ebx, esi ; call ; lea/mov ; mov esi, [rcx+0x714]
    (0xb6e390, &[0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x50, 0x89, 0xf3, 0xe8, 0xef, 0x8d, 0xf7, 0xff, 0x48, 0x8d, 0x0d, 0x10, 0xdd, 0x86, 0x00, 0x48, 0x8b, 0x09, 0x8b, 0xb1, 0x14, 0x07, 0x00, 0x00]),
];

#[cfg(target_arch = "x86_64")]
const R: Releve = Releve {
    gestion: 0x13e00e0,
    vt_techs: 0x13412d8,
    vt_culture: 0x13382e0,
    jeu: 0x13dc0b0,
    indice: 0x13da5b8,
    fin_route: 0xb6e390,
    octets: OCTETS_X86_64,
};

unsafe fn rd<T: Copy>(addr: usize) -> T {
    std::ptr::read(addr as *const T)
}

/// Valeur d'un champ 24.8 sérialisé de `objet` en `champ`, si sa vtable est `vtable` et son
/// propriétaire `objet`.
unsafe fn champ_fixe(objet: usize, champ: usize, vtable: usize) -> Option<i32> {
    if objet == 0 || rd::<usize>(objet + champ) != vtable || rd::<usize>(objet + champ + 8) != objet {
        return None;
    }
    Some(rd::<i32>(objet + champ + 0x10))
}

/// Le joueur `joueur` (objet de GameCore), s'il existe.
unsafe fn joueur_ptr(base: usize, joueur: i32) -> Option<usize> {
    if !(0..J_MAX).contains(&joueur) {
        return None;
    }
    let gestion = rd::<usize>(base + R.gestion);
    if gestion == 0 {
        return None;
    }
    let valides = rd::<usize>(gestion + J_VALIDES);
    if valides == 0 || rd::<i32>(valides + joueur as usize * 4) == -1 {
        return None;
    }
    let pointeurs = rd::<usize>(gestion + J_POINTEURS);
    let p = if pointeurs == 0 { 0 } else { rd::<usize>(pointeurs + joueur as usize * 8) };
    (p != 0).then_some(p)
}

/// Excédent du joueur, en points : science (`culture` faux) ou culture.
unsafe fn excedent(joueur: i32, culture: bool) -> Option<f64> {
    let base = BASE.load(Ordering::Relaxed);
    if base == 0 {
        return None;
    }
    let p = joueur_ptr(base, joueur)?;
    let (objet, champ, vtable) = if culture {
        (rd::<usize>(p + JOUEUR_CULTURE), CULTURE_EXCEDENT, base + R.vt_culture)
    } else {
        (rd::<usize>(p + JOUEUR_TECHS), TECHS_EXCEDENT, base + R.vt_techs)
    };
    champ_fixe(objet, champ, vtable).map(|v| v as f64 / 256.0)
}

/// Lu par le chargeur (`Civ6Proxy_MacExcedent`) : 1 et l'excédent dans `*sortie`, 0 si rien n'est
/// lisible (version inattendue, joueur absent, partie pas commencée).
#[no_mangle]
pub unsafe extern "C" fn BgdExcedent(joueur: i32, culture: i32, sortie: *mut f64) -> i32 {
    if sortie.is_null() {
        return 0;
    }
    match excedent(joueur, culture == 1) {
        Some(v) => {
            *sortie = v;
            1
        }
        None => 0,
    }
}

/// Coût enregistré du type de quartier `index` pour `joueur` (vecteur borné par sa fin).
unsafe fn cout_quartier(joueur: i32, index: i32) -> Option<i32> {
    let base = BASE.load(Ordering::Relaxed);
    if base == 0 || index < 0 {
        return None;
    }
    let quartiers = rd::<usize>(joueur_ptr(base, joueur)? + JOUEUR_QUARTIERS);
    if quartiers == 0 {
        return None;
    }
    let (debut, fin) = (rd::<usize>(quartiers + QUARTIERS_COUTS), rd::<usize>(quartiers + QUARTIERS_COUTS + 8));
    if debut == 0 || fin < debut || (index as usize) >= (fin - debut) / 4 || (fin - debut) / 4 > 4096 {
        return None;
    }
    Some(rd::<i32>(debut + index as usize * 4))
}

/// Lu par le chargeur (`Civ6Proxy_MacCoutQuartier`) pour le badge des quartiers en réduction
/// (`ui_quartiers.lua`) : 1 et le coût dans `*sortie`, 0 sinon. Le cache de la ville peut être
/// périmé (BGE-36E0D7), d'où la lecture directe, comme `BGD_CoutQuartier` sous Windows.
#[no_mangle]
pub unsafe extern "C" fn BgdCoutQuartier(joueur: i32, index: i32, sortie: *mut f64) -> i32 {
    if sortie.is_null() {
        return 0;
    }
    match cout_quartier(joueur, index) {
        Some(c) => {
            *sortie = c as f64;
            1
        }
        None => 0,
    }
}

/// La ville `id` du joueur, comme `PlayerCities::FindID`.
unsafe fn ville(p: usize, id: i32) -> Option<usize> {
    if id == -1 {
        return None;
    }
    let villes = rd::<usize>(p + JOUEUR_VILLES);
    if villes == 0 {
        return None;
    }
    let (debut, fin) = (rd::<usize>(villes + VILLES_PAGES), rd::<usize>(villes + VILLES_PAGES + 8));
    let page = ((id as u32 >> 3) & 0x1fff) as usize;
    if debut == 0 || fin < debut || page >= (fin - debut) / 8 {
        return None;
    }
    let entrees = rd::<usize>(debut + page * 8);
    if entrees == 0 {
        return None;
    }
    let c = rd::<usize>(entrees + (id as u32 & 7) as usize * 0x18);
    (c != 0).then_some(c)
}

/// Production en réserve de la ville, en virgule fixe 24.8 : la file doit désigner la ville, et
/// la ville appartenir au joueur.
unsafe fn reserve(joueur: i32, id: i32) -> Option<i32> {
    let base = BASE.load(Ordering::Relaxed);
    if base == 0 {
        return None;
    }
    let c = ville(joueur_ptr(base, joueur)?, id)?;
    let file = c + VILLE_FILE;
    if rd::<usize>(file + FILE_VILLE) != c || rd::<i32>(c + VILLE_JOUEUR) != joueur {
        return None;
    }
    Some(rd::<i32>(file + FILE_RESERVE))
}

/// Lu par le chargeur (`Civ6Proxy_MacDebordement`) pour la production en réserve
/// (`ui_debordement.lua`) : 1 et les points dans `*sortie`, 0 sinon. Lue en direct dans la file
/// de la ville (Windows la relève au remplissage du cache, par un détour).
#[no_mangle]
pub unsafe extern "C" fn BgdDebordement(joueur: i32, id: i32, sortie: *mut f64) -> i32 {
    if sortie.is_null() {
        return 0;
    }
    match reserve(joueur, id) {
        Some(v) => {
            *sortie = v as f64 / 256.0;
            1
        }
        None => 0,
    }
}

// ---------------------------------------------------------------------------------------------
// Fin des routes commerciales. Toute la recherche est relue ici, octet par octet par des lectures
// protégées (mach_vm_read_overwrite) : un pointeur faux rend « rien » au lieu de faire tomber le
// jeu. Seule la fin de la durée minimale est demandée au jeu, qui n'y lit que des globales.

extern "C" {
    static mach_task_self_: u32;
    fn mach_vm_read_overwrite(task: u32, addr: u64, size: u64, data: u64, outsize: *mut u64) -> i32;
}

/// `buf.len()` octets lus en `at`, ou faux si la mémoire n'est pas lisible.
unsafe fn lire_sur(at: usize, buf: &mut [u8]) -> bool {
    if at == 0 || buf.is_empty() {
        return buf.is_empty();
    }
    let mut lu = 0u64;
    mach_vm_read_overwrite(mach_task_self_, at as u64, buf.len() as u64, buf.as_mut_ptr() as u64, &mut lu) == 0 && lu == buf.len() as u64
}

unsafe fn sur<T: Copy>(at: usize) -> Option<T> {
    let mut v = std::mem::MaybeUninit::<T>::zeroed();
    let b = std::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut u8, std::mem::size_of::<T>());
    lire_sur(at, b).then(|| v.assume_init())
}

/// Gestionnaire du commerce, lu comme le fait le jeu : partie, vecteur des contextes en +8 (fiches
/// de 0x120), indice du contexte courant.
const CONTEXTE: usize = 0x120;
/// Conteneur des routes : table de hachage (seaux en +0x100, nombre en +0x108, chaînage en +0x38),
/// clé {0 : u16, joueur : i32 en +4, ville : i32 en +8}, et pour chaque origine une table ouverte
/// en +0x10 (nombre en +0, hachages en +0x10, entrées de 0x18 en +0x18, valeur en +0x10).
const COMMERCE_ROUTES: usize = 0xc8;
const T_SEAUX: usize = 0x100;
const T_NOMBRE: usize = 0x108;
const N_SUIVANT: usize = 0x38;
const N_TABLE: usize = 0x10;
const O_HACHAGES: usize = 0x10;
const O_ENTREES: usize = 0x18;
const ENTREE: usize = 0x18;
const ENTREE_VALEUR: usize = 0x10;
/// Route trouvée : fiche en +0xc0, valide si l'octet en +0x140 est posé.
const NOEUD_FICHE: usize = 0xc0;
const NOEUD_VALIDE: usize = 0x140;
/// Fiche : tour de départ, joueur et id du négociant.
const FICHE_DEPART: usize = 0x4;
const FICHE_JOUEUR: usize = 0x8;
const FICHE_UNITE: usize = 0xc;
const MAX_TABLE: u32 = 1 << 20;
const MAX_CHAINE: usize = 4096;

/// FNV-1a 32 bits sur les 8 octets de la clé, comme le jeu.
fn fnv32(cle: u64) -> u32 {
    cle.to_le_bytes().iter().fold(0x811c_9dc5u32, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

fn cle(joueur: i32, ville: i32) -> u64 {
    ((joueur as u32 as u64) << 32) | ville as u32 as u64
}

unsafe fn commerce_sur(base: usize) -> Option<usize> {
    let jeu = sur::<usize>(base + R.jeu)?;
    let i = sur::<u32>(base + R.indice)? as usize;
    let (debut, fin) = (sur::<usize>(jeu + 8)?, sur::<usize>(jeu + 0x10)?);
    if jeu == 0 || fin < debut || i >= (fin - debut) / CONTEXTE {
        return None;
    }
    sur::<usize>(debut + i * CONTEXTE).filter(|&m| m != 0)
}

/// La route `a` (origine, destination, négociant) dans le gestionnaire `mgr` : (départ, fiche).
unsafe fn route_sure(mgr: usize, a: [i32; 6]) -> Result<i32, String> {
    if a[..4].iter().any(|&v| v < 0) {
        return Err("clé négative".into());
    }
    let t = mgr + COMMERCE_ROUTES;
    let (nombre, seaux) = (sur::<u32>(t + T_NOMBRE).ok_or("table illisible")?, sur::<usize>(t + T_SEAUX).ok_or("table illisible")?);
    if nombre == 0 || nombre > MAX_TABLE {
        return Err(format!("table de {nombre} seaux"));
    }
    let (joueur, ville) = (a[0], a[1]);
    let mut n = sur::<usize>(seaux + (fnv32(cle(joueur, ville)) % nombre) as usize * 8).ok_or("seau illisible")?;
    let mut pas = 0;
    loop {
        if n == 0 {
            return Err("origine absente".into());
        }
        let mut k = [0u8; 12];
        if !lire_sur(n, &mut k) {
            return Err("nœud illisible".into());
        }
        if u16::from_le_bytes([k[0], k[1]]) == 0 && i32::from_le_bytes(k[4..8].try_into().unwrap()) == joueur && i32::from_le_bytes(k[8..12].try_into().unwrap()) == ville {
            break;
        }
        pas += 1;
        if pas > MAX_CHAINE {
            return Err("chaîne trop longue".into());
        }
        n = sur::<usize>(n + N_SUIVANT).ok_or("chaînage illisible")?;
    }
    let o = n + N_TABLE;
    let (taille, hachages, entrees) = (
        sur::<u32>(o).ok_or("table d'origine illisible")?,
        sur::<usize>(o + O_HACHAGES).ok_or("table d'origine illisible")?,
        sur::<usize>(o + O_ENTREES).ok_or("table d'origine illisible")?,
    );
    if taille == 0 || taille > MAX_TABLE {
        return Err(format!("table d'origine de {taille} places"));
    }
    let h = fnv32(cle(a[2], a[3]));
    if h == u32::MAX {
        return Err("hachage réservé".into());
    }
    let mut hs = vec![0u8; taille as usize * 4];
    if !lire_sur(hachages, &mut hs) {
        return Err("hachages illisibles".into());
    }
    let debut = ((h.wrapping_mul(0x7f4a_7c15) as u64 * taille as u64) >> 32) as u32;
    let mut valeur = 0usize;
    for i in 0..taille {
        let pos = ((debut as u64 + i as u64) % taille as u64) as usize;
        if u32::from_le_bytes(hs[pos * 4..pos * 4 + 4].try_into().unwrap()) != h {
            continue;
        }
        let mut e = [0u8; ENTREE];
        if !lire_sur(entrees + pos * ENTREE, &mut e) {
            return Err("entrée illisible".into());
        }
        if u16::from_le_bytes([e[0], e[1]]) == 0 && i32::from_le_bytes(e[4..8].try_into().unwrap()) == a[2] && i32::from_le_bytes(e[8..12].try_into().unwrap()) == a[3] {
            valeur = usize::from_le_bytes(e[ENTREE_VALEUR..ENTREE].try_into().unwrap());
            break;
        }
    }
    if valeur == 0 {
        return Err("destination absente".into());
    }
    let mut r = vec![0u8; NOEUD_VALIDE + 1];
    if !lire_sur(valeur, &mut r) {
        return Err("route illisible".into());
    }
    if r[NOEUD_VALIDE] == 0 {
        return Err("route non valide".into());
    }
    let f = &r[NOEUD_FICHE..];
    let lit = |o: usize| i32::from_le_bytes(f[o..o + 4].try_into().unwrap());
    let (j, unite, depart) = (i16::from_le_bytes([f[FICHE_JOUEUR], f[FICHE_JOUEUR + 1]]) as i32, lit(FICHE_UNITE), lit(FICHE_DEPART));
    if j != a[4] || unite != a[5] || depart < 0 {
        return Err(format!("fiche d'un autre négociant ({j}, {unite}), départ {depart}"));
    }
    Ok(depart)
}

static APPELS_ROUTE: AtomicUsize = AtomicUsize::new(0);
const MAX_TRACES_ROUTE: usize = 30;

/// Tour de départ et fin de la durée minimale de la route `a` = (joueur et ville d'origine,
/// joueur et ville de destination, joueur et unité du négociant), si la route est celle-là.
unsafe fn fin_route(a: [i32; 6]) -> Option<(i32, i32)> {
    let base = BASE.load(Ordering::Relaxed);
    if base == 0 {
        return None;
    }
    // Les premiers appels de chaque partie vont au journal, avant toute lecture.
    let n = APPELS_ROUTE.fetch_add(1, Ordering::Relaxed);
    let trace = |quoi: &str| {
        if n < MAX_TRACES_ROUTE {
            log(&format!("mods : fin de route {a:?} : {quoi}"));
        }
    };
    trace("lecture");
    let Some(mgr) = commerce_sur(base) else {
        trace("pas de gestionnaire de commerce");
        return None;
    };
    match route_sure(mgr, a) {
        Ok(depart) => {
            let fin: unsafe extern "C" fn(usize, i32) -> i32 = std::mem::transmute(base + R.fin_route);
            let f = fin(mgr, depart);
            trace(&format!("départ {depart}, fin {f}"));
            Some((depart, f))
        }
        Err(e) => {
            trace(&e);
            None
        }
    }
}

/// Lu par le chargeur (`Civ6Proxy_MacFinRoute`) pour les tours des routes sur les drapeaux :
/// 1, et le départ puis la fin dans `sortie[0..2]`, ou 0.
#[no_mangle]
pub unsafe extern "C" fn BgdFinRoute(a: *const i32, sortie: *mut i32) -> i32 {
    if a.is_null() || sortie.is_null() {
        return 0;
    }
    let a: [i32; 6] = std::array::from_fn(|i| *a.add(i));
    match fin_route(a) {
        Some((depart, f)) => {
            *sortie = depart;
            *sortie.add(1) = f;
            1
        }
        None => 0,
    }
}

/// Vérifie la version ; rien n'est modifié.
pub unsafe fn installer(base: usize) -> Result<String, String> {
    for &(adresse, octets) in R.octets {
        if std::slice::from_raw_parts((base + adresse) as *const u8, octets.len()) != octets {
            return Err(format!("version inattendue en {adresse:#x}, excédents de science et de culture non lus"));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    log("avancement : excédents de science et de culture (BgdExcedent) et coûts des quartiers (BgdCoutQuartier) et production en réserve (BgdDebordement) et fin des routes commerciales (BgdFinRoute) lisibles");
    Ok("excédents de science et de culture lisibles".into())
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
    fn champ_controle() {
        unsafe {
            let mut objet = [0usize; 8];
            let o = objet.as_mut_ptr();
            let p = o as usize;
            *o.add(2) = 0x1234;
            *o.add(3) = p;
            *o.add(4) = (40 * 256 + 64) as usize;
            assert_eq!(champ_fixe(p, 0x10, 0x1234), Some(40 * 256 + 64));
            assert_eq!(champ_fixe(p, 0x10, 0x9999), None, "autre vtable");
            *o.add(3) = p + 8;
            assert_eq!(champ_fixe(p, 0x10, 0x1234), None, "autre propriétaire");
            assert_eq!(champ_fixe(0, 0x10, 0x1234), None);
        }
    }

    #[test]
    fn ville_et_reserve() {
        unsafe {
            let mut c = vec![0u8; VILLE_FILE + FILE_RESERVE + 8];
            let cp = c.as_mut_ptr() as usize;
            *((cp + VILLE_JOUEUR) as *mut i32) = 3;
            *((cp + VILLE_FILE + FILE_VILLE) as *mut usize) = cp;
            *((cp + VILLE_FILE + FILE_RESERVE) as *mut i32) = 13 * 256;
            let mut entrees = [0usize; 8 * 3];
            entrees[5 * 3] = cp; // id 8 * page + 5
            let pages = [0usize, entrees.as_ptr() as usize];
            let mut villes = vec![0usize; VILLES_PAGES / 8 + 2];
            villes[VILLES_PAGES / 8] = pages.as_ptr() as usize;
            villes[VILLES_PAGES / 8 + 1] = pages.as_ptr() as usize + 16;
            let mut joueur = vec![0usize; JOUEUR_VILLES / 8 + 1];
            joueur[JOUEUR_VILLES / 8] = villes.as_ptr() as usize;
            let p = joueur.as_ptr() as usize;
            assert_eq!(ville(p, 13), Some(cp));
            assert_eq!(ville(p, 0x10000 + 13), Some(cp), "bits hauts ignorés comme FindID");
            assert_eq!(ville(p, 12), None);
            assert_eq!(ville(p, 16 + 5), None, "page hors du vecteur");
            assert_eq!(ville(p, -1), None);
        }
    }

    /// La recherche relue trouve la route dans des tables bâties comme celles du jeu, et rend
    /// « rien » sur un pointeur faux au lieu de planter.
    #[test]
    fn route_dans_les_tables() {
        unsafe {
            let a = [3, 65538, 5, 131073, 3, 7];
            let mut route = vec![0u8; NOEUD_VALIDE + 8];
            route[NOEUD_VALIDE] = 1;
            route[NOEUD_FICHE + FICHE_DEPART..][..4].copy_from_slice(&42i32.to_le_bytes());
            route[NOEUD_FICHE + FICHE_JOUEUR..][..2].copy_from_slice(&3i16.to_le_bytes());
            route[NOEUD_FICHE + FICHE_UNITE..][..4].copy_from_slice(&7i32.to_le_bytes());
            let taille = 8u32;
            let h = fnv32(cle(5, 131073));
            let pos = (((h.wrapping_mul(0x7f4a_7c15) as u64 * taille as u64) >> 32) as usize + 1) % taille as usize;
            let mut hs = vec![u32::MAX; taille as usize];
            hs[pos] = h;
            let mut entrees = vec![0u8; taille as usize * ENTREE];
            let e = &mut entrees[pos * ENTREE..][..ENTREE];
            e[4..8].copy_from_slice(&5i32.to_le_bytes());
            e[8..12].copy_from_slice(&131073i32.to_le_bytes());
            e[ENTREE_VALEUR..].copy_from_slice(&(route.as_ptr() as usize).to_le_bytes());
            // nœud d'origine : clé, table ouverte en +0x10, suivant en +0x38
            let mut noeud = vec![0u8; 0x40];
            noeud[4..8].copy_from_slice(&3i32.to_le_bytes());
            noeud[8..12].copy_from_slice(&65538i32.to_le_bytes());
            noeud[N_TABLE..][..4].copy_from_slice(&taille.to_le_bytes());
            noeud[N_TABLE + O_HACHAGES..][..8].copy_from_slice(&(hs.as_ptr() as usize).to_le_bytes());
            noeud[N_TABLE + O_ENTREES..][..8].copy_from_slice(&(entrees.as_ptr() as usize).to_le_bytes());
            // un autre nœud devant dans le même seau
            let mut autre = vec![0u8; 0x40];
            autre[4..8].copy_from_slice(&9i32.to_le_bytes());
            autre[N_SUIVANT..][..8].copy_from_slice(&(noeud.as_ptr() as usize).to_le_bytes());
            let nombre = 4u32;
            let mut seaux = vec![0usize; nombre as usize];
            seaux[(fnv32(cle(3, 65538)) % nombre) as usize] = autre.as_ptr() as usize;
            let mut mgr = vec![0u8; COMMERCE_ROUTES + T_NOMBRE + 8];
            mgr[COMMERCE_ROUTES + T_SEAUX..][..8].copy_from_slice(&(seaux.as_ptr() as usize).to_le_bytes());
            mgr[COMMERCE_ROUTES + T_NOMBRE..][..4].copy_from_slice(&nombre.to_le_bytes());
            let m = mgr.as_ptr() as usize;
            assert_eq!(route_sure(m, a), Ok(42));
            assert!(route_sure(m, [3, 65538, 5, 131073, 3, 8]).is_err(), "autre négociant");
            assert!(route_sure(m, [3, 65538, 6, 131073, 3, 7]).is_err(), "autre destination");
            assert!(route_sure(m, [4, 65538, 5, 131073, 3, 7]).is_err(), "autre origine");
            // pointeurs faux : rien, sans planter
            e_faux(&mut entrees, pos, 0x10);
            assert!(route_sure(m, a).is_err());
            mgr[COMMERCE_ROUTES + T_SEAUX..][..8].copy_from_slice(&0x8usize.to_le_bytes());
            assert!(route_sure(m, a).is_err());
            assert!(route_sure(0x10, a).is_err());
            assert_eq!(sur::<u64>(0), None);
        }
    }

    fn e_faux(entrees: &mut [u8], pos: usize, adresse: usize) {
        entrees[pos * ENTREE + ENTREE_VALEUR..][..8].copy_from_slice(&adresse.to_le_bytes());
    }

    /// Les octets relevés sont ceux du GameCore installé, pour les deux architectures.
    #[test]
    fn octets_du_jeu() {
        let Some(b) = gamecore() else { return };
        let (arm, x86) = (OCTETS_ARM64, OCTETS_X86_64);
        let t = super::super::macho::tranche_arm64(&b).expect("tranche arm64");
        for &(a, o) in arm {
            assert_eq!(&t[a..a + o.len()], o, "arm64 {a:#x}");
        }
        let t = super::super::fin_tour::tranche_x86_64(&b).expect("tranche x86_64");
        for &(a, o) in x86 {
            assert_eq!(&t[a..a + o.len()], o, "x86_64 {a:#x}");
        }
    }

    /// Fonctions du jeu appelées par adresse (pas des sites patchés) : débuts de fonction des deux
    /// tranches, au même nombre d'appelants (voir cibles_mac.rs).
    #[test]
    fn cibles_des_appels_directs() {
        // `R` ne contient que l'architecture en cours : l'autre valeur est celle de ses octets attendus.
        super::super::cibles::verifier("GameCore_XP2.dll", &[("fin de route", 0xb5f124, 0xb6e390)]);
        assert_eq!(R.fin_route, if cfg!(target_arch = "x86_64") { 0xb6e390 } else { 0xb5f124 });
    }
}
