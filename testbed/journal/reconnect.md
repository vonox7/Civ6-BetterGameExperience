# Reconnect: a match survives a changed network address

Branch `testbed-reconnect`, worktree `.worktrees/reconnect`, from `testbed-congress` aa57698. Task: study, proposal, then the fix (version 1, built).
Cause of the task: run 1227-190156 (wired adapter unplugged during a LAN match, it hung for good).

## Now

**Paused on 2026-12-27 (the user wants fewer topics at once). Nothing runs, nothing waits, nothing is pushed.**

- **All five cases heal in the game** (run 1227-210102, build `reconnect-6`, 2 games on this Mac): client 3 s, host 3 s, one 4 s, host_keep 3 s, client_keep 3 s, and 1 to 2 s for each normal turn between them. Baseline hangs (1227-201429).
- **A player without the fix is no worse off than today** (1227-205123-net_move, b on baseline): client and host stuck, 26 s after the old address is back, the same as baseline. The player with the fix gets the message.
- Nothing fails in the last build. **Not run: 20 plain turns with the option on.** The run was stopped while it waited for the lock.
- Code: branch `testbed-reconnect-fix`, one commit 9b0c841 on 5a2fe5d, worktree `.worktrees/reconnect-fix`. Harness and this journal: `testbed-reconnect`, worktree `.worktrees/reconnect`.
- Build: `builds/reconnect-6` (arm64 only). `reconnect-1` to `-5` are older and faulty, they can go.

**Next command**, in `.worktrees/reconnect` (it waits for the lock itself; look for `result: play: ok`, no desync, no line "new address" in between):

    python3 testbed/tools/net_move.py play build=reconnect-6 limit=900

**To build again:** `testbed/tools/build.sh` builds the worktree it lies in, and the product branch has no `testbed/`. Run a copy with `R=` set to `.worktrees/reconnect-fix`, then write `VERSION` into the build.
Tests: `cargo test --release --target aarch64-apple-darwin` in `startup_proxy` (169 pass), with the PATH of `build.sh`.

### Open points, in this order

1. The 20 plain turns above.
2. Three games: the match heals pair by pair by design, never played. Also a player who joins after a move, who is told the old address by the host.
3. A move while a save is being sent (join, reload of everyone). Not played.
4. Two real machines, a real change of adapter. All runs were on one Mac with the switch, where 127.0.0.1 is a second way that two machines do not have.
5. Two players who move at the same moment: message only, by decision (no broadcast in version 1).
6. The log says "takes our new address" also on the side that did not move, when both games are on one Mac. Only the log and sometimes the name in the message; a guess that two machines never show it.
7. Before a pull request: x86_64 is only checked by the compiler, not run. The notice of the crate `hmac-sha256` (ISC) next to the binaries. `startup_proxy/tests/test_partie.lua` passes only with an older Lua: 5.5 refuses line 218 of
   `partie.lua`, which is older than this work; with that loop variable renamed in a copy everything passes.

### Windows

**Not run.** The code is there (`reseau.rs`: `WSASendTo`, `WSARecvFrom`, only own `WSAECONNRESET` hidden), `cargo check --tests --target x86_64-pc-windows-gnu` is clean. Needed on a machine with the exes of 1.0.12.54, .58 and .74:
`cargo test imports_in_the_exes`, then a LAN match with a change of network. If the imports are missing, nothing is installed and one line in the log says so.

## What the game does (read in the code)

Addresses: arm64 exe of 1.0.12.54, as `tools/dis.sh exe` takes them (offsets of `sample` + 0x100000000).

| function | address |
|---|---|
| `enet_host_service`: send, then receive in a loop | `100ccb534`, only caller `100bd493c` |
| send outgoing commands, check timeouts | `100ccab44` |
| `enet_socket_receive`, `enet_socket_send` | `100cca7b8`, `100cca6a4` (one caller each: `100ccb67c`, `100ccb1e8`) |
| `enet_host_create`, `enet_host_connect` | `100cc8dcc`, `100cc8fec` |

- **Peer** (0x190 bytes, the same on Windows): +0x0c session ID, +0x10 address, +0x14 port, +0x20 state, +0x54 last receipt, +0x58 next timeout, +0x5c oldest unanswered packet,
  +0xc8 list of sent reliable commands (+0x14 sent at, +0x18 its timeout).
- **Receiving** (`100ccb700`): the packet names the peer by its number; it is dropped without a word if the **IP address** or the session ID differ from the peer's. Then address **and port** are taken over from the packet.
  So a changed port already heals by itself, a changed IP address never does.
- **The session ID is no protection**: `100cc8fec` takes it from `rand()` (`10024e25c`), 15 bits. The IDs in all our logs are below 32768. At most 32768 packets find it.
- **Nobody is ever dropped.** The limits of 40 s and 120 s are there (`100ccb0ac`), but only used if the byte `10d413658` is set, and nothing in the exe writes it (the only access is the read at `100ccb084`). The run agrees: at
  19:04:26 the packet was 71 s old and past both conditions of the 40 s limit, and no disconnect followed. The same in the old Windows exe (byte `14fc0107c`, read once, never written).
