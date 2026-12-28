"""Opens a save of the testbed for a person to play, in game f: own folder, so nothing touches the player's saves and options.

    python3 testbed/tools/play.py late_t136 event_speed=8,background_saves=on <build> [minutes, 40]      STARTS GAME F

It starts at once, also next to a measured run. New runs then wait until the game is closed, at most for the given minutes. The game stays open until
the person quits it. Without sound, as all test games; CIV_SOUND=1 is not enough, since the options of the test games turn it off as well.
"""
import sys, threading, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import BED, Player, wait

save, options, build, minutes = sys.argv[1], sys.argv[2], BED / "builds" / sys.argv[3], float(sys.argv[4]) if len(sys.argv) > 4 else 40
F = Player("f")
if F.pid(): sys.exit("game f is already open")
civ.WINDOW, civ.IDLE_QUIT = (1600, 1000), 6 * 3600  # Nobody sends Lua while a person plays.
began = time.time()
civ.build_shim(), civ.steam(), civ.keep_preference()
F.setup()
cfg = F.bge / "rollover_proxy.cfg"; old = cfg.read_bytes()
threading.Thread(target=civ.quiet, args=([F],), daemon=True).start()
try:
    cfg.write_text("maj_auto=off\njob_queue=on\n" + options.replace(",", "\n") + "\n")
    F.start(build); civ.menu(F, build); civ.load(save, "f")
    print("READY, turn", F.turn(), "local player", F.ask("InGame", "Game.GetLocalPlayer()"), flush=True)
    if wait(lambda: not F.pid(), minutes * 60, 2): print("closed by the player", flush=True)
    else: print("time is up: other runs may go on, the game stays open", flush=True)
finally:
    cfg.write_bytes(old)  # The game has read it at its start.
    civ.restore_preference()
    run = civ.new_run(f"play-{save}"); (run / "turns.csv").write_text("turn,seconds\n"); (run / "result").write_text("played by a person"); civ.archive(run, [F], began, F.dylibs())
    print([r.name for r in civ.reports_since(began)], flush=True)
