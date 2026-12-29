# Priorités au passage de tour : équivalents macOS

Lecture statique de GameCore_XP2 macOS (Aspyr 1.4.6), tranches **arm64** et **x86_64**, comparée au
Windows 1.0.12.58. Sert au portage de [merveilles.md](merveilles.md) et [personnages.md](personnages.md).
Rien n'a été testé en jeu. **[lu]** = vu dans le code ; **[déduit]** = raisonnement. Adresses relatives à l'image.

## Conclusion

- **Le portage est faisable, avec les mêmes règles.** Ordre des étapes, boucle des humains, comparaison
  stricte, 50 % aux perdants : identiques dans les deux tranches **[lu]**.
- **Le détour commun est `TurnManager` sur toutes les plateformes : `18005ca80` (`DoTurn`) n'existe pas sur Mac.** Elle est
  intégrée à `Player::Processor::Update` dans les deux tranches. Il faut détourner la fonction qu'elle
  appelle, `180344a30` (`TurnManager`), **et faire de même sous Windows** pour départager au même moment.
- Les autres fonctions à détourner existent, avec un début recopiable.
- Cinq fonctions à appeler sont intégrées à leurs appelantes. Chacune a un remplacement (voir plus bas).
- **Pose en tout ou rien** : un détour manquant sur une machine désynchronise la partie.

## Détours

| Rôle (Windows) | arm64 | x86_64 | Prototype |
|---|---|---|---|
| **`TurnManager` `180344a30`** (.74 : `1803442f0`), remplace `18005ca80` | `0xa5a1d8` | `0xa5b170` | `void(TM*, u8 premier)`, joueur = `*TM` |
| Points changés `18020d530` | `0x5faa34` | `0x5f8740` | `void(GP*, Player*, u32 classe)` |
| AddProgress `1800f5080` | `0x2aa188` | `0x28f6d0` | `void(file*, i32*, i32*, u8)` |
| Production du tour `1800fc330` | `0x2a9c38` | `0x28f170` | `void(file*)` |
| Joueurs ayant fini `180049ba0` | `0x6421b4` | `0x641f50` | `void(processeur*)` |

Arguments : `x0..x3` en arm64, `rdi, rsi, rdx, rcx` en x86_64. Aucun de ces détours n'a de pointeur de retour caché.

| Fonction | Tranche | Taille | Empreinte FNV-1a 64 | Copier | 32 premiers octets |
|---|---|---|---|---|---|
| TurnManager | arm64 | 0x50c | `aa47e4bc5ad73745` | 16 | `fc 6f ba a9 fa 67 01 a9 f8 5f 02 a9 f6 57 03 a9 f4 4f 04 a9 fd 7b 05 a9 fd 43 01 91 f3 03 00 aa` |
| | x86_64 | 0x5e0 | `a1e08e0f77df6ca1` | 17 | `55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 28 49 89 ff 85 f6 0f 84 43 05 00 00 48 8d 05 1d` |
| Points changés | arm64 | 0x184 | `2eb1422a0587e692` | 16 | `ff c3 01 d1 fc 6f 01 a9 fa 67 02 a9 f8 5f 03 a9 f6 57 04 a9 f4 4f 05 a9 fd 7b 06 a9 fd 83 01 91` |
| | x86_64 | 0x1b0 | `05db60aacd62d177` | 17 | `55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 28 48 85 f6 0f 84 82 01 00 00 41 89 d7 49 89 f6` |
| AddProgress | arm64 | 0x598 | `a11b8781a3d898fa` | 16 | `ff 83 04 d1 fc 6f 0c a9 fa 67 0d a9 f8 5f 0e a9 f6 57 0f a9 f4 4f 10 a9 fd 7b 11 a9 fd 43 04 91` |
| | x86_64 | 0x600 | `5aefe696c2f3675b` | 20 | `55 48 89 e5 41 57 41 56 41 55 41 54 53 48 81 ec a8 00 00 00 41 89 cd 49 89 d6 49 89 f4 48 89 fb` |
| Production du tour | arm64 | 0x494 | `23be289c9822f0a8` | 16 | `ff c3 04 d1 fc 6f 0e a9 f8 5f 0f a9 f6 57 10 a9 f4 4f 11 a9 fd 7b 12 a9 fd 83 04 91 f3 03 00 aa` |
| | x86_64 | 0x4c0 | `8b3a23c236459a27` | 20 | `55 48 89 e5 41 57 41 56 41 55 41 54 53 48 81 ec e8 00 00 00 48 89 fb 8b 87 e0 01 00 00 85 c0 74` |
| Joueurs ayant fini | arm64 | 0x14c | `60a1f443eb842339` | 16 | `ff 83 01 d1 fa 67 01 a9 f8 5f 02 a9 f6 57 03 a9 f4 4f 04 a9 fd 7b 05 a9 fd 43 01 91 f3 03 00 aa` |
| | x86_64 | 0x170 | `3d328cee6df478d7` | 17 | `55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 18 48 89 fb c7 87 20 01 00 00 00 00 00 00 45 31` |

