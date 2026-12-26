# Backlog: where things stand

The only place for the state of the work. Details and exact commands: `Now` in the journal of each topic.

## Now (2026-12-26, 18:32: handed over, no agents running, a script does the leftover runs)

**First look at the script.** `BetterGameExperience/testbed/queue/run2.sh` runs, one after the other: A resume with BBG #690 (done, 3 of 3 clean), B rejoin without a
fix (done, 3 of 3 desync), **C rejoin with BBG #690 (started 18:30)**, D rejoin with the BGE fix alone, E A/B of the speed options on `multi_t76`, F `grow` from
turn 49 (hours). `queue/progress.log` says how far it got; results in `queue/*.log`, `perf/ab2.txt`.
- Still running (`pgrep -fl queue/run`)? Let it work: **no `civ.py stop`, no runs beside it**; or end it by its process id, then `civ.py stop`.
- Gone (it belongs to the earlier session and may end with it)? `bash "$HOME/Library/Application Support/BetterGameExperience/testbed/queue/run3.sh" C D0 D1 E F`
  runs only the steps named; leave out those with an `exit 0` in progress.log.
- A rejoin run only counts if RandCalls.csv shows `AddBarbCamps` after the rejoin.

**Then:** if C is clean, #690 cures rejoining too: ask the user before adding that to its text. If C desyncs, compare RandCalls.csv of a and b: another cause.
If D is clean, open the pull request for `macos-terrain-rng` on `fork`. Next big things: speed plan, "Variety".

`testbed` is merged into all topic branches, and `civ.py` waits until the game knows its DLC, refuses saves with missing mods and checks for Online
speed: seen working in one new match.

- **Harness**: a larger rework is unfinished in `testbed/wip/`. Its only bench was stuck, and its `play` never ran.
- **Desync after a resume**: reproduced (5 of 5), cured by the BGE fix (0 of 4) and by BBG #690 (0 of 3).
- **Desync after a rejoin**: reproduced, 3 of 3 when b is away for one turn, always at turn 6; a reload of everybody healed 2 of 3. Fixes being tested.
- **Crash at turn 109**: came from the save `multi_t107` without its mods, not from BGE. With `tools/optypes.c` 8 runs of 8 clean. **Closed; the save is not used any more.**
- **Speed**: no gain proven. More than half of a turn is waiting; removing all of it gives about 2 times. For more: the plan
  below ("Speed"), after the user's answers of 18:10. Baseline still to be measured on a save whose mods are all here.
- **AI-only game**: latest save `ai_t49`, nothing late yet.
- **Baseline build**: baseline-1, the source of the installed BGE, no fixes added.

## Pull requests already open

The user's own, opened on 2026-12-26 before the testbed worked. Know them before you start on a problem: **both fixes are in all our test games.**

| pull request | what it fixes | in our tests |
|---|---|---|
| [BetterBalancedGame#690](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/pull/690) | Desyncs with barbarian camps: draws them from the game's synchronised generator (`Game.GetRandNum`), and the chance of the setting "Civilized" no longer depends on who rejoined. **Proven in the game for resuming: 3 of 3 clean, 5 of 5 desynced without** (journal/sync.md); in its text since 18:25. Its text lists as untested: "Civilized", rejoining, Windows | `builds/bbg-pr690`, read by the test games instead of the installed file (`shim.m`, `CIV_BBG`; `CIV_BBG=none` for BBG as installed) |
| [Civ6-BetterGameExperience#44](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/44) | macOS crash in a TBB thread (`__cxa_pure_virtual`), the one known from real matches | in `builds/baseline` (source 5a2fe5d, the same code). **Not** in `main-fed7526`, `pr-terrain-rng` |

Both wait for a review by the maintainers. When one is merged or changed: rebuild, and change this table. A third place in BBG still uses the
unsynchronised generator, `scripts/bbg_unitcommands.lua` 142 (Martyr), not covered by #690.

## On the way to a pull request

| improvement | commit | repository | what is missing |
|---|---|---|---|
| Terrain random numbers start afresh with every game (macOS) | `c0d8e19`, branch `macos-terrain-rng` | BGE | the rejoin test |
| Relays when no memory is near: three sync fixes get installed (macOS) | `8704156` | BGE | long matches, review |
| `parallel_saves` | `94128b5` | BGE | proven gain, loading such a save, review |
| `quick_updates` | `a7149dd` (WIP, to be split) | BGE | proven gain, a run of the split build, review |
| `event_speed` | `a7149dd` (WIP, to be split) | BGE | any measurement, how it looks, review |
| Martyr promotion drawn from the synchronised generator (`bbg_unitcommands.lua` 142) | none yet | BBG | the patch, whether it runs on every machine at all; same cause and same change as #690, so it belongs in there while that is open, else its own; ask the user before pushing |

## Open work

### Variety: bugs that need a certain leader, map or setting (idea of the user, 2026-12-26; nothing built yet)

Many desyncs only show in rare situations: the camp desync needs a camp to be placed, the Martyr one a condemned unit with that promotion. Repeating one save
finds none of the others. So **new test games should differ from each other**, and rare events be provoked instead of waited for.

1. **Read first, it is the cheapest.** Search BBG and the other installed mods for what can differ between two machines: `TerrainBuilder.GetRandomNumber`,
   `math.random`, `Game.GetLocalPlayer` in gameplay code, values kept in script variables (lost on a rejoin), the order of `pairs`. First pass over BBG 7.5.1:
   three uses of the first (two fixed by #690, Martyr open), none of the second; the Macedon timer, a script variable, is kept in a property of the player and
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
1. The rejoin test, on a save where camps keep coming.
2. BBG #690 is the cure that does not depend on each player's history: prove it in the game (queue, A to C). With it, is the BGE fix still needed?
3. A bot that uses governors, policies, religion, envoys, trade and diplomacy (`tools/bot_next.lua`, never run).
4. Matches of 50+ turns with several seeds, reloads, a player leaving and coming back.
5. Stuck turn 59 of a real match: guess in journal/sync.md, a log of the client is missing.

**Crash**
1. (Closed: the crash at turn 109.)
2. Pure virtual call on a TBB thread, the only crash known from real matches (2 reports): BGE #44, see above. Probable, not proven.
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
