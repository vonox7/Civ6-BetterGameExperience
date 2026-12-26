# Transport EOS : pings, gros morceaux, relink

Analyse du 2026-12-20, sur les exe Epic 1.0.12.54 (`CivilizationVI_DX12.exe`, `CivilizationVI.exe`)
et `EOSSDK-Win64-Shipping.dll` (EOS SDK 1.10.1-14934259) de `binaires_jeu/1.0.12.54`, comparés aux
exe Steam 1.0.12.58 et 1.0.12.74. Outils : Python + capstone (table `.pdata`, appariement de
fonctions à déplacements relatifs masqués).

Quatre fonctionnalités du proxy s'appuient sur le transport Steam (`FSteamTransportThread`,
`NetIntroductionSteam`, SteamID), absent de l'exe Epic. Pour chacune : ce que fait le transport EOS
(`FNetEOSTransportThread`, `CivTech\Libs\FireWire\EOS`), et ce qui a été fait.

**Le transport EOS est le même code dans les six exe.** Les exe Steam l'ont aussi, pour le
crossplay. Sa fonction de réception (`1407e7bd0` en DX12 .54, `14081bff0` en DX12 .58) a la même
taille (0x1424) et les mêmes chaînes. Ce qui suit vaut donc aussi pour les parties crossplay des
exe Steam.

| Fonctionnalité | Verdict |
|---|---|
| `pings` (pings figés à 0 ms) | même défaut sous EOS ; **corrigé** dans les six exe (`pings.rs`) |
| tampon de réception de `debit_steam` | **pas nécessaire** : 2 048 octets, plus que le maximum d'un paquet EOS |
| morceaux de 16 Ko | **impossible sur EOS** : le SDK refuse tout paquet de plus de 1 170 octets |
| `relink` | chemin EOS trouvé, adresses .54 relevées et vérifiées ; **pas codé** : ne se valide qu'à 3 Epic ou plus |

## 1. Pings à 0 ms : même défaut, corrigé

Le tour de mesure du transport EOS (dans la fonction de réception, après la lecture des paquets,
`1407e8f3d`…`1407e9115` en DX12 .54) est celui du transport Steam :

- toutes les 5 s (`[r12+114h]` modulo `[r12+118h]`), il remet à zéro le début du tour
  (`[r12+0D8h]`, appel `140085960`) et passe sur chaque connexion ;
- `cmp qword [rdi+30h],0 ; jnz` (`1407e903a`) : si une réponse est attendue, pas de nouvelle
  demande (`'S',' '` au lieu de `'S','P'`), et le ping écrit (`[rdi+28h]`) est le temps écoulé
  depuis le début du tour qui vient d'être remis à zéro : 0 ms. La vérification des 10 s
  (`cmp ecx,2710h`) n'est jamais atteinte ;
- l'autre machine ignore une demande d'un joueur sans connexion enregistrée : chaîne « Received an
  EOS transport ping request from player %s without a registered connection » (`1410065a0`).

Une seule demande perdue fige donc le lien à 0 ms, comme sous Steam. Même correctif : le `jnz`
devient deux `nop`. Octets vérifiés (`48 83 7F 30 00 75 1A 41 B6 50 B2 01 33 C9 44 88 74 24 51 E8`),
uniques dans chaque exe :

| Exe | Site |
|---|---|
| DX12 1.0.12.74 | `14082387a` |
| DX11 1.0.12.74 | `1408222ca` |
| DX12 1.0.12.58 | `14081d45a` |
| DX11 1.0.12.58 | `14081cfaa` |
| DX12 1.0.12.54 | `1407e903a` |
| DX11 1.0.12.54 | `1407e65ba` |

`pings.rs` pose maintenant les deux correctifs indépendamment : transport Steam (exe Steam) et
transport EOS (les six exe), même réglage `resend_pings`. Test `bytes_in_exes` : chaque adresse sur
son exe et aucun autre, octets uniques. **À voir en jeu** : le ping affiché d'une partie Epic se
met à jour après une demande perdue (journal du jeu : plus de « 0 ms » durable).

## 2. Tampon de réception : pas nécessaire

