# Handover: go on from here

For an agent (or person) who takes over with none of the earlier conversations. Everything may have been killed in
the middle: this file and the journals are all there is.

**Goals.** 1. No desync, stuck turn or crash in multiplayer. 2. Turn rollover 10 times faster, above all late in the
game, with and without AIs. Fixes may go into BGE, BBG, or the game through BGE.

## Read, in this order

1. **[LEARNINGS.md](LEARNINGS.md): mistakes not to repeat.** [README.md](README.md): how to run games. [BACKLOG.md](BACKLOG.md): what is open.
2. The journals: what was tried, what came out, what is next. Each is written in the worktree of its topic, so **the newest
   version is on that branch**, not here:

| topic | branch and worktree | read with |
|---|---|---|
| desyncs, stuck turns | `testbed-sync`, `../civ-6-bge-sync` | `git show testbed-sync:testbed/journal/sync.md` |
| crashes | `testbed-crash`, `../civ-6-bge-crash` | `git show testbed-crash:testbed/journal/crash.md` |
| turn times | `testbed-perf`, `../civ-6-bge-perf` | `git show testbed-perf:testbed/journal/perf.md` |
| the testbed itself | `testbed`, this folder | [journal/harness.md](journal/harness.md) |

3. `git log testbed..testbed-<topic>` and `git -C ../civ-6-bge-<topic> status`: work that is not in the journal yet.
4. `~/Library/Application Support/BetterGameExperience/testbed/runs/RUNS.md`: every run, written by `civ.py` itself. The folder
   of a run has its logs, game states and crash reports.

## Before the first run

```bash
ps -axo pid,etime,command | grep -E "[c]iv.py|[C]iv6_Exe_Child"   # what is still running
python3 testbed/civ.py stop                                       # closes the test games, puts the player's full screen setting back
```

`stop` only closes games of the testbed. Run it even if nothing runs: a kill leaves the setting switched off.

## Rules

- Never write to the player's saves, options, mods, game files or installed BGE (`BetterGameExperience/dylib`).
- Pull requests go to the `fork` remote first, never straight to `origin`. Product code only, one fix each.
- The branches `testbed*` are pushed to `fork` (allowed by the user on 2026-12-26), never to `origin`: `git push fork <branch>`, no force.
  The fork is public: no Steam IDs, names of players, tokens, saves or raw logs in them. `shim.m` keeps FireTuner open in network
  games, which would help cheaters: that patch never goes into BGE or a pull request.
- Every single improvement becomes a pull request of its own in the end, in the repository where it belongs (BGE, BBG, ...), once
  it is proven by runs and reviewed.
- A change of speed must leave the game's state identical, since other players may not have it.
- One user per game: a and b sync, c speed, d crashes, e `grow`.
- macOS crash messages stay on (the player's choice); they block nothing.

## For the agents of a topic

- Merge `testbed` into your branch before each new series of runs: fixes of the harness, tools and the baseline come that way.
- Put general changes of the harness (`civ.py`, tools others can use) in commits of their own, `Harness: ...`, without journal or
  product code, so that they can be picked.

## For the orchestrator

Your job, the briefs to start the agents again, the decisions of the user and what is under way: [ORCHESTRATOR.md](ORCHESTRATOR.md).

- Always have `python3 testbed/watch.py 15` running in the background. It ends, and so wakes you, when a game burns CPU with
  nobody driving it, a run holds the others up, or an agent stops committing or writing its journal; after 15 minutes anyway.
- At every wake-up: act on each `!` line, read the new journal entries, compare RUNS.md with what agents claim, tell an agent
  that is stuck or repeats itself, then start the watch again. Do not wait for agents to report.
- Improve the loop itself, at every second review at least. Ask: what did the runs wait for (queue, boot, lobby, load)? What was
  found late, or by the player, that a check could have found at once? Which run gave no answer, and why? Take the cheapest fix
  with the most effect, measure it, and note it in `journal/harness.md`, also when it brought nothing.
- At every review, list what only one branch has: `git log --oneline --grep '^Harness:' testbed..testbed-<topic>` and the proven
  fixes in its journal. Decide which all should use, have the harness agent merge them (fixes: into the baseline), tell the agents.
- Before opening a pull request: read the diff, and see the runs that prove it.

## Keeping the journal

Written for the next agent, after **every** finding, failed idea or fix, not at the end: you can be killed at any moment.

- Newest entry first: date and time, what was asked, what was run (run names from RUNS.md), what came out, in numbers.
- `Now` at the top: state in a few lines, the exact next step, and what is **not** verified.
- Failed ideas too, with the reason, so that nobody repeats them. Tell measured from guessed.
- Commit the journal with the work it is about, at least every 30 minutes; commit unfinished code as `WIP:`.
- Nothing needed later in a temporary folder: tools go to `testbed/tools/`, builds to `BetterGameExperience/testbed/builds/`.
