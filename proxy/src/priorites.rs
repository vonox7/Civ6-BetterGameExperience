//! Merveilles mondiales et personnages illustres disputés au passage de tour : au plus méritant, pas
//! au premier du salon ; victoire culturelle testée une seule fois, après le tour de tous. Option de partie « Fair Wonders & Great People (BGE) » (`BGD_PRIORITES_TOUR`,
//! startup_proxy/src/option_partie.lua), décochée par défaut, et correctif POL : il change la
//! simulation, il n'est appliqué que si l'option est cochée (`pol::priorites_tour`) et si tous les
//! joueurs ont le proxy (`pol::actifs`). Analyses : priorites_tour/merveilles.md, personnages.md et
//! culturelle.md ; les règles, sans accès au jeu, sont dans priorites_regle.rs et priorites_culture.rs.
//!
//! En tours simultanés, `Game_Processor` (`18004afc0`) fait le tour de production de tous les humains
//! dans une même boucle, par identifiant de joueur, donc dans l'ordre du salon :
//! - la première ville qui atteint le coût d'une merveille la crée, et le jeu la retire aussitôt des
//!   autres files ;
//! - chaque gain de points cherche le meilleur candidat pour un personnage (`18020d530`), alors que
//!   les suivants n'ont pas encore reçu les leurs : le premier du salon est désigné.
//!
//! Cinq détours, posés dans tous les cas ; sans l'option ou sans POL, ils appellent l'originale :
//! - `180344a30` (`TurnManager`, le tour d'un joueur ; `premier` : il ne l'a pas encore fait ce tour)
//!   entoure le tour de chaque humain (`REPORT`). Quand plus aucun humain n'est attendu, il départage
//!   les merveilles, puis désigne les personnages. Son appelante `18005ca80` conviendrait aussi, mais
//!   elle n'existe pas sous macOS : le départage doit avoir lieu au même instant partout. Elle a déjà
//!   effacé les drapeaux du joueur et n'envoie ensuite qu'un événement (`0x8953f126`), sans gain
//!   de points ni de production vu dans GameCore.
//! - `1800f5080` (AddProgress) : la production d'une ville sur une merveille disputée est différée,
//!   l'appel entier, puis rejouée par l'originale, le plus gros excédent d'abord. Le jeu fait donc
//!   lui-même la création, le débordement et les 50 % rendus aux perdants.
//! - `1800fc330` (production du tour) : la production dépend du type de l'élément en tête, qui aura pu
//!   changer au rejeu. Celles d'une unité et d'un quartier sont calculées à l'entrée, car l'originale
//!   remet ensuite à zéro des bonus que lit ce calcul (`ville+0x6f0`, `+0x708`, `+0x7e0`).
//! - `18020d530` (points de personnage changés) : sans effet pour un humain pendant son tour. Un
//!   humain désigné plus tôt garde une réservation provisoire face aux IA, réattribuée ensuite.
//!
//! - `18089dea0` (visiteurs d'un attaquant contre touristes domestiques d'un défenseur) : « non remplie »
//!   tant qu'un majeur, IA comprise, doit faire son tour. À la sortie du dernier `180344a30`, après les
//!   merveilles et les personnages, les touristes sont recalculés et la victoire testée
//!   (priorites_culture.rs). Aucun autre moment du jeu ne teste cette victoire.
//!
//! Aucun appel différé ne survit à une passe de `Game_Processor` : `coalesce` appelle `apres_passe` à
//! la fin de la plus externe, qui départage ce qui resterait. Rien n'est différé hors d'une passe, ni
//! dans une passe lancée par un tour parti hors d'elle (`avant_passe`). L'état est vide entre deux
//! messages, donc absent des sauvegardes. Les IA jouent avant les humains, comme d'origine, et ne
//! sont jamais différées ni comparées.
//!
//! Tout ou rien : les octets des sites et de chaque fonction appelée sont vérifiés avant de poser le
//! premier détour ; au moindre écart, aucun n'est posé et les correctifs POL de cette machine sont
//! coupés (`ST_POL`), option cochée ou non : elle n'est connue qu'au chargement de la partie, et une
//! machine incapable de l'appliquer ne doit pas s'annoncer compatible dans le salon. Versions
//! 1.0.12.58, 1.0.12.74 et 1.0.12.54 (Epic). Pas de réglage local, l'option de partie vaut pour tous :
//! seuls les builds de diagnostic (feature `diag`) lisent `priorites_tour=on|off` (on par défaut).

use crate::exe::rd;
use crate::patch::{self, Site};
use crate::priorites_culture::{self as culture, Drapeaux, Suivi};
use crate::priorites_regle::{self as regle, Avancement, Candidat, Differe, Issue, Raison, Tete};
use crate::{coalesce, log, pol};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

/// Tour d'un joueur.
const TOUR: Site = Site {
    name: "player turn",
    address: 0x1_8034_4a30,
    // mov rax,rsp ; mov [rax+8],rcx ; push rbp ; push r13 ; lea rbp,[rax-5f] (recopiés), puis
    // sub rsp,98 ; mov r13,rcx ; test dl,dl (premier) ; jz ; mov rdx,[r13+0] (le joueur) ;
    // mov [rax+10],rbx : le saut de retour doit garder rax, `jmp [rip+0]` n'y touche pas.
    expected: &[
        0x48, 0x8b, 0xc4, 0x48, 0x89, 0x48, 0x08, 0x55, 0x41, 0x55, 0x48, 0x8d, 0x68, 0xa1, 0x48, 0x81,
        0xec, 0x98, 0x00, 0x00, 0x00, 0x4c, 0x8b, 0xe9, 0x84, 0xd2, 0x0f, 0x84, 0x27, 0x05, 0x00, 0x00,
        0x49, 0x8b, 0x55, 0x00, 0x48, 0x89, 0x58, 0x10,
    ],
    copy: (0, 14),
    resume: 14,
};

/// Production du tour d'une ville.
const PRODUCTION: Site = Site {
    name: "city turn production",
    address: 0x1_800f_c330,
    // mov [rsp+18],rbx ; push rbp, rsi, rdi, r14, r15 ; lea rbp,[rsp-37] (recopiés) ; sub rsp,f0
    expected: &[
        0x48, 0x89, 0x5c, 0x24, 0x18, 0x55, 0x56, 0x57, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0x6c, 0x24,
        0xc9, 0x48, 0x81, 0xec, 0xf0, 0x00, 0x00, 0x00,
    ],
    copy: (0, 17),
    resume: 17,
};

/// AddProgress : verse une production à l'élément en tête de file.
const PROGRES: Site = Site {
    name: "production progress",
    address: 0x1_800f_5080,
    // mov [rsp+20],rsi ; push rbp, r12, r13, r14, r15 (recopiés) ; lea rbp,[rsp-20] ; sub rsp,120
    expected: &[
        0x48, 0x89, 0x74, 0x24, 0x20, 0x55, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d,
        0x6c, 0x24, 0xe0, 0x48, 0x81, 0xec, 0x20, 0x01, 0x00, 0x00,
    ],
    copy: (0, 14),
    resume: 14,
};

/// Points de personnage changés : désignation du réclamant.
const POINTS: Site = Site {
    name: "great person points",
    address: 0x1_8020_d530,
    // test rdx,rdx / jz <ret> : refait par le détour, car le saut relatif ne se recopie pas. Puis
    // mov [rsp+18],r8d (recopié) ; mov [rsp+10],rdx ; push rbx ; push r12 ; sub rsp,58 ; mov r12,rcx
    expected: &[
        0x48, 0x85, 0xd2, 0x0f, 0x84, 0x45, 0x01, 0x00, 0x00, 0x44, 0x89, 0x44, 0x24, 0x18, 0x48, 0x89,
        0x54, 0x24, 0x10, 0x53, 0x41, 0x54, 0x48, 0x83, 0xec, 0x58, 0x4c, 0x8b, 0xe1,
    ],
    copy: (9, 14),
    resume: 14,
};

/// Exigence `REQUIREMENT_TOURISTS_EXCEED_STAYCATIONERS` d'un couple (attaquant, défenseur) : 0 remplie,
/// 1 non. D'autres exigences ont le même début : `indirections` vérifie que c'est la bonne.
const EXIGENCE: Site = Site {
    name: "culture victory requirement",
    address: 0x1_8089_dea0,
    // mov [rsp+8],rbx ; mov [rsp+10],rsi ; push rdi ; sub rsp,40 (recopiés) ; movups xmm0,[rip+…] (clé) ;
    // mov rbx,rcx ; lea rdx,[rsp+20] ; mov rcx,[rcx+30] (attaquant) ; mov r8b,1 ; movups [rsp+20],xmm0 ;
    // mov rax,[rcx] ; call [rax+10]
    expected: &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x74, 0x24, 0x10, 0x57, 0x48, 0x83, 0xec, 0x40, 0x0f,
        0x10, 0x05, 0x42, 0xc6, 0x1f, 0x00, 0x48, 0x8b, 0xd9, 0x48, 0x8d, 0x54, 0x24, 0x20, 0x48, 0x8b,
        0x49, 0x30, 0x41, 0xb0, 0x01, 0x0f, 0x11, 0x44, 0x24, 0x20, 0x48, 0x8b, 0x01, 0xff, 0x50, 0x10,
    ],
    copy: (0, 15),
    resume: 15,
};

