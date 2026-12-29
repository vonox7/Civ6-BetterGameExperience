# Durée minimale d'une guerre

Le jeu interdit de faire la paix avant un nombre de tours fixé par le paramètre `DIPLOMACY_WAR_MIN_TURNS`
(table `GlobalParameters`). Better Balanced Game (BBG) l'a allongé. Le correctif POL
[`duree_guerre`](../../proxy/src/duree_guerre.rs) laisse l'hôte choisir cette durée, si tous les joueurs ont
BetterGameExperience, à la même version.

**État : codé pour Windows (1.0.12.58, 1.0.12.74 et Epic 1.0.12.54), et pour macOS
([`duree_guerre_mac`](../../proxy/src/duree_guerre_mac.rs), Civ6 1.4.6, arm64 et x86_64). Rien n'a encore été
essayé en partie.**

## Choix proposés

La valeur stockée est celle du paramètre, avant la mise à l'échelle par la vitesse de partie. Le jeu cherche la
valeur dans `GameSpeed_Durations` (lignes `ONLINE_HALF` en vitesse en ligne) ; sans ligne, il prend
valeur × 66 / 100, tronqué.

| Valeur | Tours en vitesse en ligne | Conversion |
|---|---|---|
| 0 | valeur du jeu ou du mod (par défaut) | rien n'est écrit |
| 5 | 5 | ligne de la table |
| 10 | 8, le jeu de base | ligne de la table |
| 15 | 10 | ligne de la table |
| 19 | 12, BBG | 19 × 66 / 100 = 12,54 |
| 23 | 15 | 23 × 66 / 100 = 15,18 |
| 30 | 20 | ligne de la table |

Les mêmes valeurs sont dans [`option_partie.lua`](../../startup_proxy/src/option_partie.lua) (le menu) et dans
[`duree_guerre_regle.rs`](../../proxy/src/duree_guerre_regle.rs) (la liste blanche : toute autre valeur compte
pour 0). Un test compare les deux.

## Activation

Option de partie `BGD_DUREE_GUERRE`, « Minimum War Duration (BGE) », un menu déroulant, **valeur du jeu ou du mod
par défaut**, choisie par l'hôte avant le lancement et figée ensuite. La valeur voyage et se sauvegarde dans la
configuration de partie. L'écran de chargement la donne au proxy
([`chargement.lua`](../../startup_proxy/src/chargement.lua)) : lancement, arrivée en cours, sauvegarde,
rechargement de tous. Elle vaut 0 en solo, en hotseat et en PlayByCloud, à chaque ouverture du salon et au début de
chaque chargement.

Sans les correctifs POL, l'hôte ne peut pas choisir une durée. Si une durée était déjà choisie (preset, ou joueur
sans BGE arrivé ensuite), elle reste, et le menu ne propose plus qu'elle et le retour au défaut.

### Presets de Multiplayer Helper

La table `PRESETS_GUERRE` d'`option_partie.lua` donne une valeur à chaque preset (`MPH_PRESET` 1 à 10), toutes à 0
pour l'instant. Changer un nombre suffit. Chaque preset a une ligne `ConfigurationUpdates`, y compris à 0 : c'est
elle qui remet le défaut quand l'hôte passe d'un preset à un autre.

- `SetupParameters.lua` applique ces lignes dans `Config_Write`, au moment où l'hôte écrit `MPH_PRESET`. Un choix
  fait ensuite dans le menu n'est donc pas réécrasé, sauf si l'hôte reprend un preset, même le même.
- `CheckPreset` (`hostgame.lua` de MPH), rejoué à chaque changement de configuration, n'écrit pas cette clé.
- **Un preset déjà choisi n'applique pas une valeur changée depuis.** La configuration gardée par l'hôte contient
  déjà `MPH_PRESET` : rien n'est réécrit, donc un nombre modifié dans `PRESETS_GUERRE` par une mise à jour ne
  s'applique que si l'hôte reprend le preset. Voulu : forcer la valeur effacerait un choix fait exprès.
- Preset « aucun » (0) : MPH n'a aucune ligne pour lui, et nous non plus. La durée en place reste.

## Le champ du jeu

`GlobalParameters::Initialize` lit la table dans un objet C++, refait à chaque partie chargée ; un pointeur global y
mène. `DIPLOMACY_WAR_MIN_TURNS` est en `+0x2a0` (i32), `DIPLOMACY_WAR_LAST_FOREVER` en `+0x29c` et
`DIPLOMACY_PEACE_MIN_TURNS` en `+0x288`.

