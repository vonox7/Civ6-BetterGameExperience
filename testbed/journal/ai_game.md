# Journal: a match that AIs play alone, and its saves as scenarios

## Now (2026-12-27, 13:20)

- **An AI's seat can be taken by a player, also by both.** No second human seat is needed in the save. Shown on `ai_t49` (6 civilizations, made by `civ.py grow`).
- **The match `ai10` runs, third start, since 13:17:36.** Autoplay goes on without a break, the game saves itself at the start of every turn. Pace: about 2.2 s a turn up to turn 34, a save for
  every turn so far. Seat 0 plays: 6 civics on turn 34, the others 3 to 6.
- Next: turn 12 booted with two players (queued), check at turn 50, play until a victory, choose and boot about 6 scenarios.

**Not verified:** that saves written during autoplay load. No save from the middle or the end of a match with 10 civilizations has been booted.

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
moves on. The seats left go to the AI by themselves.

## Settings, read back in the running game (12:03, first version; the new one uses the same command)

GAMESPEED_ONLINE, MAPSIZE_LARGE 96x60 (made for 10), Pangaea.lua, map seed 20261227, game seed 20261228. **10 civilizations, counting seat 0, which is on autoplay**, 15 city-states (the default of
that size), 0 plots of natural wonders, disasters 0, every victory on, last turn 251, difficulty Prince (the default) for all. BBG 7.5.1 and BBM 1.40.2, all installed; 25 mods.
Leaders: Qin, Dido, Jayavarman, Hojo, Kublai Khan (Mongolia), Kupe, Tamar, Laurier, Chandragupta, Gitarja. The lobby fills only 8 seats whatever the map: the script adds two AIs.

## Results

| run | save | players, seats | result |
|---|---|---|---|
| none (11:33) | `ai_t49` | 2, seats 2 and 4 | on the map; then an error of the script (no `LoadScreen` in the game any more), fixed |
| none (11:37 to 11:39) | `ai_t49` | 2, seats 2 and 4 | **the lobby never started** although both had asked to be ready; cause unknown, not seen again |
| `1227-120044-play` | `ai_t49` | 1, seat 3 | **STUCK at turn 52** after 2 turns |
| `1227-120457-play` | `ai_t49` | 2, seats 2 and 4 | ok, 4 turns, no difference; each has its own civilization and its orders are carried out |
| `1227-121930-play` | `ai_t49` | 1, seat 3 | ok, 5 turns; turns 52 to 54 ended by force |

- **Why 1227-120044 got stuck:** the test, not the game. The end of the turn was held by `ENDTURN_BLOCKING_UNITS` (units that want orders), seen when the same turn was played again in
  1227-121930; `play` pressed "end turn" once and waited. It now names what holds the turn after 5 s, chooses a dedication if that is it, and ends the turn by force (Shift+Enter).
  Such turns count 5 s too long: do not use them as times.
- **The lobby that did not start:** `launch` now asks it to look again after 12 s and prints what it says. Whether that cures it is not known.

## Findings

- 12:29: **The seat on autoplay hardly played when autoplay ran one turn at a time** (`1227-120236-grow-ai10` and its continuation). On turn 49 seat 0 had 1 civic, 7 techs, 1 city, score 42;
  the others 6 to 11 civics, 9 to 12 techs, mostly 3 cities. Its civics stood at 1 from turn 9 on. Guess: at the return to a human the AI loses its turn for such choices.
  Now autoplay runs on without a break and the game saves itself at `TurnBegin`.
- 12:45 to 13:11: **`AutoplayManager.SetTurns(0)` does not mean "without an end"**: autoplay ended after one turn, and the script set it on again only after 60 s. 8 turns took 25 minutes, unnoticed until
  the coordinator looked: the wait was for turn 10 only, without a look in between. Now it gets the number of turns left, is set on again within about 1 s, and `grow` ends by itself above 20 s a turn
  over 5 turns (45 s from turn 100 on; waiting for the lock not counted).
- Cost of a save with one-turn blocks: about 1.4 to 2.7 s a turn to play, 1.8 to 2.4 s on top for the save (written and copied, turns 2 to 49).
- `play` with one player compares nothing: it only shows that the save loads and turns end.
