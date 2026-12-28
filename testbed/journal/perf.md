# Journal: turn times

## Now (2026-12-28): the options on `speed`, a branch of all-fixes

- **Our late single player times had the camera in the wrong place** (found 2026-12-28, 20:00). `civ.load` clicked the load screen away before its button, and the camera stayed at (0, 0), the
  middle of the map, over the land of others. Since 19:00 it waits for the button, and the camera is on the own unit, as for a player. Only what the camera sees holds the turn. late_t136, 6 turns,
  build speed-4, one run each, same end state (5d001b4e7ea4) in all five:

  | camera | `event_limit` | s a turn | of it animations | run |
  |---|---|---|---|---|
  | middle of the map (`CIV_EARLY_CLICK=1`) | 0 | 5.78 | 1.91 | 1228-195310 |
  | middle of the map | 350 | 4.46 | 0.73 | 1228-195441 |
  | own unit, as after a normal load | 0 | 4.37 | 0.61 | 1228-194659 |
  | own unit | 700 | 4.34 | 0.55 | 1228-194823 |
  | own unit | 350, the new default, not named in the cfg | 4.19 | 0.38 | 1228-194947 |

  So the "27 %" and "32 %" of `event_limit` hold for a camera over many units of others; right after a load it is about 4 %. In the game that the user played with 350 (1228-193257) animations still
  held 0.7 to 2.2 s a turn: a player's camera sees more than ours does now. Computing is the same everywhere (2.35 to 2.41 s).
- **What an autosave costs on this Mac (M4 Pro, 28 Dec, the user asked):** turn 136 to 141, 2.8 MB: with `background_saves` it holds the turn for 0.10 s, and 0.30 s of compressing and writing run beside the game. Without it the turn takes 0.34 s longer (4.40 to 4.06 s, normal view),
  so about 0.45 s in all; 0.52 s in `verify` mode, which does more. Smaller games (1.1 to 1.4 MB: turns 1 to 59, and the `cong*` matches to turn 119): 0.04 to 0.05 s held, 0.08 to 0.14 s beside the game. The size of the game decides, not the turn number alone.
- **`event_limit` in the options tab** (branch `animation-limit`): off, 700, 350 ms, Interface, Apple silicon only. Tried in the game with build pr-animation-limit: shown, chosen, written, active after the
  restart. Every test game now runs with 350 unless its cfg names `event_limit` or an `event_speed`; builds that do not know it do not get the line.
- **Event type 0x84 is a leader who talks to the player**: 4 waits of 1.3 to 3.5 s in 1228-193257, and DiplomacyManager.csv has exactly 4 statements to player 0 in the same turns, from the same players
  (praise, a deal and its answer, a warning), none in turn 139, which has no such wait. By comparing the logs, not read in the exe. For the player to see: left alone. Our runs switch talks off, so they never showed it.
- Seen on the way, on main too: Confirm in the options screen ends in an error in `savePingPrefs` (`proxy/src/mods/pings/prefs.lua`): `tonumber(UserConfiguration.GetValue(..))` without a value. The settings of the
  tab are already written by then; the volume and keys of the pings are not kept. Not fixed here.
- Build `speed-1` (6b39d6c). Three commits, all off by default, macOS arm64: `background_saves` (6b5b1dd), `event_limit` with `event_speed`,
  `event_speed_moves`, `event_speed_fights` (fb6cf20), `slow_log` (6b39d6c). Not brought over, and not needed: parallel_saves, quick_updates, event_overlap, early_ai, event_diag.
