# Handover: rules for everyone

For every agent (or person) who works here, with none of the earlier conversations. You lead the work? Go on with
[ORCHESTRATOR.md](ORCHESTRATOR.md) after this file.

**Goals**, their subgoals and how far we are: at the top of [README.md](README.md). In short: multiplayer without desyncs, stuck turns
and crashes, and turn rollover 10 times faster.

## The branch to work on: `all-fixes`

Decided by the user on 2026-12-28. `all-fixes` (on the fork) holds everything at once: BGE's `main`, all our open pull requests, OzrielTheLost's, the finished fixes without a pull request, and this testbed. **Every next step starts from it**
and every test game plays a build of it, so that no run stumbles over a bug that is already fixed.

- **Start work:** `git worktree add .worktrees/<topic> -b <topic> all-fixes`. Build: `bash testbed/tools/build.sh <name>`. When it is proven and reviewed, merge it into `all-fixes`.
- **Never open a pull request from it.** It holds other people's work and `testbed/`. For a pull request make a branch on `origin/main` with only that fix, test it there once more, then open it.
- When `origin/main` moves or a pull request changes: merge it into `all-fixes`, run the tests, play one short match.
- `testbed` is the old base, kept but no longer changed. The md files here are edited on `all-fixes` only.
- What is in it and what is left out: BACKLOG.md, "What all-fixes holds".

## Which file holds what

Each fact stands in one file only. Link to it, do not repeat it.

| file | holds | edited |
|---|---|---|
| HANDOVER.md | rules | on `all-fixes` only |
| [LEARNINGS.md](LEARNINGS.md) | mistakes not to repeat | on `all-fixes` only |
| [README.md](README.md) | goals and progress, how to run games, saves, tools | on `all-fixes` only |
| [BACKLOG.md](BACKLOG.md) | where things stand, pull requests, open work | on `all-fixes` only |
| [ORCHESTRATOR.md](ORCHESTRATOR.md) | how to lead: taking over, reviews, briefs of the agents | on `all-fixes` only |
| `journal/<topic>.md` | what was tried, results, exact next commands | on the branch of its topic only |

On a topic branch, change no md file here but your journal: that is what made them contradict each other. The orchestrator copies the
journals to `all-fixes` at every review (last on 2026-12-28, evening). New entries go straight into the journal on a topic branch cut from `all-fixes`. The older branches:

| journal | branch | worktree | read the newest with |
|---|---|---|---|
| [sync](journal/sync.md): desyncs, stuck turns, fixes at the source (code: `testbed-sync-relays`) | `testbed-sync` | `.worktrees/sync` | `git show testbed-sync:testbed/journal/sync.md` |
| [crash](journal/crash.md) | `testbed-crash` | `.worktrees/crash` | `git show testbed-crash:testbed/journal/crash.md` |
| [perf](journal/perf.md): turn times | `testbed-perf` | `.worktrees/perf` | `git show testbed-perf:testbed/journal/perf.md` |
| congress: the World Congress in matches, open desync of turn 101 | `testbed-congress` | `.worktrees/congress` | `git show testbed-congress:testbed/journal/congress.md` |
| causes: what can differ between players, read from the scripts | `testbed-causes` | `.worktrees/causes` | `git show testbed-causes:testbed/journal/causes.md` |
| reconnect: a match survives a changed network address (code: `testbed-reconnect-fix`) | `testbed-reconnect` | `.worktrees/reconnect` | `git show testbed-reconnect:testbed/journal/reconnect.md` |
| bundle: city-states in one batch | `testbed-bundle` | `.worktrees/bundle` | `git show testbed-bundle:testbed/journal/bundle.md` |
| ai_game: 10 AIs until one wins, scenarios | `testbed-ai-game` | `.worktrees/ai-game` | `git show testbed-ai-game:testbed/journal/ai_game.md` |
| [early_ai](journal/early_ai.md): AIs during the player's turn, on hold; tools for the wait of a human | `testbed-early-ai` | `.worktrees/early-ai` | |
| late_speed: limit for held animations, log of slow waits | `testbed-late-speed` | `.worktrees/late-speed` | `git show testbed-late-speed:testbed/journal/late_speed.md` |
| reloads: the 7 reloads of the player's own match | `testbed-reloads` | `.worktrees/reloads` | `git show testbed-reloads:testbed/journal/reloads.md` |
| background autosave, notes in perf | `testbed-save-bg` | `.worktrees/save-bg` | |
| [harness](journal/harness.md): the testbed itself | `testbed` | the repository | |

