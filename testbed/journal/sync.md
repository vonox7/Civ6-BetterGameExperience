# Journal: desyncs and stuck turns

## Now (2026-12-26, session stopped)

- The mechanism of the desync is reproduced (terrain random numbers left over from a previous game, `sync_t3`); **the real match
  itself is not**. With only b restarted: 5 desyncs of 5 without the fix, 0 of 4 with 7654f5c.
- **18:30, a rejoin desyncs without a fix: 3 runs of 3** (`sync_camps_t3`, b leaves, is away 1 turn, nobody restarted, BBG as installed, BGE `main-fed7526`; runs
  1226-182449, -182706, -182943): each at turn 6, 8 lines differ. a had placed 3 camps, b 2: it missed the draws of the turn it was away. With away 0 (b back within the turn) 3 runs of 3 were clean. A reload of everybody healed 2; the third desynced again at turn 7. The older
  run 1226-175443 proves nothing, no camp was drawn. With the fixes: steps C and D of the queue.
- **18:22, BBG #690 cures the resume desync in the game: 3 runs of 3 without a desync** (`sync_t3`, b restarted, 5 turns, BGE `main-fed7526` without a fix of its
  own; runs 1226-182023, -182141, -182250, and the control 1226-181912 with both restarted, clean too; the same setup without a fix desynced 5 of 5). In each run a camp was placed with 68 rolls of the
  synchronised generator, and the RandCalls.csv of both games are alike line by line; b's has 1 to 4 more at the very end, as a's was copied a moment
  earlier. So with #690 the BGE fix is not needed for camps. It still helps groups whose BBG is older and other mods that use that generator. The
  rejoin runs with and without #690 follow in the queue. Three runs are few; nobody has tried it with Windows.
- The save `sync_camps_t3` exists, and the rejoin runs are in the queue (BACKLOG.md, "Now").
- Next: 1. a save where camps keep coming (`BARBS_SETTING=2` triples BBG's maximum; `new_save` never run yet), then per build 3 runs with
  b away for 0 turns and 3 for 1 turn. `B=~/Library/Application\ Support/BetterGameExperience/testbed/builds`:
  - `python3 testbed/civ.py new_save sync_camps_t3 2 BARBS_SETTING=2 "$B/main-fed7526"` (check that it prints GAMESPEED_ONLINE)
  - `python3 testbed/civ.py rejoin_test sync_camps_t3 none 1 0 5 3 "$B/main-fed7526"`, the same with `1 1 5 3`, then both with
    `"$B/pr-terrain-rng"` (c0d8e19, the PR branch), and once with `b` for `none`.
  - Count a run only if `AddBarbCamps` is in RandCalls.csv before and after the rejoin (and, for away 1, in between).
  - Expected: base ok when away 0, desync when away 1; fix desync in both. After a desync the command reloads everyone and plays on: heals?
  - Then a new match of 10+ turns with the fix, and one game with the fix beside one without (`"$B/dir1:$B/dir2"`).
- Then the cure that needs no history (idea, nothing written): `Game.GetRandNum` instead of `TerrainBuilder.GetRandomNumber` in BBG
  (`bbg_script.lua` 3021 and 3649, `bbg_unitcommands.lua` 142). Best in BBG itself: works for everybody. Or BGE replaces the text of the
  two scripts in its `luaL_loadbuffer` hook (`macos_lua.rs`, `options.rs`), asking `Civ6Proxy_PolActifs` at each draw: map scripts
  and UI stay as they are, no addresses, the same on Windows. In GameCore both functions use the same draw (arm64 `0xa984f0`), the
  synchronised one on the game's own generator (`0xd8a0`, game `+0xf8`), which is saved with the game.
- `8704156` (relays) stays a commit of its own: ok in 2 short runs. Bot (`tools/bot_next.lua`) never run; no match of 50+ turns yet.
- **Not verified**: Windows; x86_64 at run time; the real match.

## 18:00 Rejoining in the harness

- b leaves through the main menu, a stays on the map, b finds the running game in the LAN list and is back in about 20 s.
- First attempt (1226-174329) failed by my mistake: `start` waited for a at the main menu and restarted it in the match. Fixed.

## 17:38 Where 7654f5c can split two players who agreed before (reasoned, not run)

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
