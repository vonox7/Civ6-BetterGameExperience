# Backlog: where things stand

The only place for the state of the work. Details and exact commands: `Now` in the journal of each topic.

## Now (2026-12-26, 22:40, handed over, nothing runs)

No game, series or agent is running. **Starting Civ 6 for tests needs no question any more** (user, 2026-12-27). They want few repeats, and one topic at a time to save tokens.

1. **Speed: `event_speed=8` shortens the wait of a player from 5.62 to 4.06 s a turn (28 %)**, tank era, same final state. The human ends the turn, no autoplay.
   One run each on `late_t136`: repeat before quoting it. Corrected build `f0592e7`, branch `event-speed` (local). The 2 times of `ab3` are withdrawn (it also sped up
   own moves), and autoplay cannot measure the option, as it has no local player: use `tools/human_turns.py`. `quick_updates` alone 0.17 s (3 %, small but
   the same sign in all rounds), `parallel_saves` alone 0.03 s: noise. One save (`multi_t76`), autoplay, single player. Series `ab3`, [journal/perf.md](journal/perf.md).
   Next: one more pair, then the game tests under "event_speed, before the pull request". **Profiled** (4.15 s a turn, table in
   [journal/perf.md](journal/perf.md)): computing 1.85 s, autosave 0.52, animations of others 0.6, idle between the steps 1.2.
   **With `background_saves` and `quick_updates` on top: 3.62 s (2 runs), about 36 % less than without any option.** Autosaves byte-identical, 7 of 7. Branch `testbed-save-bg`,
   all options together: `testbed-perf-v3`, build `perf-v5`.
   Next: (a) before a pull request for `background_saves`: load an autosave it wrote, quit and load right after a turn starts, an independent review; (b) measure the real wait
   without the tuner (its answers take 0.33 s); (c) let the AI play during the player's turn (idea of the user, single player first. **Decided by the user on 2026-12-27: AI
   units may move meanwhile, as an option, off by default.** Study in work, notes go to `journal/early_ai.md`): first by reading, then one launch. For more than 2 times the computing has to go down.
2. **Congress bug (user: players see different world congresses) and other leads from streams**: [journal/streams.md](journal/streams.md). First pass only; watch the clips next.
3. **Notification panel crash**, see "Crash" 4. Fix for players written and tested offline (`77612a3`, branch `notification-panel-fix`, local only). **Not tried in the game.**
4. The terrain PR stays on hold: with the BGE reset 6 of 6 rejoins desynced at turn 6. BBG #690 has the published results of both rejoin series.
5. Harness: bring the `Harness:` commits of `testbed-perf` (`435f66a` to `8b04199`) into `testbed`, without its startup_proxy changes. Until then run speed series from `.worktrees/perf`.
6. Late game: `queue/run3.sh F` grows the AI match from turn 49. Its step E is done, as `ab3`.

- **Harness**: a larger rework is unfinished in `testbed/wip/`. Its only bench was stuck, and its `play` never ran.
- **Desync after a resume**: reproduced (5 of 5), cured by the BGE fix (0 of 4) and by BBG #690 (0 of 3).
- **Desync after a rejoin** occurred in 6 of 6 controls and 0 of 6 runs with BBG #690. Only the second set of three
  exercised a missed camp draw in both builds. See [the sync journal](journal/sync.md) for the controls and reload results.
- **Crash at turn 109**: came from the save `multi_t107` without its mods, not from BGE. With `tools/optypes.c` 8 runs of 8 clean. **Closed; the save is not used any more.**
- **Speed**: see 1. More than half of a turn was waiting on `multi_t107`; `event_speed` shortens the waits for moves and fights.
- **AI-only game**: latest save `ai_t49`, nothing late yet.
- **Baseline build**: baseline-1, the source of the installed BGE, no fixes added.

## Pull requests already open

The user's own, opened on 2026-12-26. Both fixes are in the default configuration. Check each run's build and BBG override.