Every run is listed in `~/Library/Application Support/BetterGameExperience/testbed/runs/RUNS.md`, written by `civ.py` itself.

## Rules

The user decided these on 2026-12-26.

- Never write to the player's saves, options, mods, game files or installed BGE (`BetterGameExperience/dylib`).
- All games at Online speed, windowed, side by side. No game left over that burns CPU.
- Test on own games, with only the mods installed here.
- **Every fix is written for macOS and Windows** (user, 2026-12-27), Windows is tested on the rented machine (journal/crossplay.md): the rule in shared code, Windows sites by pattern as in the rest of BGE, unit tests and a cross build
  (`cargo check` for the Windows target) at least. Commit and journal say what ran on Windows, or "Windows: not run". A fix that changes the simulation is active only when all players have it (POL).
- **Fix by impact** (user, 2027-01-01, evening; replaces "remove every difference by design"). We do not spend time on things that may never affect a game.
  - **Fix:** a desync, a reload, a hang, a crash, a repair by the sync check, different random numbers, different orders, a different saved game.
  - **Only write down:** everything else, such as an AI rating that differs for a moment and changes nothing. One entry in the backlog with what is known. Fix it only if the cause is already found and the fix is small.
  - **Stop rule:** a trace that has not found its cause after about an hour goes to the backlog, unless the difference is on the "fix" list.
  - **Whole classes before single places:** one rule in one place (like the arithmetic of Apple silicon) beats patches at many addresses.
  - **Proof:** no fix goes in, also not into our own builds, without a match that shows the difference without it and not with it. A fix that does not remove what it was written for is taken out the same day.
  - **Speed:** all fixes together may not make the turn rollover 10 % slower (README, goal 8).
  - **No new pull requests on the main repository** until the maintainers have reviewed some of the twelve open ones (#67 to #78). Exception: a new desync, after asking the user.
  - Still true: fix the cause, not the symptom; a repair or reload never counts as a fix. Every run uses BBG with #690 (`builds/bbg-pr690`, the default), none with `CIV_BBG=none`. Keep both logs and the save before a difference.
- While a game runs in GeForce NOW it holds the Steam login (its helper process alone, seen at any time, does not): never open, restart or sign in to Steam. Single player still works with `CIV_OFFLINE=1`, two players do not.
- macOS crash messages stay on; they block nothing.
- Fixes may go into BGE, BBG, or the game through BGE. **Every distinct fix ends as one pull request of its own; only fixes that relate very closely (same cause, same kind of change) may share one**, in the repository where it
  belongs, once it is proven by runs and reviewed by an agent that did not write it. Product code only, nothing from `testbed/`.
- **New code, comments and log lines in English** (user, 2026-12-27), also in BGE's French files. Text that is already French stays French, with additions to it.
- **Title and first section of a pull request say what a player notices in the game** (user, 2026-12-27), e.g. "Fix desync after a reload or rejoin: ...". Internals come after it, under "Technical details". Do not claim more than was seen.
- **Every pull request has a section "How to reproduce"** (user, 2026-12-27) that a maintainer can follow without our testbed, also on Windows: steps by hand, what to see without and with the fix, how often it
  happened here, the exact versions of the game, BGE and BBG, and every mod that was on (name, version, Workshop ID; which of them matter). What was not tried on Windows is said so. A save helps: attach it to the pull request
  in the browser (Claude in Chrome), as `gh` cannot upload files. **Every save holds the host's Steam ID in its header** (14 times in ours): replace it, check that the save still loads, scan again, only then upload.
- **Pull requests:** the steps are under "From an idea to a pull request" below: idea to the user, draft in the fork, the user's review, only then the main repository. Comments on pull requests of others and every text on Discord also need the user's OK.
- **GitHub runs the project's tests on the fork** (`ci`, switched on 2026-12-27 by the user's wish): unit tests of all three crates on real Windows, macOS and Linux, on every push and pull request. Without the game: tests that need its
  files are skipped. Say in the pull request "unit tests pass on Windows", never "tested on Windows". Never push a `v*` tag, it starts the release workflow.
