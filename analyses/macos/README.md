# Portage macOS

État au 2026-12-30 : les deux proxys sont portés, en arm64 et x86_64 (détail par module plus bas). L'essai
de faisabilité est passé sur les machines macOS de la CI, où SIP est désactivé. Ce qui reste à essayer en
jeu sur un Mac est dans [TESTS.md](TESTS.md).

## Ce que livre le jeu sous macOS

Relevé sur le dépôt Steam 26407122 (port Aspyr, version 1.0.12.54), par lecture des en-têtes
Mach-O, des tables de symboles et des chaînes.

| Fichier | Rôle |
|---|---|
| `MacOS/Civ6_Exe` | lanceur Aspyr (`com.aspyr.civ6.steam`), qui démarre le jeu |
| `MacOS/Civ6_Exe_Child` | le jeu |
| `MacOS/GameCore_XP2.dll`, `MacOS/GameCore_Base.dll` | GameCore : des bundles Mach-O, malgré l'extension |

Les quatre sont universels, x86_64 (macOS 10.14 au moins) et arm64 (macOS 11 au moins). Chaque
adresse de détour est donc à retrouver deux fois.

- **Signature.** Le lanceur et le jeu sont sous hardened runtime, avec trois droits :
  `allow-dyld-environment-variables`, `disable-library-validation` et `allow-jit`. Ils n'ont ni
  `disable-executable-page-protection` ni `allow-unsigned-executable-memory`. Les bundles GameCore
  sont signés sans hardened runtime.
- **Bibliothèques.** HavokScript, Localization et la base de données sont liés dans
  `Civ6_Exe_Child` : il n'y a plus de `HavokScript_FinalRelease.dll` dont détourner un import.
  L'exe exporte 443 symboles nommés (`hks_*`, `luaL_*`, `lua_*`, `Localization::*`, `Database::*`),
  ceux que GameCore lui demande. `luaL_loadbuffer` n'en fait pas partie. Le reste est sans symboles.
- **Chargement de GameCore.** L'exe importe `dlopen`, `dlsym` et `dlclose`, et contient les noms
  `GameCore_XP2.dll` et `DllCreateGameContext`. Le bundle n'a que deux exports,
  `DllCreateGameContext` et `DllDestroyGameContext`, contre 157 sous Windows. Ses 360 imports du
  jeu sont résolus dans l'exe au chargement (`dynamic_lookup`).
- **Dylibs livrées.** L'exe demande `@loader_path/libsteam_api.dylib`, `@rpath/libtbb.dylib`,
  `@rpath/libtbbmalloc.dylib`, `@executable_path/libBink2Mac*.dylib` et, en x86_64,
  `@rpath/libEOSSDK-Mac-Shipping.dylib`. Ses rpath sont `@executable_path` puis
  `@executable_path/../Frameworks`.
- **Binaires Windows du dépôt macOS.** Un vieux build (mai 2020), différent du jeu Windows
  actuel. Il est livré avec `GameCore_XP2_FinalRelease.map`, qui nomme toutes les fonctions de ce
  GameCore-là : une aide pour reconnaître les fonctions du GameCore macOS, qui n'a pas de symboles.

## Ce qui change par rapport à Windows

| Sous Windows | Sous macOS |
|---|---|
| `winmm.dll` posée à côté de l'exe | `DYLD_INSERT_LIBRARIES` dans les options de lancement Steam, que les droits du jeu autorisent ; ou une dylib posée devant `libtbb.dylib` si celle du jeu est dans `Frameworks` (à vérifier) |
| accroche de `LoadLibrary` dans la table d'imports | accroche de l'import `dlopen` de l'exe |
| 157 exports relayés | 2 exports relayés |
| accroche de l'import `luaL_loadbuffer` | fonction interne de l'exe, à retrouver par signature et à détourner |
| lecture XML retrouvée par signature | idem, signature à refaire par architecture |
| une trentaine de `Site` dans GameCore, adresses fixes | adresses à retrouver dans un binaire sans symboles, par architecture |
| `VirtualProtect` puis saut de 14 octets | `mach_vm_protect` avec `VM_PROT_COPY` puis écriture : passe en CI, **à confirmer SIP actif**, voir l'essai |

Le Lua et le XML de l'interface, les réglages et le salon multijoueur ne dépendent pas de la
plateforme.

## Essai de patch sous hardened runtime

Tout le portage des détours dépend d'une question : un processus signé comme le jeu peut-il
modifier son propre code ? [essai_patch](essai_patch) y répond sans le jeu ni Mac, sur les
machines macOS de GitHub Actions.

- [hote.c](essai_patch/hote.c) tient le rôle de `Civ6_Exe_Child` : une fonction dans son code, et
  un bundle chargé par `dlopen` puis `dlsym`.
- [gamecore.c](essai_patch/gamecore.c) tient le rôle de `GameCore_XP2.dll`.
- [injecte.c](essai_patch/injecte.c) est la dylib injectée par `DYLD_INSERT_LIBRARIES`. Elle essaie :
  - de la mémoire exécutable pour les trampolines (`MAP_JIT`, ou une page RW passée RX) ;
  - l'accroche de l'import `dlopen` de l'exe ;
  - le patch d'une fonction de l'exe, puis d'une fonction du bundle, par cinq méthodes
    (`mprotect`, `mach_vm_protect` avec `VM_PROT_COPY`, page RWX, copie posée par `mach_vm_remap`,
    la même depuis une page `MAP_JIT`).

  Chaque tentative tourne dans un processus fils : un refus qui tue le processus devient un verdict.
- [essai.sh](essai_patch/essai.sh) compile le tout pour une architecture, signe l'hôte de cinq
  façons et rassemble les verdicts en tableau.

| Variante de l'hôte | Signature | Ce qu'elle montre |
|---|---|---|
| `jeu` | hardened runtime + les trois droits du jeu | le cas à trancher |
| `nu` | sans hardened runtime | témoin : ce que permet le système sans restriction |
| `strict` | hardened runtime sans droit | l'injection doit être refusée : l'essai applique bien les règles |
| `sans_protection` | droits du jeu + `disable-executable-page-protection` | ce que ce droit ajouterait |
| `memoire_libre` | droits du jeu + `allow-unsigned-executable-memory` | idem |

Le workflow [macos-essai.yml](../../.github/workflows/macos-essai.yml) lance l'essai sur Apple
Silicon en arm64, sur Apple Silicon en x86_64 (Rosetta) et sur un Mac Intel. Il se déclenche à la
main ou quand l'essai change ; le tableau est dans le résumé de chaque job. Sur un Mac :

```bash
bash analyses/macos/essai_patch/essai.sh
```

Limite : l'hôte est signé ad hoc, le jeu par un certificat Developer ID. Les règles du hardened
runtime tiennent aux drapeaux et aux droits de la signature, les mêmes ici ; l'essai dans le vrai
jeu restera à faire sur un Mac.

Lecture des résultats de la variante `jeu` :

