# Journal: desyncs and stuck turns

## Now (2026-12-27, 19:03)

- Order: remove the causes of the differences, not repair them. Every run with BBG #690. The causes are below, class by class. **No product code yet:** the proposals wait for the coordinator.
- **Most important cause: the rating of the Pyramids.** It is the only one here that was seen to reach decisions of an AI (18:56).
- Cache: clean in `verify` and with `on` (3 seats, 20 turns each). It saves 30 ms a turn there. `off` and the provoked differences (`hurt@84`, `rng@84`) were not run.
- **Not verified:** whether links or table lengths of the barbarians' BehaviorTree differ; that `m_resolutionAnalyzers` is the variable in AI::CultureAi; every Windows address.
- Still valid from 12-26: **hold the BGE terrain reset**, it made rejoins in the same turn fail.

## 2026-12-27, 19:01 One reload with the repair on: AI::CultureAi of player 8

`congress.py 103 save=cong_calm_t81 seed=20 go=1 until=random build=sync-relays-1 cfg=sync_notes=debug do=camps@82+camps@83+reboot@90+camps@96+camps@97+camps@98+camps@99+camps@100`, run 1227-185653-congress, BBG #690.

- Result ok, random numbers equal on all 19 turns, no desync. The barbarians' BehaviorTree did not differ this time.
- Turn 90: 16 CultureAi and 9 Visibility archives. From 91 on only CultureAi of player 8, at every check to the end.
- The host sent all 20 variables of the archive three times and gave up ("stock delta"). The client still found no differing variable. That fits only a reader that changes what it reads: the client reads the host's copy, resets it and compares it with its own reset copy.
  So the reset of `m_resolutionAnalyzers` is now very likely the cause. The name of the variable is still not in a log.
- So the repair does not help here. It hides nothing either: each difference is in the log before the repair.

## 2026-12-27, 18:56 Hash cache on, 3 seats, turns 121 to 141; the Pyramids reach a decision

`congress.py 142 save=cong3_t121 seats=3 build=sync-relays-1 go=1 seed=32 cfg=cache_synchro=on,sync_notes=debug`, run 1227-185002-congress, BBG #690.

- Result ok, no desync, no reload of everyone. 101,918 of 101,952 hashes reused for the second client.
- Host per check: 43 ms for the first client (median, 50 at most), 13 ms for the second (20 at most). So the cache saves 30 ms a turn with 3 seats: works, but nobody notices it.
- Estimate, not measured: the saving is 30 ms at 5,000 archives for each client after the first. 6 to 10 players: 0.12 to 0.24 s a turn, late in a match with 28,000 archives 0.7 to 1.3 s.
- **The Pyramids are not harmless.** At the check of turn 126 their rating in a city of AI 4 differed (5326 on b and d, 5248 on the host), and the same two numbers were the price of its order (`Control::Contract.m_extraPresentValue`,
  `BehaviorTree.m_presentValue`), one check later a tile reservation (`m_reservations`). The game repaired it and the match stayed equal, but another price can choose another order.
- `causes.md` C2 says "only cities of humans" and names the interface. Both do not hold: AI 5 in the player's match, AI 4 here, always the Pyramids.

## 2026-12-27, 18:47 Causes of the differences

Read from the arm64 GameCore and from the logs of the player's own match (12-26, turns 1-58, no reload in between, before BBG #690) and of our runs.

| class | what differs | cause | how sure |
|---|---|---|---|
| AI::Targets `m_knowledgeBase` | an AI knows a city on one machine only | trade screen | data and code |
| AI::CityBuild `m_buildingEvaluations` | the rating of the **Pyramids** only | read at a moment that depends on the machine | which building: certain. Moment: guessed |
| Visibility, players | road layer, few tiles | the pass after a load shows today's roads | data and code, field name inferred |
| Visibility 1000 | improvement layer | removed improvements stay on the running host | data and code |
| AI::CultureAi | player 8, constant hashes, for ever | the read of an analyser resets its last four fields | code certain, variable very likely |
| BehaviorTree of the barbarians | `m_definitions`, every turn, same text | links to the shared tables, or their length | narrowed down by the code |

- **AI::Targets.** 24 differences on 11 turns, all in the player's match. On each of these turns the owner of the differing archive is an AI with which one of the two humans had a trade open,
  and the surplus cities belong to that human and exist on his machine only (turn 30: host talks to 2, 3, 4, 5, and just their archives have the city of player 0).
  `SendWorkingDeal` lets the AI rate the deal on the machine of the human: `0x768c9c`, `0x427eec`, `0x428350`, `0x4a9dbc`, `0x4a5804`, `0x4a5974`, and there `0x3653e0` adds every city of the partner that the AI does not know yet.
  Proposal: take the entries out again after a rating that came from the interface, and put entries that were only refreshed back as they were. The human still sees the same offer.
