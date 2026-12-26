# Backlog: where things stand

The only place for the state of the work. Details and exact commands: `Now` in the journal of each topic.

## Now (2026-12-26, 18:05: no agents running, a script does the leftover runs)

**Read its results first.** `BetterGameExperience/testbed/queue/run.sh` runs one after the other: a new save with many camps (done, `sync_camps_t3`),
the 7 missing proof runs of the crash, the rejoin test (4 series of 3), a trial and then the A/B of the speed options on `multi_t76`, and
`grow` from turn 49 to 250. `queue/progress.log` says how far it got, `queue/*.log` and `perf/ab2.txt` hold the results. Still running?
`pgrep -fl queue/run.sh`. Nobody has judged the results yet: put them into the journals. A rejoin run only counts if RandCalls.csv
shows `AddBarbCamps` after the rejoin.

`testbed` is merged into all topic branches, and `civ.py` waits until the game knows its DLC, refuses saves with missing mods and checks for Online
speed: seen working in one new match.

- **Harness**: a larger rework is unfinished in `testbed/wip/`. Its only bench was stuck, and its `play` never ran.
- **Desync after a resume**: mechanism reproduced and fixed (5 desyncs of 5 without, 0 of 4 with the fix), reviewed. The real match itself is
  not reproduced. The pull request waits for the rejoin test, which is undecided: no camp was drawn in the one complete run.
- **Crash at turn 109**: came from the save `multi_t107` without its mods, not from BGE. 1 of 8 proof runs done, clean.
- **Speed**: no gain proven. More than half of a turn is waiting; removing all of it gives about 2 times. For more: the plan
  below ("Speed"), after the user's answers of 18:10. Baseline still to be measured on a save whose mods are all here.
- **AI-only game**: latest save `ai_t49`, nothing late yet.
- **Baseline build**: baseline-1, the source of the installed BGE, no fixes added.

## On the way to a pull request

| improvement | commit | repository | what is missing |
|---|---|---|---|
| Terrain random numbers start afresh with every game (macOS) | `c0d8e19`, branch `macos-terrain-rng` | BGE | the rejoin test |
| Relays when no memory is near: three sync fixes get installed (macOS) | `8704156` | BGE | long matches, review |
| `parallel_saves` | `94128b5` | BGE | proven gain, loading such a save, review |
| `quick_updates` | `a7149dd` (WIP, to be split) | BGE | proven gain, a run of the split build, review |
| `event_speed` | `a7149dd` (WIP, to be split) | BGE | any measurement, how it looks, review |
| Barbarian camps drawn from the game's synchronised generator | none yet | BBG | the patch; ask the user first |

## Open work

**Sync**
1. The rejoin test, on a save where camps keep coming.
2. A cure that does not depend on each player's history, best in BBG (table above).
3. A bot that uses governors, policies, religion, envoys, trade and diplomacy (`tools/bot_next.lua`, never run).
4. Matches of 50+ turns with several seeds, reloads, a player leaving and coming back.
5. Stuck turn 59 of a real match: guess in journal/sync.md, a log of the client is missing.

**Crash**
1. The 7 missing proof runs, then `tools/menu_check.py`: does the game's own menu refuse `multi_t107`?
2. Pure virtual call on a TBB thread, the only crash known from real matches (2 reports). Probably fixed in BGE since ee33d65, not proven.
3. New crashes on the saves of `grow`.

**Speed**, in this order
1. Judge the A/B of the single options (queue), then hide moves and fights of others completely, with an option to show them.
2. **Measure a network turn, by part**: AIs, waits, sync check. BGE's analysis of a real match with 11 humans
   (`analyses/passage_de_tour_reseau/README.md`): turns 50 to 54 took 14 to 17 s, of which **11 to 12 s were the sync check**; after a player came back 59 to
   97 s. Our bench plays alone and does not see this part. Its proposals: the host's hash cache, larger pieces, a new Steam layer.
3. Read `rollover/README.md` before profiling again: Windows measurements of the same question, with fixes that BGE already has. It found a
   cascade of war declarations (2.7 s of one 9 s turn) that computes the yields of every city again and again (`rollover/cascade_guerre.md`).
4. Explore playing during the turns of AIs and city-states. Known: they play one after the other before the human gets control. The game's
   turn phases (`TurnPhases.xml`: simultaneous, dynamic, two-phase) are about humans, as far as read; two-phase is in the data but not
   offered in the menu. To find out: can the human's turn be activated first, with their orders handled between two AIs? In
   multiplayer the order has to be the same on every machine. Show a rough trial in single player first.
5. AIs that think less often (option, all players with BGE): which decisions cost most, and how much weaker do they get?
6. Benchmarks that match real games: single player with the defaults (small map, 6 players, 9 city-states, Prince); multiplayer with several humans,
   BBG and simultaneous turns. What is popular there exactly still has to be checked (community lobbies), not guessed.

**Harness**
1. Finish `wip/`: runs overlap and only speed runs are alone (the queue is the bottleneck), dialogs are closed and retried, every run ends with a
   reason.
2. `grow`: switch the victories off, save every 5 turns, reach the late game. Then check whether b can take over an AI's seat.
3. The reference game: AIs only, turn 1 to the end, a save every 5 turns, once the baseline has enough fixes. The user or a review decides when.
4. Boot takes 21 s: about 8 s load every graphics library (`ArtDefManager`, exe `0x1017886e4`, one worker does most of it), the rest is
   not explained. Easy wins only.
5. x86_64 (Rosetta) is not covered by the FireTuner patches.
6. A rented Windows machine, once something is worth testing there. Needs a graphics card. Before renting, check: may the user's Steam account run
   there beside the Mac, does Windows have the same game version as the Mac (1.0.12.54 here, BGE's Windows notes name .58 and .74), and does the
   testbed have to be ported (`shim.m` and the start are macOS only)?
