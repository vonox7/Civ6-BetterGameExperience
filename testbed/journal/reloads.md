# Journal: the reloads of everyone in the player's match of 2026-12-26

## Now (2026-12-27)

- All 7 reloads (turns 61, 63, 64, 66, 68, 74, 75) lead back to the camp shuffle of BBG 7.5.1. BBG #690 should have prevented all 7:
  shown for 61, 63, 68, strongly supported for 64 and 66, inferred for 74 and 75 (no log of the client after turn 69).
- None was unnecessary. Left over, but harmless without another desync: **a real difference repaired in place was followed by a
  large desync one turn later, 2 of 2** (65 to 66, 73 to 74). Why is a guess, see below.
- No game was run. Not verified: #690 in this match, on Windows, or with "Civilized".
- Next: get #690 in. The plan at the bottom only if real differences are still repaired in place with it.

Table: `python3 testbed/tools/sync_checks.py <host Logs> [<client Logs>]`, reads only.
Logs: `BetterGameExperience/desync-turns-60-65`, its folders of host (second copy) and client (rolls of both sides to turn 69), and the host's own Logs (to turn 75).

## Turns 58 to 75

A turn's rolls start with the processing at its beginning; its check comes at its end. "Game" are units, cities, map, camps and so on.

| turn | repaired / created / deleted | KB | what differed | first different roll | camp call on the host | reload, turn change |
|---|---|---|---|---|---|---|
| 58 | 5 / 0 / 0 | 386 | AI::Targets only | host's log starts here | | no |
| 59 | never compared | | client left (stuck turn) and came back on 60 | right after AddBarbCamps: host places a camp, client none | camp | no |
| 60 | 26 / 0 / 0 | 699 | AI caches and visibility | client loaded the turn alone | no camp | no |
| 61 | 195 / 11 / 22 | 2185 | game | right after AddBarbCamps: client places a camp, host none | no camp | **yes**, 18 s |
| 62 | 4 / 0 / 0 | 311 | AI::Targets only | none, 171 equal | not called | no, 2 s |
| 63 | 186 / 36 / 3 | 2081 | game | right after AddBarbCamps: host a camp, client none | camp | **yes**, 17 s |
| 64 | 18 / 0 / 1 | 1063 | camp, its 2 units, map | none, 209 equal | camp on both | **yes**, 16 s |
| 65 | 19 / 0 / 0 | 1218 | camp, its 2 units, map, one player | none, 246 equal | camp on both | no, 1 s |
| 66 | 487 / 4 / 2 | 5328 | nearly everything, but no camp | "Random Direction" out of 6 / out of 5, after 85 equal | no camp on both | **yes**, 19 s |
| 67 | 0 | 0 | nothing | none, 164 equal | camp on both, same | no |
| 68 | 216 / 48 / 14 | 1883 | game | right after AddBarbCamps: host a camp, client none | camp | **yes**, 18 s |
| 69, 70 | 0 | 0 | nothing | 69: none, 197 equal | 69: no camp | no |
| 71 | 1 / 0 / 0 | 91 | AI::Targets only | no log of the client from 70 on | camp | no |
| 72 | 0 | 0 | nothing | | not called | no |
| 73 | 19 / 0 / 0 | 1270 | camp, its 2 units, map: as 65 | | camp | no, 2 s |
| 74 | 568 / 18 / 10 | 5498 | nearly everything, but no camp: as 66 | | not called | **yes**, 19 s |
| 75 | 248 / 12 / 25 | 1946 | game, with camp: as 61 | | no camp | **yes**, 18 s |

## Causes

1. **Camp shuffle.** The host had started Civ at 13:14, the client at 12:01 and had drawn camps since turn 36, so their terrain
   generators differed (see sync.md, 17:25). On 61, 63 and 68 every roll is equal up to and including AddBarbCamps, with the same seed;
   the next one is a tribe roll on one side only. On 64 and 65 the camp is placed on both, elsewhere: same rolls, other archives.
2. **Why it comes back.** After each of the 7 reloads the check found 0 differences. But the terrain generator is not in the save nor in the
   check, and macOS never unloads GameCore: it survives the reload on both sides. The next camp call splits them again. Of 11 calls from 61 to 75,
   7 differed (61, 63, 64, 65, 68, 73, 75); 66 and 69 placed no camp, 67 and 71 the same one (guess: few tiles to choose from).
   The three checked turns without a call and without a repair before (62, 70, 72) differ in AI::Targets at most.
3. **66 and 74 are the turn after a repair in place.** On 65 and 73 no object existed on one side only, so the game repaired instead of
   reloading. The next turn went apart before any new camp was placed. AI::CultureAi, Control::Contract, Formation and the rest of 66 are results
   of that, not a cause: the first difference is a number of free directions, 6 against 5. Repairs of caches only (58, 60, 62, 71) were
   not followed by this: rolls equal up to the next camp call, or a clean check.
   Guess at the mechanism: the game's delta carries only variables marked as changed (header of `reparation_synchro.rs`), and what is
   derived from them (which unit stands on which tile) may stay old on the client.

Turn 60 alone (17 CultureAi and visibility) is the known drift of a client that loads alone. Our own rejoin runs show 17 archives too
(1226-190032 and others) and stay clean until a camp comes. Limit for 61: visibility had been repaired on 60 and the list of
possible tiles depends on it. Rolls equal up to the camp call speak against a leftover, but do not rule it out.

## Which rule reloaded

- All 7: objects on one side only, so the client asked for a copy and `reload_all` made it one for everyone. Not `resynchro_volume`: it
  needs `sync notes`, which was never installed on this Mac ("pas de mémoire exécutable").
- With the relays (`8704156`), read from the rules, not run: turn 60 (699 KB, caches only) passes the limit of 500 KB and would have
  reloaded everyone **for nothing**; that starts a pause of 10 turns for this path, so 65 is not caught; 73 probably is, instead of 74.
  Sync repair sends more only for an archive that differed in the check before too, or whose delta is empty: no reload less.
- Better rule for `resynchro_volume`: count only game objects, not `AI::*`, `BehaviorTree`, `Control::*`, `Visibility::*`; and reload at once when
  units, map or cities differ. Same number of reloads here (65 for 66, 73 for 74, none on 60), but no turn is played on a state that
  is not the same. Real differences would not be hidden, they reload earlier.

## Plan to reproduce the leftover (not run)

Question: does a repair in place leave the client different although the next check would call it equal?

1. Harness: `play` stops at the first desync. Add a switch that goes on (say `CIV_GO_ON=1`), and keep BGE's reload as it is.
2. Games a and b, `sync_camps_t3`, Online, build `main-fed7526`, `CIV_BBG=none`, only b restarted:
   `CIV_GO_ON=1 CIV_BBG=none python3 -u testbed/civ.py reload_test sync_camps_t3 b 8 1 "$B/main-fed7526"`
3. `sync_checks.py` on both Logs folders. Wanted: a turn with Unit and Map repaired, nothing created or deleted, no reload, then the first
   different roll of the next turn before its AddBarbCamps. No such turn: the run says nothing.
4. Control: the same with `CIV_BBG` as #690: no repair of game objects at all.