- **un patch du code passe** : `patch.rs` se porte tel quel, avec la méthode qui a passé ;
- **aucun ne passe, mais l'accroche de `dlopen` et `MAP_JIT` passent** : il reste les accroches par
  pointeurs (imports de l'exe et de GameCore, tables virtuelles). Les détours au milieu du code de
  GameCore demandent alors un autre moyen, par exemple charger une copie de GameCore déjà modifiée
  à la place de l'original, ce que l'accroche de `dlopen` permet ;
- **x86_64 sous Rosetta passe et arm64 non** : lancer le jeu en x86_64 sur Apple Silicon devient
  une solution de repli.

## Résultats en CI (2026-11-11)

Passage [43027744636](https://github.com/Goaterino/Civ6-BetterGameExperience/actions/runs/43027744636),
macOS 26.7.2 sur Apple Silicon (arm64 et x86_64 sous Rosetta) et macOS 15 sur Intel. Variante `jeu` :

| Essai | arm64 | x86_64 (Rosetta) | x86_64 (Intel) |
|---|---|---|---|
| injection par `DYLD_INSERT_LIBRARIES` | OK | OK | OK |
| mémoire exécutable, `MAP_JIT` et page RW passée RX | OK | OK | OK |
| accroche de l'import `dlopen`, appelée pour `GameCore_XP2.dll` | OK | OK | OK |
| exe : `mprotect` RW, ou RWX | refusé | refusé | refusé |
| exe : `mach_vm_protect` avec `VM_PROT_COPY` | OK | OK | OK |
| exe : copie posée par `mach_vm_remap` | OK | écrit, sans effet | OK |
| bundle : `mprotect` RW puis RX | OK | OK | OK |
| bundle : `mprotect` RWX | refusé | OK | OK |
| bundle : `mach_vm_protect` avec `VM_PROT_COPY` | OK | OK | OK |
| signature du processus après les patchs | valide | valide | valide |
| bout en bout, fonctions de l'exe et du bundle détournées | oui | oui | oui |

**Réserve : SIP est désactivé sur ces machines** (`csrutil status`). La variante `strict`, sans
aucun droit, y accepte l'injection, alors qu'un Mac ordinaire la refuse : le témoin montre que la
CI n'applique pas les règles de signature d'un Mac de joueur. Ces résultats disent que le
mécanisme est juste, pas que le hardened runtime le laisse passer. Les quatre autres variantes
donnent d'ailleurs les mêmes verdicts que `jeu`.

Ce qui tient quand même :

- **`mach_vm_protect` avec `VM_PROT_COPY` est la méthode à retenir**, la seule à passer partout,
  pour l'exe comme pour le bundle. `mprotect` seul est refusé sur le code de l'exe même sans
  hardened runtime (variante `nu`) : c'est la protection maximale du segment, pas la signature.
- **Sous Rosetta, la copie posée par `mach_vm_remap` est écrite mais le code exécuté ne change
  pas** : Rosetta exécute sa traduction de l'ancien code. Méthode à écarter.
- **L'exécutable n'est pas toujours l'image 0 de dyld.** En arm64 sous macOS 26, l'image 0 est la
  dylib insérée ; l'exe se reconnaît à son type `MH_EXECUTE`. Le chargeur devra faire de même.
- En arm64, le bundle refuse une page RWX : écrire en RW, puis repasser en RX.

Reste à lancer l'essai sur un Mac ordinaire, SIP actif (la commande ci-dessus, sans le jeu, avec
les outils en ligne de commande de Xcode). La variante `strict` doit alors refuser l'injection, et
la variante `jeu` tranche.

## Résultats sur un Mac ordinaire (2026-11-16)

MacBook Apple Silicon, macOS 26.6.2, **SIP actif**. Cette fois la variante `strict` refuse
l'injection (« different Team IDs ») : le système applique les règles de signature d'un Mac de
joueur, et la variante `jeu` tranche. Elle démarre avec les drapeaux `0x22011301` en arm64
(`VALID HARD KILL ENFORCEMENT RUNTIME`) et `0x22010301` sous Rosetta (sans `ENFORCEMENT`).

| Essai, variante `jeu` | arm64 | x86_64 (Rosetta) |
|---|---|---|
| injection par `DYLD_INSERT_LIBRARIES` | OK | OK |
| `MAP_JIT` | OK | OK |
| page RW passée RX | **processus tué** | OK |
| accroche de l'import `dlopen`, appelée pour `GameCore_XP2.dll` | OK | OK |
| exe : `mprotect` RW, ou RWX | refusé | refusé |
| exe : `mach_vm_protect` avec `VM_PROT_COPY` | **processus tué** | OK |
| exe : copie anonyme posée par `mach_vm_remap` | processus tué | écrit, sans effet |
| exe : **copie `MAP_JIT` posée par `mach_vm_remap`** | **OK** | écrit, sans effet |
| bundle : `mprotect` RW puis RX | processus tué | OK |
| bundle : `mach_vm_protect` avec `VM_PROT_COPY` | processus tué | OK |
| bundle : copie `MAP_JIT` posée par `mach_vm_remap` | **OK** | écrit, sans effet |
| signature du processus après les patchs | valide | valide |
| bout en bout, fonctions de l'exe et du bundle détournées | **oui** | **oui** |

Conclusions, qui remplacent celles tirées de la CI :

- **Le portage des détours est possible**, dans les deux architectures, signature du jeu intacte.
- **arm64 : seule la copie `MAP_JIT` posée par `mach_vm_remap` passe.** On copie la page de code
  dans une zone `MAP_JIT`, on y écrit le patch (`pthread_jit_write_protect_np`), puis on pose la
  copie à l'adresse de la page d'origine. Toute page de code rendue inscriptible autrement tue le
  processus, et une page RW passée RX aussi : les trampolines vont en `MAP_JIT`.
- **x86_64 sous Rosetta : `mach_vm_protect` avec `VM_PROT_COPY`** (la copie posée par
  `mach_vm_remap` y est écrite, mais Rosetta exécute toujours sa traduction de l'ancien code). Un Mac
  Intel reste à mesurer ; la CI y donnait `mach_vm_protect`.
- Le patch choisit donc sa méthode par architecture, et vérifie l'effet (relire l'octet ne suffit
  pas sous Rosetta).

## Inventaire des fonctionnalités (2026-12-17)

Passe faite sur Civ6 Aspyr 1.4.6 (build 376653.178), binaires fournis dans
`Civ6_mac_1.4.6_binaires.zip` (mêmes empreintes que le jeu installé ; GameCore identique à
`binaires/GameCore_XP2.dll`).

**Adresses existantes revérifiées.** Les tests macOS qui lisent le jeu installé (`sites_du_jeu`,
`fonction(s)_du_jeu_*`, `octets_du_jeu`…) ont été lancés sous Linux contre les binaires universels
du zip, posés dans un faux `HOME` à l'emplacement attendu (copie des crates où `mod macos` est aussi
compilé pour les tests, symboles propres à macOS remplacés par des bouchons). Ils passent tous :
84 dans le proxy de GameCore et 70 dans le chargeur. Une empreinte faussée à dessein les fait
échouer : ils lisent bien les binaires. Restent hors de ce banc les tests qui exécutent du code
(`trampoline_x86_execute`, `simulation`, `plantage_journalise`…), sans adresse du jeu. En plus,
les 172 empreintes `Fonction { adresse, taille, empreinte }` et les tables d'octets ont été relues
avec `outils/gcore.py`. Les signatures du chargeur (`luaL_loadbuffer`, `load_file`, `parse`,
`lua_pushlstring`) sont uniques dans les deux tranches de `Civ6_Exe_Child` ; la fin de
`lua_pushlstring` (17 occurrences) n'est lue qu'à `+0x1fe` de la fonction, la première. Les mentions « porté (arm64) » et « x86_64 : signatures à relever » de l'étape
3 et de l'étape 4 ci-dessus datent d'avant ces relevés : tout est porté dans les deux
architectures.

