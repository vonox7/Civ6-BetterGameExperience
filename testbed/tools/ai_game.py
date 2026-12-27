#!/usr/bin/env python3
"""A whole match that AIs play alone in game e, with a save of every turn, and its saves as scenarios for 1 or 2 players.

    python3 testbed/tools/ai_game.py grow <name> [until] [KEY=value ...]   goes on from the newest saves/<name>_t<turn>, or hosts a new match,
                                          until a victory, `until` or an error it cannot get past. Keys of a new match: size, script, seed, majors (10)
    python3 testbed/tools/ai_game.py boot <save|scenario> <1|2> [turns] [seat of a] [seat of b]    STARTS GAME A (AND B)
    python3 testbed/tools/ai_game.py scenarios                             the list
    python3 testbed/tools/ai_game.py show <name> [every]                   the match so far, from saves/<name>.jsonl

Online speed, no natural wonders, disasters 0, victories on. `grow` lets other runs go first after every 100 s of play, frozen meanwhile. Stop it with
kill -TERM; the same command goes on later. CIV_STAY=1 leaves the games of `boot` open for a person, who then closes them.
"""
import json, os, re, shutil, signal, sys, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import A, B, BED, marked, need, wait
from tuner import TunerError

SAVES = BED / "saves"
YIELD = 100  # seconds of play between two offers of the lock
TRIES = 3  # starts of the game without one new turn before giving up
SCENARIOS = {}

SETUP = """
    local all = {}
    for _, row in ipairs(DB.ConfigurationQuery("SELECT FeatureType FROM NaturalWonders WHERE Domain = 'Expansion2NaturalWonders'")) do all[#all + 1] = row.FeatureType end
    GameConfiguration.SetValue('EXCLUDE_NATURAL_WONDERS', all)
    GameConfiguration.SetValue('GAME_REALISM', 0)
"""
# What the match really is, asked in the running game.
FACTS = """
    local plots, minors = 0, 0
    for i = 0, Map.GetPlotCount() - 1 do if Map.GetPlotByIndex(i):IsNaturalWonder() then plots = plots + 1 end end
    for _, p in ipairs(PlayerManager.GetAliveMinors()) do if p:GetCities():GetCount() > 0 or p:GetUnits():GetCount() > 0 then minors = minors + 1 end end
    local w, h = Map.GetGridSize()
    print('@speed ' .. GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType)
    print('@map ' .. GameInfo.Maps[Map.GetMapSize()].MapSizeType .. ' ' .. w .. 'x' .. h .. ' ' .. tostring(MapConfiguration.GetScript())
          .. ' map seed ' .. tostring(MapConfiguration.GetValue('RANDOM_SEED')) .. ' game seed ' .. tostring(GameConfiguration.GetValue('GAME_SYNC_RANDOM_SEED')))
    print('@majors ' .. #PlayerManager.GetAliveMajorIDs() .. ' city states ' .. minors .. ' natural wonder plots ' .. plots
          .. ' disasters ' .. tostring(GameConfiguration.GetValue('GAME_REALISM')) .. ' last turn ' .. tostring(Game.GetGameEndTurn and Game.GetGameEndTurn()))
    for row in GameInfo.Victories() do print('@victory ' .. row.VictoryType .. ' ' .. tostring(Game.IsVictoryEnabled(row.VictoryType))) end
    for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
        local c = PlayerConfigurations[id]
        local d = GameInfo.Difficulties[c:GetHandicapTypeID()]
        print('@seat ' .. id .. ' ' .. c:GetLeaderTypeName() .. ' ' .. c:GetCivilizationTypeName() .. (c:IsHuman() and ' human seat' or ' AI') .. ' '
              .. (d and d.DifficultyType or '?'))
    end
    for _, m in ipairs(Modding.GetActiveMods()) do print('@mod ' .. m.Id .. ' ' .. tostring(Locale.Lookup(m.Name))) end"""
# One line for each major: the course of the match, from which the scenarios are chosen.
STATS = """
    local n = 0
    for _, p in ipairs(PlayerManager.GetAliveMajors()) do
        local id, tech, civic, war, tanks = p:GetID(), 0, 0, {}, 0
        for row in GameInfo.Technologies() do if p:GetTechs():HasTech(row.Index) then tech = tech + 1 end end
        for row in GameInfo.Civics() do if p:GetCulture():HasCivic(row.Index) then civic = civic + 1 end end
        for _, o in ipairs(PlayerManager.GetAliveMajorIDs()) do if o ~= id and p:GetDiplomacy():IsAtWarWith(o) then war[#war + 1] = o end end
        for _, u in p:GetUnits():Members() do local k = GameInfo.Units[u:GetType()].UnitType if k == 'UNIT_TANK' or k == 'UNIT_MODERN_ARMOR' then tanks = tanks + 1 end end
        print(string.format('@{"id":%d,"cities":%d,"units":%d,"techs":%d,"civics":%d,"score":%d,"era":%d,"tanks":%d,"war":[%s]}', id, p:GetCities():GetCount(),
            p:GetUnits():GetCount(), tech, civic, p:GetScore(), p:GetEra(), tanks, table.concat(war, ',')))
    end"""