- En arm64, les 32 octets montrés sont tous recopiables ; 16 suffisent pour le saut (14 en x86_64).
- En x86_64, ne pas dépasser la longueur indiquée : un `je` relatif suit à `+22` (TurnManager) et `+20` (points
  changés). Contrairement à Windows, aucun saut n'est dans la partie copiée.
- Le début arm64 de « points changés » est aussi celui de `1800fae30` : vérifier l'empreinte entière.
- Aucun module de `proxy/src` ni de `startup_proxy/src` ne touche ces fonctions. `coalesce_mac.rs` détourne déjà
  l'appelant de la boucle (`0x642e9c` / `0x642c80`) et fournit `in_step()`.

### Passer de `DoTurn` à `TurnManager`

- Une seule appelante partout : `18005cac8` sous Windows, `0x9f6610` (arm64), `0x9ef845` (x86_64) **[lu]**.
- À l'entrée, les drapeaux du joueur (`adb0`, `adf0`) sont **déjà effacés**. Le second argument est l'ancien
  `adf0`, et l'appel n'a lieu que si `adb0` était levé. « `adb0` et `adf0` levés » devient donc `premier != 0`.
- À la sortie, il ne manque que l'événement `0x8953f126` du joueur, puis le recalcul du blocage, comme sous Windows.
- Départager à la sortie de `18005ca80` sous Windows et de `TurnManager` sur Mac placerait le dernier
  événement avant d'un côté, après de l'autre. Effet sur la simulation non étudié : d'où **le même point partout**.
- Adresses Windows : .58 `180344a30`, .74 `1803442f0`, .54 (Epic) `180342730`. Trois débuts identiques, une seule appelante à chaque fois **[lu]**.
- Octets de `180344a30` : `48 8b c4 48 89 48 08 55 41 55 48 8d 68 a1 48 81 ec 98 00 00 00 4c 8b e9 84 d2 0f 84`.
  Copier 14 octets, reprendre au `sub rsp` (`jz` relatif à `+26`). Attention, `rax` porte `rsp` : le saut de
  retour ne doit pas écraser `rax`.
- Solution de repli : `Player::Processor::Update`, `void(Player*)`, `18005e2d0` / `0x9f6578` / `0x9ef7a0`. Le
  départage viendrait après le recalcul du blocage du dernier joueur.

## Fonctions intégrées à leurs appelantes

