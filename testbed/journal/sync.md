# Journal: desyncs and stuck turns

## Now (2026-12-26, 17:45)

- Desync of turns 60 to 65 after a resume: reproduced, and gone with 7654f5c. With only b restarted: 5 desyncs of 5 without
  the fix, 0 of 4 with it. **But 7654f5c can also create a desync, next entry: decide on that before a release or baseline.**
- `8704156` makes three BGE fixes install on Apple Silicon for the first time. Installed and ok in 2 short runs, no more.
- Next: 1. in the harness, let b leave and rejoin while a plays on, and compare base with 7654f5c. 2. Draws that do not
  depend on history, on macOS and Windows, behind the POL gate. 3. Bot for governors, policies, envoys, trade
  (`testbed/tools/bot_next.lua`, never run). 4. Matches of 50+ turns, several seeds.
- **Not verified**: Windows (`fresh_gamecore` was only read); x86_64 (addresses checked by a unit test, never run); the real
  match itself.

## 17:45 Where 7654f5c can split two players who agreed before (reasoned, not run)

1. **A Mac player leaves and rejoins without restarting Civ.** Before: both generators had made the same draws, and still agreed
   if no camp was added meanwhile. With the fix the one who rejoins starts at 0 and the others go on: they differ at
   the next camp. Windows with `fresh_gamecore`, and anyone who restarted Civ, should have this problem already.
2. **One Mac with the fix, one without, neither restarted, same games played together.** Before: same state left over. After a
   resume, one starts at 0, the other does not. Nothing prevents it: the fix is not behind the POL gate.
- Not affected, as far as read: a new match (the map seeds the generator after the reset), and a reload of everyone if all
  have the fix (all at 0).
- A full cure needs draws from synchronised data on every machine: a reseed each turn, or BBG using `Game.GetRandNum`.

## 17:25 Terrain random numbers

- Cause: `TerrainBuilder.GetRandomNumber` draws from a static generator in GameCore (arm64 `0x1390d88`, x86_64 `0x13dcce0`),
  seeded only by a new map. macOS BGE never unloads GameCore. BBG shuffles the possible camp tiles with it.
- Save `sync_t3` (turn 3, BBG 7.5.1, two players), 5 turns, `reload_test`:

| build | restarted | result | runs |
|---|---|---|---|
| base | b | desync at turn 4, camp and its 2 units elsewhere: 5 of 5 | 1226-165102, 171016, 171123, 172914, 173026 |
| base | a and b | ok: 3 of 3 | 1226-170036, 170736, 172754 |
| fix | b | ok: 4 of 4 | 1226-171702, 171818, 171940, 172058 |
| fix | a and b | ok: 1 of 1 | 1226-171546 |

- In the fixed runs a's log says "back to their first state (the previous game left seed 0xb028d4ec after 68 draws)".
- Runs 170158, 170302, 170910 are no result: the harness lost the tuner connection just after a load. Handled since.
- Failed idea: resume on turn 9 (save `sync_t9`, run 1226-164140, 12 turns): no desync, as BBG had all its camps and added none.
  Camps are added on turns 3 to 7 of a new match, later only when one was cleared.
- In run 164140 no archive differed either (`numDeltaArchives=0`): no sign that the other statics GameCore keeps on
  macOS (counter of GameEffects ids, see analyses/chargement/README.md) matter. One run only.

## 16:55 Three BGE fixes are never installed on Apple Silicon

- `queue flush`, `sync hash cache` and `sync notes` (with it `reparation_synchro` and `resynchro_volume`) log "pas de mémoire
  exécutable à moins de 120 Mo", in the player's real games too. Measured in every log here.
- Reason: a `bl` reaches 128 MB, the exe is followed by 218 MB of its own data, and no free memory was given before it.
- Work in `patch_mac.rs`: relays go into the empty space after the exe's load commands (7 KB). Commit `8704156`: all three
  log "installed", and `reload_test` was ok with both restarted (1226-173520) and with b restarted (1226-173649).
- These features had never run on such a Mac: long matches needed. The hash cache logs "0 reused, 2191 computed" at each
  sync check, so it saved nothing here.

## 16:55 Stuck turn 59 (logs only)

- The host ended turn 59 at 14:31:53 and waited in `StartGameSyncCheck`. The client still played turn 59 until 14:32:30.
- Before, 50 minutes without traffic, then "timeoutTime > ENET_PEER_TIMEOUT_MINIMUM / 2 … send_reliable" at 14:30:39 and 14:31:18.
- Guess: after the pause the link worked only from client to host. No log of the client to prove it. Not a rule of the game.
