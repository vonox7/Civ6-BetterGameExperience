# Journal: players see different World Congresses

## Now (2026-12-27, 21:15)

- **Paused by the user's wish (one thing at a time). Nothing of this topic runs or waits.** Next is A1, see "21:15 A1" below: cause found, fix tried in a test hook, no product code yet.

- **Cause found and settled as far as tests can: the camp shuffle of BBG 7.5.1.** One game restarted, and the players may be asked about different resolutions (140451). With BBG PR #690: nothing.
- **Decision of the user: root causes are fixed, not symptoms, and every test run uses BBG with #690.** `civ.py` now refuses `CIV_BBG=none` and a missing `builds/bbg-pr690`, unless `CIV_CONTROL=1`.
  Dropped for this: more matches without #690, and the study whether BGE could take the resolutions of the host when the congress opens.
- **So every `RANDOM DIFFERS` is a new root cause.** Every match compares the synchronized random numbers after each turn, and `play` and `congress.py` (without `go=1`) stop at the first difference. The run keeps
  `random-differs/`: `first.txt` (the last equal draws and the first unequal one with label, both sides), the logs of all games, the autosaves around that turn.
- Tool: `tools/congress.py` (its head lists every option), with `congress.lua` (everything the congress answers, for every player id) and `vote.lua` (real votes). `tools/rand_turns.py <run> ...` for old runs.
  Saves just before a congress: `cong_calm_t81`, `_t101`, `cong_weak_t101` (2 seats), `cong3_t61`, `_t81`, `_t101`, `_t121` (3 seats: `seats=3`).
- Open: `AI::CultureAi 8-47-0` is repaired at **every** turn change after a restart of one game, also with #690, see 18:50. Not a random number, not seen to change the game.
- Not tested: a special session (144352 called none), what the real screens show (`screens=1`).

## What a player sees anyway, without any bug

- **The targets of resolutions about a player differ from seat to seat by design**: `WC_Validate_*` in the game's `WorldCongress.lua` only offers the civilizations that
  this player has met, so on turn 81 seat 0 could choose from 2 and seat 1 from 3 for the same `WC_RES_DIPLOVICTORY`. Resolutions, results and votes are the same.
- The vote travels as a **number in the voter's own list**. Every machine looks it up in its own copy of that list: a list that differs turns a vote into another target.

## Read, candidates for a real difference

1. `cachedLuxuryResources`: the game keeps the list of luxuries from the first call of each Lua state. Who has reloaded may have another one. BGE
   recalculates it for every session, only when all players have BGE of the same version (POL).
2. "Back to the vote" of BGE (POL): a player takes the end of the turn back while the last other one ends it. The game itself forbids that during the congress.
3. A machine that reaches the congress later than the vote of another one arrives.

## Runs

2 seats, 4 AI, Prince for all, `mp_calm_t76`, BBG 7.5.1 with #690, baseline-1, Online, unless said otherwise.

