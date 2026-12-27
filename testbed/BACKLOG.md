# Backlog: where things stand

The only place for the state of the work. Details and exact commands: `Now` in the journal of each topic.

## Now (2026-12-27, 12:30)

Starting Civ 6 for tests needs no question any more (user, 2026-12-27). They want few repeats, and one topic at a time to save tokens. The games of all agents wait for one another
(lock in `civ.quiet`), so everything below goes on slowly at the same time.

**Being worked on**

1. **New desync on turn 101** (run 1227-122113-congress, branch `testbed-congress`): BBG with #690, baseline-1, b had restarted its game on turn 81 and joined again. 22 lines differ: units and a
   city of AI 3. Real (then #690 does not cover it), or the two games were compared one AI apart: **not settled, comes first.**
2. **Congress differs between players** (`testbed-congress`, `journal/congress.md` there): not reproduced in 8 matches with 2 or 3 seats, real votes, late votes, rejoins, races at the turn change.
   Three clients on this Mac work. By design each seat may choose only civilizations it has met, so the lists of targets differ. Decided by the user: **do not watch the clips**, play longer
   matches with 2 to 3 seats and 2 to 4 AIs, always Online speed. The alarm of turn 97 (1227-105122) was most likely false: the interface shows a harvested resource one turn longer.
3. **City-states in one batch** (`batch_city_states`, chosen by the user; branch `testbed-bundle`, `journal/bundle.md` there, build `bundle-1`): the game's own message has a field `Passes`. `ai_t49`,
   one run each: 0.86 to 0.68 s a turn. Only the host sends the message, so the host alone needs the option. Missing: equal end state, a late save, two players.
4. **A game of 10 AIs until one wins, a save each turn** (wish of the user; `testbed-ai-game`, `tools/ai_game.py`, saves `ai10_t*`): turn 40 at 12:28. The seats of AIs can be taken when a save is
   hosted: `ai_t49` with 2 players ok (4 turns), with 1 player stuck once, then ok (5 turns). Then about 6 scenarios for 1 or 2 players.
5. **Chart of the wait over a game** (wish of the user; `testbed-early-ai`): `python3 testbed/tools/wait_curve.py` there prints the table from the runs `*-curve-*`. Missing: `late_t101` with the options,
   `_t111`, `_t121`, `_t136`, a repeat of `multi_t76`. Leave out `late_t90`: player 0 is played by the computer in it. Then the plot.

**Next**

- The player's own match (2 humans, turns 60 to 74): 6 of 15 turns ended with a reload of everyone, about 18 to 22 s instead of 3 to 6 s. Find the cause of each and whether #690 covers it. Logs are here.
- Sync hash cache on an Apple Silicon host, 3 seats, `cache_synchro=verify`, no difference allowed. See 9.
- Others' animations over at once, see "Speed" 1a. Offered to the user together with the batch; they chose the batch first.

**Started, not finished**

6. **`event_speed`** (`f0592e7`, branch `event-speed`, local): 5.62 to 4.06 s a turn on `late_t136`. **No gain with two players** (`mp_calm_t76`, 1.65 and 1.67 s against 1.67 s): a single player option for now. First candidate for a pull request to `fork`; what is missing is listed below.
7. **`background_saves`** (`testbed-save-bg`): 0.4 s a turn, autosaves byte-identical in the game, 7 of 7. Missing: load an autosave it wrote, quit and load while one is being
   written, an independent review, a branch of its own on `main`.
8. **Notification panel crash** (`77612a3`, branch `notification-panel-fix`, local): tested offline, **not in the game**. See "Crash" 4.
9. **Relays for three sync fixes on Apple Silicon** (`8704156`, on `testbed-sync` only, **not** in the installed BGE nor in the builds `early-ai-1` and `perf-v5`): queue flush, sync hash cache,
   sync notes with sync repair. Missing: long matches, review. Not related to the Martyr draw of BBG.
10. **Terrain random numbers** (`c0d8e19`): on hold, 6 of 6 rejoins desynced with it.
11. **Harness**: the `Harness:` commits of `testbed-perf`, `-early-ai`, `-congress`, `-ai-game` and `-bundle` are not in `testbed`; `wip/` is unfinished, take pieces only.

**Dropped or on hold** (do not start again without a new reason)

- **AIs during the player's turn** (`early_ai`): stuck at the first talk of an AI in 2 of 2 runs. On hold, [journal/early_ai.md](journal/early_ai.md).
- `quick_updates` (0.1 s or less) and `parallel_saves` (no gain, `background_saves` replaces it for autosaves): recommended to drop, the user has not objected.
- `multi_t107` and its crash at turn 109: closed, the save lacked its mods.

**Where the speed goal stands:** 5.62 s without options, 3.62 s with `event_speed=8`, `background_saves` and `quick_updates` (measured from outside; the game's own log says
3.30 s for the latter, no such number for the former). About 1.85 s of it is computing, spread thin. 10 times faster is not in reach without less computing or AIs that play during the player's turn.

## Pull requests already open

The user's own, opened on 2026-12-26. Both fixes are in the default configuration. Check each run's build and BBG override.

| pull request | what it fixes | in our tests |
|---|---|---|
| [BetterBalancedGame#690](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/pull/690) | Synchronized camp shuffles and turn-based Civilized chances. Resume and rejoin results published. Civilized and Windows remain untested in game | `builds/bbg-pr690`, read by the test games instead of the installed file (`shim.m`, `CIV_BBG`; `CIV_BBG=none` for BBG as installed) |
| [Civ6-BetterGameExperience#44](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/44) | macOS crash in a TBB thread (`__cxa_pure_virtual`), the one known from real matches | in `builds/baseline` (source 5a2fe5d, the same code). **Not** in `main-fed7526`, `pr-terrain-rng` |

Both open on 2026-12-27, 11:00, mergeable, no review yet; the CI of #44 waits for approval by the maintainer. Check the build when either changes. The Martyr draw in `scripts/bbg_unitcommands.lua` appears inactive in installed BBG 7.5.1.
See the [script and manifest checks](journal/sync.md). No condemnation was played.

## On the way to a pull request

| improvement | commit | repository | what is missing |
|---|---|---|---|
| Terrain random numbers start afresh with every game (macOS) | `c0d8e19`, branch `macos-terrain-rng` | BGE | blocked by a same-turn rejoin regression |
| Notification panel emptied completely, "clear all" button rebuilt | `77612a3`, branch `notification-panel-fix`, worktree `.worktrees/pr-notifications`, on `fed7526` | BGE | runs in the game against a control (see "Crash" 4), how the button looks |
| Relays when no memory is near: three sync fixes get installed (macOS) | `8704156` | BGE | long matches, review |
| `background_saves` (off by default, Apple silicon) | `4f22592`, branch `testbed-save-bg` | BGE | loading such a save, quitting and loading meanwhile, review, a branch on `main` |
| `parallel_saves` | `94128b5` | BGE | to be dropped: no gain, `background_saves` replaces it for autosaves |
| `quick_updates` | `a7149dd` (WIP, to be split) | BGE | to be dropped: 0.1 s or less a turn |
| `event_speed` (off by default, Apple silicon) | `f0592e7`, branch `event-speed`, on `fed7526`; not `a7149dd` | BGE | the game tests below |

### event_speed, before the pull request

Review of 2026-12-26: no sign of a desync and the turn timer uses the system clock, both by reading only. In the game:

1. (In work.) A pair on a second late game: time and final state. `late_t136` was measured again at 4.06 s with the option, same final state; without it only once.
2. A turn played by hand: own moves and fights at normal speed, those of others faster after ending the turn. Watch camera, sound, interface.
3. A nuclear strike by bomber and by missile with `wmd_accel` on: normal speed afterwards.
4. (In work.) Two players, simultaneous turns, the option on one machine only: no desync in 40 and 60 turns. A turn timer is not tested.
5. Back to the menu, load another game, quit. Quitting is clean in all runs so far.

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
4. (First ones done with 60 turns, see `Now` 1.) Matches of 50+ turns with several seeds, reloads, a player leaving and coming back.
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
1. **The waits between players** (assessed 2026-12-27, nothing built). The exe asks Game Core for the next player only once Game Core is idle and all events are played (`0x10138f850`),
   so animations and computing never overlap. `multi_t76`, a turn: 5.03 s, 0.76 s of it computing; with all options 2.30 s. Quick movement and quick combat are on already. Candidates:
   a. others' animations over at once (`event_speed` far above 8, or hidden), with an option to show them; b. several players in one go when nothing visible happened between them (now about
   18 to 45 ms of frames for each of 17 players even without animation); c. computing the next player while the last one's animations still play. c is the real parallel one and the riskiest: the
   map lags behind the state, and the refresh of the interface's copy (`0x10138fe60`) waits for held events. First a and b.
   **Match between humans with city-states only** (assessed 2026-12-27): first no reloads, then the sync check, then the city-states. The player's match with 2 humans, turns 60 to 74 (network log, whole
   seconds): 9 normal turns about 3 to 6 s, sync 0 to 2 s, others 2 to 5 s; 6 turns with a reload of everyone about 18 to 22 s. With 11 humans the check alone was 11 to 12 s (below); its cure, the hash cache,
   is on for Windows hosts since BGE 0.15.0 but never installed on Apple Silicon hosts: `8704156` matters there. Two-player test: 9 city-states 0.55 s of 1.63 s, 0.21 s of it computing.
2. **Measure a network turn, by part**: AIs, waits, sync check. BGE's analysis of a real match with 11 humans
   (`analyses/passage_de_tour_reseau/README.md`): turns 50 to 54 took 14 to 17 s, of which **11 to 12 s were the sync check**; after a player came back 59 to
   97 s. Our bench plays alone and does not see this part. Its proposals: the host's hash cache, larger pieces, a new Steam layer.
3. Read `rollover/README.md` before profiling again: Windows measurements of the same question, with fixes that BGE already has. It found a
   cascade of war declarations (2.7 s of one 9 s turn) that computes the yields of every city again and again (`rollover/cascade_guerre.md`).
4. (On hold.) AIs during the human's turn: one hook starts them, but the first talk of an AI stops everything. [journal/early_ai.md](journal/early_ai.md)
5. AIs that think less often (option, all players with BGE): which decisions cost most, and how much weaker do they get?
6. Benchmarks that match real games: single player with the defaults (small map, 6 players, 9 city-states, Prince); multiplayer with several humans,
   BBG and simultaneous turns. What is popular there exactly still has to be checked (community lobbies), not guessed.

**Harness**
1. Finish `wip/`: runs overlap and only speed runs are alone (the queue is the bottleneck), dialogs are closed and retried, every run ends with a
   reason.
2. `grow`: switch the victories off, save every 5 turns. Late single player saves exist (`late_*`, to turn 136), a late multiplayer one is in work (`mp_calm_*`).
3. The reference game: AIs only, turn 1 to the end, a save every 5 turns, once the baseline has enough fixes. The user or a review decides when.
4. Boot takes 21 s: about 8 s load every graphics library (`ArtDefManager`, exe `0x1017886e4`, one worker does most of it), the rest is
   not explained. Easy wins only.
5. x86_64 (Rosetta) is not covered by the FireTuner patches.
6. A rented Windows machine, once something is worth testing there. Needs a graphics card. Before renting, check: may the user's Steam account run
   there beside the Mac, does Windows have the same game version as the Mac (1.0.12.54 here, BGE's Windows notes name .58 and .74), and does the
   testbed have to be ported (`shim.m` and the start are macOS only)?
