#!/usr/bin/env python3
"""lobby_ready.py <build> <case ...> [turns=N] [cfg_a=<line>]: does one press of "Ready" hold with two players?      STARTS GAMES A AND B

A case is the number of AIs and who presses first: 0b = only two players, b (joined) first; 1a = one AI, a (the host) first.
Each game presses the button of the lobby once, the countdown stays as it is, and nothing presses again. Each case starts both games
anew: the button is lost only just after a lobby opens. turns=N: then N turns, both games compared (`play`); a lost press is repeated then."""
import sys, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import A, B
from tools.load_times import settings

SLOTS = """
    local left = %d
    for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
        local c = PlayerConfigurations[i]
        if not Network.IsPlayerConnected(i) then
            if left > 0 then left = left - 1 c:SetSlotStatus(SlotStatus.SS_COMPUTER) c:SetMajorCiv()
            else c:SetSlotStatus(SlotStatus.SS_CLOSED) end
            Network.BroadcastPlayerInfo(i)
        end
    end"""
SEATS = """(function() local n, h = 0, 0
    for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
        local s = PlayerConfigurations[i]:GetSlotStatus()
        if s == SlotStatus.SS_COMPUTER then n = n + 1 elseif s == SlotStatus.SS_TAKEN then h = h + 1 end
    end return h .. ' players, ' .. n .. ' AI' end)()"""
READY = """(function() local t = {}
    for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
        if Network.IsPlayerConnected(i) then t[#t + 1] = i .. (PlayerConfigurations[i]:GetReady() and '+' or '-') end
    end return table.concat(t, ' ') .. (IsLaunchCountdownActive() and ' countdown' or '') end)()"""


def one(build, case, turns):
    ais, first = int(case[:-1]), {"a": A, "b": B}[case[-1]]
    for p in civ.ALL: p.stop()
    civ.start(build)
    # As a player does it: the buttons of the menu, not Network.HostGame.
    A.lua("MainMenu", "OnLANGame()"); time.sleep(1)
    A.lua("Lobby", "OnHostButtonClick()"); time.sleep(1)
    A.lua("HostGame", "GameConfiguration.SetGameSpeedType(DB.MakeHash('GAMESPEED_ONLINE')) OnConfirmClick()")
    civ.join()
    A.lua("StagingRoom", SLOTS % ais)
    want = f"2 players, {ais} AI"
    civ.need(civ.wait(lambda: all(p.ask("StagingRoom", SEATS) == want for p in civ.ALL), 15), want)
    time.sleep(3)
    print(f"case {case}: {want}, before: {A.ask('StagingRoom', READY)}", flush=True)
    seen, began = [], time.monotonic()
    def look(seconds):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            now = " / ".join(str(p.ask("StagingRoom", READY)) for p in civ.ALL)
            if not seen or seen[-1] != now:
                seen.append(now); print(f"  {time.monotonic() - began:4.1f} s  a sees {now.replace(' / ', ', b sees ')}", flush=True)
            time.sleep(0.2)
    for p in (first, B if first is A else A):
        print(f"  {p.name} presses Ready", flush=True)
        p.lua("StagingRoom", "OnReadyButton()"); look(4)
    held = [p.ask("StagingRoom", "PlayerConfigurations[Network.GetLocalPlayerID()]:GetReady()") == "true" for p in civ.ALL]
    if not all(held) and turns:  # The match is what counts: pressed again, as before the fix.
        print("  lost, pressed again", flush=True); civ.launch()
    elif not all(held):
        return f"LOST at {' and '.join(p.name for p, h in zip(civ.ALL, held) if not h)}"
    if not civ.wait(lambda: all(p.ask("InGame", "Game.GetCurrentGameTurn()") for p in civ.ALL), 90, 1): return "held, but NO MATCH"
    result = f"{'held' if all(held) else 'LOST, pressed again'}, match started, {A.ask('InGame', '#PlayerManager.GetAliveMajorIDs()')} civilizations"
    return result + (f", {turns} turns: {civ.play(turns)}" if turns else "")


def main(build, *rest):
    opt = dict(x.split("=", 1) for x in rest if "=" in x)
    civ.quiet(civ.ALL)
    for p in civ.ALL: p.stop(); p.setup()
    old = settings(A, **dict([opt["cfg_a"].split("=", 1)])) if "cfg_a" in opt else None
    results = []
    try:
        for case in (x for x in rest if "=" not in x):
            try: results.append((case, one(civ.BED / "builds" / build, case, int(opt.get("turns", 0)))))
            except SystemExit as e: results.append((case, f"not finished: {e}"))
            print(f"{build} {case}: {results[-1][1]}", flush=True)
    finally:
        for p in civ.ALL:
            for line in (p.bge / "RolloverProxy.log").read_text(errors="replace").splitlines():
                if "text converter" in line: print(p.name, line)
            p.stop()
        if old is not None: (A.bge / "rollover_proxy.cfg").write_text(old)
        civ.restore_preference()
    print("RESULTS", build, *(f"  {c}: {r}" for c, r in results), sep="\n")


main(*sys.argv[1:])
