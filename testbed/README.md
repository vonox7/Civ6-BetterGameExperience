# Testbed: Civilization VI played by scripts, on one Mac

How to run games. Rules and goals: [HANDOVER.md](HANDOVER.md). Where things stand: [BACKLOG.md](BACKLOG.md).

## Goals and how far we are

As of 2026-12-30, evening (goals 5 and 6 new, first priority). **Reached** is the orchestrator's estimate based on completed runs. "Reachable" is a
judgement too. Brought up to date at every review; details in [BACKLOG.md](BACKLOG.md).

| goal | reachable? | reached | what we know |
|---|---|---|---|
| **1. Multiplayer without desyncs, stuck turns and crashes** | mostly; "never" cannot be proven, only long matches without one | **~25 %** | |
| 1a. No desync after resuming a saved match | yes | ~80 % | cause found, fix reviewed: 0 desyncs of 4, without it 5 of 5. Not released, Windows not tested; also 3 of 3 clean with BBG #690 alone |
| 1b. No desync when a player rejoins a running match | yes | ~70 % | BBG #690 passed 6 of 6 on one save, including 3 missed camp shuffles. Unpatched BBG desynced in all 6 controls. BGE reset alone regressed same-turn returns |
| 1c. No desync in long matches (50+ turns, whole game) | unknown until played | ~15 % | 40 and 60 turns with two bots, 124 turns with three seats, and 2 times 39 turns with three seats, a restart and a rejoin (28 Dec, all open sync pull requests in one build) without a desync. 39 more with everything in `all-fixes` and BGE's repair off: only the visibility of a player who just came back. The ban on clearing woods and the open trade window are fixed there. Known difference left: a razed city after a load. Bots use little of the game: no governors, policies, religion or trade |
| 1d. BGE's own sync fixes work on Apple Silicon | yes | ~85 % | three were never installed there; with #46 they are: 35 turns, 3 players, 150,138 hashes, 0 wrong, a provoked difference repaired. Merged on 28 December; #36 switches the hash cache off again |
| 1e. No stuck turns | unknown | ~15 % | one real case (turn 59), perhaps a changed network address: hang reproduced, repair built but not ready for release |
| 1f. No crashes | known ones: yes | ~60 % | turn 109 came from our own test save (8 of 8 runs clean without its cause). The only crash known from real matches is probably fixed by BGE #44, not proven |
| 1g. No desync with any leader, map, setting or rare event | in part | ~5 % | Camp tests cover one Small Pangaea save. The suspected Martyr handler appears inactive |
| **2. Turn rollover 10 times faster**: from "I have finished my turn" until I can play again, middle and late game, single and multiplayer | **open** | **~10 %** | **Corrected 28 Dec:** the older 27 % and 32 % (5.7 to 4.1 s, 6.5 to 4.4 s) hold only with the camera over the middle of the map. With it on the own unit, as after a normal load, `event_limit=350` saves 4 % (4.37 to 4.19 s, one run each; middle of the map 5.78 to 4.46 s). Both options together in a normal view: 4.40 to 3.87 s, 12 % (2 runs each); in multiplayer no gain on turns 77 to 83 with `event_speed=8` |
| 2a. Know where the time goes | yes | ~40 % | Single player spent more than half the time waiting on one save. Multiplayer timing ends before the human can play. The sync check with many humans remains unmeasured here |
| 2b. No waiting for moves and fights of others: hidden, with an option to show them | probably | ~40 % | `event_limit=350`: units of others speed up once they have held the game for 175 ms, scenery and leaders stay normal; no animation wait above 0.35 s in 4 runs, end states equal. Played by the user on 28 Dec: looks good; now an option, off by default; with two players no desync and no gain |
| 2c. Shorter sync check at the end of a turn (multiplayer) | probably | ~10 % | a host's hash cache exists in BGE; on Apple Silicon it runs only with #46: about 30 ms a turn with 3 players, more expected with many |
| 2d. Less computing, same results | partly | ~5 % | `background_saves` takes 0.4 s a turn off the wait; the computing of the AIs (1.85 s) is spread over many places |
| 2e. The human plays while AIs and city-states still take their turns | unknown | on hold | tried with one hook: three AIs played early, then a talk of an AI stopped the turn, 2 of 2 runs |
| 2f. AIs think less often, results differ: only if all players have BGE, and as an option | probably | 0 % | allowed by the user, not started |
| **3. A testbed that runs without anybody** | yes | **~70 %** | |
| 3a. Start, play, save, load, compare, stop by script | yes | ~90 % | works; a bot that uses more of the game is missing |
| 3b. Failures found within seconds, with a reason | yes | ~50 % | Watcher sees all three worktrees and the rejoin driver. Simulated crash detected on the first poll. Shutdown failures can still be missed |
| 3c. Runs beside each other instead of a queue | yes, except speed runs | ~40 % | unfinished in `wip/` |
| 3d. Own saves up to the late game | yes | ~50 % | single player to turn 136 (`late_*`), multiplayer without wonders to turn 101 and more (`mp_calm_*`, `cong*`); a finished game of 10 AIs, 225 turns, one save a turn (`ai10_*`) |
| **4. One pull request for each distinct fix** (very closely related ones together) | yes | **14 merged, 6 open** | BGE #44 to #56 and #58 merged; BGE #67 to #71 and BBG #690 (also as Goaterino/BetterBalancedGame#4) await review; #59 closed by the user, #65 and #66 closed because #67 contains them. New ones start as a draft in the user's fork (HANDOVER.md, "From an idea to a pull request") |