- **AI::CityBuild.** The table has 37 tiles by 138 buildings. All 30 differing numbers of the player's match are in column 50, `BUILDING_PYRAMIDS`; the same in our runs with BBG #690 (120633, 114135, 144352, 184132).
  Its effect is one more charge for builders. `AdjustUnitChargesEffect` (`0x6a3dc0`) adds, per builder with charges left, the rating of the best improvement still to make in any city (`m_bestImprovementToMake`, `+0x258`). That rating changes while the turn runs.
  The task `0x335308` that recalculates hangs on the same event as `m_conversionInfo`, which BGE's `conversions` already treats. Skipping humans as there is not enough: the cities of AI 5 differ too (4 of 22).
  Proposal: let this one effect use the value from the start of the turn. It changes how an AI rates the Pyramids by a little.
- **Roads (C1 of `causes.md`).** The pass after a load (`0x82eae8`) runs `0xac9cc8` and `0xac8d8c`: every road of the map (`plot+0x47`) is written by `0xa84dc8` for each player who sees the tile now. The running host writes only when a road is made.
  Proposal: `partie_chargee` undoes this setter for players other than 1000 during the pass, as it does for improvements.
- **Visibility 1000 (C1).** `0x737968` puts the new improvement on the tile (`+0x44`) and calls `0x737e8c`, which returns at once for "none". So a removal never reaches layer 1000 and the running host is the stale one.
  Proposal: write "none" for 1000 there. Then host and loaded game have what is on the map.
- **AI::CultureAi, `m_resolutionAnalyzers` (A2).** The reader of an analyser (`0x3ea4ac`) reads all its fields and then sets the last four to 0, -1, 0, 0 (`0x3ea5f8`, Windows `180411781`).
  The other players recalculate them, player 8 does not. A repair goes through the same reader and is reset again. Proposal: skip the reset also during a load; the detour for the re-read in place is already there (`relecture`, both systems).
  The code is certain; that this variable is the differing one is very likely since 19:01.
- **BehaviorTree (A3).** The text shows each field's raw index. The hash (`0x868920`) writes the index only if the field is linked to its table and the table is longer than the index, otherwise -1.
  So the same text with another hash means that links or table lengths differ. The links are lost at each read (`0x33ad0`) and set again by `0x3278c`: after creation from a stream (`0x81ef1c`) and from a listener of the variable (`0x2e62c`).
  Which of the two is missing after the load: open. Next: log link, length and index of each field for player 63 on both machines. The fix follows from it: link again, or give the table the host's length, at the end of the load.
- All of them change what the archives hold, so they belong under POL and must be the same on Windows and Mac.
- Failed idea: the table `+0x4e8` as the per-tile table; it was not needed to find the column.

## 2026-12-27, 18:46 Hash cache in verify, 3 seats, turns 81 to 101

`python3 -u testbed/tools/congress.py 102 save=cong3_t81 seats=3 build=sync-relays-1 go=1 seed=31 cfg=cache_synchro=verify,sync_notes=debug`, run 1227-184132-congress, BBG #690.

- Result ok, no desync, no reload of everyone. 20 checks with 83,848 hashes compared, 0 wrong. In `verify` "reused" is always 0; "checked" shows what `on` would reuse.
- The host takes 33 ms (median, 40 at most) per client at 3,900 to 4,600 archives.
- The log still names each difference before the repair: 7 lines, all the Pyramids.

## 2026-12-26, 19:07 Rejoin during a camp shuffle

Same save and players as 18:36. Two LAN clients on one Mac, no process restart during the rejoin.
Testbed-sync `1311895`, no BGE terrain reset. Logs in `queue/{C2,B2}_rejoin_turn6.log`.

```bash
B="$HOME/Library/Application Support/BetterGameExperience/testbed/builds"
CIV_BBG="$B/bbg-pr690" CIV_NOTE="BBG 690, away on turn 6" python3 -u testbed/civ.py rejoin_test sync_camps_t3 none 2 1 5 3 "$B/main-fed7526"
CIV_BBG=none CIV_NOTE="control, away on turn 6" python3 -u testbed/civ.py rejoin_test sync_camps_t3 none 2 1 5 3 "$B/main-fed7526"
```

| BBG | post-rejoin runs (1226-) | game state on turns 6–10 | after all reloaded |
|---|---|---|---|
| #690 (C2) | 185435, 185633, 185830 | 3/3 clean | unnecessary |
| installed (B2) | 190032, 190315, 190558 | desync at 10, 8, 10 (10, 34, 10 lines) | 190117 clean, 190357 desync at 12, 190647 desync at 13 |

