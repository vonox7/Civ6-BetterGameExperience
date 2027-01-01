"""Does every player get the same map? Starts new matches with given seeds and map types and compares all tiles, start units and players at turn 1.

    CIV_SEATS=w,a python3 testbed/tools/new_maps.py [build=baseline] [maps=pangaea,lakes,...] [seeds=1,2] [cfg=<line>,<line>]
        [size=MAPSIZE_TINY] [set=<name>:<value>,...] [mapset=<name>:<value>,...]

set, mapset: values of the game's and of the map's configuration, as the lobby writes them (BARBS_SETTING:2, rainfall:3).
maps: parts of the file names of the map scripts, `all` for those of Better Balanced Map. One line per match: what differs, and how many tiles.
A map takes about 45 s. See journal/crossplay.md for what this found.
"""
import sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parents[1]))
import civ
from civ import A, ALL, BED, both, marked, wait

opt = {"build": "baseline", "maps": "pangaea", "seeds": "1,2", "cfg": "", "size": "MAPSIZE_TINY", "set": "", "mapset": "", **dict(x.split("=", 1) for x in sys.argv[1:])}
SCRIPTS = "local seen = {} for _, m in ipairs(DB.ConfigurationQuery('SELECT DISTINCT File FROM Maps') or {}) do if not seen[m.File] then seen[m.File] = 1 print('@' .. m.File) end end"
SETUP = """
MapConfiguration.SetScript([==[%s]==])
MapConfiguration.SetMapSize('""" + opt["size"] + """')
GameConfiguration.SetValue('GAME_SYNC_RANDOM_SEED', %d)
MapConfiguration.SetValue('RANDOM_SEED', %d)
GameConfiguration.SetValue('GAME_REALISM', 0)
""" + "".join(f"{where}Configuration.SetValue('{k}', {v})\n" for where, name in (("Game", "set"), ("Map", "mapset")) for k, v in (x.split(":") for x in opt[name].split(",") if x))
# Asked of the rules, not of the interface, which only knows what its player has seen.
TILES = """
local out, t = {}, {}
for i = 0, Map.GetPlotCount() - 1 do
    local p = Map.GetPlotByIndex(i)
    t[#t + 1] = table.concat({p:GetTerrainType(), p:GetFeatureType(), p:GetResourceType(), p:GetImprovementType(), p:GetContinentType(),
        p:IsWOfRiver() and 1 or 0, p:IsNWOfRiver() and 1 or 0, p:IsNEOfRiver() and 1 or 0, p:IsWOfCliff() and 1 or 0, p:IsNWOfCliff() and 1 or 0, p:IsNEOfCliff() and 1 or 0}, ' ')
    if #t == 40 then out[#out + 1] = '@' .. table.concat(t, ',') t = {} end
end
if #t > 0 then out[#out + 1] = '@' .. table.concat(t, ',') end
print(table.concat(out, '\\n'))"""
UNITS = """
local out = {}
for id = 0, 63 do local p = Players[id] if p and p:IsAlive() then
    for _, u in p:GetUnits():Members() do out[#out + 1] = '@' .. table.concat({id, PlayerConfigurations[id]:GetLeaderTypeName(), u:GetID(), u:GetType(), u:GetX(), u:GetY()}, ' ') end
end end
print(table.concat(out, '\\n'))"""
NAMES = "terrain feature resource improvement continent river-w river-nw river-ne cliff-w cliff-nw cliff-ne".split()


def one(script, seed, build):
    for p in ALL:
        if p.turn(): p.lua("InGame", "Events.ExitToMainMenu()")
    civ.start(build)
    host = A.lua
    A.lua = lambda where, code, *more, **named: host(where, code.replace("Network.HostGame", SETUP % (script, seed, seed) + "Network.HostGame", 1), *more, **named)
    try: civ.host(A)
    finally: del A.lua
    civ.join(); time.sleep(1); civ.launch(); time.sleep(2)
    civ.need(wait(lambda: all(both(lambda p: p.ask("InGame", "1"))), 30), "Lua in all games")
    # The first camps come when turn 1 begins, a few seconds apart on two computers: what differs is asked again.
    for attempt in range(4):
        tiles = [",".join(marked(x)).split(",") for x in both(lambda p: p.lua("GameCore_Tuner", TILES, 30))]
        units = both(lambda p: sorted(marked(p.lua("GameCore_Tuner", UNITS, 30))))
        differ, count = {}, len(tiles[0])
        for i, row in enumerate(zip(*tiles)):
            if len(set(row)) > 1:
                for name, values in zip(NAMES, zip(*[x.split() for x in row])):
                    if len(set(values)) > 1: differ.setdefault(name, []).append(f"{i}: " + "/".join(values))
        if not differ and len({tuple(u) for u in units}) == 1: break
        time.sleep(4)
    said = "; ".join(f"{name} on {len(x)} tiles ({', '.join(x[:4])})" for name, x in differ.items()) or "same map"
    if len({tuple(u) for u in units}) > 1: said += f"; units: {sorted(set(units[0]) ^ set(units[1]))[:6]}"
    if attempt and said == "same map": said += f" (asked {attempt + 1} times)"
    print(f"=== {script.split('/')[-1]} seed {seed}, {count} tiles: {said}", flush=True)


build = BED / "builds" / opt["build"]
old = {}
try:
    for p in ALL:
        p.setup(); f = p.bge / "rollover_proxy.cfg"; old[f] = f.read_bytes()
        f.write_text("\n".join(["maj_auto=off", "job_queue=on"] + [x for x in opt["cfg"].split(",") if x]) + "\n")
    civ.quiet(ALL); civ.start(build)
    files = sorted(marked(A.lua("MainMenu", SCRIPTS)))
    own = [f for f in files if "bbs" in f.lower()]
    wanted = own
    if opt["maps"] != "all":
        found = {m: next((f for f in own + files if m in f.lower()), None) for m in opt["maps"].split(",")}
        civ.need(None not in found.values(), f"map scripts for {[m for m, f in found.items() if not f]}, known are {[f.split('/')[-1] for f in files]}")
        wanted = list(found.values())
    print(len(files), "map scripts known, playing", *[f.split("/")[-1] for f in wanted], flush=True)
    for script in wanted:
        for seed in opt["seeds"].split(","):
            try: one(script, int(seed), build)
            except (SystemExit, OSError, civ.TunerError) as e: print(f"=== {script.split('/')[-1]} seed {seed}: no answer, {e!r}", flush=True); [p.stop() for p in ALL]
finally:
    for f, was in old.items(): f.write_bytes(was)