- Unit tests of both crates pass on arm64; `cargo check` passes for x86_64-pc-windows-gnu and x86_64-apple-darwin.
- **verify: 6 of 6 autosaves byte-identical** in this build (1228-165106-sp-verify-late_t136, turns 136 to 141).
- Tools: `autosave_check.py` (quit and load while an autosave is written, load of the autosaves), `late_speed_runs.sh steps`.
- **Two players, 12 turns each, build speed-1** (`slow_log`, turns whose wait is above 1 s, mean in s; one run each, and matches do not repeat exactly):

  | run 1228- | save | option | host: wait / animations / computing | other player: wait / animations | desync |
  |---|---|---|---|---|---|
  | 171626 | mp_calm_t76 | none | 1.62 / 0.03 / 0.94 | 1.58 / 0.17 | none |
  | 172738 | mp_calm_t76 | background_saves=on, host only | 1.43 / 0.05 / 0.73 | 1.37 / 0.17 | none |
  | 174428 | mp_calm_t76 | event_limit=350, both | 1.59 / 0.03 / 0.92 | 1.51 / 0.11 | none |
  | 173003 | cong_calm_t101 | event_limit=350, host only | 1.86 / 0.13 / 1.04 | 1.77 / 0.22 | none |

  Random numbers equal on all turns compared. **`event_limit` gains nothing with two players**: animations hold these turns 0.03 to 0.2 s, and it only acts
  after 175 ms. What is left there is computing (1.0) and handover (0.6). `background_saves` held the host for 39 ms each turn; computing fell by about 0.2 s.
- **Loading a save from a running game: the crash was ours, neither BGE's nor the game's.** `civ.load` clicked the load screen of the *first* load away as soon as the turn
  number could be read, before its button is there. A player cannot do that. If it waits for the button (1.3 s more), a load through the game's menu runs through (1228-183915; 1228-190031: loaded in 12 s, turns 136 and 137 in the control's states, build speed-2).
  Why (read in the exe): the event "game started" sets a flag of `LoadGameViewState` (`+0x4d8`, at `0x101397bbc`), and each step of that state updates the view while it is set. Only a step clears it, once the view
  is ready; `Begin` does not. A load screen closed too early leaves it set. The next load then updates a view that is already shut down: its shutdown (`0x10138e614`) has set the camera's settings to null
  (`[camera+0x290]`, cleared by `0x1011c5c58`), and `0x1011c7b98` reads through that. SIGSEGV at 0x18, `0x11c7b98` <- `0x11c74e4` <- `0x1390b34` <- `0x1398838`, with BGE and without.
  `civ.load` now waits for the button; `CIV_EARLY_CLICK=1` brings the old way back.
  The crashes (all with the early click):

  | run 1228- | build | how it was loaded | options | result |
  |---|---|---|---|---|
  | 171100 | speed-1 | `LoadGame` in the handler of LocalPlayerTurnBegin | background_saves, slow_log | crash |
  | 172403 | speed-1 | the same | slow_log | crash |
  | 174151 | speed-1 | `LoadGame` by the tuner | background_saves, slow_log | crash |
  | 175246 | speed-1 | `LeaveGame`, `LoadGame` by the tuner | background_saves, slow_log | crash |
  | 175432 | main-fed7526 | `LoadGame` in the handler | slow_log is unknown to it | crash |
  | 180736 | speed-1 | the game's load menu: save chosen, its "Load" and "Yes" functions | none | crash |
  | **181113** | **no-bge** | the load menu | no BGE | **crash** |
  | 181248 | speed-1 | the load menu, after 12 s of rest | none | crash |

  Three earlier versions of this entry (the handler, the missing `LeaveGame`, perhaps the game itself) were wrong. The run without BBG was not needed any more.
  For the loop: a load inside the running game takes 8 s, without a restart of the game.
- **`background_saves` after the review** (build speed-3): a lost autosave is told in the game, by the panel for gossip and lost connections, in single player too (1228-190209, picture `message.png` in the
  run; the rename was made to fail by a folder of that name). The game wrote the next autosave itself. `verify`: 4 of 4 equal (1228-183420) and 4 of 4 (1228-184751), build speed-2.
  **`Events.StatusMessage` must not be sent from a script of ours**: sent inside the handler of another event it hung the game, 2 of 2 (1228-184924, `hang.sample` in 1228-185845): Game Core waits for the lock
  of the event queue, a job for Game Core's Lua lock, the main thread for the job. INFERRED: an error in the call leaves the lock taken. The block now calls the panel's own function: no hang (1228-190209).
  Load asked for in the menu while an autosave is written (held 8 s): waits 2943 ms, loads, turns 136 and 137 in the control's states, all files whole (1228-191211); kill: 1228-191415. Both build speed-3.
