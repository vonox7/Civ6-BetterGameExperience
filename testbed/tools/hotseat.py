#!/usr/bin/env python3
"""hotseat.py <build> [rounds] [map size] [start era]: two humans on one computer (hotseat), played by bot.lua, game f.

For the fault of the game's notification panel: every change of player empties and rebuilds it. Nothing is changed in the panel, the testbed's own
workaround stays out. Each line shows the largest stacks of notifications of the player whose turn it is. Ends at the first hang or crash.
CIV_OFFLINE=1: needs no login. Results: runs/<time>-hotseat/.
"""
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ  # noqa: E402

F = civ.Player("f")
STACKS = """
    local me, n, out = Game.GetLocalPlayer(), {}, {}
    for _, id in ipairs(NotificationManager.GetList(me) or {}) do
        local x = NotificationManager.Find(me, id)
        if x and x:IsVisibleInUI() then local t = tostring(x:GetTypeName()) n[t] = (n[t] or 0) + 1 end
    end
    for t, c in pairs(n) do if c > 1 then out[#out + 1] = c .. ' ' .. t end end
    table.sort(out)
    print('@stacks ' .. table.concat(out, ', '))"""


# No Lua.log is written here: what the panel prints is kept, to be read at the end.
PRINTS = """
    TB_said = {}
    local real = print
    function print(...) local t = {} for i = 1, select('#', ...) do t[i] = tostring((select(i, ...))) end TB_said[#TB_said + 1] = table.concat(t, ' ') real(...) end"""


def host(size, era):
    F.lua("MainMenu", f"""
        GameConfiguration.SetToDefaults(GameModeTypes.HOTSEAT)
        GameConfiguration.RegenerateSeeds()
        GameConfiguration.SetRuleSet('RULESET_EXPANSION_2')
        GameConfiguration.SetGameSpeedType(DB.MakeHash('GAMESPEED_ONLINE'))
        MapConfiguration.SetMapSize('{size}')
        GameConfiguration.SetStartEra('{era}')
        Network.HostGame(ServerType.SERVER_TYPE_HOTSEAT)""")
    civ.need(civ.wait(lambda: F.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 60), "hotseat lobby")
    F.lua("StagingRoom", """
        PlayerConfigurations[1]:SetSlotStatus(SlotStatus.SS_TAKEN)
        Network.BroadcastPlayerInfo(1)""")
    time.sleep(3)
    print("\n".join(F.lua("StagingRoom", """
        for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
            local c = PlayerConfigurations[i]
            if c:GetSlotStatus() ~= SlotStatus.SS_CLOSED then print(i, c:GetSlotStatus() == SlotStatus.SS_TAKEN and 'human' or 'AI', c:GetPlayerName()) end
        end""")), flush=True)
    F.lua("StagingRoom", "Network.LaunchGame()")
    civ.need(civ.wait(F.turn, 120, 1), "in game")
    F.lua("LoadScreen", "if not ContextPtr:IsHidden() then OnActivateButtonClicked() end")


def one_turn(before):
    """The next human takes over with "OK" as a person would, and plays. Returns who and when, or None if nobody got the turn."""
    now = lambda: F.ask("InGame", "(function() local m = Game.GetLocalPlayer() if m < 0 or not Players[m]:IsTurnActive() then return nil end "
                                  "return Game.GetCurrentGameTurn() .. ' ' .. m end)()")
    changed = lambda: (lambda n: n if n and n not in ("nil", before) else None)(now())
    seat = None
    for _ in range(10):
        seat = civ.wait(changed, 6, 0.2)
        if seat: break
        held = civ.marked(F.lua("InGame", civ.VOTE)) + civ.marked(F.lua("InGame", civ.UNBLOCK))
        if held: print("  ", held, flush=True)
    if not seat: return None
    time.sleep(1.5)  # The panel is rebuilt.
    F.lua("PlayerChange", "if not ContextPtr:IsHidden() then OnOk() end")
    time.sleep(0.5)
    stacks = civ.marked(F.lua("InGame", STACKS))
    orders = civ.marked(F.lua("InGame", (civ.HERE / "bot.lua").read_text(), 30))
    time.sleep(0.5)
    print(seat, *stacks, *orders, sep=" | ", flush=True)
    F.lua("InGame", "UI.RequestAction(ActionTypes.ACTION_ENDTURN)")
    return seat


def main(build, rounds=30, size="MAPSIZE_TINY", era="ERA_ANCIENT"):
    build = build if "/" in build else str(civ.BED / "builds" / build)
    civ.quiet([F])
    began, run, result, played = time.time(), civ.new_run("hotseat"), "ok", 0
    try:
        F.stop()
        civ.build_shim(), civ.steam(), civ.keep_preference()
        F.start(build)
        civ.menu(F, build)
        host(size, era)
        time.sleep(3)
        civ.no_screens(F)
        F.lua("NotificationPanel", PRINTS)
        shutil.copy(F.shot(), run / "start.png")
        seat = ""
        for played in range(2 * int(rounds)):
            seat = one_turn(seat)
            if not seat:
                result = f"STUCK after {played} turns of players" if F.pid() else f"LOST the game after {played} turns of players"
                break
        shutil.copy(F.shot(), run / "end.png")
        said = F.ask("NotificationPanel", "(function() local n, e = #TB_said, '' for _, l in ipairs(TB_said) do if l:find('BGE') then e = e .. l .. '; ' end end "
                                          "return 'block ' .. tostring(BGD_NotificationsVidees) .. ', printed ' .. n .. ' lines, of BGE: ' .. (e == '' and 'none' or e) end)()")
        print("panel:", said, flush=True)
    except (OSError, civ.TunerError) as e:
        result = f"after {played} turns of players the game {'did not answer' if F.pid() else 'was gone'}: {e!r}"
    except SystemExit as e:
        result = str(e)
    if result != "ok" and F.pid():
        subprocess.run(["sample", str(F.pid()), "2", "-file", str(run / "stuck.sample")], capture_output=True, timeout=30)
        try: shutil.copy(F.shot(), run / "stuck.png")
        except (SystemExit, OSError, civ.TunerError): pass
    F.stop()
    if civ.wait(lambda: civ.reports_since(began), 3 if result == "ok" else 15):
        result = f"CRASH, {result}"
    (run / "turns.csv").write_text("rollover_s\n")
    (run / "result").write_text(result + "\n")
    print("result:", result, flush=True)
    civ.archive(run, [F], began, F.dylibs())
    civ.restore_preference()
    sys.exit(0 if result == "ok" else 1)


if __name__ == "__main__":
    if len(sys.argv) < 2: sys.exit(__doc__)
    main(*sys.argv[1:])