| run (1227-) | what | result |
|---|---|---|
| 110015-congress | turn 76 to 104, congresses on 81 and 101, real votes | equal on both: resolutions, targets, votes, results |
| 111148-congress | same, 81 to 87. `back@81`: b voted, took its turn back, voted again. a eliminated by cheat on 83 | equal |
| 111445-congress | 81 to 103, a loses its units every turn, b votes 15 s after a on 81 and 101. `early-ai-1`, event_speed on a only | votes and results equal; harness error on 103 |
| 112021-congress | turn 101, `race_a`: b takes its turn back while a, hanging, ends its own | both agree that b votes again; then harness error |
| 112323-congress | turn 101, `race_b`: b hangs while a ends the vote, b's wish to take back comes too late | equal, the game goes on; false alarm on 103 |
| 112922-congress | turn 101, `slow_b`: a votes while b hangs and has not reached the congress | equal; false alarm on 103 |
| 114135-congress | new match, **3 seats (a, b, d) on Settler, 3 AI on Prince**, Small map, turn 1 to 124: congresses on 61 (b votes 15 s late), 81 (`back`), 101 (`race_a`), 121 (`slow_a`) | equal in all three games every turn |
| 120633-congress | `cong3_t81` (saved just before a congress) resumed, 3 seats, 150 favor for each, 1 to 4 votes: `rejoin@81` (b back just before the vote), `during@101` (b leaves in the open vote and joins again), `edge@121` (b asks to end its turn at every event, 27 times) | equal; each vote reached the target that was chosen |
| 122113-congress | `cong_calm_t81`, seed 12: b votes only after its game was restarted on turn 81 | congress equal; alarm on turn 101, a was behind, see 12:35 |
| 123005-congress | `cong_calm_t81`, seed 13, `edge@81`, `slow_a@101` | equal |
| 123729-congress | as 122113, same seed: `restart@81`, `leave@101` (b is away during the congress and comes back on 102) | equal |
| 124733-congress | control without the restart: `leave@101` | equal |
| 130310-congress | `cong3_t101`, 3 seats, `during@101`, all effects (about 2600) compared until 105 | equal |
| 131027-congress | `cong_calm_t100`, `rng@101` | **other resolutions on b**, equal again on 102 |
| 132237-congress | the same one turn earlier, `rng@100` | equal: the check at the turn change put b right before the congress |
| 134559-congress | BBG without #690, seed 18, camps cleared on 82 to 84 and 100, b's game restarted on 90 | desyncs on 7 turns, congress equal, see 13:55 |
| 135942-congress | the same options and seed **with #690** | no desync, congress and random numbers equal |
| 140451-congress | BBG without #690, seed 19, camps also cleared on 96 to 100 | **other resolutions on b**, see 15:20 |
| 141918-congress | the same, seed 20 | desyncs on 11 turns, congress equal |
| 145049-congress | the same, seed 21 | desyncs on 6 turns, congress equal |
| 181321-congress | as 140451, seed 19, **with #690** | equal: resolutions, votes, results; random numbers equal on all turns |
| 181828-congress | the same, seed 20 | the same |
| 182312-congress | as 140451 again, without #690 | desyncs on 7 turns, random numbers differ on 4, not on 101: congress equal |
| 183142-congress | as 143225, but **both with the POL fixes** | equal, the second vote after `back_a` included |
| 143225-congress | b comes back on 81 without the POL fixes, `back_a@101` | real desyncs on 7 turns, congress equal up to the second vote; then harness error, see 15:20 |
| 144352-congress | 3 seats, an AI takes a city of a city-state on 83 and 86 | equal, but no special session was called, so that case is **not tested** |

- A third client joins without trouble; about 4 s a turn, comparisons included. The first congress was on turn 61, then every 20 turns.
- While the host hangs, the vote and the end of the turn of b do not take effect in b's own game either (`slow_a`, turn 121: b still active): the host decides.

## 21:15 A1 (`DynamicModifier -1-69-1192` of 120633): a loaded game forgets that a city was razed

**What it is.** `STANDARD_DIPLOMATIC_RAZED_MY_CITY` of the base game, the opinion "We razed one of their cities" (-20, fades after 20 turns). Not BBG, not the congress: in 120633 AI 3 razed a
city of AI 4 on turn 101, just before b came back. `<id>` is the number that `GameEffects.GetModifiers()` gives.

**Seen.**

| run (1227-) | what | result |
|---|---|---|
| 190728 | first try of `raze` | razed a's own city Stockholm: only good for the next line |
| 191022 | `raze@82+rejoin@83+raze@85` | after the rejoin b has 0 subjects, a 1, until the next razing. Then b alone logs "Activate -60", the host nothing |
| 191825, 192700, 201939 | `cong_razed_t84` loaded by both | 0 subjects on both: **every load** forgets it. Of all modifiers loaded only this one loses its subject |
| 202403, 203541, 204508, 205514 | `cong3_razed_t114` (120633 before turn 115, a real razing of an AI by an AI) | the same, only 1192 loses its subject |
| 210313 | as 191022 with the trial of the fix (`LOAD_FIX=1`) | **0 lines differ after the rejoin and on turns 84 to 87, no extra "Activate" on b** |