| Windows | Remplacement sur Mac |
|---|---|
| `18005ca80` `DoTurn` | détour de `TurnManager`, ci-dessus |
| `180209220` `CanClaim` sans réclamant | entrée valide (`+0`, `+4`, `+8` ≠ −1), `+0x10 == −1`, puis `CanClaim` (`0x5f4ed0` / `0x5f2640`) |
| `1800fd0e0` type de la tête | relire l'élément 0 : type `+0x2c`, valeur ≠ −1 (décalages plus bas) |
| `1800ff870` rivière | `w < [file+0x2a0]` ; `plan` (`0x3bbe1c` / `0x3ae6f0`) ; case = méthode `+0x48` (**`+0x60` sous Windows**) avec `[file+0x290][w]` (`i16`) ; vrai si non nulle et `i8 [case+0x37] >= 1` |
| `1800fe1e0` quartier | `0x100 + somme fx(valeur × 0.01f)` sur les couples (`i32` quartier, `i32` valeur) de `[file+0x3b8]` à `[file+0x3c0]` |
| `18072a920` accès en écriture | pas de copie autonome trouvée ; deux fonctions font le travail, ci-dessous |

`18072a920` note la variable modifiée puis rend son contenu. Sur Mac, le code est recopié partout, mais deux
petites fonctions couvrent les deux besoins **[lu]** :

- **File de production** : `0x95f0e4` / `0x94f740`, `file*(ville*)`. Note `ville+0x10c8`, rend `ville+0x10d8`.
- **Entrée de personnage** : `0x5f6510` / `0x5f3be0`, `entrée*(GP*, i32 individu)`. Note `GP+0xf8`, rend l'entrée ou nul.

`1800fc5d0` (élément suivant) est elle aussi intégrée partout, mais la conception retenue ne l'appelle pas.

## Fonctions à appeler

| Rôle (Windows) | arm64 : adresse, taille, empreinte | x86_64 : adresse, taille, empreinte |
|---|---|---|
| Bâtiment en tête `1800fd080` | `0x2aa754`, 0x38, `1988ae3ce38cb2ac` | `0x28fd00`, 0x30, `5246bab8e7510eb0` |
| Coût `1800fca00` | `0x2b0304`, 0x2b8, `9b4f997f37725ea3` | `0x2962e0`, 0x2f0, `f014922725521b76` |
| Rendement `18012ff20` **(caché)** | `0x2f6d04`, 0x1164, `12de483243daa90f` | `0x2dea60`, 0x1370, `b9196489c0c23530` |
| Multiplicateur de case `1800ff8e0` **(caché)** | `0x2ae060`, 0x28c, `31138cf0df897c04` | `0x293d90`, 0x2a0, `b6694b7b4d867e35` |
| Modificateurs du joueur `1802610b0` | `0x8af530`, 0xc, `beeb350d8e1d570e` | `0x892ab0`, 0x10, `e28c165041ac5314` |
| Valeur d'un modificateur `1802610f0` | `0x8afc84`, 0x4c, `dae7d91e203b9f1d` | `0x893270`, 0x50, `2a4229f194723e6c` |
| Table des bâtiments `1807d04a0` | `0x1e33c8`, 0x18, `534e5c5604c4a4a8` | `0x1b8f90`, 0x20, `a9fbe10118831924` |
| Plan (rivière) | `0x3bbe1c`, 0x1c, `ee0df4155c57fe05` | `0x3ae6f0`, 0x20, `a986328992138b6f` |
| File, en écriture | `0x95f0e4`, 0xcc, `d59a0af8c54733aa` | `0x94f740`, 0xc0, `301e879a3b18543a` |
| Ville par identifiant `1802c4360` | `0x8b5fc8`, 0x58, `a9b38f363ce7eba1` | `0x899c60`, 0x50, `126a6ac36449c5c1` |
| Gestionnaire des joueurs `180306b80` | `0x9ebaa8`, 0xc, `a17b1a8af8250832` | `0x9e4ef0`, 0x10, `2eb7aa463c8712af` |
| Gestionnaire des joueurs `180044d60` | `0x3bbe9c`, 0x10, `213db14af936b83f` | `0x3ae7c0`, 0x20, `2914a8872e12ab2d` |
| Est humain `1802f9820` | `0x9bed74`, 0x28, `9c90d85128b59cbf` | `0x9b5e40`, 0x30, `f4fdd187b8c6e22f` |
| Blocage de fin de tour `18005e410` | `0x9f5f84`, 0xb8, `37a3c15f89713209` | `0x9ef150`, 0xc0, `d2f68dfd3a27cf37` |
| `Game_GreatPeople` `18020a920` | `0x5f3d14`, 0x54, `c251b195deea6615` | `0x5f13a0`, 0x40, `3f61a03342e88221` |
| `CanClaim` `180209af0` | `0x5f4ed0`, 0x12c, `f993c3c194f2e7f7` | `0x5f2640`, 0x110, `5f655d38ebbbdb67` |
| `ClaimPerson` `18020a040` | `0x5f63e0`, 0x130, `6a56ca806d0278aa` | `0x5f3ae0`, 0x100, `ad09ba6dac8d46ec` |
| Entrée, en écriture | `0x5f6510`, 0xf0, `5f5df1c7cafc131a` | `0x5f3be0`, 0x100, `01eedc33f6980df0` |
| Total des points `1802e3a90` **(caché)** | `0x993aa0`, 0x38, `305a4f78435db407` | `0x987570`, 0x40, `d0951c67551394f5` |
| Mode de tour `18005b3e0`, `u32()` | `0x8ae6d0`, 0x3c, `194fad587554b4b7` | `0x891b50`, 0x40, `ac99951ea51ce9c0` |

