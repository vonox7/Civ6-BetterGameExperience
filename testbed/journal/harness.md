# Journal: the testbed

## Now (2026-12-26, 18:15)

- **Use `civ.py`**, on all branches the same. Seen working: start, lobby, launch, play, save, resume, bench, `rejoin`, `new_save`; it waits until the game
  knows its DLC, refuses saves with missing mods, checks for Online speed, keeps the timeline and disaster screens away.
- **`wip/civ_next.py`, `wip/watch_next.py`: ideas to take from, not to copy over `civ.py`.** They are older: copying them would lose the fix for the
  disaster screen, `rejoin_test` and `new_save`. Worth taking, piece by piece, each tested:
  1. runs overlap and only the turns of a bench are alone; starts 5 s apart over all runs;
  2. every run ends with a reason in RUNS.md; error dialogs are read, closed, retried once;
  3. `grow` that switches the victories off. It did not work: guess, the lobby writes its own parameters back. Set them after hosting, in
     StagingRoom, and read `victories:` in saves/<name>.txt.
- `grow` goes on from `ai_t49` in the queue (BACKLOG.md), victories on, so that game may end before turn 250.
- **Not verified:** a save resumed with b in an AI's seat.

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
- **17:32** Lobby countdown skipped (the lobby's own `Launch_Instant`), light graphics tried (no gain, removed). Being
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