**Relecture des adresses x86_64 (2026-12-20).** Le commit f6339d8 a montré un trou dans ces
tests : `ports_mac.rs` appelait en x86_64 le test du centre-ville à son adresse arm64 (`0xa8c674`,
milieu d'une autre fonction en x86_64 : SIGBUS sous Rosetta). Les tests lisent les sites patchés,
pas les fonctions que le Rust appelle lui-même par adresse. Relecture de tous les fichiers macOS
(`proxy/src/*_mac.rs`, `startup_proxy/src/macos*.rs`), outils jetables en Python sur les deux
tranches des binaires universels :
- **Adresses** : 614 adresses distinctes hors tests (les deux architectures), chacune classée
  dans chaque tranche (début de fonction selon `LC_FUNCTION_STARTS`, milieu de fonction, section de
  données). Chaque constante d'une table ou d'une branche x86_64 qui désigne une fonction est un
  début de fonction x86_64 ; les autres sont des sites (milieux de fonction voulus), des talons
  (`__stubs`) ou des données. Aucune valeur arm64 ne passe plus en x86_64 : toutes les valeurs
  communes aux deux architectures passent par `cfg!`/`#[cfg]` ou une table par architecture.
- **Mêmes fonctions** : pour chaque paire (arm64, x86_64), le nombre d'appels directs (`bl`/`b`,
  `call`/`jmp rel32`) est le même, à l'inlining près (`PlayerManager` 1 018/1 018, joueur
  1 349/1 346, forces de combat 244/192/179 des deux côtés…). Seules exceptions, des fonctions
  vérifiées par empreinte et relevées à part : l'anneau et l'ajout d'écouteur de
  `partie_chargee_mac.rs` (11/5 et 10/4 : nœud de 0x38 contre 0x50 octets) et le réglage de session
  de `macos_debit.rs` (3/1).
- **Données** : les globales x86_64 (partie `0x13dc0b0`, paramètres `0x13dc0b8`, configuration
  `0x13dc0a8`, moteur `0x13dc0c0`, configurations des joueurs `0x13dc0d8`, segments du congrès…)
  sont dans la même section que leur pendant arm64, avec un nombre de références comparable
  (`adrp`+`add`/`ldr` contre `rip+disp`) : 1 916/2 052, 569/606, 127/130, 365/430, 180/186 ; les
  segments du congrès (15/26 et 15/23) sont en plus vérifiés par les tests du module. Les cinq
  globales de la partie gardent les mêmes écarts entre elles dans les deux tranches.
- **Décalages partagés** : 266 constantes entières communes aux deux architectures (champs, tailles, limites), cherchées
  (encodage `disp8`/`disp32` en x86_64, immédiat `ldr`/`str`/`add`/`ldp` en arm64) dans les fonctions
  que cite chaque module. Restaient sans trace x86_64 les champs du publieur d'événements de
  `depart_mac.rs` (réimplémenté en Rust) : relus dans `0x101286e00` x86_64 (garde `+0x48c0`, jeu
  `+4`, file `+0x20 + jeu × 0x90`, bascule `+0x30`, max `+0x34`, décalage lu `+0x3c`, observateur
  `+0x40`, enregistrement `+8`/`+0x10`, foncteur `vtable+0x20`/`+0x30`, données `+0x50`, types
  `+0xb0 + jeu × 0x4800`, 0x30 par type, distribution `+0x20`) : tous identiques. Les voix d'une
  résolution (`+0x104`, congrès) sont lues par le dépouillement x86_64 (`0xc441b0`). Le drapeau de
  l'attente de `rendements_mac.rs`, qui diffère (`0x2234` / `0x2e74`), est bien celui de chaque
  tranche (`0x6f21ec` / `0x6fc870`).

Aucune autre erreur trouvée. Pour que celle de f6339d8 ne repasse plus, `proxy/src/cibles_mac.rs`
(tests seulement, commun aux deux crates) vérifie dans le jeu installé, quelle que soit
l'architecture des tests, chaque paire (arm64, x86_64) de fonctions appelées par adresse : deux
débuts de fonction, au même nombre d'appelants à 10 % près (au moins 3). Chaque module qui appelle
le jeu par adresse a son test `cibles_des_appels_directs` (74 paires, 22 modules) ; ceux qui
choisissent l'adresse par `cfg!` vérifient aussi que la valeur retenue est celle de l'architecture
en cours. Essayé contre les binaires du zip : l'adresse fautive de f6339d8 est refusée (pas un début
de fonction x86_64), une paire croisée aussi (force de mêlée contre force à distance : 244 contre
192 appelants).

Reste douteux : `A_ID` (`+0x60` de l'archive, `diag_settle_mac.rs`) n'a pas de trace x86_64 dans
les fonctions relevées, mais ne sert qu'au journal du diagnostic ; les petits décalages (< 0x80)
trouvés en `disp8` peuvent l'être par hasard, la recherche ne prouve que les grands. Ce que le
Rust ne fait qu'en jouant (relais, registres d'argument des relais x86_64) reste à vérifier en
partie complète sous Rosetta.