Un seul endroit lit `+0x2a0` : `Diplomacy::CanMakePeaceWith`, `bool (this, i32 joueur, bool ignorerDuree,
void* raisons)`. Vérifié sur les trois builds Windows en suivant, branches comprises, chacun des 624 chargements du
pointeur.

| Build | `CanMakePeaceWith` | Pointeur | Lecture du champ |
|---|---|---|---|
| 1.0.12.58 | `1802a0cd0` | `180b8aa70` | `1802a0d88` |
| 1.0.12.74, 1.0.12.54 (Epic) | `1802a05c0` | `180b8aa70` | `1802a0678` |
| macOS arm64 | `0x920098` | `0x1390220` | `0x920214` |
| macOS x86_64 | `0x90cff0` | `0x13dc0b8` | `0x90d176` |

La fonction a sept appelants sous Windows. Ceux qui appliquent la paix (`1802a7710` pour un joueur, `1802aab70` pour
une équipe) refont le test : une machine qui aurait une autre durée refuserait une paix que les autres acceptent,
d'où le correctif POL.

## Le détour

Avant l'originale, si l'option n'est pas 0, que les correctifs POL sont actifs et que la partie est en réseau en
direct, la valeur est écrite dans le champ. Rien n'est remis ensuite : l'objet est refait à la partie suivante, et
une remise laisserait un instant l'ancienne valeur à l'autre fil (l'interface et la simulation appellent toutes deux
la fonction). L'état est lu à l'appel, car l'option n'est connue qu'à l'écran de chargement.

Une seule écriture vaut donc pour toute la partie. L'état des correctifs POL ne retombe pas en cours de partie : il
n'est remis à 0 qu'à l'ouverture d'un salon.

**Une partie n'hérite pas de la durée de la précédente.** Une partie solo ne passe pas par le salon : l'option y
garderait la valeur de la partie en réseau d'avant jusqu'à l'écran de chargement, et un seul appel de la fonction
suffirait à marquer toute la partie. Le proxy de démarrage la remet donc à 0 quand il compile `LoadScreen.lua`,
avant le chargement de GameCore ; `LoadScreenContentReady` et `LoadScreenClose` posent ensuite la vraie valeur.
Dans cinq journaux Windows, 713 compilations de ce fichier sont toutes suivies d'un chargement de GameCore,
rechargements de tous compris, et aucune n'arrive entre `LoadScreenContentReady` et la fin de la partie. Pas de
relevé sous macOS. Le moteur sait aussi recharger l'interface à chaud (`ContextPtr:IsHotLoad()`), sans rejouer ces
événements : jamais vu dans ces journaux, mais `chargement.lua` repose alors la valeur tout de suite.

Si la pose échoue sur une machine (octets inattendus), `ST_POL` y est retiré, comme pour `priorites` : elle ne
s'annonce pas dans le salon, et les correctifs POL sont coupés pour tous.

## Ce que l'option ne change pas

- **Les paix qui ignorent la durée.** Trois appels de la paix d'équipe (`1802aab70`, adresses de 1.0.12.58)
  peuvent la demander avec `ignorerDuree` : la fin d'une urgence (`180197ad0`), une fonction de l'influence sur les
  cités-États (`1802eade0`, sans doute un effet qui impose la paix, pas identifiée plus loin) et Lua (`1806f2520`,
  si son argument le demande).
- **Les guerres de suzerain.** Pour une guerre de type `SUZERAIN_WAR` (`0x5064ce64`), la fonction rend vrai avant
  de comparer les tours. Le changement de suzerain (`1802edf10`) passe par là, sans `ignorerDuree`.
- **La durée de la paix** (`DIPLOMACY_PEACE_MIN_TURNS`), qui interdit de redéclarer la guerre : un autre champ.
- **L'écran des cités-États** : limite connue, pas corrigée. Le nombre de tours de guerre qu'il affiche
  (`CityStates.lua:75`) vient de `GetMinPeaceDuration()`, la durée de la paix. Il ne suit donc pas l'option, ni la
  valeur de BBG.

## À essayer

1. Partie en réseau, tous avec BGE, 8 tours avec BBG : paix refusée au tour 7, acceptée au tour 8, chez tous.
2. Journal : une ligne `war duration: minimum war duration 19 -> 10` par partie et par machine.
3. Sauvegarde puis rechargement, arrivée en cours de partie, passage d'un preset à un autre dans le salon.
4. Partie mixte Windows et Mac.
5. Partie solo juste après une partie en réseau à 8 tours : pas de ligne `war duration: minimum war duration`.
