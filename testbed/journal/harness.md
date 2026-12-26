# Journal: the testbed

## Now (2026-12-26, 17:20)

- Works: `start`, `lobby`, `launch`, `play`, `bench`, `resume`, screenshots, all without a click.
- `grow` (AIs play every civilization of a LAN match): works, 1.2 s a turn up to turn 25, saves `ai_t2`, `ai_t25`. Going on to 250.
  Then `bench ai_t150`, and `resume ai_t150` to see if b can take over an AI's seat.
- Not verified: how much the background priority helps against a game that idles in a match; the restart of a game that
  crashes while starting.

## Entries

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
