# Victoire culturelle : équivalents macOS

Lecture statique de GameCore_XP2 macOS (Aspyr 1.4.6), tranches **arm64** et **x86_64**, comparée au Windows 1.0.12.58.
Sert au portage de [culturelle.md](culturelle.md), dont les noms sont repris ; méthode et format de [macos.md](macos.md).
Rien n'a été testé en jeu. **[lu]** = vu dans le code ou les données ; **[déduit]** = raisonnement. Adresses relatives à
l'image, notées `arm64` / `x86_64`. `C` = composant culture, à `Player+0x6f8` sur Mac.

## Conclusion

- **La conception retenue est portable**, avec un seul détour nouveau : le test du couple, `0xd1753c` / `0xd2df20`.
- **Mêmes règles que Windows** : signal en toute première action du `TurnManager`, puis culture, puis attaque ; victoire si
  `visiteurs > domestiques`, strictement ; mêmes formules et mêmes divisions entières **[lu]**.
- **Deux fonctions Windows n'ont pas de copie autonome** : `18096a7b0` (intégrée au foncteur) et `18027ea50` (intégrée à l'ajout de
  culture). Chacune a un remplacement. L'accès en écriture existe : `0x4f3950` / `0x4e5500`.
- **Le prédicat `attendu` de `culturelle.md` (§6.1) se transpose tel quel**, avec les drapeaux du §3.
- **La réévaluation est sûre même si elle détruit l'exigence** (§6). Ce sont les exigences suivantes qu'il faut revérifier.

## 1. Fonctions

| Rôle (Windows) | arm64 | x86_64 | Prototype |
|---|---|---|---|
| **Test du couple** `18089dea0` | `0xd1753c` | `0xd2df20` | `u32(exigence)`, 0 remplie, 1 non |
| Foncteur `18097f3a0`, avec `18096a7b0` intégrée | `0xeace88` | `0xee5140` | `void(foncteur*, Player**)`, ne lit que `foncteur+8` |
| Réévaluation directe, sans joueur | `0xc7b210` | `0xc95970` | `void(exigence, u8 publier)` |
| Écriture de l'état et publication `1809755e0` | `0xc7b458` | `0xc95c10` | `void(exigence, u32 état, u8 publier)` |
| Abonnement `18089d730` | `0xd1738c` | `0xd2dd80` | `u8(exigence, …)` |
| Visiteurs `1802805b0` | `0x8dd390` | `0x8c40d0` | `i32(C)` |
| Touristes d'une paire `180282cb0` | `0x8e8acc` | `0x8d0430` | `void(C, u32 cible)` |
| Prise `18027ce10` | `0x8e8c78` | `0x8d0600` | `i32(C, Player* cible)` : **un joueur, pas un numéro** |
| Demande `18027e960` | `0x8e96e4` | `0x8d1110` | `i32(C, Player* cible)` |
| Pris à un joueur `18027ea50` | intégrée | intégrée | §4 |
| **Écriture d'une variable `i32`** `18064a6d0` | `0x4f3950` | `0x4e5500` | `var*(var*, const i32* valeur)` |
| Attaque `18027a0e0` | `0x8dc26c` | `0x8c2d90` | `void(C)` |
| Culture du tour `18027d3c0` | `0x8dad94` | `0x8c1700` | `void(C)` |
| Ajout de culture `1802844e0` | `0x8e5584` | `0x8ccbb0` | `u8(C, i32 dogme, i32* progression)` |
| Victoire `1802553b0` | `0x66f4d0` | `0x671a70` | `void(gestionnaire, i32 équipe, u32 victoire)` |
| Émission du signal `180226e80` | `0x535840` | `0x52aca0` | `void(signal*, Player*)` |
| Désabonnement (méthode 0 du signal) | `0x3f18` | `0x44b0` | `u8(signal*, connexion*)` |
| Joueur majeur | `0x9bee9c` | `0x9b5f60` | `bool(Player*)`, octet bas |
| A rencontré | `0x91fb20` | `0x90c9a0` | `bool([Player+0x6e8], u32 autre)`, octet bas |
| Gestionnaire des joueurs `180306b80` | `0x9eba84` | `0x9e4ec0` | `PlayerManager*()` |

Arguments : `x0, x1, x2` en arm64, `rdi, rsi, rdx` en x86_64. Aucun pointeur de retour caché.

