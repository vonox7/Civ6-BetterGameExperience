# Victoire culturelle : défense de tous, puis attaque, puis test

Analyse statique du GameCore 1.0.12.58 (base `0x180000000`, programme Ghidra `…-013455`). Rien n'a été testé en jeu.
Code : [`priorites_culture.rs`](../../proxy/src/priorites_culture.rs) et [`priorites.rs`](../../proxy/src/priorites.rs). **[lu]** = vu dans le code ou les données du jeu ; **[déduit]** = raisonnement à partir de ce qui est lu.
`C` désigne le composant culture d'un joueur, dont `Player+0x6f0` contient le pointeur.

## Conclusion

- **L'ordre du salon change réellement l'issue.** La victoire n'est pas testée à la fin du tour de tous, mais **au tout début du
  `TurnManager` de chaque joueur majeur**, avant sa culture. À cet instant, les joueurs précédents ont déjà attaqué et lui n'a
  pas encore reçu sa défense du tour.
- **Un attaquant placé avant son défenseur dans le salon est donc avantagé** : le début du tour du défenseur sert de test avec
  l'attaque neuve et la défense de la veille. Placé après, il n'est testé qu'au début du tour suivant, tout étant à jour.
- **Conception retenue** (§6) : pendant la passe, l'exigence répond « non remplie » ; après le `TurnManager` du dernier majeur, IA
  comprises, on recalcule tous les touristes, puis on réévalue une fois, l'attaquant à la plus grande marge d'abord.
- **L'attente se termine toujours**, à condition de tester `180b8adf0` (premier tour pas encore fait), et pas `180b8ae30` seul : celui-ci
  est relevé pour les humains à chaque phase du tour.
- Un seul détour nouveau, `18089dea0`. Culture et tourisme ne sont ni différés ni rejoués.

## 1. Défense : culture et touristes domestiques

`180344a30` (TurnManager) appelle `18027d3c0(C)` en `180344ae3`, seule appelante **[lu]**. Ordre interne **[lu]** :

1. Joueur majeur : `C+0x5c8` (domestiques du tour précédent) reçoit `C+0x5b0`.
2. Culture du tour `18027abe0`, plus le report `C+0x430`, versée au dogme en cours par `18027bf30` → `1802844e0`.
3. Joueur majeur : `180282d40` (tourisme des villes), **`18027a0e0` (attaque)**, `18027d150` (tourisme → faveur diplomatique),
   `18027c190` (domination culturelle, notifications), puis `C+0x5e0` = visiteurs du tour.
4. `1802822f0` : doctrines devenues interdites, puis événements.

`1802844e0(C, dogme, &progression)` **[lu]** : plafonne la progression au coût, calcule le gain, puis, si le gain est positif :

```
C+0x598 += gain                                        culture accumulée, 24.8
C+0x5b0  = (C+0x598 >> 8) / 100 − 18027ea50(C)         touristes domestiques
```

- **Cache, pas calcul à la lecture** : `C+0x5b0` n'est rafraîchi qu'ici et par `180282cb0` (§2). `GetStaycationers` lit une copie
  du cache d'interface.
- **Division entière**, après avoir retiré la fraction. 100 = `TOURISM_CULTURE_PER_CITIZEN` (`globales+0x6d0`).
- `18027ea50` : somme des touristes que les autres prennent à ce joueur. **Les domestiques baissent donc quand on est visité.**
- **Sans dogme en cours, la culture n'entre pas dans la défense** : elle va dans le report `C+0x430`. De même, ce qui dépasse le
  coût d'un dogme n'est compté que lorsqu'il est versé au suivant, au tour d'après.
- Autres appelantes de `1802844e0` : `180280fb0` (dogmes offerts au hasard), `1802828e0` (joueurs non majeurs), `180284010`
  (dogme retiré), et `1806f1360`, une fonction qui la prend en argument et dont l'usage n'a pas été identifié.

## 2. Attaque : tourisme et touristes en visite

`18027a0e0(C)`, appelée seulement en `18027d56e`, parcourt les majeurs vivants rencontrés **[lu]** :

```
18027ca80(C, &t, cible)             tourisme du tour envers cette cible
C+0x490[cible] += t                 tourisme accumulé par paire, 24.8
180282cb0(C, cible)                 C+0x5f8[cible] = 18027ce10(…) ; cible.C+0x5b0 −= (nouveau − ancien)
```

`18027ce10(C, cible)`, touristes pris à la cible **[lu]** :

```
total    = (cible.C+0x598 >> 8) / 100
prise    = ((C+0x490[cible] >> 8) / 200) / n          n = éléments de PlayerManager+0x10d0
demande  = 18027e960 : somme des prises de tous les attaquants sur cette cible
si total < demande : prise = prise × total / max(1, demande)
```

