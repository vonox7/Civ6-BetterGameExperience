"""Does an autosave written with background_saves=on hold: loaded again, and when the game is left while it is being written?

    CIV_OFFLINE=1 python3 testbed/tools/autosave_check.py <build> [save] [quit]      STARTS GAME C, five times, about 8 minutes

1 control  option off: 5 turns; the state of each turn, and the game's own autosaves of them
2 quit     option on: 2 turns, then the game is told to quit by its own script as the next turn begins, while the autosave is written
3 load     loads the autosave of 2, plays 2 turns: the same states as the control? Then loads another save the same way, plays a turn
4 kill     loads the autosave written during that load, plays a turn, then the game is killed while the autosave is written: no broken file
           under the final name, only the temporary one
5 swept    a new game removes that temporary file with its first autosave
slow_save.c holds the writing in 2 to 4, so that all this happens in the middle of it: 3 s, and 8 s for the quit, as the game takes more than 3 s to
shut down before it ends its process (1228-170931). With `quit` only 1 and 2, with `load` only 3 to 5, with `kill` only 4 and 5, with the states
of the last control and the first save in place of the autosave of 2. With `inside-off` or `inside-on` only: another save loaded from
the handler of an event, without the menu and without leaving the game first, which crashed it in 1228-171100; `off` is the control without background_saves.
With `menu` only: a load through the game's menu, without background_saves.
With `lost` only: 3 autosaves compared with those of the game, then one that cannot get its name: what the player sees, and the next one.
With `plain` only: a new game without any mod, saved and loaded through the menu.
CIV_CFG=<line,line> adds options of BGE to all games.
After each game: the autosaves are whole (every one is unpacked) and no temporary file is left.
"""
import hashlib, json, os, re, shutil, subprocess, signal, struct, sys, time, zlib
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import BED, C, wait
signal.signal(signal.SIGTERM, lambda *a: sys.exit("terminated"))
build, save = BED / "builds" / sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "late_t136"
auto, cfg = C.saves("Single") / "auto", C.bge / "rollover_proxy.cfg"
MINE = "Players[Game.GetLocalPlayer()]:IsTurnActive()"
# Runs once, when the next turn begins: from inside the game, as a question from outside takes 0.3 s. The turn may come back to the player before.
AT_NEXT_TURN = """
    local turn = Game.GetCurrentGameTurn()
    local function leave() if not TB_left and Game.GetCurrentGameTurn() > turn then TB_left = true print('@leaving') %s end end
    Events.LocalPlayerTurnBegin.Add(leave)"""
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


def end_until(over):
    """Ends the turn, again while it comes back, until `over`."""
    turn = C.turn()
    for _ in range(12):
        try:
            if C.turn() == turn: end_turn()
        except (OSError, civ.TunerError): pass
        if wait(over, 6, 0.1): return True
    return False


def begin(name, option, file=None, slow=False):
    """A fresh game with this save (the testbed's, or a file). Its run and start time."""
    os.environ.pop("CIV_INSERT", None)
    if slow: os.environ["CIV_INSERT"] = str(civ.build("slow_save", "tools/slow_save.c"))
    C.stop(); began, run = time.time(), civ.new_run(f"autosave-{name}")
    cfg.write_text(f"maj_auto=off\njob_queue=on\nbackground_saves={option}\nslow_log=350\n" + os.environ.get("CIV_CFG", "").replace(",", "\n") + "\n")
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


LOAD = """Network.LoadGame({Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.SINGLE_PLAYER, IsAutosave = false,
        IsQuicksave = false, Directory = SaveDirectories.DEFAULT}, ServerType.SERVER_TYPE_NONE)"""


def load_by_menu():
    """As a player: the game's load menu lists the saves, one is chosen, "Load", "Yes"."""
    C.lua("LoadGameMenu", "UIManager:QueuePopup(ContextPtr, PopupPriority.Current)", 30)
    choose = """(function() for i, f in ipairs(g_FileList or {}) do if string.find(tostring(f.Name), 'testbed') then SetSelected(i) if not Controls.ActionButton:IsDisabled() then return 'found' end end end return 'none' end)()"""
    if check(wait(lambda: C.ask("LoadGameMenu", choose) == "found", 30, 0.2), "the load menu lists the save, its button is active"):
        print("   ", C.lua("LoadGameMenu", "print(g_FileList[g_iSelectedFileEntry].Path) OnActionButton() OnLoadConfirmModCompatibility()", 30), flush=True)


