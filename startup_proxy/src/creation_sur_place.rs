//! Création sur place : le client crée les objets qui lui manquent et retire ceux que l'hôte n'a pas,
//! au lieu de demander un rechargement complet (`creation_sur_place=on`, par défaut). Jeu 1.0.12.58,
//! 1.0.12.74 et 1.0.12.54 (Epic Games), exes DX11 et DX12, Gathering Storm seulement : tout est trouvé par motif (tests
//! `sites_in_installed_exes` et `pieces_in_installed_gamecore`) ; les adresses citées ici viennent de
//! la 1.0.12.72.
//!
//! Au contrôle de fin de tour, l'hôte envoie des deltas, les données de création des archives que le
//! client n'a pas et la liste de celles que l'hôte n'a pas. Le client d'origine (`1407f1630`, DX11)
//! n'applique que les deltas : une seule archive d'un seul côté lui fait demander l'instantané complet.
//! GameCore inscrit pourtant, dans la fabrique d'archives de l'exe, une fonction de création et une de
//! destruction par type ; rien ne les appelle. Celles des types d'IA sont incomplètes à côté du
//! chargement d'une partie :
//!
//! - **`BehaviorTree`** (`1805637c0`) : ni abonnement de l'arbre aux événements du joueur
//!   (`180540460`), ni entrée de contrôle, celle qui relie l'arbre à ses unités (conteneur `+0x110` du
//!   gestionnaire de contrôle du joueur, `m_controlId` de l'arbre). Ses contrats (`m_managedContracts`,
//!   `+0x378`) ne sont pas reliés (`180540410`) : leur lecture ne garde que le joueur et le numéro de
//!   chacun, l'arbre retire au tour suivant (`180543d50`) ceux qui ne sont reliés à rien, puis échoue
//!   faute de contrat et disparaît ;
//! - **`AI::Operation`** (`1804ce250`) : pas de joueur (`+0x90`, que lit son destructeur), et des
//!   équipes refaites à vide (`1804de200`) par-dessus celles qui viennent d'être lues ;
//! - **`Control::Contract`** (`1803fe9f0`) : le numéro pris au compteur commun des contrats l'avance ;
//! - **`Unit`** (`18064fa80`) : le pointeur de l'unité vers les données de son type (`+0x98`, posé par
//!   `180067b80` au chargement) reste vide, et l'IA du joueur plante en comptant ses unités ;
//! - **`Trade::Edge`** (`18038df60`) : le tronçon copié n'a pas de clé, donc n'est pas inscrit ;
//! - **`District::Instance`** (`1801412c0`, `180141e00`) : l'affichage lit la ville du propriétaire du
//!   lieu avant que les deltas aient mis le lieu à jour ; un quartier détruit reste affiché ;
//! - **`City`** (`180141240`, que la fabrique appelle « City::Instance ») : la table que le chargement
//!   d'une partie dimensionne après la lecture (`180135370`, `+0x1950`) reste vide, et le jeu la lit sans
//!   bornes ; l'affichage (`180135550`) montre aussi ses quartiers, donc lit le propriétaire de leur lieu ;
//! - **`AI::CityBuild`** (`1803d8e60`) : sa liaison (`1803e7dd0`) écrit dans sa ville sans vérifier
//!   qu'elle existe, et son destructeur lit le joueur de sa ville. Il n'est pas mis en place pour sa
//!   ville (`1803e64e0`, que le chargement appelle après avoir lu la ville) : ses tables (`+0x4c8`)
//!   restent vides, et l'IA plante dessus au tour suivant (`1803e5a40`). Le chargement le finit aussi
//!   (`+0x4c0`, `1803e7180`) et relie ses contrats (`1803e7580`), comme ceux d'un arbre ;
//! - **`DynamicModifier`** (`18094bc70`) : le compteur des modificateurs (`+0xb0`, hors de toute archive)
//!   ne bouge pas. Ce compteur est commun à toute la partie : un objet en trop décale le numéro de tous
//!   les modificateurs créés après lui, et le retirer emporte les siens, dont l'hôte a donné les numéros à
//!   d'autres (voir « Modificateurs renumérotés ») ;
//! - **toutes** : le conteneur garde son compteur de numéros (`+0x28`). Le prochain objet aurait un
//!   autre numéro que chez l'hôte, donc une autre archive, encore d'un seul côté.
//!
//! Ce module refait ces créations avec les pièces du jeu (fonctions appelées par celles de la fabrique,
//! dont tous les octets sont vérifiés) et les étapes manquantes, et se sert de la fabrique pour le reste.
//!
//! **Villes.** Une ville est créée par les étapes de la fabrique et la table du chargement, puis affichée
//! après les deltas, quand ses quartiers et le propriétaire de leur lieu sont là. Son `AI::CityBuild` vient
//! après elle, par les étapes du chargement d'une partie, et sa loyauté (`City::CulturalIdentity`) est
//! lue dans la ville créée et inscrite (`loyaute`, dont l'hôte n'envoie la loyauté d'une ville qui
//! manque qu'à un client qui a le niveau).
//! Retirer une ville emporte ses quartiers, son `AI::CityBuild` et sa loyauté, comme quand une ville est
//! prise (`180142db0`, sans notification ni déplacement d'unités) : une ville prise chez l'hôte est
//! retirée sous son ancien propriétaire et créée sous le nouveau. Un `AI::CityBuild` retiré seul est
//! d'abord détaché de sa ville, dont le destructeur le détruirait encore. Les autres archives ont la durée
//! de la partie ou d'un joueur.
//!
//! **Bâtiments et merveilles.** Les événements d'un quartier ne montrent pas ce qui y est bâti : le quartier
//! d'une merveille n'a pas de modèle à lui, et la merveille retirée avec le sien resterait sur la carte.
//! Pour chaque bâtiment du lieu, ce module envoie donc les événements de la prise d'une ville, qui montre
//! ainsi ceux qu'elle garde (`1801440af`), après ceux du quartier créé ; pour un quartier en trop,
//! « bâtiment retiré » avant les siens. Le destructeur d'une ville le fait pour ses bâtiments (`18010cf80`),
//! pas pour une merveille en chantier, que seul son lieu connaît. Une merveille en chantier créée ici est
//! dessinée comme à peine commencée : son avancement est juste, et le jeu l'envoie à la carte dès que la
//! ville y travaille de nouveau.
//!
//! **Tout ou rien.** L'entrée du gestionnaire dans sa table virtuelle est remplacée. Si tous les objets
//! d'un seul côté de l'instantané sont pris en charge, ils sont retirés et créés *avant* l'appel au
//! gestionnaire d'origine, qui n'en voit plus aucun et applique le reste. Sinon, ou si une étape échoue,
//! le gestionnaire voit l'objet et demande le rechargement, comme sans ce module. De même pour un objet
//! encore d'un seul côté après `MAX_SUITE` réparations de suite. Une étape qui échoue après d'autres peut
//! laisser le gestionnaire sans rien à demander (un modificateur perdu, un quartier qui ne peut pas être
//! affiché, un contrat remplacé mais encore tenu) : ce module lui fait alors demander le rechargement
//! complet, s'il ne l'a pas fait (l'appel du gestionnaire à la demande passe par [`demander`]).
//!
//! **Retour à la normale.** Après une réparation sur place, si chacun des `MAX_APRES` contrôles qui
//! suivent a encore des objets d'un seul côté, la réparation ne tient pas : le client fait demander le
//! rechargement complet au dernier, comme pour une étape qui échoue. Un contrôle sans objet d'un seul côté
//! met fin à cette attente, même s'il a des deltas ou des modificateurs refaits seuls. Une réparation sur
//! place peut laisser chez le client un état que les archives ne portent pas (la mémoire d'une IA, par
//! exemple), dont l'hôte corrige alors les effets par deltas à chaque contrôle. Le jeu fait de même pour
//! ses propres boucles (l'IA religieuse dans une longue partie, par exemple), sans jamais recharger, et un
//! rechargement de tout le monde coûte plus que ces deltas.
//!
//! **Demande à la place de l'accusé.** Le gestionnaire envoie soit son accusé de réception du tour de
//! synchro, soit la demande de l'instantané complet, qui marque l'accusé comme dû (`+0x38`) : il part à
//! la réception de l'instantané. L'hôte, qui attend encore ce client, recharge alors tout le monde
//! (`reload_all`) et ne lance le tour suivant qu'après. Une demande faite après l'accusé arrive quand
//! l'hôte a fini son tour : il ne recharge que ce client et lance aussitôt le tour suivant. Le
//! `GameUpdate` qui démarre ce tour peut alors arriver entre l'instantané et la mise en file des
//! messages du chargement : le client le passe à la partie qu'il quitte, le perd, et reste bloqué au
//! tour d'avant. Les vérifications qui suivent les deltas (contrats, formations, types d'unités) et les
//! échecs de [`reparer`] se font donc là où le gestionnaire choisit, une fois toutes les archives
//! appliquées (`DECISION` : `mov r15,[rbp+380h] ; movzx eax,byte [r15+3Dh] ; test al,al ; jnz` vers sa
//! demande). Ce `mov` saute vers une caverne qui le refait, appelle [`decision`] et revient. S'il faut
//! recharger, `decision` lève l'octet `+0x3d` (instantané complet demandé) : le gestionnaire prend sa
//! propre branche, sans accusé. S'il sort sans passer par là (essais du jeu, erreur), ces vérifications
//! se font après lui, comme avant.
//!
//! **Formation gardée.** Retirer la dernière unité d'une formation la détruit (`18034d4e0`). Une unité en
//! trop peut pourtant être seule dans une formation que l'hôte a aussi, avec une autre unité : les
//! places libres d'un conteneur sont une pile, et le client libère au contrôle la place d'un objet que
//! l'hôte a détruit plus tôt dans le tour, au-dessus de celles libérées depuis ; leur unité suivante prend
//! alors une autre place, donc un autre numéro, que leur formation suivante, elle, partage. L'unité en
//! trop quitte d'abord la liste de sa formation (`1801a4450`), qui reste vide pour l'unité de l'hôte et
//! les deltas de l'hôte. Si après eux la formation n'a toujours pas d'unité, le rechargement est demandé.
//!
//! **Même clé, autre objet.** Une unité dont les deltas changent le type garde les données de l'ancien
//! (`+0x98`) : après le gestionnaire, celles des unités qui ne correspondent plus à leur type sont
//! reposées, comme au chargement. La carte, qu'aucun delta ne prévient, montrerait toujours l'ancien modèle :
//! il en est retiré, et l'unité y est montrée de nouveau. Un quartier dont les deltas changent le type, le
//! lieu ou les bâtiments (deux quartiers, ou deux merveilles, sous le même numéro) aussi : ce que la carte
//! en montre est relevé avant le gestionnaire et comparé après.
//!
//! **Contrats relus.** Une poignée de contrat (`{contrat, joueur, numéro}`) ne garde dans l'archive que le
//! joueur et le numéro ; le chargement d'une partie relie ensuite chacune à son contrat (`1802f9520`). La
//! lecture d'une liste de poignées (`1803da260`) lâche celles en place (`1803fda30`) et en refait de
//! neuves, sans contrat : après un delta, un arbre retire à son prochain passage (`180543d50`) tous ses
//! contrats et échoue, et les autres IA en signent d'autres, que le delta suivant défait encore. Après le
//! gestionnaire, les poignées des IA (arbres, `AI::CityBuild`, IA du joueur, IA religieuses) qu'il a
//! laissées sans contrat sont reliées comme au chargement. Celles qui n'en avaient pas avant lui (lâchées,
//! en attente d'être retirées de leur liste) restent telles quelles, sauf celles dont cette réparation a
//! créé le contrat. Lâcher la dernière poignée détruit un contrat : celui que seule la liste relue tenait
//! mourrait, quand celle de l'hôte le tient encore, et serait recréé au contrôle suivant sans que rien ne
//! le tienne. Chaque contrat tenu reçoit donc une référence de plus avant le gestionnaire, rendue une fois
//! les poignées reliées ; celui que plus rien ne tient alors est détruit, comme le jeu l'aurait fait.
//!
//! Ordre : retraits (arbres, opérations, contrats, unités, formations, villes, `AI::CityBuild`, loyautés,
//! quartiers, tronçons, modificateurs ; les derniers numéros d'abord, pour défaire le compteur et la
//! liste des places libres du conteneur dans l'ordre inverse), puis créations (unités, formations, villes,
//! `AI::CityBuild`, loyautés, quartiers, tronçons, contrats, opérations, arbres, modificateurs, dont le
//! propriétaire doit exister ; dans l'ordre des numéros, donc celui où l'hôte les a créés). Un contrat
//! en trop peut encore être tenu par un arbre qui reste : il n'est que désinscrit avant le gestionnaire
//! d'origine, dont les deltas le lâchent, et détruit après.
//! Deux IA qui divergent signent souvent deux contrats de sous-types différents sous le même numéro, le
//! seul que connaît la liste du joueur : celui de l'hôte y prend la place du contrat en trop. Une IA dont
//! la liste de poignées est la même que chez l'hôte (joueur et numéro) ne reçoit pas de delta et tient
//! encore le contrat en trop, quand celle de l'hôte tient le sien : ses poignées passent au contrat de
//! l'hôte, comme le chargement les relierait (`repointer`). Encore tenu ensuite, le contrat en trop
//! fait demander le rechargement.
//!
//! **Modificateurs renumérotés.** À un client qui a le niveau de synchro, l'hôte envoie les modificateurs
//! qui diffèrent en données de création (`reparation_synchro`). Tous sont détruits après les retraits, en
//! même temps que ceux qu'un propriétaire retiré a emportés, puis refaits sous leur numéro avec le contenu
//! de l'hôte, à leur rang parmi les créations. Le delta d'origine les referait aussi (`18094d3f0`, rappel
//! de ses variables), mais en détachant l'ancien avec le contenu du nouveau, et il échoue pour ceux qui
//! viennent d'être emportés. Ceux que ces étapes font naître d'elles-mêmes sont retirés. Un sujet d'un
//! modificateur (`m_Subjects`) peut être un autre modificateur, que la lecture cherche par son numéro : refait
//! avant lui, le premier ne le trouve pas, et ses sujets diffèrent encore de ceux de l'hôte. La relecture
//! (`relecture_sur_place`) lancerait alors sa callback, qui le détruit et le refait, et emporterait ceux
//! qu'il a fait naître, que le gestionnaire ne trouverait plus. Une fois tous refaits, chacun est donc relu
//! une seconde fois, sans callback, comme le jeu d'origine relit une archive qui existe déjà.
//!
//! Le client seulement, et seulement si l'hôte a une version de BGE qui compare la loyauté des villes
//! (`synchro_commune`) ; les autres joueurs ne comptent pas. Pas un correctif POL : il ne change que la
//! façon dont le client répare ce qui a déjà divergé.
//!
//! Ici, le détour du gestionnaire dans l'exe de Windows ; à côté, `creation_sur_place_suivi.rs` (le relevé de
//! l'instantané, l'appel au gestionnaire d'origine, la décision), `creation_sur_place_regle.rs` (types pris
//! en charge, clés, ordre, suivi des contrôles), `creation_sur_place_outils.rs` (pièces de GameCore),
//! trouvées par `creation_sur_place_pieces.rs`, `creation_sur_place_chantier.rs` (créations et retraits),
//! `creation_sur_place_contrats.rs` (contrats et poignées) et `creation_sur_place_decalages.rs`. Tous, sauf ce
//! fichier et `creation_sur_place_pieces.rs`, servent aussi à macOS (`macos_creation_sur_place.rs`).