const SITES: [Site; 5] = [TOUR, PRODUCTION, PROGRES, POINTS, EXIGENCE];

/// Fonctions appelées et instructions dont dépendent les lectures de ce module.
#[rustfmt::skip]
const CONTEXTE: [(u64, &[u8]); 32] = [
    // DoTurn du joueur, seule appelante de `TurnManager` : elle lit puis efface les drapeaux
    // `180b8adb0` et `180b8adf0`, ne va plus loin que si le premier était levé, et passe l'ancienne
    // valeur du second en `premier`, avec `joueur+0x788` pour `TurnManager`.
    (0x1_8005_ca80, &[
        0x40, 0x57, 0x48, 0x83, 0xec, 0x30, 0x48, 0x63, 0x81, 0xd8, 0x00, 0x00, 0x00, 0x48, 0x8b, 0xf9,
        0x48, 0x8d, 0x0d, 0x69, 0x35, 0xfa, 0xff, 0x80, 0xbc, 0x08, 0xb0, 0xad, 0xb8, 0x00, 0x00, 0x74,
        0x54, 0xc6, 0x84, 0x08, 0xb0, 0xad, 0xb8, 0x00, 0x00,
    ]),
    (0x1_8005_caa9, &[
        0x48, 0x89, 0x5c, 0x24, 0x40, 0x0f, 0xb6, 0x9c, 0x08, 0xf0, 0xad, 0xb8, 0x00, 0xc6, 0x84, 0x08,
        0xf0, 0xad, 0xb8, 0x00, 0x00, 0x0f, 0xb6, 0xd3, 0x48, 0x8b, 0x8f, 0x88, 0x07, 0x00, 0x00, 0xe8,
        0x63, 0x7f, 0x2e, 0x00, 0x8b, 0x97, 0xd8, 0x00, 0x00, 0x00,
    ]),
    // Mode de tour de la phase en cours (`180b617c0`), `TURNMODE_SEQUENTIAL` sans phase.
    (0x1_8005_b3e0, &[
        0x8b, 0x05, 0xda, 0x63, 0xb0, 0x00, 0x83, 0xf8, 0xff, 0x74, 0x16, 0x8b, 0xc8, 0x48, 0x8b, 0x05,
        0x8c, 0xf9, 0xb2, 0x00, 0x48, 0x8b, 0x14, 0xc8, 0x48, 0x85, 0xd2, 0x74, 0x04, 0x8b, 0x42, 0x1c,
        0xc3, 0xb8, 0x60, 0xfb, 0x81, 0x56,
    ]),
    // Blocage de fin de tour d'un joueur.
    (0x1_8005_e410, &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x74, 0x24, 0x10, 0x57, 0x48, 0x83, 0xec, 0x30, 0x48,
        0x8b, 0xd9, 0xe8, 0x99, 0xe8, 0xfd, 0xff, 0x8b, 0x93, 0xd8, 0x00, 0x00, 0x00,
    ]),
    // Gestionnaire des joueurs.
    (0x1_8004_4d60, &[
        0x48, 0x8b, 0x05, 0x01, 0x5d, 0xb4, 0x00, 0x48, 0x8b, 0x80, 0x40, 0x02, 0x00, 0x00, 0xc3, 0xcc,
    ]),
    // Joueur humain.
    (0x1_802f_9820, &[
        0x48, 0x83, 0xec, 0x28, 0x8b, 0x91, 0xd8, 0x00, 0x00, 0x00, 0x48, 0x8b, 0x0d, 0x47, 0x12, 0x89,
        0x00, 0xe8, 0x2a, 0xb5, 0xe6, 0xff, 0x48, 0x8b, 0xc8,
    ]),
    // Modificateurs du joueur, puis valeur de l'un d'eux.
    (0x1_8026_10b0, &[
        0x8b, 0x15, 0xaa, 0x30, 0x90, 0x00, 0xe9, 0x15, 0xd3, 0x4c, 0x00,
    ]),
    (0x1_8026_10f0, &[
        0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0xd9, 0x8b, 0xca, 0xe8, 0x20, 0xf6, 0xf4, 0xff,
        0x8b, 0xd0, 0x83, 0xf8, 0xff,
    ]),
    // Table des bâtiments.
    (0x1_807d_04a0, &[
        0x48, 0x83, 0xec, 0x28, 0xe8, 0x27, 0x49, 0x87, 0xff, 0x48, 0x05, 0x20, 0x04, 0x00, 0x00, 0x48,
        0x83, 0xc4, 0x28,
    ]),
    // Accès en écriture d'une variable synchronisée.
    (0x1_8072_a920, &[
        0x40, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8b, 0x41, 0x08, 0x48, 0x8b, 0xd9, 0x48, 0x85, 0xc0,
        0x0f, 0x84, 0xef, 0x00, 0x00, 0x00, 0x4c, 0x8d, 0x50, 0x38,
    ]),
    // File : bâtiment en tête (nombre +0x1e0, éléments +0x1d0), type de la tête, coût.
    (0x1_800f_d080, &[
        0x83, 0xb9, 0xe0, 0x01, 0x00, 0x00, 0x00, 0x74, 0x16, 0x48, 0x8b, 0x81, 0xd0, 0x01, 0x00, 0x00,
        0x48, 0x85, 0xc0, 0x74, 0x0a, 0x83, 0x78, 0x30, 0x01,
    ]),
    (0x1_800f_d0e0, &[
        0x44, 0x8b, 0x81, 0xe0, 0x01, 0x00, 0x00, 0x83, 0xc8, 0xff, 0x45, 0x85, 0xc0, 0x74, 0x64, 0x48,
        0x8b, 0x91, 0xd0, 0x01, 0x00, 0x00, 0x48, 0x85, 0xd2,
    ]),
    (0x1_800f_ca00, &[
        0x40, 0x53, 0x55, 0x41, 0x55, 0x48, 0x83, 0xec, 0x20, 0x41, 0x8b, 0xe8, 0x4c, 0x8b, 0xe9, 0x8b,
        0xda, 0xe8, 0x8a, 0x3a, 0x6d, 0x00, 0x4c, 0x8b, 0x08,
    ]),
    // File : multiplicateurs de rivière, de case, de quartier.
    (0x1_800f_f870, &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48, 0x83, 0xec, 0x20, 0x48, 0x63, 0xda, 0x48, 0x8b, 0xf9,
        0x3b, 0x99, 0xa0, 0x02, 0x00, 0x00, 0x72, 0x0d,
    ]),
    (0x1_800f_f8e0, &[
        0x48, 0x89, 0x5c, 0x24, 0x10, 0x48, 0x89, 0x74, 0x24, 0x20, 0x57, 0x48, 0x81, 0xec, 0xa0, 0x00,
        0x00, 0x00, 0x49, 0x63, 0xf0, 0x48, 0x8b, 0xda,
    ]),
    (0x1_800f_e1e0, &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x6c, 0x24, 0x10, 0x48, 0x89, 0x74, 0x24, 0x18, 0x48,
        0x89, 0x7c, 0x24, 0x20, 0x41, 0x56, 0x48, 0x83, 0xec, 0x50,
    ]),
    // Rendement d'une ville.
    (0x1_8012_ff20, &[
        0x48, 0x8b, 0xc4, 0x48, 0x89, 0x58, 0x18, 0x48, 0x89, 0x70, 0x20, 0x55, 0x57, 0x41, 0x54, 0x41,
        0x56, 0x41, 0x57, 0x48, 0x8d, 0x68, 0xc8, 0x48, 0x81, 0xec, 0x10, 0x01, 0x00, 0x00,
    ]),
    // Personnages : éligible sans réclamant, réserver, l'instance, total des points.
    (0x1_8020_9220, &[
        0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x99, 0x00, 0x01, 0x00, 0x00, 0x48, 0x8b, 0x81,
        0x08, 0x01, 0x00, 0x00, 0x48, 0x3b, 0xd8, 0x74, 0x15,
    ]),
    (0x1_8020_a040, &[
        0x48, 0x89, 0x5c, 0x24, 0x10, 0x48, 0x89, 0x6c, 0x24, 0x18, 0x48, 0x89, 0x74, 0x24, 0x20, 0x57,
        0x48, 0x83, 0xec, 0x30, 0x48, 0x8b, 0x99, 0x00, 0x01, 0x00, 0x00,
    ]),
    (0x1_8020_a920, &[
        0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x8b, 0x1d, 0x04, 0x94, 0x95, 0x00, 0xe8, 0x1f, 0x6c, 0x74,
        0x00, 0x4c, 0x8b, 0x40, 0x08, 0x48, 0x8b, 0x48, 0x10,
    ]),
    (0x1_802e_3a90, &[
        0x4c, 0x8b, 0xca, 0x45, 0x85, 0xc0, 0x78, 0x34, 0x48, 0x8b, 0x81, 0xa8, 0x00, 0x00, 0x00, 0x48,
        0x2b, 0x81, 0xa0, 0x00, 0x00, 0x00, 0x48, 0xc1, 0xf8, 0x02,
    ]),
    // Progression : test byte [def+158h],40h (merveille), puis [file+308h].
    (0x1_8010_4af2, &[
        0xf6, 0x86, 0x58, 0x01, 0x00, 0x00, 0x40, 0x0f, 0x84, 0xb1, 0x00, 0x00, 0x00, 0x49, 0x63, 0x8d,
        0x08, 0x03, 0x00, 0x00,
    ]),
    // Progression : [def+f8h], [def+100h], [def+218h]+14h (quartier).
    (0x1_8010_4c30, &[
        0x80, 0xbe, 0xf8, 0x00, 0x00, 0x00, 0x00, 0x74, 0x37, 0x48, 0x83, 0xbe, 0x00, 0x01, 0x00, 0x00,
        0x00, 0x74, 0x2d, 0x48, 0x8b, 0x86, 0x18, 0x02, 0x00, 0x00, 0x48, 0x8d, 0x55, 0x6f, 0x49, 0x8b,
        0xcd, 0x44, 0x8b, 0x40, 0x14,
    ]),
    // Culture : joueur majeur, a rencontré, visiteurs d'un joueur, touristes que les autres lui prennent,
    // touristes d'une paire, réévaluation d'une exigence, clé d'interface des objets d'une exigence.
    (0x1_802f_9860, &[
        0x48, 0x83, 0xec, 0x28, 0x8b, 0x91, 0xd8, 0x00, 0x00, 0x00, 0x48, 0x8b, 0x0d, 0x07, 0x12, 0x89,
        0x00, 0xe8, 0xea, 0xb4, 0xe6, 0xff, 0x48, 0x8b, 0xc8, 0xe8, 0x52, 0x04, 0xe7, 0xff, 0x3d, 0xb0,
        0x18, 0x37, 0x25, 0x0f, 0x94, 0xc0,
    ]),
    (0x1_802a_6be0, &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48, 0x83, 0xec, 0x20, 0x8b, 0xda, 0x48, 0x8b, 0xf9, 0xe8,
        0x8c, 0xff, 0x05, 0x00, 0x83, 0xfb, 0x41, 0x73, 0x47, 0x48, 0x8b, 0x80, 0x48, 0x2b, 0x00, 0x00,
    ]),
    (0x1_8028_05b0, &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x6c, 0x24, 0x10, 0x48, 0x89, 0x74, 0x24, 0x18, 0x57,
        0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0xf1, 0x33, 0xff, 0xe8, 0xb2, 0x65, 0x08, 0x00, 0x48, 0x8b,
        0xa8, 0x58, 0x0b, 0x00, 0x00, 0x48, 0x8b, 0x98, 0x50, 0x0b, 0x00, 0x00, 0x48, 0x3b, 0xdd, 0x74,
    ]),
    (0x1_8027_ea50, &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x6c, 0x24, 0x10, 0x48, 0x89, 0x74, 0x24, 0x18, 0x57,
        0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0xf1, 0x33, 0xff, 0xe8, 0x12, 0x81, 0x08, 0x00, 0x48, 0x8b,
        0xa8, 0x58, 0x0b, 0x00, 0x00, 0x48, 0x8b, 0x98, 0x50, 0x0b, 0x00, 0x00, 0x48, 0x3b, 0xdd, 0x74,
    ]),
    (0x1_8028_2cb0, &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0x6c, 0x24, 0x18, 0x56, 0x57, 0x41, 0x56, 0x48, 0x83,
        0xec, 0x20, 0x48, 0x8b, 0xe9, 0x8b, 0xda, 0x8b, 0xca, 0xe8, 0x32, 0x22, 0xdc, 0xff, 0x48, 0x8b,
        0xd0, 0x48, 0x8b, 0xcd, 0x4c, 0x8b, 0xf0, 0xe8, 0x34, 0xa1, 0xff, 0xff, 0x48, 0x8b, 0x95, 0xf8,
    ]),
    (0x1_8096_a7b0, &[
        0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48, 0x83, 0xec, 0x30, 0x0f, 0x10, 0x05, 0x37, 0xfd, 0x12,
        0x00, 0x48, 0x8b, 0xd9, 0x48, 0x8b, 0xfa, 0x48, 0x8b, 0x49, 0x40, 0x48, 0x8d, 0x54, 0x24, 0x20,
        0x41, 0xb0, 0x01, 0x0f, 0x11, 0x44, 0x24, 0x20, 0x48, 0x8b, 0x01, 0xff, 0x50, 0x10, 0x48, 0x85,
    ]),
    (0x1_80a9_a4f8, &CLE_OBJET),
    // Villes d'un joueur : [joueur+6d0h], premier nœud en +d0h, suivant en +10h.
    (0x1_8036_5178, &[
        0x48, 0x8b, 0x98, 0xd0, 0x06, 0x00, 0x00, 0x48, 0x8b, 0x9b, 0xd0, 0x00, 0x00, 0x00, 0x48, 0x85,
        0xdb,
    ]),
    (0x1_8036_5556, &[
        0x48, 0x8b, 0x5b, 0x10, 0x48, 0x85, 0xdb, 0x0f, 0x85, 0x2d, 0xfc, 0xff, 0xff,
    ]),
];

