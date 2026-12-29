# Rivières absentes de la vue 3D

**Corrigé, essayé en jeu le 2026-12-29** (pas sur un Mac ; `startup_proxy/src/rivieres.rs` et `macos_rivieres.rs`, réglage
`rivieres`, actif par défaut). Rapports BGE-0D5C24 et BGE-F88DE3.

Symptôme : une rivière existe dans la partie (eau douce, traversée, bonus), mais rien n'est dessiné
sur la carte 3D.

## En bref

- **Cause.** La vue 3D trace chaque réseau de rivières depuis son embouchure, et n'accepte une
  embouchure que face à de l'eau. Un réseau sans embouchure valable n'est jamais dessiné, en entier.
- **Correctif.** Le seul test d'eau est retiré : un saut de l'exe remplacé par des `nop`
  (`74 50` → `90 90` sous Windows), avant le menu. Dessin seulement, local : ni la partie ni la synchro ne changent.
- **Effet connu.** Une rivière peut s'avancer jusqu'au centre de la case de terre en face de sa
  pointe.

## L'algorithme du jeu

`Synthesis::Map::RiverFeaturelinePass`, dans l'exe, au chargement de la partie. En DX12 1.0.12.58, la
recherche des embouchures est dans la fonction `140c56130`.

1. La grille de la vue reçoit la classe de terrain de chaque hexagone (3 : Shallows, 4 : Ocean) et ses
   bords de rivière, chacun orienté par le sens du courant.
2. Pour chaque arête, le jeu regarde son sommet aval. Il crée une embouchure si **aucune arête ne
   repart de ce sommet** et si **l'hexagone en face est de l'eau** (masque `0x18`, classes 3 et 4).
3. De chaque embouchure, il remonte le courant, arête par arête, avec une branche à chaque confluent.
   Une arête parcourue est retirée de la grille.

Une arête que cette remontée n'atteint pas n'est pas dessinée. Causes vues sur de vraies cartes :

- **Arête parasite.** Le script de carte Rich Riverlands (BBS/BBM) pose parfois une arête le long d'une
  case d'eau, qui repart du sommet de la vraie embouchure. Celle-ci ne compte plus comme un bout, et le
  bout de l'arête parasite fait face à de la terre. BGE-0D5C24 : 37 arêtes perdues, parasite sur le
  bord E de (67,27), plus une arête isolée en (43,27).
- **Fin dans les terres.** BGE-F88DE3 : 118 arêtes sur 524, la rivière finit sur la neige vers (30,36).
- **Arêtes isolées**, loin de l'eau.

## Le site

Motif, trouvé une seule fois dans chacun des sept exe ; le `je` est en +37 :

```
80 7C 24 ?? 00 75 ?? 80 7C 24 ?? 00 75 ?? 45 84 C9 4C 8D 05 ?? ?? ?? ??
41 B9 01 00 00 00 48 8D 1D ?? ?? ?? ?? 74 50
```

Les deux `cmp` / `jne` sont le test du sommet aval, gardé ; `test r9b,r9b` est le test d'eau.

| Version | DX11 | DX12 |
|---|---|---|
| 1.0.12.54 (Epic) | `c0654f` | `c1523f` |
| 1.0.12.58 | `c4828f` | `c5670f` |
| 1.0.12.72 (non prise en charge : le proxy n'y pose rien) | | `c5ba6f` |
| 1.0.12.74 | `c4d58f` | `c5bb9f` |

Adresses relatives à la base de l'exe (RVA).

**macOS**, `Civ6_Exe_Child` (Civ6 Aspyr 1.4.6), base `0x100000000`. Le test est présent une seule fois
par tranche, après les bornes de la grille et le test du sommet aval, qui restent. L'empreinte (FNV-1a
64 bits) de la fonction entière est vérifiée avant d'écrire :