WINNER = """
    local team, kind = Game.GetWinningTeam()
    if team and team >= 0 then
        local who = {}
        for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
            if Players[id]:GetTeam() == team then who[#who + 1] = id .. ' ' .. PlayerConfigurations[id]:GetLeaderTypeName() end
        end
        print('@' .. table.concat(who, ', ') .. ' ' .. tostring(kind and GameInfo.Victories[kind] and GameInfo.Victories[kind].VictoryType or kind))
    end"""
# The lobby fills only 8 seats, whatever the size of the map.
MORE_AIS = """
    local majors, open = 0, {}
    for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
        local c = PlayerConfigurations[i]
        local status = c:GetSlotStatus()
        if (status == SlotStatus.SS_COMPUTER or status == SlotStatus.SS_TAKEN) and c:GetCivilizationLevelTypeID() == CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV then majors = majors + 1
        elseif status == SlotStatus.SS_CLOSED or status == SlotStatus.SS_OPEN then open[#open + 1] = i end
    end
    table.sort(open)
    for _, i in ipairs(open) do
        if majors >= %d then break end
        PlayerConfigurations[i]:SetSlotStatus(SlotStatus.SS_COMPUTER)
        PlayerConfigurations[i]:SetMajorCiv()
        Network.BroadcastPlayerInfo(i)
        majors = majors + 1
    end
    print('@majors in the lobby: ' .. majors)"""
CLOSE_TALKS = """
    for _, p in ipairs(PlayerManager.GetAliveMajors()) do
        local id = p:GetID() ~= Game.GetLocalPlayer() and DiplomacyManager.FindOpenSessionID(Game.GetLocalPlayer(), p:GetID())
        if id then DiplomacyManager.CloseSession(id) end
    end"""


def say(*what): print(time.strftime("%H:%M:%S"), *what, flush=True)


def calm(p):
    """Nothing opens over the map or asks a player."""
    civ.no_screens(p)
    p.lua("DiplomacyActionView", CLOSE_TALKS)
    p.lua("NotificationPanel", civ.CLEAR_NOTIFICATIONS)
    p.lua("WorldCongressIntro", "function OnOpen() end")
    p.lua("WorldCongressPopup", "function ShowPopup() end")


def past_load_screen(p):
    try: p.lua("LoadScreen", "if not ContextPtr:IsHidden() then OnActivateButtonClicked() end")
    except TunerError: pass  # Gone already.


def newest(name):
    turns = [int(m[1]) for f in SAVES.glob(f"{name}_t*.Civ6Save") if (m := re.fullmatch(rf"{re.escape(name)}_t(\d+)", f.stem))]
    return max(turns, default=None)


# --- the match of the AIs

def host_new(p, size="MAPSIZE_LARGE", script="Pangaea.lua", seed=None):
    lua = p.lua
    more = SETUP + f"MapConfiguration.SetScript('{script}') MapConfiguration.SetMapSize(DB.MakeHash('{size}'))\n"
    if seed: more += f"MapConfiguration.SetValue('RANDOM_SEED', {int(seed)}) GameConfiguration.SetValue('GAME_SYNC_RANDOM_SEED', {int(seed) + 1})\n"
    # Between the defaults and the hosting, as in mp_options.py.
    p.lua = lambda state, code, *rest: lua(state, code.replace("Network.HostGame", more + "Network.HostGame", 1), *rest)
    try: civ.host(p)
    finally: del p.lua


def begin(p, name, settings):
    """Game e in the match, from its newest save or in a new one."""
    p.stop()
    civ.build_shim(), civ.steam(), civ.keep_preference()
    p.start(civ.BASELINE)
    civ.menu(p, civ.BASELINE)
    last = newest(name)
    majors = settings.get("majors", 10)
    if last is None: host_new(p, **{k: v for k, v in settings.items() if k != "majors"})
    else:
        civ.take_save(f"{name}_t{last}", p.saves("Multi"))
        p.lua("MainMenu", civ.LOAD_MATCH)
    need(wait(lambda: p.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 90), "e: hosting")
    time.sleep(2)
    if last is None: print(*marked(p.lua("StagingRoom", MORE_AIS % int(majors))), flush=True)
    civ.launch([p])
    past_load_screen(p)
    time.sleep(5)
    need(wait(p.turn, 60), "e: an answer")
    calm(p)
    if last is None:
        facts = marked(p.lua("InGame", FACTS, 30))
        (SAVES / f"{name}.txt").write_text("\n".join([f"Game {name}, by ai_game.py grow, {time.strftime('%F %H:%M')}, {p.dylibs()}"] + facts) + "\n")
        print("\n  ".join(facts), flush=True)
        if f"majors {majors} " not in " ".join(facts) or "GAMESPEED_ONLINE" not in facts[0] or not any("natural wonder plots 0 " in f for f in facts): sys.exit("wrong setup")


