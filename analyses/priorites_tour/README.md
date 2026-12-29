# Priorités au passage de tour

En tours simultanés, une merveille mondiale ou un personnage illustre disputé au passage de tour revient au
premier joueur du salon, et la victoire culturelle est testée avant que tous aient reçu leur culture. Le correctif POL [`priorites`](../../proxy/src/priorites.rs) remplace cette priorité, si l'hôte
a coché l'option de partie « Fair Wonders & Great People (BGE) ».

**État : codé pour Windows (1.0.12.58, 1.0.12.74 et Epic 1.0.12.54), et pour macOS
([`priorites_mac`](../../proxy/src/priorites_mac.rs), Civ6 1.4.6, arm64 et x86_64). Rien n'a encore été essayé
en partie.**

## Règles retenues

- **Merveille mondiale** : au plus gros excédent, soit la progression après la production du tour, moins le
  coût. Les perdants gardent le traitement du jeu : 50 % rendus, production du tour à l'élément suivant.
- **Personnage illustre** : proposé à l'humain qui a le plus de points.
- **Victoire culturelle** : la défense (culture, touristes domestiques) et l'attaque (tourisme, touristes en
  visite) de tous d'abord, IA comprises, puis un seul test. Plusieurs attaquants la remplissent : la plus grande
  marge, mesurée sur leur défenseur le plus proche.
- **Égalité parfaite** : plus petit identifiant de joueur, donc l'ordre du salon.
- **IA** : hors comparaison pour les merveilles et les personnages. Elles jouent avant les humains, comme d'origine.
- **Hors du passage de tour** (récolte, achat, personnage utilisé) : premier arrivé, premier servi, comme
  d'origine.

## Activation

Option de partie `BGD_PRIORITES_TOUR`, « Fair Wonders & Great People (BGE) », **décochée par défaut**, une seule
pour les trois règles, choisie par l'hôte avant le lancement et figée ensuite. La règle ne s'applique que si elle
est cochée **et** que les correctifs POL sont actifs. Jamais en solo, en hotseat ni en PlayByCloud.

L'état est posé à l'écran de chargement, d'après la configuration de la partie
([`chargement.lua`](../../startup_proxy/src/chargement.lua)), et lu au début du tour de chaque humain. Dans les
journaux Windows relevés, cet écran précède de 6 s au moins le traitement des messages mis en attente pendant le
chargement, donc tout passage de tour : lancement, arrivée en cours, sauvegarde, rechargement de tous. Pas de
relevé sous macOS.

## Documents

- [merveilles.md](merveilles.md) : ordre des tours, production, perdants, appels différés.
- [personnages.md](personnages.md) : désignation du réclamant, réservation provisoire.
- [epic.md](epic.md) : adresses et octets de la 1.0.12.54.
- [macos.md](macos.md) : équivalents arm64 et x86_64, et pourquoi le détour est sur `TurnManager`.
- [culturelle.md](culturelle.md) : ordre culture, tourisme et test de victoire, conception, adresses des trois
  versions Windows.
- [culturelle_macos.md](culturelle_macos.md) : équivalents arm64 et x86_64 de la victoire culturelle.

## Conséquences de la règle culturelle

- La victoire tombe à la fin du passage de tour. Un concert de rock décisif, joué pendant le tour, n'est jugé
  qu'après la culture de tous.
- En tours dynamiques, pendant une guerre, le test attend le dernier joueur.
- **Non couvert** : la domination culturelle (loyauté, notifications) est calculée pendant le tour de chacun et
  dépend encore de l'ordre du salon.

## Écart entre le code et l'analyse des merveilles

- Les productions « unité » et « quartier » sont calculées à l'entrée de `1800fc330`, pas au report : cette
  fonction remet à zéro `ville+0x6f0`, `+0x708` et `+0x7e0`, que lit le calcul, avant d'appeler AddProgress.
- `180049ba0` n'est pas détournée : le filet est la fin de la passe de `Game_Processor`, déjà détournée par
  `coalesce`.
- Une merveille est disputée dès qu'un autre humain vivant l'a en tête, même s'il a déjà produit : un même
  achèvement peut rendre 50 % à deux joueurs déjà passés.

## À essayer

À deux machines, option cochée : deux humains au-dessus du coût, le plus gros excédent chez le second du salon
; deux humains au-dessus du prix d'un personnage. Contrôler le gagnant, le débordement, les 50 %, les
notifications et l'absence de désynchronisation. Puis option décochée : l'ordre du salon décide, comme
d'origine. Le journal du proxy donne les excédents et les points (`turn priority:`).

**Victoire culturelle** : un attaquant premier du salon, à un ou deux touristes du seuil, contre un défenseur dont
la culture du tour suffit à repasser au-dessus. Option cochée, pas de victoire ; décochée, victoire. Puis l'attaquant
qui dépasse vraiment le seuil : victoire au même tour sur les deux machines. Contrôler aussi un salon avec IA, une
sauvegarde rechargée et une victoire d'un autre type.

**Dans le chat, avec un build de diagnostic**, chaque départage est annoncé sur chaque machine. Exemples :

```
BGE diag : merveille disputée (Grande Bibliothèque). Production en excédent : Alice +45,3 ; Bob +12,0. Va à Alice (l'ordre du salon aurait donné Bob).
BGE diag : personnage illustre disputé (Hypatie). Points : Alice 152,0 ; Bob 140,5. Proposé à Alice (même résultat que l'ordre du salon).
```

Pas de ligne si une seule ville atteint le coût, ou si un seul humain peut prendre le personnage. L'ordre du salon est
reconstitué à partir de l'ordre réel des tours. La ligne dit « incertain » quand il ne peut pas l'être : seconde merveille
du même départage, plusieurs merveilles achevables, récupération de 50 %, file de production changée entre-temps.
Pour un personnage, le calcul du jeu est refait à chaque gain de points, IA comprises : il peut ne désigner personne.

**Index** : `w` et l'individu sont les index de `GameInfo.Buildings` et de `GameInfo.GreatPersonIndividuals` **[lu]**.
`1800fd7c0` traduit un hachage en `définition+0x14`, l'index passé au calcul du coût ; `GetTimeline` (`1806dfe10`) rend
`entrée+0` dans `Individual`, que GreatPeoplePopup.lua cherche dans `GameInfo.GreatPersonIndividuals`.
