"""A new two-player LAN match with different BGE options on each side: desync check every turn, waits from the log of each game.

    python3 testbed/tools/mp_options.py <turns> <options of a> <options of b> <build> [seconds]      STARTS GAMES A AND B

CIV_KEEP=<name> keeps the match as saves/<name>_t<turn> after every 25 turns; CIV_RESUME=<save> goes on with such a match.

Natural disasters at level 0 (none with BBG; any that happen are counted), no natural wonders. The bots build no world wonders; those of the AIs are counted at the end.
Give both sides turn_log=on for the waits. Everything is stopped after `seconds` (default 570) at the latest.
"""
import os, re, signal, sys, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import A, B, ALL, BED
def out(*_): sys.exit("stopped: time is up or terminated")
signal.signal(signal.SIGTERM, out); signal.signal(signal.SIGALRM, out)
turns, build = int(sys.argv[1]), BED / "builds" / sys.argv[4]
options = {A: sys.argv[2], B: sys.argv[3]}
civ.quiet(ALL)   # Waiting for the runs of others does not count.
if any(p.pid() for p in ALL): sys.exit("a or b already runs")
signal.alarm(int(sys.argv[5]) if len(sys.argv) > 5 else 570)

NO_WONDERS = """
    local all = {}
    for _, row in ipairs(DB.ConfigurationQuery("SELECT FeatureType FROM NaturalWonders WHERE Domain = 'Expansion2NaturalWonders'")) do all[#all + 1] = row.FeatureType end
    GameConfiguration.SetValue('EXCLUDE_NATURAL_WONDERS', all)
    GameConfiguration.SetValue('GAME_REALISM', 0)
    print('@excluded natural wonders', #all)
"""
CHECK = """
    if not TB_disasters then TB_disasters = 0; Events.RandomEventOccurred.Add(function() TB_disasters = TB_disasters + 1 end) end
    local possible = 0
    for row in GameInfo.RandomEvent_Frequencies() do if row.RealismSettingType == 'REALISM_SETTING_MINIMAL' and row.OccurrencesPerGame > 0 then possible = possible + 1 end end
    local plots, wonders, humans, others = 0, 0, 0, 0
    for i = 0, Map.GetPlotCount() - 1 do if Map.GetPlotByIndex(i):IsNaturalWonder() then plots = plots + 1 end end
    for _, p in ipairs(PlayerManager.GetAlive()) do
        if p:IsHuman() then humans = humans + 1 else others = others + 1 end
        for _, c in p:GetCities():Members() do
            for b in GameInfo.Buildings() do if b.IsWonder and c:GetBuildings():HasBuilding(b.Index) then wonders = wonders + 1 end end
        end
    end
    print('@disaster level', GameConfiguration.GetValue('GAME_REALISM'), 'kinds left', possible, 'happened', TB_disasters, 'natural wonder plots', plots, 'world wonders', wonders, 'humans', humans, 'others', others)
"""
CONGRESS = ("WorldCongressIntro", "WorldCongressPopup")
def no_congress(p):
    """The bots vote without the screens (civ.VOTE), which would then stay open over the map."""
    p.lua("WorldCongressIntro", "function OnOpen() end")
    p.lua("WorldCongressPopup", "function ShowPopup() end")
host = civ.host
def host_without(player, settings=""):
    # Between the defaults and the hosting: SetValue calls placed behind the game's name.
    lua = player.lua
    def changed(state, code, *more):
        if "Network.HostGame" in code:
            code = code.replace("Network.HostGame", NO_WONDERS + "\nNetwork.HostGame", 1)
            answer = lua(state, code, *more); print(civ.marked(answer), flush=True); return answer
        return lua(state, code, *more)
    player.lua = changed
    try: return host(player, settings)
    finally: del player.lua
civ.host = host_without

old = {}
try:
    for p in ALL:
        cfg = p.bge / "rollover_proxy.cfg"; old[cfg] = cfg.read_bytes() if cfg.exists() else None
        cfg.write_text("maj_auto=off\njob_queue=on\n" + options[p].replace(",", "\n") + "\n")
    if os.environ.get("CIV_RESUME"): civ.resume(os.environ["CIV_RESUME"], dylibs=build)
    else: civ.start(build); civ.lobby(); civ.launch(); time.sleep(3)
    for p in ALL: no_congress(p)
    for p in ALL:
        found = civ.marked(p.lua("InGame", CHECK, 30)); print(p.name, options[p], found, flush=True)
        if not re.search(r"natural wonder plots\s+0\b", found[0]): sys.exit("failed: natural wonders on the map")
    keep, done = os.environ.get("CIV_KEEP"), 0
    while done < turns:
        now = min(25, turns - done) if keep else turns
        if civ.play(now, done + 1) != "ok": break
        done += now
        if keep: civ.save(f"{keep}_t{civ.need_turn()}"); print("kept at turn", civ.need_turn(), "congress screens hidden:", [p.ask(s, "ContextPtr:IsHidden()") for p in ALL for s in CONGRESS], flush=True)
    for p in ALL:
        if p.pid(): print(p.name, civ.marked(p.lua("InGame", CHECK, 30)), flush=True)
finally:
    signal.alarm(0)
    for p in ALL: p.stop()
    for cfg, text in old.items():
        if text is None: cfg.unlink(missing_ok=True)
        else: cfg.write_bytes(text)
    civ.restore_preference()