In 210313 1133 lines differ on turn 83 *before* the rejoin (a listed 3049 modifiers, b 3052, mostly combat effects of units). Equal after it. Probably read at another moment of the turn (guess).

**Cause** (macOS GameCore_XP2, traced with `tools/razed_hook.c`; the state names are read from the code: 0 met, 1 not met, 2 always, 3 never, 4 triggered).
1. The test of `REQUIREMENT_CITY_RAZED` (0xd4c610) reads a counter that never falls, so after a razing it says "always". A requirement set drops such a requirement (0xc76a14), it is gone from memory.
2. The save holds the requirements that exist, with their state, and a load makes them first (0xdba174). In 205514 it made 36 of 36 for deals and for denouncements, and 35 of 36 for razed cities.
3. `DynamicModifier::LoadState` (0xc6f164) then needs the missing one and makes it new. `SimpleRequirement::Initialize` (0xc7b03c, question at 0xc7b160) takes a requirement with `Triggered=1` for
   "not met" without calling its test. So the saved subject is taken away again (0xc7136c, 0xc70f44).
4. At the next razing the state goes from "not met" to "always" on the loaded machine, which applies the effect again. The host is at "always" already and does nothing.

My first idea, that the test runs before the counter is read, is **wrong**: the test is not called at all, and when it is called there it reads 1 and says "always" (210313).

**Which others.** 12 modifiers have a triggered requirement for their subjects, all opinions of a player about another; no congress, emergency or grievance effect. Only those whose test can say "always" can be lost:
`RAZED_MY_CITY` (seen), and from the code `CULTURE_BOMBED`, `LIBERATED_CITY`, `LIBERATED_MY_CITY` and `AGENDA_PERPETUALLY_ON_GUARD_LIBERATION` (not seen). Deals and denouncements were seen to survive.
The modifiers whose *owner* requirement is triggered (`REQUIREMENT_PLAYER_TURN_STARTED`) lost no subject in these saves.

**What players notice.** Nothing without AIs, as only they use opinions (inference). With AIs: two such events by the same player against the same AI with a load of one machine in between, and
that AI's opinion differs from then on. If it then acts differently, that is a real desync: not seen. Not seen either: two machines disagreeing about an AI's opinion of *somebody else*; my cheat makes
the game count the city as the razer's own (player 0 about player 0).

**Proposal** (nothing written in `proxy/`): while `LoadState` runs, `Initialize` asks the test of a triggered requirement that is made new, and takes "always" for it; any other answer stays "not met" as today.
General, so it covers the five above, and the effect is not applied a second time. Place: next to the fixes for loading on `testbed-sync-relays`, a new bit in `proxy/src/sources.rs` (16 was free at c3c499c),
announced per machine like the others. **Windows: not run, sites unknown**: `LoadState@DynamicModifier`, `Initialize@SimpleRequirement` and `IsTriggered@SimpleRequirementDefinition` are named in the
game's `.map`, whose addresses do not fit the shipped dll. Find them by pattern; until then do not announce the bit there.

**Next command** (about 3 min, needs the lock; the run 210556 of it was stopped by me before it said anything). The fix with the real razing of 120633, expected: `subjects now 1` in `a/razed.log`:

```
cd .worktrees/congress && clang -arch arm64 -dynamiclib -o /tmp/razed_hook.dylib testbed/tools/razed_hook.c
CIV_INSERT=/tmp/razed_hook.dylib LOAD_FIX=1 LOAD_IDS=,1192, python3 -u testbed/tools/congress.py 115 save=cong3_razed_t114 seats=3 seed=11 go=1 modifiers=1
```

