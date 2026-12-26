# Testbed: Civilization VI played by scripts, on one Mac

Taking over? Start with [HANDOVER.md](HANDOVER.md).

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

- **Isolation.** Each game has its own home folder (`HOME`, `CFFIXED_USER_HOME`) under `testbed/{a,b,c,d}` of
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
- `grow` makes late saves without anybody playing: AIs play a LAN match with all mods from turn 1, nobody can win.
- `bench` uses the game's autoplay. Turn N is timed from the start of N to the start of N + 1.

## Saves

`python3 saves.py` lists them with speed and mods. A save with mods that are not installed is refused, as the game's own menu does;
`CIV_MISSING_MODS=1` loads it all the same and says so in RUNS.md. On 2026-12-26, all at Online speed:

| save | what | mods |
|---|---|---|
| `ai_t2`, `_t25`, `_t49` | first trial of `grow`, victories possible | 25, all installed |
| `sync_t3`, `sync_t9` | a and b alone, turn 3 for barbarian camps | 25, all installed |
| `multi_t76`, `single_t50` | real matches of the player | 27, all installed |
| `multi_t107` | real match, **do not use**: crashes at turn 109 without its AI mod | 40, 13 not installed |

## Which BGE runs

- **`builds/baseline`** (in the data folder, `BetterGameExperience/testbed`), for every command without a dylib folder. The first
  line of its `VERSION` is its number and source, the rest lists the fixes in it. The player's installed BGE is not used.
- The column BGE of RUNS.md names the folder, that line, and switches in `rollover_proxy.cfg` other than the usual two. The file
  stays as it is in the game's home from run to run: put it back after a test.
- Only the orchestrator changes the baseline: fixes that are reviewed and proven by runs. Never compare times across two
  baselines, and name both builds in every comparison.
- Give your own builds a `VERSION` too: first line `<what>, source <commit>`.

## Shared tools

Run from `testbed/`. Run folders are those of `runs/`, addresses those of the arm64 disassembly.

| question | call |
|---|---|
| Is one build or setting faster than another? | `tools/ab.sh <result file> <save> <turns> <n> <name>:<folder in builds>:<cfg line>,<cfg line> ...`: alternating runs in game c. Overwrites the cfg of game c |
| How often does a run fail? | `tools/repeat.sh <label> <n> [dylib folder]`: `bench` in game d, n times, and what ran beside it |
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
| Does the crash of `multi_t107` go away with room for its mod's types? | `tools/optypes.c`, injected with `CIV_INSERT` |
| Does anything need a look? | `python3 watch.py 0` |

## Known traps

- Two games logging on to 2K at the same instant: one is refused, and hosting then hangs. `start` waits 5 s
  between them and restarts a game that is not logged on.
- `SIGTERM` only opens the "Exit to Desktop" dialog. `stop` quits through Lua, then kills.
- The address of every patch is checked against the bytes of game 1.0.12.54 (arm64). After a game update, the
  start log (`<home>/stdout.log`) says `FAILED`, and Lua stops answering once in a game.
- Lua: `a and b:Method and ...` is a syntax error, write `b.Method`. Mods print to the same connection, so
  scripts mark their lines with `@`.
- An idle game still uses 3 to 6 cores, and a and b left open beside others slow them down: stop yours when you are done. A game
  quits by itself after 10 minutes without a Lua request.
- State that GameCore keeps from one game to the next: `resume` with one game restarted shows it, both restarted
  (`ab`) is the control. BBG adds barbarian camps on turns 3 to 5 of a new match, later only once one is cleared.
- After a crash macOS shows "Civilization VI quit unexpectedly". Nothing waits for it. Never click Reopen: that starts
  the player's own game.
- `crash.py <file.ips>...` prints the stack of the thread that crashed.
- Quit your own game before a run: it shares the CPU, and the ports of game a.

## Working from several agents

Games a and b have one user at a time, and so do c and d (`CIV_BENCH=d`). Work in an own git worktree, build with
`bash macos_dylibs.sh <folder>` and pass that folder to `start` or `bench`. Open work: [BACKLOG.md](BACKLOG.md).
