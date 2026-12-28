# Learnings: mistakes not to repeat

Read this before the first run. One line for the rule, then what taught it. Findings about the game itself are in the journals.
A new one goes under `Lessons` in your journal; the orchestrator moves it here.

## Saves and games

- **Test on games we played ourselves, with exactly the mods installed here.** `multi_t107`, from a real match with 13 mods that are missing
  here, cost hours: its crash at turn 109 and three crashes while quitting came from the missing AI mod, not from BGE or the game.
- A save keeps the game speed it was started with.
- The game's own menu checks the mods of a save before a load; our scripts go round that check, so they have to do it themselves.
- A save only shows a bug if its cause occurs after it: the desync needed a camp, and BBG adds those on turns 3 to 7 or after one was cleared.
- In a sync test the history of each player counts, not only the save: restart one, both or none, and leave and rejoin.
- A load right after the menu appears can fail with "Mods has not been purchased": the game is asking 2K what the player owns. Seen
  twice in exactly that half second (run 1226-173043, and game f at 17:41); `ready()` waits for the answer.
- Check a fact before acting on it: `grow` was stopped at turn 49 for a wrong speed, but all our saves had been at Online speed all along.
- A sync run proves nothing if the event it is about never came: look for it in RandCalls.csv (`AddBarbCamps`) before counting the run.
- Compare events on both sides before, during and after a rejoin. BBG #690 changed the order of rolls. With the same save and orders, a camp was drawn on turn 5 only in the control.
- Builds to compare must differ in the one change only: the `testbed*` branches hold an older `macos_jobs.rs` than the baseline.

## Measuring

- **Nothing else may run beside a speed run.** Idle test games used 2.5 to 6 cores and doubled the turn times of others. All times of
  2026-12-26, 16:28 to 17:14, are worthless for that reason.
- Compare builds in alternating runs (A, B, A, B), several of each, same save, same baseline. Never use times from different hours.
- Screens the game opens by itself have to be switched off, nobody closes them. The timeline only covers the map (`SuppressInfoPopups 1`). The natural
  disaster screen **stops a single player game** until it is closed: probably why run 1226-174856 was stuck. Both off in `bench` since 18:15 on
  2026-12-26; do not compare times across that. The user noticed it, we had not.
- **Turn times from before and after 2026-12-28, 20:00 cannot be compared**, for two reasons. Every test game now runs with `event_limit=350` (units of others speed up once they have
  held a turn for 175 ms), unless its cfg names `event_limit` or an `event_speed`: `event_limit=0` for the normal speed. RUNS.md names the value of each run. And since 19:00 loads wait
  for the button of the load screen, which puts the camera on the own unit instead of the middle of the map: 1.4 s a turn less on `late_t136`, with nothing changed in BGE.
- **Know where the camera looks before measuring animations.** Only what it sees holds a turn. Ours looked at (0, 0) for two days, over the land of others.
- Profilers change the times: ours makes a turn 8.8 s instead of 5.6 s. Take shares from it, never seconds.
- A short `sample` misleads: it said 28 % of a turn is waiting, whole turns showed more than half.
- The bench overstates animations: it also moves the units of the human player.
- A new turn number does not mean the human has control. The last archived rollover in six clean LAN runs ended before player 0 became active. Report the two times separately.
- Two identical runs do not always end in the same state. An equal state proves something, one different state does not.
- Count a crashed or lost run as lost, never as a pass or a time.

- **During autoplay there is no local player (-1)**: options that ask whose turn it is do nothing then. Measure what a player waits for with `tools/human_turns.py`.
- An answer of FireTuner takes 0.33 s, so times taken from outside are about that much too long. `turn_log=on` (branch `testbed-early-ai`) gives the wait from the game's own log.
- Check the setup in the running game, not in the script: natural wonders were "excluded" with an empty list, and only the count of wonder plots on the map showed it.

## Finding causes

