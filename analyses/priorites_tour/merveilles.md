# Merveilles mondiales : priorité au plus grand excédent au passage de tour

Analyse statique du GameCore 1.0.12.58 (base `0x180000000`, programme Ghidra `…-013455`, pas `…-ee6335`), recoupée avec les
journaux de rapports de bug. Rien n'a été testé en jeu et aucun code n'a été écrit.
**[lu]** = vu dans le code ou un journal ; **[déduit]** = raisonnement à partir de ce qui est lu.

## Conclusion

- **La priorité vient de l'ordre des identifiants de joueur.** Tous les humains (tours simultanés)
  font leur `DoTurn` dans une même boucle, avant toute commande. La première ville qui atteint le coût
  crée la merveille aussitôt, et `1803650f0` la retire de toutes les autres files.
- **Solution retenue : différer l'appel entier de `1800f5080`** (AddProgress) quand la merveille est
  disputée, puis rejouer les appels après le `DoTurn` du dernier humain, le plus gros excédent d'abord.
  Rien n'est exécuté avant, donc il n'y a rien à annuler ni à restaurer.
- **Le jeu gère tout le reste au rejeu** : débordement, élément suivant, file vide, 50 % aux perdants.
- **Règles validées par l'utilisateur** : IA hors comparaison ; perdants traités comme aujourd'hui (50 %
  de l'ancienne progression, production du tour à l'élément suivant) ; égalité parfaite : plus petit
  identifiant de joueur.
- Quatre fonctions à détourner : `180344a30` (`TurnManager`, appelée par `18005ca80` ; commune avec [personnages.md](personnages.md)),
  `1800fc330`, `1800f5080`, et `180049ba0` comme filet de sécurité. `1800fae30` n'est plus à détourner.

## 1. Ordre de traitement

Chaîne d'appels **[lu]** :

```
18004afc0 Game::Processor::Update
  180049390 début de tour (tour + 1, 180049170 active les premiers joueurs)
  boucle (100 passages au plus) :
    180049d40 liste des joueurs à traiter
    pour chacun : 18005e2d0 Player::Processor::Update       (appel 18004b16d)
        18005ca80 DoTurn, une fois par tour (drapeau 180b8adb0[id])  (appel 18005e33e)
          180344a30 TurnManager : trésor, science, culture, religion… puis les villes
            18014e770 ville → 1800fc690 → 1800fc330 → 1800f5080 AddProgress
        18005e410 recalcul de ce qui bloque la fin de tour
    180049ba0 joueurs ayant fini                             (appel 18004b190)
    si plus personne d'actif : 180049060 active les suivants, ou 1800498f0 fin du tour
```

- `180049d40` : s'il y a un joueur actif non humain, il rend seulement le premier. Sinon il rend
  **tous les humains actifs**, dans l'ordre du vecteur `PlayerManager+0x50` **[lu]**.
- `180307250` remplit ce vecteur en parcourant les emplacements de 0 à 63 : l'ordre est celui des
  identifiants **[lu]**. C'est l'ordre du salon **[déduit]**.
- Les joueurs non simultanés sont activés un par un (`180049060`), puis tous les simultanés d'un coup
  (`1800492e0`) **[lu]**.
- Journaux `net_message_debug.log` (BGE-61FC66, BGE-0F85FA) : cités-États, cités libres et barbares
  actifs l'un après l'autre, puis les joueurs 0, 1, 2, 3… activés dans la même seconde **[lu]**.
  Les IA majeures suivent le même chemin non simultané **[déduit]**.
- **Même ordre sur toutes les machines [déduit]** : il dépend des identifiants et de l'état simulé.
- **Threads** : la boucle et ses appels sont directs, sans envoi de tâche vu dans ce chemin **[lu]**.
  Tout se passe donc sur le thread de simulation **[déduit]**.
- **Où se placer « après la production de tous »** : à la sortie de `180344a30`, appelée par `18005ca80`, quand plus aucun
  autre humain vivant et actif n'a `180b8adb0[id]` et `180b8adf0[id]` levés (même condition que
  `personnages.md`). Autre point possible : l'entrée de `180049ba0`, dont `18004b190` est le seul appel.