- **City-states in one batch (`batch_city_states`): dropped.** Two players, `mp_calm_t76`, 24 turns, build `bundle-1`, on the host only (1228-190909) against off (1228-191703). No desync, random numbers equal.
  Host, turns 77 to 83: wait 1.49 s with and 1.49 s without, city-states 0.46 s in both; turns 76 to 96: 1.52 and 1.53 s. **It never acted**: installed on the host, but not one line "player 6 and the next 8", which single
  player writes every turn (1227-122859). Why its condition (`passes`) is not met in a network game was not looked into. So this says nothing about what a batch would save there, only that the option as it is
  saves nothing. Not brought to `speed`, no branch `city-batch`: it also needs `early_ai_mac.rs`, which was left out on purpose.
- **`background_saves`, files when the game is left while one is written** (`autosave_check.py`, writing slowed down): quitting waits for it (3635 ms, 1228-174021);
  a load asked for in the menu waits (2986 ms, 1228-181400) and the three autosaves are whole; the one written meanwhile loads later with the control's state on turn 138, and the
  game goes on (1228-181805); killed while one is written: nothing under the final name, the others whole, one temporary file (1228-181805), which the next start removes (1228-181908).
  Not shown: playing on after a load from a running game, see the crash above.
- Branches cut from main fed7526: `background-saves` (text in `upload/pr-background-saves.md`) and `animation-limit` (`event_limit` and its relatives, **the user has to look at it in play before it is
  proposed**: moves and fights run 8 times faster after 175 ms).
- **Late single player turns** (late_t136, 6 turns each, Online speed, offline, build speed-1, runs taken in turn; mean wait per turn, about 0.33 s of it is our script asking):

  | options | run 1 | run 2 | mean |
  |---|---|---|---|
  | none | 5.68 s (1228-170457) | 5.65 s (1228-174558) | 5.67 s |
  | `background_saves=on` | 5.28 s (1228-171800) | 5.28 s (1228-175604) | 5.28 s, -7 % |
  | `background_saves=on`, `event_limit=350` | 4.10 s (1228-173143) | 4.21 s (1228-180220) | 4.16 s, -27 % |

  All six end in the same state (5d001b4e7ea4).
- **Orderly quitting takes more than 3 s** before the game ends its process, so an autosave (0.3 s) is always done by then. To see the wait at `exit`, the writing was held for 8 s.

## Now (2026-12-27)

- **Which animations hold a late turn** (run 1226-233913, `late_t136`, 6 turns, no speed option; evaluated 2026-12-27): 165 waits, 15.5 s, about 2.6 s a turn. No slow kind of unit: the longest
  single wait is 0.63 s, the longest tenth makes 39 % of the time. By the first unit of each wait: apostles 3.4 s (one religious fight in it), traders 2.0, builders 1.9, missionaries 1.6, biplanes 1.5.
  So more than half is units that do not fight. Units of others on the map: 54 (`ai_t2`), 178 (`ai_t49`), 293 (`multi_t76`), 383 (`late_t136`). Several units can share one wait. No such log for early turns.
- **00:25, 2026-12-27: autosave in the background and `quick_updates` on `late_t136`, all with `event_speed=8`.** Build `perf-v5` (554744f, branch `testbed-perf-v3`), 6 turns
  ended by the human, `parallel_saves=off`, final state 5d001b4e7ea4 in every run.

  | run | background_saves | quick_updates | s a turn |
  |---|---|---|---|
  | verify2 | verify (the game still waits for its own save) | off | 4.13 |
  | A2 | off | off | 4.06 |
  | B1 | on | off | 3.70 |
  | C1 | off | on | 3.99 |
  | D1, D2 | on | on | 3.59, 3.65 |

  Both together 0.47 s less (4.09 to 3.62 s, 12 %), nearly all from the save; `quick_updates` 0.1 s or less, near the noise. The autosave holds the game for 0.11 s
  instead of 0.53 s. Against the 5.62 s without any option (one run, build evdiag): about 36 % less.
