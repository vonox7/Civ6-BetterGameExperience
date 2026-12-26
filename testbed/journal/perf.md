# Journal: turn times

## Now (2026-12-26, 17:25)

- **More than half of a turn is waiting, not computing** (table below): Game Core stands still until the main thread has
  played the events of the last player. Two causes: animations of visible units, and 3 frames of handshake per player.
- Three options on this branch, all in the exe's BGE part, each with a cfg switch:
  `parallel_saves` (on), `quick_updates` (on), `event_speed=N` (1 = unchanged). **No gain is proven yet.**
- Running: interleaved A/B, n=3, 5 turns: `testbed/tools/ab.sh`, results in
  `~/Library/Application Support/BetterGameExperience/testbed/perf/ab1.txt` and RUNS.md (notes `off`, `saves`, `quick`, `speed8`).
- **Not verified**: loading a save written by `parallel_saves` in the game (only decompressed so far); multiplayer; x86_64
  (`quick_updates`, `event_speed` are arm64 only); how `event_speed` looks to a player.
- Next: read the A/B; load such a save; then the handshake's last frames and the computing part.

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

- Only interleaved pairs from 17:25 on. Runs 16:28 to 17:14 ran beside idle games. The breakdown above is from such a time.

## Entries

### 17:17 quick_updates, event_speed (macos_waits.rs)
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