200 = `TOURISM_TOURISM_TO_MOVE_CITIZEN` en Gathering Storm (`globales+0x6e0`, 150 dans le jeu de base). `n` : `180307250` y ajoute
les majeurs, dans une branche qui ne reteste pas la vie du joueur ; « tous les majeurs de la partie, morts compris » est **[déduit]**.

- **Les visiteurs sont en cache par paire** (`C+0x5f8`). Le total `1802805b0(C)` est une somme refaite à chaque lecture, sur les
  majeurs rencontrés.
- **État des autres lu par `18027ca80` [lu]** : religion majoritaire de la cible (`180315470`, recomptée sur ses villes), réductions
  (`+0x550`, `+0x568`), ère, gouvernement des deux (`+0xc0`), route commerciale, frontières ouvertes, monopoles. `1802a6690` y ajoute
  une part du tourisme d'un allié. Les touristes domestiques de la cible ne sont pas lus.
- Religion, ère et routes de la cible peuvent changer dans son propre tour : un petit effet d'ordre existe aussi ici
  **[déduit]**. Il joue sur le montant du tourisme, pas sur le test.
- **L'ordre culture/attaque ne compte que si la cible est saturée** (`total < demande`) : la prise dépend alors de la culture de la
  cible au moment du calcul. Sinon la prise ne dépend que du tourisme accumulé, et la culture de la cible recalcule ses
  domestiques avec les prises courantes : le résultat final est le même dans les deux ordres **[déduit]**.

`180282cb0` a trois autres appelantes, toutes hors du calcul normal : `18074eac0` et `18037cee0` (concert de rock), `18087bb70`
(effet de tourisme par ressource de luxe) **[lu]**.

## 3. Test de victoire

Données (`Victories.xml`) **[lu]** : l'équipe gagne si **un** de ses membres (`COLLECTION_TEAM_PLAYERS`, ANY) remplit, contre **chacun** des
majeurs hors de l'équipe (`COLLECTION_MAJOR_OPPOSING_PLAYERS`, ALL), `REQUIREMENT_TOURISTS_EXCEED_STAYCATIONERS`. Un objet existe
donc par couple (attaquant, défenseur).

**Comparaison `18089dea0` [lu]** : non remplie si `1802805b0(attaquant) <= défenseur.C+0x5b0`. Il faut donc
**visiteurs > domestiques, strictement**, contre chaque adversaire. Les visiteurs ne sont pas répartis par équipe : ce sont ceux d'un joueur.

**Déclenchement [lu]** : c'est un abonnement, pas une boucle de contrôle.

```
180344a30 TurnManager, premier ≠ 0, toute première action (180344a81)
  180226e80(signaux+0x990, joueur)                 seule émission de ce signal trouvée
    abonné posé par 18089d730 → 18097f3a0 → 18096a7b0(exigence, &joueur)
      si le joueur qui commence est majeur : état = 18089dea0(exigence) ; 1809755e0 le publie s'il change
        ensemble 180974a30 → collection ALL 1809402e0 → ensemble → collection ANY → ensemble de l'équipe
          → 180256e70 → 1802553b0(gestionnaire, équipe, victoire)
```

- `18096a7b0` ne filtre pas sur le couple : **chaque début de tour d'un majeur, IA ou humain, réévalue tous les couples**.
- **La propagation est immédiate à chaque étage [lu]** : `180974a30` (ensemble) et `1809402e0` (collection) recalculent leur état et
  l'émettent aussitôt (`180375c80`), sans drapeau « à refaire plus tard ». Le gagnant est donc désigné sur-le-champ.
- `180049390`, `1800498f0` et `180049ba0` ne testent pas cette victoire.
- **Concert de rock** : il change les touristes aussitôt, mais la victoire n'est constatée qu'au début de tour d'un majeur
  suivant. Rien dans `18074eac0` ni `18037cee0` ne réévalue l'exigence.
- **Chargement** : `180751b60` recrée les exigences (`1802560d0`), et `1808ef260` évalue leur état initial avant que l'abonné de l'équipe soit posé.
  Une condition déjà remplie dans la sauvegarde pourrait donc ne pas déclencher la victoire, faute de changement
  d'état ; une chaîne du jeu signale ce cas **[déduit]**.
- Une collection qui change (majeur éliminé) est recalculée sur-le-champ (`1809813c0`) **[lu]**, avec les états des couples déjà en mémoire.
- `1802553b0` a deux appelantes : `180256e70` (l'abonné) et `180256b90` (commande Lua `1806d7ff0`, refusée s'il y a déjà un vainqueur).

