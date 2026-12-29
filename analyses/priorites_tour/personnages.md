# Priorité sur un personnage illustre après un passage de tour

Question : quand deux joueurs ont assez de points pour le même personnage illustre après un passage de
tour, pourquoi est-il proposé au premier du salon, et où intervenir pour qu'il soit proposé à celui qui a
le plus de points ? Analyse statique du 2026-12-27 sur `GameCore_XP2_FinalRelease.dll` **1.0.12.58**
(`binaires_jeu/1.0.12.58`, projet Ghidra du MCP `ghidra`, programme `…-013455`, base 0x180000000).
Rien n'a été vérifié en partie : voir [À vérifier](#à-vérifier).

Attention : le programme `…-ee6335` du même projet (`binaires/GameCore_XP2_FinalRelease.dll`) est un
build plus ancien, à d'autres adresses. Celles de ce document n'y correspondent pas.

## Conclusion

**Le jeu compare déjà les points, mais trop tôt.** Le réclamant est choisi par `18020d530`, un abonné du
signal « points changés ». À chaque changement, il cherche le joueur éligible qui a le plus de points,
et ne le désigne que si c'est celui dont les points viennent de changer.

Or les points du tour sont ajoutés joueur par joueur, dans le `DoTurn` de chacun. Quand A (premier de la
liste) reçoit les siens, B n'a pas encore reçu les siens et n'est pas éligible : A est le meilleur, il est
désigné tout de suite. Quand B reçoit les siens, le personnage a déjà un réclamant. **L'ajout des points
et l'attribution sont donc entremêlés.**

Conséquence : changer une comparaison ou réordonner la liste ne suffit pas. **Conception validée** : on
reporte la désignation après le `DoTurn` du dernier humain attendu, puis on désigne une fois par classe
celui qui a le plus de points. Égalité parfaite : ordre du salon, comme aujourd'hui.