| pull request | what it fixes | in our tests |
|---|---|---|
| [BetterBalancedGame#690](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/pull/690) | Synchronized camp shuffles and turn-based Civilized chances. Resume and rejoin results published. Civilized and Windows remain untested in game | `builds/bbg-pr690`, read by the test games instead of the installed file (`shim.m`, `CIV_BBG`; `CIV_BBG=none` for BBG as installed) |
| [Civ6-BetterGameExperience#44](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/44) | macOS crash in a TBB thread (`__cxa_pure_virtual`), the one known from real matches | in `builds/baseline` (source 5a2fe5d, the same code). **Not** in `main-fed7526`, `pr-terrain-rng` |

Both were open at 18:35. Check the build when either changes. The Martyr draw in `scripts/bbg_unitcommands.lua` appears inactive in installed BBG 7.5.1.
See the [script and manifest checks](journal/sync.md). No condemnation was played.

## On the way to a pull request

| improvement | commit | repository | what is missing |
|---|---|---|---|
| Terrain random numbers start afresh with every game (macOS) | `c0d8e19`, branch `macos-terrain-rng` | BGE | blocked by a same-turn rejoin regression |
| Notification panel emptied completely, "clear all" button rebuilt | `77612a3`, branch `notification-panel-fix`, worktree `.worktrees/pr-notifications`, on `fed7526` | BGE | runs in the game against a control (see "Crash" 4), how the button looks |
| Relays when no memory is near: three sync fixes get installed (macOS) | `8704156` | BGE | long matches, review |
| `parallel_saves` | `94128b5` | BGE | no gain on `multi_t76` (0.03 s): try a late save or drop it, loading such a save, review |
| `quick_updates` | `a7149dd` (WIP, to be split) | BGE | 0.17 s of 6.1 s on one save; a second save, a run of the split build, review |
| `event_speed` (off by default, Apple silicon) | `f0592e7`, branch `event-speed`, on `fed7526`; not `a7149dd` | BGE | a second pair, the game tests below |

### event_speed, before the pull request

Review of 2026-12-26: no sign of a desync and the turn timer uses the system clock, both by reading only. In the game:

1. One more pair with `tools/human_turns.py`, better on a second late game: time and final state.
2. A turn played by hand: own moves and fights at normal speed, those of others faster after ending the turn. Watch camera, sound, interface.
3. A nuclear strike by bomber and by missile with `wmd_accel` on: normal speed afterwards.
4. Two players, simultaneous turns, the option on one machine only, fights and a turn timer: no desync, the timer ends on time.
5. Back to the menu, load another game, quit.

## Open work

### Variety: bugs that need a certain leader, map or setting (draft in `tools/variety.py`, preview only)

Many desyncs only show in rare situations: the camp desync needs a camp to be placed, the Martyr one a condemned unit with that promotion. Repeating one save
finds none of the others. So **new test games should differ from each other**, and rare events be provoked instead of waited for.

1. **Read first, it is the cheapest.** Search BBG and the other installed mods for what can differ between two machines: `TerrainBuilder.GetRandomNumber`,
   `math.random`, `Game.GetLocalPlayer` in gameplay code, values kept in script variables (lost on a rejoin), the order of `pairs`. First pass over BBG 7.5.1:
   three uses of the first (two fixed by #690, Martyr appears inactive), none of the second. The Macedon timer, a script variable, is kept in a property of the player and
   read again on loading, so a rejoin is fine. Other variables, the other mods and SQL are not looked at.
2. **All leaders, none is taken as safe.** Each of the four layers can be the cause:
   - *BBG, existing leaders:* most changes are in its data files (`sql/Base`, `XP1`, `XP2`, `NFP`, `LP`, `DLC_*`), so nearly every leader differs from the plain
     game. Code of their own in the scripts too, so these first: Mvemba, Qin (Unifier), Gilgamesh, Ludwig, Julius Caesar, Wu Zetian, Hammurabi, Basil; Inca,
     Sumeria, Macedon, Byzantium, Russia, Mali, Canada.
   - *BBG, new leaders* (`sql/BBG_Expanded`: Te Kinich, Trisong, Ahiram, Al Hasan, Thule, Olympia, Vercingetorix, Spearthrower, Goths, Austria, Taino,
     Stanislaw): they need the separate mod "BBG Expanded", not installed here. **Left out, decided by the user on 2026-12-26:** install it only if reading the code points to a bug.
     Read on 2026-12-26 (BetterBalancedGameExpanded acbf5c6): none found. Of its 12 gameplay scripts 4 are empty and in the others every hook that
     starts them is commented out; no unsynchronised generator; the one SQL file with `random()` is not loaded. The effects are database modifiers run by
     the game itself; those tables were only searched for random and chance, not read line by line. Look again only when a new version has scripts.
   - *BGE:* rewrites functions of the game that depend on leader and civilization, such as `improvements.rs` (may this player build this improvement: traits,
     remembered for each player). A wrong shortcut may show with one leader only. Such options have a mode `verify` that computes both ways and counts
     differences: **run varied games with it, it finds errors without waiting for a desync.**
   - *The plain game:* assume it has bugs of its own, in any leader's ability. Its Lua uses the unsynchronised generator for maps and in a few
     windows, which is no danger in itself; its compiled code is not searched.
3. **Settings read by BBG's scripts:** `BARBS_SETTING` (2 = more camps, 3 = "Civilized"), `BBCC_SETTING`, `BBCC_SETTING_YIELD`, `VICTORY_TRADITIONAL_DOMINATION`,
   `TRADITIONAL_DOMINATION_LEVEL`. Then map script and size, disaster intensity, city-states, number of AIs, game modes. What multiplayer groups commonly
   use comes before the exotic.
4. **Harness:** `new_save <name> <turns> <settings>` already takes settings; leaders and map are missing. Wanted: a run that draws leaders, map and settings
   from a seed, writes them into RUNS.md, plays about 30 turns with a and b, then a rejoin and 10 more. The seed repeats a failure. Vary everything at
   once, and only after a failure take things away one at a time.
5. **Provoke events** through FireTuner on both machines alike or, better, with a save just before them: condemn a Martyr, religious fights, disasters,
   captured cities, nukes, wonders, great people, emergencies, congress. One save for each, kept as a regression test.
6. **Whose bug is it?** Repeat a failure with the same seed: with BGE's options off, then without BBG, then the plain game. That decides where the fix goes
   (a bug of the plain game: through BGE). The harness needs a way to start without BBG and with all options of BGE off.
7. **Coverage table** in journal/sync.md: which leaders, maps, settings and events have run without a desync, and how many turns.

Speed the same way: a result counts once it holds on at least two different late games, as the share of AIs, city-states and units differs.


**Sync**
1. Test Civilized separately. The turn 6 absence already covers a missed camp shuffle followed by another on turn 7.
2. Decide whether the BGE reset still helps once BBG #690 is installed. Check mixed builds.
3. A bot that uses governors, policies, religion, envoys, trade and diplomacy (`tools/bot_next.lua`, never run).
4. Matches of 50+ turns with several seeds, reloads, a player leaving and coming back.
5. **World congress differs between players** (seen by the user in real matches). Leads 1 to 3 in journal/streams.md. Not reproduced, cause unknown.
6. Stuck turn 59 of a real match: guess in journal/sync.md, a log of the client is missing.

**Crash**
1. (Closed: the crash at turn 109.)
2. Pure virtual call on a TBB thread, the only crash known from real matches (2 reports): BGE #44, see above. Probable, not proven.
3. New crashes on the saves of `grow`.
4. **Notification panel of the game: hang or crash, cause confirmed in the source and offline (2026-12-26), fix not tried in the game.** `ClearNotifications()` in the game's
   `NotificationPanel.lua` calls `ReleaseNotificationEntry` while it walks the same list with `ipairs`, so stacked notifications keep an entry. The panel
   then destroys its controls, and the next callback on a dead one loops for ever or writes into freed memory
   ("memory corruption of free block", noticed anywhere, often in libcrypto).
   - Seen: `multi_t76` at the end of autoplay, 7 of 7 runs that finished their turns (the perf journal's 8 of 8 counts one that stuck earlier), also with `builds/baseline`. So not from BGE's speed options.
   - In the testbed only: `bench` clears until nothing is left (`CLEAR_NOTIFICATIONS` in `civ.py`, commit `18eff00` on `testbed-perf`). 16 of 16 clean since.
   - Fix `77612a3`: BGE wraps `ClearNotifications` and releases what the game left. It also repairs BGE's own "clear all" button, which was used
     again after the same destruction. Offline test: passes with the fix, fails without either part. The orchestrator read the diff and repeated the tests.
   - Reach, by reading only: a change of the local player (autoplay, hotseat with about 4 or more stacked notifications). No trigger found in
     normal turns of single player or network matches. Loading and rejoining are open. No crash report of a real match is linked to it.
   - To prove it: build the branch and plain `fed7526`; put a switch on `C.lua("NotificationPanel", CLEAR_NOTIFICATIONS)` in `timed_turns`
     (`civ.py`, `testbed-perf`), else the workaround hides the result; with it off, alternate 3 runs of each of `bench multi_t76 5`. The
     control should hang or crash at the end, the fix should not. BGE's log must say `piles de notifications vidées en entier`, and
     `Lua.log` must not say `BGE notifications : echec`. Details of the crash: [journal/perf.md](journal/perf.md) on `testbed-perf`.

**Speed**, in this order
1. (Single options judged, see `Now`.) Hide moves and fights of others completely, with an option to show them.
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