Taille et empreinte vont jusqu'à la fonction suivante, remplissage compris : c'est la plage à contrôler.
Ces fonctions sont seulement appelées, rien n'y est recopié ailleurs ; leurs premiers octets sont en annexe.

Sauf mention, même prototype que sous Windows.

**(caché)** : le résultat est écrit à une adresse passée à part, `x8` en arm64 et `rdi` en x86_64. Les autres
arguments se décalent : en arm64 ils commencent à `x0`, en x86_64 à `rsi`.

| Fonction | arm64 | x86_64 |
|---|---|---|
| Rendement | `x8` = t, `x0` ville, `w1`, `w2` type, `w3` = 0 | `rdi` = t, `rsi` ville, `edx`, `ecx` type, `r8d` = 0 |
| Multiplicateur de case | `x8` = i32*, `x0` file, `w1` bâtiment | `rdi`, `rsi`, `edx` |
| Total des points | `x8` = i32*, `x0` points, `w1` classe | `rdi`, `rsi`, `edx` |

En Rust, un `extern "C"` qui rend une structure de plus de 16 octets passe par ce même registre. Une structure
`repr(C)` de 0x60 octets convient au rendement. Pour les deux autres, un `i32` rendu ne marcherait pas : déclarer
une structure plus grande et ne lire que le premier `i32` **[déduit]**. Le total peut aussi se relire :
`[points+0x160] × 256 + vecteur[classe]`.

Le `t` du rendement garde la disposition de Windows (`+0`, `+4`, `+8`, `+0xc`, `+0x10`, puis pareil à `+0x30`), et la
formule de la production est la même **[lu]**.

## Autres équivalents, non utilisés par la conception

