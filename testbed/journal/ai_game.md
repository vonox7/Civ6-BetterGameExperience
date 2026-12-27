# Journal: a match that AIs play alone, and its saves as scenarios

## Now (2026-12-27, 17:55)

- **The match is over: seat 7 (Laurier, Canada, an AI) won on turn 225 by a diplomatic victory.** Run `1227-131542-grow-ai10`. 225 of 225 saves, no gap, 1.5 to 3.8 MB each, 605 MB together, all at
  Online speed, all mods installed; `ai10_end` is the state right after the victory.
- **An AI's seat can be taken by a player, also by both.** No second human seat is needed in the save.
- **Three alarms with two players (turns 76, 102, 211) look false**: one game was behind, see "The three alarms". The matches stopped there, so those scenarios are not done.
- **All six scenarios have run with one player**: four in a LAN match, `late` and `end` as single player games while Steam is offline (`CIV_OFFLINE=1`).
- **Open: five boots with 2 players, only when Steam is signed in again** (the login is taken since 15:04:12):

```bash
for s in mid congress war late end; do python3 testbed/tools/ai_game.py boot $s 2 4; done
```

**Not verified:** `late` and `end` with 2 players or in a LAN match; more than 4 turns from any scenario; the new comparison (`compare`, taken from `testbed-congress`) with two games on this
branch; whether one-player matches go right beyond "it loads, the orders are carried out and turns end".

## Scenarios

Every boot plays 4 turns. In seat a / seat b: era, cities, units (tanks) at the start of the turn, from `ai10.jsonl`.

| name | save | seat a | seat b | wars (pairs of civilizations) | 1 player | 2 players |
|---|---|---|---|---|---|---|
| early | `ai10_t30` | 9 Gitarja: Ancient, 2, 13 | 8 Chandragupta: Classical, 2, 10 | none | ok, 1227-135743 | ok, 4 turns, no difference, 1227-141704 |
| mid | `ai10_t75` | 9 Gitarja: Medieval, 6, 28 | 5 Kupe: Medieval, 5, 21 | none | ok, 1227-143150 | 1 turn, then false alarm, 1227-144334: **again** |
| congress | `ai10_t100` | 2 Jayavarman: Renaissance, 8, 13 | 9 Gitarja: Renaissance, 7, 25 | 2, a and b among them | ok, votes on 101, 1227-145001 | 2 turns with the congress of 101, then false alarm, 1227-150123: **again** |
| war | `ai10_t210` | 2 Jayavarman: Future, 12, 36 (3) | 4 Kublai Khan: Future, 13, 28 (4) | 7, a and b among them | ok, 1227-150249 | 1 turn, then probably false alarm, 1227-150454: **again** |
| late | `ai10_t217` | 1 Dido: Future, 11, 35 (6) | 5 Kupe: Atomic, 7, 42 (6) | 7 | ok as single player, turns 220 to 223, 1227-173923 | **not run** (no Steam) |
| end | `ai10_t222` | 7 Laurier, the later winner: Future, 8, 28 | 2 Jayavarman: Future, 13, 47 (1) | 7, a and b among them | loads, but the victory comes before the player's first full turn, 1227-174349; from `ai10_t219` ok, turns 222 to 224 and the victory on 225, 1227-174844 | **not run** (no Steam) |

`late` and `end` with one player: `CIV_OFFLINE=1 python3 testbed/tools/ai_game.py boot late 1 4`, `... boot ai10_t219 1 4 7`. That way starts 2 to 3 turns after the save, see "Single player" below.
RUNS.md calls the two runs that reach turn 225 STUCK: the match is over there, and the victory of seat 7 is read from the game.

Not checked: whether a and b of `war` are neighbours. From turn 76 on most turns with one player were ended by force after 5 s (research or civic not chosen by the bot): no times to use.

## Commands

From the worktree `.worktrees/ai-game` (branch `testbed-ai-game`):

