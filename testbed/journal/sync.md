# Journal: desyncs and stuck turns

## Now (2026-12-26, 17:25)

- **Desync of turns 60 to 65: reproduced and fixed**, commit 7654f5c (product code only, can be cherry-picked).
  Resume with only b restarted: 3 desyncs of 3 without the fix, 0 of 4 with it. Controls with both restarted: no desync.
- Next: run `builds/sync-terrain-rng-header` (entry below), commit that fix; then the bot for governors, policies,
  envoys, trade (draft in `testbed/tools/bot_next.lua`, never run), then matches of 50+ turns with several seeds.
- **Not verified**: Windows (no machine; agreement with a Windows player follows from `fresh_gamecore` there, which was only
  read); x86_64 (addresses checked by a unit test, never run); the real match itself.
- **Not covered**: a player who rejoins a running match. The others keep their generator, the newcomer starts at 0, on Windows
  too. A fix has to change the draws on every machine (BBG drawing from the synchronised `Game.GetRandNum`, or a reseed
  each turn behind the POL gate on both systems). Not reproduced yet.

## 17:25 Terrain random numbers

- Cause: `TerrainBuilder.GetRandomNumber` draws from a static generator in GameCore (arm64 `0x1390d88`, x86_64 `0x13dcce0`),
  seeded only by a new map. macOS BGE never unloads GameCore. BBG shuffles the possible camp tiles with it.
- Save `sync_t3` (turn 3, BBG 7.5.1, two players), 5 turns, `reload_test`:

| build | restarted | result | runs |
|---|---|---|---|
| base | b | desync at turn 4, camp and its 2 units elsewhere: 3 of 3 | 1226-165102, 171016, 171123 |
| base | a and b | ok: 2 of 2 | 1226-170036, 170736 |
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
- Work in `patch_mac.rs`: relays go into the empty space after the exe's load commands (7 KB). Built, not run yet. These
  features have then never run on such a Mac: test them on their own.

## 16:55 Stuck turn 59 (logs only)

- The host ended turn 59 at 14:31:53 and waited in `StartGameSyncCheck`. The client still played turn 59 until 14:32:30.
- Before, 50 minutes without traffic, then "timeoutTime > ENET_PEER_TIMEOUT_MINIMUM / 2 … send_reliable" at 14:30:39 and 14:31:18.
- Guess: after the pause the link worked only from client to host. No log of the client to prove it. Not a rule of the game.
