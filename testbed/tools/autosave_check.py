"""Does an autosave written with background_saves=on hold: loaded again, and when the game is left while it is being written?

    CIV_OFFLINE=1 python3 testbed/tools/autosave_check.py <build> [save]      STARTS GAME C, four times, about 6 minutes

1 control  option off: 5 turns; the state of each turn, and the game's own autosaves of them
2 quit     option on: 2 turns, then the game is told to quit by its own script as the next turn begins, while the autosave is written
3 load     loads the autosave of 2, plays 2 turns: the same states as the control? Then loads another save the same way, plays a turn
4 loaded   loads the autosave written during that load, plays a turn
After each game: the autosaves are whole (every one is unpacked) and no temporary file is left.
"""
import hashlib, re, shutil, signal, struct, sys, time, zlib
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import BED, C, wait
signal.signal(signal.SIGTERM, lambda *a: sys.exit("terminated"))
build, save = BED / "builds" / sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "late_t136"
auto, cfg = C.saves("Single") / "auto", C.bge / "rollover_proxy.cfg"
MINE = "Players[Game.GetLocalPlayer()]:IsTurnActive()"
# Runs once, when the player's next turn begins: from inside the game, as a question from outside takes 0.3 s.
AT_NEXT_TURN = "Events.LocalPlayerTurnBegin.Add(function() if not TB_left then TB_left = true print('@leaving') %s end end)"
failed = []


def check(ok, what):
    print("ok  " if ok else "FAIL", what, flush=True)
    if not ok: failed.append(what)
    return ok


def whole(file):
    """Length of the unpacked game state, None if the file is cut or damaged."""
    data, best, at = file.read_bytes(), None, -1
    while (at := data.find(b"\0\0\1\0\x78\x9c", at + 1)) >= 0:
        raw, p = b"", at
        while p + 4 <= len(data):
            n = struct.unpack("<I", data[p:p + 4])[0]
            if n > 0x10000 or p + 4 + n > len(data): break
            raw += data[p + 4:p + 4 + n]; p += 4 + n
            if n < 0x10000:
                try: best = max(best or 0, len(zlib.decompressobj().decompress(raw)))
                except zlib.error: pass
                break
    return best


def state():
    wait(lambda: C.ask("InGame", MINE) == "true", 20)
    time.sleep(1)
    return hashlib.sha256("\n".join(civ.marked(C.lua("InGame", (civ.HERE / "state.lua").read_text(), 30))).encode()).hexdigest()[:12]


def begin(name, option, file=None):
    """A fresh game with this save (the testbed's, or a file). Its run and start time."""
    C.stop(); began, run = time.time(), civ.new_run(f"autosave-{name}")
    cfg.write_text(f"maj_auto=off\njob_queue=on\nbackground_saves={option}\nslow_log=350\n")
    C.start(build); civ.menu(C, build)
    if file:
        shutil.copy(file, BED / "saves/autosave_check.Civ6Save")
    civ.load("autosave_check" if file else save, "c"); time.sleep(3); ready()
    return began, run


def ready():
    civ.no_screens(C); C.lua("NotificationPanel", civ.CLEAR_NOTIFICATIONS)


def end_turn():
    C.lua("InGame", "UI.RequestAction(ActionTypes.ACTION_ENDTURN, {REASON = 'UserForced'})")


def turn_over():
    turn = C.turn()
    for _ in range(45):
        end_turn()
        if wait(lambda: (C.turn() or 0) > turn and C.ask("InGame", MINE) == "true", 6 if _ else 12, 0.2): return True
        if not C.pid(): return False
        if C.ask("InGame", MINE) == "true": C.lua("InGame", civ.VOTE)
    return False


def finish(began, run, expected=None):
    """Closes the game, looks at its files and log. `expected`: what the log has to say."""
    C.stop()
    log = (C.bge / "RolloverProxy.log").read_text(errors="replace")
    for line in log.splitlines():
        if "background saves" in line: print("   ", line, flush=True)
    new = sorted(f for f in auto.glob("*.Civ6Save") if f.stat().st_mtime > began)
    sizes = {f.name: whole(f) for f in new}
    check(new and all(sizes.values()), f"{run.name}: {len(new)} autosaves unpack whole: {sizes}")
    check(not list(auto.glob("BGE_autosave_*")), "no temporary file left")
    check("NOT written" not in log and "DIFFERENT" not in log, "no failure in the log")
    if expected: check(re.search(expected, log), f"the log has '{expected}'")
    crashed = civ.reports_since(began)
    check(not crashed, f"no crash report {[r.name for r in crashed]}")
    (run / "result").write_text("ok\n" if not failed else f"FAILED: {failed}\n"); (run / "turns.csv").write_text("turn,s\n")
    civ.archive(run, [C], began, C.dylibs())
    return new


civ.quiet([C]); old = cfg.read_bytes() if cfg.exists() else None
try:
    civ.build_shim(), civ.steam(), civ.keep_preference()
    states = {}
    game = begin("control", "off")
    first = C.turn(); states[first] = state()
    for _ in range(5): check(turn_over(), f"turn {C.turn()} reached"); states[C.turn()] = state()
    print("control:", states, flush=True)
    finish(*game)

    game = begin("quit", "on")
    for _ in range(2): check(turn_over(), f"turn {C.turn()} reached"); check(state() == states[C.turn()], f"turn {C.turn()}: state as in the control")
    C.lua("InGame", AT_NEXT_TURN % "Events.UserConfirmedClose()"); end_turn()
    check(wait(lambda: not C.pid(), 45, 0.2), "the game has quit by itself")
    left = auto / f"AutoSave_{first + 3:04d}.Civ6Save"
    finish(*game, expected="quitting waited")

    game = begin("load", "on", left)
    check(C.turn() == first + 3 and state() == states[first + 3], f"autosave of the quit loads, turn {C.turn()}, state as in the control")
    for _ in range(2): check(turn_over(), f"turn {C.turn()} reached"); check(state() == states[C.turn()], f"turn {C.turn()}: state as in the control")
    shutil.copy(BED / "saves" / f"{save}.Civ6Save", C.saves("Single") / "testbed.Civ6Save")
    C.lua("InGame", AT_NEXT_TURN % """Network.LoadGame({Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.SINGLE_PLAYER, IsAutosave = false,
        IsQuicksave = false, Directory = SaveDirectories.DEFAULT}, ServerType.SERVER_TYPE_NONE)"""); end_turn()
    if check(wait(lambda: C.turn() == first, 90, 1), "the other save is loaded"):
        C.lua("LoadScreen", "if not ContextPtr:IsHidden() then OnActivateButtonClicked() end"); time.sleep(3); ready()
        check(state() == states[first], "its state is that of the control")
        shutil.copy(during := auto / f"AutoSave_{first + 6:04d}.Civ6Save", BED / "saves/autosave_during.Civ6Save")
        check(turn_over() and state() == states[first + 1], "and the turn after it")
    finish(*game, expected="a save or load waited")

    game = begin("loaded", "on", BED / "saves/autosave_during.Civ6Save")
    check(C.turn() == first + 6, f"autosave written during the load loads, turn {C.turn()}")
    check(turn_over(), f"turn {C.turn()} reached")
    finish(*game)
finally:
    C.stop()
    if old is None: cfg.unlink(missing_ok=True)
    else: cfg.write_bytes(old)
    civ.restore_preference()
print("RESULT:", f"{len(failed)} failed: {failed}" if failed else "all ok", flush=True)
sys.exit(bool(failed))
