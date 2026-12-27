#!/usr/bin/env python3
"""A whole match that AIs play alone in game e, with a save of every turn, and its saves as scenarios for 1 or 2 players.

    python3 testbed/tools/ai_game.py grow <name> [until] [KEY=value ...]   goes on from the newest saves/<name>_t<turn>, or hosts a new match,
                                          until a victory, `until` or an error it cannot get past. Keys of a new match: size, script, seed, majors (10)
    python3 testbed/tools/ai_game.py boot <save|scenario> <1|2> [turns] [seat of a] [seat of b]    STARTS GAME A (AND B)
    python3 testbed/tools/ai_game.py scenarios                             the list
    python3 testbed/tools/ai_game.py show <name> [every]                   the match so far, from saves/<name>.jsonl

Online speed, no natural wonders, disasters 0, victories on. `grow` lets other runs go first after every 300 s of play, frozen meanwhile. Stop it with
kill -TERM; the same command goes on later. CIV_STAY=1 leaves the games of `boot` open for a person, who then closes them.
CIV_OFFLINE=1, while Steam is not logged on: `boot` with 1 player as a single player game.
"""
import json, os, re, shutil, signal, sys, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import A, B, BED, marked, need, wait
from tuner import TunerError

SAVES = BED / "saves"
YIELD = 300  # seconds of play between two offers of the lock
TRIES = 3  # starts of the game without one new turn before giving up
# name: save, seat of a, seat of b (large empires, alive), what
SCENARIOS = {
    "early": ("ai10_t30", 9, 8, "Ancient Era, 2 cities each"),
    "mid": ("ai10_t75", 9, 5, "Middle Ages, 6 and 5 cities, many units"),
    "congress": ("ai10_t100", 2, 9, "the World Congress meets on turn 101; the two are at war"),
    "war": ("ai10_t210", 2, 4, "the two are at war, 12 and 13 cities"),
    "late": ("ai10_t217", 1, 5, "tanks, 35 and 42 units, seat 5 at war"),
    "end": ("ai10_t222", 7, 2, "seat 7 won on turn 225 (diplomatic); the two are at war"),
}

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
    # Just after a load the game drops the connection once more.
    need(wait(lambda: p.ask("NaturalDisasterPopup", "1") and p.ask("DiplomacyActionView", "1"), 60), f"{p.name}: the screens of the map")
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
    need(wait(lambda: p.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 90), "hosting")
    time.sleep(2)
    if last is None: print(*marked(p.lua("StagingRoom", MORE_AIS % int(majors))), flush=True)
    civ.launch([p])
    past_load_screen(p)
    time.sleep(5)
    need(wait(p.turn, 60), "an answer")
    calm(p)
    if last is None:
        facts = marked(p.lua("InGame", FACTS, 30))
        (SAVES / f"{name}.txt").write_text("\n".join([f"Game {name}, by ai_game.py grow, {time.strftime('%F %H:%M')}, {p.dylibs()}"] + facts) + "\n")
        print("\n  ".join(facts), flush=True)
        if f"majors {majors} " not in " ".join(facts) or "GAMESPEED_ONLINE" not in facts[0] or not any("natural wonder plots 0 " in f for f in facts): sys.exit("wrong setup")


# Saves and counts at every start of a turn, inside the game, while autoplay goes on. It used to run one turn at a time: then the AI of the seat on
# autoplay chose no civic after the first (1 on turn 49, all others 6 to 11).
EVERY_TURN = """
    TB_stats = {}
    if not TB_every then
        TB_every = function(turn)
            Network.SaveGame({Name = 'grow_t' .. turn, Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.NETWORK_MULTIPLAYER, IsAutosave = false, IsQuicksave = false})
            local lines, print = {}, function(text) TB_line(text) end
            TB_line = function(text) lines[#lines + 1] = text:sub(2) end
            local ok, e = pcall(function() %s end)
            TB_stats[#TB_stats + 1] = '@' .. turn .. ' [' .. (ok and table.concat(lines, ',') or '') .. ']'
            if not ok then TB_error = tostring(e) end
        end
        Events.TurnBegin.Add(function(turn) TB_every(turn) end)
    end""" % STATS


def collect(p, name, stats):
    """Takes over what the game wrote since the last time; the newest turn that has its save."""
    for line in marked(p.lua("InGame", "for _, line in ipairs(TB_stats) do print(line) end TB_stats = {}", 30)):
        turn, majors = line.split(" ", 1)
        stats[int(turn)] = json.loads(majors)
        with open(SAVES / f"{name}.jsonl", "a") as f: f.write(json.dumps(dict(turn=int(turn), time=round(time.time()), majors=stats[int(turn)])) + "\n")
    done = []
    for file in p.saves("Multi").glob("grow_t*.Civ6Save"):
        if file.stat().st_size and time.time() - file.stat().st_mtime > 1.5:  # Written.
            done.append(int(file.stem[6:]))
            shutil.move(file, SAVES / f"{name}_t{done[-1]}.Civ6Save")
    return sorted(done)


