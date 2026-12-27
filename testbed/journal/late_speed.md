# Shorter wait after the end of a turn, late in the game

Branch `testbed-late-speed`, worktree `.worktrees/late-speed`, game c. Goal: less waiting late in the game, without racing scenery.

## Now

- Built, unit tests pass, **not yet seen in the game**: `event_limit`, `event_speed` for units only, `slow_log`. Build `late-2`.
- No launch until the coordinator allows it (2026-12-27: the player's GeForce NOW holds the Steam login).
- **Next step**: `bash testbed/tools/late_speed_runs.sh first`, then read the `slow:` lines (unit names there? `unknown`?), compare
  `scenery_ms` with `total` in the `evdiag turn` lines, look at the pictures. Then `... series` and `slow_sum.py -late-`.
- After that: a build for the player, to be opened with `play.py`: `event_limit=350,background_saves=on,slow_log=350`.
- Not verified: all gains below except where a run is named (they are computed), the look, late_t121, multiplayer.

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

- `quick_updates` detours `0x10138f850` first: a second hook there must not check the first 16 bytes. The log says "not installed", so read
  the lines of the start before the times.
- A run without the expected effect: first count how often the option acted.
