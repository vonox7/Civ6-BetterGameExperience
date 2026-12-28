# The orchestrator

For the session that leads. Read [HANDOVER.md](HANDOVER.md) first (goals, rules, which file holds what), then
[BACKLOG.md](BACKLOG.md) (where things stand) and [LEARNINGS.md](LEARNINGS.md).

## Taking over

1. Make sure the earlier session is stopped: two sets of agents would fight over the same games.
2. Does a script still do runs (`pgrep -fl queue/run`, see `Now` in BACKLOG.md)? Then leave it and skip this step. Else clean up. Run `stop` even if nothing runs: a kill leaves the player's full screen setting switched off.

   ```bash
   ps -axo pid,etime,command | grep -E "[c]iv.py|[C]iv6_Exe_Child"
   python3 testbed/civ.py stop
   ```
3. Read `Now` in BACKLOG.md and in each journal. Work not committed: `git -C .worktrees/<topic> status`.
- **Check for progress, not for running processes**: keep `python3 testbed/heartbeat.py 12` running in the background while anything plays, and start it again each time it ends. It wakes you with exit
  code 1 if nothing finishes, a lock is held long or the AI match crawls. On 2026-12-27 a match stood still for 60 s in every turn for 25 minutes, and the user noticed it first. Agents that wait for a long run
  look at its log at least every 10 minutes themselves.
4. Tell the user in a few lines where things stand, start the agents with the briefs below, and start `watch.py 15`.

On another Mac: fetch `all-fixes` (and older topic branches `testbed*`) from `fork`. Saves, builds and runs are only on the first Mac, in
`~/Library/Application Support/BetterGameExperience/testbed`.

## Your job

The user allowed the orchestrator to spawn agents for this work (2026-12-26) and wants it to **hand out all work, harness included**, not to
code, debug or measure itself.

Keep `python3 testbed/watch.py 15` running in the background. It ends, and so wakes you, when a game burns CPU with nobody driving it, a
run holds the others up or an agent is silent; after 15 minutes anyway. **At every wake-up:**

1. Act on each `!` line. Read the new journal entries and compare them with RUNS.md, the logs and the diff. Unblock agents.
2. Share: what only one branch has (`git log --oneline --grep '^Harness:' testbed..testbed-<topic>`) and what makes runs stabler, faster or
   easier to debug. Merge it into `all-fixes`; proven, reviewed fixes too. Its build is the baseline of every run. Tell the others.
3. Bring the journals together on `all-fixes`, move their `Lessons` to LEARNINGS.md, bring BACKLOG.md and the goals table in README.md up to date. Look for private data, push.
4. Every second time, improve the loop: what did runs wait for, what was found late or by the user that a check could have found, which run
   gave no answer? Cheapest fix with the most effect, measured, noted in `journal/harness.md`.
5. Start the watch again.

A fix starts with an idea the user said yes to, and ends as a draft in the user's fork: the steps are in HANDOVER.md, "From an idea to a pull request". Another agent reviews it; you read the diff and the runs that prove it. Never open a pull request on the main repository before the user has reviewed the draft.

Report to the user in short, plain words: what is proven, what is not, what needs their decision.

## The agents

Agents of an ended session cannot be reached. Start new ones; branches, worktrees and journals stay. Every brief says: read HANDOVER.md,
LEARNINGS.md, README.md and your journal first, work only in your worktree, report what is measured and what is not verified.

| agent | branch, worktree | games | task |
|---|---|---|---|
| sync | `testbed-sync`, `.worktrees/sync` | a, b | Reproduce and fix desyncs and stuck turns: matches of 50+ turns with several seeds, reloads with one game restarted, a player who rejoins; a bot that uses governors, policies, envoys, trade |
| crash | `testbed-crash`, `.worktrees/crash` | d (`CIV_BENCH=d`) | Crashes from real matches and the others in BACKLOG.md. For each: can it happen with the mods of the save installed? 8 clean runs in a row before one counts as fixed |
| speed | `testbed-perf`, `.worktrees/perf` | c | Turn rollover 10 times faster. Alternating A/B runs (`tools/ab.sh`), several of each; the game's state must stay identical |
| harness | `testbed`, `civ-6-bge` | e (`grow`), f (tests) | Reliable and fast runs, errors found within seconds, shared tools, the shared baseline build |
| reviewer, one for each fix | `.worktrees/pr-<fix>` | none | Check a fix it did not write: every way into a game, players with and without the fix, macOS with Windows, both architectures. Put it alone on the right base, run the tests, write the text of the pull request |