def turns_of(p, turns):
    """Autoplay for so many turns. 0 is not "without an end": it returned to the human after one turn."""
    p.lua("InGame", f"""local me = Game.GetLocalPlayer() if me < 0 then me = 0 end
        AutoplayManager.SetTurns({turns}) AutoplayManager.SetReturnAsPlayer(me)
        AutoplayManager.SetObserveAsPlayer(me) AutoplayManager.SetActive(true)""")


def grow(name, until=251, *settings):
    p, until, settings = civ.Player(os.environ.get("CIV_GROW", "e")), int(until), dict(s.split("=") for s in settings)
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
                    if p.pid(): civ.subprocess.run(["sample", str(p.pid()), "2", "-file", str(evidence / "game.sample")], capture_output=True, timeout=60); shutil.copy(p.shot(), evidence)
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
    for old in p.saves("Multi").glob("grow_t*.Civ6Save"): old.unlink()
    first = turn = need(wait(p.turn, 60), "an answer")
    if newest(name) is None: civ.save(f"{name}_t{turn}", p)
    say(f"in the match, turn {turn}")
    p.lua("InGame", EVERY_TURN)
    turns_of(p, max(until - turn, 1))
    since = moved = time.monotonic()
    stats, saved, ended, paces = {}, turn, 0, []
    while True:
        time.sleep(1)
        if not p.pid(): raise TunerError(f"the game was gone in turn {turn}")
        for t in collect(p, name, stats):
            if t > saved + 1: say(f"GAP: no save of turn {saved + 1}" + (f" to {t - 1}" if t > saved + 2 else ""))
            saved = max(saved, t)
        now, won = p.turn() or turn, marked(p.lua("InGame", WINNER))
        if now > turn:
            took = (time.monotonic() - moved) / (now - turn)
            times.append((now, took))
            paces = (paces + [round(took, 1)])[-5:]
            last = stats.get(now) or stats.get(now - 1) or []
            say(f"turn {now}: {took:.1f} s, saved {saved}, cities/units/civics " + " ".join(f"{m['id']}:{m['cities']}/{m['units']}/{m['civics']}" for m in last))
            turn, moved = now, time.monotonic()
        if won or turn >= until:
            time.sleep(5); collect(p, name, stats); civ.save(f"{name}_end", p)
            return f"WON at turn {now}: {won[0]}" if won else f"no victory up to turn {turn}"
        if p.ask("InGame", "AutoplayManager.IsActive()") == "false":
            ended += 1
            say(f"turn {turn}: autoplay had ended, on again")
            if ended > 5: return f"FAILED at turn {turn}: autoplay ends again and again"
            turns_of(p, max(until - turn, 1))
        # Time spent frozen is not in `took`.
        if len(paces) == 5 and min(paces) > (20 if turn < 100 else 45): return f"TOO SLOW at turn {turn}: {paces} s for the last 5 turns"
        if time.monotonic() - moved > 90: say(f"turn {turn}: slow", *marked(p.lua("InGame", civ.VOTE))); time.sleep(15)
        if time.monotonic() - moved > 300: raise TunerError(f"turn {turn} does not end")
        if time.monotonic() - since > YIELD:  # Others first, with this game frozen: it has no other player who would notice.
            os.kill(p.pid(), signal.SIGSTOP)
            frozen = time.monotonic()
            try: civ.loud(); civ.quiet([p])
            finally: os.kill(p.pid(), signal.SIGCONT)
            since = time.monotonic(); moved += since - frozen


def show(name, every=10):
    rows = {(row := json.loads(line))["turn"]: row for line in (SAVES / f"{name}.jsonl").read_text().splitlines()}  # After a crash some twice.
    for row in rows.values():
        if row["turn"] % int(every) == 0:
            print(row["turn"], " ".join(f"{m['id']}:{m['cities']}c{m['units']}u{m['techs']}t{m['civics']}k{m['score']}s" + (f"!{m['war']}" if m["war"] else "") for m in row["majors"]))


# --- its saves as scenarios

SEATS = """
    for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
        local c = PlayerConfigurations[i]
        if c:GetSlotStatus() ~= SlotStatus.SS_CLOSED and c:GetCivilizationLevelTypeID() == CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV then
            local what = c:GetSlotStatus() == SlotStatus.SS_OPEN and 'OPEN' or c:GetSlotStatus() == SlotStatus.SS_COMPUTER and 'AI' or 'human'
            print('@' .. i .. ' ' .. tostring(c:GetLeaderTypeName()) .. ' ' .. what .. (Network.IsPlayerConnected(i) and ' connected' or ''))
        end
    end"""


