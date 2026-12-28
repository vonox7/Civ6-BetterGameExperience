#!/usr/bin/env python3
"""menu_times.py <build folder> [rounds] [all|match|probe]: from the start of the game to the first turn, and every freeze of the menus on the way.

Game f, alone on the Mac. Each round is one start: main menu, single player setup, LAN lobby alone, first turn, back to the menu, exit.
Each step runs the game's own function behind the button. For each: the longest pause between two pictures (frame_times.m,
over 35 ms), the sum of these pauses, and for the steps with a wait the seconds until the next screen is there.
"""
import os
import statistics
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ  # noqa: E402
from match_list_times import gaps  # noqa: E402

QUIET = 1.5  # A step is over when no pause ended in the last QUIET seconds.
# Another value than the one shown, by the way of the pulldown.
PICK = """local p = %s.Parameters['%s'] local n = 0
for _, v in ipairs(p.Values) do
    local new = v.Value ~= (type(p.Value) == 'table' and p.Value.Value or p.Value) and not v.Invalid and not tostring(v.Value):find('RANDOM')
    if new then n = n + 1 if n == %d then %s:SetParameterValue(p, v) print('chose', v.Value) return end end
end
error('no other value')"""
GAME, LEADER = "g_GameParameters", "GetPlayerParameters(%s)"


def pick(owner, name, n=1):
    return PICK % (owner, name, n, owner)


def shown(p, state):
    return lambda: p.ask(state, "ContextPtr:IsVisible()") == "true"