// Fonctions appelées, adresses Ghidra du GameCore 1.0.12.58.
const MODE_DE_TOUR: u64 = 0x1_8005_b3e0; // () -> hachage du mode de la phase
const BLOCAGE: u64 = 0x1_8005_e410; // (joueur)
const GESTIONNAIRE: u64 = 0x1_8004_4d60; // () -> joueurs vivants en +0x50..+0x58
const EST_HUMAIN: u64 = 0x1_802f_9820; // (joueur) -> u8
const MODIFICATEURS: u64 = 0x1_8026_10b0; // (joueur) -> modificateurs
const MODIFICATEUR: u64 = 0x1_8026_10f0; // (modificateurs, hachage) -> i32
const BATIMENTS: u64 = 0x1_807d_04a0; // () -> (début, fin) des définitions
const EN_ECRITURE: u64 = 0x1_8072_a920; // (variable) -> son contenu
const TETE: u64 = 0x1_800f_d080; // (file) -> bâtiment en tête, -1 sinon
const TYPE_TETE: u64 = 0x1_800f_d0e0; // (file) -> hachage du type, -1 : projet ou file vide
const COUT: u64 = 0x1_800f_ca00; // (file, bâtiment, -1, -1) -> i32
const RIVIERE: u64 = 0x1_800f_f870; // (file, bâtiment) -> u8
const MULT_CASE: u64 = 0x1_800f_f8e0; // (file, *i32, bâtiment)
const MULT_QUARTIER: u64 = 0x1_800f_e1e0; // (file, *i32, quartier)
const RENDEMENT: u64 = 0x1_8012_ff20; // (ville, *résultat, rendement, type, 0)
const ELIGIBLE: u64 = 0x1_8020_9220; // (personnages, joueur, individu) -> u8, faux s'il a un réclamant
const RESERVER: u64 = 0x1_8020_a040; // (personnages, joueur, individu)
const PERSONNAGES: u64 = 0x1_8020_a920; // () -> Game_GreatPeople
const TOTAL_POINTS: u64 = 0x1_802e_3a90; // (points du joueur, *i32, classe)

const EST_MAJEUR: u64 = 0x1_802f_9860; // (joueur) -> u8
const A_RENCONTRE: u64 = 0x1_802a_6be0; // (diplomatie, id) -> u8
const VISITEURS: u64 = 0x1_8028_05b0; // (culture) -> i32
const PRIS: u64 = 0x1_8027_ea50; // (culture) -> i32, touristes que les autres prennent à ce joueur
const PAIRE: u64 = 0x1_8028_2cb0; // (culture, id de la cible) : recalcule les touristes pris
const REEVALUER: u64 = 0x1_8096_a7b0; // (exigence, *joueur) : teste, puis publie si l'état change

/// Tables virtuelles de l'exigence culturelle (son test est la fonction détournée) et du foncteur qui
/// l'abonne au début de tour d'un joueur ; clé des objets d'une exigence.
const VT_EXIGENCE: u64 = 0x1_80a9_1870;
const VT_EXIGENCE_TEST: usize = 0xb0;
const VT_FONCTEUR: u64 = 0x1_80ab_9fd8;
const VT_FONCTEUR_APPEL: usize = 0x10;
const CLE_OBJET: [u8; 16] = [0x49, 0x4c, 0xca, 0x3b, 0x22, 0xf4, 0xae, 0x44, 0x8a, 0x10, 0x85, 0x7b, 0x3e, 0xce, 0xfd, 0x3a];
/// mov rcx,[rcx+8] ; jmp rel32 (vers `REEVALUER`)
const FONCTEUR_APPEL: [u8; 5] = [0x48, 0x8b, 0x49, 0x08, 0xe9];

// Données : drapeaux d'un octet par joueur, puis index de phase (u32).
const TOUR_A_FAIRE: u64 = 0x1_80b8_adb0;
const PREMIER_TOUR: u64 = 0x1_80b8_adf0;
const PHASE: u64 = 0x1_80b6_17c0;
/// Octet par joueur : le jeu doit encore l'activer. Octet seul : tour de jeu fini.
const A_ACTIVER: u64 = 0x1_80b8_ae30;
const TOUR_FINI: u64 = 0x1_80b8_ab21;
/// Pointeurs : gestionnaire des joueurs, partie, paramètres globaux.
const GESTION_JOUEURS: u64 = 0x1_80b8_e140;
const PARTIE: u64 = 0x1_80b8_aa68;
const PARAMETRES: u64 = 0x1_80b8_aa70;

