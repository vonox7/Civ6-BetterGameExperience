# Finish line: 20 long matches and the turn time

Rules: README, goal 8. One row per match of 50 turns or more with the build `finish-line`.

## Turn time, all fixes against BGE main

**Passed on the Mac: not slower.** Match of two Macs on one machine, AIs in the other seats, builds `main18` (BGE `main`, 0.18.0) and `fl1` (`finish-line`, 5095cfa) in turn, 3 matches each, 9 turns a match, 1 January, 19:30 to 20:18.
From "End of Game Turn" to "Player 0 set TurnActive 1" in the host's network log (whole seconds, so differences below about 0.3 s mean nothing).

| save | BGE `main` | all fixes | turns |
|---|---|---|---|
| `aipang`, turn 100, 6 majors | 2.2 s | 2.0 s | 28 and 27 |
| `ai10`, turn 180, 10 majors | 5.3 s | 4.9 s | 27 and 27 |

Not measured: Windows, more than two people, turns right after a return.

## Matches

| no. | run | host, others | start | turns | returns | result |
|---|---|---|---|---|---|---|
| - | `f2` 0101-201850 | PC, Mac | `aicont`, turn 60 | 60 to 107, stopped | 75, 100 | **desync** on 101, build `fl1`: the free cities' raid, below. Fixed, the count starts at 0 with build `fl2` |
| - | `f2` 0101-210444 | PC, Mac | `aicont`, turn 60 | 60 to 110 | 75, 100 | no desync, random numbers equal, but **2 repairs** (69, 76), build `fl2`: rating of missionaries, below |
| - | `f1` 0101-212204 | Mac, Mac | `aipang`, turn 60 | 60 to 110 | 70, restart 90 | no desync, random numbers equal, but **8 repairs** (81 to 88), build `fl2`: an offer nobody answered, below |
| 1 | `f5` 0101-213430 | Mac, Mac | new, no AIs, tiny map | 1 to 54 | 20, restart 40 | **clean**: 54 checks, 0 repairs (build `fl2`; the two fixes after it only touch AIs) |

Order and options (`congress.py <until> twice=1 go=1 ...`, `CIV_SEATS` = seats, host first, w = the PC):

```
f1 a,b 111 save=aipang_t60 do=rejoin@70+trade@80+reboot@90
f2 w,a 111 save=aicont_t60 do=rejoin@75+trade@85+rejoin@100
f3 a,w 131 save=aiseas_t80 do=rejoin@95+conquer@100+trade@110
f4 w,a,b 151 save=aiseas_t100 do=rejoin@103+trade@110+rejoin@130
f5 a,b 55 noai=1 map=MAPSIZE_TINY mapseed=501 do=rejoin@20+trade@30+reboot@40
f6 w,a 55 map=MAPSIZE_TINY mapseed=502 do=rejoin@25+trade@35
f7 a,w,b 55 map=MAPSIZE_SMALL mapseed=503 do=rejoin@30+trade@40
f8 a,b 131 save=aihigh_t80 do=rejoin@90+conquer@95+raze@100+reboot@115
f9 a,w 111 save=aiprim_t60 do=rejoin@70+trade@80+conquer@90
f10 w,a,b 111 save=aihigh_t60 do=trade@65+rejoin@80+conquer@90
f11 a,b,d 151 save=aiprim_t100 do=rejoin@110+trade@115+reboot@125
f12 w,b 171 save=aipang_t120 do=rejoin@130+conquer@140+trade@150
f13 a,w 55 noai=1 map=MAPSIZE_TINY mapseed=504 do=rejoin@15+trade@25+rejoin@45
f14 w,a 131 save=aipang_t80 do=conquer@85+raze@90+rejoin@100
f15 a,b 151 save=aicont_t100 do=rejoin@105+conquer@110+rejoin@130
f16 a,w,b 151 save=aihigh_t100 do=rejoin@110+trade@120
f17 a,b,d 55 map=MAPSIZE_SMALL mapseed=505 do=rejoin@20+rejoin@40
f18 w,a 131 save=aiprim_t80 do=rejoin@85+conquer@95+trade@105
f19 a,w 151 save=ai10_t100 do=rejoin@110+trade@125
f20 a,b 201 save=ai10_t150 do=rejoin@160+conquer@170
```

## Causes found on the way

### The free cities' raid (1 January, 20:34 to 21:04)