- The wait before each repeat doubles without a limit (280 ms ... 35.8 s, 71.7 s), so even a link that works again is noticed late, up to as long as it was down.
- Every pair of players has its own link (3 players: 3 links), all over one socket bound to `*`. Above ENet a link is known by its session ID, never by its address.
- **Internet matches do not use ENet.** They use Steam's P2P (`SteamNetworking005`, macOS 006), addressed by Steam ID; Epic uses EOS P2P. ENet is for LAN matches (also over a VPN).
  Steam: sends a keepalive, drops a link after **20 s** without a packet (`100c23234`, `Time out on connection to`), then the player has left, or the host is gone. No silent hang.

## Which cases hang (LAN match)

A moves, B stays. "Arrives": the packet gets there; "taken": the game accepts it.

| case | A to B | B to A | today |
|---|---|---|---|
| a client or the host moves (two machines) | arrives, not taken | goes to the dead address | hangs for good |
| second adapter takes over, the old address still works | arrives, not taken | **arrives and is taken** | half dead: B's orders reach A, A's never reach B. Hangs |
| two adapters lost, or both players move at once | dead address | dead address | hangs, nobody can know the other |
| all games on one Mac (testbed only) | dead address | dead address | hangs, 1227-190156 |
| only the port changes (router) | taken | follows | heals, by the code |

**Turn 59 of the player's own match** (sync.md) was a LAN match over ENet (`ServerType: 1`, "Forced ENet connection closed"). The host warned about unanswered packets while the client's orders still arrived. That is exactly the
second row, with the host's Mac on cable and Wi-Fi in the same network. A guess: it fits, no log of that hour proves the change of adapter. "Rejoin helps" is seen there: link closed 14:36:00, new one 14:36:10.

## Proposal (built with changes, see "Built" below)

### Where: at the socket, not inside ENet

A translation of addresses between the game and its socket. ENet goes on seeing the old address; BGE sends to the new one and shows arriving packets under the old one. The test switch works the same way.

- macOS: the exe's imports `_sendto` and `_recvfrom`, with `macho::hook_import`, as `_dlopen` today. Windows: `WSASendTo` and `WSARecvFrom` in the import table. In the exe 1.0.3.31 each has one caller, ENet.
- So no address in the exe, no layout of a structure, nothing per version or per CPU. The rule is one shared file without system calls, tested offline.
- Rejected: changing the comparison at `100ccb738` (one instruction). It would be enough for "A moves, B stays", but the session ID is the only check left, needs a site per version, and does nothing for one Mac or the slow repeats.

### The rule (`reseau_regle.rs`)

1. **Links.** Learned from the packets of ENet: session ID (first 4 bytes), address, last receipt, last sending.
2. **Token.** When a link is new and healthy, both sides send 32 random bytes from the system to the known address, in a datagram of BGE. Key of the link = SHA-256 of both and the session ID. Accepted once per link and only from
   its known address. A player without BGE ignores such a datagram: its peer number (0x7ffe) does not exist, `100ccb704` drops it.
3. **After 3 s of silence** (ENet sends something every 0.5 s, also while the game loads, as it has its own thread): once a second "I am the link X", with a counter and an HMAC under the key, to the known address; to 127.0.0.1 if the
   known address was one of this machine; and as a broadcast in the local network, for two players who moved at once.
4. **Taking over.** Whoever gets a valid one from another address answers with 16 random bytes; only the right HMAC of these, from that same address, moves the link. So an old message sent again by somebody else moves nothing.
   Both sides do this on their own, so both directions heal.
5. **Then at once**: the datagrams sent during the silence are sent again (kept: the last 256 KB per link), with the time in their header moved on. ENet sorts out doubles by their number. Without this step the match would go on
   only at ENet's next repeat, after up to as long as the interruption was.
6. A link the game closes or opens anew forgets everything.

**Safety.** The key protects the place, 256 bits, never the session ID. Without the key nothing moves, also not in a mixed match. A stranger on the internet cannot guess it. Not protected: somebody who reads the
local network at the moment the match is joined (the key travels unencrypted once). That person can already read and forge every packet of the game today, so it is no worse. An exchange of public keys would close it, for more code.

### What players see

- Healed: one line in the chat, "The network address of X changed, the match goes on."
- 20 s without any packet: "Nothing has arrived from X for 20 s. If X's network has changed: X leaves to the main menu and joins the match again." If the host is the silent one, the clients are told to do that. One line per interruption.
  This needs only this player's own BGE. The name comes from the connection's player, in the table that `relink` already reads.

### Who needs BGE