use crate::pe::{find_pattern, pattern, Image};
use crate::{archives, exe, log, loyaute, motifs, relecture_sur_place, synchro_commune, win};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[path = "creation_sur_place_regle.rs"]
mod regle;
pub use regle::{enabled, Genre};
use regle::*;
#[path = "creation_sur_place_decalages.rs"]
mod decalages;
use decalages::*;
#[path = "creation_sur_place_suivi.rs"]
mod suivi;
pub use suivi::pret;
use suivi::*;
#[path = "creation_sur_place_outils.rs"]
mod outils;
use outils::*;
#[path = "creation_sur_place_pieces.rs"]
mod pieces;
use pieces::*;
#[path = "creation_sur_place_chantier.rs"]
mod chantier;
use chantier::*;
#[path = "creation_sur_place_contrats.rs"]
mod contrats;

// ------------------------------------------------------------------ exe

/// Gestionnaire de l'instantané : `mov [rsp+10h],rdx ; mov [rsp+8],rcx ; … ; mov byte [rcx+3bh],0 ;
/// mov edx,[rcx+8] ; mov r14,rcx ; mov rcx,[parties réseau]`, puis `call` la recherche de la sienne.
const HANDLER: &str = "48 89 54 24 10 48 89 4C 24 08 55 53 41 56 48 8D AC 24 ?? ?? ?? ?? 48 81 EC ?? ?? ?? ?? \
                       48 8B DA C6 41 3B 00 8B 51 08 4C 8B F1 48 8B 0D ?? ?? ?? ?? E8";