- **`background_saves=verify`: 7 of 7 autosaves byte-identical to the game's in the game.** In the first try (build `perf-v4`) 7 of 7 differed: the check mode recorded input twice
  when the output buffer was full. Only the check was wrong; test added, fixed in `testbed-save-bg`.
- **The tuner is slow:** an answer takes 0.33 s, and each time above ends with one. So every time is too long by an unknown part of about 0.3 s, perhaps more at the start.
  The differences are not affected. To know the real wait: take start and end from the log of the game.
- **23:50: where 4.15 s of a turn go with `event_speed=8`** (run 1226-234345, `late_t136`, 4 turns ended by the human, `CIV_PROFILE=1`; hardly slower than
  the 4.06 s without the profiler, so the times can be used here). One run.

  | part, per turn | s | what could be done |
  |---|---|---|
  | Game Core computes the players, one after the other | 1.85 | `9f6578` holds 1.54 of it: `AI::Control::Manager::DoTurnActivate` (3db308) 0.83, a5a1d8 0.38, 3dbcb8 0.32 (both unnamed). Spread thin: no function has more than 0.1 s of its own |
  | autosave, on the Game Core thread | 0.52 | 0.43 of it is zlib: `parallel_saves` (measured only on `multi_t76`: no gain) |
  | animations of others, sped up 8 times | 0.59 | hide them |
  | Game Core idle without a held event | 1.19 | 0.27 of it before anything is computed and 0.13 at the end, nearly the same in every turn; the rest between the players: `quick_updates` for a part |

  Corrected 2026-12-27: the first version of this table had 0.45 s of own moves in it. They are played **before** the timed window: the first Shift+Enter ends the turn, own
  units move, one has movement left, the turn comes back, and the script counts from its next press. The live turn flag is on as well meanwhile, not only the copy.
  Even without any waiting 1.85 s of computing stay: 10 times faster needs the AI's computing to shrink, or to run during the player's turn.
- **23:42: a gain for a real player. The human ends the turn (Shift+Enter), time until the turn is theirs again: 5.62 → 4.06 s with `event_speed=8`
  (28 % less), final state identical (5d001b4e7ea4).** One run each, 6 turns (136 to 141), `late_t136`, build `evdiag` (0c3667e and logging),
  `tools/human_turns.py`. Every turn was faster (4.0 to 4.2 s against 4.6 to 6.7 s).
- Why `es-fixed1` showed nothing: during autoplay there is no local player (-1), and then the option does nothing. **Autoplay cannot measure it.**
- Without the option about 2.6 s a turn are held by animations, nearly all moves; with it about 0.6 s (own units not counted, see the correction above). The remaining 3 s or so are not animations.
- **Correction, 23:25: the corrected `event_speed` gains nothing on `multi_t76`.** The version measured in `ab3` tested for World Builder, not for a
  human's turn (entry `+0x1b0`), so it also sped up player 0's own moves, and it clashed with `wmd_accel`. Corrected: `0c3667e`, branch `event-speed`.
  Series `es-fixed1`, build `event-speed-0c3667e`, 5 turns, alternating: off 6.10, 6.09 s; 8 times 6.15, 6.09 s; all four end in 7fa12311269d. The log
  confirms the hook. The user watched: only the natural disaster ran faster. Why is open: the turn-active flag may stay on while others move,
  or all waits here are for player 0's units. That build has no `quick_updates`, `parallel_saves` or job queue.
- Old version (perf-v2) only: **`event_speed=8` halves a turn on `multi_t76`: 6.14 → 3.06 s, state identical in 3 of 3 rounds** (series `ab3`, below). Nothing runs; ask the user before starting games.
- Next: the same on a second, later save; look at the game with event_speed on; split `a7149dd` for a review.
- **Not verified**: loading a save written by `parallel_saves`; multiplayer; how `event_speed` looks; review by another agent; time until the
  human can play. `quick_updates` and `event_speed` are arm64 only.

## 21:57 to 22:15 Series ab3: each option alone (14 starts, none lost)

`speed_series.sh ab3`, perf-v2, 5 turns (76 to 80), 3 alternating rounds, mains power, load 4.1 to 7.0. Report: `perf/ab3_report.txt`.

