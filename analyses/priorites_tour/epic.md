# Epic Games (1.0.12.54) : adresses pour les priorités de tour

Analyse statique du 2026-12-27, pour les conceptions de [merveilles.md](merveilles.md) (version de 21 h 49) et
[personnages.md](personnages.md) (21 h 53). Rien n'a été testé en jeu, aucun code n'a été écrit.

## Conclusion

- **Le correctif est faisable sur Epic** : toutes les fonctions utiles existent dans la 1.0.12.54, avec le
  même corps que dans la .58. Seuls les champs relatifs changent.
- **Aucun décalage de champ ne change**, et les données globales sont aux mêmes adresses.
- **Les adresses .58 et .74 des deux analyses sont justes.** Aucune erreur trouvée.
- **Le proxy accepte déjà le build Epic** et y pose les correctifs POL existants.
- **Il faut ajouter les adresses à `MOVED` et à `MOVED_54`.** Sans cela, `rva()` applique le décalage de
  l'adresse voisine, faux pour 12 des 18 fonctions à ajouter en .54, et pour 4 en .74.

## 1. Binaires comparés

| GameCore | Édition de liens | `.text` | SHA-256 |
|---|---|---|---|
| **.54 Epic** (fourni par l'utilisateur) | `0x64efb90c` | `0x9b5537` octets | `80507c783a2426645a43ec59d2df212a28f97b3e424de8d8e37e14ef6f4353c0` |
| .58 | `0x654ecd4e` | référence | `8e699090…1e5b` |
| .58 du 2024-06-26 | `0x667c6f5b` | identique à la .58 | `324c51e9…c98c` |
| .74 | `0x6af3bcb5` | même code, déplacé | `4de40abf…4dc8` |

Le `.text` Epic diffère de celui de la .58 : même code, rangé ailleurs. Le fichier n'est pas dans
`binaires_jeu/1.0.12.54` ; l'y copier pour que les tests du proxy le lisent.

**Méthode** : octets de la .58, champs relatifs masqués, cherchés dans tout le `.text` ; puis comparaison du
corps entier, instruction par instruction ; puis contrôle par les cibles des appels, sans aucun conflit.

## 2. Fonctions

« Défaut » : ce que `rva()` rendrait aujourd'hui, sans nouvelle entrée. Toutes ont un corps identique
dans les trois versions. **T** : déjà dans `MOVED` et `MOVED_54`.

| Rôle | .58 | .74 | .54 Epic | Défaut .74 | Défaut .54 |
|---|---|---|---|---|---|
| **À détourner** | | | | | |
| `TurnManager`, tour du joueur | `180344a30` | `1803442f0` | `180342730` | ajouté | ajouté |
| Son appelante `DoTurn`, octets vérifiés | `18005ca80` | = | `18005c3f0` | juste | juste |
| Production du tour | `1800fc330` | = | `1800fad30` | juste | **faux** |
| AddProgress | `1800f5080` | = | `1800f3d50` | juste | **faux** |
| Joueurs ayant fini | `180049ba0` | `180049bb0` | `180048db0` | juste | **faux** |
| Points changés | `18020d530` | `18020dc30` | `18020e520` | **faux** | **faux** |
| **À appeler, merveilles** | | | | | |
| Bâtiment en tête | `1800fd080` | = | `1800fba80` | juste | **faux** |
| Type de la tête | `1800fd0e0` | = | `1800fbae0` | juste | **faux** |
| Rendement | `18012ff20` | = | `18012f430` | juste | **faux** |
| Coût | `1800fca00` | = | `1800fb400` | juste | **faux** |
| Rivière | `1800ff870` | = | `1800fe270` | juste | juste |
| Multiplicateur de case | `1800ff8e0` | = | `1800fe2e0` | juste | juste |
| Multiplicateur de quartier | `1800fe1e0` | = | `1800fcbe0` | juste | juste |
| Modificateurs du joueur | `1802610b0` | `180261090` | `180261ee0` | T | T |
| Valeur d'un modificateur | `1802610f0` | `1802610d0` | `180261f20` | T | T |
| Table des bâtiments | `1807d04a0` | `1807d04e0` | `1807cf2a0` | T | T |
| Accès en écriture | `18072a920` | `18072a960` | `1804fc4d0` | T | T |
| Ville par identifiant | `1802c4360` | `1802c3cd0` | `1802c3ea0` | T | T |
| Gestionnaire des joueurs | `180306b80` | `180305dc0` | `180304f20` | T | T |
| **À appeler, communes** | | | | | |
| Est humain | `1802f9820` | `1802f9830` | `1802f8eb0` | T | T |
| Blocage de fin de tour | `18005e410` | = | `18005dd80` | juste | juste |
| **À appeler, personnages** | | | | | |
| `ClaimPerson` | `18020a040` | `18020a740` | `18020b030` | **faux** | **faux** |
| `CanClaim` sans réclamant | `180209220` | `180209920` | `18020a210` | **faux** | **faux** |
| Total des points | `1802e3a90` | `1802e3400` | `1802e3220` | juste | **faux** |
| `Game_GreatPeople` | `18020a920` | `18020b020` | `18020b910` | **faux** | **faux** |
| `PlayerManager` | `180044d60` | = | `180044390` | juste | juste |

Pour mémoire, non modifiées : `1803650f0` → `180362ae0`, `1800f5550` → `1800f4220`, `1800fae30` → `1800f9b00`,
`1801049b0` → `1801032a0`, `180101500` → `1800fff00`, `180344a30` → `180342730`, `18005e2d0` → `18005dc40`,
`18004afc0` → `18004a0e0` (T).

**Sites d'appel Epic** (cible vérifiée) :

| .58 | .54 | Octets .54 | Vers |
|---|---|---|---|
| `18004b16d` | `18004a28d` | `e8 ae 39 01 00` | `18005dc40` |
| `18004b190` | `18004a2b0` | `e8 fb ea ff ff` | `180048db0` |
| `18005e33e` | `18005dcae` | `e8 3d e7 ff ff` | `18005c3f0` |

### Octets d'entrée Epic

Sur les 24 premiers octets, toutes les fonctions du tableau sont identiques à la .58, sauf ces champs
relatifs (`180044d60` et `1802610b0`, plus courtes, n'ont aussi que des champs relatifs différents) :

```
18005c3f0  40 57 48 83 ec 30 48 63 81 d8 00 00 00 48 8b f9 48 8d 0d [f9 3b] fa ff 80
18005dd80  48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 30 48 8b d9 e8 [b9 e3] fd ff 8b
1800fb400  40 53 55 41 55 48 83 ec 20 41 8b e8 4c 8b e9 8b da e8 [8a 3e 6d 00] 4c 8b
180261f20  40 53 48 83 ec 20 48 8b d9 8b ca e8 [10 eb f4 ff] 8b d0 83 f8 ff 75 08 33
1802f8eb0  48 83 ec 28 8b 91 d8 00 00 00 48 8b 0d [b7 1b 89 00] e8 [7a b0 e6 ff] 48 8b
180304f20  48 8b 05 [19 92 88 00] c3
1807cf2a0  48 83 ec 28 e8 [37 51 87 ff] 48 05 20 04 00 00 48
18020b910  40 53 48 83 ec 20 8b 1d [14 84 95 00] e8 [4f 15 74 00] 4c 8b 40 08 48 8b 48
```

Les longueurs à copier et les points de reprise de la .58 restent bons : aucun champ relatif dans la partie
copiée des détours. `180344a30` remplace `18005ca80` comme point de détour (voir [macos.md](macos.md)) : copier 14,
reprendre à 14, mêmes 40 premiers octets dans les trois versions, adresses ajoutées à `MOVED` et `MOVED_54`.

## 3. Données et champs

Mêmes adresses dans la .54, lues dans le code Epic : `180b8adb0`, `180b8adf0`, `180b8ae30`, `180b8aeb0`,
`180b617c0`, `180b8ad80`, `180b8ad88`, `180b8aa68`, `180b8e140`.

Champs (joueur, file, bâtiment, `Game_GreatPeople`, phase) : **aucun changement**. Tout déplacement fait
partie des octets comparés, et les corps sont identiques.

## 4. Vérification des adresses .58 et .74

Une seule occurrence en .74 pour chaque adresse des tableaux, sauf trois fonctions courtes ou répétées,
départagées autrement : `18020a920` et `1802f9820` par leurs appelants, `1807d04a0` par `MOVED` et ses
octets de contrôle. Listings, octets de contrôle et sites d'appel sont justes aussi.

### À ajouter

- **`MOVED` et `MOVED_54`** : les 18 fonctions du tableau sans T, soit cinq détours et treize fonctions
  appelées. `180044d60` peut s'éviter : elle rend `*(*(180b8aa68) + 0x240)`, et `180b8aa68` est déjà dans
  les tables. Il en reste alors 17.
- **Données absentes des tables** : `180b8adb0`, `180b8adf0`, `180b8ae30`, `180b8aeb0`, `180b8ad88`, à ajouter
  avec un décalage nul si le code les cite. `180b617c0`, `180b8ad80` et `180b8aa68` y sont déjà.
- **`FIXUPS` et `FIXUPS_54`** : à compléter avec `gen_fixups.py --ecrire`. Il manque 46 octets en .74 et
  109 en .54 pour les fonctions du tableau. Le script demande `capstone`, absent du Python de cette machine.
- **Tests** : `every_address_of_the_sources_is_in_the_table` exige chaque adresse des sources dans les deux
  tables ; `tables_sur_les_gamecore` relit adresses et octets sur les vrais fichiers.

## 5. Le proxy sur Epic aujourd'hui

**Lu dans le code** (`patch.rs`, `forward.rs`, `salon.rs`) :

- `BUILDS` contient `("1.0.12.54", 0x64efb90c, V54)`. La version de l'exe et la date du GameCore doivent
  correspondre ; sinon rien n'est posé et `ST_POL` n'est jamais levé.
- Toutes les adresses des sources actuelles sont dans les deux tables. **Les correctifs POL sont donc posés**,
  `ST_POL` est levé et la machine s'annonce au salon. `check_hooks.py` l'avait montré sur le fichier Epic
  en décembre ([dossier Epic](../epic/README.md)) ; ce dossier ne signale aucune partie jouée.
- **Refus d'un détour** : `production_modifiers` et `progression_unites` retirent `ST_POL`. Les autres
  correctifs POL ne le retirent pas.

**Défaut existant, sous Windows, toutes versions** : `vision_guerre` lève `ST_POL` après ces deux modules. Si
l'un d'eux échoue et que `vision_guerre` réussit, la coupure est annulée et la machine s'annonce quand même.

**Premier salon** : tant que GameCore n'est pas chargé, `salon.rs` ne contrôle que sa version. Un détour
refusé ne se voit qu'au lancement de la partie, après l'annonce.

## 6. Ce que le nouveau correctif doit faire

1. **Tout ou rien** : vérifier les cinq sites et les octets de toutes les fonctions appelées avant de poser
   le premier détour ; en cas d'échec, remettre ceux déjà posés. `180344a30` sert aux deux sujets.
   `patch::check` ne couvre que les détours : une mauvaise adresse d'appel passerait inaperçue.
2. **Refus = `ST_POL` retiré**, car le résultat de la partie change. Poser le module après `vision_guerre` dans
   `forward.rs`, ou rendre la coupure définitive. Ne jamais lever `ST_POL` dans ce module.
3. **Livrer les deux tables avec le code** : un refus sur Epic y couperait **tous** les correctifs POL.

## À vérifier

- `cargo test` avec `BGE_GAMECORE_TEST` sur le fichier Epic, puis `proxy/tests/check_hooks.py` sur les
  trois versions.
- En jeu sur Epic, à deux machines. Rien ici ne remplace cet essai.