| | arm64 | x86_64 |
|---|---|---|
| Fonction | `0x1006e03ec` (`0x3c64` octets) | `0x1007647f0` (`0x42d0` octets) |
| Site | `0x1006e0990` | `0x100764d0b` |
| Octets | `2d e1 ff 34` (`cbz w13`) → `1f 20 03 d5` | `0f 84 5f fd ff ff` (`je`) → `66 0f 1f 44 00 00` |
| Empreinte d'origine | `335f05b507935db8` | `3475bdcc5352ea72` |
| Empreinte corrigée | `eb5838deaf48d5e2` | `f14f174e2e47c951` |

## Mesures

**Modèle de l'algorithme**, sur les 27 cartes différentes tirées de 31 sauvegardes de rapports :

| | Jeu d'origine | Avec le correctif |
|---|---|---|
| Arêtes non tracées, sur 28 992 | 171 (10 cartes) | 0 |
| Réseaux déjà complets modifiés | | 0 |
| Embouchures ajoutées, toutes face à la terre | | 11 |

Ces comptes supposent une carte qui se raccorde d'est en ouest. Sans raccord, le jeu d'origine en perd
430 sur les mêmes cartes, et le correctif les trace toutes aussi.

**Code du jeu**, exécuté hors du jeu (1.0.12.58, DX12) sur les 31 sauvegardes, avec et sans le
correctif : mêmes nombres d'arêtes, de tracés et de confluents que le modèle, dans ses deux passes.
Les points produits sont tous finis et dans les bornes, et aucun lien ne sort de son tampon.

Le banc a dû **doubler un tampon**, à cause d'un défaut du jeu d'origine, sans rapport avec le
correctif : `140c52fb0` réserve 8 octets par nœud (`140c53118`) et en écrit 16 (`140c534c6`). Le
dépassement grandit avec le nombre de nœuds, que le correctif augmente un peu :

| Carte | Nœuds, jeu d'origine | Nœuds, avec le correctif |
|---|---|---|
| BGE-2C7D19 (la plus chargée) | 30 624 | 30 736 |
| BGE-0D5C24 | 21 072 | 21 600 |
| BGE-F88DE3 (la plus forte hausse) | 4 912 | 5 992 |

Hors la plus chargée, le correctif reste sous ce que le jeu d'origine atteint déjà. En jeu, ce tampon
est pris dans une grande zone de travail (200 Mo et 20 Mo réservés dans `140606ac0`) : le dépassement
y tombe sans doute dans de l'espace libre. C'est déduit du code, pas vérifié en jeu.

**Code du Mac**, exécuté hors du jeu :

- x86_64, la vraie fonction : sur les 27 cartes, 171 → 0 arêtes non tracées ; sur 1 500 grilles, aucune
  arête perdue ni tracée deux fois ;
- arm64, la passe de comptage seulement, émulée : 70 grilles, mêmes comptes que x86_64. La passe de
  remplissage n'a été que lue.

## Limites

- **Une boucle fermée** reste invisible : aucune de ses arêtes n'a de bout libre (0 arête sur 6 dans
  l'essai fait exprès). Aucune des 27 cartes n'en a.
- Avec une arête parasite, l'embouchure est au bout de cette arête, donc face à la terre : la rivière
  dépasse un peu sa vraie embouchure.
- **Largeur des autres rivières** : l'aléa de largeur est commun à toutes. En tracer une de plus peut
  donc changer un peu la largeur des autres (déduit du code) ; leur tracé, lui, ne change pas.
- **macOS** : jamais posé sur un Mac. Seule la fonction des rivières y a été exécutée, pas la passe
  qui l'appelle : le dépassement de tampon décrit plus haut n'y a pas été cherché.

## Essais écartés

- **Assouplir le test du sommet aval, en gardant le test d'eau**, pour partir de la vraie embouchure malgré l'arête
  parasite : des arêtes sont tracées deux fois (197 des 400 grilles tirées au hasard), et les fins dans
  les terres restent invisibles.
- **Corriger la copie de la grille** que lit la vue :
  - couper les arêtes parasites laisse 131 des 171 arêtes non tracées, et en retire 3 ;
  - poser de l'eau en face des bouts sans embouchure trace tout, mais demande de refaire dans le proxy
    l'analyse des réseaux, pour le même tracé que les deux octets ;
  - les deux ensemble laissent 3 arêtes non tracées, celles qui sont coupées.
