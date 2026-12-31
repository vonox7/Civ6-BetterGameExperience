//! Les décalages dont se sert `creation_sur_place`, sous Windows puis sous macOS (`selon`) : objets de
//! GameCore (Gathering Storm), instantané, gestionnaire de synchro et partie réseau de l'exe.
//!
//! Ceux de Windows se vérifient contre GameCore par `pieces_in_installed_gamecore`. Ceux de macOS (Civ6
//! Aspyr 1.4.6) sont les mêmes en arm64 et en x86_64 ; chacun est lu dans des fonctions des deux
//! architectures, dont macos_creation_sur_place_pieces.rs vérifie l'empreinte quand il s'en sert. L'écart
//! habituel est de 8 octets, l'archive du Mac étant plus longue d'autant (`archives.rs`), mais pas partout :
//! une ville est plus courte, son conteneur ne bouge pas.

use super::archives::selon;

// Joueur : le gestionnaire de ses arbres et leur conteneur, ses formations et ses opérations et leur
// conteneur, son gestionnaire de contrôle et les entrées de contrôle de celui-ci.
pub(super) const PLAYER_TREES: usize = selon(0x6a8, 0x6b0);
pub(super) const TREES_POOL: usize = selon(0x350, 0x358);
pub(super) const PLAYER_FORMATIONS: usize = selon(0x728, 0x730);
pub(super) const FORMATIONS_POOL: usize = 0x08;
pub(super) const PLAYER_OPERATIONS: usize = selon(0x680, 0x688);
pub(super) const OPERATIONS_POOL: usize = selon(0x1b8, 0x1c0);
pub(super) const PLAYER_CONTROL: usize = selon(0x6b0, 0x6b8);
pub(super) const CONTROL_ENTRIES: usize = selon(0x110, 0x118);
// Arbre : identifiant de contrôle, priorité demandée, partie contrôleur, gestionnaire du joueur.
pub(super) const TREE_CONTROL_ID: usize = selon(0x1b0, 0x1b8);
pub(super) const TREE_PRIORITY: usize = selon(0x1e0, 0x1e8);
pub(super) const TREE_CONTROLLER: usize = selon(0x218, 0x220);
pub(super) const TREE_MANAGER: usize = selon(0x228, 0x230);
// Entrée de contrôle : identifiant, deux priorités, contrôleur.
pub(super) const ENTRY_ID: usize = 0x00;
pub(super) const ENTRY_PRIORITIES: [usize; 2] = [0x04, 0x08];
pub(super) const ENTRY_CONTROLLER: usize = 0x10;
// Opération : joueur, définitions d'équipes et leur nombre, équipes et leur nombre, arbre.
pub(super) const OP_PLAYER: usize = selon(0x90, 0x98);
pub(super) const OP_DEFS: usize = selon(0xf0, 0xf8);
pub(super) const OP_DEF_COUNT: usize = selon(0x100, 0x108);
pub(super) const OP_DEF_SIZE: usize = 0x30;
pub(super) const OP_TEAMS: usize = selon(0x150, 0x158);
pub(super) const OP_TEAM_COUNT: usize = selon(0x160, 0x168);
pub(super) const OP_TEAM_SIZE: usize = 0x118;
pub(super) const OP_TREE: usize = selon(0x2f8, 0x300);
// Unités d'un joueur, leur conteneur ; unité : son archive, les données de son type, son type.
pub(super) const PLAYER_UNITS: usize = selon(0x6c8, 0x6d0);
pub(super) const UNITS_POOL: usize = selon(0x98, 0xa0);
pub(super) const UNIT_ARCHIVE: usize = 0x08;
pub(super) const UNIT_TYPE_DATA: usize = selon(0x98, 0xa0);
pub(super) const UNIT_TYPE_INDEX: usize = selon(0xc8, 0xd0);
// Unité : son numéro, sa formation ; formation : son numéro, sa liste d'unités (`m_kUnitIDList`) et leur
// nombre.
pub(super) const UNIT_ID: usize = selon(0xb0, 0xb8);
pub(super) const UNIT_FORMATION: usize = selon(0xbb8, 0xbc0);
pub(super) const FORMATION_ID: usize = selon(0xa8, 0xb0);
pub(super) const FORMATION_UNITS: usize = selon(0x228, 0x230);
pub(super) const FORMATION_UNIT_LIST: usize = FORMATION_UNITS + VAR_VALUE + 0x20;
pub(super) const FORMATION_UNIT_COUNT: usize = FORMATION_UNITS + VAR_VALUE + 0x30;
// Quartiers et villes d'un joueur ; quartier : son lieu, sa ville, « affiché sans sa ville » ; lieu : son
// propriétaire.
pub(super) const PLAYER_DISTRICTS: usize = selon(0x6e8, 0x6f0);
pub(super) const DISTRICTS_POOL: usize = selon(0x98, 0xa0);
pub(super) const PLAYER_CITIES: usize = selon(0x6d0, 0x6d8);
pub(super) const CITIES_POOL: usize = selon(0x98, 0xa0);
// Ville : son archive, son numéro, son joueur, son `AI::CityBuild`, les numéros et le nombre de ses
// quartiers.
pub(super) const CITY_ARCHIVE: usize = 0x08;
pub(super) const CITY_ID: usize = selon(0xa8, 0xb0);
pub(super) const CITY_PLAYER: usize = selon(0xd8, 0xe0);
pub(super) const CITY_CITYBUILD: usize = selon(0x1948, 0x1958);
/// Taille d'une ville : son conteneur en alloue huit d'un bloc de `0xcc80` octets (`180263db0`), de
/// `0xcc40` sous macOS.
pub(super) const CITY_TAILLE: usize = selon(0x1990, 0x1988);
pub(super) const CITY_DISTRICT_IDS: usize = selon(0xb60, 0xb68);
pub(super) const CITY_DISTRICT_COUNT: usize = selon(0xb70, 0xb78);
// `AI::CityBuild` d'un joueur, leur conteneur (l'archive est au début de l'objet) ; sa ville, son
// numéro, son joueur ; l'octet que le chargement d'une partie met à 1.
pub(super) const PLAYER_CITYBUILDS: usize = selon(0x650, 0x658);
pub(super) const CITYBUILDS_POOL: usize = 0x60;
pub(super) const CITYBUILD_CITY: usize = selon(0x90, 0x98);
pub(super) const CITYBUILD_CITY_ID: usize = selon(0xa8, 0xb0);
pub(super) const CITYBUILD_PLAYER: usize = selon(0xc0, 0xc8);
pub(super) const CITYBUILD_ID: usize = selon(0x138, 0x140);
pub(super) const CITYBUILD_LOADED_FLAG: usize = selon(0x4c0, 0x4c8);
pub(super) const DISTRICT_PLACE: usize = selon(0xc0, 0xc8);
pub(super) const DISTRICT_CITY: usize = selon(0xd8, 0xe0);
pub(super) const DISTRICT_TYPE: usize = selon(0xf0, 0xf8);
pub(super) const DISTRICT_NO_CITY: usize = selon(0x3f8, 0x400);
// Tables virtuelles de la carte (un lieu) et d'un lieu (ses données). La carte du Mac a plus d'entrées
// avant celle-là : l'ordre des surcharges n'y est pas celui de Windows.
pub(super) const MAP_PLOT: usize = selon(0x50, 0x78);
pub(super) const PLOT_DATA: usize = selon(0x30, 0x38);
pub(super) const PLOT_OWNER: usize = 0x1c;
// Bâtiments d'une ville : pour chaque type, son lieu (`i16`, -1 s'il n'y est pas) ; leur nombre. Carte : sa
// largeur. Lieu : sa merveille, finie ou en chantier (`i16`, -1 sans merveille).
pub(super) const CITY_BUILDING_PLOTS: usize = selon(0xcb8, 0xcc0);
pub(super) const CITY_BUILDING_COUNT: usize = selon(0xcc8, 0xcd0);
pub(super) const MAP_WIDTH: usize = 0x28;
pub(super) const PLOT_WONDER: usize = 0x1e;
// Ce que voit un joueur : largeur de la carte, nombre d'unités qui voient chaque lieu (liste : nombre,
// `i16`), lieux découverts (un octet chacun).
pub(super) const VIEW_WIDTH: usize = selon(0xc8, 0xd0);
pub(super) const VIEW_COUNTS: usize = selon(0x120, 0x128);
pub(super) const VIEW_COUNTS_LEN: usize = 0x08;
pub(super) const VIEW_COUNTS_LIST: usize = 0x10;
pub(super) const VIEW_REVEALED: usize = selon(0x138, 0x140);
/// Gestionnaire des modificateurs : prochain numéro, enregistré avec la partie hors de toute archive.
pub(super) const MODIFIER_COUNTER: usize = selon(0xb0, 0xc8);
// Réseau des tronçons d'une partie : dans l'instance de la partie (une par `0x120` octets), son
// prochain numéro, hors de toute archive lui aussi (`ROUTE_CREATE`, `ROUTE_NUMBER`).
pub(super) const ROUTE_INSTANCE_SIZE: usize = 0x120;
pub(super) const ROUTE_NETWORK: usize = selon(0xc0, 0xc8);
pub(super) const ROUTE_COUNTER: usize = selon(0xa0, 0xa8);
/// Variable d'archive : sa valeur.
pub(super) const VAR_VALUE: usize = 0x10;
// Conteneur à places : morceaux de huit places, compteur de numéros ; place {objet, suivante, précédente}.
pub(super) const POOL_CHUNKS: usize = 0x00;
pub(super) const POOL_CHUNKS_END: usize = 0x08;
pub(super) const POOL_SERIAL: usize = 0x28;
pub(super) const SLOT_SIZE: usize = 0x18;

