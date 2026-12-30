#!/usr/bin/env python3
"""old_check.py <build> [cfg line ...]: does a check left in the host's queue disturb the next match?      STARTS GAMES A AND B

Two players from mp_calm_t76. The build (wip/old_check_measure.patch) has the host compare 2 s late, as a slow host would: b's check waits
in the queue meanwhile, and a leaves then (Network.LeaveGame from Lua). Both start mp_calm_t51, without a restart, and play 3 turns.
Read: `stale sync checks`, `measure:` and `check of player 1: N archives repaired` in the log of a."""
import os, re, signal, sys, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import A, B, BED
SAVE, NEXT = "mp_calm_t76", "mp_calm_t51"  # Not the same: a check of the same turn would find no difference.
DELAYS = [1, 0.6, 1.5]  # Seconds from the end of the turn until a leaves.
QUEUED = r"(?:at the menu, |leaving the game with )(\d+)"  # Our build; #60's own line.
END = "UI.RequestAction(ActionTypes.ACTION_ENDTURN)"
build, extra = BED / "builds" / sys.argv[1], sys.argv[2:]
civ.quiet(civ.ALL)
if any(p.pid() for p in civ.ALL): sys.exit("one of the games already runs")
signal.alarm(420)
old, began, run = {}, time.time(), civ.new_run("old_check")
def new_lines(at): return (A.bge / "RolloverProxy.log").read_text(errors="replace")[at:]
try:
    for p in civ.ALL:
        p.setup(); cfg = p.bge / "rollover_proxy.cfg"; old[cfg] = cfg.read_bytes()
        cfg.write_text("\n".join(["maj_auto=off", "job_queue=on", "sync_notes=debug", *extra]) + "\n")
    civ.resume(SAVE, dylibs=build)
    bot = (civ.HERE / "bot.lua").read_text()
    for leave in DELAYS:
        turn = civ.need_turn(); at = len(new_lines(0))
        civ.both(lambda p: p.lua("InGame", bot, 30)); time.sleep(1.5)
        civ.both(lambda p: p.lua("InGame", END)); time.sleep(leave)
        A.lua("InGame", "Network.LeaveGame() Events.ExitToMainMenu()")
        civ.wait(lambda: re.search(QUEUED, new_lines(at)), 15, 0.5); civ.menu(A, build); time.sleep(1)
        queued = (re.search(QUEUED, new_lines(at)) or [0, "0"])[1]
        print(f"leave {leave}: {queued} queued", flush=True)
        print("\n".join(l[:150] for l in new_lines(at).split("\n") if "measure" in l), flush=True)
        if queued != "0": break
        civ.resume(SAVE, dylibs=build)
    else: sys.exit("no check stayed in the queue")
    civ.resume(NEXT, dylibs=build)
    print("play 2:", civ.play(3), flush=True)
finally:
    signal.alarm(0)
    for p in civ.ALL: (run / f"{p.name}.log").write_bytes((p.bge / "RolloverProxy.log").read_bytes())
    log = (A.bge / "RolloverProxy.log").read_text(errors="replace")
    for l in log.split("\n"):
        if re.search(r"stale sync|measure|check of player|sync relay|reload: turn|POL bits \d+ \(launch", l): print(l[:170])
    for p in civ.ALL: p.stop()
    for f, b in old.items(): f.write_bytes(b)
    print("run:", run)