def load_other(inside=False):
    """Ends the turn and loads the first save as the next one begins: once its autosave is being written, or `inside` the handler of the game's event."""
    shutil.copy(BED / "saves" / f"{save}.Civ6Save", C.saves("Single") / "testbed.Civ6Save")
    turn = C.turn()
    if inside:
        C.lua("InGame", AT_NEXT_TURN % LOAD)
        return end_until(lambda: not C.pid() or C.turn() == first)
    if check(end_until(lambda: any(auto.glob("BGE_autosave_*"))), "an autosave is being written"):
        load_by_menu()


def loaded_other():
    """The load screen of a load inside the running game is through and has its button; clicks it. Clicked earlier, the next load would crash."""
    began = time.time(); time.sleep(2)  # The load has begun by then.
    done = wait(lambda: not C.pid() or C.ask("LoadScreen", "Controls.ActivateButton:IsHidden()") == "false", 60, 0.2) and C.pid()
    if check(done, f"the other save is loaded, button after {time.time() - began:.0f} s"):
        C.lua("LoadScreen", "OnActivateButtonClicked()"); time.sleep(3); ready()
    return done


def finish(began, run, expected=None, temporary=0):
    """Closes the game, looks at its files and log. `expected`: what the log has to say."""
    C.stop()
    log = C.bge / "RolloverProxy.log"; log = log.read_text(errors="replace") if log.exists() else ""  # The build no-bge writes none.
    for line in log.splitlines():
        if "background saves" in line or "plantage" in line or re.match(r"  (pc|0x)", line): print("   ", line[:150], flush=True)
    new = sorted(f for f in auto.glob("*.Civ6Save") if f.is_file() and f.stat().st_mtime > began)
    sizes = {f.name: whole(f) for f in new}
    check(new and all(sizes.values()), f"{run.name}: {len(new)} autosaves unpack whole: {sizes}")
    check(len(left := list(auto.glob("BGE_autosave_*"))) == temporary, f"{len(left)} temporary files, expected {temporary}")
    check(("NOT written" in log) == ("lost" in run.name) and "DIFFERENT" not in log, "the log tells of a failure only if there was one")
    if expected: check(re.search(expected, log), f"the log has '{expected}'")
    crashed = civ.reports_since(began)
    for report in crashed: shutil.copy(report, run)
    check(not crashed, f"no crash report {[r.name for r in crashed]}")
    (run / "result").write_text("ok\n" if not failed else f"FAILED: {failed}\n"); (run / "turns.csv").write_text("turn,s\n")
    civ.archive(run, [C], began, C.dylibs())
    return new