`razed.log` is in the home of each test game (`testbed/a/`, `b/`) and is overwritten by the next start with the hook. Kept: `runs/1227-210313-congress/hook/b.log`, `runs/1227-205514-congress/razed-a.log`.
Saves: `cong_razed_t84`, `cong3_razed_t114`, `a1-191022/{a,b}/AutoSave_0082..0086`, `a1-120633/`.

**Open**: the command above; a culture bomb or a liberated city; an AI's opinion of somebody else (an AI razes a city of an AI while b is away, then a second time); the Windows sites; then the product code.

### Harness: the network change (aa57698)

Run 190156 hung on turn 81 because the Mac lost the adapter whose address the match used (the user unplugged it). A run now ends at once with NETWORK, and a stuck one shows the last lines of the net logs.
Its 8 "desync" lines were units at -9999,-9999, which are gone: the rules decide about those now. All three are tested offline only.

## 18:50 With #690: no difference left in the random numbers

Turns on which the synchronized random numbers differ, of the 12 turns 91 to 102 (by `rc.py`; `rand_turns.py` leaves out 91, the first one in the log of the restarted game):

| | matches | turns | first one | congress of turn 101 |
|---|---|---|---|---|
| BBG as installed | 5 | 3, 5, 6, 3, 4: 21 of 60 | 93, 92, 93, 97, 93 | different in 1 of 5 |
| with #690 | 3 | 0, 0, 0: 0 of 36 | none | equal in 3 of 3 |

- **Two equal congresses alone prove little**: with 1 different one in 4, two in a row are equal by chance in 56 % of cases. The random numbers do: every match without #690 showed differences (5 of 5),
  none with it (0 of 3). By chance alone, a split this clean comes up in 1 of 56 cases.
- The turns of one match are not independent, so the 36 clean turns are not counted as 36 proofs.
- 135942 showed a difference on turn 104 only because the run ended there: that turn was not over.
- 181321 and 140451 are not the same game after turn 81: #690 changes when camps come. "The same setup" means the same save, seed and orders. The bug itself is random too: 182312 repeats 140451 and had an equal congress.

**143225 is explained by the POL fixes missing on b**: 183142 is the same match with the fixes on both sides. No desync, random numbers equal, one repair (two `AI::CultureAi`, turn 81, right after b was
back) and 0 archives on every turn from 82 to 103. Its second vote after `back_a` was counted the same in both games.

What is still repaired at the turn changes with #690 (`sync_checks.py` of the branch `reloads`):

| run | turn change | archives |
|---|---|---|
| 135942, 181321 | 90, just after b's restart: 23, then every turn | 1: `AI::CultureAi 8-47-0` |
| 181828 | 90: 22, then every turn | 2: the same, and `BehaviorTree 63-63-3604491` (barbarians) |
| 183142 | 81: 2, then none | `AI::CultureAi 0-47-0`, `1-47-0` |
| 114135, 3 seats, never restarted, turns 1 to 124 | now and then 1 or 2 | mostly `AI::CityBuild 2-67-196610` |

So a repair does not heal `AI::CultureAi 8-47-0`: it differs again at the next check.

### How the comparison works, and what it misses

- Only whole turns that both logs have. `rejoin` keeps what a game drew before its restart (`RandCalls.before.csv`), as the game empties the file, and writes down the turns in which the
  player was away (`RandCalls.away`): these are left out. Old runs lack that file, so 123729 (`leave@101`) shows 101 and 102 falsely.
