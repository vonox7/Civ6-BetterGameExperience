# macOS : reverse et essais restants après les PR 44 à 52

Relevé du 2026-12-28, lors de la review de sécurité des PR de vonox7 (main à `15b8dd0`). Tout porte sur
Civ6 Aspyr 1.4.6 (build 376653.178), lu dans les tranches minces arm64 et x86_64. Rien n'a été exécuté
sur un Mac pour ce relevé. Une mise à jour du jeu par Aspyr demanderait de tout relever de nouveau ; les
empreintes font alors refuser la pose.

| PR | Sujet | arm64 | x86_64 (Intel, Rosetta) |
|---|---|---|---|
| 44 | file de jobs libtbb | complet | rien à relever (symboles), essai à faire |
| 45 | plans du Congrès gardés au chargement | complet | adresses bonnes, essai à faire |
| 46 | place pour les relais de l'exe | complet | adresses bonnes, essai à faire |
| 47 | pauses de l'écran de chargement | complet | adresses bonnes, essai à faire |
| 48 | logos sautés par défaut | complet | adresses bonnes, essai à faire |
| 49 | outils de rapport de bug (Python) | sans objet | sans objet |
| 50 | panneau de notifications (Lua) | complet | aucune adresse, essai à faire |
| 51 | écran d'échange avec une IA | complet, course à trancher en jeu | adresses bonnes, essai à faire |
| **52** | **autosave en arrière-plan** | complet | **porté le 2026-12-28, essai à faire** |

## PR 52, x86_64 : relevé complet, portage écrit, jamais lancé

`startup_proxy/src/macos_background_saves.rs` se pose en arm64 et en x86_64 depuis le merge `c62439a` dans main.
Compilé, constantes contrôlées contre les deux tranches, jamais lancé en jeu sur Intel. L'option reste éteinte
par défaut.

**Fonctions x86_64** (exe, base `0x100000000`). Rôles établis en lisant les deux tranches côte à côte :
appelants, suites d'appels, chaînes, vtables, symboles exportés. Adresses, bornes et empreintes FNV-1a 64
recalculées une seconde fois à part. Les tailles vont jusqu'à la fonction suivante, `nop` compris.

| Constante | arm64 | x86_64 | Taille | FNV-1a 64 | Prologue |
|---|---|---|---|---|---|
| `AUTOSAVE` | `0x101324a60` | `0x1013b7c60` | `0x800` | `0xb209434f5337f5ef` | **20** |
| `STATE` | `0x10131b408` | `0x1013add70` | `0xf0` | `0xa4a4d740ab17c24c` | **15** |
| `OPEN` | `0x10089a664` | `0x10093b6b0` | `0x50` | `0x9d59f90ca64b1e27` | **16** |
| `WRITE` | `0x10089a7c0` | `0x10093b810` | `0x40` | `0xd5ec23e093eaddf0` | **17** |
| `REQUEST` | `0x101310d04` | `0x1013a2d00` | `0x820` | `0x69ebd9ded781f99a` | **20** |
| écriture du fichier | `0x101323010` | `0x1013b5f20` | `0x480` | `0xe3ce708db6360254` | |
| sérialisation | `0x101312efc` | `0x1013a5100` | `0xb60` | `0x8688f328696b6ab7` | |
| son contenu | `0x101313970` | `0x1013a5c60` | `0x170` | `0x50cbfb096655a4c0` | |
| aiguillage | `0x101313b1c` | `0x1013a5dd0` | `0xc0` | `0xfa5bd4b6393bf6cf` | |
| flux compressé (9 fonctions) | `0x1008c0368` | `0x100962610` | `0x370` | `0x22e31d83a8232ddd` | |
| écriture à une position | `0x1008c72ec` | `0x100968ac0` | `0x90` | `0xdb343f43b3410212` | |
| `WriteFile` émulé, jusqu'à `fwrite` | `0x10026824c` | `0x1002b4df0` | `0x180` | `0x31b401d22cdbe18e` | |
| `MemoryOStream` (4 fonctions) | `0x10089bc10` | `0x10093cdc0` | `0xe0` | `0xc85cb059219a56c3` | |
| `Platform::OpenFile` et `CloseFile` | `0x1008c7018` | `0x100968830` | `0x130` | `0xe4a9abb1c760d0a3` | |
| `LOCATION` (u32, donnée) | `0x10e428610` | `0x10f246890` | | | |