Deux détours suffisent, `180344a30` et `18020d530`, sans rien à sauvegarder. Un humain désigné avant la passe
(recrutement d'office, points gagnés pendant le tour des IA) garde une **réservation provisoire**, qui
protège le personnage contre les IA ; la résolution la réattribue si un autre humain a plus de points.

## Données

### Points : `PlayerGreatPeoplePoints` (`Player+0x740`)

| décalage | rôle |
|---|---|
| `+0x90` | variable synchronisée du vecteur des points |
| `+0xa0` / `+0xa8` | début / fin du vecteur, un `int` par classe, **en 1/256** |
| `+0xc0` | gains du dernier tour, par classe (variable synchronisée) |
| `+0x158` | points « gratuits » valables pour toutes les classes, en **entier** |
| `+0x298` | joueur |

`1802e3a90(this, int* sortie, classe)` renvoie le total : `[+0x158] * 0x100 + points[classe]`.

### Chronologie : `Game_GreatPeople` (`18020a920` renvoie l'instance)

| décalage | rôle |
|---|---|
| `+0xc0`, lecture `+0xd0/+0xd8` | personnages passés |
| `+0xf0`, lecture `+0x100/+0x108` | personnages présents, **une entrée par classe, indexée par la classe** |
| `+0x120`, lecture `+0x130/+0x138` | refus : couples (individu, joueur) |
| `+0x150` | garanties : (classe, joueur, ère) |

Une entrée fait 0x18 octets : individu `+0`, classe `+4`, ère `+8`, coût `+0xc` (entier),
**réclamant `+0x10`** (-1 : aucun), tour d'octroi `+0x14`. Il n'y a donc jamais deux personnages
disponibles dans une classe.

## Déroulement

### Début du tour de jeu

`BeginTurn` (`180049390`) appelle `1807507f0`, qui appelle la méthode `+0x20` de `Game_GreatPeople` :
`18020a8d0`. Celle-ci fait deux choses, **avant tout gain de points du tour** :

1. `180209c80(this, -1, -1)` : distribue les garanties (voir plus bas) ;
2. `180209fd0` : pour chaque entrée qui a encore un réclamant, appelle le recrutement `18020d950`. Un
   personnage proposé et laissé sans réponse est donc **recruté d'office** au tour suivant.

### Ajout des points

`Game::Processor::Update` (`18004afc0`) construit une liste de joueurs (`180049d40`), puis appelle
`18005e2d0` pour chacun, donc `18005ca80` (`DoTurn`), `180344a30` et `1802e3610`
(`GreatPeoplePoints::DoTurn`). Ce dernier fait, pour chaque classe :

```
gain = 1802e2740(...)
si gain != 0 : 1802e3250(this, classe, &gain)   // ChangePointsTotal
    -> 1802e46a0 (SetPointsTotal)               // plancher à 0
       -> 1802e32d0 : signal (joueur, classe, total, écart)
          -> 18020d530                          // abonné par 18020e3e0
```

Composition de la liste (`180049d40`) :

- s'il y a une IA active, **elle seule** ;
- sinon, **tous les humains actifs**, dans l'ordre de `PlayerManager+0x50`.

En tours simultanés, `1800492e0` active tous les humains à la fois : leurs `DoTurn` tournent alors à la
suite, dans une même boucle (`18004b130`..`18004b18a`).

Dans `180344a30`, les points passent (`1802e3610`) **avant** les villes (`180265410`). Un projet terminé
au passage de tour ajoute aussi des points (`1802e3de0`), donc plus tard dans le même `DoTurn`. Il faut
attendre la fin de `180344a30`, pas seulement celle de `1802e3610`.

### Désignation : `18020d530(GreatPeople*, Player*, classe)`

```
si joueur nul, joueur sans droit aux points (1802e2dc0) ou entrée invalide : retour
meilleur = -1 ; max = -0x100
pour chaque joueur J de PlayerManager+0x50..+0x58 :
    si 180209220(this, J.id, individu)      // coût <= points >> 8, éligible, réclamant == -1
       et total(J, classe) > max :          // strict : égalité au premier de la liste
        meilleur = J ; max = total
si meilleur == joueur du signal :
    18020a040(this, meilleur, individu)     // ClaimPerson
```

`18020a040` revérifie `CanClaim`, écrit le réclamant et envoie la notification `CLAIM_GREAT_PERSON`
(`0xeb9cfe56`) à ce joueur. **Si le joueur n'est pas humain, elle recrute immédiatement**
(`18020d950`). Une IA prend donc son personnage dans son propre `DoTurn`.

Le second joueur éligible ne reçoit rien. Il n'est réexaminé qu'à son prochain changement de points, en
général au tour suivant, ou après un refus du réclamant.

### Éligibilité

`180209af0` (`CanClaim`) exige `180209780` et `coût <= total >> 8`. `180209780` refuse si :

- `180209280` (`CanEarn`) échoue : civilisation sans points, trait de civilisation ou de dirigeant qui
  exclut la classe (`ExcludedGreatPersonClasses` : le Kongo pour les prophètes, donc jamais comparé), maximum par joueur atteint (`GreatPersonClasses.MaxPlayerInstances`, `+0x24`), pas de point
  d'apparition (amiral sans port ni centre-ville côtier) ;
- un **autre** joueur est le réclamant ;
- le joueur a déjà refusé ce personnage.

## Recruter, passer, acheter

Opérations joueur, exécutées par `18030d330`. Les hachages `~CRC32` correspondent.

| opération | hachage | fonction | revérifié à l'exécution |
|---|---|---|---|
| `RECRUIT_GREAT_PERSON` | `0xe8e854ba` | `18020d950` | `CanClaim` : assez de points, pas d'autre réclamant. **Être soi-même le réclamant n'est pas exigé** |
| `REJECT_GREAT_PERSON` | `0x05ace248` | `18020dbf0` | `180209bb0` : être le réclamant |
| `PATRONIZE_GREAT_PERSON` | `0xebdeb9f6` | `18020d6a0` | `1802099c0` : ne pas être le réclamant, aucun autre réclamant, assez d'or ou de foi |

**Recruter.** L'unité est créée (`18020cbe0`), puis les points baissent du coût, moins un éventuel
remboursement en %. `18020cbe0` appelle `18020dec0` : l'entrée passe dans l'historique, les refus de ce
personnage sont effacés et un nouveau personnage est tiré, **sans réclamant**. Le retrait des points
relance `18020d530` pour le recruteur seulement. Un autre joueur assez riche n'est donc pas désigné
aussitôt, mais il passe `CanClaim` et peut recruter depuis l'écran.

**Passer.** Coût de 20 % du prix (`18020cb50` : `coût * 0x14 / 100`), retirés au joueur et au prix du
personnage. Le réclamant est effacé et le refus noté. Le jeu cherche alors **immédiatement** le meilleur
éligible, par points et avec la même règle stricte, et le désigne. Le tri voulu existe donc déjà ici. Si
personne n'est éligible, le personnage reste, sauf si plus aucun joueur ne peut l'obtenir : il est alors
retiré (`18020dec0`).

**Acheter.** Pas de désignation : le premier ordre exécuté l'emporte. L'achat est impossible tant qu'un
autre joueur est réclamant.

**Garanties** (`180209c80`, ajoutées par `180208f60`, l'effet `AdjustGreatPersonGuarantee`, par exemple
le dernier prophète de l'Arabie). Octroi direct dans l'ordre d'ajout, sans regarder les points. Voie à
part, à laisser telle quelle.

**Prophètes.** Même chemin que les autres classes. `18020c350` limite leur nombre (taille de carte et
nombre de religions) et `18020a9e0` ne tire plus rien une fois la limite atteinte. Le perdant du dernier
prophète n'en aura pas d'autre : c'est là que la priorité compte le plus.

**Octrois directs** (`180208fd0` : bâtiment, effet « personnage gratuit ») : aucun ordre par points.

## Ce que voit chaque joueur

`GreatPeoplePopup.lua` (`PopulateData`) affiche « recruter » si `CanRecruitPerson` est vrai et « passer »
si `CanRejectPerson` est vrai.

- **Personnage avec réclamant** : pas de course. Seul le réclamant a la notification, les deux boutons et
  l'obligation de répondre. L'autre joueur ne peut ni recruter ni acheter.
- **Personnage sans réclamant** : vraie course. C'est le cas d'un nouveau personnage révélé après un
  recrutement. Tout joueur qui a les points voit « recruter » (sans « passer » ni notification), et les
  autres peuvent l'acheter. Le premier ordre exécuté l'emporte.

## Conception

### Drapeaux et phases

`180b8adb0[id]` : `DoTurn` à faire. `180b8adf0[id]` : premier `DoTurn` du tour, le seul qui donne des points.
Écritures **[lu]** :

| Où | `adb0` | `adf0` |
|---|---|---|
| `18005d040` nouvelle partie, `18005c2d0` début de `BeginTurn` (avant le recrutement d'office) | 1 pour tous | 1 pour tous |
| `18005de40(p, 1)` activation, y compris reprise du tour et congrès | 1 | inchangé |
| `18005ca80` `DoTurn`, dès l'entrée | 0 | 0 |
| `18005cb00` fin de tour, si le joueur est réactivé | 0 | inchangé |
| `18005d450` chargement | relu | relu |

Le congrès (phases 1 à 3, après la phase 0 qui est le tour normal) relève `adb0` mais pas `adf0`.

**Mode de tour** : `180b617c0` est l'index de phase (-1 dans `BeginTurn` et pendant les IA jouées avant la
phase 0), `180b8ad80` le tableau des phases, mode en `+0x1c` : simultané `0xfd4af2d1`, dynamique
`0xbe9088c4`, séquentiel `0x5681fb60`. En dynamique, `joueur+0x2a0` est faux si l'humain est en guerre avec
un humain ; il est recalculé une seule fois, au début du tour (`180049170`).

**Attente** : seuls comptent les humains vivants et actifs dont les deux drapeaux sont levés. `1800492e0`
active tous les humains simultanés avant leur premier `DoTurn`, ils sont donc tous vus. Un humain absent
fait son `DoTurn` quand même ; un humain éliminé, remplacé, jamais activé ou spectateur n'est pas actif ou
plus humain. L'attente ne bloque donc jamais **[déduit]**.

**Point de détour** : `180344a30` (`TurnManager`) et non `18005ca80`, son unique appelante, qui n'existe pas
sous macOS (voir [macos.md](macos.md)). `18005ca80` ne l'appelle que si `adb0` était levé, après avoir effacé
les deux drapeaux, et lui passe l'ancien `adf0` en second argument **[lu, trois versions]**. Après son retour,
elle ne fait qu'émettre l'événement `0x8953f126` (`1805fc5a0` : joueur, premier passage). Dans GameCore, les
dix autres usages de ce hachage sont tous dans le code des caches de l'interface (`18009db3a` à `1800c7438`) :
aucun gain de points ni de production vu **[lu]**. `1805fc5a0` transmet aussi l'événement à la méthode `+0xa0`
de l'objet `[180b8aa80]`, dont le destinataire n'a pas été suivi, et le nom de l'événement n'a pas été retrouvé.
Départager avant lui paraît donc sans danger **[déduit]** ; un script de mod qui l'écouterait reste à vérifier.

### Réservation provisoire

**Tout réclamant humain présent à la résolution date-t-il du tour en cours ?** Oui, à une exception près.
`180209fd0` appelle le recrutement pour chaque réclamant au début du tour. S'il échoue (points devenus
insuffisants, amiral sans port, maximum atteint, création de l'unité refusée), l'ancien réclamant reste, et
d'origine il bloque le personnage pour tous. Même règle pour lui : comparer les éligibles ; s'il n'y en a
aucun, laisser l'entrée telle quelle.

**A-t-il pu agir ?** Pendant les IA, non : les humains sont inactifs et `18030c100` refuse leurs opérations.
Seule fenêtre : si aucune IA ne joue avant, `18004afc0` rend la main entre l'activation et la passe. C'est
sans danger, l'état est relu : après un recrutement, l'entrée porte un autre personnage sans réclamant ;
après un refus, `180209780` écarte ce joueur.

**Quand réattribuer** : seulement si tous les humains jouent ensemble, sinon on reprendrait un personnage à
un joueur à qui il a déjà été proposé :

```
réattribution = index de phase == 0 et pour tout humain vivant K :
                mode simultané, ou (mode dynamique et K+0x2a0)
```

Sinon (guerre en dynamique, séquentiel, congrès), on ne sert que les personnages sans réclamant.

**Effacer le réclamant** : `18020dbf0` ne passe par aucune fonction dédiée. Elle demande l'accès en écriture
`18072a920(gp+0xf0)`, qui inscrit la variable parmi les changements à synchroniser et rend l'adresse du
vecteur, puis écrit -1 en `+0x10` de l'entrée. Le refus (`gp+0x120`), les points (`1802e3250`) et la baisse
du prix (`+0xc`) viennent après, séparément : il suffit de ne pas les reproduire.

**Comparer** : tant qu'un réclamant existe, `180209780` et `180209220` refusent les autres. On efface donc,
on compare, puis on remet l'ancien par simple écriture s'il reste le meilleur : ni notification ni événement.

**Notification du premier** : elle expire seule. `18005e410` appelle la méthode `+0x48` du gestionnaire
(`18003d760`), puis `18003ca60` et `18003dda0`, qui retire chaque notification dont la méthode `+0x20` rend
vrai. Pour `CLAIM_GREAT_PERSON`, c'est `180652760` : vrai quand le joueur n'est plus réclamant de rien. Le
blocage de fin de tour est relu juste après. Il faut donc appeler `18005e410` pour l'ancien **et** pour le
nouveau. Si l'un a déjà fini son tour (`180b8aeb0`), elle ne purge rien : sans effet sur la partie.

### Pseudo-code final

```
enCours(K) = K vivant (+0x258), humain (1802f9820), actif (+0x288), adb0[K] et adf0[K]

detour_TurnManager(T, premier):                     // 180344a30, partagé avec les merveilles ; J = *T
    si non premier ou non humain(J) : originale(T, premier) ; retour
    REPORT += 1                                     // compteur, voir « Update imbriqué »
    originale(T, premier)
    fini = REPORT == 1 et aucun K de PlayerManager+0x50 avec enCours(K)
    si fini : régler_merveilles()                   // REPORT toujours levé
    REPORT -= 1
    si fini : désigner_tous()

detour_PointsChanges(gp, J, classe):                // 18020d530
    si J nul : retour
    si REPORT > 0 et humain(J) : retour
    originale(gp, J, classe)

désigner_tous():
    gp = 18020a920() ; àRafraîchir = {}
    pour i de 0 à (gp+0x108 - gp+0x100) / 0x18 - 1 : // relire le tableau à chaque tour
        e = gp+0x100 + i*0x18
        si e.individu, e.classe ou e.ère == -1 : continuer
        ancien = e.réclamant (+0x10)
        si ancien != -1 :
            si non réattribution ou non humain(ancien) : continuer
            e = *(18072a920(gp+0xf0)) + i*0x18 ; e.réclamant = -1
        meilleur = nul ; max = -0x100
        pour K de PlayerManager+0x50..+0x58 :
            si non humain(K) : continuer             // IA hors comparaison
            si 180209220(gp, K.id, e.individu) :
                1802e3a90(K+0x740, &t, e.classe)
                si t > max : meilleur = K ; max = t  // strict : égalité à l'ordre du salon
        si meilleur nul ou meilleur.id == ancien :
            si ancien != -1 : e.réclamant = ancien   // rien n'a changé
            continuer
        18020a040(gp, meilleur.id, e.individu)       // écrit, notifie, événement 0x49ebbfc5
        àRafraîchir += meilleur, et ancien s'il existe
    pour K de àRafraîchir, par identifiant : si K actif : 18005e410(K)
```

### Update imbriqué

`18037bd80` (élimination d'un joueur) appelle `18063e2e0`, donc `18004afc0`, si l'éliminé est un humain
encore actif **[lu]**. Une élimination pendant un `DoTurn` (perte de la dernière ville) lancerait donc une
passe complète **à l'intérieur** de ce `DoTurn` **[déduit]**. D'où un compteur et non un booléen, et une
résolution au seul niveau 1 : le `DoTurn` extérieur la fera. Même contrainte pour les merveilles.

### Signaux ignorés

Seuls les signaux reçus pendant un `DoTurn` humain le sont, et `désigner_tous` relit l'état. Une seule
**fuite** : après un `DoTurn` parti seul, le dernier attendu disparaît avant la passe. Le personnage reste
alors sans réclamant et recrutable au clic, jusqu'à la résolution du tour suivant.

**Filet à l'entrée de `180049ba0`** : inutile pour les personnages, il exigerait un état gardé entre deux
messages. Pour les merveilles, il est sans risque s'il reste limité à l'appel d'`Update` en cours et ne
départage pas quand `REPORT > 0` (passe imbriquée).

**Bornes de la boucle, pour les merveilles** : `180049d40` et `180049ba0` ne sont appelées que par
`18004afc0`, dans les deux versions **[lu]**. Mais `180049d40` l'est **deux fois** : `18004b06f`, juste après
`BeginTurn`, puis `18004b114`, en tête de boucle. Après le premier appel, si un humain est actif,
`18004afc0` se termine **sans passer par `180049ba0`** : un drapeau levé dans `180049d40` resterait levé
entre deux messages. Mieux : le compteur `in_step()` de `coalesce.rs`, qui entoure déjà `18004afc0` et
supporte l'imbrication, à condition que ce détour soit toujours posé.

### `DoTurn` parti seul

`180034840` est l'exécution d'un message d'ordre de dogmes et gouvernement (son autre appelant,
`1804182b0`, est réservé aux IA) et finit par `18005e2d0` pour un humain. `18004afc0` rend la main juste
après `BeginTurn` si un humain est déjà dans la liste : un tel message reçu avant la mise à jour suivante
fait partir le `DoTurn` de ce joueur seul.

- **Personnages** : sans conséquence, les autres sont encore attendus.
- **Merveilles** : ne différer que dans `18004afc0`, sinon les candidatures devraient survivre entre deux
  messages, donc à une sauvegarde.

### Notification et fin de tour

`18005e410` recalcule le blocage (`joueur+0x7a0`) si `180b8aeb0[id]` (tour fini) vaut 0. Le jeu l'appelle
juste après `DoTurn` et après chaque opération du joueur. Un réclamant désigné plus tard ne serait
recalculé qu'à la prochaine mise à jour : on l'appelle donc aussitôt, soit la même suite que d'origine.

Humain ayant **déjà fini son tour** : pas de recalcul, et `180049ba0` clôt son tour dans la même passe. Le
personnage lui est réservé, puis recruté d'office au tour suivant s'il a encore les points. C'est déjà le
cas aujourd'hui.

### Contexte de `18020a040`

Elle ne reçoit que des identifiants et ne lit aucun « joueur courant ». Le jeu l'appelle déjà hors du
`DoTurn` du bénéficiaire : après un refus (`18020dbf0`), et depuis `BeginTurn`, sans aucun joueur en cours.

**IA** : à ignorer dans la résolution, comme décidé. `18020a040` recruterait aussitôt pour elles, alors que
d'origine une IA n'est servie que sur son propre signal, que le détour laisse passer. Seul écart : d'origine,
si une IA éligible a plus de points sur le signal d'un humain, personne n'est désigné ; ici, le meilleur
humain l'est. La résolution ne tire aucun nouveau personnage : l'ordre des tirages aléatoires ne change pas.

### Chargement, resynchronisation, arrivée

**Aucun état à garder.** `REPORT` ne vit que le temps d'un appel. `adb0`, `adf0` et l'index de phase sont
sauvegardés (`18004b880`) et relus (`18004abc0`) ; le tableau des phases est reconstruit (`18005b500`) ;
points et réclamants sont dans l'état de la partie. Le correctif doit être actif chez tous.

## Limites

- Les IA jouent avant les humains et se comparent à leurs points d'avant le tour. Un personnage sans
  réclamant pendant leur tour peut être pris ou acheté, comme aujourd'hui.
- En dynamique, dès que deux humains sont en guerre, une réservation d'avant la passe n'est pas réexaminée.
- Un personnage révélé en cours de tour reste au premier clic.

## Adresses

La 1.0.12.74 est installée sur la machine
(`…/DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll`, édition de liens `0x6af3bcb5`, celle de
`BUILDS`). Adresses obtenues par recherche des octets, appels relatifs masqués, une seule occurrence
chacune.

| 1.0.12.58 | 1.0.12.74 | rôle | convention |
|---|---|---|---|
| **`180344a30`** | `1803442f0` | `TurnManager`, tour d'un joueur, **à détourner** | `void(TurnManager*, u8 premier)`, joueur = `*this` |
| `18005ca80` | `18005ca80` | `DoTurn`, son appelante, octets vérifiés | `void(Player*)` |
| **`18020d530`** | `18020dc30` | points changés, **à détourner** | `void(GreatPeople*, Player*, u32 classe)` |
| `18020a040` | `18020a740` | `ClaimPerson`, à appeler | `void(GreatPeople*, i32 joueur, i32 individu)` |
| `180209220` | `180209920` | `CanClaim` et sans réclamant, à appeler | `bool(GreatPeople*, i32 joueur, i32 individu)` |
| `1802e3a90` | `1802e3400` | total des points, à appeler | `int*(Points*, int* sortie, u32 classe)` |
| `18005e410` | `18005e410` | blocage de fin de tour, à appeler | `void(Player*)` |
| `18072a920` | `18072a960` | accès en écriture à une variable synchronisée, à appeler | `ptr(variable*)`, rend `variable+0x10` |
| `180044d60` | `180044d60` | `PlayerManager` | `ptr()` |
| `18020a920` | `18020b020` | `Game_GreatPeople` | `ptr()` |
| `1802f9820` | `1802f9830` | joueur humain (déjà dans `MOVED`) | `bool(Player*)` |
| `180209af0` | `18020a1f0` | `CanClaim` | |
| `180209780` | `180209e80` | `CanRecruit` sans les points | |
| `180209fd0` | `18020a6d0` | recrutement d'office | |
| `18020cbe0` | `18020d2e0` | octroi | |
| `18020d6a0` | `18020dda0` | achat | |
| `18020d950` | `18020e050` | recrutement | |
| `18020dbf0` | `18020e2f0` | refus | |
| `18020dec0` | `18020e5c0` | retrait et tirage du suivant | |
| `1802e3250` | `1802e2bc0` | ajout de points | |
| `1802e46a0` | `1802e4010` | écriture des points et signal | |

Données, mêmes adresses dans les deux versions (déplacements lus dans `18005ca80` et `18005b3e0`) :
`180b8adb0`, `180b8adf0` (64 octets chacun), `180b617c0` (`u32`, index de phase),
`180b8ad80` (pointeur vers un tableau de pointeurs de phase, fin en `180b8ad88`).

Champs lus : joueur `+0xd8`, `+0x258`, `+0x288`, `+0x2a0`, `+0x740` ; `PlayerManager` `+0x50/+0x58`, joueurs
vivants par identifiant croissant ; `Game_GreatPeople` `+0x100/+0x108` ; phase `+0x1c`.

### Octets à l'entrée

`180344a30`. Copier (0, 14), reprendre à 14 ; `rax` porte `rsp`, le saut de retour doit le garder :

```
180344a30 48 8b c4              mov  rax,rsp
180344a33 48 89 48 08           mov  [rax+8],rcx
180344a37 55                    push rbp
180344a38 41 55                 push r13
180344a3a 48 8d 68 a1           lea  rbp,[rax-5fh]
180344a3e 48 81 ec 98 00 00 00  sub  rsp,98h
180344a45 4c 8b e9              mov  r13,rcx
180344a48 84 d2                 test dl,dl
```

`18020d530`. Le `jz` relatif ne se recopie pas : le détour refait le test (joueur nul : retour), copier
(9, 14), reprendre à 14 :

```
18020d530 48 85 d2              test rdx,rdx
18020d533 0f 84 45 01 00 00     jz   18020d67e
18020d539 44 89 44 24 18        mov  [rsp+18h],r8d
18020d53e 48 89 54 24 10        mov  [rsp+10h],rdx
18020d543 53                    push rbx
18020d544 41 54                 push r12
18020d546 48 83 ec 58           sub  rsp,58h
18020d54a 4c 8b e1              mov  r12,rcx
```

Sur leurs 32 premiers octets, ces deux fonctions sont identiques en 1.0.12.74.

Fonctions appelées, octets à vérifier seulement. Une seule ligne : identiques dans les deux versions.

```
18020a040      48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 57 48 83 ec 30 48 8b 99 00 01 00 00 41 8b f8
180209220      40 53 48 83 ec 20 48 8b 99 00 01 00 00 48 8b 81 08 01 00 00 48 3b d8 74 15
1802e3a90      4c 8b ca 45 85 c0 78 34 48 8b 81 a8 00 00 00 48 2b 81 a0 00 00 00 48 c1 f8 02
18005e410      48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 30 48 8b d9 e8 99 e8 fd ff 8b 93 d8 00 00 00
18072a920      40 53 48 83 ec 30 48 8b 41 08 48 8b d9 48 85 c0 0f 84 ef 00 00 00 4c 8d 50 38
180044d60      48 8b 05 01 5d b4 00 48 8b 80 40 02 00 00 c3 cc
18020a920 .58  40 53 48 83 ec 20 8b 1d 04 94 95 00 e8 1f 6c 74 00 4c 8b 40 08
18020b020 .74  40 53 48 83 ec 20 8b 1d 04 8d 95 00 e8 4f 65 74 00 4c 8b 40 08
1802f9820 .58  48 83 ec 28 8b 91 d8 00 00 00 48 8b 0d 47 12 89 00 e8 2a b5 e6 ff
1802f9830 .74  48 83 ec 28 8b 91 d8 00 00 00 48 8b 0d 37 12 89 00 e8 0a b5 e6 ff
```

## Lu dans le code, ou déduit

- **Lu** : l'abonnement au signal, la comparaison, l'ordre des appels de `DoTurn`, la liste des joueurs et son
  ordre par identifiant (`180307250`), les écritures des drapeaux, les phases, la sauvegarde et la relecture,
  l'effet d'un refus et d'un recrutement, le recrutement d'office, les hachages.
- **Déduit** : que l'identifiant suit l'ordre du salon ; que les IA jouent avant les humains en multijoueur
  (`1801658b0` compare un réglage à quatre hachages non identifiés, les journaux cités dans
  [merveilles.md](merveilles.md) vont dans ce sens) ; que l'attente ne bloque jamais.

## À vérifier

- En partie, deux humains en simultané qui franchissent le coût au même passage, le second du salon ayant
  le plus de points : sans le correctif, puis avec.
- La réattribution : le recruteur d'office, plus pauvre après les gains, doit perdre sa notification et son
  blocage de fin de tour, et le plus riche les recevoir.
- L'élimination d'un humain pendant la passe (`Update` imbriqué).
- Un projet terminé au passage de tour, qui ajoute des points après les villes.
- Le statut d'un spectateur dans GameCore, non identifié.
- La 1.0.12.54 (Epic) et macOS n'ont pas été regardés pour ce sujet.