**Deux vainqueurs au même contrôle** : `1802208e0` ajoute les abonnés en queue et `180226e80` les parcourt dans cet ordre **[lu]**.
Les exigences sont créées équipe par équipe, joueurs dans l'ordre de la liste (`18022a2b0`, `180751b60`) **[lu]**. La première équipe
dont le dernier couple devient vrai gagne : en pratique, celle du plus petit identifiant **[déduit]**.

**Après un vainqueur** : `1802553b0` désabonne et détruit toutes les exigences de victoire, écrit l'équipe en `gestionnaire+4` et la
victoire en `+8`, puis émet l'événement `0x1c79a5d4` **[lu]**. Aucun second vainqueur n'est possible. Le drapeau `RequiresMultipleTeams`
fait abandonner s'il reste moins de deux équipes de majeurs.

## 4. Effet de l'ordre du salon

Pour deux humains A et B, à chaque tour T :

| Instant | État vu par le test |
|---|---|
| début du tour du 1er | tout à jour de T−1 |
| début du tour du 2e | 1er : culture et attaque de T ; 2e : culture et attaque de T−1 |
| début du tour du 1er, en T+1 | tout à jour de T |

**Exemple** (deux majeurs, `n` = 2, donc 400 de tourisme par touriste). Avant le passage de tour :

- A a 20 300 de tourisme accumulé sur B : 20 300 / 200 = 101, / 2 = **50 visiteurs**. Il en gagne 100 ce tour.
- B a 10 190 de culture accumulée : 101 − 50 = **51 domestiques**. Il en gagne 20 ce tour. 50 > 51 est faux.

| | A avant B | B avant A |
|---|---|---|
| 1 | A attaque : 20 400 → 51 visiteurs, B tombe à 50 | B reçoit sa culture : 10 210 → 102 − 50 = 52 |
| 2 | **début du tour de B : 51 > 50, A gagne** | début du tour de A : 50 > 52, non |
| 3 | la culture de B (102 − 51 = 51) arrive trop tard | A attaque : 51 visiteurs, B a 51 |
| 4 | | début du tour suivant : 51 > 51, non ; la partie continue |

Mêmes joueurs, mêmes gains, issue opposée **[déduit]** du code lu. À trois joueurs ou plus, l'attaquant profite du décalage
contre chaque défenseur placé après lui, et un tiers placé tôt l'aide en prenant lui aussi des touristes au défenseur.

La **domination culturelle** (`C+0x4b8`, posée par `18027c190`) a le même défaut : elle compare les visiteurs neufs aux domestiques
pas encore à jour. Elle agit sur la loyauté (`180117160`, `CITIZEN_IDENTITY_PRESSURE_MOD_CULTURAL_DOMINANCE`) et sur d'autres calculs
non étudiés. Différer le test de victoire ne la corrige pas.

## 5. IA et ordre réel de passage

**Partie en réseau** (`1801658b0` : LAN, INTERNET et deux autres modes) **[lu]** : `180049170` puis `180049060` activent d'abord tous les joueurs non
humains, un par un, par identifiant. Les phases des humains ne commencent qu'après. **En réseau, une IA passe donc avant les humains,
même en guerre.** Exception : un humain remplacé par une IA avant son tour, qui passe alors après d'autres humains.
**Hors réseau**, les joueurs non simultanés passent par identifiant, IA et humains mêlés.

- **IA qui attaque un humain** : toujours avantagée aujourd'hui, en réseau. Son attaque est testée avant la culture des humains.
- **Humain qui attaque une IA** : jamais avantagé. L'IA a déjà reçu sa culture du tour.
- **IA contre IA** : même règle qu'entre humains, par ordre de passage.

## 6. Conception finale : (a) + (a′), tous les majeurs attendus

**(a)** : différer le seul test de victoire. **(a′)** : recalculer juste avant tous les touristes par paire, pour que la saturation d'une
cible ne dépende plus de l'ordre.

Variantes écartées : différer l'attaque (`18027a0e0`) change les montants de tourisme (villes, religion, ère, routes lues après la
production), la faveur, la domination et leurs notifications ; cumuler les deux n'apporte rien.

### 6.1 Majeur encore attendu

| Drapeau | Levé | Baissé |
|---|---|---|
| `180b8ae30` à activer | tous, début du tour de jeu (`18005c2d0`) ; **tous les humains à chaque phase** (`18005c1e0`) ; `18004a040` au chargement | activation (`18005de40`) ; joueur ressuscité (`18005db70`) |
| `180b8adb0` tour à faire | `18005c2d0` ; chaque activation | `18005ca80`, `18005cb00` |
| `180b8adf0` premier tour à faire | **`18005c2d0` seulement** (et `18005d040`, création de partie) | **`18005ca80` seulement** |

