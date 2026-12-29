# Bâtiments exclusifs : progression effacée au changement de production

**Pas corrigé.** Analyse statique du 2026-12-23, faite pendant le travail sur Ennigaldi (BBG). À corriger
dans BGE : BBG ne peut que compenser l'effacement en Lua, pas l'empêcher.

## Symptôme

Écurie entamée, puis caserne choisie, puis retour à l'écurie, sans passer de tour : la production déjà
investie dans l'écurie est perdue (signalé par l'utilisateur). Concerne les paires de
`MutuallyExclusiveBuildings` : caserne et écurie, musées, centrales, bâtiments du gouvernement, etc.

## Cause dans GameCore

DLL 1.0.12.58 (SHA-256 `8e699090…`), base 0x180000000. Décompilations dans [ghidra/](ghidra/).

| adresse | rôle |
|---|---|
| `1801020b0` | `(file, bâtiment, case)` : réserve la case du quartier. Si un exclusif y est déjà réservé, appelle `1800ffc20` sur lui (ligne 136 de la décompilation) |
| `1800ffc20` | `(file, index)` : libère la case, retire le bâtiment de la file, **met sa progression à 0** |

| champ de la file | contenu |
|---|---|
| `+0x218` | progression par bâtiment (24.8, 4 octets), nombre en `+0x228` |
| `+0x290` | case réservée par bâtiment (2 octets, −1 = aucune), nombre en `+0x2a0` |

La remise à zéro, à la fin de `1800ffc20` :

```c
if (param_2 < *(uint *)(param_1 + 0x228))
    *(undefined4 *)(*(longlong *)(param_1 + 0x218) + lVar9 * 4) = 0;
```

Autres appelants trouvés, parmi les seules fonctions décompilées ce jour-là : `1800fba40` (création d'un
bâtiment) et `180103610` (remplacement par `EFFECT_ADJUST_PLAYER_VALID_BUILDING`). `1801020b0` est appelée
par `1801049b0` (progression) et `1800fba40`.

**Constaté en jeu** (1.0.12.74, 2026-12-23) : écurie entamée à 3 et en file, puis
`CreateIncompleteBuilding(caserne, case, 20)`. Au tour suivant, l'écurie a quitté la file et sa
progression est à 0.

## Correctif proposé

Agir sur l'appel de `1800ffc20` fait depuis `1801020b0`, pas sur la fonction, qui sert ailleurs : garder la
libération de la case et le retrait de la file, mais remettre la progression lue avant l'appel.

L'état de la partie change : à réserver aux parties où tous les joueurs ont le correctif (POL), comme
[progression_unites](../../modificateurs_production/README.md).

## Reste à vérifier

- Le chemin exact entre la sélection par le joueur et `1801020b0`.
- `1800ffc20` sur la 1.0.12.74 (`1801020b0` y est à la même adresse).
- Que devient la progression conservée une fois l'exclusif terminé : elle doit rester sans effet.
- Les autres lecteurs de `+0x218`, dont l'IA.