`EOS_P2P_ReceivePacket` est appelé avec `MaxDataSizeBytes = 0x800` (`mov dword [rbp+0C0h],800h`,
`1407e7d0b` en DX12 .54) et un tampon sur la pile (`[rbp+1330h]`, 0x800 octets jusqu'à
`[rbp+1B30h]`). Comme le SDK n'envoie jamais plus de 1 170 octets (point 3), ce tampon suffit
toujours : il n'y a rien à agrandir.

## 3. Morceaux de 16 Ko : impossibles sur le transport EOS

**Preuve dans le SDK.** Dans `EOS_P2P_SendPacket` (`EOSSDK-Win64-Shipping.dll`, `180271625`) :

```
mov ecx,[r12]          ; ApiVersion des options
mov eax,4B0h
cmp ecx,1
mov ebx,492h           ; 1 170
cmove ebx,eax          ; 1 200 pour l'ApiVersion 1
mov eax,[r12+24h]      ; DataLengthBytes
cmp eax,ebx
jbe ...                ; sinon : journal « Attempted to send a packet that was too large.
                       ;   PacketSize=[%d/%d] », retour 0x16 (EOS_LimitExceeded)
```

L'exe appelle `EOS_P2P_SendPacket` (`1407e97e0`, seule référence, dans `1407e96f0`) avec
`ApiVersion = 2` (`mov dword [rbp-28h],2`), `DataLengthBytes` en `+24h` (`[rbp-4]`), fiabilité
`ReliableOrdered`. Plafond : **1 170 octets par paquet**. L'exe ne découpe pas : la taille du
morceau est passée telle quelle, et un échec est seulement journalisé (« TransportThread
SendP2PMessage failed »). Un paquet de données est le morceau précédé d'un octet `'F'` (réception :
`cmp cl,46h`) : 1 166 + 1 = 1 167, la taille du jeu (`0x48E`) est choisie pour tenir sous ce
plafond.

Des morceaux plus gros ne passeraient qu'avec un découpage sous le transport (envoi en paquets
de 1 170 octets, réassemblage à la réception), c'est-à-dire réécrire l'envoi et la réception
fiables d'EOS : le gain attendu (moins de messages par sauvegarde) ne le justifie pas, et rien ne
dit que le SDK EOS limite en messages plutôt qu'en octets.

Conséquences :

- **Epic** : les morceaux restent ceux du jeu. La table de `debit_steam` a une entrée .54 sans
  tampon de réception (branche `reverse/epic-exe`, 26e6b08) : rien n'est écrit, c'est le bon
  comportement. Ne jamais lui ajouter de tampon ni passer la globale au-dessus de 1 166 sur la .54.
  Effet de bord : `BUFFER_OK` reste faux, la version annoncée finit par `-t0`. Toutes les machines
  Epic annoncent la même chose, le verdict de l'hôte reste positif entre elles.
- **Crossplay des exe Steam** : la globale de taille est commune aux deux transports. Les gros
  morceaux ne passent que si `partie.lua` donne une liste de SteamID (`^%d+$`) égaux à l'identité
  annoncée ; un pair crossplay a un identifiant EOS (ProductUserId, 32 caractères hexadécimaux,
  supposé : pas vérifié en jeu), la liste est donc vide et la taille reste celle du jeu.
- **`Civ6Proxy_MorceauxReseau` et l'identifiant EOS** : plus rien à faire, la fonctionnalité n'a pas
  de sens sur EOS.

## 4. Relink : chemin EOS trouvé, pas codé

### Ce qui change sous EOS

Sous Steam, `relink.rs` entre par `NetIntroductionSteam` et `NetPeerInfoSteam`. L'exe Epic (et le
crossplay des exe Steam) a leurs équivalents `NetIntroductionEOS` et `NetPeerInfoEOS`, avec des
gestionnaires de même structure (comparés en .58, où les deux existent) :