const HANDLER_NET: usize = 0x2d;
const HANDLER_FIND: usize = 0x31;
/// Branche « already exists on client » : flux sur les données de création (constructeur, écriture,
/// retour au début), relecture, destructeur.
const FLUX: &str = "48 8D 4D ?? E8 ?? ?? ?? ?? 45 8B 44 24 18 48 8D 4D ?? 49 8B 54 24 08 E8 ?? ?? ?? ?? \
                    33 D2 48 8D 4D ?? E8 ?? ?? ?? ?? 48 8B 4F 08 48 8D 55 ?? E8 ?? ?? ?? ?? 48 8D 4D ?? E8";
const FLUX_CALLS: [usize; 4] = [4, 23, 34, 56];
/// `mov rcx,[fabrique] ; lea rdx,[rsp+..] ; call connaît ; test al,al ; jz`.
const FACTORY: &str = "48 8B 0D ?? ?? ?? ?? 48 8D 54 24 ?? E8 ?? ?? ?? ?? 84 C0 74 ?? 48 8B 07 48 8D 95";
const FACTORY_DISP: usize = 3;
/// Demande de l'instantané complet : `mov [rsp+8],rbx ; push rdi ; sub rsp,60h ; mov edx,[rcx+8] ;
/// mov rbx,rcx ; mov rcx,[parties réseau] ; call recherche ; mov byte [rbx+38h],1 ; … ;
/// call [rdx+148h]`. Seul le gestionnaire l'appelle.
const REQUEST: &str = "48 89 5C 24 08 57 48 83 EC 60 8B 51 08 48 8B D9 48 8B 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? C6 43 38 01 \
                       48 8B C8 48 8B F8 48 8B 10 FF 92 48 01 00 00";
