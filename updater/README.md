# Installeur : `BetterGameExperience_V<version>.exe`

Installe, met à jour, répare ou retire les deux proxys à partir de la dernière release publiée sur
GitHub (voir [release/README.md](../release/README.md)). Il est publié avec chaque release, sous
le nom `BetterGameExperience_V<version>.exe` (`BetterGameExperience_V0.6.0.exe`) ; compilé, et à son
emplacement fixe, il s'appelle `BetterGameExperience.exe`.

## Utilisation

- **Double-clic** : une fenêtre (TaskDialog de Windows) affiche le dossier du jeu, la dernière
  version et l'état de l'installation (pas installé, à jour, mise à jour disponible, à réparer), le
  détail par DLL sous « Détails », et propose installer, mettre à jour ou réparer, et désinstaller.
  Après une installation, elle dit que tout est en place et qu'on peut la fermer et lancer le jeu.
  Chaque fenêtre à choix propose aussi la langue (liens en bas de la fenêtre, voir Langues).
- **Pré-release** : la case à cocher de la fenêtre principale choisit le canal. Cochée, l'installeur
  vise la release publiée au plus grand numéro, pré-releases comprises (liste de l'API GitHub) ;
  décochée, la dernière release (`releases/latest`, qui ne désigne jamais une pré-release). Décochée
  alors qu'une pré-release est posée, la fenêtre propose « Revenir à la version … », la dernière
  release. Le choix est gardé dans `%LOCALAPPDATA%\BetterGameExperience\canal.txt` : l'option de
  lancement Steam et `--after-game` le suivent (en canal release, une pré-release posée y est
  remplacée par la dernière release), tout comme la notification du jeu
  ([startup_proxy](../startup_proxy/README.md#la-notification-de-mise-à-jour)), qui dit si elle
  propose une release ou une pré-release. La version posée est gardée dans `installe.txt`, à côté.
- **`--game-dir "<dossier>"`** : même fenêtre, pour un jeu hors des bibliothèques Steam.
- **Options de lancement Steam** (Propriétés > Général), que l'installeur ne propose plus depuis la
  release qui suit la v0.5.0 (les joueurs croyaient l'installation inachevée ; la notification du
  jeu suffit aux mises à jour), mais qui reste reconnue pour ceux qui l'ont posée :
  ```
  "%LOCALAPPDATA%\BetterGameExperience\BetterGameExperience.exe" %command%
  ```
  À chaque lancement, l'installeur vérifie la dernière release (environ 1 s, sans fenêtre si tout
  est à jour), installe si besoin derrière une fenêtre de progression, puis lance le jeu et attend
  sa fin, pour que Steam le voie en cours. Depuis la release qui suit la v0.3.0, Steam ne retire plus les proxys :
  cette option ne sert plus qu'aux mises à jour de BetterGameExperience. Un échec (GitHub injoignable, droits refusés) est affiché,
  et le jeu se lance quand même.
- **`--after-game [<dossier>]`** : lancé par la notification de mise à jour du jeu
  ([startup_proxy](../startup_proxy/README.md#la-notification-de-mise-à-jour)), qui se ferme
  aussitôt. Attend la fin du jeu (une minute au plus), installe la dernière release, puis propose
  de relancer Civilization VI par Steam (`steam://rungameid/289070`), sauf pour le jeu d'Epic Games.
  Le dossier, celui de l'exe du jeu, sert à retrouver le jeu même hors des bibliothèques Steam.

## Fonctionnement

- **Jeu** : le dossier qui contient `DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll`,
  cherché parmi les parents de l'exe lancé par Steam, sinon dans les bibliothèques de
  `steamapps/libraryfolders.vdf` (dossier de Steam lu dans `HKCU\Software\Valve\Steam`), sinon
  parmi les installations d'Epic Games : les manifestes
  `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item`, puis
  `%ProgramData%\Epic\UnrealEngineLauncher\LauncherInstalled.dat`, entrées du catalogue de
  Civilization VI (`cd14dcaa4f3443f19f7169a980559c62`, voir [analyses/epic](../analyses/epic/README.md)).
  Avec Steam et Epic, c'est le jeu Steam ; l'autre se désigne par `--game-dir`.
- **Téléchargement** : par WinHTTP, la pile HTTP de Windows ([src/http.rs](src/http.rs), proxy du
  système, deux nouveaux essais sur une erreur réseau ou serveur passagère), dans
  `%TEMP%\BetterGameExperience`. Le manifeste doit
  porter une signature valide pour la clé publique embarquée, et chaque DLL le SHA-256 du manifeste.
- **Pose**, comme les `install.ps1` : à côté des fichiers du jeu, sans en remplacer aucun
  ([proxy/src/noms.rs](../proxy/src/noms.rs)) : `winmm.dll` à côté de l'exe, dans
  `Base/Binaries/Win64Steam` (Steam) ou `Base/Binaries/Win64EOS` (Epic Games, celui des deux qui
  contient `CivilizationVI.exe` ou `CivilizationVI_DX12.exe`), `BGD_GameCore_XP2.dll` dans
  `DLC/Expansion2/Binaries/Win64`. Aucun dossier n'est créé dans le jeu. Le manifeste garde
  `Win64Steam` comme destination de `winmm.dll`, pour les installeurs déjà distribués. L'installeur
  0.16 et d'avant posait `winmm.dll` dans un `Win64Steam` créé exprès sur un jeu Epic, où le jeu ne la
  charge pas : l'installation et la désinstallation la retirent, avec le dossier s'il est vide. Une vérification des fichiers ou une
  mise à jour du jeu par Steam ne les retire pas. Un proxy se reconnaît à une chaîne qu'il contient
  (`StartupProxyStatus`, `RolloverProxyStatus`). Une `winmm.dll` qui n'est pas la nôtre (un autre
  mod) n'est pas écrasée : l'installation s'arrête et le dit. `rollover_proxy.cfg` n'est jamais
  touché.
- **Images et sons des signaux** (`DLC/BGEPings`) : pas posés par l'installeur, mais par
  `winmm.dll` au lancement du jeu ([startup_proxy](../startup_proxy/README.md)), pour que les
  installeurs déjà distribués, qui n'acceptent que deux fichiers, installent toujours les releases.
  La désinstallation les retire si leur `.modinfo` est le nôtre, et laisse les fichiers ajoutés par
  le joueur.
- **Anciennes installations** (jusqu'à la v0.3.0, chaque proxy à la place d'un original,
  renommé `<nom>_orig.dll`) : l'installation et la désinstallation remettent l'original en place.
  Un `_orig` à côté d'un original remis par Steam est périmé : il est retiré. La fenêtre les montre
  (« ancien proxy à la place de l'original ») et propose la mise à jour.
- **Compatibilité** : un installeur de la v0.3.0 ou d'avant refuse les releases suivantes (fichiers
  inconnus) et demande de télécharger le nouvel installeur depuis la page de la release.
- **Droits** : si le dossier du jeu n'est pas modifiable (Program Files), seule la pose est relancée
  en administrateur (`--apply`, invite UAC ; ce processus n'ouvre aucune fenêtre). Ce processus vérifie d'abord que le
  dossier reçu est bien celui du jeu (sinon il s'arrête sans rien écrire), puis revérifie la
  signature du manifeste et le SHA-256. Chaque DLL est lue une seule fois dans
  `%TEMP%\BetterGameExperience`, contrôlée en mémoire, et ce sont ces octets-là qui sont écrits :
  un autre processus de l'utilisateur ne peut pas la remplacer entre le contrôle et la copie. La
  pose sans administrateur fait de même.
- **Emplacement fixe** : à l'ouverture de sa fenêtre et après chaque installation, l'installeur se copie dans
  `%LOCALAPPDATA%\BetterGameExperience\BetterGameExperience.exe`, s'il n'y tourne pas déjà. La notification du
  jeu le lance là, et l'option de lancement Steam le désigne : peu importe où le joueur a
  téléchargé l'exe, et la copie suit le dernier installeur lancé. Elle garde ce nom fixe, sans
  version : l'option de lancement d'un joueur la désigne encore.
- **Anciens installeurs** : l'installeur ne touche pas aux fichiers du dossier où le joueur l'a
  téléchargé. Jusqu'à la v0.16, il y supprimait les installeurs plus anciens : effacer des `.exe`
  dans les téléchargements compte parmi ce que les antivirus prêtent aux logiciels malveillants.
- **Jeu en cours** : le proxy de démarrage crée dans le jeu le mutex `Local\BetterGameExperience.Jeu`
  (`noms::MUTEX_JEU`), que l'installeur cherche (`OpenMutexW`), sans parcourir la liste des
  processus. Un jeu sans le proxy n'a rien de BetterGameExperience chargé : l'installer est sans
  risque. Un proxy d'avant la v0.17 ne crée pas ce mutex : avant d'écrire, l'installation attend
  (une minute au plus) qu'aucun proxy posé ne soit verrouillé (`ERROR_SHARING_VIOLATION` à
  l'ouverture en écriture), puis demande de fermer le jeu.
- **Pas de console, pas de processus caché** : l'exe est une application fenêtrée, et ne lance
  aucun programme sans fenêtre. Les téléchargements passent par WinHTTP, la relance du jeu par le
  shell (`steam://`). Un `curl.exe` ou un `tasklist` lancé en cachette est l'un des comportements
  que les antivirus prêtent aux logiciels malveillants.
- **Ressources** ([build.rs](build.rs), [ressources/](ressources/)) : un manifeste (pas d'élévation
  au lancement, `asInvoker` ; comctl32 v6 ; Windows 7 à 11 ; DPI du système), l'icône et les
  informations de version (Propriétés > Détails : description, éditeur, version de l'installeur, celle de
  [Cargo.toml](Cargo.toml), et non celle de la release : voir « Hash stable »). L'icône, comme celle
  du bundle macOS (`macos/BetterGameExperience.icns`), vient du logo `ressources/BetterGameExperience.png`
  par `python3 updater/ressources/icones.py` ; les deux sont versionnées. La release compile
  l'installeur avec la chaîne MSVC, dont `rc.exe` compile les ressources, CRT liée statiquement
  ([.cargo/config.toml](.cargo/config.toml)) : `cargo +stable-x86_64-pc-windows-msvc build --release`,
  avec les Build Tools de Visual Studio. La chaîne GNU compile aussi l'installeur, sans ressources si
  elle n'a pas `windres`.
- **Fenêtres** : le TaskDialog vient de comctl32 v6, qu'active le manifeste embarqué. Avec la chaîne
  MSVC, `TaskDialogIndirect` est importé comme toute fonction de Windows, sans `GetProcAddress` (une
  résolution dynamique compte parmi les traits suspects) ; le manifeste est aussi dans l'exe des
  tests, qui sans lui ne se lancerait pas. Avec la chaîne GNU (développement), sans `windres` donc
  sans manifeste, `gui.rs` cherche la fonction et active au besoin comctl32 v6 par un contexte
  d'activation, à partir d'un manifeste écrit dans `%TEMP%\BetterGameExperience`.
- **À jour** : le SHA-256 de la DLL installée est celui du manifeste. L'installeur ne se fie pas au
  numéro de release gravé dans les DLL : une compilation locale n'en a pas.

## Hash stable

Chaque nouvel exe repart de zéro auprès des antivirus : leurs modèles jugent suspect un fichier que
personne n'a encore vu. L'installeur garde donc le même hash d'une release à l'autre tant que son
code ne change pas :
- il ne contient rien de la release : ni `BGD_RELEASE` (que le workflow retire de son
  environnement), ni la version du tag. Sa version est celle de [Cargo.toml](Cargo.toml), à monter
  quand son code change ;
- la compilation est reproductible : `/Brepro` (ni date ni identifiant aléatoire dans l'en-tête PE),
  `--locked`, et une version de Rust figée pour lui dans le workflow de release (`INSTALLEUR_RUST`) ;
- la signature Authenticode, horodatée, change à chaque fois : [signer.ps1](../release/signer.ps1)
  compare l'exe compilé, hors signature, à celui de la dernière release publiée et, s'ils sont
  identiques, reprend la copie déjà signée octet pour octet.

Le nom du fichier téléchargé (`BetterGameExperience_V<version>.exe`) suit toujours la release : il ne
compte pas dans le hash.

## Langues

[src/lang.rs](src/lang.rs). Les 11 langues de Better Balanced Game. Les textes viennent de
`textes/<langue>.xml` (clés `LOC_BGD_INST_*`), générés dans [src/textes.rs](src/textes.rs) par
`textes/gen_textes.py` (voir [textes/README.md](../textes/README.md)) : un tableau `Texts` par texte,
une entrée par langue de `LANGUAGES`, dans le même ordre. Les paramètres sont numérotés (`{1}`, `{2}`),
qu'une traduction peut placer dans un autre ordre.

- Le choix se fait par une ligne de liens en bas des fenêtres à choix (pied de page du TaskDialog,
  `TDF_ENABLE_HYPERLINKS`), la langue actuelle sans lien : onze boutons radio prenaient trop de
  place. Il réaffiche aussitôt la fenêtre et est gardé dans
  `%LOCALAPPDATA%\BetterGameExperience\langue.txt` ; sans choix, la langue de Windows si elle est connue,
  sinon l'anglais.
- Les boutons standard de Windows (« Fermer », « OK ») suivent la langue de Windows, pas ce choix.

## macOS

La même crate compile en lanceur macOS, `BetterGameExperience.app` (universel arm64 et x86_64, comme
le jeu). La partie propre à macOS est dans [src/macos/](src/macos/), sur le modèle de `src/windows/` :
`app.rs` (le déroulé de `windows/app.rs`, plus l'option de lancement Steam et l'injection des
dylibs), `game.rs`, `gui.rs` (NSAlert), `http.rs` (ureq 2 et le TLS du système) et `sys.rs`. Le
reste (manifeste signé, canaux, langues, états, pose et retour en arrière) est commun. `cfg(unix)`
couvrant aussi macOS, le code et les dépendances Linux sont sous `target_os = "linux"`.

**État** : le lanceur et les dylibs qu'il pose (le chargeur et le proxy de GameCore pour macOS)
partent en release : le workflow ([release.yml](../.github/workflows/release.yml), job `macos`) joint
les deux dylibs, `manifest-macos.json` et `BetterGameExperience_V<version>_macOS.zip`. Les tests en jeu
restent à faire, voir [analyses/macos/TESTS.md](../analyses/macos/TESTS.md). Une release sans
`manifest-macos.json` (toutes celles d'avant ce job) fait afficher « Dernière version inconnue » (HTTP 404).

Différences avec Windows :

- **Jeu** : le dossier Steam qui contient `Civ6.app/Contents/MacOS/GameCore_XP2.dll` (le GameCore du
  port d'Aspyr, un bundle Mach-O malgré son extension), cherché dans les bibliothèques de
  `~/Library/Application Support/Steam/steamapps/libraryfolders.vdf`. Jeu en cours : processus
  `Civ6_Exe` (lanceur d'Aspyr) ou `Civ6_Exe_Child` (le jeu), lus par libproc.
- **Rien n'est posé dans le jeu** : `Civ6.app` est scellé par sa signature. Les deux dylibs
  (`libBGE_Chargeur.dylib`, `BGD_GameCore_XP2.dylib`, voir [proxy/src/noms.rs](../proxy/src/noms.rs))
  vont dans `~/Library/Application Support/BetterGameExperience/dylib`, sans droits
  d'administrateur. Même contrôle qu'à Windows : manifeste signé, SHA-256, marques
  `StartupProxyStatus` et `RolloverProxyStatus`, pose par fichiers temporaires puis renommage.
- **Manifeste** : `manifest-macos.json` et sa signature, à côté de `manifest.json` dans la release
  (`release/manifest.py build --platform macos`). Les installeurs Windows déjà distribués refusent
  tout manifeste qui liste autre chose que leurs deux DLL : macOS ne peut pas partager le leur.
- **Option de lancement Steam, indispensable** : c'est elle qui charge BetterGameExperience.
  ```
  "~/Library/Application Support/BetterGameExperience/BetterGameExperience.app/Contents/MacOS/BetterGameExperience" %command%
  ```
  (chemin complet, sans `~`). Steam met à la place de `%command%` le bundle `…/Civ6.app` (l'exécutable
  déclaré pour macOS), pas un exécutable : le lanceur lance son `CFBundleExecutable`
  (`Contents/MacOS/Civ6_Exe`). Il remet aussi l'overlay de Steam, que Steam passe dans
  `STEAM_DYLD_INSERT_LIBRARIES`, à la suite du chargeur. Au lancement, le lanceur met à jour comme
  sous Windows, puis lance le jeu avec `DYLD_INSERT_LIBRARIES` sur le chargeur, que les droits du jeu autorisent
  (`allow-dyld-environment-variables`), et `BGE_DYLIBS` sur le dossier des dylibs. Si les deux dylibs
  ne sont pas là (désinstallation), le jeu se lance tel quel.
  Une ligne `maj_auto=off` dans `~/Library/Application Support/BetterGameExperience/rollover_proxy.cfg`
  saute la mise à jour du lancement : les dylibs posées à la main (`macos_dylibs.sh`) sont gardées,
  et toujours injectées.
- **Steam configuré par le lanceur** : après l'installation, il écrit cette option pour Civilization VI
  (`apps > 289070 > LaunchOptions`) dans `userdata/*/config/localconfig.vdf` de chaque compte Steam
  du Mac, en gardant les options du joueur (le lanceur se place devant `%command%`) et en remplaçant
  un ancien chemin du lanceur. Steam lit ce fichier au démarrage et le réécrit en quittant : s'il est
  ouvert, la fenêtre propose **Redémarrer Steam** (`steam://exit`, écriture une fois Steam fermé, puis
  réouverture). L'ancien fichier reste à côté (`localconfig.vdf.bge`), le nouveau le remplace d'un
  coup. La désinstallation retire l'option si Steam est fermé (restée, elle ne gêne pas : le jeu se
  lance alors sans BetterGameExperience). En cas d'échec, l'option est copiée dans le presse-papiers
  avec la marche à suivre pour la coller dans Steam.
- **Emplacement fixe** : le bundle se copie dans
  `~/Library/Application Support/BetterGameExperience/BetterGameExperience.app` (copie dans un
  dossier temporaire, puis renommage), d'où l'option de lancement le désigne. Pas de nettoyage des
  anciens téléchargements.
- **Fenêtres** : `NSAlert` d'AppKit (crates objc2). Les liens de commande deviennent des boutons,
  leurs descriptions passent sous le texte ; les détails sont affichés en petit ; la case
  pré-release et un menu des langues sont dans la vue accessoire, et les changer ferme la fenêtre,
  comme les liens du TaskDialog.
- **HTTPS** : ureq avec le TLS du système (Security.framework, par native-tls), proxy des variables
  `HTTPS_PROXY`/`ALL_PROXY`. Mêmes essais qu'à Windows.
- **Langue** : sans choix, la première des langues préférées de macOS que l'installeur connaît.
- **Dossier des choix** (`langue.txt`, `canal.txt`, `installe.txt`) :
  `~/Library/Application Support/BetterGameExperience`, ou `BGE_DATA_DIR` s'il est défini (tests).

Construire le bundle et son archive (`updater/target/macos/BetterGameExperience_V<version>_macOS.zip`),
avec les cibles `aarch64-apple-darwin` et `x86_64-apple-darwin` et les outils en ligne de commande de
Xcode :
```bash
BGD_RELEASE=0.12.0 bash updater/macos/bundle.sh
```
La signature est ad hoc, sans certificat Developer ID ni notarisation : au premier lancement d'une
archive téléchargée, Gatekeeper le refuse, et il faut passer par clic droit > Ouvrir (ou Réglages
Système > Confidentialité et sécurité > Ouvrir quand même). La CI ([ci.yml](../.github/workflows/ci.yml),
job `updater-macos`) lance les tests et garde l'archive comme artefact.

**Installeur de test** : sans clé des releases ni release Mac publiée, l'artefact
`BetterGameExperience-macOS-test` de la CI contient un installeur compilé avec la clé de test du dépôt,
une fausse release signée avec elle (dylibs factices) et `essai.sh`, qui fait une installation de zéro
sur un faux Steam et vérifie fichiers, configuration de Steam et injection. Voir
[macos/test/README.md](macos/test/README.md).

## Tester sans GitHub

`BGD_DIST` remplace GitHub par un dossier local qui contient une release signée (`manifest.json`,
`manifest.json.sig` et les DLL, produits par `release/manifest.py`) :
```
$env:BGD_DIST = "C:\...\dist"; .\target\release\BetterGameExperience.exe --game-dir "C:\...\faux_jeu"
```

## Linux (Proton)

La même crate compile aussi l'installeur Linux, pour le jeu Windows lancé par Steam Play (Proton).
Binaire statique (`x86_64-unknown-linux-musl`), publié avec chaque release sous le nom
`BetterGameExperience-linux-x86_64`, avec sa signature `BetterGameExperience-linux-x86_64.sig`
(ed25519, même clé que le manifeste, faite par le workflow de release) et [install.sh](../install.sh).
`install.sh` télécharge le binaire et sa signature, vérifie la signature avec `openssl` (3.0 ou plus)
et lance `install` (`curl -fsSL …/releases/latest/download/install.sh | sh`). Le binaire n'est pas
dans le manifeste : un installeur déjà distribué refuse tout manifeste qui liste plus que les deux DLL.

Organisation du code ([src/main.rs](src/main.rs)) : `release.rs`, `install.rs`, `lang.rs` et
`textes.rs` (généré par [textes/gen_textes.py](../textes/gen_textes.py)) sont communs aux
systèmes, avec quelques `#[cfg]` : même manifeste signé, mêmes contrôles, mêmes états. L'interface
et le système sont dans `src/windows/` (TaskDialog, WinHTTP, registre, élévation), `src/linux/`
(ligne de commande, ureq, racines de Steam, `vdf.rs`, `launch.rs`) et `src/macos/` (voir
[macOS](#macos)). Ce qui change sous Linux :

- **En ligne de commande** : `status`, `install`, `uninstall`, `launch-option`,
  `channel release|prerelease`, `lang <code>`, avec `--game-dir "<dossier>"` et `--yes`. Sans
  commande, dans un terminal, un menu numéroté (installer, désinstaller, pré-release, option de
  lancement).
- **Dossiers** : données dans `$XDG_DATA_HOME/BetterGameExperience` (`~/.local/share/` par défaut,
  aussi quand la variable est vide ou relative, comme le veut la spécification XDG et comme le fait
  le proxy de démarrage) :
  `langue.txt`, `canal.txt`, `installe.txt`, la copie de l'installeur, `bge-launch.sh` et
  `update.log`. Téléchargements dans `$XDG_CACHE_HOME/BetterGameExperience`, en mode 0700.
- **Désinstallation** (`uninstall`, ou `install.sh` suivi de `uninstall` : `… | sh -s -- uninstall`) :
  retire les proxys comme sous Windows, puis le dossier de téléchargement et, dans le dossier de
  données, les seuls fichiers de l'installeur ; le dossier lui-même s'il est ensuite vide. L'option
  de lancement peut rester : `winmm=n,b` reprend la `winmm` de Wine quand la nôtre n'est plus là.
- **Jeu** : `libraryfolders.vdf` des racines de Steam connues (`~/.local/share/Steam`,
  `~/.steam/steam` ; ni Flatpak ni Snap), et `installdir` de `appmanifest_289070.acf`. Une
  bibliothèque listée mais introuvable (disque non monté) est signalée par `(?)`.
- **Pas d'élévation** : un dossier du jeu non modifiable est une erreur qui le nomme.
- **Option de lancement** : `WINEDLLOVERRIDES="winmm=n,b" %command%`, sans laquelle Wine charge sa
  propre `winmm`. Jamais écrite dans `localconfig.vdf` : l'installation et `launch-option` donnent
  les étapes au joueur.
- **`--after-game [<dossier>]`** : lancé par la notification du jeu, par `bge-launch.sh`
  ([startup_proxy](../startup_proxy/README.md#la-notification-de-mise-à-jour)). Sans question :
  le résultat va dans `update.log`. Une réussite donne une notification du bureau (`notify-send`) ;
  un échec, une boîte d'erreur (`zenity`, sinon `kdialog`), sinon une notification urgente. La
  version d'avant reste alors en place. Le jeu n'est **pas** relancé : lancé par le jeu,
  l'installeur reste sous le `reaper` de Steam, qui compte le jeu en cours tant qu'il tourne, et
  ignore donc un `steam://rungameid` envoyé de là. Le joueur relance le jeu depuis Steam.
- **Réseau** : ureq (rustls, certificats racine embarqués) au lieu de WinHTTP.

Tests : `cargo test` dans `updater/`, sous Windows, Linux et macOS (les trois dans le workflow ci).
Les modules communs, `vdf.rs` et la lecture des locales ont leurs tests sur chaque système.
Depuis Windows, la partie Linux se vérifie avec `cargo check --target x86_64-unknown-linux-musl`
(ring demande un compilateur C pour la cible). Signature d'install.sh : `sh release/test_install_sh.sh`.