// Modificateurs de production d'un joueur, en pourcentage : bâtiments, merveilles.
const MOD_BATIMENTS: u32 = 0xc1a0_05d2;
const MOD_MERVEILLES: u32 = 0x5953_bf98;

// Joueur : identifiant, vivant, actif, simultané en mode dynamique, villes, points de personnages.
const J_ID: usize = 0xd8;
const J_VIVANT: usize = 0x258;
const J_ACTIF: usize = 0x288;
const J_SIMULTANE: usize = 0x2a0;
const J_VILLES: usize = 0x6d0;
const J_POINTS: usize = 0x740;
const J_DIPLOMATIE: usize = 0x6e0;
const J_CULTURE: usize = 0x6f0;
// Liste des villes : premier nœud ; nœud : ville en +0, suivant.
const VILLES_PREMIER: usize = 0xd0;
const NOEUD_SUIVANT: usize = 0x10;
// Ville : identifiant, propriétaire, file de production (variable synchronisée, puis contenu).
const V_ID: usize = 0xa8;
const V_PROPRIETAIRE: usize = 0xd8;
const V_FILE_VAR: usize = 0x10c0;
const V_FILE: usize = 0x10d0;
// File : ville, index du rendement « production », report, progression et multiplicateur par
// bâtiment, multiplicateurs des merveilles et des rivières.
const F_VILLE: usize = 0x1e8;
const F_RENDEMENT: usize = 0x1f0;
const F_REPORT: usize = 0x1f4;
const F_PROGRESSIONS: usize = 0x218;
const F_MULTIPLICATEURS: usize = 0x2a8;
const F_MERVEILLES: usize = 0x308;
const F_RIVIERES: usize = 0x30c;
// Définition d'un bâtiment : exemplaires au monde, présence et adresse du quartier, drapeaux.
const D_MAX_MONDE: usize = 0x40;
const D_QUARTIER_LU: usize = 0xf8;
const D_QUARTIER_REQUIS: usize = 0x100;
const D_DRAPEAUX: usize = 0x158;
const D_QUARTIER: usize = 0x218;
const D_MERVEILLE: u8 = 0x40;
// Personnages : variable synchronisée des entrées, début et fin du tableau ; entrée : individu,
// classe, ère, réclamant.
const G_ENTREES_VAR: usize = 0xf0;
const G_ENTREES: usize = 0x100;
const E_TAILLE: usize = 0x18;
const E_CLASSE: usize = 4;
const E_ERE: usize = 8;
const E_RECLAMANT: usize = 0x10;

// Culture d'un joueur : accumulée (24.8), touristes domestiques (variable synchronisée, puis valeur).
const C_ACCUMULEE: usize = 0x598;
const C_DOMESTIQUES_VAR: usize = 0x5a0;
const C_DOMESTIQUES: usize = 0x5b0;
// Majeurs vivants [début, fin) ; culture par touriste domestique (TOURISM_CULTURE_PER_CITIZEN).
const GJ_MAJEURS_VIVANTS: usize = 0xb50;
const P_CULTURE_PAR_TOURISTE: usize = 0x6d0;
// Signaux de la partie ; sentinelle de la liste des abonnés au début de tour ; nœud : suivant en +0,
// foncteur ; foncteur : table en +0, exigence ; exigence : attaquant, défenseur.
const PARTIE_SIGNAUX: usize = 0x280;
const S_DEBUT_DE_TOUR: usize = 0x998;
const N_FONCTEUR: usize = 0x48;
const FO_EXIGENCE: usize = 8;
const X_ATTAQUANT: usize = 0x30;
const X_DEFENSEUR: usize = 0x40;

/// Garde-fou du parcours des abonnés.
const ABONNES_MAX: usize = 100_000;
/// Le jeu a 64 emplacements de joueurs : les drapeaux sont lus dans ces bornes.
const JOUEURS: i32 = 64;
/// Garde-fou du parcours des villes d'un joueur.
const VILLES_MAX: usize = 10_000;
/// Lignes de journal au plus par partie.
const MAX_LOGS: u32 = 60;

static ENABLED: AtomicBool = AtomicBool::new(true);
static BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMP_TOUR: AtomicUsize = AtomicUsize::new(0);
static TRAMP_PRODUCTION: AtomicUsize = AtomicUsize::new(0);
static TRAMP_PROGRES: AtomicUsize = AtomicUsize::new(0);
static TRAMP_POINTS: AtomicUsize = AtomicUsize::new(0);
static TRAMP_EXIGENCE: AtomicUsize = AtomicUsize::new(0);
static LOGS: AtomicU32 = AtomicU32::new(0);

/// Premiers tours d'humains en cours, sous POL et l'option cochée. Un compteur : l'élimination
/// d'un humain peut lancer une passe complète à l'intérieur d'un tour ; seul le tour le plus externe départage.
static REPORT: AtomicU32 = AtomicU32::new(0);
/// Passe lancée par un tour parti hors d'elle : rien n'y est différé, personne ne départagerait.
static SANS_DIFFERER: AtomicBool = AtomicBool::new(false);
static PHASE_REPORT: AtomicU8 = AtomicU8::new(NORMAL);
const NORMAL: u8 = 0;
/// Départage : toute production d'un humain sur une merveille mondiale est différée.
const DEPARTAGE: u8 = 1;
/// Plafond atteint : tout est rejoué par l'originale, plus rien n'est différé.
const VIDANGE: u8 = 2;

/// Victoire culturelle : tours de majeurs en cours, IA comprises. Distinct de `REPORT`, réservé aux humains.
static SUIVI: Suivi = Suivi::new();

struct Etat {
    /// Triée par (joueur, ville).
    differes: Vec<Differe>,
    /// Joueurs dont la file a bougé pendant le départage, un bit par identifiant.
    touches: u64,
    /// Production du tour en cours : (file, valeur pour une unité, pour un quartier).
    rendements: Option<(usize, i32, i32)>,
}

/// Verrou jamais gardé pendant un appel au jeu : ses fonctions repassent par nos détours.
static ETAT: Mutex<Etat> = Mutex::new(Etat { differes: Vec::new(), touches: 0, rendements: None });

fn etat() -> MutexGuard<'static, Etat> {
    ETAT.lock().unwrap_or_else(|e| e.into_inner())
}

// "system-unwind", comme les autres détours. Le proxy est compilé avec `panic = "abort"` : rien n'est
// remis en place ici si une exception C++ du jeu traversait ces cadres.
type TourFn = unsafe extern "system-unwind" fn(usize, u8);
type ProductionFn = unsafe extern "system-unwind" fn(usize);
type ProgresFn = unsafe extern "system-unwind" fn(usize, *const i32, *const i32, u8);
type PointsFn = unsafe extern "system-unwind" fn(usize, usize, i32);
type ExigenceFn = unsafe extern "system-unwind" fn(usize) -> u32;

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// Nouvelle partie : l'état de la précédente ne vaut plus.
pub fn reset() {
    let mut e = etat();
    e.differes.clear();
    e.touches = 0;
    e.rendements = None;
    drop(e);
    REPORT.store(0, Ordering::Relaxed);
    PHASE_REPORT.store(NORMAL, Ordering::Relaxed);
    SUIVI.reset();
    LOGS.store(0, Ordering::Relaxed);
    #[cfg(feature = "diag")]
    crate::priorites_diag::reset();
}

fn journal(ligne: impl FnOnce() -> String) {
    let n = LOGS.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LOGS {
        log(&format!("turn priority: {}", ligne()));
    } else if n == MAX_LOGS {
        log("turn priority: further lines omitted for this game");
    }
}

fn gc(addr: u64) -> usize {
    BASE.load(Ordering::Relaxed) + patch::rva(addr)
}

// ------------------------------------------------------------------ joueurs

/// Joueurs du jeu, dans l'ordre de leurs identifiants.
unsafe fn joueurs() -> Vec<usize> {
    let f: unsafe extern "system-unwind" fn() -> usize = std::mem::transmute(gc(GESTIONNAIRE));
    let g = f();
    if g == 0 {
        return Vec::new();
    }
    let (debut, fin): (usize, usize) = (rd(g + 0x50), rd(g + 0x58));
    if debut == 0 {
        return Vec::new();
    }
    (debut..fin).step_by(8).map(|p| rd::<usize>(p)).filter(|&j| j != 0).collect()
}

unsafe fn id(joueur: usize) -> i32 {
    rd(joueur + J_ID)
}

unsafe fn vivant(joueur: usize) -> bool {
    rd::<u8>(joueur + J_VIVANT) != 0
}

unsafe fn actif(joueur: usize) -> bool {
    rd::<u8>(joueur + J_ACTIF) != 0
}

unsafe fn humain(joueur: usize) -> bool {
    let f: unsafe extern "system-unwind" fn(usize) -> u8 = std::mem::transmute(gc(EST_HUMAIN));
    f(joueur) != 0
}

unsafe fn joueur_par_id(cherche: i32) -> Option<usize> {
    joueurs().into_iter().find(|&j| id(j) == cherche)
}