/// Dans le gestionnaire, toutes les archives appliquées : `mov r15,[rbp+380h]` (le gestionnaire),
/// `movzx eax,byte [r15+3Dh]` (instantané complet demandé), `test al,al`, `jnz` vers la demande ; sinon
/// l'accusé de réception. Seul le `mov` est remplacé.
const DECISION: &str = "4C 8B BD 80 03 00 00 41 0F B6 47 3D 84 C0 0F 85";
const DECISION_LONG: usize = 7;
/// En adresses relatives.
#[derive(Debug, PartialEq)]
pub struct Sites {
    pub handler: u32,
    pub slot: u32,
    pub net: u32,
    pub net_find: u32,
    pub flux: [u32; 4],
    pub factory: u32,
    pub request: u32,
    pub request_call: u32,
    pub decision: u32,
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
    // Adresse désignée par le disp32 en `at`, dernier champ de son instruction.
    let rip = |at: u32| -> Result<u32, String> {
        let b = img.at(at, 4).ok_or("unreadable disp32")?;
        Ok((at as i64 + 4 + i32::from_le_bytes(b.try_into().unwrap()) as i64) as u32)
    };
    let handler = one(HANDLER, "snapshot handler")?;
    let slots = img.pointers_to(".rdata", handler);
    let [slot] = slots[..] else { return Err(format!("snapshot handler: {} table entries instead of 1", slots.len())) };
    let request = one(REQUEST, "full snapshot request")?;
    let calls = img.rel32_sites(request);
    let [(request_call, _)] = calls[..] else { return Err(format!("full snapshot request: {} calls instead of 1", calls.len())) };
    // Entre l'entrée du gestionnaire et son appel à la demande.
    let decisions: Vec<u32> = find_pattern(code, &pattern(DECISION))
        .into_iter()
        .map(|h| text.rva + h as u32)
        .filter(|&d| d > handler && d < request_call)
        .collect();
    let [decision] = decisions[..] else { return Err(format!("handler decision: {} matches instead of 1", decisions.len())) };
    let h = one(FLUX, "creation data stream")?;
    let mut flux = [0; 4];
    for (f, o) in flux.iter_mut().zip(FLUX_CALLS) {
        *f = img.rel32_target(h + o as u32).ok_or("unreadable stream call")?;
    }
    Ok(Sites {
        handler,
        slot,
        net: rip(handler + HANDLER_NET as u32)?,
        net_find: img.rel32_target(handler + HANDLER_FIND as u32).ok_or("unreadable network game call")?,
        flux,
        factory: rip(one(FACTORY, "archive factory")? + FACTORY_DISP as u32)?,
        request,
        request_call,
        decision,
    })
}