Tous sont levés pour les 64 emplacements, IA comprises, et relus de la sauvegarde (`18005d450`) **[lu]**. Prédicat **[déduit]** de ces filtres :

```
attendu(j) = majeur(j)                       1802f9860
          && [j+0x258] != 0                  vivant
          && 180b8adf0[id] != 0              n'a pas fait son premier TurnManager de ce tour de jeu
          && ( [j+0x288] != 0 ? 180b8adb0[id] != 0      actif, sera traité par 18005e2d0
                              : 180b8ae30[id] != 0 )    sera activé par 18005d2c0 ou 18005d310
```

Énumérer par `PlayerManager+0xb50` (majeurs vivants, reconstruite par `180307250` à chaque changement), avec `0 <= id < 64`.

**L'activation ne demande rien au client** : `18005d2c0` (non simultanés) et `18005d310` (humains simultanés) testent vivant, inactif et
`180b8ae30`, et se partagent tous les cas par `1802f98c0`. Le `TurnManager` suit l'activation, pas le clic de fin de tour **[lu]**. Donc :

| Cas | Effet |
|---|---|
| Spectateur BSM | majeur humain vivant : activé et traité comme les autres |
| Humain parti ou absent | s'il reste humain, activé ; s'il devient IA, `18005d2c0` l'active |
| Éliminé pendant la passe | `[j+0x258]` tombe, plus attendu ; s'il était le dernier, voir le solde |
| Emplacement fermé, observateur hors partie | jamais vivant, jamais attendu |
| Majeur sans ville, encore vivant | activé, `TurnManager` normal |
| Ressuscité en cours de tour (`1802fa9a0`) | `180b8ae30` = 0 et inactif : non attendu, malgré `180b8adf0` = 1 |
| Partie chargée au milieu d'un tour | drapeaux relus avant la création des exigences ; un duplicata désactivé par `18004a040` a déjà `180b8adf0` = 0 |
| Congrès et phases suivantes | `180b8ae30` relevé, `180b8adf0` = 0 : non attendu |

Aucun module du dépôt ne détourne les fonctions d'activation (`180049060`, `1800492e0`, `18005d2c0`, `18005d310`, `18005de40` sont absentes de ses
sources). `drop_slot` garde humain un joueur parti : il reste activé. `absent_reactivation` et `congres` n'agissent que sur une
**ré**activation, après le premier tour. `vision_guerre` appelle toujours l'originale de `180049390`.

**Borne dure : `180b8ab21`.** Reste un cas théorique, un humain devenu « simultané » après le début de la phase, qui ne serait pas activé.
`180049060` ne trouve alors personne et `18004afc0` appelle quand même `1800498f0`, qui met `180b8ab21` à 1 (tour de jeu fini) puis sort ; `180049390` le remet à 0
à la passe suivante **[lu]**. Des drapeaux relevés ne suffiraient pas à finir l'attente : ils veulent dire « encore attendu ». Le solde
(§6.2) doit donc aussi se déclencher sur `180b8ab21` ≠ 0. **Le test a lieu au plus tard à la fin du tour de jeu.**

### 6.2 La passe rend la main entre deux majeurs

Oui **[lu]**. `18004afc0` sort de sa boucle dès que `180049060` a activé un joueur sans changer de phase : donc **après chaque activation d'IA
en réseau**, et entre deux humains non simultanés, où s'écoule tout le tour du premier. Elle sort aussi après 100 itérations. Le tour suivant est
fait par la prochaine `18063e2e0`. Seuls les humains simultanés d'une même phase passent dans la même boucle.

- Un concert de rock ou une commande joués dans l'intervalle modifient l'état tout de suite ; le test final les prend en compte.
- `apres_passe()` survient donc avec des majeurs encore attendus. Drapeau `attente`, gardé d'une passe à l'autre :

```
fin de la passe la plus externe :
    si attente et (personne d'attendu ou [180b8ab21] != 0) : test final forcé ; attente = faux
    sinon si quelqu'un est attendu et [180b8ab21] == 0      : attente = vrai
```

- « Forcé » : pendant ce test, le détour de `18089dea0` appelle l'originale même si `attendu` n'est pas vide.
- Le test fait à la sortie du dernier `TurnManager` baisse aussi `attente`. Au chargement, la recalculer (quelqu'un d'attendu) : une machine
  qui rejoint a la même valeur que les autres, les drapeaux du jeu étant sauvegardés **[déduit]**.

### 6.3 Déroulement

1. **`hook_tour`**, `premier` ≠ 0 et joueur majeur, **IA comprises** : un compteur à part, `TOUR_MAJEUR`, autour de l'originale. `REPORT` doit
   rester réservé aux humains : les merveilles et les personnages en dépendent.