**Prologue : une longueur par fonction, pas le 16 commun d'arm64.** Le saut x86_64 écrit 14 octets.
Avec 16, `AUTOSAVE`, `REQUEST` et `WRITE` seraient coupées au milieu d'une instruction, et `STATE` aussi
(début d'un `mov` relatif à rip), sans erreur signalée. Rien de relatif à rip dans les longueurs du tableau,
et aucun saut interne trouvé vers elles.

**Rien à changer** : arguments et retours des détours (ni pointeur de retour caché, ni argument sur la pile),
`STREAM_BUFFER` 8, `Z_TO_STREAM` `0x10`, `GAME_BUFFER` `0x10000`, `FILE_HANDLE` 8, `FILE_SIZE` `0x20`,
`HANDLE_FILE` `0x18`, disposition du `z_stream` (0x70 octets), niveau et découpage de zlib.

**Imports** : une seule case chacun, trouvée par nom exact par `hook_import`. Tous portent le même nom, sauf
`opendir` : **`_opendir$INODE64`** (talon `0x1019229e8`, case `0x101be8db0`). Avec `_opendir`, l'installation
échouerait. Côté Rust, il faut aussi `link_name = "opendir$INODE64"` en x86_64, car le jeu passe le `DIR` à
`_readdir$INODE64`.

**Reste à faire** : un essai en `verify` puis en `on`, sur Mac Intel et sous Rosetta. `verify` dira aussi si la
libz x86_64 donne la même sortie quel que soit le découpage de l'entrée, ce que la lecture ne prouve pas.
Attendu dans le journal : `background saves: verify, …`, puis `background saves: verify: EQUAL, …` à chaque
autosave.

**Détail arm64, sans effet en jeu** : la taille `0xb0` de `0x10089bc10` s'arrête au milieu du second `Write`.
Les quatre fonctions entières font `0x108`, FNV `0x1327adae4d212ff7`.

## PR 44 : contrôle facultatif dans libtbb

Aucune adresse à trouver. `libtbb.dylib` manque à l'archive des binaires : la course dans `internal_spawn`
et la barrière d'`internal_enqueue` reposent sur l'analyse de l'auteur. Avec la `libtbb.dylib` du jeu, relire :
- l'absence de barrière dans `internal_spawn` (arm64 `0x13c64`, lecture en `0x167e8` ; x86_64, réveil en
  `0x13980`) et sa présence dans `internal_enqueue` (arm64 `0x12e60` ; x86_64 `0xfb51`) ;
- le traitement des listes de tâches et le sens de la priorité 0 ;
- **les attentes imbriquées** : si un job en attend d'autres depuis un thread TBB quand tous les threads
  sont occupés, ceux passés par la file sont-ils pris ? Sinon, blocage possible. Repli : `job_queue=off`.

## PR 51 : course possible à la lecture, jamais observée

`put_back` (`proxy/src/trade_window.rs`) retire toutes les villes ajoutées à la liste de l'IA depuis la copie,
quel que soit le thread qui les a ajoutées. Si le thread de GameCore en ajoute une pendant une notation lancée
par l'interface, elle est perdue sur cette machine seulement : désynchro possible. Repli : `trade_window=off`.

**Le verrou du jeu** (« GC lock ») est une section critique récursive à `+0x460` du GameCoreController.
Adresses de l'exe, arm64 (x86_64) :
- prendre `0x10137d06c` (`0x101422700`), rendre `0x10137d650` (`0x101422d90`) ;
- depuis GameCore, par la vtable d'`EngineUtility` (pointeur en `0x1390228`, arm64) : `+0x40` prendre, `+0x38`
  rendre, `+0x48` essayer, `+0x30` « je le tiens », `+0x58` « worker occupé ».

| Point | État |
|---|---|
| Le worker de GameCore (`0x10137b5bc`, x86_64 `0x101420b00`) tient ce verrou en traitant les messages | prouvé |
| `GetPossibleDealItems` et la notation locale ne le prennent pas | prouvé pour les appels directs, virtuels non suivis |
| Il n'est pas déjà tenu à l'entrée (l'appel Lua protégé prend un autre verrou) | probable |
| Le tour des IA et la visibilité passent par ce worker | probable, chaîne non suivie de bout en bout |
| Réponse de l'IA exécutée aussitôt sur le même thread pendant une notation | non par appel direct ; probable qu'aucun chemin n'existe |

Ajouts à la liste (`0x3653e0`, arm64) : `0x4a5974` (notation), `0xb2f744` (rafraîchissement), `0x4a2920` et
`0xb310d0` (signaux). Un accord entre deux IA y mène aussi : `0x4cca64` → `0x427eec` → `0x428350` → `0x4a9dbc`
→ `0x4a5804` → `0x4a5974`. En x86_64, le verrou et le worker sont vérifiés, la liste des ajouts n'est pas refaite.

**Correction possible** : prendre ce verrou avant la copie et le rendre après `put_back`. Il est récursif, et
des fonctions de l'interface le prennent déjà (`0x797668`). À vérifier en jeu : l'attente de l'interface quand
le worker est occupé, et l'ordre avec le verrou de Lua (risque d'interblocage).

**Pour trancher en jeu** : noter dans `on_items`, `on_process` et `on_learn` le thread, `+0x30` et `+0x58`, et
comparer avant `put_back` la taille de la liste aux ajouts vus sur ce thread.

**Windows** : le même défaut d'origine y existe sans doute, et rien ne le corrige. `GetPossibleDealItems` est
en RVA `0x6d1af0` (1.0.12.58) et `0x6d1b30` (1.0.12.74).

## Essais sur Mac Intel et sous Rosetta

Aucune de ces PR n'a été lancée en x86_64. Lignes attendues dans `RolloverProxy.log` :

| PR | Quoi faire | Ligne attendue |
|---|---|---|
| 44 | lancer le jeu | `jobs: sent through libtbb's queue (1 import(s))` |
| 45 | charger une partie | `loaded game: resolution analyzers of … player(s) kept as saved` |
| 46 | lancer le jeu | `queue flush: queued messages kept out of chunked messages`, `sync hash cache: installed`, `sync notes: installed`, `sync repair: installed` |
| 47 | charger, puis recharger en partie | `load: … sleep(s) of 500 ms shortened to 20 ms`, `post-load: … (terrain done)` |
| 48 | lancer le jeu, arriver au menu | `logos : ouverture des deux vidéos de démarrage détournée (BinkOpen) …` |
| 50 | fin d'autoplay ou hotseat, piles de notifications | `piles de notifications vidées en entier` |
| 51 | lancer le jeu, puis ouvrir l'écran d'échange avec une IA en réseau | `trade window: installed (…)` |