// Gestionnaire de contrôle d'un joueur : ses contrats et leur nombre.
pub(super) const CONTROL_CONTRACTS: usize = selon(0x170, 0x178);
pub(super) const CONTROL_CONTRACT_COUNT: usize = selon(0x180, 0x188);
// Contrat : son archive, son numéro, son joueur, le nombre de ses références ; son destructeur qui rend
// sa mémoire, dans sa table virtuelle (Windows : le seul, avec 1 en argument ; macOS : le second, qui n'en
// prend pas).
pub(super) const CONTRACT_ARCHIVE: usize = 0x08;
pub(super) const CONTRACT_ID: usize = selon(0x110, 0x118);
pub(super) const CONTRACT_OWNER: usize = selon(0x140, 0x148);
pub(super) const CONTRACT_REFS: usize = selon(0x160, 0x168);
pub(super) const CONTRACT_DELETE: usize = selon(0x00, 0x08);
// Liste de poignées de contrats : nombre (dans la valeur de sa variable). Poignée : contrat (ni écrit ni
// lu, relié au chargement), joueur, numéro.
pub(super) const HANDLES_COUNT: usize = 0x10;
pub(super) const HANDLE_SIZE: usize = 0x10;
pub(super) const HANDLE_PLAYER: usize = 0x08;
pub(super) const HANDLE_ID: usize = 0x0c;
// Contrats d'un arbre (`m_managedContracts`), d'un `AI::CityBuild` (`m_managedWorkingContract`, seul, et
// `m_managedContracts`) : les décalages de `TREE_CONTRACTS` et `CITYBUILD_CONTRACTS`.
pub(super) const TREE_CONTRACT_LIST: usize = selon(0x378, 0x380);
pub(super) const CITYBUILD_WORKING_CONTRACT: usize = selon(0x140, 0x148);
pub(super) const CITYBUILD_CONTRACT_LIST: usize = selon(0x160, 0x168);
// Partie : ses compteurs (celui des contrats y est une variable) ; ses IA religieuses {début, fin} (voir
// `PLAYER_AI_LOADED`).
pub(super) const GAME_FACTORIES: usize = selon(0x250, 0x258);
pub(super) const CONTRACT_COUNTER: usize = selon(0x168, 0x170);
pub(super) const GAME_RELIGION: usize = selon(0x250, 0x258);
pub(super) const RELIGION_AIS: usize = selon(0x3e0, 0x408);