| variant | runs 1226- | mean of the 3 runs | gain in each round, s a turn | state |
|---|---|---|---|---|
| off | 215922, 220440, 221003 | 6.09, 6.17, 6.15 = 6.14 s | | 7fa12311269d |
| parallel_saves | 220046, 220606, 221128 | 6.10, 6.10, 6.13 = 6.11 s | -0.01, 0.06, 0.03: noise | the same |
| quick_updates | 220211, 220732, 221253 | 6.00, 5.96, 5.95 = 5.97 s | 0.09, 0.21, 0.20 | the same |
| event_speed=8 | 220335, 220857, 221417 | 3.06, 3.09, 3.03 = 3.06 s | 3.03, 3.08, 3.12 | the same |

- Trial, 2 turns, one run each: all on 2.53 s (215721), all off 4.88 s (215816), both f8167c09997c.
- All 14 runs clean with the notification workaround. Camera moves to fights and moment animations were off in all variants.
- Limits: autoplay also moves the human's units, so animations count more than in a real match; one save; no network.

## 21:43 to 21:53 Why every bench of multi_t76 died (4 starts)

| start | run | build | result |
|---|---|---|---|
| 1 | 1226-214318 | baseline | 2 turns, then no answer. Sample: the logic thread (WinMain) is in one function for all 1522 samples |
| 2 | 1226-214737 | baseline + `hangprobe` | the same hang, then the libmalloc crash, now also on the baseline |
| 3 | 1226-215055 | baseline, notifications cleared completely | ok, state read, no crash on quitting |
| 4 | 1226-215238 | perf-v2, all options on, cleared too | ok, no crash on quitting |

- **Where** (measured): `Control:RegisterCallback` (exe `0xa82d10`), inserting into the control's table of callbacks (`0xa86fa0`). It searches
  an empty slot for ever: capacity 4, count 0, yet all 4 slots hold foreign numbers. `malloc_size` of the block of values is 0, so it is not
  allocated any more: the control was destroyed. While it searches, it swaps numbers into that memory.
- **The five crash reports of ab2 are the same**: WinMain is in the same function with the same stack in all of them. The number just inserted,
  the Lua reference `0x1525`, also stands in the registers of three of the five libmalloc crashes. libcrypto and strdup only came across the damage.
- **Who** (Lua stack of start 2, read from memory): the game's own `NotificationPanel.lua`, no mod. `ClearNotifications` walks through a list with
  `ipairs` while `ReleaseNotificationEntry` removes from it, so of two or more stacked notifications some stay. `OnNotificationRefreshRequested` then
  destroys all controls, and the entry left over still points at a dead one. Cause by reading the code, then tested: starts 3 and 4 counted
  6 entries left over and 1 destruction of the panel each, and did not hang.
- The refresh came once, around the end of autoplay. Which call sends it was not looked up. The same function runs when the local player changes
  (hotseat) or observer mode starts: whether real matches can hit it is unknown.
- Our Lua override of the disaster screen, `shim.m`, `state.lua` and the options are cleared: all were active in the clean runs.
- Unexplained: 1226-174856 (stuck at turn 75, before the first counted turn, no popups suppressed). `multi_t107` never showed this.
- **The state was read at an undefined moment**: starts 3 and 4 gave 4c5ac537f008 (turn 78) and ad68c46b58d6 (turn 79). All 788 lines of
  RandCalls.csv are equal, 4 lines of the state differ. So the states are **not shown to be identical**, but the difference is explained by
  reading during the change of turn. `bench` now waits until the human player has turn 79; `ab_report.py` insists on it.
- Times, one run each, different builds, all options together, no proof: baseline 5.66, 4.74 s; perf-v2 with everything on 2.77, 2.62 s.

## 21:55 Settings of the game (searched offline)

- **There is no setting to skip the natural disaster screen.** Searched: all keys of UserOptions.txt, AppOptions.txt, every option in `Options.lua`,
  `NaturalDisasterPopup.lua` (asks no option; it only stays away in multiplayer, hotseat and without a local player), InGame.lua, and the
  texts of the exe. The disaster intensity of a new game (`GAME_REALISM`) changes the game itself. So the override in `bench` stays.