static NET: AtomicUsize = AtomicUsize::new(0);
static NET_FIND: AtomicUsize = AtomicUsize::new(0);
static REQUEST_FN: AtomicUsize = AtomicUsize::new(0);
/// Le gestionnaire d'origine a demandé l'instantané complet pendant l'instantané en cours.
static DEMANDEE: AtomicBool = AtomicBool::new(false);
type FnDecision = unsafe extern "C-unwind" fn(usize);

/// Place de la caverne de `DECISION` dans la page du relais de la demande.
const CAVE: usize = 0x40;

/// La caverne de `DECISION` : le `mov r15,[rbp+380h]` d'origine, puis `decision(r15)` en gardant les
/// registres volatils, les drapeaux et xmm0-5 (on est au milieu du gestionnaire), puis retour au
/// `movzx` qui suit. La pile y est alignée sur 16 : 8 poussées de 8 octets, puis 0x80.
fn caverne_decision(origine: &[u8], appel: u64, retour: u64) -> Vec<u8> {
    let mut c = origine.to_vec();
    c.push(0x9c); // pushfq
    c.extend_from_slice(&[0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53]); // push rax rcx rdx r8 r9 r10 r11
    c.extend_from_slice(&[0x48, 0x81, 0xec, 0x80, 0x00, 0x00, 0x00]); // sub rsp,80h (0x20 d'ombre + 6 xmm)
    for i in 0..6u8 {
        c.extend_from_slice(&[0xf3, 0x0f, 0x7f, 0x44 + (i << 3), 0x24, 0x20 + i * 0x10]); // movdqu [rsp+20h+16i], xmmi
    }
    c.extend_from_slice(&[0x4c, 0x89, 0xf9]); // mov rcx,r15
    c.extend_from_slice(&[0x48, 0xb8]); // mov rax, imm64
    c.extend_from_slice(&appel.to_le_bytes());
    c.extend_from_slice(&[0xff, 0xd0]); // call rax
    for i in 0..6u8 {
        c.extend_from_slice(&[0xf3, 0x0f, 0x6f, 0x44 + (i << 3), 0x24, 0x20 + i * 0x10]); // movdqu xmmi, [rsp+20h+16i]
    }
    c.extend_from_slice(&[0x48, 0x81, 0xc4, 0x80, 0x00, 0x00, 0x00]); // add rsp,80h
    c.extend_from_slice(&[0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58]); // pop r11 r10 r9 r8 rdx rcx rax
    c.push(0x9d); // popfq
    c.extend_from_slice(&[0xff, 0x25, 0, 0, 0, 0]); // jmp [rip]
    c.extend_from_slice(&retour.to_le_bytes());
    c
}