## 2. De la production au bâtiment

La file est à `ville+0x10d0`.

| Décalage dans la file | Contenu |
|---|---|
| `+0x1d0`, `+0x1e0` | éléments (0x38 octets chacun), nombre. Élément : `+0x14` bâtiment, `+0x30` type (1 = bâtiment) |
| `+0x1e8` | ville (`+0xd8` propriétaire, `+0xa8` identifiant) |
| `+0x1f4` | production reportée, virgule fixe 24.8 |
| `+0x1f8` | récupération en attente, ajoutée au report au tour suivant |
| `+0x218` | **progression par bâtiment**, `i32` 24.8 |
| `+0x290` | case de construction par bâtiment, `i16`, −1 si aucune |
| `+0x3a8`, `+0x3ac` | dernier élément construit ; « nouvelle tête de file » |

Le coût est un entier (`1800fd020` pour la tête, `1800fca00` pour un bâtiment donné).

`1800f5080` AddProgress **[lu]** :

1. Si la tête est un bâtiment devenu interdit (`1800f61c0`), elle est retirée et la suivante démarre.
2. File vide : la production va dans `+0x1f4`.
3. `reste = max(0, coût×256 − progression)`, calculé avant l'ajout.
4. `1801049b0` ajoute `(production + report) × multiplicateurs` à la progression, **sans plafond**.
   Les bonus propres aux merveilles (`def+0x158 & 0x40`) sont appliqués ici.
5. `+0x1f4 = 0`.
6. `1800fae30` teste `coût×256 <= progression`. Si oui : retrait de la file, `180101500` (création,
   effets, signaux), progression remise à 0, retour 1. Si non : retour 0 et rien d'autre ne change.
7. Si achevé : `+0x1f4 = min(production, production reportable) − reste`, au minimum 0.
8. Ligne dans `City_BuildQueue.csv`, puis `1800fc5d0` lance l'élément suivant si achevé, et
   `1800fb940` signale une file vide.

Le report de l'étape 7 est compté **avant** multiplicateurs : ce n'est pas l'excédent demandé.
Exemple réel : Paris, Kilwa, 499,9/400, soit 99,9 d'excédent mais 79,7 de report (BGE-141E15, T71).

Si `1800fae30` rend 0 alors que le coût est atteint, l'élément reste en tête avec toute sa
progression.

## 3. Unicité et perdants

- `180101500` → `180364550` → `180365ad0` (merveilles seulement) : notifications aux joueurs humains,
  puis `1803650f0` **[lu ; les deux liaisons virtuelles sont résolues par la table `1809f18a8`]**.
- `1803650f0` parcourt toutes les villes de tous les joueurs, **immédiatement** **[lu]** :
  - ville avec une case de construction pour cette merveille, autre que la gagnante : 50 % de la
    progression (partie entière) est récupérée, la merveille quitte la file, la notification
    `0x68a4372` est envoyée ;
  - ville sans case : simple retrait de la file.
- La récupération (`1800f5550`) est ajoutée **tout de suite** à la nouvelle tête de file si le
  propriétaire est actif (`joueur+0x288`), sinon mise dans `+0x1f8`. Pendant la boucle des humains,
  tous sont actifs, donc c'est immédiat.
- **Perdant traité après le gagnant** : la merveille n'est déjà plus dans sa file quand vient son
  tour. Sa production du tour va entière à l'élément suivant.
- Exemple réel : Washington, 370,1 sur Kilwa au T71 ; au T72, +271,4 sur l'élément suivant, dont
  environ 185 de récupération. Aucun journal ne montre deux villes ≥ coût pour la même merveille
  le même tour **[lu]**.

## 4. Autres façons d'avancer ou d'achever

Toutes sont **immédiates**, pendant le tour du joueur **[lu]** :

| Voie | Fonctions |
|---|---|
| Récolte, déboisement | `18066ab90`, `180670af0` → `1800f5520` → AddProgress, avec report |
| Charge de bâtisseur (type Qin) | `1805df4a0` → AddProgress, second montant 0 : pas de report |
| Ingénieur illustre | `1806640c0` → AddProgress, second montant 0 : pas de report |
| Lua `AddProgress`, `FinishProgress` | `1806c9bf0` ; `1806ca1d0` → `1800fc6b0` |
| Achat, Lua `CreateBuilding` | `180680f70`, `18071c3b0`, `1806c9c90` → `1800fba40` → `180101500`, sans AddProgress |