/// Humains vivants et actifs qui n'ont pas encore fait leur premier tour de production.
unsafe fn attendus() -> Vec<usize> {
    let (a_faire, premier) = (gc(TOUR_A_FAIRE), gc(PREMIER_TOUR));
    joueurs()
        .into_iter()
        .filter(|&j| {
            let i = id(j);
            (0..JOUEURS).contains(&i)
                && vivant(j)
                && actif(j)
                && rd::<u8>(a_faire + i as usize) != 0
                && rd::<u8>(premier + i as usize) != 0
                && humain(j)
        })
        .collect()
}

/// Recalcule ce qui bloque la fin de tour de ces joueurs (un bit par identifiant), comme le jeu juste
/// après leur tour : notifications, choix de production, personnage à prendre.
unsafe fn rafraichir(touches: u64) {
    if touches == 0 {
        return;
    }
    let f: unsafe extern "system-unwind" fn(usize) = std::mem::transmute(gc(BLOCAGE));
    for j in joueurs() {
        let i = id(j);
        if (0..JOUEURS).contains(&i) && touches & (1 << i) != 0 && vivant(j) && actif(j) {
            f(j);
        }
    }
}

fn bit(joueur: i32) -> u64 {
    if (0..JOUEURS).contains(&joueur) { 1 << joueur } else { 0 }
}

// ------------------------------------------------------------------ villes et files

unsafe fn villes(joueur: usize) -> Vec<usize> {
    let mut v = Vec::new();
    let liste: usize = rd(joueur + J_VILLES);
    if liste == 0 {
        return v;
    }
    let mut noeud: usize = rd(liste + VILLES_PREMIER);
    while noeud != 0 && v.len() < VILLES_MAX {
        let ville: usize = rd(noeud);
        if ville != 0 {
            v.push(ville);
        }
        noeud = rd(noeud + NOEUD_SUIVANT);
    }
    v
}

/// La ville d'un appel différé, si elle existe encore et n'a pas changé de main.
unsafe fn ville_de(joueur: i32, ville: u32) -> Option<usize> {
    villes(joueur_par_id(joueur)?).into_iter().find(|&v| rd::<u32>(v + V_ID) == ville && rd::<i32>(v + V_PROPRIETAIRE) == joueur)
}

unsafe fn batiment_en_tete(file: usize) -> i32 {
    let f: unsafe extern "system-unwind" fn(usize) -> i32 = std::mem::transmute(gc(TETE));
    f(file)
}

/// Définition du bâtiment `w` si c'est une merveille mondiale.
unsafe fn merveille_mondiale(w: i32) -> Option<usize> {
    if w < 0 {
        return None;
    }
    let f: unsafe extern "system-unwind" fn() -> usize = std::mem::transmute(gc(BATIMENTS));
    let table = f();
    if table == 0 {
        return None;
    }
    let (debut, fin): (usize, usize) = (rd(table), rd(table + 8));
    let entree = debut + 8 * w as usize;
    if debut == 0 || entree >= fin {
        return None;
    }
    let def: usize = rd(entree);
    (def != 0 && rd::<u8>(def + D_DRAPEAUX) & D_MERVEILLE != 0 && rd::<i32>(def + D_MAX_MONDE) == 1).then_some(def)
}

/// Production du tour de la ville pour ce type d'élément. Lecture seule : sans dernier argument, le
/// calcul du jeu ne remplit que la structure.
unsafe fn rendement(ville: usize, file: usize, type_tete: u32) -> i32 {
    #[repr(C, align(16))]
    struct Resultat([u8; regle::TAILLE_RENDEMENT]);
    let mut t = Resultat([0; regle::TAILLE_RENDEMENT]);
    let f: unsafe extern "system-unwind" fn(usize, *mut Resultat, i32, u32, usize) -> usize = std::mem::transmute(gc(RENDEMENT));
    f(ville, &mut t, rd(file + F_RENDEMENT), type_tete, 0);
    regle::rendement(&t.0)
}

/// Excédent de la merveille `w`, en tête de cette file, si `production` y était versée maintenant.
unsafe fn excedent(joueur: usize, file: usize, w: i32, def: usize, production: i32) -> Option<i32> {
    let (progressions, multiplicateurs): (usize, usize) = (rd(file + F_PROGRESSIONS), rd(file + F_MULTIPLICATEURS));
    if progressions == 0 || multiplicateurs == 0 {
        return None;
    }
    let cout: unsafe extern "system-unwind" fn(usize, i32, i32, i32) -> i32 = std::mem::transmute(gc(COUT));
    let riviere: unsafe extern "system-unwind" fn(usize, i32) -> u8 = std::mem::transmute(gc(RIVIERE));
    let mult: unsafe extern "system-unwind" fn(usize, *mut i32, i32) -> usize = std::mem::transmute(gc(MULT_CASE));
    let mult_quartier: unsafe extern "system-unwind" fn(usize, *mut i32, i32) -> usize = std::mem::transmute(gc(MULT_QUARTIER));
    let modificateurs: unsafe extern "system-unwind" fn(usize) -> usize = std::mem::transmute(gc(MODIFICATEURS));
    let modificateur: unsafe extern "system-unwind" fn(usize, u32) -> i32 = std::mem::transmute(gc(MODIFICATEUR));

    let mut case = 0;
    mult(file, &mut case, w);
    let quartier: usize = rd(def + D_QUARTIER);
    let quartier = (rd::<u8>(def + D_QUARTIER_LU) != 0 && rd::<usize>(def + D_QUARTIER_REQUIS) != 0 && quartier != 0).then(|| {
        let mut m = 0;
        mult_quartier(file, &mut m, rd(quartier + 0x14));
        m
    });
    let mods = modificateurs(joueur);
    Some(regle::excedent(&Avancement {
        progression: rd(progressions + 4 * w as usize),
        production,
        reserve: rd(file + F_REPORT),
        cout: cout(file, w, -1, -1),
        merveilles: rd(file + F_MERVEILLES),
        riviere: (riviere(file, w) != 0).then(|| rd(file + F_RIVIERES)),
        case,
        propre: rd(multiplicateurs + 4 * w as usize),
        quartier,
        joueur_batiments: modificateur(mods, MOD_BATIMENTS),
        joueur_merveilles: modificateur(mods, MOD_MERVEILLES),
    }))
}

// ------------------------------------------------------------------ merveilles : report

/// Un appel peut-il être différé en ce moment ? (Premier tour d'un humain, dans une passe.)
fn report_possible() -> bool {
    REPORT.load(Ordering::Relaxed) != 0 && !SANS_DIFFERER.load(Ordering::Relaxed) && coalesce::in_step()
}

/// Tous les humains vivants comptent, même celui dont c'est le tour (ses villes n'ont pas toutes
/// produit) et ceux qui sont passés : l'achèvement d'une autre merveille peut encore leur rendre 50 %.
/// Différer sans concurrent réel ne fait que retarder la production jusqu'au départage.
unsafe fn disputee(w: i32, joueur: i32) -> bool {
    // Copie sous verrou, lectures du jeu hors verrou.
    let cles: Vec<(i32, u32)> = etat().differes.iter().map(Differe::cle).collect();
    let differes: Vec<i32> = cles.iter().filter_map(|&(j, v)| ville_de(j, v)).map(|v| batiment_en_tete(v + V_FILE)).collect();
    let mut tetes = Vec::new();
    for j in joueurs().into_iter().filter(|&j| vivant(j) && humain(j)) {
        let i = id(j);
        tetes.extend(villes(j).into_iter().map(|v| (i, batiment_en_tete(v + V_FILE))));
    }
    regle::disputee(w, joueur, &differes, &tetes)
}

unsafe extern "system-unwind" fn hook_production(file: usize) {
    let original: ProductionFn = std::mem::transmute(TRAMP_PRODUCTION.load(Ordering::Relaxed));
    if file == 0 || PHASE_REPORT.load(Ordering::Relaxed) != NORMAL || !report_possible() {
        return original(file);
    }
    let ville: usize = rd(file + F_VILLE);
    if ville == 0 || merveille_mondiale(batiment_en_tete(file)).is_none() {
        return original(file);
    }
    let (unite, quartier) = (rendement(ville, file, regle::T_UNITE), rendement(ville, file, regle::T_QUARTIER));
    let avant = etat().rendements.replace((file, unite, quartier));
    original(file);
    etat().rendements = avant;
}

unsafe extern "system-unwind" fn hook_progres(file: usize, production: *const i32, reportable: *const i32, permis: u8) {
    let original: ProgresFn = std::mem::transmute(TRAMP_PROGRES.load(Ordering::Relaxed));
    let phase = PHASE_REPORT.load(Ordering::Relaxed);
    if phase == VIDANGE || (phase == NORMAL && !report_possible()) || file == 0 || production.is_null() || reportable.is_null() {
        return original(file, production, reportable, permis);
    }
    // Valeurs de la production du tour de cette ville : pour ce seul appel.
    let rendements = {
        let mut e = etat();
        if e.rendements.is_some_and(|r| r.0 == file) { e.rendements.take() } else { None }
    };
    let ville: usize = rd(file + F_VILLE);
    let joueur = if ville == 0 { -1 } else { rd::<i32>(ville + V_PROPRIETAIRE) };
    if phase == DEPARTAGE {
        etat().touches |= bit(joueur);
    }
    let w = batiment_en_tete(file);
    let differer = ville != 0
        && merveille_mondiale(w).is_some()
        && joueur_par_id(joueur).is_some_and(|j| humain(j))
        // La file d'une ville suivie, pas celle d'une copie : le rejeu repart de la ville.
        && file == ville + V_FILE
        && ville_de(joueur, rd(ville + V_ID)) == Some(ville)
        && (phase == DEPARTAGE || disputee(w, joueur));
    if !differer {
        return original(file, production, reportable, permis);
    }
    let p = *production;
    // Hors production du tour, c'est une récupération : elle ne dépend pas du type.
    let (unite, quartier) = rendements.map_or((p, p), |r| (r.1, r.2));
    let d = Differe { joueur, ville: rd(ville + V_ID), batiment: p, unite, quartier, reportable: *reportable, permis };
    #[cfg(feature = "diag")]
    if phase == NORMAL {
        crate::priorites_diag::appel_differe(joueur, d.ville, w, rendements.is_some());
    }
    regle::differer(&mut etat().differes, d);
}