| Rôle (Windows) | arm64 : adresse, taille, empreinte | x86_64 : adresse, taille, empreinte |
|---|---|---|
| `Player::Processor::Update` `18005e2d0`, `void(Player*)` | `0x9f6578`, 0x1dc, `3d509baad3a3c23b` | `0x9ef7a0`, 0x1e0, `ad7ecd1696561d58` |
| `Game::Processor::Update` `18004afc0` | `0x642e9c`, 0x914, `698b205ec8a3d58f` | `0x642c80`, 0xac0, `c14c01d2e3753624` |
| Achèvement `1800fae30`, `u8(file*, élément*, état*)` | `0x2b4a78`, 0x2bc, `558af4127b5863ce` | `0x29b200`, 0x2e0, `0f6b2aaec6aa584b` |
| Progression `1801049b0`, `void(file*, élément*, i32*)` | `0x2abf48`, 0x4e0, `83a3b6dbdf585c48` | `0x291880`, 0x580, `2809f9d7d440d8e5` |
| Création `180101500`, `(file*, définition*, i32 xy[2]*)` | `0x2b5764`, 0x69c, `d98233efc1f6f1a9` | `0x29bfb0`, 0x750, `b7b9627837561b9c` |
| Retrait chez les perdants `1803650f0`, `(this, u32 bâtiment, ident*)`, méthode virtuelle | `0xad2ae0`, 0xa34, `4b6fe587fc8d79cb` | `0xadaf00`, 0xb30, `af5852ab5fd6a0a4` |
| Récupération `1800f5550`, `void(file*, i32*)` | `0x2acd60`, 0xa0, `96725354d09b516a` | `0x292810`, 0x90, `c9264416a46d1940` |
| File vide `1800fb940`, `void(file*)`, intégrée dans AddProgress | `0x2ab790`, 0x60, `373628f698a03507` | `0x290fe0`, 0x60, `76e79b1a22ec1ce0` |
| Coût de la tête `1800fd020`, `i32(file*)` | `0x2ab874`, 0x114, `cd12753d58efcce2` | `0x2910e0`, 0x110, `1c38e18badaa17e8` |

## Décalages

Les mêmes dans les deux tranches.

| Objet | Windows → Mac |
|---|---|
| Joueur | id `+0xd8` → `+0xe0` ; vivant `+0x258` → `+0x260` ; actif `+0x288` → `+0x290` ; simultané en dynamique `+0x2a0` → `+0x2a8` ; villes `+0x6d0` → `+0x6d8` ; points `+0x740` → `+0x748` ; TurnManager `+0x788` → `+0x790` ; blocage `+0x7a0` → `+0x7a8` |
| Villes du joueur | liste `+0xd0` → `+0xd8` (suivant toujours `+0x10`) |
| Ville | id `+0xa8` → `+0xb0` ; propriétaire `+0xd8` → `+0xe0` ; file `+0x10d0` → `+0x10d8` |
| File | **inchangée** |
| Élément de file (0x38 octets) | unité `+0x10` → `+0xc` ; bâtiment `+0x14` → `+0x10` ; quartier `+0x18` → `+0x14` ; projet `+0x1c` → `+0x18` ; type `+0x30` → `+0x2c` |
| Définition de bâtiment | **inchangée** (`+0x40`, `+0xf8`, `+0x100`, `+0x158`, `+0x218`) |
| `Game_GreatPeople` | variable `+0xf0` → `+0xf8` ; entrées `+0x100/+0x108` → `+0x108/+0x110` ; l'entrée est inchangée |
| Points | vecteur `+0xa0/+0xa8` → `+0xa8/+0xb0` ; points gratuits `+0x158` → `+0x160` |
| Gestionnaire des joueurs | **inchangé** (`+0x20`, `+0x50`, `+0x58`) |

| Donnée | Windows | arm64 | x86_64 |
|---|---|---|---|
| `DoTurn` à faire | `180b8adb0` | `0x1394150` | `0x13e0118` |
| Premier `DoTurn` du tour | `180b8adf0` | `0x1394190` | `0x13e0158` |
| Tour fini | `180b8aeb0` | `0x1394250` | `0x13e0218` |
| Index de phase (`u32`) | `180b617c0` | `0x138e460` | `0x13da2f0` |
| Tableau des phases (mode en `+0x1c`) | `180b8ad80` | `0x1394090` | `0x13e0050` |

`congres_mac.rs` lit déjà les deux dernières données.

## Comportement comparé à Windows