def keep(p, name, turn):
    """The save of this turn and a line about every major. A lost save is reported and does not end the match."""
    try: civ.save(f"{name}_t{turn}", p)
    except SystemExit as e: say(f"GAP: no save of turn {turn}: {e}")
    stats = [json.loads(line) for line in marked(p.lua("InGame", STATS, 30))]
    with open(SAVES / f"{name}.jsonl", "a") as f: f.write(json.dumps(dict(turn=turn, time=round(time.time()), majors=stats)) + "\n")
    return stats


def turns_of(p, turns):
    me = "local me = Game.GetLocalPlayer() if me < 0 then me = 0 end"
    p.lua("InGame", f"""{me}
        AutoplayManager.SetTurns({turns}) AutoplayManager.SetReturnAsPlayer(me)
        AutoplayManager.SetObserveAsPlayer(me) AutoplayManager.SetActive(true)""")


def grow(name, until=251, *settings):
    p, until, settings = civ.Player("e"), int(until), dict(s.split("=") for s in settings)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("terminated"))
    os.environ.setdefault("CIV_NOTE", f"ai_game.py grow {name}")
    civ.quiet([p])
    began, run, times, result, failed = time.time(), civ.new_run(f"grow-{name}"), [], None, 0
    try:
        while not result:
            first = newest(name)
            try: result = session(p, name, until, settings, times)
            except (OSError, TunerError, SystemExit) as e:
                if str(e) == "terminated": raise
                say(f"FAILED at turn {newest(name)}: {e!r}, game {'open' if p.pid() else 'GONE'}")
                evidence = run / f"failed-{time.strftime('%H%M%S')}"; evidence.mkdir()
                try:
                    if p.pid(): civ.subprocess.run(["sample", str(p.pid()), "2", "-file", str(evidence / "e.sample")], capture_output=True, timeout=60); shutil.copy(p.shot(), evidence)
                except (Exception, SystemExit) as more: say("no picture:", repr(more))
                shutil.copytree(p.logs, evidence / "Logs", dirs_exist_ok=True); shutil.copy(p.home / "stdout.log", evidence)
                failed = 0 if newest(name) != first else failed + 1
                if failed >= TRIES: result = f"GAVE UP at turn {newest(name)}: {e}"
    except SystemExit as e: result = f"stopped at turn {newest(name)}: {e}"
    finally:
        if p.pid(): os.kill(p.pid(), signal.SIGCONT)
        p.stop(); civ.restore_preference()
        (run / "turns.csv").write_text("\n".join(["turn,rollover_s"] + [f"{t},{s:.2f}" for t, s in times]) + "\n")
        (run / "result").write_text(f"{result}\n")
        civ.archive(run, [p], began, p.dylibs())
        say("result:", result)


def session(p, name, until, settings, times):
    begin(p, name, settings)
    turn = need(wait(p.turn, 60), "e: an answer")
    if newest(name) is None: keep(p, name, turn)
    say(f"in the match, turn {turn}")
    since = time.monotonic()
    while turn < until:
        t0 = time.monotonic()
        turns_of(p, 1)
        # Autoplay is over and the seat has its turn, or somebody has won.
        done = lambda: not p.pid() or p.ask("InGame", f"Game.GetCurrentGameTurn() > {turn} and not AutoplayManager.IsActive()") == "true" or marked(p.lua("InGame", WINNER))
        for _ in range(8):
            if wait(done, 30, 0.2): break
            voted = marked(p.lua("InGame", civ.VOTE)); say(f"turn {turn}: slow", *voted)
        else: raise TunerError(f"turn {turn} does not end")
        if not p.pid(): raise TunerError(f"the game was gone in turn {turn}")
        t1 = time.monotonic()
        now, won = need(wait(p.turn, 60), "e: an answer"), marked(p.lua("InGame", WINNER))
        if now > turn or won: stats = keep(p, name, now)
        t2 = time.monotonic()
        times.append((now, t1 - t0))
        say(f"turn {now}: {t1 - t0:.1f} s, save {t2 - t1:.1f} s, cities/units " + " ".join(f"{s['id']}:{s['cities']}/{s['units']}" for s in stats))
        if won: return f"WON at turn {now}: {won[0]}"
        turn = now
        if time.monotonic() - since > YIELD:  # Others first, with this game frozen: it has no other player who would notice.
            os.kill(p.pid(), signal.SIGSTOP)
            try: civ.loud(); civ.quiet([p])
            finally: os.kill(p.pid(), signal.SIGCONT)
            since = time.monotonic()
    return f"no victory up to turn {turn}"