### Goal 5: everything Goaterino asked for runs on the Mac (user, 30 December 2026)

Reached for a row means all four: code there, passed on an Apple silicon Mac, passed in a match of Mac **and** PC, merged. All of it is in our
open BGE #67 (branch `mac-sync-parts`): both commits of OzrielTheLost's #60, unchanged, plus our fix for coastal cities. #65 and #66 are closed since 31 December, #67 contains both. Runs: [journal/sync.md](journal/sync.md), 30 December.

Goaterino's message of 30 December, part by part: `creation_sur_place` = 5a, `loyaute` = 5b, `relecture` = 5c, compact check, compressed repairs and `index_synchro` = 5d, `controles_perimes` = 5e, `baisse_bits` = 5f; the promised match of Mac and PC = column "Mac and PC", 31 December: [journal/crossplay.md](journal/crossplay.md).

| goal | code | Mac to Mac | Mac and PC | merged |
|---|---|---|---|---|
| 5a. Objects on one side only are created or removed in place (`creation_sur_place`) | #67 | passed (unit, city, district; the coastal city without ships was a fault of #60, also on Windows, fixed) | not exercised: no match needed it | no |
| 5b. City loyalty in the check (`loyaute`) | #67 | passed: reported, created with the city, every one resent and equal again | passed | no |
| 5c. All 14 re-read fixes (`relecture`) | 3 in `main`, 11 in #67 | passed: every object of the match resent (4,095 at turn 84, 4,929 at turn 123), equal at the next check | only after a real difference (`x3`: repaired, equal afterwards) | no |
| 5d. Compact check, compressed repairs, `index_synchro` | #67 | passed | passed | no |
| 5e. Checks of a match that was left (`controles_perimes`) | #67 | passed, both | passed: rejoin and restart, both hosts | no |
| 5f. A player with fewer fixes joins a Mac host (`baisse_bits`) | #67 | passed, both (Intel Mac imitated) | passed: PC with 5 fixes joins a Mac with 7, 5 on for both (`x1`) | no |

### Goal 8: the finish line (user, 1 January 2027, evening)

The desync work is done when both hold for one build of all fixes, without test logging (branch `finish-line`). What gets fixed until then: HANDOVER, "Fix by impact".

1. **20 matches of 50 turns or more, in a row with the same build:** no desync, no reload, no repair by the sync check, equal random numbers on every turn, no hang, no crash. Hosts (Mac, PC), number of computers (2, 3), maps, start
   (new, taken over from AIs at 60 to 120, no AI) and returns (rejoin, restart) vary. A fault of our scripts does not count, the match is played again. A changed fix starts the count again for what it touches. Differences that the
   notes show but nothing repairs are listed, they do not fail a match.
2. **Turn rollover at most 10 % slower** with all fixes than with BGE `main` (0.18.0), measured on a middle and a late save, alternating, in a match of two and not only in single player.

**State:** see the table in [journal/finish_line.md](journal/finish_line.md).

Not covered, and to be said with every result: Steam lobby, network drops, Intel Macs, two PCs.

### Goal 7: 0 desyncs between Mac and PC (user, 31 December 2026)