| | Steam (.58 DX12) | EOS (.54 DX12) |
|---|---|---|
| gestionnaire d'introduction | `14084b090` | `1408153e0` |
| « paire relayée ? » | `1408491d0` | `140813440` |
| gestionnaire réseau lu en | `+0x52` (`14238ddf8`) | `+0x45` (`142343470`) |
| connexion (gestionnaire + 0x88) | `140831780` | `1407fcea0` |
| tête de file / retrait | `140846e00` / `140846e60` | `140811180` / `1408111d0` |
| identifiant posé sur la connexion | `1408484b0(conn, steamID u64 en msg+0x3c, 0)` | `140812770(conn, PUID, 0)` |
| `CreateNetPlayer` | `14080d8c0(…, msg+0x48)` | `1407dd040(…, msg+0x60)` |

Différences de fond :

- **Identifiant du pair** : `NetIntroductionEOS` et `NetPeerInfoEOS` portent une `std::string` MSVC
  en `msg+0x40` (pointeur ou texte court, taille en `+0x50`, capacité en `+0x58`), le
  ProductUserId en texte. Les gestionnaires la copient (`1401a52f0`) puis la convertissent par
  `EOS_ProductUserId_FromString` (import `140f61220`, appelé par le relais `1407c47a0`).
- **Pose sur la connexion** (`140812770`) : `if (!EOS_ProductUserId_IsValid(conn+0x78) || force)
  conn+0x78 = puid`. Même rôle et même début (12 octets de `PROLOGUES`) que la fonction Steam.
- **Connexion en attente** : `NetPeerInfoEOS` (`140815600`) convertit l'identifiant, vérifie
  `EOS_ProductUserId_IsValid`, puis ajoute la connexion en attente par `140814900(file, joueur, 0,
  puid, …)`.
- **Sessions** : une seule table virtuelle de session dans l'exe Epic (EOS), au lieu de deux
  (Steam et EOS). `relink.rs` en accroche deux (`sessions: [u64; 2]`) : à ramener à une liste.

Le reste (relais de l'hôte, table connexion → joueur, `ConnectionClosed`, `disconnect`, envoi par
la session, file des connexions en attente, `NetRelay`, messages répétés) est commun et identique :
mêmes octets que ceux que `relink.rs` vérifie.

### Adresses relevées (vérifiées sur les fichiers)

Toutes les fonctions ci-dessous ont les octets de `PROLOGUES`, `CLOSED_BYTES`, `DISCONNECT_BYTES`
(et sa fin en `+0x6a`), `RELAY_INSERT_BYTES`, `RELAY_PUSH_BYTES`, `MAP_ERASE_BYTES` ; les entrées
`+0xa8`, `+0x2b8` et les accesseurs `+0x268`/`+0x270`/`+0x288` de la table de session ont
`SEND_BYTES`, `LEAVING_BYTES` et `GETTERS`. Tables virtuelles : chaque entrée appariée à celle de la
.58 (ou, en DX11, à celle de la DX12 .54) à déplacements masqués.