- 184559 (#690, `camps@82+reboot@82+rng@90`), a live test with one draw too many on b, **was missed at first**: the draw was the last one of turn 90, and one log being the beginning of the other was taken for
  absence. Corrected: on its saved logs turn 90 is found, draw 164, "nothing more / testbed". The game itself had repaired it at the turn change, so nothing else in that run shows it.
- The first turn after a start or a load is not looked at: it finds nothing in 131027, where the extra number was drawn on the first turn.
- Test: `test_random.py`, with the 8 saved runs where they exist (5 without #690, 3 with it, and 184559).

## 15:20 Different resolutions from the camp bug alone (1227-140451)

`CIV_BBG=none python3 -u testbed/tools/congress.py 103 save=cong_calm_t81 seed=19 go=1 do=camps@82+camps@83+reboot@90+camps@96+camps@97+camps@98+camps@99+camps@100`
(2 seats, 4 AI, Online, baseline-1). No random number is drawn on one machine only. Turn 101:

| | a (host) | b |
|---|---|---|
| resolutions | **Espionage Pact**, Border Control, Diplomatic Victory | Border Control, **Urban Development**, Diplomatic Victory |
| the result each game logs | Espionage Pact, Border Control, Diplomatic Victory | Border Control, Urban Development (its 4 votes for it), Diplomatic Victory |
| turn 102 | unchanged | silently has the results of a; its vote on Urban Development counted nowhere |

Shown:
- RandCalls.csv, turn 101: the synchronized numbers differ from the 4th draw on, a `Barb Tribe Roll` (among 7 on a, 23 on b). a has drawn two more when the congress opens: a's 1st and 2nd number for
  `World Congress Resolutions` are b's 3rd and 4th.
- The game's own check on turn 102 names `WorldCongress` and `Player::Congress` as out of sync on b.
- Turns 91 to 102 of the four runs without #690: the synchronized numbers differ on 17 of 48 (3, 5, 6 and 3 of 12). On the turn of the congress in 1 of 4: there the congress differed, in the
  other 3 it was equal, though the state differed in one of them (145049, 23 lines).
- 134559 against 135942, same options and seed, without and with #690: desyncs on 7 turns against none.

Concluded, not shown:
- That #690 prevents 140451: by now shown as well as it can be, see 18:50.
- That this is what players saw. The way to it here is made denser than in a match: camps cleared by cheat on 7 turns, one game restarted.

Limits: seat a had been eliminated between turns 90 and 100 in 140451, so a watched and did not vote. The two lists were drawn by the rules of each game, not by the vote, so this
does not explain the difference. `a sees` in the log is what the interface answers; no real screen was looked at.

### 143225: no game was lost, and its desyncs are real

- **The TunerError is an error of the harness.** After the desync BGE reloaded everyone ("player 1 out of sync: the host reloads everyone", last on turns 96 and 100). A load empties the
  interface's Lua, `TB_vote` with it, and `TB_vote + 1` failed after a's vote was taken back. Both games ran, at 14:40, before GeForce NOW started. The second vote of `back_a` was therefore not tested.
- `congress.py` now prepares a game again when it was loaded in between, and says "HARNESS error" instead of "LOST a game" while the games run. It worked in 182312 ("b was loaded again by itself").
- **The 1 to 2 lines a turn are real**, not the comparison: the games' own logs differ (City_BuildQueue turn 89: Bandar Brunei 9.2 against 8.8 production; Player_Stats; values in AI_CityBuild), and the
  game's own check names 12 to 67 archives on every turn, against 1 in 135942. The random numbers of turns 91 to 101 are equal, and so was the congress.
- Cause, concluded: b played without the POL fixes, which change the rules, while a had them. BGE warned on a's screen that this game will desync. The run with the fixes on both sides, 183142,
  has none.

## 13:55 A real cause: the camp bug of BBG (installed 7.5.1, without #690)

1227-134559, `CIV_BBG=none`, `congress.py 104 save=cong_calm_t81 seed=18 go=1 do=camps@82+camps@83+camps@84+reboot@90+camps@100`: camps are cleared (by cheat, as players do by hand), BBG adds
new ones, b's game is restarted on turn 90 as after a crash. Nothing is drawn or changed on one machine only.

- `TerrainBuilder.GetRandomNumber`, which shuffles the tiles for a new camp, is not synchronized: b's restarted game puts the camp elsewhere. Desyncs of the state on 7 of 13 turns.
- `tools/rand_turns.py <run> 90`: on 4 of these 13 turns (93, 95, 97, 103) the synchronized numbers differed too, because the barbarians act differently. A congress on
  such a turn draws from different numbers, as in 131027. On turn 101 itself they were still the same, and **the congress was equal in this run**. The whole chain in one run: 15:20.
- 133517, the first try: equal. Both games had just been started, so their unsynchronized numbers stood at the same place.
- Gone on in 15:20: the same with #690 is clean, and with camps cleared up to turn 100 the numbers differ on 101.

## 13:13 One random number too many, and the players see different congresses

`python3 -u testbed/tools/congress.py 104 save=cong_calm_t100 seed=18 go=1 do=rng@101` (1227-131027, 2 seats, 4 AI, baseline-1, BBG 7.5.1 with #690). At the start of turn 101 b alone calls
`Game.GetRandNum(100)` once, in the same turn the congress opens:

| | a (host) | b |
|---|---|---|
| resolutions | Migration Treaty, World Ideology, Diplomatic Victory | World Ideology, **Border Control**, Diplomatic Victory |
| before the vote | favor and votes of the AIs differ too (769 lines) | |
| turn 102 | results equal: b's game was silently put right to those of the host | b's vote on Border Control counted nowhere |

- So the resolutions are drawn from the game's synchronized random numbers when the congress opens, and the game compares the machines too late, after the vote.
- **The window is that one turn.** The same number too many on turn 100 (132237) changes nothing: the check at the change to turn 101 repairs it (27 archives in 131027, on turn 102,
  among them `WorldCongress`, `Player::Congress`, `City`, `DynamicModifier`).
- RandCalls.csv names the draws: `World Congress Resolutions` and `Random congress resolution target` are the last ones of the turn.
- No desync of the state was reported on turns 102 to 104: afterwards nothing shows it but the screens the players saw.

## 12:35 The alarm of 1227-122113 (turn 101, 22 lines): one game was behind, no desync

- From b's restart on turn 81 up to turn 101 the logs of both games hold the same lines: 1953 of RandCalls, CombatLog 249, AI_Tactical 2146, UnitOperations (146 on turn 101), City_BuildQueue
  481, scores, Player_Stats, AI_Planning. In three AI logs a **ends earlier** (AI_Behavior_Trees 61625 lines, b 61712 on top of the same ones): b was a city-state further.
- The 22 lines fit: the units of player 3 still have all their moves on a and have moved on b. Turn 100 was equal.
- A game e (`grow` of another series) was open beside it. The comparison asked twice, 3 s apart. It now asks for up to 20 s and says so when a game was behind.
- Repeated with the same seed (123729): no desync, clean to turn 103. The control without the restart: the same. In both one game was behind at the start of most turns
  (13 and 16 times), always equal after 3 s. So being behind has nothing to do with the restart.
- The game's own check found something once, just after b was back (12:23:20): two archives `AI::CultureAi` with another hash, "No desynced AutoVariables found". All later
  checks found 0. Not looked into; nobody has checked whether it also happens without BGE.

## 11:30 The alarm of turn 97 (1227-105122) is false

- An eliminated player's game shows a harvested resource in its **interface** (`InGame`) for one turn longer. Its rules (`GameCore_Tuner`) are right.
- `mp_calm_t76` replayed with the same options did not raise it (1227-110821): a survived there. So a was made to die: `weak_a@all` takes its units, neighbours took its city on
  turn 102. Then 4 of 4 runs raised it on turn 103, always tile 58,24: a builder of player 3 harvested cattle there. Interface of a: cattle; interface of b, rules of a and b: none.
- Not only for eliminated players: 120633 showed the same on turn 101 for tile 28,15, all seats alive, after b had rejoined.
- Not BGE's options: 112922 is baseline-1 without `event_speed`. Turn 104: equal again everywhere (112613, 112922). RandCalls, CombatLog, scores, build queues equal, no delta archives.
- In 112323 the rules of a still said cattle when asked. Not explained; that run ended there. `civ.compare` now asks the rules when only tiles differ, for up to 12 s,
  and reports a desync if they still differ.
- Seen on this tile only. The tile of 105122 itself was not kept, so that it was the same thing is concluded, not seen.