```bash
python3 testbed/tools/ai_game.py grow ai10 251 seed=20261227   # new match, or on from the newest saves/ai10_t<turn>: also the way to resume
python3 testbed/tools/ai_game.py show ai10 10                  # cities, units, techs, civics, score, wars every 10 turns
python3 testbed/tools/ai_game.py boot ai_t49 2 4 2 4           # 2 players, 4 turns, a in seat 2, b in seat 4
python3 testbed/tools/ai_game.py boot ai_t49 1 5 3             # 1 player, 5 turns, in seat 3
```

Stop with `kill -TERM` on the Python process. `grow` uses game e and lets other runs go first after every 300 s of play, frozen meanwhile. Saves: `saves/ai10_t<turn>`, settings
`saves/ai10.txt`, one line a turn with the numbers of every civilization `saves/ai10.jsonl`. Its output: `BetterGameExperience/testbed/ai_game/grow.log`.

## How a seat is taken

In the lobby of the loaded save each player asks for the seat (`Network.RequestPlayerIDChange`, the swap button of the lobby). a does so first; b then joins, lands in the free seat 0 and
moves on. The seats left go to the AI by themselves, or `boot` gives them back.

## Settings, read back in the running game (12:03, first version; the new one uses the same command)

GAMESPEED_ONLINE, MAPSIZE_LARGE 96x60 (made for 10), Pangaea.lua, map seed 20261227, game seed 20261228. **10 civilizations, counting seat 0, which is on autoplay**, 15 city-states (the default of
that size), 0 plots of natural wonders, disasters 0, every victory on, last turn 251, difficulty Prince (the default) for all. BBG 7.5.1 and BBM 1.40.2, all installed; 25 mods.
Leaders: Qin, Dido, Jayavarman, Hojo, Kublai Khan (Mongolia), Kupe, Tamar, Laurier, Chandragupta, Gitarja. The lobby fills only 8 seats whatever the map: the script adds two AIs.

## Results

| run | save | players, seats | result |
|---|---|---|---|
| none (11:33) | `ai_t49` | 2, seats 2 and 4 | on the map; then an error of the script (no `LoadScreen` in the game any more), fixed |
| none (11:37 to 11:39) | `ai_t49` | 2, seats 2 and 4 | **the lobby never started** although both had asked to be ready; see "The lobby that did not start" |
| none (13:27 to 13:29) | `ai10_t12` | 2, seats 0 and 5 | the same again |
| `1227-134025-play` | `ai10_t12`, saved during autoplay | 2, seats 0 and 5 | ok, 4 turns, no difference |
| `1227-120044-play` | `ai_t49` | 1, seat 3 | **STUCK at turn 52** after 2 turns |
| `1227-120457-play` | `ai_t49` | 2, seats 2 and 4 | ok, 4 turns, no difference; each has its own civilization and its orders are carried out |
| `1227-121930-play` | `ai_t49` | 1, seat 3 | ok, 5 turns; turns 52 to 54 ended by force |

- **Why 1227-120044 got stuck:** the test, not the game. The end of the turn was held by `ENDTURN_BLOCKING_UNITS` (units that want orders), seen when the same turn was played again in
  1227-121930; `play` pressed "end turn" once and waited. It now names what holds the turn after 5 s, chooses a dedication if that is it, and ends the turn by force (Shift+Enter).
  Such turns count 5 s too long: do not use them as times.
- **The lobby that did not start (2 of 4 tries):** b lands in some seat before it moves to its own. The host sometimes goes on showing the seat b left as taken by a human, who never gets ready.
  Seen in both failures. `boot` now gives such seats back to the AI; it was needed and worked in 1227-134025. A person who swaps seats in the game's own lobby may meet the same.

## Pace of the match (seconds a turn, all played by AIs, waiting for the lock not counted)

| turns | mean | slowest |
|---|---|---|
| 1 to 50 | 2.9 | 6.6 |
| 51 to 100 | 3.8 | 8.7 |
| 101 to 150 | 4.8 | 8.3 |
| 151 to 200 | 4.6 | 7.3 |
| 201 to 225 | 6.1 | 9.9 |