civ.quiet([C]); old = cfg.read_bytes() if cfg.exists() else None
try:
    civ.build_shim(), civ.steam(), civ.keep_preference()
    states = {}
    if "menu" in sys.argv[3:]:
        game = begin("menu", "off"); first = C.turn(); check(turn_over(), f"turn {C.turn()} reached")
        shutil.copy(BED / "saves" / f"{save}.Civ6Save", C.saves("Single") / "testbed.Civ6Save"); time.sleep(int(os.environ.get("CIV_REST", 0))); load_by_menu()
        if loaded_other():
            known = {int(t): v for t, v in json.loads((BED / "autosave_check.json").read_text()).items()}
            check(C.turn() == first and state() == known[first], f"turn {C.turn()}, state as in the control")
            check(turn_over() and state() == known[first + 1], f"turn {C.turn()}, state as in the control")
        check(C.pid(), "the game lives"); finish(*game); raise StopIteration
    if "plain" in sys.argv[3:]:
        mods = C.user / "Mods.sqlite"; kept_mods = mods.with_suffix(".testbed"); shutil.copy(mods, kept_mods)
        try:
            os.environ.pop("CIV_INSERT", None); C.stop(); began, run = time.time(), civ.new_run("autosave-plain")
            cfg.write_text("maj_auto=off\njob_queue=on\n"); C.start(build); civ.menu(C, build)
            print(C.lua("MainMenu", """for _, m in ipairs(Modding.GetInstalledMods()) do if m.Enabled and not m.Official then Modding.DisableMod(m.Handle) end end
                local n = 0 for _, m in ipairs(Modding.GetInstalledMods()) do if m.Enabled and not m.Official then n = n + 1 end end print('mods still on', n)""", 60), flush=True)
            C.lua("MainMenu", """GameConfiguration.SetToDefaults() GameConfiguration.SetRuleSet('RULESET_EXPANSION_2')
                GameConfiguration.SetGameSpeedType(DB.MakeHash('GAMESPEED_ONLINE')) Network.HostGame(ServerType.SERVER_TYPE_NONE)""", 60)
            check(wait(C.turn, 120, 1), "a new game without mods"); time.sleep(5); C.lua("LoadScreen", "OnActivateButtonClicked()"); time.sleep(5); first = C.turn()
            print(C.lua("InGame", "local n = 0 for _, m in ipairs(Modding.GetActiveMods()) do n = n + 1 print(Locale.Lookup(m.Name)) end print(n, 'active')"), flush=True)
            C.lua("InGame", """Network.SaveGame({Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.SINGLE_PLAYER, IsAutosave = false,
                IsQuicksave = false})""", 30); time.sleep(4)
            C.lua("InGame", "TestbedMark = 1"); load_by_menu()
            check(wait(lambda: not C.pid() or (C.turn() == first and C.ask("InGame", "TestbedMark") == "nil"), 60) and C.pid(), "the save is loaded")
            time.sleep(5); check(C.pid() and C.turn() == first, "the game lives, 5 s later"); finish(began, run)
        finally: C.stop(); shutil.move(kept_mods, mods)
        raise StopIteration
    if "lost" in sys.argv[3:]:
        if "short" not in sys.argv:
            game = begin("verify", "verify")
            for _ in range(3): check(turn_over(), f"turn {C.turn()} reached")
            time.sleep(3); equal = (C.bge / "RolloverProxy.log").read_text(errors="replace").count("verify: EQUAL"); finish(*game)
            check(equal >= 3, f"{equal} autosaves equal to the game's")
        game = begin("lost", "on"); check(turn_over(), f"turn {C.turn()} reached")
        for f in auto.glob("*.Civ6Save"):
            if f.is_file() and f.stat().st_mtime < game[0]: f.unlink()
        taken = auto / f"AutoSave_{C.turn() + 1:04d}.Civ6Save"; taken.mkdir()  # A folder of that name: the rename fails.
        try:
            C.lua("StatusMessagePanel", "local show = OnStatusMessage function OnStatusMessage(text, ...) TestbedSaid = text show(text, ...) end")
            check(turn_over(), f"turn {C.turn()} reached")
            check(wait(lambda: "BGE" in (C.ask("StatusMessagePanel", "TestbedSaid") or ""), 15), f"the game says: {C.ask('StatusMessagePanel', 'TestbedSaid')}")
            time.sleep(1); shutil.copy(C.shot(), game[1] / "message.png")
        except (OSError, civ.TunerError) as e:
            if C.pid(): subprocess.run(["sample", str(C.pid()), "2", "-file", str(game[1] / "hang.sample")], capture_output=True)
            print("FAIL", repr(e)[:200], "game", "lives" if C.pid() else "is gone", flush=True); failed.append("the game answers"); finish(*game); raise StopIteration
        finally: taken.rmdir()
        check(turn_over(), f"turn {C.turn()} reached"); time.sleep(2)
        check((auto / f"AutoSave_{C.turn():04d}.Civ6Save").is_file(), "the game wrote the next autosave itself")
        finish(*game); raise StopIteration
    for option in ("off", "on"):
        if f"inside-{option}" in sys.argv[3:]:
            game = begin(f"inside-{option}", option); first = C.turn(); check(turn_over(), f"turn {C.turn()} reached")
            load_other(inside=True); time.sleep(5); check(C.pid(), "the game lives"); check(C.turn() == first, "the other save is loaded")
            finish(*game)
    if any(a.startswith("inside") for a in sys.argv[3:]): raise StopIteration
    kept = BED / "autosave_check.json"
    if {"load", "kill"} & set(sys.argv[3:]):
        states = {int(t): v for t, v in json.loads(kept.read_text()).items()}; first = min(states) ; start = first; left = None
    else:
        game = begin("control", "off")
        first = C.turn(); states[first] = state()
        for _ in range(5): check(turn_over(), f"turn {C.turn()} reached"); states[C.turn()] = state()
        print("control:", states, flush=True); kept.write_text(json.dumps(states)); start = first + 3
        finish(*game)

        for f in auto.glob("*.Civ6Save"): f.unlink()  # Those of the control have the same names.
        os.environ["SLOW_SAVE_MS"] = "8000"
        game = begin("quit", "on", slow=True)
        for _ in range(2): check(turn_over(), f"turn {C.turn()} reached"); check(state() == states[C.turn()], f"turn {C.turn()}: state as in the control")
        C.lua("InGame", AT_NEXT_TURN % "Events.UserConfirmedClose()")
        check(end_until(lambda: not C.pid()), "the game has quit by itself")
        left = auto / f"AutoSave_{first + 3:04d}.Civ6Save"
        finish(*game, expected="quitting waited"); del os.environ["SLOW_SAVE_MS"]
        if "quit" in sys.argv[3:]: raise StopIteration

    kept_during = BED / "saves/autosave_during.Civ6Save"
    if "kill" not in sys.argv[3:]:
        for f in auto.glob("*.Civ6Save"):
            if f != left: f.unlink()
        os.environ["SLOW_SAVE_MS"] = "8000"
        game = begin("load", "on", left, slow=True)
        check(C.turn() == start and state() == states[start], f"{left.name if left else save} loads, turn {C.turn()}, state as in the control")
        for _ in range(2): check(turn_over(), f"turn {C.turn()} reached"); check(state() == states[C.turn()], f"turn {C.turn()}: state as in the control")
        load_other()
        loaded = loaded_other()
        kept_during.unlink(missing_ok=True)
        if check(wait(lambda: not list(auto.glob("BGE_autosave_*")), 15), "the autosave written during the load has its name"):
            shutil.copy(max(auto.glob("*.Civ6Save"), key=lambda f: f.stat().st_mtime), kept_during)
        if loaded:
            check(state() == states[first], "its state is that of the control")
            check(turn_over() and state() == states[first + 1], "and the turn after it")
        finish(*game, expected="(a save or load|listing the saves) waited"); del os.environ["SLOW_SAVE_MS"]

    if not kept_during.exists(): raise StopIteration
    game = begin("kill", "on", kept_during, slow=True)
    check(C.turn() and state() == states.get(C.turn()), f"autosave written during the load loads, turn {C.turn()}, state as in the control")
    check(turn_over(), f"turn {C.turn()} reached")
    check(wait(lambda: not list(auto.glob("BGE_autosave_*")), 15), "its autosave is written"); before = {f.name for f in auto.glob("*.Civ6Save")}
    check(end_until(lambda: any(auto.glob("BGE_autosave_*"))), "an autosave is being written")
    os.kill(C.pid(), signal.SIGKILL); wait(lambda: not C.pid(), 10)
    check({f.name for f in auto.glob("*.Civ6Save")} == before, f"killed: no file besides {sorted(before)}")
    finish(*game, temporary=1)

    game = begin("swept", "on"); time.sleep(4)
    finish(*game)
except StopIteration: pass
finally:
    C.stop(); os.environ.pop("CIV_INSERT", None)
    if old is None: cfg.unlink(missing_ok=True)
    else: cfg.write_bytes(old)
    civ.restore_preference()
print("RESULT:", f"{len(failed)} failed: {failed}" if failed else "all ok", flush=True)
sys.exit(bool(failed))