Same rules as goal 6, with a PC (rented, 1.0.12.74) in the match. **State, 31 December: every row passes with the branch `all-prs`.** Needs, besides goal 6, the BGE [#70](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/70) `windows-shared-fixes` (the three fixes of #68 and #69 for Windows) and [#71](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/71) `mac-script-numbers` (different maps), open on the main repository since 31 December. Merge order: #67, #68, #69, #70, #71. Details, and what works without Steam: [journal/crossplay.md](journal/crossplay.md).

| goal | scenario | state |
|---|---|---|
| 7a. | Mac hosts, PC joins, 2 AIs, 59 turns of a new match | passed (`x1`) |
| 7b. | PC hosts, Mac joins, 2 AIs, new match, rejoin, restart | first a different map (`x3`), passed with the fix (`x4`) |
| 7c. | two Macs and a PC, Mac hosts, ban, trade, rejoin, restart | passed (`m2`) |
| 7d. | two Macs and a PC, PC hosts, same | passed (`x5`) |
| 7e. | same new map on Mac and PC | passed, 8 map types (1 seed each) |
| 7f. | war, conquest, razed city, returns, turns 50 to 86 | passed (`x14`, `x15`) with the drafts vonox7#14 to #17 |
| 7g. | AIs play alone to turn 60, 80, 100, 120, then people take over; host varied | short matches (6 to 14 turns): random numbers equal in all, 1 repair in `k5` (Mac to Mac, turn 105). Long ones: goal 8 |
| 7h. | no AI at all | passed: PC and two Macs, 39 turns, two returns, a trade, no difference (`n1`) |

### Goal 6: 0 desyncs from Mac to Mac with our pull requests merged (user, 30 December 2026)

Measured with BGE `main` plus our open pull requests (now #67) and BBG with #690, nothing else: worktree `.worktrees/pr60`, build `sync1`. **Reached when all rows pass on two
different saves or seeds each.** A match passes only if **no** archive differs at any check, the random numbers are equal on every turn, nobody reloads because of a
difference, and no game gets stuck or crashes. A repaired difference counts as a failure, "harmless" ones too. Differences a test makes on purpose are not used here.

**State, 31 December: every row passes with build `prs1` = #67 + `woods-ban-pr` + `load-equal` (four matches, 152 checks, 0 repairs, random numbers equal on all turns). Left for the goal: none of the three is merged. The last two are open on the main repository since 31 December as BGE #68 (`mac-clearing-ban`) and #69 (`mac-rejoin-same-state`, the content of `load-equal`). Measure again on `main` once they are in.**

| goal | scenario | state |
|---|---|---|
| 6a. | 3 players and AIs, trades and a conquest, 10 turns or more | passed: `y1`, `y2` with #67; **0 repairs with `prs1`** (`z1`, `z2`, `t1`). The blocked AI after a trade came from our script (journal, 31 December 03:20) |
| 6b. | a player leaves and joins again | with #67: a few remembered maps differ once at the return, repaired. **With `prs1`: 0 repairs** (`z1`, `z2`, `z3`) |
| 6c. | a player restarts the game and joins again | with #67: as 6b, and a barbarian tree at every check afterwards if the unit that started its raid is dead. **With `prs1`: 0 repairs** (`z1`, `z2`, `z3`) |
| 6d. | a saved match is loaded again | passed: every run above starts from a saved match that all games load |
| 6e. | late game, turn 120 and later | **0 repairs with `prs1`**, turns 121 to 136 with ban, trade, restart and rejoin (`z2`) |
| 6f. | a new match from turn 1, 30 turns | **0 repairs with `prs1`**, 62 checks, trade, rejoin, restart (`z3`); with #67 alone 2 (`n1`) |
| 6g. | votes of the World Congress with real effects, among them the ban on clearing woods | **0 repairs with `prs1`** after real votes of three players on turns 81 and 121 (border control, military advisory, trade treaty, energy treaty, victory points) and with the woods ban set by cheat in every game (`z1`, `z2`). Not seen: a voted woods ban |

Two causes are left, both in the game itself: the remembered map after a load, and the raid that points at a dead unit ([journal/sync.md](journal/sync.md), 31 December).

## Running games

All games run at Online speed. Two games play a multiplayer match against each other (sync issues, crashes); a third one times turns
(performance). Nothing needs a click. The windows can be watched meanwhile.

```bash
python3 testbed/civ.py start && python3 testbed/civ.py lobby && python3 testbed/civ.py launch   # about 1 min
python3 testbed/civ.py play 10
python3 testbed/civ.py save early                       # a match on turn 3 is good for barbarian camps, below
python3 testbed/civ.py reload_test early b 5 3 [folder]  # resume it with only b restarted, 5 turns, 3 times, after a control
python3 testbed/civ.py bench multi_t76 5 [folder with other dylibs]
python3 testbed/civ.py stop
```

`python3 testbed/civ.py` alone lists every command. Each run leaves its result, times, logs and crash reports in
`~/Library/Application Support/BetterGameExperience/testbed/runs`.

## How it works

- **Isolation.** Each game has its own home folder (`HOME`, `CFFIXED_USER_HOME`) under `testbed/{a,b,c,d,e,f}` of
  that folder. The player's saves, options, logs and installed BGE are not written. One thing is shared: the
  macOS preference `DisplayFullScreen`; `start` keeps its value and `stop` puts it back, so always `stop`.
- **Control.** FireTuner, the game's own debug console (`EnableTuner 1`, TCP 4318 + offset). `tuner.py` speaks its
  protocol: Lua in any UI state. One client at a time.
- **`shim.m`**, injected beside BGE: moves the ports, places the window, takes screenshots, and keeps FireTuner open
  in network games. **That last patch must never go into a BGE release**: closing it is what stops players
  from running Lua in games with others.
- **`bot.lua`** plays a turn with the orders the interface sends, which travel over the network. Not smart.
- **`state.lua`** prints the game state. `play` compares both games every turn: a different line is a desync.
  `bench` keeps it at the end: a faster build must end in the same state.
- `grow` makes late saves without anybody playing: AIs play a LAN match with all mods from turn 1. Victories should be off, but are still on.
- `bench` uses the game's autoplay. Turn N is timed from the start of N to the start of N + 1.

## Saves

`python3 saves.py` lists them with speed and mods. A save with mods that are not installed is refused, as the game's own menu does;
`CIV_MISSING_MODS=1` loads it all the same and says so in RUNS.md. On 2026-12-26, all at Online speed:

| save | what | mods |
|---|---|---|
| `ai_t2`, `_t25`, `_t49` | first trial of `grow`, victories possible | 25, all installed |
| `sync_t3`, `sync_t9` | a and b alone, turn 3 for barbarian camps | 25, all installed |
| `sync_camps_t3` | Small Pangaea, turn 3, repeated camp draws around a rejoin | see [sync journal](journal/sync.md) |
| `multi_t76`, `single_t50` | real matches of the player, with other people: **never publish them or what was played on from them (`late_*`)**; use `ai10_*` or `cong*`, cleaned with `bug_tools/clean_save.py` | 27, all installed |
| `late_t80`, `_t90`, `_t101`, `_t111`, `_t121`, `_t131`, `_t136` | `multi_t76` played on by the AI; tanks are common from `_t126` on. `_t131` starts an era: its dedication blocks a human's turn | as `multi_t76` |
| `mp_calm_t26`, `_t51`, `_t76`, more to come | two bots and AIs over LAN, no natural wonders, disasters at 0 (none with BBG) | as installed on 2026-12-27 |
| `ai10_t1` to `ai10_t225`, `ai10_end` | 10 AIs alone on a Large map, every turn, until seat 7 won on turn 225. No natural wonders, disasters 0 | 25, all installed |
| `multi_t107` (moved to `never_use/`) | real match, **never use again**, for nothing: 13 mods missing, crashes at turn 109, its AI plays wrongly | 40, 13 not installed |

**Scenarios** from `ai10`, one command, with 1 or 2 players in seats that AIs played: `python3 testbed/tools/ai_game.py boot <name> <1|2> [turns]`. `CIV_STAY=1` leaves the games open,
`CIV_OFFLINE=1` boots one player without Steam's login, as a single player game that starts 2 to 3 turns later (for `end` use `boot ai10_t219 1 4 7`).
What has been run and what not: [journal/ai_game.md](journal/ai_game.md).

| name | turn | seats | what |
|---|---|---|---|
| `early` | 30 | 9, 8 | 2 cities each |
| `mid` | 75 | 9, 5 | Middle Ages, 6 and 5 cities |
| `congress` | 100 | 2, 9 | World Congress on turn 101, the two at war |
| `war` | 210 | 2, 4 | 12 and 13 cities, the two at war |
| `late` | 217 | 1, 5 | 35 and 42 units, tanks; **not yet run with 2 players** |
| `end` | 222 | 7, 2 | 3 turns before the victory of seat 7; **not yet run with 2 players** |


## Which BGE runs

- **`builds/baseline`** (in the data folder, `BetterGameExperience/testbed`), for every command without a dylib folder. The first
  line of its `VERSION` is its number and source, the rest lists the fixes in it. The player's installed BGE is not used.
- The column BGE of RUNS.md names the folder, that line, and switches in `rollover_proxy.cfg` other than the usual two. The file
  stays as it is in the game's home from run to run: put it back after a test.
- Only the orchestrator changes the baseline: fixes that are reviewed and proven by runs. Never compare times across two
  baselines, and name both builds in every comparison.
- Give your own builds a `VERSION` too: first line `<what>, source <commit>`.

**Which BBG runs:** the installed one from the Steam workshop, with the file of BBG #690 instead of the original (`builds/bbg-pr690`). The column of notes
in RUNS.md says so. `CIV_BBG=none` for BBG as installed: no longer used, the bug is proven (HANDOVER, rules); with the newest harness it also needs `CIV_CONTROL=1`. Never remove or change the workshop's own files.

## Shared tools

Run from `testbed/`. Run folders are those of `runs/`, addresses those of the arm64 disassembly.

| question | call |
|---|---|
| Is one build or setting faster than another? | `tools/ab.sh <result file> <save> <turns> <n> <name>:<folder in builds>:<cfg line>,<cfg line> ...`: alternating runs in game c. Overwrites the cfg of game c |
| How often does a run fail? | `tools/repeat.sh <label> <n> <save> [dylib folder]`: `bench` in game d, n times, and what ran beside it |
| Where does the time of a turn go? | `CIV_PROFILE=1 python3 civ.py bench <save> 3`, then `turnprofile.py <run> threads`, `tree`, `flat`, `callers`. Slows turns by half: only the shares count |
| What does Game Core wait for between players? | a build with `tools/diag/macos_diag_perf.rs`, then `tools/waits.py <stdout.log>` and `tools/stuck.py <stdout.log>` |
| Who writes to freed memory? | `tools/freewatch.c`, injected with `CIV_INSERT=<dylib>`: how to build it is at its top. **Its first version hung the game itself** (its watchpoint fired for ever, journal/crash.md): suspect the tool before the game |
| Which code crashed? | `python3 crash.py <file.ips>...`: stack of the thread that crashed |
| What does the function at an address do? | `tools/dis.sh gc\|exe <hex address>` |
| Who calls it? | `python3 tools/callers.py gc\|exe <hex address without 0x>...`, once `dis.sh` has run |
| Which vtables does a class have? | `python3 tools/vt.py gc\|exe <RTTI name>` |
| Is a save complete? | `python3 tools/save_check.py <file>...`: decompresses it, prints a checksum of its content |
| A quick build for arm64 | `tools/build.sh <name>`, into `builds/<name>`. For pull requests and the baseline: `macos_dylibs.sh` |
| Which mods and speed has a save? | `python3 saves.py [save]...` |
| Does anything need a look? | `python3 watch.py 0` |

## Known traps

- Two games logging on to 2K at the same instant: one is refused, and hosting then hangs. `start` waits 5 s
  between them and restarts a game that is not logged on.
- **Windows check of BGE on this Mac**: Homebrew's cargo has no targets. In `proxy` and `startup_proxy`: `PATH="$(dirname "$(rustup which cargo --toolchain stable)"):$PATH" cargo check --target x86_64-pc-windows-gnu --locked`.
- **All games of a match hang, each sends and none receives** (net_message_debug.log: `timeoutTime > ENET_PEER_TIMEOUT_MINIMUM / 2`, growing): the Mac's address changed. A LAN match keeps the address of its start; on
  2026-12-27 at 19:03 the wired adapter was unplugged (1227-190156) and the match never recovered. Compare `szPrivateAddress` in net_connection_debug.log with `ifconfig`, then repeat the run. Do not plug or unplug a dock during a match.
- `SIGTERM` only opens the "Exit to Desktop" dialog. `stop` quits through Lua, then kills.
- The address of every patch is checked against the bytes of game 1.0.12.54 (arm64). After a game update, the
  start log (`<home>/stdout.log`) says `FAILED`, and Lua stops answering once in a game.
- Lua: `a and b:Method and ...` is a syntax error, write `b.Method`. Mods print to the same connection, so
  scripts mark their lines with `@`.
- A game nobody drives quits by itself after 10 minutes without a Lua request. Stop yours earlier: an idle game uses 3 to 6 cores.
- State that GameCore keeps from one game to the next: `resume` with one game restarted shows it, both restarted
  (`ab`) is the control. BBG adds barbarian camps on turns 3 to 5 of a new match, later only once one is cleared.
- After a crash macOS shows "Civilization VI quit unexpectedly". Nothing waits for it. Never click Reopen: that starts
  the player's own game.
- Quit your own game before a run: it shares the CPU, and the ports of game a.
