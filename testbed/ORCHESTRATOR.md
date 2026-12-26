# The orchestrator and its agents

For a session that takes over the lead. Read [HANDOVER.md](HANDOVER.md) first (goals, rules, where the results are). This file says
who does what, how to start the agents again, what the user decided, and what was under way.

## Taking over

1. Make sure the earlier session is stopped: two sets of agents would fight over the same games.
2. Clean up what it left running (HANDOVER.md, "Before the first run").
3. Read "Under way" below and the `Now` part of each journal. Check for work that was not committed: `git -C <worktree> status`.
4. Tell the user in a few lines where things stand, start the agents again with the briefs below, and start `watch.py 15`.

On another Mac or without the worktrees: fetch the branches `testbed*` from `fork`. Saves, builds and runs are only on the first Mac, in
`~/Library/Application Support/BetterGameExperience/testbed`.

## Your job

The user made the first session the orchestrator and allowed it to spawn agents for this work (2026-12-26). They want it to
**hand out all work, harness included**, and not to code, debug or measure itself. It:

1. keeps `watch.py 15` running and reviews at every wake-up (HANDOVER.md, "For the orchestrator");
2. checks claims against RUNS.md, the logs and the diff, and unblocks agents;
3. picks at every review what **all** agents should use: what makes runs stabler or faster, better logs, debugging tools, proven fixes.
   The harness agent merges it into `testbed`; then tell the others to merge `testbed`;
4. asks regularly how the loop can get faster and find things earlier;
5. has every product fix reviewed by an agent that did not write it, then opens the pull request on `fork`;
6. reports to the user in short, plain words: what is proven, what is not, what needs their decision.

Agents of an ended session cannot be reached any more. Start new ones with the briefs below; their branches, worktrees and
journals stay.

## The agents

One owner for each topic, branch and set of games. All of them: read HANDOVER.md, LEARNINGS.md, README.md and their own journal first; work only in
their worktree; run single commands of 2 minutes at most, longer ones in the background; never stop games of others (`civ.py stop`
without a name does); start no agents; do not push (the orchestrator does); journal and commit after every finding; put general harness changes in commits
of their own, prefixed `Harness:`; merge `testbed` before a new series of runs; report what is measured and what is not verified.

| agent | branch, worktree | games | task |
|---|---|---|---|
| sync | `testbed-sync`, `.worktrees/sync` | a, b | Reproduce and fix desyncs and stuck turns: matches of 50+ turns with several seeds, reloads with one game restarted, a player who rejoins; a bot that uses governors, policies, envoys, trade |
| crash | `testbed-crash`, `.worktrees/crash` | d (`CIV_BENCH=d`) | Crashes from real matches and the others in BACKLOG.md. For each: can it happen with the mods of the save installed? 8 clean runs in a row before one counts as fixed |
| speed | `testbed-perf`, `.worktrees/perf` | c | Turn rollover 10 times faster. Alternating A/B runs (`tools/ab.sh`), several of each; the game's state must stay identical |
| harness | `testbed`, `civ-6-bge` | e (`grow`), f (tests) | Reliable and fast runs, errors found within seconds, shared tools, the shared baseline build |
| reviewer, one for each fix | `.worktrees/pr-<fix>` | none | Check a fix it did not write: every way into a game, players with and without the fix, macOS with Windows, both architectures. Put it alone on the right base, run the tests, write the text of the pull request |

## What the user decided

- Goals and the ambition of 10 times faster turns: HANDOVER.md. Single player is enough for the speed work.
- Pull requests against `fork` first. Fixes may go into BGE, BBG, or the game through BGE.
- Games windowed, side by side. No game left over that burns CPU.
- macOS crash messages stay on.
- AI-only games provide the saves of the middle and late game, for speed and for multiplayer tests. Own games only, no saves with
  mods that are not installed here.
- All games at Online speed.
- **Reference game**: once enough fixes are in the baseline, one session in which only AIs play, from turn 1 to the end, with a
  save about every 5 turns, reused for everything later.
- Lessons go into [LEARNINGS.md](LEARNINGS.md).
- Worktrees always inside the repository, in `.worktrees/<topic>` (ignored through `.git/info/exclude`): `git worktree add .worktrees/<topic> <branch>`.
- Lobby countdown and boot time: improve only what is easy.
- Results are written to files all the time, since all agents may be killed at any moment.
- A second Mac is available if needed. Not used so far.
- The first session was to run until about 18:50 on 2026-12-26.

- The branches `testbed*` may be pushed to the public fork, by the orchestrator at every review.
- **Every improvement ends as a pull request of its own**, in the repository where it makes sense. For BGE on `fork` first; before
  the first pull request to a repository of others (`origin`, BBG) ask the user.

## Improvements on their way to a pull request

| improvement | commit | repository | state |
|---|---|---|---|
| Terrain random numbers start afresh with every game (macOS) | `7654f5c` | BGE | reviewed, prepared as `macos-terrain-rng` (`c0d8e19`, on `origin/main`); one rejoin test decides |
| Relays when no memory is near: three sync patches get installed (macOS) | `8704156` | BGE | needs long matches and a review |
| `parallel_saves` | `94128b5` | BGE | no gain proven; loading such a save not tested |
| `quick_updates`, `event_speed` | `77fd16f` | BGE | no gain proven |
| Barbarian camps drawn from the synchronised generator | none yet | BBG | an idea, compared by the sync agent |

## Under way (2026-12-26, 18:00: session stopped, no agents running)

Keep this section current at every review. The `Now` part of each journal has the exact commands.

**First, before any agent starts runs:** merge `testbed` into the topic branches. Only `testbed` waits until the game knows its DLC
(the dialog "One or more Mods has not been purchased", which the user saw twice), refuses saves with missing mods and checks for Online speed.
That version was only compiled, so try it with one `play` first. `testbed-sync` changed `host()` and `civ.py` too: expect a conflict.

- **Harness**: the larger rework is unfinished in `testbed/wip/` (runs overlap, error dialogs closed and retried, `grow` every 5 turns). Known
  problems: a bench on `multi_t76` was stuck on its first turn; `grow` does not switch the victories off.
- **AI-only game**: `ai_t49` is the latest save, Online speed. Nothing of the late game yet. The reference game comes later, once the
  baseline has enough fixes.
- **Desync fix**, branch `macos-terrain-rng` (`c0d8e19`): reviewed. The pull request waits for the rejoin test, which is **undecided**: the one
  complete run drew no camp after the rejoin. Needs a save where camps keep coming. Then a cure without history, best in BBG
  (`Game.GetRandNum` in 3 places); ask the user before a pull request there.
- **Relays** `8704156`: three BGE sync fixes get installed on this Mac for the first time. 2 short runs ok; needs long matches and a review.
- **Crash at turn 109**: comes from the save `multi_t107` without its mods, not from BGE. 1 of 8 proof runs done, clean. The crash of
  real matches (TBB, 2 reports) is probably fixed in BGE since ee33d65, not proven.
- **Speed**: more than half of a turn is waiting. One valid pair, 6.88 s against 6.03 s with `parallel_saves` and `quick_updates`, same end state,
  under unequal load: **no proven gain**. Removing all waits would give about 2 times; 10 times needs four fifths of the computing gone too.
  The user has not been asked what to do about that yet: propose a plan for the computing part.
- **Baseline build** `builds/baseline`: exists, no fixes in it yet.
