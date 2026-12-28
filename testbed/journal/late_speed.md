# Shorter wait after the end of a turn, late in the game

Branch `testbed-late-speed`, worktree `.worktrees/late-speed`, game c. Goal: less waiting late in the game, without racing scenery.

## Now

- `event_limit=350` works on late_t136: **5.20 -> 4.06 and 4.11 s a turn** (6 turns each, one control run, same hour), final state the same
  (5d001b4e7ea4). No animation holds a turn above 350 ms any more. Scenery keeps its time: 7198 ms of it in 7199 ms (turn 137).
- Build `late-3` (`late-2` has the wrong turn and player in the `slow_log` lines, otherwise the same).
- The player tries it: `CIV_OFFLINE=1 python3 testbed/tools/play.py late_t136 event_limit=350,background_saves=on,slow_log=350 late-3`.
- **Series done** (16 runs, 17:19 to 18:07, `BUILD=late-3`, single player, end states equal per save: 5d001b4e7ea4 and 9538442a030e). Seconds a turn, both rounds:
  normal 5.22 / 5.23 (late_t136) and 6.45 / 6.56 (late_t121); `event_limit=350` 4.07 / 4.08 and 4.42 / 4.42; `event_speed=8` (units only)
  3.64 / 3.63 and 3.87 / 3.80; whole picture 8x (`early-ai-1`) 3.69 / 3.67 and 3.80 / 3.81. Other games ran between the runs, never beside them.
- `slow_sum.py -late- 1227-171900`: over 350 ms only fights of two apostles (max 850 ms), walks of apostle (610), missionary (575), infantry, great musician,
  great writer, artillery, and computing (max 479 ms). No "unknown".
- **Next step**: the player judges how it looks. Then gentler, as it is, or `event_speed=8` for units; after that two players and a review.
- What is left in 4.1 s: computing 2.1, animations 0.7, handover 0.65. AI 2 and AI 4 are the longest, up to 0.47 s each.
- Not verified: the look in motion, wars with many fights, a leader's talk during it, multiplayer.

## Options (rollover_proxy.cfg, all off by default)

| option | what it does |
|---|---|
| `event_limit=350` | Moves and fights at normal speed while they hold a player's end of turn for up to 175 ms, then 8 times faster |
| `event_speed=N` | Moves and fights N times faster at once. No longer the whole frame: scenery, water, leaders, icons keep their time |
| `event_speed_moves=N`, `event_speed_fights=N` | One of the two apart |
| `slow_log=350` | A line for each thing that holds the end of a turn for 350 ms or more, and one line a turn with all sums |
| `event_diag=on` | Every wait frame by frame (`evdiag ...`), for a test only |

`slow_log` and `turn_log`: `turn_log` stays, `wait_curve.py` needs its computing time of each player. For runs in general `slow_log` is enough.

## What was found

- **Where units get their time** (exe): moves in `0x101471394`, fights in `0x1014532e0` from `view + 0x18`. Nothing else reads them there.
- **Events of one player already play at the same time**, up to 22 were held at once. An event waits (`0x1011f3ad8`) only for one with the same unit,
  city or district, or if one of the two is a barrier (flags & 2). Tiles are not compared.
- **What is left is the chain of one unit**: several short moves after each other. Median of one animation of others 94 ms, 17 of 193 above
  350 ms, but the longest block of a turn is 0.6 to 1.5 s (1227-141739).
- **The game begins no event while Game Core computes** (`0x1011e409c`). So asking for the next player early lets only the animations
  already begun go on.

## Playing all animations at once: at most 2.0 s, not reachable cheaply

`overlap_model.py` on 1227-141739 (late_t136, 6 turns, one run), seconds from the end of the turn to the start of the next one, computed:

| | s a turn | saves |
|---|---|---|
| as now (computing 1.93, held 2.30, rest 0.50) | 4.73 | |
| next player asked for early, as the game allows it | 4.33 | 0.40 |
| the same, if events could begin while Game Core computes | 3.17 | 1.56 |
| animations of all players independent | 2.69 | 2.04 |
| no single animation above 350 ms | 4.39 | 0.34 |
| no player's animations above 350 ms together | 3.66 | 1.07 |
| `event_limit=350` | 3.41 | 1.32 |

The rows are upper limits. The third and fourth need events to begin while Game Core writes its state, which the game avoids on purpose.

## Entries

- **2026-12-27 16:40** Offline runs (`CIV_OFFLINE=1`), build late-2 then late-3: 1227-163118-late-control-d 5.20 s, 1227-163335-late-limit-d
  4.06 s, 1227-163544-late-limit-d 4.11 s. Held by animations: 1.91 s a turn in the control, 0.73 s with the limit. The model said 3.41 instead of 4.73:
  1.32 s less, measured 1.1.
- **2026-12-27 15:30** `event_overlap` removed, `event_limit` built, `slow_log` finished.
- **2026-12-27 14:17** 1227-141739-overlap-d2: 5.10 s a turn, state 5d001b4e7ea4. The request never went out: 0 of 248 tries. The function
  also wants Game Core's half of the queue empty, and there the same player's later events waited (245 of 248: the next move of a unit that still
  moved). So this run is a control, not a test.
- **2026-12-27 13:58** 1227-135801-overlap-d1: 5.18 s, same state. The option was not even installed (fingerprint), see below. Also a control.

## Failed ideas

- `event_overlap` (commits b80c466, a93c7f3): next player asked for while units move, by letting the main thread's half of the queue look empty.
  Never took effect, see above. Making it work gains at most 0.40 s and leaves the interface's copy old for several players: not worth it.
- Time for the whole frame (`event_speed` until 2026-12-27): also speeds up leaders, scenery, icons. The player turned it down.

## Lessons

- While the events of a player play, Game Core has already activated the next one. The turn's number is at +0xc8 of the live state, not +0xe0.
- `quick_updates` detours `0x10138f850` first: a second hook there must not check the first 16 bytes. The log says "not installed", so read
  the lines of the start before the times.
- A run without the expected effect: first count how often the option acted.
