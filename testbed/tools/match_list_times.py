#!/usr/bin/env python3
"""match_list_times.py <build without> <build with>: how long the menu freezes while the online list of matches fills.

One start of game f for each build, alone on the Mac. In each start:
  real      the online list is opened three times for SHOWN seconds, only looked at: nothing here joins or selects a match
  invented  bursts of 37 and 72 invented entries (3 times each) in the empty LAN list, all in one frame, as Steam delivered
            them under Proton (37 in one frame, 72 in a session). Their mods and rules are copied from entries of the real
            list, only in the game's memory; names and players are invented. Without a real entry they have no mods, and the
            output says so: such rows are cheaper to draw.
Prints the pauses between two pictures (frame_times.m) of over 50 ms, and how many entries came in how long. Names, IDs and mods
of real matches are neither printed nor written by this script. NOT RUN YET (written 2026-12-28).
"""
import os
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ  # noqa: E402

SHOWN, BURSTS = 15, (37, 72)
GAP = re.compile(r"frame_times: ([\d.]+) gap ([\d.]+) ms")

# 3: GAMELISTUPDATE_ADD, which is local to Lobby.lua. In the Lua state of the lobby, once a start. The listener runs after the game's own, so `TB_times` also shows each redraw.
PROBE = """
TB_times, TB_models = {}, {}
Events.MultiplayerGameListUpdated.Add(function(action, id)
    if action ~= 3 then return end
    table.insert(TB_times, Automation and Automation.GetTime and Automation.GetTime() or 0)
    local e = Matchmaking.GetGameListEntry(id)
    if e and e[1] and e[1].EnabledMods and #TB_models < 40 then table.insert(TB_models, e[1]) end
end)"""

# The game's own function for a new entry (the global one: BGE's, where it replaced it), with invented entries to read.
BURST = """
local n, search, real = %d, %s, Matchmaking
TB_id = TB_id or 100000
local first = TB_id + 1
Matchmaking = setmetatable({GetGameListEntry = function(id)
    if id < first then return real.GetGameListEntry(id) end
    local k = id - first + 1
    local e = {}
    local model = TB_models[(k - 1) %% math.max(#TB_models, 1) + 1]
    for _, key in ipairs({'GameVersion', 'MapName', 'MapSize', 'MapSizeName', 'RuleSet', 'RuleSetName', 'GameSpeed', 'GameSpeedName',
                          'EnabledMods', 'EnabledGameModeNames', 'GameStarted', 'SavedGame', 'Initialized'}) do
        if model then e[key] = model[key] end
    end
    e.serverID, e.serverName, e.Players = id, 'Invented match ' .. k, ''
    e.numPlayers, e.maxPlayers = k %% 8 + 1, 8
    e.MapName, e.Initialized, e.MapSize = e.MapName or 'Pangaea', e.Initialized or 1, e.MapSize or 'MAPSIZE_STANDARD'
    return {e}
end}, {__index = real})
local ok, err = pcall(function()
    for k = 1, n do TB_id = TB_id + 1; OnGameListUpdated(3, TB_id, LobbyTypes.LOBBY_LAN, search) end
end)
Matchmaking = real
if not ok then error(err, 0) end
print(#g_Listings, #TB_models)"""


def show(p, mode):
    p.lua("MainMenu", f"LuaEvents.ChangeMPLobbyMode(MPLobbyTypes.{mode}) UIManager:QueuePopup(Controls.Lobby, PopupPriority.Current)")
    civ.need(civ.wait(lambda: p.ask("Lobby", "ContextPtr:IsVisible()") == "true", 10, 0.1), "list of matches open")


def hide(p):
    p.lua("Lobby", "Close()")
    time.sleep(2)


def gaps(p, began, ended=None):
    """The pauses that touch this span, longest first, in ms."""
    text = (p.home / "stdout.log").read_text(errors="replace")
    ended = ended or time.monotonic()
    return sorted((float(ms) for end, ms in GAP.findall(text) if float(end) > began and float(end) - float(ms) / 1000 < ended), reverse=True)


def said(found):
    return f"longest pause {found[0]:.0f} ms, {len(found)} over 50 ms, together {sum(found) / 1000:.2f} s" if found else "no pause over 50 ms"


def one(p, build, run, out):
    def tell(line):
        print(line, flush=True)
        with open(out, "a") as f:
            f.write(line + "\n")
    began = time.time()
    p.start(build)
    try:
        civ.menu(p, build)
        assert "frame_times: on" in (p.home / "stdout.log").read_text(errors="replace"), "frame_times.m is not in the game"
        p.lua("Lobby", PROBE)
        tell(f"build {build.name}")
        for n in range(3):
            p.lua("Lobby", "TB_times = {}")
            at = time.monotonic()
            show(p, "STANDARD_INTERNET")
            time.sleep(SHOWN)
            until = time.monotonic()
            times = p.lua("Lobby", "print(#TB_times, #g_Listings, #TB_times > 0 and TB_times[#TB_times] - TB_times[1] or 0)")[-1]
            hide(p)
            tell(f"  real {n + 1}: entries received, shown, seconds from first to last: {times}; {said(gaps(p, at, until))}")
        for count in BURSTS:
            for n in range(3):
                show(p, "STANDARD_LAN")
                time.sleep(3)  # The pauses of opening the list are over.
                p.lua("Lobby", "ClearGameList()")
                time.sleep(0.5)
                at = time.monotonic()
                shown, models = p.lua("Lobby", BURST % (count, "LobbyTypes.LOBBY_LAN"), timeout=60)[-1].split()
                time.sleep(2)
                found, until = gaps(p, at), time.monotonic()
                assert int(shown) >= count - 1, f"only {shown} of {count} entries in the list"
                if n == 0:
                    (run / f"{build.name}-{count}.png").write_bytes(p.shot().read_bytes())
                hide(p)
                tell(f"  invented {count}, {n + 1}: {said(found)} (mods copied from {models} real entries)")
    finally:
        p.stop()
        (run / build.name / "turns.csv").write_text("turn,rollover_s\n")
        (run / build.name / "result").write_text("see the output\n")
        civ.archive(run / build.name, [p], began, p.dylibs())


def main(*builds):
    builds = [Path(b).resolve() for b in builds]
    p = next(p for p in civ.EVERY if p.name == "f")
    os.environ["CIV_INSERT"] = str(civ.build("frame_times", "frame_times.m"))
    civ.quiet([p])  # Waits until no other run measures.
    p.stop()
    civ.build_shim(), civ.steam(), civ.keep_preference()
    run = civ.new_run("match-list")
    try:
        for build in builds:
            (run / build.name).mkdir()
            one(p, build, run, run / "times.txt")
    finally:
        civ.restore_preference()
        print(run)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