Une merveille qui atteint son coût pendant le tour est donc finie sur-le-champ, et il n'en reste
aucune trace d'excédent. Ces cas restent « premier arrivé, premier servi » : ils suivent l'ordre des
commandes, pas celui du salon. **Le report ne doit agir que pendant la boucle des `DoTurn`.**

## 5. Conception : différer AddProgress

### Pourquoi différer plutôt qu'annuler

Effets de `1800f5080` quand la tête est une merveille et que `1800fae30` rend 0 **[lu]** :

| Effet | Où |
|---|---|
| Merveille devenue interdite : retirée, élément suivant lancé, production versée à la nouvelle tête | début, `1800f61c0` |
| `progression[index] += (production + +0x1f4) × multiplicateurs` | `1801049b0` |
| Première production : coût en ressources du bâtiment retiré au joueur | `1801049b0`, `18031e960` |
| Case absente : merveille posée sur la carte (`+0x290`, signal) | `1801020b0` |
| Avancement visible sur la carte, signaux `4d2a6519` et `e66012a7` | `1801049b0` |
| `+0x1f4 = 0` | `1800f5080` |
| Ligne `City_BuildQueue.csv`, notification de file vide | fin |

Annuler demanderait donc plus que la progression et `+0x1f4`. Différer l'appel n'a pas ce problème.
`+0x1f8` n'est pas touché ici : `1800fc690` l'a déjà versé dans `+0x1f4`, qui attend le rejeu.

### Calcul de l'excédent sans effet

`1801049b0` n'est **pas** une fonction pure, mais ses multiplicateurs se lisent sans rien écrire **[lu]**.
Tous les produits sont `(i64 a × i64 b) >> 8`, dans cet ordre :

```
m = 0x100
m = m × [file+0x308]
si 1800ff870(file, w) (case au bord d'une rivière) : m = m × [file+0x30c]
r = 1800ff8e0(file, &r, w) ; si r > 0x100 : m = m × r
e = 1802610b0(joueur)
k = fx(1802610f0(e, 0xc1a005d2) × 0.01f + 1.0f) + fx(1802610f0(e, 0x5953bf98) × 0.01f)
m = (([file+0x2a8][w] × k) >> 8) × m
si def+0xf8 != 0 et def+0x100 != 0 : m = m × 1800fe1e0(file, &r, [def+0x218]+0x14)
excédent = progression[w] + ((production + [file+0x1f4]) × m >> 8) − (1800fca00(file, w, −1) << 8)
```

`fx(x)` = `(floorf(x) << 8) | (((x − floorf(x)) × 256.0f) & 0xff)`, en simple précision.
**Le calcul se fait au départage, juste avant le rejeu** : il donne alors exactement ce que le jeu va
trouver. Le faire au moment du report obligerait à gérer un écart entre les deux.

### Ce que change le report dans le `DoTurn`

- **Arguments [lu]** : `1800fc330` passe les adresses de deux entiers de sa pile. AddProgress ne les
  modifie pas, et `1800fc330` ne les relit pas. Copier les **valeurs**.
- **La production dépend du type de la tête [lu]** : `1800fd0e0` donne le type, et `18012f6d0` ajoute les
  bonus de ville propres aux bâtiments, unités ou quartiers. Rejouer telle quelle la valeur d'une
  merveille sur une unité serait faux. Il faut une valeur par type (voir plus bas).