- `testbed*` branches are pushed to `fork` by the orchestrator, never to `origin`, never with force. The fork is public: no Steam IDs, names of
  players, tokens, saves or raw logs in commits.
- `shim.m` keeps FireTuner open in network games, which would help cheaters: that patch never goes into BGE or a pull request.
- Speed work goes two ways, and the first has to bring large gains on its own: (1) changes that leave the game's state identical; (2) changes
  that alter what AIs do or when, only as an option and only when all players have BGE.
- Moves and fights of others need not be shown; an option shows them again.
- What counts is the time from ending the turn until the player can play again, in single player and multiplayer.
- Speedups should help Windows players too, where possible: prefer fixes in code both systems share, and say in each pull request what
  was tested on Windows (rented machine: private folder `windows` beside the runs, its README.md first; stop it after use).
- Test what people play: in single player the game's default settings, in multiplayer what is popular there (BBG, simultaneous turns). Online speed
  stays the rule for our games.
- Worktrees only in `.worktrees/<topic>` inside the repository.
- Results are written to files all the time: everything may be killed at any moment.

## From an idea to a pull request (user, 2026-12-28; replaces everything older on this)

Why: Goaterino, the maintainer, wants no "features / fixes that bring very little return for the amount of code they add". The example was #52: 0.4 s a turn late in a game for 1,400 lines. "The AI is excellent at doing the heavy lifting but
less so at taking a step back and finding the right thing to lift for." The user agrees. Numbers marked with * are proposals of the orchestrator.

1. **Step back, before any code.** Name the problem as a player meets it: how often, how bad, for whom. Measure it in normal play (normal camera, default settings, game sizes people play). Compare at least three things that could be done
   instead, doing nothing included, and look where nobody has looked yet: the turn rollover is already mined, the menus before a game were not.
2. **The idea to the user, in five lines:** problem, proof, expected gain, smallest solution with its size in lines, what else was considered. Build only after the user's yes. If it will need more than 200* lines of product code, or changes what
   Goaterino cares about, the user asks Goaterino first.
3. **Build the smallest version,** in `all-fixes` on the fork. The user plays with it there. Things that only help our loop, or gain little, stay there for good.
4. **Gate.** All of it must hold, else it stays on the fork:
   - desync, crash, hang: seen without the fix, gone with it, the cause is known;
   - speed: at least 0.5 s* a turn or 10 %* of the wait in normal play, measured twice each;
   - size: product code without tests and comments up to 200* lines, more only if the gain is large and the user agreed in step 2;
   - an agent that did not write it reviewed it with two questions: is it right, and **what can be taken out**.
5. **Draft pull request in the user's fork** (`gh pr create -R vonox7/Civ6-BetterGameExperience --base main --draft`; bring the fork's `main` up to date first). Its text starts with a summary for a reader who knows neither Rust nor the game's
   inside: what one notices, why it is worth it, lines of product code, risk, what was not tested. Then the text for the maintainer. **The user reviews the summary and the code there.** One or two drafts at a time, not eight.
6. **Only after the user's yes on the draft:** the same branch as a pull request on the main repository, and the draft in the fork is closed. The user's word for one pull request does not count for the next.
7. **After the merge:** test the maintainer's `main` the same day, merge it into `all-fixes`.

## Working on a topic

- Each set of games has one user: a and b sync, c speed, d crash (`CIV_BENCH=d`), e `grow`, f tests of the harness. Never stop games of
  others: `civ.py stop` without a name does that.
- Merge `all-fixes` before each new series of runs. Nothing half merged stays in a worktree that runs games.
- General changes of the harness go into commits of their own, `Harness: ...`, so that all can get them.
- Single commands of 2 minutes at most, longer ones in the background. Do not push, start no agents.
- Tools go to `testbed/tools/`, builds to `BetterGameExperience/testbed/builds/`, nothing needed later into a temporary folder.

## Keeping the journal

After **every** finding, failed idea or fix, not at the end.

- `Now` at the top: state in a few lines, the exact next step, what is **not** verified.
- Below, newest first: date and time, what was asked, what was run (names from RUNS.md), what came out, in numbers.
- Failed ideas too, with the reason. Tell measured from guessed.
- A lesson for all goes under `## Lessons` in your journal; the orchestrator moves it to LEARNINGS.md.
- Commit it with the work it is about, at least every 30 minutes; unfinished code as `WIP:`.