- Quick movement and quick combat exist and are on (`QuickMovement 1`, `QuickCombat 1`).
- Now 0 in the test games: `LookAtPlayerTurnCombat` (was 2), `LookAtPlayerOffTurnCombat` (was 1), `PlayHistoricMomentAnimation` (was 1).
  **Times before and after this are not comparable.**

## 21:30 Series ab2: trial lost (started by the coordinator)

`all` three times: 76: 2.65, 2.74, 2.70 s; 77: 2.51, 2.54, 2.52 s. `off` twice: 76: 5.66, 5.66 s; 77: 4.73, 4.75 s. **Not valid**: no state
compared, all options together, every run lost. A sixth run was stopped by hand. `bench` archived nothing; logs of the last run are in
`runs/ab2_last_c_home`. Since then `bench` keeps result, logs, reports, sample and screenshot of every failure.

## Lessons

- A libmalloc or libcrypto crash says nothing about the cause: look at what the **other** threads are doing, and whether it is the same in all reports.
- Compare states only at a defined moment of the turn. Two equal games looked different because one was read half a second later.
- A crash repeated by a retry costs starts and shows nothing new. Stop at the first one.

## 20:51 One script for the whole series (offline)

- It refuses to start (exit 2, nothing written) if a game or another civ.py runs, a result file exists, low power mode is on or the battery is below
  50 %. Below 25 % or in low power mode it ends the series cleanly. Game c is always closed and its config compared with before.
- The trial runs `all` (three options on) and `off`, so every hook is seen on and off before the series. Different end states in the trial do
  not stop it: they are a result. The report checks the switches of every single run again.
- `test_speed_series.py`: 6 tests with the real ab.sh and ab_report.py and a fake civ.py passed. test_ab.py 6, test_ab_report.py 4 passed.
- Names and log lines checked against 0a54f43; startup_proxy and rollover_proxy have not changed since. On: `saves: compressed by several threads`,
  `next player: asked for as soon as`, `animations that hold up a turn: 8 times faster`. Off: `saves: compressed by one thread`,
  `next player: asked for a frame later`; event_speed=1 logs nothing.
- Power at 20:51: battery 84 %, powermode 0 (not low), no thermal warning, load 4.2 without any game.
- **PID 55574 has used a whole core since 16:35**: an orphaned `dis.sh exe 1008cd3fc`, not started by this session, so left alone. Probable cause
  (read, not reproduced): in `pos()` a failed `m.find` gives -1, and the search starts again at 0 for ever. End it before measuring.
- Step "where does the time go" on a sound save: no archived log fits. The only `multi_t76` bench (1226-174856) was stuck with 0 turns.
- Limits of the coming results: single player autoplay, times from turn start to turn start, no human control time, no network sync check,
  one save only.

## 18:41 Next experiments

After E, run `python3 testbed/tools/ab_report.py "$HOME/Library/Application Support/BetterGameExperience/testbed/perf/ab2.txt" multi_t76 5 3`.
It checks the archive, installed switches, other games at the end and identical final state within each round.
Four synthetic report tests passed including losses, absent hooks and state mismatches. Real series pending.
Game c already has QuickMovement and QuickCombat set to 1. Next contrast 3D with the game's own strategic view
(`UI.SetWorldRenderView(WorldRenderView.VIEW_2D)`, MinimapPanel.lua). Count event holds for moves and fights
in each before trying to hide only nonlocal animations. Keep gameplay events and orders intact. Untested.

## 18:39 First sync check after rejoining (offline, archived LAN runs)

```bash
python3 testbed/tools/network_turns.py 1226-{181354,181544,181738,182449,182706,182943,183215,183412,183610}-play
```

The host sends the returning player a full save (`NetSnapshot`, about 1 MB). This finishes **before** the next
end-of-turn check. At that check (`NetSyncSnapshot`) all three B controls and three C runs send 180,292 bytes
in 155 chunks (17 archive deltas), at the end of turn 5. Only B then diverges on turn 6. The three earlier
within-turn rejoin controls also send 17 deltas (180,244 bytes) at the end of turn 4. In all six clean runs the
next four checks send 50 bytes each (zero deltas). The first delta transfer is common to all nine rejoins,
so it does not show recovery from a camp desync. Which archives needed deltas is unverified.