| Champ de `Exe` | DX12 1.0.12.54 | DX11 1.0.12.54 |
|---|---|---|
| `intro` (`NetIntroductionEOS`) | `141009ea8` : `1408151b0, 140815260, 140815790, 1408157e0, 1408153e0` | `140ffa908` : `1407d5670, 140812880, 1407d8700, 140812db0, 140812a00` |
| `peer_info` (`NetPeerInfoEOS`) | `141009e80` : `1408151b0, 140815320, 140815790, 1408157e0, 140815600` | `140ffa8e0` : `1407d5670, 140812940, 1407d8700, 140812db0, 140812c20` |
| `relay` (`NetRelay`) | `1410045d0` : `1407d8340, 1407d9670, 1407db550, 1407dbde0, 1407dacc0` | `140ff5030` : `1407d5880, 1407d69b0, 1407d88c0, 1407d2790, 1407d8000` |
| `repeated` (`NetRegister`) | `141004620` : `1407d8520, 1407d9610, 1407db520, 1407dbdb0, 1407da990` | `140ff5080` : `1407d5830, 1407d6950, 1407d8890, 1407d91e0, 1407d7cd0` |
| `repeated` (`NetAppRegister`) | `141004648` : `1407d8340, 1407d91e0, 1407db240, 1407dc020, 1407d98b0` | `140ff50a8` : `1407d5880, 1407d6520, 1407d89c0, 1407d9390, 1407d6bf0` |
| `repeated` (`NetSnapshotProcessed`) | `1410046c0` : `1407d8340, 1407d9740, 1407db240, 1407dc020, 1407db080` | `140ff5120` : `1407d5880, 1407d6a80, 1407d89c0, 1407d9390, 1407d83c0` |
| `net_manager` / lu en | `142343470` / `0x45` | `14230bdf0` / `0x45` |
| `queue_front` | `140811180` | `14080e690` |
| `queue_pop` | `1408111d0` | `14080e6e0` |
| `connection` | `1407fcea0` | `1407fa620` |
| `connection_set_steam` (ici : PUID) | `140812770` | `14080fc80` |
| `player_find` | `1407dd8c0` | `1407dac30` |
| `map_slot` | `1407dc930` | `1407d9d10` |
| `relay_erase` | `140813490` | `1408109a0` |
| `relay_contains` | `140812ea0` | `1408103b0` |
| `closed` (`ConnectionClosed`) | `140800c00` | `1407fe1b0` |
| `sessions` (une seule) | `1410080f8` | `140ff8b58` |
| `disconnect` | `1407ff340` | `1407fc8f0` |
| `relay_insert` | `1408128f0` | `14080fe00` |
| `relay_push` | `140b08e40` (copie identique en `140227fe0`) | `140afa130` (copie en `140226260`) |
| `map_erase` | `1407de410` | `1407db780` |
| `EOS_ProductUserId_FromString` / `_IsValid` (IAT) | `140f61220` / `140f61210` | `140f52220` / `140f52210` |

L'appariement de `NetAppRegister` s'appuie sur ses entrées 0 à 3 et sur sa place entre les deux
autres (la fonction de traitement est découpée autrement dans `.pdata`). `RELAY_TYPE` (0x4b5) et la
taille de `NetRelay` (0x40) n'ont pas été relus dans la fabrique de la .54.

### Pourquoi pas de code

Le portage est mécanique, mais il touche les deux moitiés de `relink.rs` qui agissent en partie sans
que personne le demande (`ConnectionClosed` détourné garde un joueur au lieu de le laisser partir) :
une erreur de champ fait exclure des joueurs ou planter une partie Epic. Rien ne se vérifie hors
d'une partie Epic à trois machines au moins (paire relayée par l'hôte, puis lien perdu). Sous
Steam, ce module a demandé plusieurs essais en jeu.

### Plan

1. `Exe` : un champ `transport` (`Steam`, `Eos`) ; `sessions` en tranche (une ou deux tables).
   Entrées .54 DX12 et DX11 ci-dessus ; `fingerprint` nomme les vtables selon le transport.
2. Introduction (`relink`) : sous EOS, lire la `std::string` de `msg+0x40`, la convertir par
   `EOS_ProductUserId_FromString` (relais de l'exe, ou `GetProcAddress` sur `EOSSDK-Win64-Shipping`),
   puis `set_id(conn, puid, 0)`.
3. `start(partner, id)` : sous EOS, fabriquer un `NetPeerInfoEOS` dont `msg+0x40` est une
   `std::string` longue qui pointe sur un tampon du proxy (taille 32, capacité ≥ 16 : le
   gestionnaire copie, ne libère pas la source). Taille du message : 0x80 suffit (lus : `+0x38`,
   `+0x40`…`+0x60`).
4. `lua_start` : accepter un identifiant hexadécimal sous EOS ; `partie.lua` : ne plus exiger
   `^%d+$` quand l'exe est Epic (ou demander au proxy le format attendu).
5. Vérifier en jeu ce que rend `PlayerConfiguration:GetNetworkIdentifer()` sur Epic (ProductUserId
   attendu) : sans cela, aucune tentative ne part.
6. Tests : table .54 sur les deux exe, aucune autre entrée sur eux ; puis essai à trois Epic :
   paire relayée à l'arrivée (`relink_test`), relink au départ de tour, lien coupé (`relink_drop`).

En attendant, sur Epic, `relink` ne se pose pas (aucune table ne correspond à l'exe, journal
« re-link not installed ») et `partie.lua` ne lance aucune tentative : comportement de Civ6.
