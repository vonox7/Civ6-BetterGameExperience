#!/usr/bin/env python3
"""Preview a seeded multiplayer match, or play it with games a and b.

    python3 testbed/tools/variety.py 42
    python3 testbed/tools/variety.py 42 --play --before 30 --away 1 --after 10 [--restart]

Check both copies of the game before counting either part. A seed repeats the
requested settings. The actual participants, including the AIs, go to RUNS.md.
"""
import argparse
import json
import os
from pathlib import Path
import random
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import civ

# Leaders with BBG scripts, including both Chinese leaders (never paired).
LEADERS = {
    "MVEMBA": "KONGO", "QIN_ALT": "CHINA", "WU_ZETIAN": "CHINA", "GILGAMESH": "SUMERIA",
    "LUDWIG": "GERMANY", "JULIUS_CAESAR": "ROME", "HAMMURABI": "BABYLON_STK", "BASIL": "BYZANTIUM",
    "PACHACUTI": "INCA", "ALEXANDER": "MACEDON", "PETER_GREAT": "RUSSIA", "MANSA_MUSA": "MALI",
    "LAURIER": "CANADA",
}
MAPS = ("Pangaea.lua", "Continents.lua", "Fractal.lua", "Seven_Seas.lua")


def plan(seed):
    rng = random.Random(seed)
    a = rng.choice(list(LEADERS))
    b = rng.choice([leader for leader in LEADERS if LEADERS[leader] != LEADERS[a]])
    settings = {"BARBS_SETTING": rng.choice([1, 2, 3]), "BBCC_SETTING": rng.choice([-1, 0, 1])}
    if settings["BBCC_SETTING"] != -1:
        settings["BBCC_SETTING_YIELD"] = rng.randrange(3)
    return dict(seed=seed, leaders=[a, b], script=rng.choice(MAPS), settings=settings,
                game_seed=rng.randrange(1, 2**31), map_seed=rng.randrange(1, 2**31),
                bot_seed=rng.randrange(1, 2**21))


def configure(p):
    civ.host(civ.A)
    civ.need(civ.wait(lambda: civ.A.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 60), "hosting")
    options = "\n".join(f"GameConfiguration.SetValue('{k}', {v})" for k, v in p["settings"].items())
    civ.A.lua("StagingRoom", f"""
        MapConfiguration.SetScript('{p["script"]}')
        {options}
        GameConfiguration.SetValue('GAME_SYNC_RANDOM_SEED', {p["game_seed"]})
        MapConfiguration.SetValue('RANDOM_SEED', {p["map_seed"]})
        Network.BroadcastGameConfig()""")
    civ.join()
    for slot, (player, leader) in enumerate(zip(civ.ALL, p["leaders"])):
        player.lua("StagingRoom", f"""
            local slot = Network.GetLocalPlayerID()
            assert(slot == {slot}, 'unexpected local slot')
            local config = PlayerConfigurations[slot]
            config:SetLeaderName('LOC_LEADER_{leader}_NAME')
            config:SetLeaderTypeName('LEADER_{leader}')
            Network.BroadcastPlayerInfo(slot)""")
    ready = " and ".join(f"PlayerConfigurations[{i}]:GetLeaderTypeName() == 'LEADER_{name}'"
                         for i, name in enumerate(p["leaders"]))
    civ.need(civ.wait(lambda: all(x.ask("StagingRoom", ready) == "true" for x in civ.ALL), 15),
             "both leaders in both lobbies")


def observed(player):
    rows = civ.marked(player.lua("InGame", """
        local function add(k, v) print('@' .. k .. '=' .. tostring(v)) end
        add('local', Game.GetLocalPlayer())
        add('turn', Game.GetCurrentGameTurn())
        add('speed', GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType)
        add('size', GameInfo.Maps[Map.GetMapSize()].MapSizeType)
        add('script', MapConfiguration.GetScript())
        add('game_seed', GameConfiguration.GetValue('GAME_SYNC_RANDOM_SEED'))
        add('map_seed', MapConfiguration.GetValue('RANDOM_SEED'))
        for _, name in ipairs({'BARBS_SETTING', 'BBCC_SETTING', 'BBCC_SETTING_YIELD'}) do
            add(name, GameConfiguration.GetValue(name))
        end
        for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
            local c = PlayerConfigurations[id]
            add('slot' .. id, c:GetLeaderTypeName() .. '/' .. c:GetCivilizationTypeName())
        end"""))
    return dict(row.split("=", 1) for row in rows)


def verified(p, copies, turn):
    expected = {key: str(p[key]) for key in ("game_seed", "map_seed", "script")}
    expected.update(turn=str(turn), speed="GAMESPEED_ONLINE")
    expected.update({key: str(value) for key, value in p["settings"].items()})
    for i, leader in enumerate(p["leaders"]):
        expected[f"slot{i}"] = f"LEADER_{leader}/CIVILIZATION_{LEADERS[leader]}"
    a, b = copies
    if a.get("local") != "0" or b.get("local") != "1":
        raise ValueError("unexpected human slots")
    for key in sorted(a.keys() | b.keys() | expected.keys()):
        if key == "local":
            continue
        if a.get(key) != b.get(key) or key in expected and a.get(key) != expected[key]:
            raise ValueError(f"{key}: a={a.get(key)}, b={b.get(key)}, expected {expected.get(key, 'agreement')}")
    return " ".join(f"{key}={a[key]}" for key in sorted(a) if key != "local")


def match(p, before, away, after, restart):
    civ.quiet(civ.ALL)
    if any(player.pid() for player in civ.EVERY):
        raise SystemExit("Another game is running. Leave it to its owner.")
    started = time.time()
    try:
        civ.start()
        configure(p)
        civ.launch()
        first = civ.need_turn()
        note = (f"variety seed={p['seed']} bot={p['bot_seed']} before={before} away={away} "
                f"after={after} restart={restart}")
        for phase, turn, count in (("before", first, before), ("after", first + before + away, after)):
            if phase == "after":
                civ.rejoin(restart, away)
            civ.need(civ.wait(lambda: all(x.ask("InGame", "Players[Game.GetLocalPlayer()]:IsTurnActive()") == "true"
                                          for x in civ.ALL), 60), "both local turns active")
            actual = verified(p, civ.both(observed), turn)
            os.environ["CIV_NOTE"] = f"{note} phase={phase} {actual}"
            print(os.environ["CIV_NOTE"], flush=True)
            result = civ.play(count, p["bot_seed"])
            if result != "ok":
                raise SystemExit(f"{phase}: {result}")
    finally:
        civ.both(lambda x: x.stop())
        civ.restore_preference()
    time.sleep(5)
    if civ.reports_since(started):
        raise SystemExit("Crash report during match or shutdown, inspect before counting")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("seed", type=int)
    parser.add_argument("--play", action="store_true")
    parser.add_argument("--before", type=int, default=30)
    parser.add_argument("--away", type=int, default=1)
    parser.add_argument("--after", type=int, default=10)
    parser.add_argument("--restart", action="store_true", help="restart b instead of returning to the menu")
    args = parser.parse_args()
    if args.before < 1 or args.after < 1 or args.away < 0:
        parser.error("before and after must be positive, away nonnegative")
    p = plan(args.seed)
    print(json.dumps(p, sort_keys=True), flush=True)
    if args.play:
        match(p, args.before, args.away, args.after, "b" if args.restart else "none")


if __name__ == "__main__":
    main()