// ------------------------------------------------------------------ merveilles : départage

/// Rejoue un appel différé par l'originale. La file est reprise par son accès en écriture, comme le
/// fait le jeu.
unsafe fn rejouer(d: &Differe, ville: usize) {
    let en_ecriture: unsafe extern "system-unwind" fn(usize) -> usize = std::mem::transmute(gc(EN_ECRITURE));
    let type_tete: unsafe extern "system-unwind" fn(usize) -> u32 = std::mem::transmute(gc(TYPE_TETE));
    let original: ProgresFn = std::mem::transmute(TRAMP_PROGRES.load(Ordering::Relaxed));
    let file = en_ecriture(ville + V_FILE_VAR);
    if file == 0 {
        return;
    }
    let production = d.production(type_tete(file));
    etat().touches |= bit(d.joueur);
    original(file, &production, &d.reportable, d.permis);
}

/// État présent d'un appel différé ; `None` si la ville est perdue.
unsafe fn candidat(d: &Differe) -> Option<Candidat> {
    let ville = ville_de(d.joueur, d.ville)?;
    let file = ville + V_FILE;
    let w = batiment_en_tete(file);
    let tete = match merveille_mondiale(w) {
        Some(def) => {
            let joueur = joueur_par_id(d.joueur)?;
            // Sans progression lisible, la production suit son cours.
            excedent(joueur, file, w, def, d.batiment).map_or(Tete::Autre, |e| Tete::Merveille { index: w, excedent: e })
        }
        None => Tete::Autre,
    };
    Some(Candidat { joueur: d.joueur, ville: d.ville, tete })
}

fn retirer(cle: (i32, u32)) -> Option<Differe> {
    let mut e = etat();
    let i = e.differes.binary_search_by_key(&cle, Differe::cle).ok()?;
    Some(e.differes.remove(i))
}

/// Verse toutes les productions différées, le plus gros excédent d'abord sur chaque merveille.
unsafe fn departager() {
    PHASE_REPORT.store(DEPARTAGE, Ordering::Relaxed);
    let mut tours = 0;
    loop {
        let differes = etat().differes.clone();
        if differes.is_empty() {
            break;
        }
        if tours == regle::PLAFOND {
            journal(|| format!("{} replays reached, {} left to the game in lobby order", tours, differes.len()));
            break;
        }
        tours += 1;
        let mut candidats = Vec::with_capacity(differes.len());
        for d in &differes {
            match candidat(d) {
                Some(c) => candidats.push(c),
                None => {
                    retirer(d.cle());
                    journal(|| format!("player {}, city {}: lost during the turn, its production is dropped", d.joueur, d.ville));
                }
            }
        }
        // Rien de jouable : toutes les villes étaient perdues, elles viennent d'être retirées.
        let Some((c, raison)) = regle::suivant(&candidats).and_then(|(i, r)| Some((*candidats.get(i)?, r))) else { continue };
        if let Raison::Gagnant(w) = raison {
            journal(|| {
                let sur: Vec<String> = candidats
                    .iter()
                    .filter_map(|c| match c.tete {
                        Tete::Merveille { index, excedent } if index == w => {
                            Some(format!("player {} city {} {:+.1}", c.joueur, c.ville, regle::lisible(excedent)))
                        }
                        _ => None,
                    })
                    .collect();
                format!("wonder {w}: production over cost [{}], goes to player {}", sur.join(", "), c.joueur)
            });
        }
        #[cfg(feature = "diag")]
        let annonce = match raison {
            Raison::Gagnant(w) => crate::priorites_diag::merveille(w, &candidats, (c.joueur, c.ville)).map(|dire| (w, dire)),
            _ => None,
        };
        // La ville est cherchée de nouveau : rien n'a été rejoué depuis, mais aucun pointeur n'est gardé.
        if let (Some(d), Some(ville)) = (retirer((c.joueur, c.ville)), ville_de(c.joueur, c.ville)) {
            rejouer(&d, ville);
        }
        // Achevée : elle n'est plus en tête de la file du gagnant.
        #[cfg(feature = "diag")]
        if let Some((w, dire)) = annonce {
            dire(ville_de(c.joueur, c.ville).is_some_and(|v| batiment_en_tete(v + V_FILE) != w));
        }
    }
    PHASE_REPORT.store(VIDANGE, Ordering::Relaxed);
    let reste = std::mem::take(&mut etat().differes);
    for d in &reste {
        if let Some(ville) = ville_de(d.joueur, d.ville) {
            rejouer(d, ville);
        }
    }
    PHASE_REPORT.store(NORMAL, Ordering::Relaxed);
    #[cfg(feature = "diag")]
    crate::priorites_diag::fin_departage();
    let touches = std::mem::take(&mut etat().touches);
    rafraichir(touches);
}

// ------------------------------------------------------------------ personnages illustres

unsafe extern "system-unwind" fn hook_points(personnages: usize, joueur: usize, classe: i32) {
    if joueur == 0 {
        return; // Début de l'originale, non recopié.
    }
    if REPORT.load(Ordering::Relaxed) != 0 && humain(joueur) {
        #[cfg(feature = "diag")]
        noter_points(personnages, joueur, classe);
        return; // `designer_tous` relira les points de tous.
    }
    let original: PointsFn = std::mem::transmute(TRAMP_POINTS.load(Ordering::Relaxed));
    original(personnages, joueur, classe)
}

/// Diagnostic : refait la désignation du jeu (`18020d530`) au moment d'un gain de points, sans rien écrire.
#[cfg(feature = "diag")]
unsafe fn noter_points(gp: usize, joueur: usize, classe: i32) {
    let eligible: unsafe extern "system-unwind" fn(usize, i32, i32) -> u8 = std::mem::transmute(gc(ELIGIBLE));
    let total: unsafe extern "system-unwind" fn(usize, *mut i32, i32) -> usize = std::mem::transmute(gc(TOTAL_POINTS));
    let (debut, fin): (usize, usize) = (rd(gp + G_ENTREES), rd(gp + G_ENTREES + 8));
    // Une entrée par classe, rangée à son index.
    let entree = debut + classe.max(0) as usize * E_TAILLE;
    if debut == 0 || classe < 0 || entree + E_TAILLE > fin || rd::<i32>(entree) == -1 {
        return;
    }
    let individu: i32 = rd(entree);
    let mut eligibles = Vec::new();
    for j in joueurs() {
        let points: usize = rd(j + J_POINTS);
        if points != 0 && eligible(gp, id(j), individu) != 0 {
            let mut t = i32::MIN;
            total(points, &mut t, classe);
            eligibles.push((id(j), t));
        }
    }
    let departage = PHASE_REPORT.load(Ordering::Relaxed) != NORMAL;
    crate::priorites_diag::points(individu, id(joueur), crate::priorites_diag::meilleur_du_jeu(&eligibles), departage);
}

unsafe fn reattribution() -> bool {
    let mode: unsafe extern "system-unwind" fn() -> u32 = std::mem::transmute(gc(MODE_DE_TOUR));
    let mut simultanes = Vec::new();
    for j in joueurs() {
        if vivant(j) && humain(j) {
            simultanes.push(rd::<u8>(j + J_SIMULTANE) != 0);
        }
    }
    regle::reattribution(rd(gc(PHASE)), mode(), &simultanes)
}