| Point | Résultat **[lu]** |
|---|---|
| Liste des joueurs (`0x641e80` / `0x641c10`) | un joueur non humain actif, seul ; sinon tous les humains actifs, dans l'ordre de `PlayerManager+0x50` |
| Remplissage de cette liste (`0x9e99f0` / `0x9e2c50`) | par identifiant croissant |
| Étapes de `TurnManager` | points de personnages avant les villes |
| Points changés | départ à −1 et −0x100, comparaison `>` stricte, désigné seulement s'il est le joueur du signal |
| `ClaimPerson` | recrutement immédiat si non humain |
| Achèvement (`0x2b4a78` / `0x29b200`) | `coût × 256 <= progression`, sans plafond |
| Report après achèvement | `min(production, reportable) − reste`, au minimum 0, puis élément suivant |
| Perdants (`0xad2ae0` / `0xadaf00`) | 50 %, retrait de la file avant versement, versement immédiat si le propriétaire est actif |
| Multiplicateurs (`0x2abf48` / `0x291880`) | mêmes facteurs, même ordre, mêmes décalages de 8 bits |

Une différence de calcul : en arm64, `valeur × 0.01 + 1.0` est une seule instruction (`fmadd`, un arrondi au lieu de
deux). Calcul refait pour les entiers de −100 à 2 000 : **aucun écart** une fois converti en 1/256. Écrire le calcul
en deux opérations dans le proxy convient donc partout.

## Correspondances : preuves

- **Mêmes constantes** : événements `0x8953f126`, `0x68a4372`, `0xeb9cfe56`, `0x49ebbfc5`, `0x92492f56` ; types
  `0xd8a30267`, `0x15d11e18`, `0x080d3734` ; modificateurs `0xc1a005d2`, `0x5953bf98` ; mode `0x5681fb60`.
- **Même ligne CSV** (`%d, %s, %3.1f, …`), une seule référence par tranche, dans AddProgress.
- **Même nombre d'appelants** : AddProgress 11 partout ; TurnManager, production du tour et joueurs ayant fini 1 ;
  coût 12 et ville par identifiant 265 dans les deux tranches.
- **Points changés** : aucun appel direct ; son adresse n'est prise que par l'abonnement au signal
  (`0x5f49e8` / `0x5f20ea`).
- **Pas de copie cachée** d'AddProgress ni de `Player::Processor::Update` : leurs constantes propres n'apparaissent
  qu'une fois par tranche.

**Deux appels de `TurnManager` sans effet** : les méthodes des objets `+0x758` et `+0x770` du joueur (`0x9f6c20`,
`0x67473c` en arm64 ; `0x9efe90`, `0x676ed0` en x86_64) sont vides, comme sous Windows.

## À vérifier

- **En partie mixte Windows et Mac**, arm64 et x86_64 : gagnant, débordement, 50 %, absence de désynchronisation.
- **Méthode `+0x48` du plan** : lue dans le calcul des multiplicateurs, pas dans la table virtuelle.
- **Autres versions du jeu Mac** : seule la 1.4.6 a été lue. Les empreintes doivent bloquer toute autre version.

## Annexe : 24 premiers octets des fonctions appelées ou citées