- **`1800fc690` [lu]** : rien après l'appel.
- **Suite de `18014e770`** : croissance, frontières, loyauté, quartiers, électricité. Aucune fonction
  appelée directement **[lu]** (leurs sous-fonctions n'ont pas été suivies) ne lit la progression, `+0x1f4` ni une merveille en tête. `180147e80` lit la tête, mais pour un projet.
- **Reste du `DoTurn`** : aucune lecture de la file vue dans `180344a30` **[lu]** ; toutes ses
  sous-fonctions n'ont pas été suivies.

Pour le gagnant, seul un retard d'un tour existe, sur les étapes placées après la production : suite de
sa ville, villes suivantes, commerce, loyauté, unités. Trésor, science, culture, religion et points de
personnages passent avant les villes : rien n'y est perdu.

### Une production par type de tête

À calculer au moment du report, donc avant la croissance de la ville, comme le jeu le fait aujourd'hui :

| Tête au rejeu (`1800fd0e0`) | Production à passer |
|---|---|
| Bâtiment ou merveille, `0xd8a30267` | `*production` reçue |
| Unité `0x15d11e18`, quartier `0x080d3734` | recalculée par `18012ff20(ville, &t, [file+0x1f0], type, 0)` |
| Projet ou file vide, −1 | `*reportable` reçue (calculée sans type) |

`t` fait 0x60 octets. `A` = `t+0x10`, plafonné par `t+0xc` si `t+8`, puis au minimum `t+4` si `t+0`. `M` : même
règle, à partir de `t+0x30`. Production = `A + A × M / 25600`, division tronquée vers zéro. Avec un
dernier argument nul, aucune mémoire n'est allouée dans `t` **[lu]**. Contrôle possible : le même calcul
avec le type bâtiment doit redonner `*production`.

Les récupérations de 50 % ne dépendent pas du type : elles s'ajoutent aux quatre valeurs. Le détour de
`1800fc330`, seul chemin de la production du tour, sert à distinguer les deux.

### Au rejeu

- **Production** : figée au report, choisie selon la tête. **Multiplicateurs** : relus. Ils peuvent
  différer si un effet a changé entre-temps (autre merveille finie, par exemple). L'écart est le même
  sur toutes les machines, et le calcul de l'excédent en tient compte.
- **Contexte** : aucun joueur courant, verrou ou pile d'édition vu dans la chaîne d'appels **[lu]**. Les
  écritures passent par `18072a920`, qui note la variable modifiée. Au rejeu, retrouver la ville puis
  reprendre la file par `18072a920(ville+0x10c0)`, sans garder l'ancien pointeur.
- **Joueurs encore actifs** : `joueur+0x288` reste levé jusqu'à `180049ba0`. Les 50 % sont donc versés
  tout de suite, comme aujourd'hui.
- **Blocage de fin de tour [lu]** : `18005e410` relit toujours le blocage (`+0xa0` du gestionnaire) et met à
  jour `joueur+0x7a0`. `180b8aeb0[id] == 0` ne fait qu'ajouter un rafraîchissement avant, et `BeginTurn`
  remet ce drapeau à 0. Après le départage, **appeler `18005e410(joueur)` pour chaque joueur touché**.

### Quand différer

Un appel de `1800f5080` est différé si la tête de file est une merveille mondiale `w` et que :

- **pendant le `DoTurn` d'un humain** : un appel est déjà différé pour `w`, ou un autre humain vivant,
  attendu, en cours ou déjà passé, a une ville dont la tête est `w` (`1800fd080`) ;
- **pendant le départage** : toujours.

*Attendu* = vivant (`+0x258`), actif (`+0x288`), humain, `180b8adb0[id]` et `180b8adf0[id]` levés, et
différent du joueur en cours. Si la ville a déjà un appel différé, on additionne les deux montants.

- **Joueur déjà passé sous le coût, non différé** : aucun autre humain n'avait `w` en tête. Il n'a plus de
  production à verser, mais il compte encore comme concurrent : une récupération peut lui revenir.
- **Cas résiduel** : `w` arrive en tête chez B après le passage de A, parce qu'une autre merveille vient
  d'être retirée de la file de B. A a alors joué normalement : s'il avait atteint le coût, il l'a déjà.
- **Récupération de 50 %** versée pendant la passe sur une merveille disputée : elle passe par
  `1800f5080`, donc elle est différée par la même règle.

### Algorithme

```
différés : table (joueur, ville) -> {bâtiment, unité, quartier, reportable, permis}

DÉTOUR 180344a30(tour, premier) :                       // joueur = *tour, premier = ancien adf0[id]
    passe = premier et humain(joueur) et POL actif et option cochée  // drapeaux déjà effacés par 18005ca80
    originale(tour, premier) ; passe = faux
    si différés non vide et aucun humain attendu : départager()

DÉTOUR 180049ba0(processeur) :                          // filet de sécurité
    si différés non vide : départager()
    originale(processeur)

DÉTOUR 1800fc330(file) :
    prod = file ; originale(file) ; prod = nul

DÉTOUR 1800f5080(file, p, r, permis) :
    w = 1800fd080(file)
    si w est une merveille mondiale et (départage ou (passe et disputée(w))) :
        si prod == file : u, q = rendement(ville, unité), rendement(ville, quartier)
        sinon :           u, q = *p, *p                 // récupération de 50 %
        différés[ville] += {*p, u, q, *r} ; permis cumulé par OU ; retour
    originale(file, p, r, permis)

départager() :
    départage = vrai
    tant que différés non vide :
        retirer les villes introuvables (owner + id) ou qui ont changé de propriétaire
        si une ville a une tête qui n'est pas une merveille mondiale :
            e = la première par (joueur, ville)          // perdant : élément suivant
        sinon si une ville a excédent >= 0 :
            w = plus petit index de merveille ayant une telle ville
            e = plus grand excédent sur w ; égalité : plus petit joueur, puis plus petite ville
        sinon :
            e = la première par (joueur, ville)          // sous le coût : rejeu normal
        retirer e de différés
        file = 18072a920(ville+0x10c0)
        x = valeur de e selon 1800fd0e0(file)           // −1 : reportable
        originale(file, &x, &e.reportable, e.permis)
        noter e.joueur
    départage = faux
    18005e410(j) pour chaque joueur noté ou perdant, dans l'ordre des identifiants
```

Une file vide compte comme « tête qui n'est pas une merveille » : le jeu met la production en réserve.

### Cascades et cas limites

- **Gagnant** : l'originale achève `w`, `1803650f0` la retire aux perdants, lance leur élément suivant et
  leur verse 50 %. Ce versement repasse par le détour. Nouvelle tête normale : versé aussitôt. Nouvelle
  tête merveille : ajouté à l'appel différé de cette ville, qui devient candidate pour elle.
- **Deux perdants passant à la même merveille suivante** : ils sont comparés entre eux, eux aussi.
- **`1800f61c0` refuse `w` au rejeu du gagnant** : l'originale retire `w` de sa file et verse à l'élément
  suivant. `w` n'est pas construite, et le tour de boucle suivant choisit le candidat d'après. Reste non
  comparé : une seconde merveille atteinte dans ce même appel.
- **Ville perdue pendant la passe** (loyauté, `180345020`) : son appel est abandonné. Aujourd'hui, elle
  aurait reçu sa production, et peut-être fini la merveille, juste avant de basculer.
- **Terminaison** : chaque tour de boucle retire une entrée. Il n'en naît que lors d'un achèvement, au plus
  une par ville perdante, et une merveille ne s'achève qu'une fois. Garder un plafond (1 000 tours), puis
  rejouer le reste sans détour.
- **Déterminisme** : table triée, jamais parcourue dans un ordre d'adresses mémoire.
- **Sauvegarde** : la table est vide à la fin de chaque passage de boucle. La vider aussi au chargement.

### Options écartées

- **Suspendre `1800fae30`** (première proposition) : oblige à annuler les effets du tableau ci-dessus.
- **Prévoir le résultat avant les `DoTurn`** : ils modifient leurs propres entrées avant la production.
- **Trier les joueurs** : changerait la priorité de tout le reste.
- **Inclure les IA** : il faudrait garder l'attente sur plusieurs passages de `18004afc0`, sauvegarde comprise.

## 6. Portée

- **Merveille mondiale** = `def+0x158 & 0x40` (`IsWonder`) **et** `def+0x40 == 1` (`MaxWorldInstances`).
  `def+0x159 & 0x10` est un autre drapeau : la pose sur une case (`RequiresPlacement`) **[noms déduits]**.
  Dans les données du jeu, aucune merveille `IsWonder` n'a une autre limite que 1.
- **Merveilles nationales d'un mod** (`MaxPlayerInstances`, `def+0x3c`) et **projets** (type 3) : jamais
  concernés. `1800fd080` rend −1 si la tête n'est pas un bâtiment.
- **Unicité [lu]** : `1800f61c0` refuse si le compte mondial (`180142230`), plus les autres villes du joueur
  qui ont la merveille en tête ou posée, atteint `def+0x40`. **Deux villes d'un même joueur ne peuvent donc
  pas la construire ensemble** ; le départage par ville n'est qu'une sécurité.
- **Équipes** : `1803650f0` ne fait aucun test d'équipe, un coéquipier perd aussi la merveille **[lu]**.
- **IA** : elles finissent avant le calcul des humains et gagnent, comme aujourd'hui.
- **Tours non simultanés** : un seul joueur à la fois, rien à départager.

## 7. Adresses et octets

La 1.0.12.74 (SHA-256 `4de40abf…`) est installée et a été lue. « = » : même adresse, mêmes 24 premiers
octets. Les appels et accès relatifs à `rip` changent d'une version à l'autre : `··` marque ces octets.

### À détourner

| Fonction | .58 | .74 | Prototype | Copier |
|---|---|---|---|---|
| `TurnManager`, tour du joueur | `180344a30` | `1803442f0` | `void(tour*, u8 premier)` | 14 |
| Production du tour | `1800fc330` | = | `void(file*)` | 17 |
| AddProgress | `1800f5080` | = | `void(file*, i32*, i32*, u8)` | 14 |
| Joueurs ayant fini | `180049ba0` | `180049bb0` | `void(processeur*)` | 15 |

```
180344a30  48 8b c4                mov  rax,rsp
           48 89 48 08             mov  [rax+8],rcx
           55 41 55                push rbp, r13
           48 8d 68 a1             lea  rbp,[rax-0x5f]    ; 14, reprise 180344a3e (rax doit survivre)
           48 81 ec 98 00 00 00    sub  rsp,0x98
           4c 8b e9 84 d2          mov  r13,rcx ; test dl,dl
           0f 84 27 05 00 00       jz   180344f77

1800fc330  48 89 5c 24 18          mov  [rsp+0x18],rbx
           55 56 57 41 56 41 57    push rbp, rsi, rdi, r14, r15
           48 8d 6c 24 c9          lea  rbp,[rsp-0x37]    ; 17, reprise 1800fc341
           48 81 ec f0 00 00 00    sub  rsp,0xf0

1800f5080  48 89 74 24 20          mov  [rsp+0x20],rsi
           55 41 54 41 55          push rbp, r12, r13
           41 56 41 57             push r14, r15          ; 14, reprise 1800f508e
           48 8d 6c 24 e0          lea  rbp,[rsp-0x20]
           48 81 ec 20 01 00 00    sub  rsp,0x120

180049ba0  48 89 6c 24 10          mov  [rsp+0x10],rbp
           48 89 74 24 18          mov  [rsp+0x18],rsi
           57 41 56 41 57          push rdi, r14, r15     ; 15, reprise 180049baf
           48 83 ec 30             sub  rsp,0x30
           33 ed                   xor  ebp,ebp
           48 89 5c 24 50          mov  [rsp+0x50],rbx
```

Aucun module de `proxy/src` ni de `startup_proxy/src` ne détourne ces quatre fonctions. `coalesce.rs`
détourne `18004afc0`, l'appelant de la boucle : sans conflit.

### À appeler

| Rôle | .58 | .74 | Octets de contrôle |
|---|---|---|---|
| Bâtiment en tête, −1 sinon `i32(file*)` | `1800fd080` | = | `83 b9 e0 01 00 00 00 74 16 48 8b 81 d0 01 00 00` |
| Type de la tête `u32(file*)` | `1800fd0e0` | = | `44 8b 81 e0 01 00 00 83 c8 ff 45 85 c0 74 64 48` |
| Rendement `ptr(ville*, t*, i32, u32, u32 = 0)` | `18012ff20` | `18012ff20` | `48 8b c4 48 89 58 18 48 89 70 20 55 57 41 54 41` |
| Coût `i32(file*, u32, u32 = −1)` | `1800fca00` | même adresse | `40 53 55 41 55 48 83 ec 20 41 8b e8 4c 8b e9 8b da e8 ·· ·· ·· ··` |
| Rivière `u8(file*, u32)` | `1800ff870` | = | `48 89 5c 24 08 57 48 83 ec 20 48 63 da 48 8b f9` |
| Multiplicateur de case `i32*(file*, i32*, u32)` | `1800ff8e0` | = | `48 89 5c 24 10 48 89 74 24 20 57 48 81 ec a0 00 00 00` |
| Multiplicateur de quartier `i32*(file*, i32*, i32)` | `1800fe1e0` | = | `48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48 89 7c 24 20` |
| Modificateurs du joueur `ptr(joueur*)` | `1802610b0` | `180261090` | `8b 15 ·· ·· ·· ·· e9 ·· ·· ·· ·· cc cc cc cc cc` |
| Valeur d'un modificateur `i32(ptr, u32)` | `1802610f0` | `1802610d0` | `40 53 48 83 ec 20 48 8b d9 8b ca e8 ·· ·· ·· ··` |
| Table des bâtiments `ptr()` (début, fin) | `1807d04a0` | `1807d04e0` | `48 83 ec 28 e8 ·· ·· ·· ·· 48 05 20 04 00 00 48` |
| Accès en écriture `ptr(var)` | `18072a920` | `18072a960` | `40 53 48 83 ec 30 48 8b 41 08 48 8b d9 48 85 c0` |
| Ville par identifiant `ptr(PlayerCities*, u32)` | `1802c4360` | `1802c3cd0` | `83 fa ff 74 3d 4c 8b 91 98 00 00 00 48 8b 81 a0` |
| Gestionnaire des joueurs `ptr()` | `180306b80` | `180305dc0` | `48 8b 05 ·· ·· ·· ·· c3 cc cc cc cc cc cc cc cc` |
| Est humain `u8(joueur*)` | `1802f9820` | `1802f9830` | `48 83 ec 28 8b 91 d8 00 00 00 48 8b 0d ·· ·· ·· ·· e8` |
| Blocage de fin de tour `void(joueur*)` | `18005e410` | = | `48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 30 48` |

`1802c4360` ne contrôle pas que l'identifiant rendu est bien celui demandé : comparer `ville+0xa8` et
`ville+0xd8` ensuite.

### Champs

- **Lus** — joueur : `+0xd8` id, `+0x258`, `+0x288`, `+0x6d0` PlayerCities (`+0xd0` : liste des villes, suivant à
  `+0x10`). File : `+0x1d0`, `+0x1e0`, `+0x1e8`, `+0x1f0`, `+0x1f4`, `+0x218`, `+0x2a8`, `+0x308`, `+0x30c`. Bâtiment :
  `+0x40`, `+0xf8`, `+0x100`, `+0x158`, `+0x218`. Drapeaux `180b8adb0`, `180b8adf0` : mêmes adresses en .74.
- **Écrits par le proxy** : aucun champ du jeu. Tout passe par l'originale de `1800f5080` et `18005e410`.

## À vérifier

- **En jeu, à deux machines** : deux humains au-dessus du coût, le plus gros excédent chez le second du
  salon. Contrôler gagnant, débordement, 50 %, notifications, désynchronisation. `City_BuildQueue.csv`
  donne la progression et le débordement ; ses lignes différées arrivent après celles du dernier joueur.
- **Excédent calculé** : le journaliser et le comparer à la progression du CSV, moins le coût.
- **Deux perdants avec la même merveille suivante**, et un perdant dont la file se vide.
- **IA majeures** : confirmer dans un journal qu'elles jouent avant les humains.
- **`180034840`** (ordre de recherche) peut lancer un `DoTurn` hors de la boucle. L'attente durerait alors
  jusqu'au prochain `180049ba0` ; une sauvegarde entre les deux perdrait les appels différés.
- **Script de mod** qui agit sur les files pendant la passe : non étudié.
- **1.0.12.54 (Epic) et macOS** : non regardés ici.