Read once a second or so, and other games ran beside it at times: rough numbers, no benchmark. The cost of the save alone was not measured in this way of running.

## The three alarms with two players (checked from the logs, 15:25)

The comparison asked twice, 3 s apart. It now asks for up to 20 s (`compare`, from `testbed-congress`). In all three the logs of the simulation (RandCalls, UnitOperations, CombatLog, City_BuildQueue,
Player_Stats, 16 AI logs) hold the same lines in the same order up to where one ends.

| run | who was behind | logs | what differs in the state |
|---|---|---|---|
| 1227-144334, turn 76 | a | equal to the end, 374 RandCalls | barbarians have not moved on a, the two human seats have no moves back yet |
| 1227-150123, turn 102 | a | a ends earlier: 484 RandCalls, b 489 with the same 484 first | a was at city-state 21, b at 22 |
| 1227-150454, turn 211 | b | equal to the end, 331 RandCalls | only seat 9 and those after it: b was still at seat 9, a at the barbarians |

- The first two are false. **The third very probably too, one thing is open**: `AStar_GC.log` of b holds 8 path searches more (units of AIs); in the other two runs that log has the same lines on both.
- The game's own check reported 0 differences, but it runs once at the change of turn, before the moment of the alarm: it does not cover these states by itself.
- No match was seen to be equal again after its alarm: they ended there. The repeats are the proof.
- Steam lost its login at 15:04:12 ("Logged In Elsewhere"). Of these runs only 1227-150454 was open then; it had started at 15:03:36 and ended at 15:05:10. No effect seen, not excluded.
  `late` and `end`, 1 and 2 players (15:05 to 15:09), ended before a game started: "Steam is not logged on". Each of these four asked macOS to open Steam, as `civ.steam()` always does.

## Single player from these saves (17:20 to 17:50)

- **The saves hold no human seat**, as they were written during autoplay. In a LAN lobby the seat taken becomes a human's. After a single player load nobody is: the turns run by themselves (217 to 227
  within a minute), although `AutoplayManager.IsActive()` says false. Runs 1227-172242 ("ok" in RUNS.md) and 1227-172604 are therefore worth nothing as tests of a player.
- Switching autoplay off does not help (tried, 17:31 and 17:35). **One turn of autoplay with `SetReturnAsPlayer(seat)` does**: that seat is then human and active, any seat. It costs 2 to 3 turns.
- For bench or `human_turns.py` from these saves the same step is needed.
- The bot gave its orders before its turn had begun in large matches: no unit got an order on turns 76, 101 and 211 of the one-player runs of the afternoon. `play` now waits up to 15 s for the
  turn of the player; since then units move every turn.

## Findings

- 12:29: **The seat on autoplay hardly played when autoplay ran one turn at a time** (`1227-120236-grow-ai10` and its continuation). On turn 49 seat 0 had 1 civic, 7 techs, 1 city, score 42;
  the others 6 to 11 civics, 9 to 12 techs, mostly 3 cities. Its civics stood at 1 from turn 9 on. Guess: at the return to a human the AI loses its turn for such choices.
  Now autoplay runs on without a break and the game saves itself at `TurnBegin`.
- 12:45 to 13:11: **`AutoplayManager.SetTurns(0)` does not mean "without an end"**: autoplay ended after one turn, and the script set it on again only after 60 s. 8 turns took 25 minutes, unnoticed until
  the coordinator looked: the wait was for turn 10 only, without a look in between. Now it gets the number of turns left, is set on again within about 1 s, and `grow` ends by itself above 20 s a turn
  over 5 turns (45 s from turn 100 on; waiting for the lock not counted).
- Cost of a save with one-turn blocks: about 1.4 to 2.7 s a turn to play, 1.8 to 2.4 s on top for the save (written and copied, turns 2 to 49).
- `play` with one player compares nothing: it only shows that the save loads and turns end.