| | moved player has BGE | not |
|---|---|---|
| the other has BGE | heals | as today, with the message |
| not | as today, with the message on the moved side | as today |

No effect on the simulation, so no POL rule: each pair decides alone. A match of three heals pair by pair; a player without BGE stays unreachable, and the match still waits for that one.

### Not covered

- Steam and Epic: the game drops the player after 20 s; rejoining is the way. Whether Steam's own route change takes less than 20 s is not known (guess: often, over its relays).
- The host's public address changes and the client is behind a router that lets in only known addresses: nothing arrives, so only the message. ENet over the open internet is rare (needs a VPN or an opened port).
- A player who joins **after** a move is told the old address of the moved player by the host (`NetPeerInfo`), so that link probably fails and goes through the host (`NetRelay`). To test with 3 games; a fix would be a second step.

### Windows

- No game exe of 1.0.12.x here. An old one is: 1.0.3.31, in the Mac game's own `Assets/Base/Binaries/Win64Steam`, not encrypted. Everything about Windows above was read there: same peer, same comparison (`140c0f1e8`, bytes unique in
  the DX11 and DX12 exe), same missing drop.
- **Missing:** that 1.0.12.54, .58 and .74 (DX11, DX12) still import `WSARecvFrom` and `WSASendTo`, each with ENet as only caller. A test over the import table, as the other modules have, answers it on a Windows machine with the exes.
- A trap on Windows: if a datagram reaches a closed port, the next receive fails with `WSAECONNRESET`, and the game then searches all its known addresses, with waits of 0.25 s, up to 20 times (`140c0ca8a`). BGE has to swallow that error for its
  own datagrams and pass on all others.

### Size and risk

About 350 lines of rule with SHA-256, 200 of tests, 80 for each system, 50 of Lua and texts: 750 in all, one pull request. Switch `reseau_change=off`. Risk: every packet of a LAN match passes the hook. While nothing is silent it only looks up
the link; an error in it could cut a healthy match, so any doubt passes the packet on unchanged. Matches over Steam never get there. A step before it could be the message alone (about 200 lines).

### Tests

`tools/net_move.py host`, `client`, `both`, `one`, `host_keep`, each with a fix: the turn has to end within about 5 s. Then: a player without BGE (another build in b), a forged datagram (offline test), a move while a save is being sent, three games, 20 turns
with the option on and no move, equal times. The switch does not know broadcasts yet, and "both" needs them.

## Built, and what the runs changed in the rule

Branch `testbed-reconnect-fix`, files `startup_proxy/src/reseau*.rs`, `macos_reseau.rs`, section in `startup_proxy/README.md`. Differences from the proposal, each with an offline test that fails without it:

1. **Several challenges at once.** The greeting goes to the known address and to 127.0.0.1, so two arrive together. With one place for a challenge, the second replaced the first, and its own way back was dead. Now up to 4.
2. **Same address, nothing moved.** After a cable is put back ENet still waits up to as long as the interruption was (23 s seen). Now both sides send again after every interruption, not only after a move.
3. **The address a player listens at is not always the one it speaks from.** After an earlier move a greeting over a side way counted as "heard", while the game's packets came from elsewhere and were dropped: worse than
   today. Now packets are taken from every address proven with the key, and only a greeting on the way of the game's packets counts as heard.

4. **ENet itself is quiet at the end of a long interruption**, so the link looked closed and nothing was sent again. The last sending now counts as fresh, once. Found by reading, offline test only.

SHA-256 and HMAC: crate `hmac-sha256` (ISC, no dependencies). The messages are shown on this machine only: the chat of the others may not arrive. ISC and MIT ask for their notice next to the binaries; BGE has no such file for `miniz_oxide` either.

## Runs, newest first

| run | what | result |
|---|---|---|
| 1227-210102 | build reconnect-6, all five cases | **all heal**: 3, 3, 4, 3, 3 s; normal turns between them 1.0 to 1.7 s |
| 1227-205123-net_move | reconnect-5 in a, baseline in b, `client+host` | as today: stuck for 47 s, went on 26 s after the old address was back; message shown in a |
| 1227-204238 | build reconnect-5, `client` | heals after 4 s. Then "failed: a normal turn": the harness ended b's turn before it had begun. Fixed, net_move waits for it |
| 1227-202908 | build reconnect-1, `client+host+one+host_keep` | **`one` goes on after 4 s.** client, host, host_keep hang, by faults of the rule (below); host_keep even after the old address was back (96 s) |
| 1227-201429 | baseline, 2 games, `net_move host+client+host_keep` | **every case hangs**: no turn in 46 s; with the old address back it takes another 25 to 27 s, as ENet repeats that late |
| 1227-191950 | baseline, `host+host_keep` | no result, the harness's fault: turn 81 of `cong_calm_t81` ends with a World Congress that waits for votes, and net_move did not vote. The switch was not on yet. Fixed |