`play` stops each timer at the turn number change. All three C logs show one second between the start of the new
turn and player 0 becoming active in all 12 transitions with both events present. Timestamps have only one-second
resolution. In all six clean runs the last transition lacks player 0 activation when the archive is taken.
This can undercount actual time to control. For live timing, wait until each human's player reports
`IsTurnActive()` (as in WorldInput.lua) and record both times. On the host, time the interval from
`StartGameSyncCheck` to `GameSyncComplete` at higher resolution before breaking down the rest.

The Windows [rollover benchmark](../../rollover/README.md) already showed 15.43 → 8.98 s for **two**
turns with the earlier proxy changes. One [war cascade](../../rollover/cascade_guerre.md) cost 2.74 s.
Count declarations in DiplomacySummary.csv when explaining spikes instead of assuming slow animations.
[The 11-human network case](../../analyses/passage_de_tour_reseau/README.md) had repeated 5.5–5.9 MB
transfers after a rejoin. These LAN runs do not reproduce it. One remote peer also cannot measure reuse of
the host's archive hashes between peers. Need at least two remote peers and confirmation of hook installation.

## 18:36 A/B preparation

`python3 testbed/saves.py multi_t76 ai_t49` found Online speed and all 27 and 25 mod IDs installed respectively.
The version file names source 0a54f43 for perf-v2. No changes in either proxy since then. Its job queue and crash
code differ from baseline-1, so only compare against perf-v2 with all three options off. Autoplay in single player
times turn start to next turn start, including the human's moves. The first transition into autoplay is excluded.
It cannot measure when a human can play again or the network check.

The old `ab.sh` appends to existing results, always writes DONE (even after failed retries) and leaves game c
with the last option set. 435f66a fixes these. Six offline tests passed with a fake driver
(`python3 testbed/tools/test_ab.py -v`), including TERM during a run, an interrupted series with its backup left,
a false success followed by nonzero exit, and a missing archive. No games started. The active queue still uses
the old script. Restore c's isolated cfg after E to `maj_auto=off` and `job_queue=on`.

## Earlier measurements (17:58)

- **More than half of a turn is waiting, not computing** (table below): Game Core stands still until the main thread has
  played the events of the last player. Two causes: animations of visible units, and 3 frames of handshake per player.
- Three options on this branch, separate files in startup_proxy/src, each with a cfg switch:
  `parallel_saves` (macos_save.rs, on), `quick_updates` (macos_quick_updates.rs, on), `event_speed=N` (macos_event_speed.rs, 1 = unchanged).
- **No gain is proven.** One pair with unequal load, multi_t107, 3 turns, build perf-v1, series stopped by the end of the session:

| variant | valid n | turns 108, 109, 110 | mean | state | lost runs |
|---|---|---|---|---|---|
| off (1226-174007) | 1 | 8.17, 6.22, 6.26 | 6.88 s | 36b8e79ff717 | 1 (crash turn 109, 1226-172556) |
| parallel_saves + quick_updates (1226-174608) | 1 | 7.05, 4.97, 6.08 | 6.03 s | 36b8e79ff717, the same | 0 |
| the same + event_speed=8 (1226-175043) | 0 | none | | | 1 (load failed, "c: in game"; also seen without BGE changes) |

  Load was not equal (8.8 against 6.5, and game e ran beside `off`), so part of the 0.85 s may come from that.
**All times below are from `multi_t107`, a save without its mods that is not used any more, with the timeline screen open. Good for the rough shares
of a turn only; measure again on a sound save.**

## Time of a turn (measured, multi_t107, 17 players, 83 cities, 433 units)

Run 1226-171339, 2 turns, 14.4 s, with logging hooks (their own cost is not measured), other games possibly beside it:

| part, per turn | ms | upper bound of a gain |
|---|---|---|
| Game Core computes | about 3200 | |
| - of it the autosave | 700 of 5600 in a `sample` profile, before | about 0.7 s |
| waits: event held by a unit's move (type 0x18) | about 2600 | 2.6 s |
| waits: event held by a combat (type 0xf8) | about 1050 | 1.05 s |
| waits: the rest, frames of the handshake | about 1000 to 1500 | 1 s |

- Moves and combats were held for units of players 0 (the human, played by autoplay), 1, 3, 4, 7 and the barbarians.
  About a third of the time belongs to units of player 0: a real human moves these himself, before the turn ends.
  So the bench overstates this part, and it depends on what is in sight.
- `QuickMovement` and `QuickCombat` are already 1 in the options of game c.
- First estimate "28 % waiting", from a `sample` of a few seconds, was wrong: the later profile with our own sampler
  (run 1226-164004) has Game Core running 3.5 s of 8.8 s.
- For 10 times faster (0.56 s a turn) both have to go: all waits *and* four fifths of the computing.

## How the waiting works (exe, arm64)

- Every frame `0x10138f850` looks whether Game Core is idle and its events are played, then asks for the next player with
  `0x10137fccc` (request 0xb186b9fb, becomes the message GameUpdate). About 18 times a turn.
- `0x1011ed270` plays the events. The queue is at `0x10d41b740`. An event has size +0, type +4, holders +0x44, flags +0x48.
  A handler that holds an event (an animation) keeps back all events that depend on it.
- `0x1011e3db4` is the whole frame; the application has a factor for the visuals' time in +0x67cc.
- Tools: `tools/diag/macos_diag_perf.rs` logs every frame with the queue's content (put it in startup_proxy/src, call
  `installer(slide)` from macos.rs), then `tools/waits.py` and `tools/stuck.py <log>`.

## End states (`state:`)

- **Identical runs do not always end in the same state.** 1226-162337 and 1226-163043, same build: only player 4 (gold,
  faith, some units) and plots differ. RandCalls.csv identical. First difference: turn 111, player 4, city TROMSO, "Build
  City Improvement" values 70 (fishery) against 4417 (airstrip). Cause unknown; guess: something threaded or uninitialised
  in the AI. AStar_GC.log is in another order from turn 107 on.
- So one equal hash proves something, one different hash does not. Compare with the set of states of the unchanged build.

## Trust

- Only interleaved pairs from 17:40 on. Runs 16:28 to 17:14 ran beside idle games. The breakdown above is from such a time.

## Entries

### 17:57 Split into macos_quick_updates.rs and macos_event_speed.rs
No change of behaviour intended; the build perf-v1 still has both in macos_waits.rs.

### 17:40 Lost runs, my fault
ab.sh did not quote its output path (it has a space): results of the first series lost. A bench that failed left game c open.
Both fixed in tools/ab.sh.

### 17:17 quick_updates, event_speed (then macos_waits.rs)
The frame that closes the playback asks at once instead of the next one; the visuals' time runs N times faster in frames
that only wait for a held event. Compiles, unit test, not measured.

### 17:04 parallel_saves (macos_save.rs)
30 MB of state in 227 blocks: 373 to 397 ms from first write to end (run 1226-171339 and the one at 17:03), including the
writing of the state itself. The three autosaves decompress completely (`tools/save_check.py`), same layout as the game's.
First version closed the stream with a checksum; the game ends it with Z_SYNC_FLUSH and no final block: changed.

### Failed or misleading
- The path gc:642338 -> ab235c -> 3bc274 -> b2778c looks like a Lua handler: it is the autosave.
- The caller of `0x1013efa6c` (sends GameUpdate) is only used once, at the start of a game: not the place to speed up.
- The sampler (`CIV_PROFILE=1`) suspends every thread: turns 8.8 s instead of 5.6 s. Shares only, no absolute times.
- `macos_dylibs.sh` needs rustup's cargo first in PATH for x86_64 (Homebrew's: "can't find crate for core").

### 28 December, 19:21: background_saves with a full disk
`BGE_TEST_DISK=<5 MB HFS+ image> cargo test full_disk` on `background-saves` (a340ce8): passed. The write fails with "No space left on device", the old save of that name stays, the player is told. In the unit test only, not in the game.
