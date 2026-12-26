# Journal: the testbed

## Now (2026-12-26, 18:02): stopped in the middle, the session ended

- **In `civ.py`, use it:** tools of all branches, baseline build, `ready()` waits until the game knows its DLC, saves with missing mods are
  refused, new games are set to Online speed and `launch` checks it. **This exact version has only been compiled**; the same
  code ran inside `wip/civ_next.py`: boot, load and host worked, the speed read back in the game was GAMESPEED_ONLINE.
- **Half done, in `wip/civ_next.py` and `wip/watch_next.py`** (to replace `civ.py`, `watch.py`): runs overlap and only the turns of a bench are alone;
  a waiting run freezes its loaded game; every run ends with a reason in RUNS.md, error dialogs are read, closed, retried; starts 5 s
  apart over all runs; `rejoin` from sync 9304d24, optypes from crash c196eaa; `grow` with a save every 5 turns.
  Broken or open there:
  1. Its only bench (1226-174856, multi_t76) was STUCK at turn 75, the first turn. The picture shows the "natural disaster" screen; guess:
     autoplay waits for it, or the freeze before it did harm. Try multi_t76 with the old `civ.py` first.
  2. `grow` does not switch the victories off: all are still on in the running game. Guess: the lobby writes its own parameters back.
     Set them after hosting, in StagingRoom, and read `victories:` in saves/<name>.txt.
  3. `play`, `reload_test`, `rejoin_test` there were never run.
- **`grow`:** no save of the new game yet (`ref1` was stopped on turn 1). There are `ai_t2`, `ai_t25`, `ai_t49`, at Online speed too (all
  saves are; LAN games start so). To go on now: `python3 testbed/civ.py grow ai 250 5 ai_t49`. The reference game, once 2 is solved:
  `python3 testbed/wip/civ_next.py grow ref1 250 5` (copy it over `civ.py` first, it needs the files beside it).
- **Not verified:** a save resumed with b in an AI's seat; the baseline build in a finished run of mine (crash used it, 1226-175205, ok).
- Next: 1, 2, a `play`, then replace `civ.py`; then the merge into the topic branches, as all have to use the same queue: runs of the
  old version made those of the new one wait for minutes.

## Entries

- **18:15** Timeline and natural disaster screens switched off (LEARNINGS.md, "Measuring"). To be proven by the trial on `multi_t76` in the queue
  (`queue/4_trial.log`), the save that was stuck at turn 75.

- **18:00** Overlap seen working once: games e and f booted and loaded beside each other, f then froze and waited for its turn.
  Two games logging on at the same moment (e and f) cost 60 s: starts need a gap over all runs, not only within one.
- **17:45** `multi_t107` misses 13 mods, all other saves none (`saves.py`). The game's menu refuses such a save.
- **17:42** Dialog "One or more Mods has not been purchased": loaded between "Getting granted entitlements" and its answer in FiraxisLive.log
  (0.46 s). Runs 1226-173043 (game c) and game f at 17:41. Loads just before or after it worked. After closing it, the same
  load works. `FrontEndPopup` holds the text.
- **17:40** Baseline-1 is built from 5a2fe5d, the source of the installed BGE (same section sizes, GameCore code identical).
  The branches `testbed*` contain an older version of macos_jobs.rs: their builds differ from it by more than their fix.
- **17:35** Light graphics: boot 20.9 and 21.0 s against 21.2 and 21.1, launch to map 15.8 against 14.9. Dropped.
- **17:32** Lobby countdown skipped (the lobby's own `Launch_Instant`), light graphics for a, b and e, never for bench. Being
  measured. `grow` stopped at turn 25: the first question after a freeze got no answer in time. It waits now.
- **17:25** Run 1226-172127 stood still at turn 109 for 2 minutes, noticed by the player. `bench` now gives up after 60 s and keeps a
  screenshot and a `sample` of the stuck game.
- **17:20** `watch.py`: wakes the orchestrator on idle games, long holds of the lock, silent agents. Twice before, waste was only
  noticed by the player or by chance.
- **17:10** Idle games left open by `bench` used 2.5 to 5 cores and doubled the turn times of others. `bench` now closes its
  game; games nobody drives for 10 minutes quit (tested with 25 s).
- **16:20** FireTuner in network games needs two patches: no close at "network session" (0x1014a7a44), and its update of each
  frame, which the game skips while a game runs (0x1014a0dd0). Turning off the whole close function instead leaked its
  socket: connections were accepted and never read.
- **15:50** `SIGTERM` only opens a dialog; two logins to 2K at once make hosting hang; UDP 62056 must differ between games.