2. **Détour de `18089dea0`** : l'originale si le test est forcé ; sinon rendre 1 si `TOUR_MAJEUR` > 0 ou si un majeur est attendu ; sinon l'originale. Le compteur est indispensable :
   `18005ca80` a déjà baissé les drapeaux du joueur quand le signal part.
3. **À la sortie**, après `departager()` et `designer_tous()`, compteur revenu à 0 et personne d'attendu : test final.
4. **Test final** : toutes les paires (§6.4), puis tous les `C+0x5b0`, puis les marges, puis les exigences (§6.5).

`1808ef260` évalue aussi à la création, en ignorant l'ancien état : rendre 1 donne « non remplie », ce qui convient. Mieux, une condition déjà
remplie au chargement repasse à 1 pendant la passe, puis à 0 au test final, et déclenche la victoire **[déduit]**.

### 6.4 Recalcul des touristes (a′)

```
pour chaque majeur vivant A, pour chaque majeur vivant P, P ≠ A, id(P) < 22 :
    si 1802a6be0([A+0x6e0], id(P)) & 0xff : 180282cb0([A+0x6f0], id(P))
pour chaque majeur vivant P :
    C = [P+0x6f0] ; c = [180b8aa70]+0x6d0 (i32)
    v = c < 1 ? 0 : ([C+0x598] >> 8) / c − 18027ea50(C)
    *(i32*)18072a920(C+0x5a0) = v
```

- **Écriture** : `18064a6d0(var, i32 *valeur)` et `*(i32*)18072a920(var) = v` font la même chose **[lu]** : la variable est inscrite dans l'arbre des
  modifiées (`[var+8]+0x38`) si `[var+8]` ≠ 0, puis la valeur est écrite en `var+0x10`. **Le troisième argument de `18064a6d0` est ignoré** : `r8b` est écrasé avant
  toute lecture. Aucun événement n'est émis dans l'appel. `18072a920` est déjà `EN_ECRITURE` dans `priorites.rs` : rien à ajouter.
- **« Majeur »** : `1802f9860(Player*)` → u8, niveau de civilisation `253718b0`. **« A rencontré »** : `1802a6be0(diplomatie, u32 id)` → octet bas ; faux pour soi-même.
  Les deux boucles du jeu parcourent `+0xb50` et utilisent ces fonctions **[lu]**.
- **Paire à jour** : `180282cb0` réécrit les mêmes valeurs. Seul effet, la variable est marquée modifiée ; ni événement, ni notification **[lu]**.
- **Indépendance de l'ordre** : `18027ce10` et `18027e960` ne lisent que le tourisme accumulé `C+0x490`, la culture accumulée `C+0x598`, les rencontres et `n`, jamais
  `C+0x5f8` ni `C+0x5b0` **[lu]**. Une fois toutes les attaques faites, chaque paire a donc une valeur unique, et la réécriture efface les corrections
  successives de `C+0x5b0`. Vérifié sur 3 000 cas tirés au hasard, dont 2 809 avec une cible saturée, 6 ordres chacun : aucun écart. C'est un
  modèle de la formule, pas le jeu.
- `spectateurs.rs` détourne `18027ce10` et `18027e960` : les appels ci-dessus passent par ces détours et gardent le même `n`.
- `C+0x5e0`, la faveur et la domination du tour gardent leurs valeurs d'avant.

### 6.5 Réévaluer sans danger

**`18096a7b0` ne relit pas l'exigence après la victoire [lu]** : `1809755e0` est son dernier appel. Celle-ci prend elle-même une référence forte (`18098ce30` sur le
`weak_ptr` en `exigence+0x08`) avant d'émettre, et la rend à la fin : l'exigence ne peut pas être détruite sous ses pieds.
**`180226e80` protège le nœud, pas l'exigence** : `+0x50` est incrémenté avant l'appel, et le nœud n'est libéré qu'au passage au suivant.
Le destructeur `1808a1ba0` déconnecte l'abonné (`1802fb490`) : foncteur `+0x48` mis à 0, compteur baissé, et nœud délié et libéré s'il tombe à 0.

**Notre code n'a donc aucune référence à prendre ni à rendre**, s'il ne garde pas de pointeur de nœud pendant un appel :

1. `sig = [[180b8aa68]+0x280] + 0x990` ; `S = [sig+8]` ; si `S` = 0, rien à faire.
2. Relever sans rien appeler : `n = [S]`, tant que `n` ≠ `S`, `n = [n]`. Garder `f = [n+0x48]` si `f` ≠ 0, `[f]` = vtable `180ab9fd8`, et `e = [f+8]` avec `[e]` = vtable `180a91870`.
3. Pour chaque exigence, dans l'ordre voulu : **reparcourir la liste** pour vérifier que `e` y est encore, puis appeler aussitôt `18096a7b0(e, &joueur)`, où
   `joueur` est un `Player*` majeur vivant. Si `e` a disparu, ne pas la lire.