/// Propose chaque personnage à l'humain qui a le plus de points, tous les gains du tour étant faits.
unsafe fn designer_tous() {
    let instance: unsafe extern "system-unwind" fn() -> usize = std::mem::transmute(gc(PERSONNAGES));
    let en_ecriture: unsafe extern "system-unwind" fn(usize) -> usize = std::mem::transmute(gc(EN_ECRITURE));
    let eligible: unsafe extern "system-unwind" fn(usize, i32, i32) -> u8 = std::mem::transmute(gc(ELIGIBLE));
    let total: unsafe extern "system-unwind" fn(usize, *mut i32, i32) -> usize = std::mem::transmute(gc(TOTAL_POINTS));
    let reserver: unsafe extern "system-unwind" fn(usize, i32, i32) = std::mem::transmute(gc(RESERVER));
    let gp = instance();
    if gp == 0 {
        return;
    }
    // Adresse de l'entrée `i`, relue à chaque usage : le jeu peut déplacer le tableau.
    let entree = |i: usize| {
        let (debut, fin): (usize, usize) = (rd(gp + G_ENTREES), rd(gp + G_ENTREES + 8));
        let e = debut + i * E_TAILLE;
        (debut != 0 && e + E_TAILLE <= fin).then_some(e)
    };
    // Écriture simple du réclamant, comme le refus d'un personnage : la variable est d'abord notée
    // comme modifiée.
    let ecrire = |i: usize, joueur: i32| {
        let vecteur = en_ecriture(gp + G_ENTREES_VAR);
        if vecteur != 0 && entree(i).is_some() {
            *((rd::<usize>(vecteur) + i * E_TAILLE + E_RECLAMANT) as *mut i32) = joueur;
        }
    };
    let reattribution = reattribution();
    let mut touches = 0;
    let mut i = 0;
    while let Some(e) = entree(i) {
        let rang = i;
        i += 1;
        let (individu, classe, ere): (i32, i32, i32) = (rd(e), rd(e + E_CLASSE), rd(e + E_ERE));
        let ancien: i32 = rd(e + E_RECLAMANT);
        if individu == -1 || classe == -1 || ere == -1 {
            continue;
        }
        let ancien_humain = ancien != -1 && joueur_par_id(ancien).is_some_and(|j| humain(j));
        if !regle::examiner(ancien, ancien_humain, reattribution) {
            continue;
        }
        if ancien != -1 {
            // Tant qu'il a un réclamant, le jeu refuse les autres.
            ecrire(rang, -1);
        }
        let mut eligibles = Vec::new();
        for j in joueurs() {
            if vivant(j) && humain(j) && eligible(gp, id(j), individu) != 0 {
                let points: usize = rd(j + J_POINTS);
                if points != 0 {
                    let mut t = i32::MIN;
                    total(points, &mut t, classe);
                    eligibles.push((id(j), t));
                }
            }
        }
        match regle::issue(ancien, regle::reclamant(&eligibles)) {
            Issue::Inchange => {
                if ancien != -1 {
                    ecrire(rang, ancien);
                    #[cfg(feature = "diag")]
                    crate::priorites_diag::personnage(individu, ancien, &eligibles, ancien, true);
                }
            }
            Issue::Designer(j) => {
                reserver(gp, j, individu);
                let pris = entree(rang).is_some_and(|e| rd::<i32>(e) == individu && rd::<i32>(e + E_RECLAMANT) == j);
                #[cfg(feature = "diag")]
                crate::priorites_diag::personnage(individu, ancien, &eligibles, j, pris);
                if !pris {
                    // Refusé par le jeu : la réservation d'avant est remise.
                    if ancien != -1 && entree(rang).is_some_and(|e| rd::<i32>(e) == individu && rd::<i32>(e + E_RECLAMANT) == -1) {
                        ecrire(rang, ancien);
                    }
                    journal(|| format!("great person {individu}: the game refused player {j}"));
                    continue;
                }
                touches |= bit(j) | bit(ancien);
                if ancien != -1 || eligibles.len() > 1 {
                    journal(|| {
                        let sur: Vec<String> = eligibles.iter().map(|e| format!("player {} {:.1}", e.0, regle::lisible(e.1))).collect();
                        let avant = if ancien == -1 { String::new() } else { format!(" instead of player {ancien}") };
                        format!("great person {individu} (class {classe}): points [{}], offered to player {j}{avant}", sur.join(", "))
                    });
                }
            }
        }
    }
    #[cfg(feature = "diag")]
    crate::priorites_diag::fin_designation();
    rafraichir(touches);
}

// ------------------------------------------------------------------ victoire culturelle

/// Les règles s'appliquent-elles ? POL et l'option de partie : ils ne changent rien au milieu d'un tour.
fn applique() -> bool {
    enabled() && pol::actifs() && pol::priorites_tour()
}

unsafe fn majeur(joueur: usize) -> bool {
    let f: unsafe extern "system-unwind" fn(usize) -> u8 = std::mem::transmute(gc(EST_MAJEUR));
    f(joueur) != 0
}

/// Joueur désigné par une exigence ; 0 s'il n'existe plus. Lecture seule : la conversion rend un pointeur
/// emprunté, et son dernier argument (1 chez le jeu) ne sert qu'à journaliser un échec.
unsafe fn joueur_vise(reference: usize) -> usize {
    if reference == 0 {
        return 0;
    }
    let cle = CLE_OBJET;
    let objet: unsafe extern "system-unwind" fn(usize, *const [u8; 16], u8) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(reference) + 0x10));
    let o = objet(reference, &cle, 0);
    if o < 8 {
        return 0;
    }
    let o = o - 8;
    let joueur: unsafe extern "system-unwind" fn(usize) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(o) + 8));
    joueur(o)
}

/// Accès de priorites_culture.rs au jeu.
struct Acces;

impl culture::Jeu for Acces {
    unsafe fn majeurs(&self) -> Vec<usize> {
        let g: usize = rd(gc(GESTION_JOUEURS));
        if g == 0 {
            return Vec::new();
        }
        let (debut, fin): (usize, usize) = (rd(g + GJ_MAJEURS_VIVANTS), rd(g + GJ_MAJEURS_VIVANTS + 8));
        if debut == 0 {
            return Vec::new();
        }
        (debut..fin).step_by(8).map(|p| rd::<usize>(p)).filter(|&j| j != 0 && vivant(j) && (0..JOUEURS).contains(&id(j))).collect()
    }

    unsafe fn id(&self, joueur: usize) -> i32 {
        id(joueur)
    }

    unsafe fn drapeaux(&self, joueur: usize) -> Drapeaux {
        let lu = |table: u64| rd::<u8>(gc(table) + id(joueur) as usize) != 0;
        Drapeaux { premier: lu(PREMIER_TOUR), actif: actif(joueur), a_faire: lu(TOUR_A_FAIRE), a_activer: lu(A_ACTIVER) }
    }

    unsafe fn tour_fini(&self) -> bool {
        rd::<u8>(gc(TOUR_FINI)) != 0
    }

    unsafe fn a_rencontre(&self, joueur: usize, autre: i32) -> bool {
        let f: unsafe extern "system-unwind" fn(usize, u32) -> u8 = std::mem::transmute(gc(A_RENCONTRE));
        f(rd(joueur + J_DIPLOMATIE), autre as u32) != 0
    }

    unsafe fn recalculer(&self, joueur: usize, cible: i32) {
        let f: unsafe extern "system-unwind" fn(usize, u32) = std::mem::transmute(gc(PAIRE));
        f(rd(joueur + J_CULTURE), cible as u32)
    }

    unsafe fn culture(&self, joueur: usize) -> i32 {
        rd(rd::<usize>(joueur + J_CULTURE) + C_ACCUMULEE)
    }

    unsafe fn diviseur(&self) -> i32 {
        rd(rd::<usize>(gc(PARAMETRES)) + P_CULTURE_PAR_TOURISTE)
    }

    unsafe fn pris(&self, joueur: usize) -> i32 {
        let f: unsafe extern "system-unwind" fn(usize) -> i32 = std::mem::transmute(gc(PRIS));
        f(rd(joueur + J_CULTURE))
    }

    unsafe fn domestiques(&self, joueur: usize) -> i32 {
        rd(rd::<usize>(joueur + J_CULTURE) + C_DOMESTIQUES)
    }

    unsafe fn ecrire_domestiques(&self, joueur: usize, valeur: i32) {
        let f: unsafe extern "system-unwind" fn(usize) -> usize = std::mem::transmute(gc(EN_ECRITURE));
        let v = f(rd::<usize>(joueur + J_CULTURE) + C_DOMESTIQUES_VAR);
        if v != 0 {
            *(v as *mut i32) = valeur;
        }
    }

    unsafe fn visiteurs(&self, joueur: usize) -> i32 {
        let f: unsafe extern "system-unwind" fn(usize) -> i32 = std::mem::transmute(gc(VISITEURS));
        f(rd(joueur + J_CULTURE))
    }

    unsafe fn exigences(&self) -> Vec<usize> {
        let mut v = Vec::new();
        let partie: usize = rd(gc(PARTIE));
        let signaux: usize = if partie == 0 { 0 } else { rd(partie + PARTIE_SIGNAUX) };
        let sentinelle: usize = if signaux == 0 { 0 } else { rd(signaux + S_DEBUT_DE_TOUR) };
        if sentinelle == 0 {
            return v;
        }
        let (foncteur, exigence) = (gc(VT_FONCTEUR), gc(VT_EXIGENCE));
        let mut noeud: usize = rd(sentinelle);
        for _ in 0..ABONNES_MAX {
            if noeud == sentinelle || noeud == 0 {
                break;
            }
            let f: usize = rd(noeud + N_FONCTEUR);
            if f != 0 && rd::<usize>(f) == foncteur {
                let e: usize = rd(f + FO_EXIGENCE);
                if e != 0 && rd::<usize>(e) == exigence {
                    v.push(e);
                }
            }
            noeud = rd(noeud);
        }
        v
    }

    unsafe fn couple(&self, exigence: usize) -> Option<(usize, usize)> {
        let (a, d) = (joueur_vise(rd(exigence + X_ATTAQUANT)), joueur_vise(rd(exigence + X_DEFENSEUR)));
        (a != 0 && d != 0 && a != d && majeur(d)).then_some((a, d))
    }

    unsafe fn reevaluer(&self, exigence: usize, joueur: usize) {
        let f: unsafe extern "system-unwind" fn(usize, *const usize) = std::mem::transmute(gc(REEVALUER));
        f(exigence, &joueur)
    }
}

