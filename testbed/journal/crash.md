# Journal: crashes

## Now (2026-12-26, 18:36, offline)

- No new Civ6 reports from 17:58 through 18:36:12. Game d stays offline while the queue owns the games.
- The libtbb race fits both real-match reports. Causation remains unproven. Baseline-1 has #44's queue fix but **no detector for destroyed jobs**.
  The skipped-task check suggested at 17:44 cannot work with this build.
- The missing-mod crash stays closed. After the queue releases d, merge `testbed`
  and run the `ai_t49` check below. No load or shutdown tested in this pass.

## 18:35 Offline regression plan for grow (2026-12-26)

`saves.py ai_t2 ai_t25 ai_t49` found Online speed and 25 installed mod IDs on each. `tools/save_check.py` decoded
9,752,828 / 11,610,410 / 12,999,640 bytes respectively. All three end the compressed payload with `00 00 ff ff`
and decode to the same lengths with a final empty DEFLATE block appended in memory. The tool's `eof False`
is expected for this flush (see [perf](perf.md)). This checks the streams only. No `bench-ai_t*` in RUNS.md yet.

**Gap in `civ.py` at testbed `0336efc`.** `grow` never calls `archive`. `bench` checks reports and writes
`result` **before** stopping d, then archives immediately. A quit crash can leave `ok` and a late report
can miss the archive too. Check DiagnosticReports again after shutdown. The report filter uses mtime alone,
so run alone and match the process and time if anything appears.

From this worktree root **only once the queue is finished**, with d reserved, idle and still on its normal cfg
(`maj_auto=off`, `job_queue=on` checked offline). Merge first and resolve any conflicts before running.
Check the preflight still prints Online and all mods installed. Run the bench in a background session if needed.

```bash
git merge refs/heads/testbed
python3 -B testbed/saves.py ai_t49
```

```bash
tb="$HOME/Library/Application Support/BetterGameExperience/testbed"
since=$(date '+%Y-%m-%d %H:%M:%S')
(
  head -1 "$tb/builds/baseline/VERSION" || exit 1
  unset CIV_INSERT CIV_PROFILE CIV_MISSING_MODS CIV_BBG
  trap 'python3 testbed/civ.py stop d' EXIT
  CIV_BENCH=d CIV_NOTE=grow-quit python3 testbed/civ.py bench ai_t49 5 "$tb/builds/baseline"
)
```

In the same shell, allow for report creation and repeat the last check before the next run.

```bash
sleep 5
run=$(find "$tb/runs" -maxdepth 1 -type d -name '*-bench-ai_t49' -newermt "$since" -print)
if [ -d "$run" ]; then
  cat "$run/result" "$run/turns.csv"
  grep -F "jobs: sent through libtbb's queue" "$run/d/RolloverProxy.log"
fi
find "$tb/runs" "$HOME/Library/Logs/DiagnosticReports" -name 'Civ6*.ips' -newermt "$since" -print
```

Require five recorded turns after the autoplay handoff, `ok`, the hook line, and no new matching report through
exit. Missing evidence, a lost process or a stall is inconclusive. This tests single-player reload, play and exit
from a LAN save. Even a clean run cannot establish the race caused either multiplayer crash.

## 18:34 Check the queue's reports and the build behind #44

Read-only check of DiagnosticReports, BGE's crash copies and archived runs since 17:58 found 0 new Civ6 `.ips`.
At 18:35:30 the newest filename still ended in 172647. All 23 play rows from 1226-181325-play through
1226-183412-play used `builds/main-fed7526` (19 ok, 4 desync). None exercised #44.

Rechecked the two distinct reports cited at 17:44. Both faulting TBB threads show SIGABRT,
`__cxa_pure_virtual`, exe +0x8cbbec and libtbb +0x18eb0. Both show exe +0x8cac80 and +0x14be7b8 on thread
index 3, consistent with the view update wait in [the analysis](../../analyses/macos/README.md).
The stacks do not identify the stale job. The separate `race` test reported in #44's README at `f1b38d7`
observed 18 early returns in 154,036 rounds on spawn and 0 in 223,249 on enqueue, outside the game.
No race test rerun here.