**Fonctionnalités Windows et leur pendant macOS.** « Binaire » : où est le détour sous Windows (GC :
GameCore, exe : l'exe du jeu).

| Windows | Binaire | POL | macOS | Suite |
|---|---|---|---|---|
| les 15 correctifs POL de GameCore (citoyens… départ simultané) | GC | oui | portés, arm64 et x86_64 | — |
| `priorites` (merveilles et personnages disputés au passage de tour, victoire culturelle, option de partie décochée par défaut) | GC | oui | **porté le 2026-12-27** (priorites_mac.rs ; règles communes priorites_regle.rs ; [priorites_tour/macos.md](../priorites_tour/macos.md)), victoire culturelle **le 2026-12-29** (priorites_culture.rs ; [culturelle_macos.md](../priorites_tour/culturelle_macos.md)) | essai en partie, puis partie mixte Windows et Mac |
| `duree_guerre` (durée minimale d'une guerre, option de partie, valeur du jeu par défaut) | GC | oui | **porté le 2026-12-29** (duree_guerre_mac.rs ; règles communes duree_guerre_regle.rs ; [duree_guerre](../duree_guerre/README.md)) | essai en partie, puis partie mixte Windows et Mac |
| `conversions` | GC | oui | **porté le 2026-12-17** (conversions_mac.rs) | essai en partie |
| `ui` (boutons d'attaque, congrès, MPH, BSM, correctifs en texte seul) | Lua/XML | non | portés (macos_ui, macos_congres, macos_mph, macos_bsm) | — |
| Épingles de carte (`ui_epingles`, `ui_epingles_touches`) | Lua | non | mêmes blocs que sous Windows, via `macos_ui` et l'onglet commun | vérifier Maj+A/D/S, le double clic et le clavier en partie |
| `mods_ui` (reprises des mods du Workshop) | Lua/XML | non | portés (macos_mods) | — |
| `avancement`, `debordement`, badge des quartiers | GC | non | portés (avancement_mac.rs) | — |
| salon, options, rapport, logos, version au menu | exe | — | portés (macos_salon, macos_options, macos_rapport, macos_logos) | — |
| options de partie (`option_partie.lua` : « No First/Last moves », « Fair Wonders & Great People », « Minimum War Duration », fuite des critères de SetupParameters), presets de MPH (`equipes_presets`) | Lua | non | **portés le 2026-12-20** (macos_salon `option_lua`, macos_presets ; textes communs presets_texte.rs) | essai en partie : hôte Mac avec un preset d'équipe |
| `absent_turn`, `rejoin`, `reload_all`, `snapshots`, `debit_steam` | exe | — | portés (macos_absent, macos_reload, macos_debit) | — |
| `tours` (`tours_production`) | GC | non | **porté le 2026-12-17** (tours_mac.rs) | essai en partie |
| `rendements_empire` (`ui_rendements`) | GC, Lua | non | **porté le 2026-12-17** (rendements_empire_mac.rs, `ui_rendements.lua` par macos_ui) | essai en partie |
| `coalesce` (instantanés de l'interface regroupés) | GC | non | **porté le 2026-12-17** (coalesce_mac.rs ; l'instantané diplomatique, mis en ligne dans deux gestionnaires, y est refait en demandes) | essai en partie |
| `carte` (`ui_carte_entiere`) | exe | non | **porté le 2026-12-17** (macos_carte.rs) | essai en partie |
| `wmd` (frappe accélérée) | GC, exe | non | **porté le 2026-12-17** (wmd_mac.rs, posé depuis le proxy de GameCore, l'exe compris) | essai en partie ; disposition des membres d'une visualisation supposée celle de Windows |
| `messages` (bornes du désérialiseur, gel du 2026-11-09) | exe | non | **porté le 2026-12-17** (macos_messages.rs) | essai en partie (`garde_messages=test`) |
| `flush` (file entrante après un chargement) | exe | non | **porté le 2026-12-17** (macos_flush.rs) | essai en partie |
| `reparation_synchro` (hôte : delta complet pour une archive qui ne converge pas) | exe | non | **porté le 2026-12-17** (macos_reparation_synchro.rs ; règles communes reparation_synchro_regle.rs) : pas de détour à lui, il passe par ceux de macos_sync_notes.rs (entrée du gestionnaire, ajout par delta) ; ensemble des variables modifiées de l'archive en `+0x38` (`std::set` de libc++, taille en `+0x48`) | essai en partie ; pas de banc de synchro (`banc_synchro`, diagnostic Windows) |
| `relecture` (client : relecture fidèle d'une variable en service) | GC | non | **porté le 2026-12-17** (relecture_mac.rs) : les trois lectures (opérations d'unité `0xbd4520` / `0xbe96a0`, boosts `0x595ec` / `0x5d9b0`, analyseurs de résolutions `0x40bb64` / `0x403760`) trouvées par le nom de leur variable puis sa table ; la remise à zéro d'un analyseur (`0x3ea5f8` / `0x3df4c7`) sautée par un relais pendant la relecture d'un vecteur en service | essai en partie (journal `re-read: …`) ; `relecture_fidele=off` pour couper |
| `relecture`, la carte et les joueurs (même réglage) | GC | non | **porté le 2026-12-30** (relecture_carte_mac.rs ; règles communes relecture_carte_regle.rs) : les cases (`Map.m_aPlots`, lecture `0x82c43c` / `0x808070`) gardent leur fiche, leur masque et perdent les propriétés que l'hôte n'a pas ; les couches d'unités (`Map.m_kUnits`, `0x836908` / `0x812e80`) reprennent l'ordre de l'hôte ; les moments historiques (`0x604008` / `0x602420`) donnent leur différence de score d'ère ; les cases découvertes (`0x43e38` / `0x47910`) nomment fleuves et lieux sans tirage, et l'IA des villes oublie celles qui ne le sont plus (`0x339f48` / `0x325690`) ; un joueur qui revit par un delta (`0x9d12b8` / `0x9c8580`) est ranimé par le jeu. Six détours, vérifiés et posés à part des trois lectures ci-dessus | jamais essayé en partie (journal `re-read: map plots…`, `… map units…`, `… historic moments…`, `… revealed plots…`, `… alive again…`) |
| `relecture`, l'IA (même réglage) | GC | non | **porté le 2026-12-30** (relecture_ia_mac.rs ; règles communes relecture_ia_regle.rs) : les régions de colonisation (lecture `0x71fe48` / `0x72b120`) gardent leur fonction de note ; le planificateur des villes (`0x722ac0` / `0x72dfd0`) et le gestionnaire de victoire (`0x7256ec` / `0x730f20`) gardent leurs tables, ou reçoivent de nouveau les listes activées de leur IA, et une victoire mise en route ou arrêtée par la lecture l'est par le jeu, avec ses préférences ; l'arbre des technologies (`0xabd940` / `0xac5080`) garde les unités et bâtiments que chaque technologie débloque ; les équipes d'une opération (`0x8802c4` / `0x85fb50`) sont liées à leurs définitions au lieu d'être refaites ; la fiche de conversion de l'IA religieuse (tâche `0xaa4160` / `0xaa9b80`) n'a plus d'octet non initialisé, comme sur un PC corrigé. Sept détours et une instruction, vérifiés et posés à part des trois lectures ci-dessus, après `conversions` | jamais essayé en partie (journal `re-read: … settle region(s)…`, `… city planner…`, `… victory manager…`, `… research tree…`, `… operation teams kept…`) |
| `relecture_sur_place` (client : ne relire que les variables qui diffèrent, données de création) | exe | non | **porté le 2026-12-30** (macos_relecture_sur_place.rs ; règles communes relecture_sur_place_regle.rs) : l'appel du gestionnaire de l'instantané du client à la relecture d'une archive (`0x100bd92d8` / `0x100c85278`) redirigé ; les DeltaDesyncCallbacks sont des pointeurs de méthode de l'ABI Itanium | jamais joué sur un Mac ; journal `in-place re-read: …` |
| `loyaute` (loyauté des villes dans le contrôle de synchro) | exe, GC (lecture) | non | **porté le 2026-12-30** (macos_loyaute.rs ; règles communes loyaute_regle.rs) : les trois appels à la construction du contrôle du client (`0x100bd7488` / `0x100c82eb0`) redirigés ; chez l'hôte, appelé par le détour de macos_sync_notes.rs ; mêmes clés, mêmes octets et mêmes hachages que sous Windows. Posé par `creation_sur_place`, qui l'appelle depuis son détour de l'instantané | partie d'un Mac avec un PC, dans les deux rôles ; journal `loyalty check: …` |
| `creation_sur_place` (client : objets d'un seul côté créés ou retirés sur place) | exe, GC (appels, rien d'écrit) | non | **porté le 2026-12-30** (macos_creation_sur_place.rs, macos_creation_sur_place_pieces.rs ; suivi, créations et retraits communs avec Windows) : case du gestionnaire de l'instantané `0x101b11d00` / `0x101c4caf0`, relais à sa décision `0x100bda98c` / `0x100c86f3a` ; 67 fonctions de GameCore vérifiées par empreinte au premier usage ; tous les types de Windows | partie d'un Mac avec un PC ; journal `in-place creation: …` |
| `synchro_commune` (niveau de synchro annoncé au salon, `BGD_SYNCHRO`) | exe, Lua | — | **porté le 2026-12-30** : même fichier que sous Windows, natives rendues à `salon.lua` et `partie.lua` par macos_salon.rs | journal `sync level: …` |
| `sync_notes` (notes de l'hôte au contrôle de synchro) | exe | non | **porté le 2026-12-17** (macos_sync_notes.rs ; texte commun sync_notes_texte.rs ; `Civ6Proxy_SyncNotes` les rend) | essai en partie ; `sync_notes=debug` journalise le volume |
| `resynchro_volume` (hôte : trop de réparations, rechargement de tous) | exe | non | **porté le 2026-12-17** (macos_resynchro_volume.rs ; règles communes resynchro_volume_regle.rs ; volume mesuré par les notes de synchro, rechargement par macos_reload.rs ; `Civ6Proxy_ResyncVolume`) | essai en partie |
| `baisse_bits` (hôte : bits des correctifs POL baissés pour un nouveau venu, rechargement de tous) | exe, Lua | non | **porté le 2026-12-30** (macos_baisse_bits.rs ; règles communes baisse_bits_regle.rs) : aucune adresse à lui, fin d'un contrôle par macos_sync_notes.rs (notes coupées ou non), rechargement par macos_reload.rs. Un Mac Intel n'annonce de bits qu'avec `macos_essai=on` : hôte sans ce réglage, il n'a rien à baisser | essai en partie : TESTS.md, section 4 bis |
| `cache_synchro` (hôte : hachages d'archives gardés pendant la barrière) | exe | non | **porté le 2026-12-17** (macos_cache_synchro.rs ; règles communes cache_synchro_regle.rs ; appel du hachage `0x100bdbd84` / `0x100c885ee`, table du gestionnaire `0x101b11cd8` / `0x101c4cac8`) | essai en partie ; `cache_synchro=verify` pour comparer en partie |
| `synchro_compacte` (contrôle de synchro compact, réparations compressées) | exe | non | **porté le 2026-12-30** (macos_synchro_compacte.rs ; règles et échanges communs synchro_compacte_regle.rs, synchro_compacte_echange.rs) : tables virtuelles des deux messages (`0x101b14d60`, `0x101b14de0` / `0x101c4fab0`, `0x101c4fb30`), gestionnaire de l'hôte par macos_sync_notes.rs, veille des 10 s à la mise à jour de la session | essai en partie, avec un PC puis entre deux Mac : TESTS.md, section 8 |
| `index_synchro` (index clé → nœud pour les tables du contrôle de synchro) | exe | non | **porté le 2026-12-30** (macos_index_synchro.rs ; règles communes index_synchro_regle.rs). Même seau que sous Windows (32 bits bas de la clé), donc même chaîne unique. Quatre parcours remplacés sur place : recherche-insertion `0x100bdb654` / `0x100c87da9`, insertion `0x100bde64c` / `0x100cdf6ba` (la lecture d'un contrôle reçu passe par elle), hôte `0x100bdbd40` / `0x100c883f0` et `0x100bdc76c` / `0x100c88f38`. Le décalage de la file, qui recopie les tables, a sa portée | essai en partie : une ligne `sync table index: …` par contrôle ; `index_synchro=verify` pour comparer ; jamais lancé sur un Mac |
| `controles_perimes` (hôte : contrôles restés en file d'une partie quittée) | exe | non | **porté le 2026-12-30** (macos_controles_perimes.rs ; règles communes controles_perimes_regle.rs). Départ `0x1013f39f0` / `0x1014a3210` détourné ; le tri se fait en tête du détour de macos_sync_notes.rs, posé même avec `sync_notes=off` et `reparation_synchro=off` | essai en partie : quitter une partie hébergée avec un contrôle en file, en héberger une autre ; jamais lancé sur un Mac |
| `executions` (compteur pour `cache_synchro`) | GC | non | **porté le 2026-12-17** (executions_mac.rs ; réception `0x848528` / `0x826930`, ses deux appelants comme sous Windows) | sans lui le cache ne sert pas (journal `executions : …` du proxy) |
| `relink` (paires relayées par l'hôte) | exe | non | **porté le 2026-12-20** (macos_relink.rs ; règles communes relink_regle.rs, partagées avec relink.rs). Re-lien au départ de tour simultané et liaison perdue gardée par l'hôte, comme sous Windows ; natives `Civ6Proxy_MacRelayedPairs`… rendues à `partie.lua` par une cale. Relevé ci-dessous (« relink ») | essai à trois machines ou plus : TESTS.md, section 7 ; jamais joué |
| pings à « 0 ms » (`resend_pings`) | exe | non | **porté le 2026-12-17** (macos_pings.rs) | essai en partie |
| `pings` (signaux d'équipe) | Lua | non | **porté le 2026-12-17** (macos_signaux.rs ; texte commun proxy/src/pings_texte.rs) | sans mod de médias : glyphes de police et WAV du proxy joués par `NSSound` (`BGD_PingsSansMedias`), fond de la roue et ondes sans image ; fil du son à vérifier (`pings : son joué …`) |
| `medias` (mod `BGEPings`) | — | non | absent | textures DDS et banque Wwise de Windows ; l'hôte n'ajoute pas le mod à une partie où joue un Mac |
| `liste_parties` (un seul affichage par image dans la liste des parties en ligne) | Lua | non | **porté le 2026-12-28** (macos_lua.rs, même bloc liste_parties.lua) | mesure en jeu |
| `remap`, `remap_leger` (remap de MPH) | Lua, exe | non | **portés le 2026-12-17** (macos_remap.rs ; texte commun remap_texte.rs) | armement jeté par son âge seul (pas de compteur de chargements sous macOS) ; essai en partie |
| `event_limit` (Mac only: animations that hold a turn for long are sped up) | exe | no | off by default (macos_event_speed.rs) | arm64 only |
| `background_saves` (Mac only: the autosave written by a thread of its own) | exe | no | off by default (macos_background_saves.rs), arm64 and x86_64 | x86_64 never run: try `verify`, then `on`, on an Intel Mac and under Rosetta |
| `maths_communes` | exe (ucrtbase) | non | sans objet | le Mac a sa bibliothèque mathématique |
| `rendements`, `improvements`, `delaunay` | GC | non | **portés le 2026-12-17** (rendements_mac.rs, improvements_mac.rs, delaunay_mac.rs) | discrets par défaut ; `rendements=verify`, `ameliorations=verify`, `delaunay_rapide=verifier` en partie. Le Delaunay du Mac n'a pas le goulet de Windows (matrice d'adjacence) : seules ses allocations sont reprises, gain non mesuré |
| `journal_chokepoints` | GC | non | absent | diagnostic seulement |
| `vsync`, `pool`, `assets`, `bdd`, `config_gardee`, `localisation`, `ramasse_miettes`, `zones` | exe | non | absents | performance du chargement de l'exe DX11/DX12, propre à Windows |
| `fin_chargement`, and the 500 ms sleep of the loading screen (Mac only) | exe | no | ported on 2026-12-28 (macos_chargement.rs; common rules in fin_chargement_regle.rs) | time of a load with and without; load during a match |
| `rivieres` (rivières absentes de la vue 3D) | exe | non | **porté le 2026-12-28** (macos_rivieres.rs ; saut du test d'eau `0x1006e0990` / `0x100764d0b`, empreinte de la fonction vérifiée) ; tracé vérifié hors du jeu, voir [rivieres_invisibles](../rivieres_invisibles/README.md) | essai sur un Mac : jamais posé, rendu pas vu |
| `relais`, `wine`, `win`, `pe`, `maj`, `http`, `chargeur` | exe | — | sans objet | plomberie Windows ; le lanceur macOS fait la mise à jour |

### relink : relevé (2026-12-20)

Fait sur `Civ6_Exe_Child` (Aspyr 1.4.6), les deux tranches lues séparément (aucune adresse d'une
tranche reprise dans l'autre : le test `deux_tranches_distinctes` le vérifie). Point de départ :
les noms RTTI des messages (`20NetIntroductionSteam`, `8NetRelay`, `16NetPeerInfoSteam`,
`11NetRegister`, `14NetAppRegister`, `20NetSnapshotProcessed`) et des sessions
(`16FNetSessionSteam`, `11FNetSession`), puis leurs vtables (typeinfo en - 8) et les traitements
(+ 0x28), lus à côté des décompilations Windows de `CreateNetPlayer`, du traitement de
l'introduction et des tables de relais.

| | arm64 | x86_64 | preuve |
|---|---|---|---|
| vtables Introduction / Relay / PeerInfo | `0x101b15820` / `0x101b151e0` / `0x101b157e0` | `0x101c50570` / `0x101c4ff30` / `0x101c50530` | typeinfo ; vtable de `NetRelay` écrite par le gestionnaire de `NetPeerFailure` (`0x100c246fc` / `0x100cd6bcc`) |
| traitements | `0x100c2e9d4`, `0x100c24c28`, `0x100c2e660` | `0x100ce2b00`, `0x100cd7110`, `0x100ce2780` | case + 0x28 |
| vtables Register / AppRegister / SnapshotProcessed | `0x101b14c20` / `0x101b14c60` / `0x101b14d20` | `0x101c4f970` / `0x101c4f9b0` / `0x101c4fa70` | typeinfo |
| gestionnaire réseau (pointeur global) | `0x10d40b4e0` | `0x10e2296a0` | `adrp/add/ldr` en `0x100c2ea28`, `lea rax,[rip+d] ; add rdi,[rax]` en `0x100ce2b50`, puis + 0x88 vers la recherche de connexion |
| session `FNetSessionSteam` / `FNetSession` | `0x101b13c20` / `0x101b13190` | `0x101c4e910` / `0x101c4de18` | mêmes fonctions dans les deux : envoi routé + 0xa8, `disconnect` + 0xf8, relais vers `ConnectionClosed` + 0x110, file/joueurs/relais + 0x270/+ 0x278/+ 0x290 (`ldr x0,[x0,#0x48/0x40/0x60]`), « on part » + 0x2c0 (`+ 0x81`) |
| `ConnectionClosed` | `0x100c0b8b4` (0xd38) | `0x100cbacb0` (0xf70) | relais + 0x110 `mov w2,#1 ; b` / `mov edx,1 ; jmp` ; prologue recopié 16 / 20 octets |
| `disconnect` | `0x100c0a9b8` | `0x100cb9c00` | joueur relayé : saut par + 0x110 ; sinon transport + 0x28, fermeture vtable + 0x18 (connexion 64 bits) |
| tête / retrait de file | `0x100c1f4c4` / `0x100c1f4e0` | `0x100cd1170` / `0x100cd1190` | appelés par le traitement de l'introduction après la session + 0x270 |
| connexion d'un identifiant, steamID | `0x100bf051c`, `0x100befeb4` | `0x100c9ce70`, `0x100c9c710` | idem (`std::map` de libc++ en + 0x88) |
| joueur réseau d'un identifiant | `0x100c00444` | `0x100caeaa0` | appelé par `disconnect` et l'envoi routé ; table des joueurs en + 0x18 du gestionnaire |
| insertion connexion → joueur | `0x100c01524` | `0x100ce11d0` | `CreateNetPlayer` (`0x100bffd30` / `0x100cae280`) : `add x0,x19,#0x40` / `lea rsi,[r12+0x40]`, puis joueur au nœud + 8 ; retour indirect (x8 / rdi) |
| ajout d'un partenaire relayé | `0x100c01c2c` | `0x100cafe00` | appelé deux fois (a, b puis b, a) par l'ajout de paire `0x100c01b6c` / `0x100cafd60` du traitement de `NetRelay` ; ne fait rien si la paire y est |
| constructeur de message, réserve, `operator delete` | `0x100bfc9cc`, `0x100cccc8c`, `0x1017edfb0` | `0x100caae60`, `0x100d927d0`, `0x101922460` | gestionnaire de `NetPeerFailure`, retrait inliné de la table connexion → joueur au départ d'un joueur (`0x100c005b0` / `0x100caec0a`), vidage de la table des relais (`0x100c01a9c` / `0x100cafc70`) |

Champs, les mêmes dans les deux tranches : message connexion + 0x10 (**64 bits**), expéditeur
d'origine + 0x28, joueur + 0x3c, steamID + 0x40 (`NetRelay` : existant + 0x40), `NetRelay` de type
0x4b5 et 0x48 octets ; joueur réseau connexion + 0x10 (64 bits), identifiant + 0x18 ; connexion en
attente joueur + 0x40, « vers l'hôte » + 0x50, état + 0x54 (abandon 10, échec 0xb, comme sous
Windows), steamID + 0x6c ; gestionnaire des joueurs hôte + 4, nous + 8, table connexion → joueur
+ 0x40 (seau : 32 bits bas de la clé modulo le nombre ; réserve + 0x64, compte + 0x54, nœud de 0x18).

Différences avec Windows qui comptent : les entrées de session sont décalées de 8 (deux
destructeurs), sauf l'envoi routé qui reste en + 0xa8 (Windows a une surcharge de moins avant lui) ;
les retraits des tables sont inlinés (refaits dans le module, comme le jeu les fait : nœud rendu à
la réserve de la table, vecteur d'un nœud de relais rendu par `operator delete`, compte baissé) ;
l'insertion d'un partenaire relayé est une fonction à part entière (Windows : insertion puis ajout au
vecteur). Pas de session EOS sous macOS : seuls `FNetSessionSteam` et sa base portent `disconnect`.

Incertain, à voir en jeu : les fonctions internes appelées directement (conventions d'appel lues
sur leurs appelants, pas sur une déclaration), et le chemin par lequel le transport du Mac
atteint `ConnectionClosed` (le détour en ligne le couvre, quel que soit l'appelant).

## Plan

1. ~~Refaire l'essai sur un Mac dont SIP est actif~~ : fait, voir plus haut.
2. ~~Chargeur~~ : **fait** (2026-11-16). `libBGE_Chargeur.dylib` ([startup_proxy/src/macos.rs](../../startup_proxy/src/macos.rs))
   accroche l'import `dlopen` de l'exe et ouvre `BGD_GameCore_XP2.dylib` ([proxy/src/macos.rs](../../proxy/src/macos.rs))
   à la place de `GameCore_XP2.dll` ; le proxy charge l'original et relaie ses deux exports par un saut
   (fonctions nues : registres et pile intacts). Repli sur l'original si le proxy manque ou échoue.
   Lecture Mach-O commune dans [proxy/src/macho.rs](../../proxy/src/macho.rs), journal dans
   `~/Library/Application Support/BetterGameExperience/RolloverProxy.log`. Sous Windows, chaque crate
   garde sa racine dans `lib_windows.rs`, inchangée. Construction : `bash macos_dylibs.sh`
   (universelles, signées ad hoc). Vérifié dans le vrai jeu (arm64, Civ6 Aspyr 1.4.6, partie
   Gathering Storm lancée) : chargeur injecté, proxy chargé à la place de GameCore, partie jouable.
   Aucun correctif encore : les étapes 3 et 4 posent les détours, avec la méthode de patch par
   architecture mesurée plus haut.
3. Interface : retrouver `luaL_loadbuffer` et la lecture XML dans l'exe macOS. Tous les correctifs
   Lua, l'onglet d'options et le salon suivent.
   **Accroches posées et vérifiées dans le jeu (arm64, 2026-11-16)** :
   - **`luaL_loadbuffer`** ([startup_proxy/src/macos_lua.rs](../../startup_proxy/src/macos_lua.rs)) :
     HavokScript est lié dans l'exe. Retrouvée depuis la chaîne `=(load)` (`luaB_load`), qui appelle
     `hks_load(L, réglages, lecteur, données, nom)` ; parmi ses cinq appelants, `hksL_loadbuffer(L,
     réglages, buff, taille, nom)` (lecteur `getS`), dont l'enveloppe à quatre arguments, appelée par
     le seul chargeur de scripts du moteur (`LuaSystem`), est `luaL_loadbuffer`. arm64 0x100985898,
     x86_64 0x100a1ed80, trouvées par signature. Le début est remplacé par un saut, l'accroche appelle
     `hksL_loadbuffer` elle-même. Dans le jeu : les 225 scripts de l'interface y passent
     (`C:\Emu\AppAssets\Base\Assets\UI\Options.lua` : le portage d'Aspyr émule les chemins Windows).
   - **Lecture XML** ([startup_proxy/src/macos_xml.rs](../../startup_proxy/src/macos_xml.rs)) : pas de
     `fopen` (le jeu ouvre par descripteur, puis `fdopen`). Retrouvée par une pile d'appels prise à
     l'ouverture d'`Options.xml` (accroches de diagnostic sur `read`, `mmap`, `fdopen`, variable
     `BGE_DIAG_FICHIERS`) : `load_file(doc, chemin wchar_t, options)` en 0x1005c57b8 lit le fichier dans
     le tampon du document (`doc + 8`) puis appelle `parse(doc, texte, options)` en 0x1005c5920. Les
     deux sont accrochées par trampoline (prologue de quatre instructions de pile) ; le texte est
     remplacé dans le tampon du document par `Platform::MemoryBuffer::GrowToFit`, exportée. Vérifié :
     `Options.xml` remplacé, analysé, écran d'options intact. x86_64 : signatures à relever.
   - L'exe garde les noms de ses exports (`Platform::OpenFile`, `MemoryBuffer::GrowToFit`…) :
     `objdump` les affiche dans le code désassemblé, une aide pour l'étape 4.
   - **Onglet BetterGameExperience** ([startup_proxy/src/macos_options.rs](../../startup_proxy/src/macos_options.rs)) :
     les textes d'`Options.xml` et d'`Options.lua` sont communs avec Windows
     ([options_texte.rs](../../startup_proxy/src/options_texte.rs)). Les fonctions natives du bloc
     Lua (lire, écrire, réinitialiser `rollover_proxy.cfg`, à côté du journal) sont publiées dans la
     table globale juste avant la compilation d'`Options.lua`, par les exports
     `hks_pushnamedcclosure` et `hks_obj_rawset` (table globale en `L + 0x70`) et `lua_pushlstring`,
     non exportée, trouvée par signature (0x10090f828). Une courte cale Lua leur donne les noms du
     bloc Windows. Vérifié dans le jeu (arm64, 2026-11-17) : onglet affiché, limiteur d'images
     ajouté, `Options.lua` compilé. x86_64 : signature de `lua_pushlstring` à relever.
   - **Salon** ([startup_proxy/src/macos_salon.rs](../../startup_proxy/src/macos_salon.rs)) : les
     blocs de Windows (`salon.lua`, `partie.lua`, `chargement.lua`, le BGE Check dans
     `StagingRoom.xml`), communs ([salon_texte.rs](../../startup_proxy/src/salon_texte.rs)), avec des
     natives à une seule chaîne et une cale Lua. Le Mac annonce la même version que le PC depuis
     le 2026-12-10 (`macos_pol`, on par défaut) ; avec `macos_pol=off`, il annonce
     `<version>-macos-partiel` : seul (ou entre Mac), verdict 1 et correctifs portés actifs ; avec
     un PC, versions différentes, POL coupé pour tous. Vérifié dans le jeu
     (2026-11-17, partie multijoueur seul, salon de MPH) : annonce, verdict 1, POL actifs, relais
     du verdict ajouté à `InGame.lua`. Le test a révélé une boucle du salon commune aux deux
     systèmes : sans médias des signaux, `BGD_MEDIAS` vide relu `nil` relançait la publication à
     chaque `PlayerInfoChanged` (corrigé dans `salon.lua`).
   - Reste : les blocs Lua des correctifs d'interface.
4. Correctifs de GameCore : reporter les `Site` par architecture, les correctifs POL d'abord
   (ils conditionnent le multijoueur entre Mac et Windows). Le GameCore macOS n'a plus ses noms de
   fonctions mais garde ses chaînes de journal et ses noms RTTI (`N8GameCore8Messages15DiplomacyActionE`…) :
   les vtables en découlent, et les fonctions se retrouvent par comparaison avec l'analyse Windows.
   Les sites sont des adresses fixes vérifiées octet par octet au chargement, comme sous Windows.
   - **Fin de tour** ([proxy/src/fin_tour_mac.rs](../../proxy/src/fin_tour_mac.rs)) : porté (arm64),
     posé dans le jeu. État lu par l'export `BgdPolActifs` du chargeur
     ([proxy/src/pol_mac.rs](../../proxy/src/pol_mac.rs)) ; bit `ST_POL` (16) du proxy levé quand
     les correctifs portés sont posés.
   - **Ports** ([proxy/src/ports_mac.rs](../../proxy/src/ports_mac.rs)) : porté (arm64), vérifié
     dans le jeu (2026-11-17) : Sinbad repart d'un port et d'un autre district.
   - **Modificateurs de production** ([proxy/src/production_mac.rs](../../proxy/src/production_mac.rs)) :
     porté (arm64) par la vtable de `AdjustUnitProduction`. Le suivi de FAutoArchive y est en
     ligne : l'accroche appelle l'originale puis ajoute l'écart. Conversion commune avec Windows
     ([production_calcul.rs](../../proxy/src/production_calcul.rs)). Vérifié dans le jeu
     (2026-11-17) : Ilkum retiré, -30 % corrigé de +1/256.
   - **Empilement** ([proxy/src/empilement_mac.rs](../../proxy/src/empilement_mac.rs)) : porté
     (arm64), compteurs retrouvés par les `GlobalParameters` qu'ils lisent (`+0x1b0`, `+0x234`),
     règle commune avec Windows ([empilement_regle.rs](../../proxy/src/empilement_regle.rs)).
     Offsets de l'unité : ceux de Windows plus 8. Posé dans le jeu (2026-11-17) ; un combat avec
     unités empilées reste à observer.
   - **Spectateurs** ([proxy/src/spectateurs_mac.rs](../../proxy/src/spectateurs_mac.rs)) : porté
     (arm64). Tourisme `0x8e8c78`/`0x8e96e4`, votes `0xc1de04`/`0xc1e0a0` (retrouvés par l'exécution
     des opérations `WORLD_CONGRESS_*_VOTE` ; `0xc1eb30`, d'abord accroché par erreur, est
     `WORLD_CONGRESS_DISCUSSION_SELECTION`, proposer un sujet, corrigé le 2026-11-18), dépouillement `0xc28d78` ; spectateur par
     `0x383328([0x1390240], id)` puis `0x38a0cc` (ce qu'appelle `GetLeaderTypeID`). Offsets du
     joueur et de la culture : ceux de Windows plus 8. Formule commune
     ([spectateurs_calcul.rs](../../proxy/src/spectateurs_calcul.rs)) ; `WorldCongress.lua` corrigé
     par le chargeur avec le texte commun ([congres_texte.rs](../../proxy/src/congres_texte.rs)),
     `Civ6RolloverProxy_Pol()` lisant l'export `BgdCongres` du proxy. Vérifié dans le jeu
     (2026-11-17, BSM, 2 spectateurs) : tourisme divisé par 8 au lieu de 10, votes du spectateur
     refusés, dépouillement sans sa voix d'office.
   - **Congrès** ([proxy/src/congres_mac.rs](../../proxy/src/congres_mac.rs)) : porté (arm64).
     L'annulation de fin de tour `0x8ae624` (appelée en `0x9f56a8`, `0x9f5b7c`, `0x9f5dd4`) est
     réécrite avec la règle commune ([congres_regle.rs](../../proxy/src/congres_regle.rs)) ; segment
     courant `[0x1394090]` indexé par `0x138e460`, drapeau en `+0x50` (bit 2), type en `+0x18`. Avant
     un second vote (détours des spectateurs sur `0xc1de04` et `0xc1e0a0`), le coût des voix déjà
     payées (`0xae0f4c`) est rendu par `0x8c460c`, raison 1 (résolution) ou 2 (proposition), puis
     repris si le jeu refuse le vote ; le cumul gagné (`+0xe0`) est remis à la main, le suivi étant
     en ligne sous macOS. Les écrans (`WorldCongressPopup`, `Intro`, `BetweenTurns` et son XML)
     reçoivent les textes communs ([congres_texte.rs](../../proxy/src/congres_texte.rs)) par
     [startup_proxy/src/macos_congres.rs](../../startup_proxy/src/macos_congres.rs), état par
     l'export `BgdCongres`. Posé et compilé dans le jeu (2026-11-18) ; le retour au vote demande un
     second joueur humain (les IA votent aussitôt) et reste à observer.
   - **Citoyens** ([proxy/src/citoyens_mac.rs](../../proxy/src/citoyens_mac.rs)) : porté (arm64).
     Retrouvé depuis `SetFavoredYield` (Lua `0x759d18` → `0x2c08ec` → placement `0x2bf290`). Le
     choix des cases (`18010f050` sous Windows) est en ligne dans la notation des emplacements
     `0x2bf5e8`, de `0x2bf964` à `0x2bff6c` : candidats de `x26` à `x26 + 0x18 × w23` (même
     disposition), `K` en `[x21 + 0x68]`, `T` en `[sp + 0x14]`. `ldr w27, [x21, #0x68]` (`0x2bf968`)
     saute vers un relais qui applique la règle commune
     ([citoyens_regle.rs](../../proxy/src/citoyens_regle.rs)) et reprend en `0x2bff70` (pose des
     citoyens, fin du choix dans `x19`), ou rejoue l'instruction. Le choix du jeu, reproduit
     (`choix_du_jeu`, nœuds de `0x28` octets comparés en `0x2bfd50`), sert au journal des écarts.
     Posé dans le jeu, tours joués (2026-11-18) ; aucun écart journalisé pendant ce test.
   - **Progression des unités** ([proxy/src/progression_unites_mac.rs](../../proxy/src/progression_unites_mac.rs)) :
     porté (arm64 et x86_64). La conversion d'une unité en son amélioration (`str` puis `sub` sur le
     tableau `file+0x230`) n'apparaît qu'une fois : `0x2ab988` (x86_64 `0x2911f0`), l'équivalent de
     `180105850`, seule appelée par l'aiguillage du tour de production. Élément : genre `+0x2c`,
     unité `+0xc` (Windows `+0x30`, `+0x10`) ; propriétaire `ville+0xe0`. Reconnaissance commune
     avec Windows ([progression_unites_regle.rs](../../proxy/src/progression_unites_regle.rs)). Pas
     encore essayé en partie.
   - **Conversions** ([proxy/src/conversions_mac.rs](../../proxy/src/conversions_mac.rs)) : porté
     (arm64 et x86_64) le 2026-12-17. Tâche `0xaa4160` (x86_64 `0xaa9b80`), octet « déjà calculé »
     `+0x2c0`, joueur `+0xa0` ; « joueur humain » `0x9bed74` (`0x9b5e40`). Hors du compte de
     `ST_POL`, comme sous Windows. Pas encore essayé en partie.
   - **Priorités du tour** ([proxy/src/priorites_mac.rs](../../proxy/src/priorites_mac.rs)) : porté
     (arm64 et x86_64) le 2026-12-27. Posé après `coalesce`, dont il utilise la passe, et compté dans
     `ST_POL` : s'il échoue, le salon n'annonce pas la machine. Pas encore essayé en partie. La victoire
     culturelle y est ajoutée le 2026-12-29 (cinquième détour) ; non essayée non plus.
   - **Durée de guerre** ([proxy/src/duree_guerre_mac.rs](../../proxy/src/duree_guerre_mac.rs)) : porté
     (arm64 et x86_64) le 2026-12-29. Un détour sur `CanMakePeaceWith`, compté dans `ST_POL`. Il n'écrit
     que si les correctifs POL sont actifs et la partie en réseau en direct (`BgdPartieReseau`), comme sous
     Windows. Pas encore essayé en partie.
   - Correctifs POL portés le 2026-12-09 : le suffixe `-macos-partiel` n'est plus annoncé par
     défaut depuis le 2026-12-10, seulement avec `macos_pol=off` (macos_salon.rs).
5. Distribution : installation sous macOS, signature ad hoc des dylibs (obligatoire en arm64),
   compilation et tests sur une machine macOS de la CI, journal et réglages hors de `%LOCALAPPDATA%`.
   **Le lanceur est fait** ([updater/README.md](../../updater/README.md#macos)) : il pose les deux
   dylibs dans `~/Library/Application Support/BetterGameExperience/dylib`, sans toucher `Civ6.app`, et
   lance le jeu avec `DYLD_INSERT_LIBRARIES` par l'option de lancement Steam. Le chargeur à écrire
   (étape 2) s'appelle `libBGE_Chargeur.dylib`, trouve le proxy de GameCore dans `BGE_DYLIBS`, et doit
   ne rien faire dans `Civ6_Exe`, le lanceur d'Aspyr, qui reçoit aussi la variable.

Relevé sur un Mac M-series (macOS 26.6, build Steam 15296837, Civ6 Aspyr 1.4.6) : les dylibs du jeu
sont dans `Civ6.app/Contents/MacOS`, pas dans `Frameworks` ; `SteamDefaultPlayExecutable` est
`Contents/MacOS/Civ6_Exe_Child`.

Reste à obtenir d'un joueur sous macOS : le tableau de l'essai lancé sur son Mac, la liste des
fichiers du `.app` (`find "Civilization VI.app" -type f`), pour savoir où sont les dylibs livrées,
et son architecture.