def show(name, every=10):
    for line in (SAVES / f"{name}.jsonl").read_text().splitlines():
        row = json.loads(line)
        if row["turn"] % int(every) == 0:
            print(row["turn"], " ".join(f"{m['id']}:{m['cities']}c{m['units']}u{m['techs']}t{m['score']}s" + (f"!{m['war']}" if m["war"] else "") for m in row["majors"]))


# --- its saves as scenarios

SEATS = """
    for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
        local c = PlayerConfigurations[i]
        if c:GetSlotStatus() ~= SlotStatus.SS_CLOSED and c:GetCivilizationLevelTypeID() == CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV then
            local what = c:GetSlotStatus() == SlotStatus.SS_OPEN and 'OPEN' or c:GetSlotStatus() == SlotStatus.SS_COMPUTER and 'AI' or 'human'
            print('@' .. i .. ' ' .. tostring(c:GetLeaderTypeName()) .. ' ' .. what .. (Network.IsPlayerConnected(i) and ' connected' or ''))
        end
    end"""


def take_seat(p, seat):
    """Moves a player in the lobby to a seat, also one that an AI has, as the swap button of the lobby does."""
    here = lambda: p.ask("StagingRoom", "Network.GetLocalPlayerID()")
    was = here()
    if was != str(seat):
        p.lua("StagingRoom", f"Network.RequestPlayerIDChange({seat})")
        wait(lambda: here() == str(seat), 15)
    say(f"{p.name}: seat {was} -> {here()}, wanted {seat}")
    return here() == str(seat)


def boot(save, players=2, turns=5, *seats):
    players = int(players)
    if save in SCENARIOS: save, *default = SCENARIOS[save]; seats = seats or default
    seats = [int(s) for s in seats][:players]
    civ.ALL = [A, B][:players]
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("terminated"))
    os.environ.setdefault("CIV_NOTE", f"ai_game.py boot {save} {players} players, seats {seats}")
    civ.quiet(civ.ALL)
    stay = os.environ.get("CIV_STAY")
    try:
        civ.start()
        civ.take_save(save, A.saves("Multi"))
        A.lua("MainMenu", civ.LOAD_MATCH)
        need(wait(lambda: A.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 60), "a: hosting")
        time.sleep(2)
        print("loaded:", *marked(A.lua("StagingRoom", SEATS)), sep="\n  ", flush=True)
        ok = not seats or take_seat(A, seats[0])
        if players == 2:
            civ.join()
            time.sleep(1)
            ok = (len(seats) < 2 or take_seat(B, seats[1])) and ok
        print("seats:", *marked(A.lua("StagingRoom", SEATS)), sep="\n  ", flush=True)
        if not ok: sys.exit("failed: a seat was not given")
        civ.launch()
        time.sleep(3)
        for p in civ.ALL:
            past_load_screen(p)
            calm(p)
            print(p.name, *marked(p.lua("InGame", """
                local me, humans = Game.GetLocalPlayer(), {}
                for _, q in ipairs(PlayerManager.GetAliveMajors()) do if q:IsHuman() then humans[#humans + 1] = q:GetID() end end
                print('@plays ' .. me .. ' ' .. PlayerConfigurations[me]:GetLeaderTypeName() .. ', turn ' .. Game.GetCurrentGameTurn() .. ' active ' .. tostring(Players[me]:IsTurnActive())
                      .. ', cities ' .. Players[me]:GetCities():GetCount() .. ' units ' .. Players[me]:GetUnits():GetCount() .. ', human seats ' .. table.concat(humans, ',')
                      .. ', ' .. GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType)""")), flush=True)
        if int(turns): civ.play(turns)
        if stay: say("the games stay open"); return
    finally:
        if not stay or sys.exc_info()[0]:
            for p in civ.ALL: p.stop()
            civ.restore_preference()


def scenarios():
    for name, (save, *seats) in SCENARIOS.items(): print(f"{name:12} {save:12} seats {seats}")


if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[1] not in ("grow", "boot", "scenarios", "show"): sys.exit(__doc__)
    globals()[sys.argv[1]](*sys.argv[2:])