- **In the game:** a player left and came back on turn 100. On 101 an AI attacked a free city. On the PC (the host) the free cities started a raid at once, on the Mac that had just joined they did not. Other moves, other fights, other random numbers from there on.
- **Cause:** the free cities take the target of the raid from a list their AI makes in its own turns. The list is not in the save. Who joined or loaded after their last turn has an empty one, and the start of the raid fails (`0x56129c` calls `0x852b84`, arm64). For barbarians the game
  makes the list again and tries a second time (`0x1bb44` to `0x1bb98`); for the free cities it does not. The same on Windows, so two PCs are hit as well.
- **Fix:** branch `free-cities-raid` (bit 16384), on `leftover-ai-plans`: the free cities do as the barbarians. macOS (both), Windows.
- **Shown** with the PC's own autosave of turn 99 (`fcraidw_t99`, PC hosts, the Mac joins), return on 101, raid on 102: build `fl1` (`r5`): raid on the PC only, 16 archives differ and 2 are missing, units and sight among them. Build `fl2` (`r6`): raid on both, none of
  these. With the return on 100 (`r3`) or none (`r4`) both start it: the Mac then had a turn of the free cities in between, as the cause says.
- The other places that start an operation without a second try (`0xe100`, `0xe320`, `0x5aae4`, `0x3469e4`, `0x81f870`) were not looked at.
- **Left over in `r5` and `r6`:** a return on the turn of the congress (101): 7 archives repaired, all AI data of the two seats people took over (`AI::CultureAi.m_resolutionAnalyzers` and what follows from it: 408 on the Mac, 0 on the PC). No effect on a game seen.

### Rating of missionaries, PC against Mac: a division by zero (found 2 January)

- **In the game:** once every city an AI knows follows its religion, that AI rates missionaries, gurus, shrines, temples and holy sites higher on the Mac. Seen in `f2`, `p9` and `p12` (`AI::CityBuild`, unit 3: 111 on the Mac, 90 on the PC), also in the price of an order.
- **Cause:** share = religious targets / cities of other religions (`0x6a4028`; Windows `180480360`). With 0 other cities the result is infinity; cut down to a whole number that is the largest number on Apple silicon and the smallest on a PC.
- **Fix:** branch `divide-by-zero` (fork draft 26): the 30 places where a division becomes a whole number with a sign give the PC's result. Part of the arithmetic fix (bit 2048, in no release yet). Mac only.
- **Shown:** save `p12w_t160`, 160 to 166: `r1` without 3 repairs, `r2` with it 0.
- **The cause written here on 1 January (worker threads read lists while they change) was wrong.** A log of both sides (`rating-log`) showed the same lists on both, and not one that changed meanwhile. Branch `religious-targets` is dropped. Lesson: log what both sides read before writing a fix.

### An offer nobody answered (21:31 to 21:36)

- The `DesiredActions` of 31 December again (journal/sync.md), but this time not our script's fault. Turn 76: an AI offers a trade, both computers keep a notice. Turn 80: the player opens a talk with that AI, only the player's computer takes the notice away. From then on the AI may deal
  with that player there and not on the host: wishes, next offer and savings differ at every check, 53 to 168 KB each time. The repair does not hold.
- A real player gets there: do not answer an AI's offer, later open the trade screen with the same leader.
- **Fix:** branch `unanswered-offer` (bit 65536): while an AI asks what it may do (`0x922384`), notices of trades do not count, all others do. What people may do stays as it is. Side effect: an AI may make a new offer although the last one is still unanswered.
- `p2` (without the return on 70) is no proof: the AI made no offer there. Proof: `f1` again with build `fl4`.

Traps: an autosave only starts a lobby for the computer that hosted that match. `winx.s` is the Windows library inside the Mac app, not the one played on Windows: read `pcgc/gc.s` (copied from the PC), and run `cargo test installed_gamecore` there before a match.

## Night of 1 January and morning of 2 January

**The night was short:** the request to use the Windows App (the remote desktop) waited for the user from 22:35 to 09:32 and stopped the session; the PC switched itself off after 4 hours without a match. **Ask for that access while the user is there, before anything else.**