- **First ask whether our own setup is to blame**: save, mods, harness, tools. That was the answer to the turn 109 crash, to a crash at the start
  (our tracing library) and to a turn that stood still (our watchpoint tool).
- Always run a control, the same test without the change or with both games restarted.
- Where it crashes is often not where the damage was done. Find who wrote (`tools/freewatch.c`), not who read.
- "Reproduced" means the mechanism here, not the real match. Say which.
- Ask of every fix whom it could hurt: players without it, on another system, or who rejoin. The desync fix looked perfect in 4 of 4
  runs, and only that question showed its two limits.
- A fix has to be seen working in the log. Three BGE sync fixes had never been installed on this Mac, and nobody had noticed the line.
- Check that a script is actually loaded. BBG 7.5.1 includes a suspect Martyr draw in a file its manifest never loads.
- An agent that did not write a fix reviews it, and reads the logs instead of the claims.
- Read the registers of a crash before calling it new: three crashes while quitting showed a table address of the game plus 2 or 5 times
  2^32, the same damage as at turn 109. The place alone made them look like bugs of their own.
- `MallocScribble` is no help: it did nothing in a test here. Guards of our own behind blocks crash
  the exe, which writes up to `malloc_size`. Keeping freed blocks back (`tools/freewatch.c`) works.
- Check a watch tool in a toy program first, with a hit: ours stopped the game for ever because it did not know its own signal.

## Harness

- Stop a run with `kill -TERM` on its Python process: stopping the task around it skips the cleanup and leaves changed settings in the test games.
- The World Congress waits for the vote of every human, also of a bot (`VOTE` in `civ.py`, `testbed-early-ai`). Its screens stay open if the vote does not go through them.
- Runs end with a reason within seconds. No long timeouts, and every game is closed also after a failure.
- Read the outcome of each attempt. A rejoin series can exit successfully with three desyncs. Check for crash reports after shutdown too, as `bench` records its verdict before quitting.
- Quit games through Lua: `SIGTERM` only opens a dialog. Start them 5 s apart: two logins to 2K at once make hosting hang.
- The connection to a game may drop just after a load: ask again instead of giving up.
- Never `pkill` by name, never `civ.py stop` without a name while others work: only what you started.
- Keep builds in `builds/`, not in a temporary folder: RUNS.md has to name something that still exists.
- `macos_dylibs.sh` needs rustup's cargo first in PATH; Homebrew's has no x86_64 target.
- Light graphics do not make the boot faster (21 s either way).
- A series reads `civ.py` again for every run: do not leave a merge conflict or half an edit in the worktree it runs from.

## Working together

- The orchestrator does not do the work itself: while it did, stuck runs and idle games went unnoticed.
- What one agent improves for all has to reach all, or the others run into the same thing again.
- "No desync" is only true for the leaders, map, settings and events of that game. Say which they were; vary them (BACKLOG.md, "Variety").
- Look for pull requests that exist already (`gh search prs --author=@me`) before working on a problem: agents spent an afternoon on a desync that BBG
  #690 of the user already fixed, and listed its cure as an idea nobody had written.
- One place for each fact, one branch for each file: copies of the same state in four files soon contradicted each other.
- A test that patches its own binary depends on the linker: with Homebrew's cargo `write_code` lay on the page it replaced (SIGBUS), with rustup's not. Try both before calling a fix broken. (28 Dec)
- A crash with a BGE frame in the stack is not yet BGE's: run it once with two empty dylibs in place of BGE (build `no-bge`). On 28 December that cleared #47 in one run; the fault was `civ.load`, which left the load screen before its button was there. (28 Dec)
- A cleaned save of a match knows no host any more: everybody lands one seat too far and the lobby waits for ever. `civ.resume` puts the players on their seats if the save is called `pub_*`. Tell readers of a pull request to swap seats too. (28 Dec)
- The Lua state `StagingRoom` also exists inside a running match: use `LoadGameViewState.log` to see that a load began. `sampler.c` crashes when recording starts with the game; macOS's `sample -wait` works.