def main(build, rounds=2, part="all"):
    build, p = Path(build).resolve(), next(p for p in civ.EVERY if p.name == "f")
    os.environ["CIV_INSERT"] = str(civ.build("frame_times", "frame_times.m"))
    if part == "probe":  # What the file names cost: the rounds take turns, without and with file_names.c.
        plain = os.environ["CIV_INSERT"]
        probe = f"{plain}:{civ.build('file_names', 'file_names.c')}"
    os.environ["CIV_FRAME_MS"] = "35"
    civ.quiet([p])  # Waits until no other run measures.
    p.stop()
    civ.build_shim(), civ.steam(), civ.keep_preference()
    run, found, began, mark = civ.new_run("menus"), {}, time.time(), ""

    def loads():
        log = p.logs / "LoadGameViewState.log"
        return log.read_text(errors="replace") if log.exists() else ""

    def step(name, state=None, code=None, until=None, limit=120):
        name, at = mark + name, time.monotonic()
        if code:
            p.lua(state, code, timeout=60)
        waited = None
        if until:
            civ.need(civ.wait(until, limit, 0.05), name)
            waited = time.monotonic() - at
        while True:
            time.sleep(0.3)
            pauses = gaps(p, at)
            now = time.monotonic()
            if now - at > QUIET and not gaps(p, now - QUIET):
                break
            if now - at > 25 + (waited or 0):
                break  # Something keeps drawing slowly.
        found.setdefault(name, []).append((waited, pauses[0] if pauses else 0, sum(pauses)))
        line = f"{name:46}" + (f"{waited:7.2f} s" if waited else " " * 9) + f"  longest pause {pauses[0] if pauses else 0:6.0f} ms, together {sum(pauses):6.0f} ms"
        print(line, flush=True)
        with open(run / "times.txt", "a") as f:
            f.write(line + "\n")

    try:
        for n in range(rounds):
            print(f"round {n + 1}, {build.name}", flush=True)
            p.stop()
            if part == "probe":
                os.environ["CIV_INSERT"] = probe if n % 2 else plain
                mark = "kept names: " if n % 2 else ""
            (p.logs / "LoadGameViewState.log").unlink(missing_ok=True)
            p.start(build)
            step("start to main menu", until=lambda: p.ask("MainMenu", "UI.IsInFrontEnd() and not ContextPtr:IsHidden()") == "true")
            civ.need(civ.wait(p.ready, 60), "logged on")
            time.sleep(3)
            if part == "all":
                # Single player
                step("create game: open", "MainMenu", "OnAdvancedSetup()", shown(p, "AdvancedSetup"))
                me = LEADER % 0
                for k in (1, 2, 3):
                    step(f"single: leader {k}", "AdvancedSetup", pick(me, "PlayerLeader", k + 3))
                step("single: advanced options", "AdvancedSetup", "OnAdvancedSetup()")
                if n == 0:
                    (run / "setup.png").write_bytes(p.shot().read_bytes())
                for name in ("GameSpeeds", "MapSize", "Map", "GameDifficulty"):
                    step(f"single: {name}", "AdvancedSetup", pick(GAME, name))
                step("single: add an AI", "AdvancedSetup", "OnAddAIButton()")
                step("single: Ruleset", "AdvancedSetup", pick(GAME, "Ruleset"))
                step("single: Ruleset back", "AdvancedSetup", pick(GAME, "Ruleset"))
                step("create game: close", "AdvancedSetup", "OnBackButton() OnBackButton()")
                step("load game: open", "MainMenu", "OnLoadSinglePlayer()")
                step("load game: close", "LoadGameMenu", "UIManager:DequeuePopup(ContextPtr)")
                step("mods: open", "MainMenu", "OnMods()", shown(p, "Mods"))
                step("mods: close", "Mods", "UIManager:DequeuePopup(ContextPtr)")
                step("options: open", "MainMenu", "OnOptions()", shown(p, "Options"))
                step("options: close", "Options", "UIManager:DequeuePopup(ContextPtr)")
            # Match in the LAN, alone with AIs
            step("LAN list: open", "MainMenu", "OnLANGame()", shown(p, "Lobby"))
            step("host game: open", "Lobby", "OnHostButtonClick()", shown(p, "HostGame"))
            step("host game: speed Online", "HostGame", f"""local p = {GAME}.Parameters.GameSpeeds
                for _, v in ipairs(p.Values) do if v.Value == 'GAMESPEED_ONLINE' then {GAME}:SetParameterValue(p, v) return end end error('no Online')""")
            step("host game: confirm to lobby", "HostGame", "OnConfirmClick()", lambda: p.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true")
            if n == 0:
                (run / "lobby.png").write_bytes(p.shot().read_bytes())
            me = LEADER % "Network.GetLocalPlayerID()"
            for k in (1, 2, 3) if part == "all" else (1,):
                step(f"lobby: leader {k}", "StagingRoom", pick(me, "PlayerLeader", k + 3))
            pressed = 0
            while p.ask("StagingRoom", "PlayerConfigurations[Network.GetLocalPlayerID()]:GetReady()") != "true":
                p.lua("StagingRoom", "OnReadyButton()")
                pressed += 1
                time.sleep(1.5)
            print(f"Ready pressed {pressed} times until it held", flush=True)
            step("lobby: ready to loading screen", until=lambda: "Begin()" in loads())
            step("loading screen to first turn", until=lambda: p.turn() is not None and "PostLoadTime" in loads())
            time.sleep(5)
            step("game to main menu", "InGame", "Events.ExitToMainMenu()", lambda: p.ask("MainMenu", "UI.IsInFrontEnd() and not ContextPtr:IsHidden()") == "true")
            time.sleep(3)
            step("create game again: open", "MainMenu", "OnAdvancedSetup()", shown(p, "AdvancedSetup"))
            step("create game again: leader", "AdvancedSetup", pick(LEADER % 0, "PlayerLeader", 5))
            at = time.monotonic()
            p.lua("MainMenu", "Events.UserConfirmedClose()")
            civ.wait(lambda: not p.pid(), 30, 0.05)
            found.setdefault(mark + "exit", []).append((time.monotonic() - at, 0, 0))
    finally:
        p.stop()
        lines = [f"{name:46} wait {statistics.median(w for w, _, _ in r) if r[0][0] else 0:6.2f} s  longest {statistics.median(x for _, x, _ in r):6.0f} ms"
                 f"  together {statistics.median(s for _, _, s in r):6.0f} ms  ({len(r)} times)" for name, r in found.items()]
        print("\nmedians", *lines, sep="\n")
        (run / "medians.txt").write_text("\n".join(lines) + "\n")
        (run / "turns.csv").write_text("turn,rollover_s\n")
        (run / "result").write_text("see times.txt\n")
        civ.archive(run, [p], began, p.dylibs())
        civ.restore_preference()
        print(run)


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3, 4):
        sys.exit(__doc__)
    main(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 2, *sys.argv[3:])