4. Faire tout cela hors de l'émission du signal : c'est le cas à la sortie de `180344a30` et dans `apres_passe()`.

**Attaquant et défenseur [lu]** (`18089dea0`, `18089ce20`) :

```
objet(ref) = r = ([[ref]+0x10])(ref, &clé, 1) ; r ≠ 0 ? r − 8 : 0        clé : 16 octets en 180a9a4f8, copiés sur la pile
joueur(o)  = ([[o]+0x08])(o)                                               Player*
attaquant  = joueur(objet([exigence+0x30]))      défenseur = joueur(objet([exigence+0x40]))
```

Clé : `49 4c ca 3b 22 f4 ae 44 8a 10 85 7b 3e ce fd 3a`, identique dans les trois versions. À lire au relevé, avant tout appel.

**Marge** : grouper les exigences relevées par attaquant, et prendre le minimum de `1802805b0(C attaquant) − défenseur.C+0x5b0` sur ses propres
couples. Sauter, comme `18089dea0`, un objet nul, un défenseur non majeur ou égal à l'attaquant. Ce sont ainsi les adversaires du jeu, sans
avoir à lire les équipes. Trier par marge décroissante, puis par identifiant, et traiter d'affilée toutes les exigences d'un attaquant :
l'équipe ne gagne qu'au dernier couple rempli. Un attaquant de marge ≤ 0 ne peut pas gagner.

### 6.6 Effets de bord

- La victoire tombe après le dernier `TurnManager` ; un concert décisif est jugé après la culture de tous.
- En guerre à tours dynamiques, le test attend le dernier humain, donc après les actions des précédents.
- La domination culturelle garde son défaut d'ordre (§4).
- **Désynchronisation** : tout dépend de l'état simulé et de drapeaux sauvegardés. Le risque propre est un détour non posé sur une machine : même garde
  tout ou rien (`ST_POL`) que l'existant.

## 7. Fonctions et portage

| Adresse | Prototype | Appelantes | Copiable |
|---|---|---|---|
| `18089dea0` test d'un couple, **à détourner** | `u32 (exigence)`, 0 remplie, 1 non | vtable `180a91870+0xb0`, par `18096a7b0` et `1808ef260` | 15 |
| `18096a7b0` réévaluation | `void (exigence, Player**)` | saut en `18097f3a4` | 10, à appeler seulement |
| `180282cb0` touristes d'une paire | `void (C, u32 cible)` | `18027a0e0`, `18037cee0`, `18074eac0`, `18087bb70` | 25 |
| `18027ea50` pris à un joueur | `i32 (C)` | `1802844e0` | 25 |
| `1802805b0` visiteurs | `i32 (C)` | 8, dont `18089dea0` | 25 |
| `1802f9860` majeur | `u8 (Player*)` | nombreuses | — |

« Copiable » : octets d'instructions entières avant le premier champ relatif. Aucune copie en ligne vue. Le début de `1808ddd40` est identique à
`18089dea0`, mais c'est une autre exigence (vtable `180a9ed00`).

| Déjà dans les tables (.58) | 1.0.12.54 | 1.0.12.74 | Rôle |
|---|---|---|---|
| `180344a30` | `180342730` | `1803442f0` | `TurnManager`, détour existant |
| `18072a920` | `1804fc4d0` | `18072a960` | accès en écriture à une variable |
| `1802a6be0` | `1802a6550` | `1802a64d0` | a rencontré |
| `1802f9820` | `1802f8eb0` | `1802f9830` | est humain |
| `180b8aa68`, `180b8aa70` | = | = | jeu, paramètres |
| `180b8adb0`, `180b8adf0` | = | = | drapeaux de tour |
| `180b8e140` | = | = | `PlayerManager` |

| À ajouter (.58) | 1.0.12.54 | 1.0.12.74 | Confirmé par |
|---|---|---|---|
| `18027ea50` | `18027fa50` | `18027f120` | unique ; appel de `1802844e0` |
| `1802805b0` | `1802815b0` | `180280c80` | unique ; appel de `18089dea0` |
| `180282cb0` | `180283ec0` | `180283380` | unique ; 4 appelantes |
| `1802f9860` | `1802f8ef0` | `1802f9870` | unique ; 4 appelantes |
| `18089dea0` | `18089ac20` | `18089de60` | unique ; case `+0xb0` de la vtable |
| `18096a7b0` | `180969a20` | `18096a7f0` | unique ; saut du foncteur |
| `180a91870` | `180a91588` | `180a919e0` | case `+0xb0` = `18089dea0` |
| `180a9a4f8` | `180a9a7a8` | `180a9a628` | lue par `18089dea0`, 16 octets égaux |
| `180ab9fd8` | `180aba108` | `180aba0b8` | écrite par la case `+0xa8` (`18089d730`) |
| `180b8ab21` | `180b8ab21` | `180b8ab21` | octet, tour de jeu fini ; 4 références concordantes |
| `180b8ae30` | `180b8ae30` | `180b8ae30` | `18005c2d0`, `18005de40` |