unsafe fn ecrire(at: usize, octets: &[u8]) -> bool {
    let mut old = 0u32;
    if win::VirtualProtect(at as *mut std::ffi::c_void, octets.len(), win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return false;
    }
    std::ptr::copy_nonoverlapping(octets.as_ptr(), at as *mut u8, octets.len());
    win::VirtualProtect(at as *mut std::ffi::c_void, octets.len(), old, &mut old);
    win::FlushInstructionCache(win::GetCurrentProcess(), at as *const std::ffi::c_void, octets.len());
    true
}

/// Une partie se charge (nouvelle, sauvegarde ou rechargement complet) : ses contrôles repartent de zéro,
/// et les journaux d'ici et de `loyaute` retrouvent toutes leurs lignes.
pub fn nouvelle_partie() {
    recommencer();
    loyaute::nouvelle_partie();
}

/// Avant l'appel au gestionnaire d'origine : voir [`demandee`].
fn avant_l_appel() {
    DEMANDEE.store(false, Ordering::Relaxed);
}

/// Le gestionnaire d'origine a demandé l'instantané complet.
unsafe fn demandee(_mgr: usize) -> bool {
    DEMANDEE.load(Ordering::Relaxed)
}

/// Remplace l'appel du gestionnaire d'origine à la demande de l'instantané complet.
unsafe extern "C-unwind" fn demander(mgr: usize) -> usize {
    DEMANDEE.store(true, Ordering::Relaxed);
    fonction::<Fn1>(REQUEST_FN.load(Ordering::Relaxed))(mgr)
}

/// Détour posé : où trouver les parties réseau, et la recherche de celle d'un gestionnaire.
pub fn partie_reseau() -> Option<(usize, usize)> {
    let (net, find) = (NET.load(Ordering::Relaxed), NET_FIND.load(Ordering::Relaxed));
    (net != 0 && find != 0).then_some((net, find))
}