`builds/baseline/VERSION` says baseline-1, source `5a2fe5d`. `git diff 5a2fe5d f1b38d7` (local fork tip for #44)
changes only README text and three comment lines in `startup_proxy/src/macos_jobs.rs`. Both versions redirect the
exe's spawn import to enqueue. Neither counts sends nor checks the job before execution. The 17:44 counters and
`jobs: task skipped` belong to the instrumented code (see `ee33d65`), not to this baseline. Here `job_queue=off`
just disables the hook. The baseline loader binary contains the queue and disabled messages and no skipped-task string.
Check installation in the log, never infer zero stale jobs from silence.

## 17:58 Closed the missing-mod investigation

8 of 8 clean with `tools/optypes.c` and BGE's usual options (queue/2_crash.log), no product change.
The menu refusal was inferred from `LoadSaveMenu_Shared.lua` line 536 only. `tools/menu_check.py` never ran.
Do not reopen this save. Earlier entries are historical.

## 17:49 With a larger array nothing is written to freed memory

Run 1226-174712 (`optypes` + `freewatch`, 5 turns, `actif=off`): **0** changed blocks, 0 watchpoint hits. Without `optypes`: 5 hits in
3 turns (173717). Same state at the end as all good runs before (`18e919ac08d5`), so the larger array changes nothing in the game.

## 17:44 Crash reports of real matches: two, the same TBB crash

All `Civ6*.ips` on this Mac and in `BetterGameExperience/crashes` read. From real matches: 2026-12-17 (221936) and 2026-12-26 (112532),
both `__cxa_pure_virtual` at `Civ6_Exe_Child+0x8cbbec`. The rest are testbed runs and our own tools.

- Missing mods play no part in what is known: a live match with the same mods for all, and the job is the exe's, not GameCore's.
- Both are from builds before ee33d65, which sends jobs through libtbb's queue and skips a task whose job is destroyed
  (`analyses/macos/README.md`, "Plantages"). The cause is probable there, not proven.
- Evidence since, from the logs of all runs: 77 million sends on the queue path in 57 minutes of play, 0 tasks skipped. **Weak**: the
  original path has 0 skipped as well (34 periods logged), so the race did not show there either. Two crashes in many hours of real play are too
  rare for our short runs. What would prove it: a line `jobs: task skipped` on the original path (`job_queue=off`).

## 17:43 Crashes while quitting: the turn 109 damage, found later

At exit each AI listener is destroyed, and a damaged one crashes there. All three games had loaded `multi_t107`:

| report | place | vtable read | is really |
|---|---|---|---|
| 162515 | `0x43d118` from Military's shutdown `0x852b28` | 0x63bcbe6a8 | GameCore+0x12e66a8, upper half +5 |
| 165219 | `0x3356d4` from the same function, `0x852ad0` | 0x3397824a8 | GameCore+0x12e64a8, upper half +2 |
| 164459 | `0x4453c8` | 0x720617a938 | GameCore+0x1342938, upper half +2 |

The first two tables are next to the known one of Military's listener (0x12e65a8). So: no separate bug, nothing to fix in BGE.

## 17:42 Where the type 9 comes from

- Run 1226-173717 (watchpoint, 3 turns, no crash): 5 hits, players 2, 6 and 14, always index 9 with a count and capacity of 7
  (`Military+0x1a8`). Index 9 of a 32-byte block is +4 of the next one, which is what the 17:05 entry saw.
- The operation holds a copy of its definition at `+0xb0` (name first, hash at `+0xd0`, type at `+0xd4`). It is read from the save as
  it was; only the arrays are matched again with the current types on load.
- Hash 0xdb103f2d is "Naval Op Early" (CRC32 without the last inversion). It is in the unpacked save 4 times, with type 9, and
  in no file of the game or the installed mods. The save lists 10 operation types; `multi_t76` and `ai_t49` list 7.
- Its mod list has 12 mods that are not installed, Real Strategy and Multiplayer Helper among them.
- Dead end: "the array itself was freed and is still used" (index 1). Refuted by the count and the address above.

## 17:22 The watchpoint names the writer; the hang was the tool

Run 1226-172127: watchpoints on 0x77438fc884 and 0x77149d8e44, stopped at `GC+8552f0 < 855680 < 3db790 < 9f6614 < 643068`.
The run then stood still at turn 109. **Not a hang of the game**: the handler of `freewatch.c` did not recognise the
exception as its own (printed as `TR signal 5`), so it left the watchpoint on and the same instruction stopped for ever.
The entry of 17:05 speaks of writes "to freed memory": the blocks were free by chance, it is a write past an array.

## 17:20 Start crash 171146.ips: ours, no bug

A tracing library that put guards behind allocations. The exe relies on `malloc_size` and wrote into the guards.

## 17:05 Freed memory is written to in every run

Run 1226-170427 (freed blocks up to 512 bytes filled with a pattern, kept back, scanned twice a second; no crash): 32-byte blocks
change from `5555dead5555beef` to `5555deae5555beef`, so +1 at offset 4. Always the same four addresses (0x75bd5cc5c0,
0x75d77fedc0, 0x75bb09d8c0, 0x75bb2a2c40), each about once a turn. So the corruption is constant and only the victim is luck.
The stacks of the frees printed there differ each time, the first free was already overwritten: they do not name the owner.

This explains the crash of 1226-163655 exactly: it read a vtable at 0x7107f865a8, and GameCore's base 0x7006ca0000 + 0x12e65a8
(listener of `AI::Military`) is 0x7007f865a8. The upper half is 1 too high. In the other crashes the damaged pointer falls into
system code, hence the "instructions" used as a function pointer; that it is the same listener there is a guess.

## 16:54 The heap itself breaks too

Run 1226-165320 (`MallocScribble=1` and tracing): SIGTRAP in `_xzm_xzone_malloc_freelist_outlined`, a damaged free list, below
GameCore+0x2bdb58. Same cause probably, not proven. `MallocScribble` does nothing in this macOS allocator: useless here.

## 16:40 What the function is (measured, from the RTTI and the Windows map)

`0x3db308` is `AI::Control::Manager::DoTurnActivate(bool)`. It sends the player's off-turn signal (`[player+0x7a0]+0x258`) through
`0x3db944`, `ProtoSignal::Dispatch`; listeners are CityManager, CultureAi, Diplomatic, Economic, Espionage, Governors,
GrandStrategic, Military, Religious and Research. Each is a `std::function` whose 32-byte object is on the heap.
Ruled out: a fault in the listener list itself. This is from reading the code
(reference counts balance on one thread); the list was never seen in memory at a crash.
BGE's `partie_chargee`, which reorders such lists after a load, was suspected; it is off with `actif=off`.

## Counts, `bench multi_t107 5`, game d, `actif=off`

| runs | crashed |
|---|---|
| plain: 163154, 163425 | 1 of 2 (163154, same stack) |
| allocation tracing only: 163807, 164252, 164601, 164900, 165320 | 1 of 5 (165320, in malloc) |
| freed blocks kept back: 165755, 170427 | 0 of 2, expected: a kept block has no new owner |

Other games ran beside most of these (not recorded then). With BGE's options on, by other agents: 162829 and 163655 crashed.