| run | seats, turns | build | repairs | why |
|---|---|---|---|---|
| `cutA` / `cutB` | a,b | `fl3` / `fl4` | 1 / 0 | proof of `unanswered-offer` |
| `f5` | a,b, no AI, 55 turns | `fl2` | 0 | counts: **1 of 20** |
| `f1` | a,b to 105 | `fl4` | 0 | an AI won by religion, the defeat screen stopped the match. The tool now clicks "one more turn" |
| `f8` | a,b 80 to 131 | `fl4` | 2 (91, after 115) | leftover plans of seat 0, `Move Unit` |
| `pilotC` | a,b 60 to 76, new test player, war and peace | `fl5` | 0 | |
| `f11` | a,b,d 100 to 151 | `fl5` | 1 (125) | leftover plan of seat 0: it ordered a ship to (51,14); no message on the network carries that order |
| `f15` | a,b 100 to 151 | `fl5` | 2 (106, 134) | contracts of a seat taken over and of an AI |
| `f17` | a,b,d new match, 55 turns, two returns | `fl5` | 0 | counts: **2 of 20** |
| `f20` | a,b 150 to 199 | `fl5` | 1 (160) | leftover plans of seat 0, `Move Unit` |

No desync and equal random numbers in all of them. Every repair came right after a return in the middle of a turn.

### Leftover plans: the game ends them itself in a normal match

- The game begins no AI plan for a human (`0x81e7d8` asks "is human") and **ends all plans of a seat when a human takes it during a match** (`0x81fc54`, listener; Windows `180564b10`). Seen: in `f15` seat 1 had 437 rows of plans on turn 103 and none after the return on 105.
- They stay only when the seat changes from AI to human **in the lobby of a loaded save**. That is how our matches from AI games start, so the repairs on leftover plans (`p1`, `k5`, `f8`, `f20`, `Move Unit`) came from the test setup. In real games: only a save where an AI had taken a seat.
- So the text of BGE #79 ("after a drop") is wrong there. **To correct with the user.**
- **Smaller rule in place of #79:** branch `leftover-plans-rest` (same bit 8192): a plan rests while a human has the seat, at the one call where all plans go on (`0x81f730`, Intel `0x7fb2bb`, Windows `180563a25`). Covers recruiting, `Move Unit` and contracts. In `finish-line` since 2 January, build `fl6`.

**Shown, same matches with `fl6`:** `g8` (as `f8`, 80 to 131): 0 repairs instead of 2. `g11` (as `f11`, to 128): 0 instead of 1. Last turn change 3.2 s against 3.5 s. Draft in the fork: 25.

Trap: `pgrep -f tools/congress.py` also finds a monitor whose own text contains it. The queue waited 8 minutes for my monitor. Use `pgrep -f 'testbed/tools/congress.py [0-9]'`.

| run (2 January) | seats, turns | build | repairs | why |
|---|---|---|---|---|
| `p2` | w,a 60 to 80 | `fl6` | 0 | the tool gave up on an empty answer of the tuner; it asks again now |
| `p21` | w,a,b new match, no AI, 55 turns, return 35, script steps trade, war, peace | `fl6` | 0 | counts: **3 of 20** |
| `p12` | w,b 120 to 165 | `fl6` | 1 (162) | division by zero |
| `p9` | a,w 60 to 111 | `fl6` | 2 (63, 64) | division by zero |
| `dl` | a,b one team, 12 turns | `deleg` | 0 | delegation accepted without a click (fork draft 27) |
| `r1` / `r2` | w,b 160 to 166 | `fl6r` / `fl7` | 3 / 0 | proof |

Trap: **never share a cargo `target` folder between worktrees.** Cargo takes results of the other branch for its own: a branch with conflict markers "passed" its tests. Each branch gets its own folder (`CARGO_TARGET_DIR=<worktree>/proxy/target`).

| run (2 January, build `fl7`) | seats, turns | repairs | why |
|---|---|---|---|
| `p9b` | a,w 60 to 75, return 70 | 0 | with `fl6` 2 |
| `p4` | w,a,b 100 to 140, returns 103 and 130 | 0 | all 304 and 346 units equal after the returns; 40 turns, too short to count |
| `p14` | w,a 80 to 131, conquest, razing, return 100 | 1 (80) | rating of the Pyramids, below; not counted |

**Left as it is: the Pyramids on the first turn after a load.** `p14`, end of turn 80: the rating of the Pyramids on one plot is 8440 on the Mac and 8460 on the PC. BGE's own city analysis fix records the cities at the start of a turn; after a load the first record comes with the second turn, so the cities of the first turn are still rated as the game does it. Once per load, one rating, repaired at once, no order changed. Only if it ever reaches an order: take the record at the load as well.