// Fabrique d'archives : table ; nœud : création, destruction, nom, suivant.
pub(super) const FACTORY_TABLE: usize = 0x10;
pub(super) const FACTORY_CREATE: usize = 0x08;
pub(super) const FACTORY_DESTROY: usize = 0x10;
pub(super) const FACTORY_NAME: usize = 0x18;
pub(super) const FACTORY_NAME_END: usize = 0x20;
pub(super) const FACTORY_NEXT: usize = 0x38;

/// Entrée « est l'hôte » de la table virtuelle de la partie réseau.
pub(super) const NET_IS_HOST: usize = selon(0x1c0, 0x1c8);
/// Gestionnaire de synchro : le numéro de sa partie réseau.
#[cfg(windows)]
pub(super) const MGR_SESSION: usize = 0x08;
/// Gestionnaire : instantané complet demandé (lu par la décision du gestionnaire, remis à 0 par la demande).
pub(super) const MGR_FULL: usize = 0x3d;
/// Place réservée au flux du jeu, qui tient en 0x30 octets.
pub(super) const FLUX_SIZE: usize = 0x100;
/// Une taille ou une position dans le flux du jeu.
#[cfg(windows)]
pub(super) type TailleFlux = u32;
#[cfg(target_os = "macos")]
pub(super) type TailleFlux = usize;