Taille (jusqu'à la fonction suivante, remplissage compris) et empreinte FNV-1a 64 de cette plage :

| Fonction | arm64 | x86_64 |
|---|---|---|
| Test du couple | 0x150, `a6d12007aa9f101a` | 0x110, `56038c508f55755d` |
| Foncteur | 0xc8, `81d3a30142b04ed7` | 0xa0, `63f25d5a8c76e3aa` |
| État et publication | 0x12c, `6e05ebde433a6c80` | 0x110, `dd1048577beaecf5` |
| Réévaluation directe | 0x4c, `05a6bf8681fa0f6b` | 0x40, `4dd633c2668f9f3e` |
| Abonnement | 0x13c, `0f0f42a2db99e170` | 0x120, `785bf77d6565674a` |
| Visiteurs | 0x90, `f919dd7e964f47ec` | 0x90, `8e1362aac43ca361` |
| Paire | 0x1ac, `f178a77c034361df` | 0x1d0, `e948340d7247b16e` |
| Prise | 0x100, `9277f3e8e7318705` | 0x110, `578bf92614c493f6` |
| Demande | 0xe8, `f60ebff3c4ea3e2c` | 0xf0, `e2015301fdf2b489` |
| Écriture d'une variable `i32` | 0xcc, `68ad1ca0d3039662` | 0xc0, `cb23a0400bb6ff0d` |
| Attaque | 0x16c, `6cb0e7d04cd5d0e1` | 0x190, `bdb09663c3218b45` |
| Culture du tour | 0x864, `7756cbf9258e99c6` | 0x910, `0e5c57d04916995b` |
| Ajout de culture | 0x9d0, `1f3244ed8c5d4233` | 0xad0, `c5de47d741085fb8` |
| Victoire | 0x4c4, `cd9cb5d8220eeadc` | 0x590, `46dfbb29d06506f9` |
| Émission | 0x1b4, `742b5dd17a262bb9` | 0x180, `9f0b62fb6601100e` |
| Désabonnement | 0x100, `9585e69e9c88ca60` | 0xe0, `304f7e32354280b5` |
| Joueur majeur | 0x3c, `fcd0a20444602263` | 0x30, `bad05d00bd01b861` |
| A rencontré | 0x6c, `c291d8ebc1d34406` | 0x60, `809e95b672525599` |
| Table des rencontres (appelée par la précédente) | `0x591100`, 0x4c, `ebe405a8158ad138` | `0x58cd50`, 0x50, `a4c9db72f0097ea4` |
| Gestionnaire `0x9eba84` / `0x9e4ec0` | 0xc, `a17b1a8af8250832` | 0x10, `fb90c246417c5244` |

### Appelantes et copies en ligne

| Fonction | Appelantes (fonction : appel), arm64 | x86_64 | Copies en ligne |
|---|---|---|---|
| Test du couple | aucune directe ; table virtuelle | idem | aucune vue |
| Foncteur | aucune directe ; table virtuelle | idem | `18096a7b0` n'existe que là |
| Visiteurs | 7 : `0x268038`, `0x268768`, `0x5400e0`, `0x69ad28`, `0xc14110`, test `0xd1753c`, `0xd1768c` | 7 : `0x247840`, `0x248060`, `0x536230`, `0x69f3e0`, `0xc2dfc0`, test `0xd2df20`, `0xd2e030` | **4** : culture du tour, `0x8dc3d8` / `0x8c2f20`, `0x8dca74` / `0x8c3680`, `0x8e8d78` / `0x8d0710` |
| Paire | 4 : attaque, `0xaf26b4`, `0xcdadf4`, `0xfc2e5c` | 4 : attaque, `0xafc430`, `0xcf2060`, `0x1012160` | aucune vue |
| Prise | 2 : ajout (`0x8e5878`), paire (`0x8e8b04`) | `0x8cce58`, `0x8d0458` | aucune vue |
| Pris à un joueur | — | — | dans l'ajout seulement (`0x8e5820`–`0x8e58ec` / `0x8ccdf8`–`0x8ccf05`) |
| Attaque | 1 : `0x8db2c0` | 1 : `0x8c1c2c` | aucune vue |
| Culture du tour | 1 : `0xa5a260` | 1 : `0xa5b204` | aucune vue |
| Ajout | 5 : `0x7dd214`, `0x8dbf00`, `0x8e65f4`, `0x8e704c`, `0x8e901c` | 5 : `0x7cdba0`, `0x8c29c0`, `0x8cdd50`, `0x8ce8c0`, `0x8d09e0` | aucune vue |
| Victoire | 2 : `0x66f484`, `0x670f7c` (abonné) | 2 : `0x671a40`, `0x6735b0` (abonné) | aucune vue |
| Émission | 6 appels, un seul sur `+0x990` : `0xa5a214` | un seul sur `+0x990` : `0xa5b1a5` | aucune vue sur `+0x990` |

Les nombres d'appelantes sont ceux de Windows pour la paire (4), l'attaque (1), l'ajout (5) et la victoire (2).
Le code d'émission est partagé par tous les signaux `void(Player*)` : ne pas le détourner.
Les copies en ligne des visiteurs sont sans effet sur la conception, qui ne détourne pas cette fonction.

## 2. Ordre dans `TurnManager` **[lu]**

`0xa5a1d8` / `0xa5b170`, second argument non nul :

| Étape | arm64 | x86_64 |
|---|---|---|
| **signal `signaux+0x990`, toute première action** | `0xa5a214` | `0xa5b1a5` |
| culture du tour, `[Player+0x6f8]` (sautée si `0x9bedfc` / `0x9b5ed0` est vrai, sans doute les barbares **[déduit]**) | `0xa5a260` | `0xa5b204` |
| — touristes domestiques du tour précédent : `C+0x5d0 = C+0x5b8` | `0x8dadc0`, `0x8dae58` | `0x8c1724`, `0x8c1798` |
| — **culture versée au dogme** (`0x8dbf00` / `0x8c29c0`, puis l'ajout) | `0x8db150` | `0x8c19fd` |
| — majeur : tourisme des villes | `0x8db2b8` | `0x8c1c24` |
| — majeur : **attaque** | `0x8db2c0` | `0x8c1c2c` |
| — majeur : faveur, puis domination culturelle | `0x8db2c8`, `0x8db2d0` | `0x8c1c34`, `0x8c1c3c` |
| — majeur : visiteurs du tour dans `C+0x5e8` | `0x8db3d0` | `0x8c1d7c` |

## 3. Décalages et données

Identiques dans les deux tranches, sauf la disposition d'un nœud.

| Objet | Windows → Mac |
|---|---|
| Joueur | culture `+0x6f0` → `+0x6f8` ; diplomatie (rencontres) → `+0x6e8` ; id `+0xe0` ; vivant `+0x260` ; actif `+0x290` ; « compté dans `n` » `+0x278` |
| Culture `C` | joueur `+0x90` → `+0x98` ; culture accumulée `+0x598` → `+0x5a0` ; domestiques `+0x5b0` → `+0x5b8` ; variable suivie des domestiques `+0x5a0` → `+0x5a8` ; domestiques du tour précédent `+0x5c8` → `+0x5d0` ; visiteurs du tour `+0x5e0` → `+0x5e8` |
| Tableaux de `C` | tourisme par cible `+0x490` → `+0x498` ; touristes par cible `+0x5f8` → `+0x600`. Pointeurs vers des `i32`, indexés par l'id |
| `PlayerManager` | majeurs **vivants** `+0xb50..+0xb58` ; liste dont la taille donne `n` : `+0x10d0..+0x10d8` ; tous les vivants `+0x50..+0x58` |
| Exigence | référence faible à elle-même `+0x8`/`+0x10` ; active (`u8`) `+0x1c` ; définition `+0x20` ; **attaquant `+0x30`** ; **défenseur `+0x40`** ; son propre signal `+0x50` ; état (`u32`) `+0x68` ; connexion `+0x88` (nœud, signal) |
| Gestionnaire de victoire | équipe gagnante `+4` (−1 : aucune), victoire `+8`, exigences `+0x80..+0x88` par 0x30 octets |

| Donnée | Windows | arm64 | x86_64 |
|---|---|---|---|
| Partie | `180b8aa68` | `0x1390218` | `0x13dc0b0` |
| Paramètres globaux | — | `0x1390220` | `0x13dc0b8` |
| `DoTurn` à faire | `180b8adb0` | `0x1394150` | `0x13e0118` |
| Premier `DoTurn` du tour | `180b8adf0` | `0x1394190` | `0x13e0158` |
| À activer | `180b8ae30` | `0x13941d0` | `0x13e0198` |
| Tour de jeu fini (octet seul) | `180b8ab21` | `0x13936e5` | `0x13df675` |

- **Diviseurs** : globales, pas constantes. `[[0x1390220]+0x6d0]` = 100, `[[0x1390220]+0x6e0]` = 200 en Gathering Storm (mêmes
  décalages que Windows). Un diviseur inférieur à 1 donne une prise nulle.
- **Quel drapeau tester** : `premier DoTurn` (`0x1394190` / `0x13e0158`). C'est lui qui dit « n'a pas fait son premier `TurnManager` du tour ».

| Drapeau (`u8` par id) | Levé **[lu]** | Baissé **[lu]** |
|---|---|---|
| `0x1394190` / `0x13e0158` | **début du tour de jeu seulement** (`0x9f4db8` / `0x9edd40`), et création de partie (`0x9f4cb8`) | **`Processor::Update` d'un joueur seulement** (`0x9f6600` / `0x9ef833`) |
| `0x1394150` / `0x13e0118` | les mêmes, et chaque activation (`0x9f50dc` / `0x9ee0e0`) | `0x9f6604` / `0x9ef837`, et `0x9f5064` / `0x9ee070` non lue |
| `0x13941d0` / `0x13e0198` | les mêmes ; **tous les humains à chaque phase** (`0x9f4f98` / `0x9edf60`) ; humains non simultanés par `0x64139c` | activation ; `0x9f5a10` / `0x9eebb0` |

- Les trois passent par la sauvegarde (`0x9f45e8`, `0x9f4a98`). `0x13941d0` seul ne convient pas : il est relevé après le premier tour.
- Le test complet reste celui de `culturelle.md` : majeur, vivant (`+0x260`), `0x1394190` levé, et (actif `+0x290` ? `0x1394150` : `0x13941d0`).
- **Le compteur `TOUR_MAJEUR` reste indispensable** : `0x9f6600` et `0x9f6604` baissent les deux drapeaux **avant** l'appel du `TurnManager`
  (`0x9f6610`). Quand le signal du dernier joueur part, plus personne n'est « attendu ».
- **Tour de jeu fini** : `0x13936e4` et `0x13936e5` (`0x13df674`, `0x13df675`) sont mis à 1 ensemble par `0x6428a0` / `0x642670`, et à 0 ensemble au
  tour suivant (`0x642338` / `0x6420f0`) **[lu]**. Le second commande l'avance du numéro de tour. Lequel des deux est
  `180b8ab21` est **[déduit]** de l'ordre des octets ; leurs vies étant identiques, le choix est sans effet.
- **`n`** : `0x9e99f0` y met les majeurs dont `Player+0x278` est levé, sans retester la vie (`+0x260`) **[lu]**.
- **A rencontré** : faux pour soi-même et pour un joueur absent de `PlayerManager+0x2b48` ; relation symétrique, une seule case par
  paire **[lu]**. Les listes sont remplies par id croissant.
- **Prise** : la case de tourisme n'est lue que si l'id de la cible est ≤ 21, sinon 0 **[lu]**.

### Attaquant et défenseur **[lu]**

`o = [exigence+0x30]` ou `[exigence+0x40]` ; `s = o.vtable[+0x18](o, &guid, 1)` ; `joueur = s.vtable[+0x8](s)`. Le GUID fait 16 octets :
`0x44aef4223bca4c49`, puis `0x3afdce3e7b85108a`. `s` peut être nul, d'un côté ou de l'autre : le test rend alors 1.
Le test rend 0 (« remplie ») si le défenseur n'est pas majeur ou si c'est l'attaquant lui-même.

### Chemin vers les abonnés

```
signaux    = [[base + 0x1390218] + 0x288]        x86_64 : 0x13dc0b0       (Windows : +0x280)
signal     = signaux + 0x990                      vtable +0, sentinelle +8, nombre d'abonnés (u32) +0x10
sentinelle = [signaux + 0x998]                    créée au premier abonnement : peut être nulle
```

| Nœud | Windows | arm64 | x86_64 |
|---|---|---|---|
| suivant / précédent | `+0` / `+8` | `+0` / `+8` | `+0` / `+8` |
| tampon de la `std::function` | — | `+0x10` | `+0x10` |
| **pointeur vers le foncteur** | `+0x48` | **`+0x28`** | **`+0x30`** |
| compteur de références (`u32`) | `+0x50` | `+0x30` | `+0x40` |
| taille | — | 0x38 | 0x50 |

- Liste circulaire ; un nouvel abonné est ajouté en queue ; la sentinelle a un foncteur nul **[lu]**.
- Le foncteur tient dans le tampon : le pointeur vaut `nœud+0x10`. Foncteur : vtable `+0`, **exigence `+8`** (`nœud+0x18`).
- **Identification sans ambiguïté** : pointeur de foncteur non nul **et** `[foncteur]` = `base + 0x1366440` (arm64) ou
  `base + 0x13b3d10` (x86_64). C'est la table de `std::__function::__func` de la lambda
  `TouristsExceedStaycationers::OnInitialize` (nom RTTI). Elle n'est écrite que par l'abonnement et les deux clonages **[lu]**.
- Contrôle possible en plus : `[exigence]` = `base + 0x132a2f0` / `base + 0x1377bc0`.

## 4. Réécrire les domestiques

**Accès en écriture** : `0x4f3950(C+0x5a8, &valeur)` / `0x4e5500`, même effet que `18064a6d0` **[lu]**. Si `[var+8]` n'est pas nul, il
inscrit l'adresse de la variable dans l'ensemble des modifiées (`std::set`, `+0x38`, `+0x40`, `+0x48`), sans doublon ; puis il écrit `[var+0x10]`
et rend `var`. Il ne lit pas la table virtuelle : il convient à toute variable `i32`. Le jeu ne l'appelle pas pour la culture, où la même séquence est
recopiée en ligne ; la disposition est la même. Une copie identique existe en `0x9a6fa0` / `0x99bf60`.

```
pour chaque A, puis P, dans PlayerManager+0xb50..+0xb58, A ≠ P, id(P) < 22 :
    si rencontrés([A+0x6e8], id P) & 0xff : paire(A.C, id P)
pour chaque P de la même liste :
    d = [[0x1390220]+0x6d0]
    v = d < 1 ? 0 : (P.C+0x5a0 >> 8) / d  −  somme sur A ≠ P rencontrés de prise(A.C, P)
    0x4f3950(P.C+0x5a8, &v)
```

- `>>` arithmétique, division tronquée vers zéro.
- **« Pris à un joueur »** se recalcule par `prise(A.C, Player* P)`, sur les majeurs vivants que P a rencontrés **[lu]**. Juste après les
  paires, `[A.C+0x600][id P]` donne la même valeur sans appel **[déduit]**.

## 5. Détour du test du couple

| | arm64 `0xd1753c` | x86_64 `0xd2df20` |
|---|---|---|
| **À copier** | **16** (24 au plus : `adrp` à `+0x18`) | **15** (18 au plus : `mov rax,[rip+…]` à `+0x12`) |
| Saut posé | 16 | 14 |
| Emplacement dans la table de l'exigence (`+0xb8`) | **`0x132a3a8`** | **`0x1377c78`** |
| Table de l'exigence | `0x132a2f0` | `0x1377bc0` |

- **`+0xb8`, et non `+0xb0` comme sous Windows** : le compilateur du Mac met deux destructeurs en tête. `+0xb0` est l'abonnement.
- La partie copiée ne contient ni adresse relative, ni appel, ni saut.
- **Le début n'est pas unique** : 18 autres exigences en arm64 et 14 en x86_64 ont les mêmes 64 premiers octets, à l'adresse relative
  près (`Ally`, `PlayerHasMet`, `OpenBorders`…). L'empreinte de la fonction entière, comme pour les autres sites, lève
  l'ambiguïté. Pour une recherche par motif, exiger que l'emplacement ci-dessus pointe sur la fonction.
- Dans le fichier, les pointeurs de table peuvent être codés par `dyld` ; en mémoire, comparer à `base + adresse`.
- Autre voie, non étudiée : remplacer ce seul pointeur de table au lieu de modifier le code.
- `0xc7b03c` appelle aussi le test à la création de l'exigence, sans publier : même raison que sous Windows de rendre 1.

## 6. Sûreté de la réévaluation **[lu]**

**Appel conseillé** : `foncteur(f, &joueur)`, où `f` est une copie sur la pile de `{vtable, exigence}`, avec un joueur majeur. Il vérifie que
le défenseur existe, que le joueur est majeur et que `[exigence+0x1c] ≠ 0`, appelle le test par la table (donc le
détour), puis `état(exigence, résultat, 1)`. `0xc7b210(exigence, 1)` / `0xc95970` fait pareil sans joueur.

**Si la victoire détruit cette même exigence** :

1. `0xc7b458` prend une référence forte par `[exigence+0x10]` avant de publier : l'exigence reste valide pendant toute la publication.
2. Après la publication, elle ne relit que sa pile et le bloc de contrôle, puis relâche la référence. L'exigence peut être
   détruite là.
3. Le foncteur ne lit ensuite que le témoin de pile. **Aucune relecture de l'exigence**, dans les deux tranches.

**Pendant l'émission par le jeu** : l'émetteur prend une référence sur le nœud courant, appelle le foncteur s'il n'est pas nul, prend une
référence sur le suivant, puis relâche le courant. Le désabonnement vide aussitôt le foncteur du nœud et baisse les deux
compteurs ; un nœud encore tenu reste chaîné, sans être appelé, et n'est libéré qu'au passage de l'émetteur.

**Pour notre parcours**, hors émission, un nœud désabonné est libéré immédiatement. Donc :

- relever les exigences d'abord, ne garder aucun nœud ;
- **avant chaque appel, reparcourir la liste** depuis la sentinelle et vérifier que l'exigence y est encore, avec la bonne vtable ;
- s'arrêter dès qu'elle n'y est plus : la victoire vide `gestionnaire+0x80..+0x88` et détruit les exigences.

La sentinelle n'est pas détruite par ce chemin. La victoire relâche les ensembles d'exigences ; que cela supprime *toutes* les
exigences culturelles suppose que personne d'autre ne les tienne **[déduit]** : la vérification couvre les deux cas.

## Non trouvé ou non vérifié

- **Rien n'a été observé en partie.** Seule la version 1.4.6 a été lue ; les empreintes doivent bloquer toute autre version.
- Effet exact du suivi des variables modifiées, et moment où l'ensemble est vidé : non étudiés.
- `0x9f5a10` / `0x9eebb0` n'a qu'une appelante, `0x9bcfe8` : sans doute l'équivalent de `18005db70` (joueur ressuscité) **[déduit]**.
- Constructeur des signaux : non lu. La vtable du signal `+0x990` devrait être `0x12b4ca8` / `0x1302e58` (`Signal<void(Player*)>`)
  **[déduit]** de son type ; ne pas en faire une condition de pose.
- Noms des appelantes hors tour de la paire (concert de rock, luxes) : seulement comptées, pas rapprochées une à une.
- Un gagnant déjà désigné : `0x66f484` / `0x671a40` le vérifient, pas l'abonné. C'est la destruction des exigences qui protège.

## Annexe : 48 premiers octets

```
test      arm64  0xd1753c ff 43 01 d1 f6 57 02 a9 f4 4f 03 a9 fd 7b 04 a9 fd 03 01 91 f4 03 00 aa 08 2c 00 b0 08 85 40 f9 08 01 40 f9 e8 0f 00 f9 00 18 40 f9 35 89 89 d2
test      x86_64 0xd2df20 55 48 89 e5 41 57 41 56 41 54 53 48 83 ec 20 48 89 fb 48 8b 05 47 77 5b 00 48 8b 00 48 89 45 d8 48 8b 7f 30 49 bf 49 4c ca 3b 22 f4 ae 44 4c 89
foncteur  arm64  0xeace88 ff 03 01 d1 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 f4 03 01 aa 68 1f 00 90 08 85 40 f9 08 01 40 f9 e8 0f 00 f9 13 04 40 f9 60 22 40 f9 28 89 89 d2
foncteur  x86_64 0xee5140 55 48 89 e5 41 56 53 48 83 ec 20 49 89 f6 48 8b 05 2b 05 40 00 48 8b 00 48 89 45 e8 48 8b 5f 08 48 8b 7b 40 48 b8 49 4c ca 3b 22 f4 ae 44 48 89
etat      arm64  0xc7b458 ff 03 01 d1 f6 57 01 a9 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 08 70 40 39 48 07 00 34 f5 03 02 aa f6 03 01 aa f3 03 00 aa 14 68 40 b9 00 10 40 f9
etat      x86_64 0xc95c10 55 48 89 e5 41 57 41 56 41 54 53 48 83 ec 10 80 7f 1c 00 0f 84 d0 00 00 00 41 89 d7 41 89 f4 48 89 fb 44 8b 77 68 48 8b 7f 20 48 8b 07 ff 50 48
reeval    arm64  0xc7b210 f4 4f be a9 fd 7b 01 a9 fd 43 00 91 08 70 40 39 88 01 00 34 f3 03 01 aa f4 03 00 aa 08 00 40 f9 08 5d 40 f9 00 01 3f d6 e1 03 00 aa e0 03 14 aa
reeval    x86_64 0xc95970 55 48 89 e5 41 56 53 80 7f 1c 00 74 21 41 89 f6 48 89 fb 48 8b 07 ff 90 b8 00 00 00 41 0f b6 d6 48 89 df 89 c6 5b 41 5e 5d e9 72 02 00 00 5b 41
visiteurs arm64  0x8dd390 f6 57 bd a9 f4 4f 01 a9 fd 7b 02 a9 fd 83 00 91 f3 03 00 aa b8 39 04 94 15 a8 45 f9 16 ac 45 f9 bf 02 16 eb a0 02 00 54 14 00 80 52 04 00 00 14
visiteurs x86_64 0x8c40d0 55 48 89 e5 41 57 41 56 41 54 53 48 89 fb e8 dd 0d 12 00 4c 8b b8 50 0b 00 00 4c 8b a0 58 0b 00 00 45 31 f6 eb 0e 66 2e 0f 1f 84 00 00 00 00 00
paire     arm64  0x8e8acc fc 6f ba a9 fa 67 01 a9 f8 5f 02 a9 f6 57 03 a9 f4 4f 04 a9 fd 7b 05 a9 fd 43 01 91 f6 03 01 aa f4 03 00 aa e0 03 01 aa f6 4c eb 97 f5 03 00 aa
paire     x86_64 0x8d0430 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 18 41 89 f4 49 89 fe 89 f7 e8 d2 e3 ad ff 4c 89 f7 48 89 45 c8 48 89 c6 e8 a3 01 00 00 49 8b 9e
prise     arm64  0x8e8c78 f8 5f bc a9 f6 57 01 a9 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 56 55 00 90 d6 82 08 91 c8 02 40 f9 09 d1 46 b9 3f 05 00 71 0b 04 00 54 08 e1 46 b9
prise     x86_64 0x8d0600 55 48 89 e5 41 57 41 56 41 55 41 54 53 50 4c 8d 3d a3 ba b0 00 49 8b 07 45 31 ed 83 b8 d0 06 00 00 00 0f 8e cb 00 00 00 83 b8 e0 06 00 00 00 0f
attaque   arm64  0x8dc26c ff 83 01 d1 fa 67 01 a9 f8 5f 02 a9 f6 57 03 a9 f4 4f 04 a9 fd 7b 05 a9 fd 43 01 91 f3 03 00 aa 08 4c 40 f9 00 95 43 f9 66 81 04 94 fb 3d 04 94
attaque   x86_64 0x8c2d90 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 28 48 89 fb 48 8b 87 98 00 00 00 48 8b b8 28 07 00 00 e8 39 33 13 00 e8 04 21 12 00 4c 8b a0 50
culture   arm64  0x8dad94 ff c3 01 d1 fa 67 02 a9 f8 5f 03 a9 f6 57 04 a9 f4 4f 05 a9 fd 7b 06 a9 fd 83 01 91 f3 03 00 aa 00 4c 40 f9 39 90 03 94 00 05 00 34 74 ba 45 b9
culture   x86_64 0x8c1700 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 28 48 89 fb 48 8b bf 98 00 00 00 e8 40 48 0f 00 84 c0 74 7a 8b 8b b8 05 00 00 4c 8b bb c8 05 00
ajout     arm64  0x8e5584 fc 6f ba a9 fa 67 01 a9 f8 5f 02 a9 f6 57 03 a9 f4 4f 04 a9 fd 7b 05 a9 fd 43 01 91 ff 43 07 d1 f5 03 02 aa f3 03 00 aa e0 03 01 aa 27 9f f6 97
ajout     x86_64 0x8ccbb0 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 81 ec f8 01 00 00 49 89 d7 48 89 fb 89 f7 e8 7f 44 dc ff 41 89 c6 e8 87 eb ca ff 48 89 c7 44 89 f6 e8
victoire  arm64  0x66f4d0 ff 43 02 d1 fc 6f 03 a9 fa 67 04 a9 f8 5f 05 a9 f6 57 06 a9 f4 4f 07 a9 fd 7b 08 a9 fd 03 02 91 f5 03 02 aa e1 13 00 b9 f3 03 00 aa af d4 ed 97
victoire  x86_64 0x671a70 55 48 89 e5 41 57 41 56 41 55 41 54 53 48 83 ec 48 41 89 d6 89 75 a0 49 89 fd e8 c1 8c b4 ff 44 89 f1 48 8b 10 48 8b 40 08 48 29 d0 48 c1 f8 03
emission  arm64  0x535840 ff 43 01 d1 f8 5f 01 a9 f6 57 02 a9 f4 4f 03 a9 fd 7b 04 a9 fd 03 01 91 16 04 40 f9 16 0c 00 b4 f4 03 01 aa f5 03 00 aa c8 32 40 b9 08 05 00 11
emission  x86_64 0x52aca0 55 48 89 e5 41 57 41 56 41 55 41 54 53 50 4c 8b 67 08 4d 85 e4 0f 84 4c 01 00 00 49 89 f6 49 89 ff 41 ff 44 24 40 eb 20 b8 04 00 00 00 48 8b 0f
desabo    arm64  0x3f18 f4 4f be a9 fd 7b 01 a9 fd 43 00 91 f4 03 00 aa e0 03 01 aa 7d f4 2b 94 f3 03 00 aa 80 06 00 b4 88 12 40 b9 08 05 00 51 88 12 00 b9 74 42 00 91
desabo    x86_64 0x44b0 55 48 89 e5 41 56 53 49 89 fe 48 89 f7 e8 be 6d b0 00 48 89 c3 48 85 c0 0f 84 b3 00 00 00 41 ff 4e 10 4c 8d 73 10 48 8b 7b 30 48 c7 43 30 00 00
majeur    arm64  0x9bee9c fd 7b bf a9 fd 03 00 91 88 4e 00 d0 08 01 09 91 08 01 40 f9 01 e0 40 b9 e0 03 08 aa 1c 11 e7 97 df 29 e7 97 08 16 83 52 e8 a6 a4 72 1f 00 08 6b
majeur    x86_64 0x9b5f60 55 48 89 e5 48 8d 05 6d 61 a2 00 48 8b 00 8b b7 e0 00 00 00 48 89 c7 e8 34 e4 9b ff 48 89 c7 e8 6c 4b 9c ff 3d b0 18 37 25 0f 94 c0 5d c3 66 90
rencontre arm64  0x91fb20 f4 4f be a9 fd 7b 01 a9 fd 43 00 91 f3 03 01 aa f4 03 00 aa d4 2f 03 94 7f 02 01 71 28 01 00 54 08 a4 55 f9 08 59 73 b8 1f 05 00 31 a0 00 00 54
rencontre x86_64 0x90c9a0 55 48 89 e5 41 56 53 89 f3 49 89 fe e8 0f 85 0d 00 83 fb 40 77 1e 48 8b 80 48 2b 00 00 89 d9 83 3c 88 ff 74 0f 49 8b 86 98 00 00 00 39 98 e0 00
ecriture  arm64  0x4f3950 f8 5f bc a9 f6 57 01 a9 f4 4f 02 a9 fd 7b 03 a9 fd c3 00 91 f4 03 01 aa f3 03 00 aa 15 04 40 f9 75 04 00 b4 f6 03 15 aa c8 0e 44 f8 c8 00 00 b5
ecriture  x86_64 0x4e5500 55 48 89 e5 41 57 41 56 41 55 41 54 53 50 49 89 f6 48 89 fb 4c 8b 7f 08 4d 85 ff 74 54 4d 8d 67 40 49 8b 47 40 48 85 c0 75 72 4d 89 e5 49 83 3c
```