# b lands in some AI's seat before it moves to its own. Sometimes the host goes on taking the seat it left for a human who is not ready, and never starts.
LEFT_SEATS = """
    for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
        local c = PlayerConfigurations[i]
        local status = c:GetSlotStatus()
        if c:GetCivilizationLevelTypeID() == CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV and (status == SlotStatus.SS_TAKEN or status == SlotStatus.SS_OPEN)
                and not Network.IsPlayerConnected(i) then
            c:SetSlotStatus(SlotStatus.SS_COMPUTER)
            c:SetMajorCiv()
            Network.BroadcastPlayerInfo(i)
            print('@seat ' .. i .. ' given back to the AI')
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


def enter_match(save, players, seats):
    """Through the lobby of a LAN match, everybody to the seat wanted."""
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
    time.sleep(2)
    for line in marked(A.lua("StagingRoom", LEFT_SEATS)): print(line, flush=True)
    time.sleep(1)
    print("seats:", *marked(A.lua("StagingRoom", SEATS)), sep="\n  ", flush=True)
    if not ok: sys.exit("failed: a seat was not given")
    civ.launch()


def leave_autoplay(p, seat):
    """The saves were written during autoplay: no seat in them is a human's, and after a single player load the turns run by themselves, although
    autoplay says it is off. One turn of autoplay that returns as `seat` puts that seat into the player's hands."""
    ask = lambda: p.ask("InGame", f"(function() local q = Players[{seat}] return 'turn ' .. Game.GetCurrentGameTurn() .. ' autoplay ' .. tostring(AutoplayManager.IsActive()) .. ' local ' "
                        f".. Game.GetLocalPlayer() .. ' human ' .. tostring(q:IsHuman()) .. ' active ' .. tostring(q:IsTurnActive()) end)()") or ""
    say("after the load:", ask())
    p.lua("InGame", f"AutoplayManager.SetTurns(1) AutoplayManager.SetReturnAsPlayer({seat}) AutoplayManager.SetObserveAsPlayer({seat}) AutoplayManager.SetActive(true)")
    ready = wait(lambda: ask().endswith(f"autoplay false local {seat} human true active true"), 40)
    say("then:", ask())
    need(ready, f"{p.name}: seat {seat} in the hands of the player")


def boot(save, players=2, turns=5, *seats):
    players = int(players)
    if civ.OFFLINE and players != 1: sys.exit("failed: two players need Steam's login")
    if save in SCENARIOS: save, *default, _ = SCENARIOS[save]; seats = seats or default
    seats = [int(s) for s in seats][:players]
    civ.ALL = [A, B][:players]
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("terminated"))
    os.environ.setdefault("CIV_NOTE", f"ai_game.py boot {save} {players} players, seats {seats}{', single player' if civ.OFFLINE else ''}")
    civ.quiet(civ.ALL)
    stay = os.environ.get("CIV_STAY")
    if stay: civ.IDLE_QUIT = 6 * 3600  # A person plays: no script asks the games anything.
    try:
        civ.start()
        if civ.OFFLINE: civ.load(save, "a")
        else: enter_match(save, players, seats)
        time.sleep(3)
        for p in civ.ALL:
            past_load_screen(p)
            calm(p)
            if civ.OFFLINE: leave_autoplay(p, seats[0] if seats else 0)
            print(p.name, *marked(p.lua("InGame", """
                local me, humans = Game.GetLocalPlayer(), {}
                for _, q in ipairs(PlayerManager.GetAliveMajors()) do if q:IsHuman() then humans[#humans + 1] = q:GetID() end end
                print('@plays ' .. me .. ' ' .. PlayerConfigurations[me]:GetLeaderTypeName() .. ', turn ' .. Game.GetCurrentGameTurn() .. ' active ' .. tostring(Players[me]:IsTurnActive())
                      .. ', cities ' .. Players[me]:GetCities():GetCount() .. ' units ' .. Players[me]:GetUnits():GetCount() .. ', human seats ' .. table.concat(humans, ',')
                      .. ', ' .. GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType)""")), flush=True)
        result = civ.play(turns) if int(turns) else "ok"
        for p in civ.ALL:
            won = marked(p.lua("InGame", WINNER)) if p.pid() else []
            print(p.name, "turn", p.turn(), "won by:", *(won or ["nobody"]), flush=True)
            if won and result.startswith("STUCK"): print("the match is over, so the turn does not end"); result = "ok"
        if stay: say("the games stay open"); return
    finally:
        if not stay or sys.exc_info()[0]:
            for p in civ.ALL: p.stop()
            civ.restore_preference()
    if result != "ok": sys.exit(f"failed: {result}")


def scenarios():
    for name, (save, *seats, what) in SCENARIOS.items(): print(f"{name:10} {save:10} seats {seats}  {what}")


if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[1] not in ("grow", "boot", "scenarios", "show"): sys.exit(__doc__)
    globals()[sys.argv[1]](*sys.argv[2:])