// Instantané : deltas et données de création (nœud {clé, octets, …, taille, suivant}), archives absentes
// chez l'hôte (nœud {clé, …, suivant}), drapeaux des essais du jeu.
pub(super) const SNAP_DELTAS: usize = selon(0x40, 0x48);
pub(super) const SNAP_DELETES: usize = selon(0x68, 0x70);
pub(super) const SNAP_CREATES: usize = selon(0x90, 0x98);
/// Nombres d'archives par liste (deltas, absentes chez l'hôte, à créer), lus par la ligne du journal.
pub(super) const SNAP_COUNTS: [usize; 3] = [selon(0x4c, 0x54), selon(0x74, 0x7c), selon(0x9c, 0xa4)];
pub(super) const SNAP_NEXT: usize = 0x20;
pub(super) const SNAP_DATA: usize = 0x08;
pub(super) const SNAP_DATA_SIZE: usize = 0x18;
pub(super) const SNAP_UNIT_TEST: usize = selon(0x128, 0x130);
pub(super) const SNAP_TEST_SYNC: usize = selon(0x129, 0x131);

// Événements de GameCore (l'empreinte de leur nom), les mêmes sous macOS. Quartier retiré de la carte ;
// bâtiment ajouté, retiré, changé parce que sa ville est prise, vu (type dans les bits hauts) ; unité retirée
// de la carte. Genre d'une ville et d'une unité dans leur clé.
pub(super) const DISTRICT_REMOVED: usize = 0xfdf1_2323;
pub(super) const BUILDING_ADDED: usize = 0x07c8_3dae;
pub(super) const BUILDING_REMOVED: usize = 0xe074_eef4;
pub(super) const BUILDING_CAPTURED: usize = 0x79f8_c073_e660_12a7;
pub(super) const BUILDING_SEEN: usize = 0x037a_1bee;
pub(super) const CITY_KEY: u64 = 2;
pub(super) const UNIT_REMOVED: usize = 0xd8ad_fd71;
pub(super) const UNIT_KEY: u64 = 1;