```
arm64   0x2aa754 08 e0 41 b9 88 00 00 34 08 e8 40 f9 88 00 00 b5 08 00 00 14 08 00 80 d2
x86_64  0x28fd00 55 48 89 e5 83 bf e0 01 00 00 00 74 09 48 8b 8f d0 01 00 00 eb 02 31 c9
arm64   0x2b0304 f8 5f bc a9 f6 57 01 a9 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 f4 03 02 aa
x86_64  0x2962e0 55 48 89 e5 41 57 41 56 41 55 41 54 53 50 41 89 d6 41 89 f7 49 89 fc e8
arm64   0x2f6d04 ff c3 03 d1 fc 6f 09 a9 fa 67 0a a9 f8 5f 0b a9 f6 57 0c a9 f4 4f 0d a9
x86_64  0x2dea60 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 81 ec b8 00 00 00 45 89 c7 89
arm64   0x2ae060 ff 03 02 d1 fa 67 03 a9 f8 5f 04 a9 f6 57 05 a9 f4 4f 06 a9 fd 7b 07 a9
x86_64  0x293d90 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 58 49 89 fe 48 8b 05 d5
arm64   0x8af530 e8 56 00 f0 01 69 44 b9 71 be 03 14 e8 56 00 f0 01 69 44 b9 77 be 03 14
x86_64  0x892ab0 55 48 89 e5 8b 35 3e 78 b4 00 5d e9 f0 0a 10 00 55 48 89 e5 8b 35 2e 78
arm64   0x8afc84 f4 4f be a9 fd 7b 01 a9 fd 43 00 91 f3 03 00 aa e0 03 01 aa aa 85 f7 97
x86_64  0x893270 55 48 89 e5 53 50 48 89 fb 89 f7 e8 40 20 e0 ff 89 c1 31 c0 83 f9 ff 74
arm64   0x1e33c8 fd 7b bf a9 fd 03 00 91 ad 62 07 94 00 80 10 91 fd 7b c1 a8 c0 03 5f d6
x86_64  0x1b8f90 55 48 89 e5 e8 e7 57 1f 00 48 05 20 04 00 00 5d c3 66 66 66 66 66 66 2e
arm64   0x3bbe1c a8 7e 00 b0 08 0d 41 f9 68 00 00 b4 00 29 41 f9 c0 03 5f d6 00 00 80 d2
x86_64  0x3ae6f0 55 48 89 e5 48 8b 05 b5 d9 02 01 48 85 c0 74 09 48 8b 80 50 02 00 00 5d
arm64   0x95f0e4 f8 5f bc a9 f6 57 01 a9 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 f3 03 00 aa
x86_64  0x94f740 55 48 89 e5 41 57 41 56 41 55 41 54 53 50 48 89 fb 4c 8b b7 d0 10 00 00
arm64   0x8b5fc8 3f 04 00 31 60 02 00 54 28 3c 03 53 0a 24 4a a9 29 01 0a cb 29 fd 43 d3
x86_64  0x899c60 83 fe ff 74 43 55 48 89 e5 44 0f b7 c6 44 89 c1 c1 e9 03 4c 8b 8f a0 00
arm64   0x9ebaa8 48 4d 00 b0 00 8d 40 f9 c0 03 5f d6 48 4d 00 b0 08 8d 40 f9 1f 01 00 f1
x86_64  0x9e4ef0 55 48 89 e5 48 8b 05 e5 b1 9f 00 5d c3 0f 1f 00 55 48 89 e5 48 83 3d d4
arm64   0x3bbe9c a8 7e 00 b0 08 0d 41 f9 00 25 41 f9 c0 03 5f d6 a8 7e 00 b0 08 0d 41 f9
x86_64  0x3ae7c0 55 48 89 e5 48 8b 05 e5 d8 02 01 48 8b 80 48 02 00 00 5d c3 66 66 66 2e
arm64   0x9bed74 fd 7b bf a9 fd 03 00 91 88 4e 00 d0 08 01 09 91 08 01 40 f9 01 e0 40 b9
x86_64  0x9b5e40 55 48 89 e5 48 8d 05 8d 62 a2 00 48 8b 00 8b b7 e0 00 00 00 48 89 c7 e8
arm64   0x9f5f84 f6 57 bd a9 f4 4f 01 a9 fd 7b 02 a9 fd 83 00 91 f3 03 00 aa fd 0a fa 97
x86_64  0x9ef150 55 48 89 e5 41 57 41 56 53 50 48 89 fb e8 fe 92 e6 ff 8b b3 e0 00 00 00
arm64   0x5f3d14 fd 7b bf a9 fd 03 00 91 63 dc f8 97 c8 6c 00 d0 08 b9 43 b9 09 a8 40 a9
x86_64  0x5f13a0 55 48 89 e5 e8 97 1e e3 ff 8b 0d 59 7e de 00 48 8b 50 08 48 8b 40 10 48
arm64   0x5f4ed0 ff 03 01 d1 f6 57 01 a9 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 f3 03 02 aa
x86_64  0x5f2640 55 48 89 e5 41 57 41 56 41 54 53 48 83 ec 10 89 d3 41 89 f7 49 89 fe 45
arm64   0x5f63e0 ff 03 01 d1 f6 57 01 a9 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 f3 03 02 aa
x86_64  0x5f3ae0 55 48 89 e5 41 57 41 56 41 54 53 48 83 ec 10 89 d3 41 89 f6 49 89 ff 48
arm64   0x5f6510 f8 5f bc a9 f6 57 01 a9 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 f3 03 01 aa
x86_64  0x5f3be0 55 48 89 e5 41 57 41 56 41 55 41 54 53 50 89 f3 49 89 fe 48 8b 8f 00 01
arm64   0x993aa0 81 01 f8 37 09 a8 4a a9 4a 01 09 cb 4a fd 42 d3 5f 01 01 6b ed 00 00 54
x86_64  0x987570 55 48 89 e5 48 89 f8 31 c9 85 d2 78 2e 48 8b be a8 00 00 00 4c 8b 86 b0
arm64   0x8ae6d0 08 57 00 90 08 61 44 b9 1f 05 00 31 e0 00 00 54 29 57 00 d0 29 49 40 f9
x86_64  0x891b50 55 48 89 e5 8b 05 96 87 b4 00 b9 ff ff ff ff 48 39 c8 74 15 48 8b 0d e5
arm64   0x9f6578 ff c3 06 d1 f6 57 18 a9 f4 4f 19 a9 fd 7b 1a a9 fd 83 06 91 f3 03 00 aa
x86_64  0x9ef7a0 55 48 89 e5 41 57 41 56 53 48 81 ec 78 01 00 00 48 89 fb 48 8b 05 c6 5e
arm64   0x642e9c fc 6f ba a9 fa 67 01 a9 f8 5f 02 a9 f6 57 03 a9 f4 4f 04 a9 fd 7b 05 a9
x86_64  0x642c80 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 81 ec 68 05 00 00 48 8b 05 e5
arm64   0x2b4a78 ff c3 01 d1 fc 6f 01 a9 fa 67 02 a9 f8 5f 03 a9 f6 57 04 a9 f4 4f 05 a9
x86_64  0x29b200 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 38 48 89 d3 c6 42 08 00
arm64   0x2abf48 ff 43 02 d1 fc 6f 03 a9 fa 67 04 a9 f8 5f 05 a9 f6 57 06 a9 f4 4f 07 a9
x86_64  0x291880 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 58 83 7e 2c 01 0f 85 8c
arm64   0x2b5764 ff 83 02 d1 fc 6f 04 a9 fa 67 05 a9 f8 5f 06 a9 f6 57 07 a9 f4 4f 08 a9
x86_64  0x29bfb0 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 68 49 89 d7 49 89 f5 49
arm64   0xad2ae0 fc 6f ba a9 fa 67 01 a9 f8 5f 02 a9 f6 57 03 a9 f4 4f 04 a9 fd 7b 05 a9
x86_64  0xadaf00 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 81 ec f8 01 00 00 49 89 d6 41
arm64   0x2acd60 ff c3 00 d1 f4 4f 01 a9 fd 7b 02 a9 fd 83 00 91 f4 03 01 aa f3 03 00 aa
x86_64  0x292810 55 48 89 e5 41 56 53 48 83 ec 10 49 89 f6 48 89 fb e8 aa 26 75 00 48 8b
arm64   0x2ab790 ff 83 00 d1 fd 7b 01 a9 fd 43 00 91 08 f4 40 f9 09 41 48 39 09 02 00 35
x86_64  0x290fe0 55 48 89 e5 48 83 ec 10 48 8b 87 e8 01 00 00 80 b8 10 02 00 00 00 75 3e
arm64   0x2ab874 f4 4f be a9 fd 7b 01 a9 fd 43 00 91 f3 03 00 aa 08 e0 41 b9 88 00 00 34
x86_64  0x2910e0 55 48 89 e5 41 56 53 48 89 fb 31 c0 83 bf e0 01 00 00 00 74 11 48 8b 8b
```