Méthode : octets de chaque fonction entière, champs relatifs masqués, cherchés dans `.text` des GameCore de `binaires_jeu` ; toutes les
références relatives des fonctions appariées concordent. Les longueurs `.pdata` sont égales. Les décalages de champs sont donc les mêmes
dans les trois versions **[lu]**.

**Lignes pour `proxy/src/patch.rs`**, à insérer à leur place triée. `FIXUPS` couvre ici chaque fonction ajoutée en entier ; seuls des champs relatifs
diffèrent, et les lignes déjà présentes ont été retirées. Les longueurs des tableaux sont à augmenter (aujourd'hui 197, 249, 1451 et 5619). À repasser par `cargo test` (`tables_sur_les_gamecore`) et `analyses/epic/scripts/gen_fixups.py`, non lancés ici.

```
MOVED :
(0x1_8027_ea50, 0x1_8027_f120), (0x1_8028_05b0, 0x1_8028_0c80), (0x1_8028_2cb0, 0x1_8028_3380),
(0x1_802f_9860, 0x1_802f_9870), (0x1_8089_dea0, 0x1_8089_de60),
(0x1_8096_a7b0, 0x1_8096_a7f0), (0x1_80a9_1870, 0x1_80a9_19e0), (0x1_80a9_a4f8, 0x1_80a9_a628),
(0x1_80ab_9fd8, 0x1_80ab_a0b8), (0x1_80b8_ab21, 0x1_80b8_ab21), (0x1_80b8_ae30, 0x1_80b8_ae30),

MOVED_54 :
(0x1_8027_ea50, 0x1_8027_fa50), (0x1_8028_05b0, 0x1_8028_15b0), (0x1_8028_2cb0, 0x1_8028_3ec0),
(0x1_802f_9860, 0x1_802f_8ef0), (0x1_8089_dea0, 0x1_8089_ac20),
(0x1_8096_a7b0, 0x1_8096_9a20), (0x1_80a9_1870, 0x1_80a9_1588), (0x1_80a9_a4f8, 0x1_80a9_a7a8),
(0x1_80ab_9fd8, 0x1_80ab_a108), (0x1_80b8_ab21, 0x1_80b8_ab21), (0x1_80b8_ae30, 0x1_80b8_ae30),

FIXUPS (24 nouvelles) :
(0x1_8028_05ca, 0xb2, 0x22), (0x1_8028_05cb, 0x65, 0x51), (0x1_8028_0610, 0xcc, 0xec), (0x1_8028_0611, 0x65, 0x57),
(0x1_8028_2cca, 0x32, 0x62), (0x1_8028_2ccb, 0x22, 0x1b), (0x1_8028_2cfa, 0x22, 0x92), (0x1_8028_2cfb, 0x7c, 0x75),
(0x1_8028_2d27, 0xa5, 0x05), (0x1_8028_2d28, 0x79, 0x73), (0x1_802f_986d, 0x07, 0xf7), (0x1_802f_986e, 0x12, 0x11),
(0x1_802f_9872, 0xea, 0xca), (0x1_802f_987a, 0x52, 0x32), (0x1_8089_deb2, 0x42, 0xb2), (0x1_8089_deb3, 0xc6, 0xc7),
(0x1_8089_dee9, 0x0b, 0x7b), (0x1_8089_deea, 0xc6, 0xc7), (0x1_8089_df1b, 0x41, 0x91), (0x1_8089_df66, 0x46, 0x56),
(0x1_8089_df67, 0x26, 0x2d), (0x1_8096_a7bd, 0x37, 0x27), (0x1_8096_a7be, 0xfd, 0xfe), (0x1_8096_a7ed, 0x6f, 0x3f),

FIXUPS_54 (28 nouvelles) :
(0x1_8028_05ca, 0xb2, 0x52), (0x1_8028_05cb, 0x65, 0x39), (0x1_8028_0610, 0xcc, 0x3c), (0x1_8028_0611, 0x65, 0x4f),
(0x1_8028_2cca, 0x32, 0xa2), (0x1_8028_2ccb, 0x22, 0x04), (0x1_8028_2cd8, 0x34, 0x44), (0x1_8028_2cd9, 0xa1, 0x9d),
(0x1_8028_2cfa, 0x22, 0xc2), (0x1_8028_2cfb, 0x7c, 0x85), (0x1_8028_2cfc, 0x4a, 0x27), (0x1_8028_2d27, 0xa5, 0x45),
(0x1_8028_2d28, 0x79, 0xbe), (0x1_8028_2d29, 0x3c, 0x06),
(0x1_8089_deb2, 0x42, 0x72), (0x1_8089_deb3, 0xc6, 0xfb), (0x1_8089_dee9, 0x0b, 0x3b), (0x1_8089_deea, 0xc6, 0xfb),
(0x1_8089_df1b, 0x41, 0x51), (0x1_8089_df1c, 0xb9, 0xe2), (0x1_8089_df66, 0x46, 0xc6), (0x1_8089_df67, 0x26, 0x68),
(0x1_8096_a7bd, 0x37, 0x77), (0x1_8096_a7be, 0xfd, 0x0d), (0x1_8096_a7bf, 0x12, 0x13), (0x1_8096_a7ed, 0x6f, 0x8f),
(0x1_8096_a7ee, 0xf0, 0xf4), (0x1_8096_a810, 0xcc, 0x2c),
```

**Contexte .58** :

```
1802a6be0  48 89 5c 24 08 57 48 83 ec 20 8b da 48 8b f9 e8 8c ff 05 00 83 fb 41 73 47 48 8b 80 48 2b 00 00 83 3c 98 ff 74 3a 48 8b 87 90 00 00 00 8b b8 d8
18072a920  40 53 48 83 ec 30 48 8b 41 08 48 8b d9 48 85 c0 0f 84 ef 00 00 00 4c 8d 50 38 48 89 4c 24 40 49 8b 0a 41 b0 01 4c 8b c9 48 8b 41 08 80 78 19 00
18027ea50  48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 20 48 8b f1 33 ff e8 12 81 08 00 48 8b a8 58 0b 00 00 48 8b 98 50 0b 00 00 48 3b dd 74
1802805b0  48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 20 48 8b f1 33 ff e8 b2 65 08 00 48 8b a8 58 0b 00 00 48 8b 98 50 0b 00 00 48 3b dd 74
180282cb0  48 89 5c 24 08 48 89 6c 24 18 56 57 41 56 48 83 ec 20 48 8b e9 8b da 8b ca e8 32 22 dc ff 48 8b d0 48 8b cd 4c 8b f0 e8 34 a1 ff ff 48 8b 95 f8
1802f9860  48 83 ec 28 8b 91 d8 00 00 00 48 8b 0d 07 12 89 00 e8 ea b4 e6 ff 48 8b c8 e8 52 04 e7 ff 3d b0 18 37 25 0f 94 c0 48 83 c4 28 c3
18089dea0  48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 40 0f 10 05 42 c6 1f 00 48 8b d9 48 8d 54 24 20 48 8b 49 30 41 b0 01 0f 11 44 24 20 48 8b 01 ff 50 10
18096a7b0  48 89 5c 24 08 57 48 83 ec 30 0f 10 05 37 fd 12 00 48 8b d9 48 8b fa 48 8b 49 40 48 8d 54 24 20 41 b0 01 0f 11 44 24 20 48 8b 01 ff 50 10 48 85
```

Champs relatifs (4 octets chacun) dans ce contexte : `18027ea50`, `1802805b0` +0x1a ; `180282cb0` +0x1a, +0x28 ; `1802f9860` +0x0d, +0x12,
+0x1a ; `18089dea0` +0x12 ; `18096a7b0` +0x0d ; `1802a6be0` +0x10. Le `jz` de `18072a920` (+0x12) est interne, identique partout.

À la pose, vérifier aussi que `[180a91870+0xb0]` est l'adresse de `18089dea0`, et que `[180ab9fd8+0x10]` pointe sur `48 8b 49 08 e9` suivi d'un saut vers `18096a7b0`.

## Non établi

- Rien n'a été observé en partie. L'exemple du §4 est à reproduire à deux machines, dans les deux ordres du salon.
- Noms de deux des quatre modes réseau de `1801658b0` (`07cd5e0a`, `e75806e8`).
- Un joueur éliminé par une commande, hors passe, alors qu'il était le dernier attendu : le solde se fait à la fin de la passe suivante, supposée
  la même sur toutes les machines **[déduit]**.
- Effets exacts de la domination culturelle hors loyauté.
- **Interface** : `1802844e0` finit par `18027c740(C)` (événements `b6bfb191` et `6331a2b6`), pas (a′). L'affichage des touristes domestiques peut donc rester
  en retard jusqu'au prochain événement de culture **[déduit]**.
- macOS : voir `culturelle_macos.md`, analyse séparée.
