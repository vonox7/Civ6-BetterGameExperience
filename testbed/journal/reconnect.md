# Reconnect: a match survives a changed network address

Branch `testbed-reconnect`, worktree `.worktrees/reconnect`, from `testbed-congress` aa57698. Task: study and proposal, no product code yet.
Cause of the task: run 1227-190156 (wired adapter unplugged during a LAN match, it hung for good).

## Now

- The cause is read from the code, see "What the game does". Proposal below, **waiting for a review**. No product code written.
- Test switch: `CIV_MOVED` in `shim.m`, driven by `tools/net_move.py`. Results of the runs: below.
- Not verified: everything marked "guess"; Windows only read in an old exe (1.0.3.31).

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