unsafe extern "system-unwind" fn hook_exigence(exigence: usize) -> u32 {
    if applique() && SUIVI.suspendu(&Acces) {
        return 1;
    }
    let original: ExigenceFn = std::mem::transmute(TRAMP_EXIGENCE.load(Ordering::Relaxed));
    original(exigence)
}

fn bilan(b: Option<culture::Bilan>) {
    let Some(b) = b else { return };
    // Chaque tour a son test : seuls ceux où quelqu'un remplit la condition sont journalisés.
    if b.victoire || b.gagnant().is_some() {
        if let Some(ligne) = culture::resume(&b) {
            journal(|| ligne);
        }
    }
    #[cfg(feature = "diag")]
    crate::priorites_diag::culture(&b);
}

// ------------------------------------------------------------------ tour d'un joueur et passe

unsafe extern "system-unwind" fn hook_tour(tour: usize, premier: u8) {
    let original: TourFn = std::mem::transmute(TRAMP_TOUR.load(Ordering::Relaxed));
    let joueur: usize = if premier == 0 || tour == 0 { 0 } else { rd(tour) };
    // Lu une fois par tour. Sinon `REPORT` reste à 0, et les autres détours passent la main à l'originale.
    if joueur == 0 || !applique() {
        return original(tour, premier);
    }
    if !majeur(joueur) {
        return tour_du_joueur(original, tour, premier, joueur);
    }
    #[cfg(feature = "diag")]
    crate::priorites_diag::culture_avant_tour(culture::vainqueur_du_jeu(&Acces));
    SUIVI.entrer();
    tour_du_joueur(original, tour, premier, joueur);
    // Après les merveilles et les personnages : ils peuvent changer la culture ou le tourisme.
    bilan(SUIVI.sortir(&Acces));
}

/// Merveilles et personnages : le tour d'un humain est entouré par `REPORT`.
unsafe fn tour_du_joueur(original: TourFn, tour: usize, premier: u8, joueur: usize) {
    if !humain(joueur) {
        return original(tour, premier);
    }
    #[cfg(feature = "diag")]
    crate::priorites_diag::debut_tour(id(joueur));
    REPORT.fetch_add(1, Ordering::Relaxed);
    original(tour, premier);
    // Les merveilles d'abord, points encore reportés : l'une d'elles peut en donner.
    let fini = REPORT.load(Ordering::Relaxed) == 1 && attendus().is_empty();
    if fini && !etat().differes.is_empty() {
        departager();
    }
    REPORT.fetch_sub(1, Ordering::Relaxed);
    if fini {
        designer_tous();
    }
}

/// Entrée de la passe la plus externe de `Game_Processor` (`coalesce::hook_step`).
pub fn avant_passe() {
    SANS_DIFFERER.store(REPORT.load(Ordering::Relaxed) != 0, Ordering::Relaxed);
}

/// Sortie de la passe la plus externe, encore dedans : aucun appel différé ne doit lui survivre.
pub unsafe fn apres_passe() {
    let restes = etat().differes.len();
    if restes != 0 {
        journal(|| format!("{restes} productions still held at the end of the pass, settled now"));
        departager();
    }
    if applique() {
        bilan(SUIVI.fin_passe(&Acces));
    }
}

// ------------------------------------------------------------------ pose

/// Les tables virtuelles mènent-elles aux fonctions attendues ? `lire` rend l'adresse gardée à un
/// emplacement de l'image, `octets` son code.
fn indirections(lire: impl Fn(u64, usize) -> u64, octets: impl Fn(u64) -> [u8; 9], ou: impl Fn(u64) -> u64) -> Result<(), String> {
    if lire(VT_EXIGENCE, VT_EXIGENCE_TEST) != ou(EXIGENCE.address) {
        return Err("the culture victory requirement does not use the expected function".into());
    }
    let appel = lire(VT_FONCTEUR, VT_FONCTEUR_APPEL);
    let o = octets(appel);
    let saut = i32::from_le_bytes([o[5], o[6], o[7], o[8]]);
    if o[..5] != FONCTEUR_APPEL || appel.wrapping_add(9).wrapping_add_signed(saut as i64) != ou(REEVALUER) {
        return Err("the turn start subscriber does not lead to the expected function".into());
    }
    Ok(())
}

/// Sans ces détours, cette machine jouerait autrement que les autres, l'option cochée : ses
/// correctifs POL sont coupés (`ST_POL`), comme pour `progression_unites`.
fn indisponible(pourquoi: &str) {
    crate::STATUS.fetch_and(!crate::ST_POL, Ordering::Relaxed);
    log(&format!("turn priority: {pourquoi}, no hook (POL fixes unavailable)"));
}

/// Appelé après `coalesce`, dont la passe sert ici, et après `vision_guerre`, le dernier module qui
/// pose `ST_POL` : la coupure faite ici tient.
pub unsafe fn on_gamecore_loaded(base: usize) {
    if !enabled() {
        return indisponible("off (priorites_tour=off)");
    }
    if !coalesce::step_hooked() {
        return indisponible("Game_Processor pass not hooked");
    }
    if let Err(e) = patch::check(base, &SITES) {
        return indisponible(&format!("unexpected game version: {e}"));
    }
    for (addr, bytes) in CONTEXTE {
        let have = std::slice::from_raw_parts((base + patch::rva(addr)) as *const u8, bytes.len());
        if patch::as_known(addr, have) != bytes {
            return indisponible(&format!("unexpected bytes at {addr:#x} ({have:02x?})"));
        }
    }
    let ou = |a: u64| (base + patch::rva(a)) as u64;
    if let Err(e) = indirections(|t, d| rd(ou(t) as usize + d), |a| rd(a as usize), ou) {
        return indisponible(&e);
    }
    // GameCore vient d'être chargé : aucun tour ne tourne avant que tout soit publié.
    let detours = [
        (&TRAMP_TOUR, hook_tour as *const () as usize),
        (&TRAMP_PRODUCTION, hook_production as *const () as usize),
        (&TRAMP_PROGRES, hook_progres as *const () as usize),
        (&TRAMP_POINTS, hook_points as *const () as usize),
        (&TRAMP_EXIGENCE, hook_exigence as *const () as usize),
    ];
    BASE.store(base, Ordering::Relaxed);
    for (site, (tramp, hook)) in SITES.iter().zip(detours) {
        match patch::install(base, site, hook) {
            Ok(t) => tramp.store(t, Ordering::Relaxed),
            Err(e) => {
                on_proxy_unload();
                return indisponible(&format!("failed to hook: {e}"));
            }
        }
    }
    log("turn priority: hooks installed (contested world wonders to the largest overflow, great people to the most points, culture victory checked once everyone has played) (POL, game option)");
}

/// Retire les détours posés (déchargement du proxy, ou pose interrompue).
pub unsafe fn on_proxy_unload() {
    let base = BASE.swap(0, Ordering::Relaxed);
    if base == 0 {
        return;
    }
    for (site, tramp) in SITES.iter().zip([&TRAMP_TOUR, &TRAMP_PRODUCTION, &TRAMP_PROGRES, &TRAMP_POINTS, &TRAMP_EXIGENCE]) {
        if tramp.swap(0, Ordering::Relaxed) != 0 {
            patch::restore(base, site);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Octets des sites, des fonctions appelées et du contexte relus dans les GameCore du dépôt
    /// (`binaires_jeu`) : 1.0.12.58 (2023-11-11 et 2024-06-26), 1.0.12.74 et 1.0.12.54 (Epic), aux
    /// adresses traduites par `MOVED` et `MOVED_54`, champs relatifs ramenés à la 1.0.12.58.
    #[test]
    fn octets_des_gamecore_connus() {
        use patch::Adresses;
        let dirs = [
            ("1.0.12.58", Adresses::Connues),
            ("1.0.12.58_gamecore_2024-06-26", Adresses::Connues),
            ("1.0.12.74", Adresses::V74),
            ("1.0.12.54", Adresses::V54),
        ];
        let mut seen = 0;
        for (dir, build) in dirs {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../binaires_jeu").join(dir).join(crate::noms::GAMECORE);
            let Ok(file) = std::fs::read(&path) else { continue };
            seen += 1;
            let img = crate::pe::Image::file(&file).unwrap();
            for (addr, bytes) in SITES.iter().map(|s| (s.address, s.expected)).chain(CONTEXTE) {
                let rva = (patch::moved_in_build_for_tests(build, addr) - patch::IMAGE_BASE) as u32;
                let have = img.at(rva, bytes.len()).unwrap();
                assert_eq!(patch::as_known_in_build_for_tests(build, addr, have), bytes, "{} : {addr:#x}", path.display());
            }
            let ou = |a: u64| patch::moved_in_build_for_tests(build, a);
            let lu = |a: u64, n: usize| img.at((a - patch::IMAGE_BASE) as u32, n).unwrap();
            indirections(
                |t, d| u64::from_le_bytes(lu(ou(t) + d as u64, 8).try_into().unwrap()),
                |a| lu(a, 9).try_into().unwrap(),
                ou,
            )
            .unwrap_or_else(|e| panic!("{} : {e}", path.display()));
        }
        if seen == 0 {
            eprintln!("aucun GameCore trouvé, test sauté");
        }
    }
}