/// La partie réseau du gestionnaire de synchro `mgr` : (son numéro, la partie), détour posé.
pub unsafe fn partie_de(mgr: usize) -> Option<(u32, usize)> {
    let (parties, chercher) = partie_reseau()?;
    let id = rd::<u32>(mgr + MGR_SESSION);
    match fonction::<FnU32>(chercher)(rd::<usize>(parties), id) {
        0 => None,
        net => Some((id, net)),
    }
}

/// Appelé par DllMain : aucun code de l'exe n'a encore tourné.
pub fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("in-place creation: not installed (actif=off)");
        return;
    }
    let on = enabled(&cfg);
    unsafe {
        let module = win::GetModuleHandleW(std::ptr::null()) as usize;
        let Some(img) = Image::mapped(module) else { return };
        let s = match locate(&img) {
            Ok(s) => s,
            Err(e) => {
                log(&format!("in-place creation: unknown exe ({e}), not installed"));
                return;
            }
        };
        let at = |r: u32| module + r as usize;
        // Relais de l'appel à la demande : jmp [rip+0] ; dq détour.
        let Some(page) = crate::patch::alloc_near(module) else {
            log("in-place creation: no memory within 2 GB of the exe, not installed");
            return;
        };
        let mut code = vec![0xff, 0x25, 0, 0, 0, 0];
        code.extend_from_slice(&(demander as Fn1 as usize as u64).to_le_bytes());
        std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
        let Some(rel) = crate::patch::rel32(at(s.request_call), page) else {
            log("in-place creation: relay out of range, not installed");
            return;
        };
        // Caverne de la décision, plus loin dans la même page. Inerte tant que le gestionnaire n'est
        // pas remplacé (`FIN` à 0) : posée d'abord, l'échec ne laisse rien d'autre de modifié.
        let site = at(s.decision);
        let cave = page + CAVE;
        let origine: [u8; DECISION_LONG] = rd(site);
        let code = caverne_decision(&origine, decision as FnDecision as usize as u64, (site + DECISION_LONG) as u64);
        std::ptr::copy_nonoverlapping(code.as_ptr(), cave as *mut u8, code.len());
        let Some(rel_cave) = crate::patch::rel32(site, cave) else {
            log("in-place creation: decision relay out of range, not installed");
            return;
        };
        let mut saut = [0x90u8; DECISION_LONG];
        saut[0] = 0xe9;
        saut[1..5].copy_from_slice(&rel_cave.to_le_bytes());
        if !ecrire(site, &saut) {
            log("in-place creation: handler code not writable, not installed");
            return;
        }
        REQUEST_FN.store(at(s.request), Ordering::Relaxed);
        HANDLER_FN.store(rd::<usize>(at(s.slot)), Ordering::Relaxed);
        FACTORY_PTR.store(at(s.factory), Ordering::Relaxed);
        for (f, r) in FLUX_FNS.iter().zip(s.flux) {
            f.store(at(r), Ordering::Relaxed);
        }
        if !exe::write_slot(at(s.slot), gestionnaire as Fn2 as usize) {
            log("in-place creation: handler table not writable, not installed");
            return;
        }
        crate::patch::write_rel32(at(s.request_call), rel);
        NET.store(at(s.net), Ordering::Relaxed);
        NET_FIND.store(at(s.net_find), Ordering::Relaxed);
        ACTIVE.store(on, Ordering::Relaxed);
        if !on {
            log("in-place creation: an object on one side only needs a full reload (creation_sur_place=off)");
            return;
        }
        let ghidra = |r: u32| r as u64 + 0x1_4000_0000;
        log(&format!(
            "in-place creation: objects on one side only are built or removed on the client (handler {:#x}, slot {:#x}, decision {:#x})",
            ghidra(s.handler),
            ghidra(s.slot),
            ghidra(s.decision)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_cave() {
        let origine = [0x4c, 0x8b, 0xbd, 0x80, 0x03, 0x00, 0x00];
        let c = caverne_decision(&origine, 0x1122_3344_5566_7788, 0x1_407f_3a8c);
        assert_eq!(c[..7], origine);
        // Huit poussées (drapeaux compris) puis 0x80 : la pile reste alignée sur 16 à l'appel.
        assert_eq!(c[7..19], [0x9c, 0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53]);
        assert_eq!(c[19..26], [0x48, 0x81, 0xec, 0x80, 0x00, 0x00, 0x00]);
        let appel = 26 + 6 * 6;
        assert_eq!(c[appel..appel + 5], [0x4c, 0x89, 0xf9, 0x48, 0xb8]);
        assert_eq!(c[appel + 5..appel + 13], 0x1122_3344_5566_7788u64.to_le_bytes());
        assert_eq!(c[appel + 13..appel + 15], [0xff, 0xd0]);
        let fin = c.len() - 14;
        assert_eq!(c[fin - 12..fin], [0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58, 0x9d]);
        assert_eq!(c[fin..fin + 6], [0xff, 0x25, 0, 0, 0, 0]);
        assert_eq!(c[fin + 6..], 0x1_407f_3a8cu64.to_le_bytes());
        assert!(CAVE + c.len() <= 0x1000);
    }

    const EXE_DIR: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam";
    /// Attendus, dans l'ordre de `crate::test_exe` (1.0.12.74, 1.0.12.58 puis 1.0.12.54 d'Epic Games ; DX12
    /// puis DX11).
    const EXPECTED: [(&str, Sites); 6] = [
        (
            "CivilizationVI_DX12.exe",
            Sites {
                handler: 0x7f_3550,
                slot: 0x104_eb20,
                net: 0x239_2ef8,
                net_find: 0x7f_b770,
                flux: [0x99_fef0, 0x9a_00a0, 0xf1_fe20, 0x99_ff80],
                factory: 0xfca_3968,
                request: 0x7f_84e0,
                request_call: 0x7f_62dd,
                decision: 0x7f_4c95,
            },
        ),
        (
            "CivilizationVI.exe",
            Sites {
                handler: 0x7f_2340,
                slot: 0x103_f5e0,
                net: 0x235_b878,
                net_find: 0x7f_a670,
                flux: [0x99_1580, 0x99_1730, 0x99_18d0, 0x99_1610],
                factory: 0x355_3fe8,
                request: 0x7f_72d0,
                request_call: 0x7f_50cd,
                decision: 0x7f_3a85,
            },
        ),
        (
            "CivilizationVI_DX12.exe",
            Sites {
                handler: 0x7e_dae0,
                slot: 0x104_9850,
                net: 0x238_ddf8,
                net_find: 0x7f_5e30,
                flux: [0x99_9b70, 0x99_9d10, 0xf1_aed0, 0x99_9c00],
                factory: 0xfc9_e868,
                request: 0x7f_2a70,
                request_call: 0x7f_086d,
                decision: 0x7e_f225,
            },
        ),
        (
            "CivilizationVI.exe",
            Sites {
                handler: 0x7e_d5a0,
                slot: 0x103_9320,
                net: 0x235_57f8,
                net_find: 0x7f_57c0,
                flux: [0x98_ca50, 0x98_cbf0, 0x98_ce10, 0x98_cae0],
                factory: 0x354_df68,
                request: 0x7f_2530,
                request_call: 0x7f_032d,
                decision: 0x7e_ece5,
            },
        ),
        (
            "CivilizationVI_DX12.exe",
            Sites {
                handler: 0x7c_6480,
                slot: 0x100_2dd8,
                net: 0x234_3470,
                net_find: 0x7c_e570,
                flux: [0x95_a560, 0x95_a710, 0x95_a850, 0x95_a5f0],
                factory: 0xfc5_3558,
                request: 0x7c_b410,
                request_call: 0x7c_920d,
                decision: 0x7c_7bc5,
            },
        ),
        (
            "CivilizationVI.exe",
            Sites {
                handler: 0x7c_3710,
                slot: 0xff_3838,
                net: 0x230_bdf0,
                net_find: 0x7c_b690,
                flux: [0x94_b6e0, 0x94_b880, 0x94_ba20, 0x94_b770],
                factory: 0x350_3c58,
                request: 0x7c_86a0,
                request_call: 0x7c_649d,
                decision: 0x7c_4e55,
            },
        ),
    ];

    #[test]
    fn sites_in_installed_exes() {
        let mut seen = 0;
        for (i, (name, sites)) in EXPECTED.iter().enumerate() {
            let path = crate::test_exe(EXE_DIR, i, name);
            let Ok(file) = std::fs::read(&path) else {
                eprintln!("{path} missing, skipped");
                continue;
            };
            seen += 1;
            let found = Image::file(&file).ok_or_else(|| "not a PE file".to_string()).and_then(|img| locate(&img));
            let found = found.unwrap_or_else(|e| panic!("{path}: {e}"));
            eprintln!("{path}: {found:x?}");
            assert_eq!(&found, sites, "{path}");
        }
        if seen == 0 {
            eprintln!("no game exe found, test skipped");
        }
    }
}