- `python3 testbed/tools/rejoin_camps.py --before 2 --away 1 --shuffle 1226-{185435,185633,185830}-play` passed all three.
  Both clients logged 73 draws on turn 4. On 6 a alone shuffled 60 times. Both shuffled on 7 (64, 57, 64 draws
  respectively). First and third pairs shuffled again on 9 and 10 (65 and 59 draws). Every shared shuffle row matched.
- B2 checked with the same tool without `--shuffle`. All had `AddBarbCamps` on 4 and 5 on both, 6 on a only,
  7 on both, then 9 and 10 in the first and third or 8 in the second. Terrain draws are not logged with installed BBG.
  All three state diffs include the plot hash and barbarian units. After reload, all three had another camp call on both
  clients on the next turn. Only the first stayed clean across five state comparisons.

## 18:52 The terrain reset alone regresses same-turn rejoining

Installed BBG and `pr-terrain-rng` (`c0d8e19`), same save. All six desynced at turn 6. Only b reset on rejoining,
after 73 draws. All differences were barbarian units and the plot hash.

| turns away | runs (1226-) | AddBarbCamps on a / b | differing lines | both reloaded, clean on 6–10 |
|---|---|---|---|---|
| 0 (D0) | 183805, 184043, 184321 | both 4, 5, 6 | 8 | 183845, 184127, 184400 |
| 1 (D1) | 184557, 184833, 185110 | 4, 5, 6 / 4, 6 | 12 | 184633, 184911, 185146 |

On reload a reset after 207 draws and b after 134 (D0) or 70 (D1). Both had camp calls on 7, 9 and 10.
Without the reset the same-turn control was clean 3/3.

## 18:36 Camp draws around a rejoin

One save `sync_camps_t3`, Online, Small Pangaea, `BARBS_SETTING=2` requested, two human slots, four AI.
Six leaders in the save header are Catherine de Medici, Gitarja, Hammurabi, Laurier, Pedro and Robert the Bruce.
Both processes start fresh on `main-fed7526`, play from turn 3 to 4, then b returns through the menu without restarting.

| BBG | turns away | post-rejoin runs (1226-) | result | AddBarbCamps on a / b |
|---|---|---|---|---|
| installed | 0 | 181354, 181544, 181738 | 3/3 clean over 5 turns | both 4, 5, 6, 7, 9 |
| installed (B) | 1 | 182449, 182706, 182943 | 3/3 desync at 6, 8 lines differ | 4, 5, 6 / 4, 6 |
| #690 (C) | 1 | 183215, 183412, 183610 | 3/3 clean over 5 turns | both 4, 6, 7, 9, 10 |

- B, both reloaded from a's save without restarting. 182527 desynced at 7 (21 lines), 182743 and 183019 stayed
  together for 5 turns. Both games logged `AddBarbCamps` again on turn 7 in all three.
- C, all three pairs of logs match exactly on the camp and shuffle rows. Each logged 73, 0, 60, 64, 0, 65, 59
  synchronized shuffle draws on turns 4 through 10 respectively. On turn 5 a logged only the BBG camp check.
  This tests camp placement after a rejoin. A shuffle during the absence remains untested with #690.
- The previous 1226-175443 lacked even a post-rejoin camp draw.

## 18:35 Variety, Martyr appears inactive

- In installed BBG 7.5.1 and #690, `scripts/bbg_script.lua:33` comments out the include of `bbg_unitcommands`.
  The manifest does not load it. `BBGCommand_Burn` is sent only in the legacy UnitPanel, while the manifest
  selects `unitpanel_bbg.lua`. Run 183215 registered `bbg_script.lua` and no separate unit command script.
- The draw in `scripts/bbg_unitcommands.lua:142` is inside that dormant handler. Even there the pressure argument
  is zero. No evidence of a live Martyr desync and no basis yet for changing #690. No condemnation was played.
  Recheck if the mod re-enables it. Then verify handler execution on both sides before changing the generator,
  since a synchronized draw on just one machine would itself split the games.

## 18:22 Resume with BBG #690

- On `sync_t3`, five turns, BGE `main-fed7526`, only b restarted. With BBG #690, 1226-182023, -182141 and -182250
  stayed in sync, as did the control 1226-181912 with both restarted. With BBG as installed, 5 of 5 desynced.
  Each resume with #690 had 68 synchronized shuffle draws on turn 4. A's log also retains preceding games in the series.
  No BGE terrain reset was needed in this case. Windows and the original real match remain untested.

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
