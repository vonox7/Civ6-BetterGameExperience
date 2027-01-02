"""A LAN match of 2 or 3 bots and AIs that compares the World Congress between all games: before, during and after the votes. Online speed.

    python3 testbed/tools/congress.py <until turn> [option=value ...]      STARTS GAMES A, B (AND D)

    save=<name>       goes on with that match, else a new one: map=MAPSIZE_TINY (4 majors) or MAPSIZE_SMALL (6)
    seats=2|3         humans; the third is game d
    build=baseline    a folder of builds/. cfg=<lines,...> goes into the settings of BGE in all games, cfg_b instead of it into b, cfg_later into b when restart restarts it
    keep=<name>       keeps saves/<name>_t<turn> before each congress and every 25 turns
    seed=1            of the bots and their votes, not of the map: mapseed=<n>, else a random map
    set=<name>:<value>,... mapset=...   settings of a new match as the lobby writes them, script=<part of the name of a map script>
    team=1            a new match in which a and b are one team; delegate@N: a sends b a delegation
    noai=1            a new match of the people alone: no AI, the city-states and barbarians stay
    poor=1            the bots only have the favor they earn, else each gets 150 before a congress, by the same cheat in every game
    blind=1           asks for the results only: to ask runs the scripts that make the lists of targets, for every player
    screens=1         leaves the screens of the congress to the game; a picture of each game after `before` and `results`
    modifiers=1       compares every turn and after `during` whom each effect applies to, resolutions included
    go=1              goes on after a difference
    until=random      with go=1: stops at the first turn whose random numbers differ, the cause of different congresses, turns before one
    seconds=1500      everything is stopped after that
    do=<what>@<turn>+...   what a plain run does not do, at the congress at the end of <turn> (or `all`):
        late      b votes 15 s after the others        empty   b ends its turn without a vote
        edge      b asks to end its turn at every change of segment and turn, as somebody who hits the space bar all the time
        early     the seats end their turns 4 s apart  leave   b leaves before the congress and is back after it
        rejoin    b leaves and is back in the same turn, before the congress
        reboot    as rejoin, with b's game restarted (then=<build>: with another build from then on)
        camps     all barbarian camps are cleared, by the same cheat in every game: BBG adds one at the start of the next turn (3 of 4 times)
        during    b leaves while the vote is open and joins again; a votes when b is back
        restart   as during, with b's game restarted
        slow_a    a hangs (SIGSTOP) from 1 s after the end of the turn for 8 s: b is in the congress and votes before a gets there. slow_b: b hangs
        back      b votes, ends, takes its turn back ("Back to the vote" of BGE) and votes differently. back_a: a does
        race_a    b takes its turn back just when a, the last one, ends its own: a hangs meanwhile and gets both at once. race_b: b hangs
        kill_a    a loses all units and cities at the start of that turn, by the same cheat in every game. kill_b: b
        conquer   the first AI takes the city of a city-state, by the same cheat in every game: something to call a special session about
        raze      a takes a city of an AI it has met (not the capital), by the same cheat in every game, and razes it by the game's own command
        rng       b alone draws one random number of the game too many: what a desync of another cause does to the congress (use go=1)
        ban       the congress' ban on clearing a feature applies to all players, by the same cheat in every game
        found     all games: a new city of b where no AI has looked (an AI rates a city it does not know by learning it first)
        trade     b offers every AI it knows its cities, one after the other, in a session as the trade screen does, and drops it: only b's game rates it.
                  The log holds all the screen gets: answers, counter-offers, the keys of the texts
        trade_cut as trade with fewer questions, so that the last one ("what would make this work?") ends the session with an AI that wants no deal
        trade_one as trade_cut, but one AI after the other, as a player does: the game's screen holds one talk at a time
        ask       b asks for the cities it could trade with every AI it knows, in a trade session on every frame of the turn change after that turn, while the AIs take theirs
        hurt      b alone believes that the first unit of the first AI has 15 more damage: a changed object, to see what the check reports and repairs
        extra_a   only game a (the host) gets one more scout of the first AI: an object the client lacks. extra_b: only b has it
        city_a    only game a founds the city of `found`. city_b: only b does
        meet      the people meet, by the same cheat in every game: needed for deals and wars between them
        away      b is away for 4 turns (away=<n>), an AI plays in its place, and comes back
        resume    after that turn all games are closed, started again and load the match a has saved
        war       bot=next: the first person declares war on the others, the armies walk to their cities. peace: offers them peace, they accept
        bot=next (an option of its own): players who do nearly everything a person does, tools/bot_next.lua, and show what came of it
        twice=1 (an option of its own): a sync check at the start of each turn too, so a difference belongs to the AI phase or to the people's phase
        ask=<Lua expression> (an option of its own, not in do=): its value in every game on every turn
        lists     two listeners of one LuaEvent in two contexts, after the list of a third context is gone, collected in b only: prints in which order each game calls them
        draws     from then on a gameplay listener in every game draws a random number at each change of production, new improvement and end of a player's turn
        terrain   b alone draws one of TerrainBuilder, as after a missed camp shuffle      favor     b alone believes that a has 50 favor more
        plots     writes every tile as the interface and as the rules of each game know it
        weak_a    a loses all its units (weak_a@all: every turn), for its neighbours to take its cities. weak_b: b

Logs one folder in runs/: congress.log has every vote, <turn>-<when>.<game> what each game answered (tools `congress.lua`)."""
import os, re, shutil, signal, sys, threading, time
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import civ
from civ import A, B, BED, both, marked, wait
def out(*_): sys.exit("stopped: time is up or terminated")
signal.signal(signal.SIGTERM, out); signal.signal(signal.SIGALRM, out)
opt = dict(a.split("=", 1) for a in sys.argv[2:])
until, build = int(sys.argv[1]), BED / "builds" / opt.get("build", "baseline")
if opt.get("seats") == "3" and len(civ.ALL) == 2: civ.ALL.append(civ.Player("d"))
ALL = civ.ALL
tricks = [t.split("@") for t in opt.get("do", "").split("+") if t]
def trick(name, turn): return any(n == name and at in ("all", str(turn)) for n, at in tricks)

SETUP = """
    MapConfiguration.SetMapSize('%s')
""" % opt.get("map", "MAPSIZE_SMALL") + "".join(f"{where}Configuration.SetValue('{k}', {v})\n" for where, name in (("Game", "set"), ("Map", "mapset")) for k, v in (x.split(":") for x in opt.get(name, "").split(",") if x))
if "mapseed" in opt: SETUP += f"\nGameConfiguration.SetValue('GAME_SYNC_RANDOM_SEED', {opt['mapseed']}) MapConfiguration.SetValue('RANDOM_SEED', {opt['mapseed']})\n"
if "script" in opt: SETUP += f"""
    for _, m in ipairs(DB.ConfigurationQuery('SELECT DISTINCT File FROM Maps') or {{}}) do if m.File:lower():find('{opt['script'].lower()}', 1, true) then MapConfiguration.SetScript(m.File) break end end
"""
NO_AI = """
    for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
        local c = PlayerConfigurations[i]
        local status = c:GetSlotStatus()
        if c:GetCivilizationLevelTypeID() == CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV and not Network.IsPlayerConnected(i) and status ~= SlotStatus.SS_CLOSED then
            c:SetSlotStatus(SlotStatus.SS_CLOSED)
            Network.BroadcastPlayerInfo(i)
            print('@' .. i)
        end
    end"""
EASY = """
    local id = Network.GetLocalPlayerID()
    PlayerConfigurations[id]:SetHandicapTypeID(DB.MakeHash('DIFFICULTY_SETTLER'))
    Network.BroadcastPlayerInfo(id)
"""
CHECK = """
    local seats = {}
    for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
        local c = PlayerConfigurations[id]
        local d = GameInfo.Difficulties and GameInfo.Difficulties[c:GetHandicapTypeID()]
        seats[#seats + 1] = id .. (c:IsHuman() and ' human ' or ' AI ') .. c:GetLeaderTypeName() .. ' ' .. (d and d.DifficultyType or tostring(c:GetHandicapTypeID()))
    end
    print('@turn ' .. Game.GetCurrentGameTurn() .. ', ' .. GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType .. ', ' .. Map.GetPlotCount() .. ' plots, I am ' .. Game.GetLocalPlayer() .. ': ' .. table.concat(seats, '; '))
"""
SEGMENT = """(function() local s = Game.GetCurrentTurnSegment()
    return Game.GetCurrentGameTurn() .. ' ' .. (s == DB.MakeHash('TURNSEG_WORLDCONGRESS_1') and 1 or s == DB.MakeHash('TURNSEG_WORLDCONGRESS_2') and 2 or 0) .. ' ' .. tostring(Players[Game.GetLocalPlayer()] ~= nil and Players[Game.GetLocalPlayer()]:IsTurnActive()) end)()"""
SUBMIT = "UI.RequestPlayerOperation(Game.GetLocalPlayer(), PlayerOperations.WORLD_CONGRESS_SUBMIT_TURN, {})\n"
END = "UI.RequestAction(ActionTypes.ACTION_ENDTURN)"
EDGE = """
    if not TB_edge then
        TB_edge, TB_hits = true, 0
        local function hit() if TB_on then TB_hits = TB_hits + 1 UI.RequestAction(ActionTypes.ACTION_ENDTURN) end end
        for _, e in ipairs({'TurnEnd', 'TurnBegin', 'PhaseEnd', 'PhaseBegin', 'LocalPlayerTurnBegin', 'LocalPlayerTurnEnd', 'WorldCongressStage1', 'WorldCongressStage2', 'PlayerTurnActivated'}) do
            if Events[e] then Events[e].Add(hit) end
        end
    end
    TB_on = %s
    print('@edge hits so far ' .. TB_hits)
"""
bot, state, congress, vote = ((HERE.parent / f).read_text() for f in ("bot.lua", "state.lua", "congress.lua", "vote.lua"))
if opt.get("bot") == "next": bot, reply = ((HERE / f).read_text() for f in ("bot_next.lua", "bot_reply.lua"))
seed = int(opt.get("seed", 1))

def say(*what):
    line = " ".join(map(str, what)); print(line, flush=True)
    with open(run / "congress.log", "a") as f: f.write(line + "\n")

def prepare(players):
    """Again after every load: the bots vote without the screens, which would stay open."""
    for p in players:
        p.lua("InGame", f"TB_seed = {seed} TB_vote = {seed}")
        if "screens" in opt: continue
        for screen, name in (("WorldCongressIntro", "OnOpen"), ("WorldCongressPopup", "ShowPopup")): p.lua(screen, f"function {name}() end")

kept_logs = []
def keep_logs(players):
    """A game that starts again empties its logs: kept, and its repairs count."""
    for p in players:
        old = BED / "before_restart" / time.strftime("%m%d-%H%M%S-") / p.name
        shutil.copytree(p.logs, old / "Logs"); shutil.copy(p.bge / "RolloverProxy.log", old); say("   logs before the restart:", old)
        kept_logs.append((p.name, old / "Logs" / "net_message_debug.log"))
def repairs(p):
    """Checks that found a difference, as the host's answer stands in the log of the game."""
    found = []
    for log in [f for name, f in kept_logs if name == p.name] + [p.logs / "net_message_debug.log"]:
        for line in log.read_text(errors="replace").splitlines() if log.exists() else []:
            if "NetSyncSnapshot : numDelta" in line and "testSync=0" in line and "numDeltaArchives=0" not in line: found.append(line[12:20])
    return found

worst = "ok"
def congresses(turn, when):
    """Asks all games for the congress; the lines that differ. Kept when they do, and always around a vote."""
    global worst
    if "blind" in opt and when != "results": return []
    ask = lambda: both(lambda p: marked(p.lua("InGame", congress, 30)))
    core = lambda lines: [l for l in lines if l.startswith("core ")]
    answers = ask()
    for _ in range(4):
        if all(core(x) == core(answers[0]) for x in answers): break
        time.sleep(2); answers = ask()
    different = sorted({l for x in answers for l in set(core(x)) ^ set(core(answers[0]))})
    if different or when != "turn":
        for p, x in zip(ALL, answers): (run / f"{turn}-{when}.{p.name}").write_text("\n".join(x))
    if different:
        worst = f"CONGRESS DIFFERS at turn {turn} ({when}), {len(different)} lines"
        say(worst); [say("   ", l) for l in different[:12]]
    if "screens" in opt and ("before" in when or when == "results"):
        for p in ALL: p.shot().rename(run / f"{turn}-{when}.{p.name}.png")
    if when != "turn":
        for p, x in zip(ALL, answers): say("  ", p.name, "sees:", "; ".join(l[7:] for l in x if l.startswith("screen ")))
    return different

UNITS = """for _, pl in ipairs(PlayerManager.GetAlive()) do for _, u in pl:GetUnits():Members() do
  local d = UnitManager.GetQueuedDestination and UnitManager.GetQueuedDestination(u)
  print("@" .. table.concat({pl:GetID(), u:GetID(), tostring((GameInfo.Units[u:GetType()] or {}).UnitType), u:GetX(), u:GetY(), "moves", u:GetMovesRemaining(), "to", tostring(d), "does", tostring(UnitManager.GetActivityType(u)), "damage", u:GetDamage()}, " ")) end end"""

def units(turn, when):
    """Every unit in every game: place, moves left, order. Says what differs from the host's."""
    answers = both(lambda p: marked(p.lua("InGame", UNITS, 30)))
    first = set(answers[0])
    for p, x in zip(ALL[1:], answers[1:]):
        only = sorted([f"{ALL[0].name}: {l}" for l in first - set(x)] + [f"{p.name}: {l}" for l in set(x) - first], key=lambda l: l.split(": ", 1)[1])
        say(f"turn {turn} ({when}): {len(x)} units, {len(only)} lines differ between {ALL[0].name} and {p.name}", *only[:10])

def modifiers(turn, when):
    """With modifiers=<first turn>: whom each effect applies to, in every game."""
    if "modifiers" not in opt or turn < int(opt["modifiers"]): return
    code = (HERE.parent / "modifiers.lua").read_text()
    answers = both(lambda p: marked(p.lua("InGame", code, 60)))
    for p, x in zip(ALL, answers): (run / f"{turn}-{when}-modifiers.{p.name}").write_text("\n".join(x))
    for p, x in zip(ALL[1:], answers[1:]):
        # A tile is no object of its own: what the script finds under its number is another object, or "- - -".
        tiles = {l.split(" active ")[0] for m in (answers[0], x) for l in m if "- - -" in l}
        plain = [[re.sub(r"( for \d+:).*", r"\1", l) if l.split(" active ")[0] in tiles else l for l in m] for m in (answers[0], x)]
        only = [f"{q.name}: {l[:220]}" for q, m, o in ((A, plain[0], set(plain[1])), (p, plain[1], set(plain[0]))) for l in m if l not in o]
        say(f"turn {turn} ({when}): {len(answers[0])} modifiers of a, {len(x)} of {p.name}, {len(only)} lines differ"); [say("   ", l) for l in only[:12]]

def seg(p):
    answer = (p.ask("InGame", SEGMENT) or "").split()
    return (int(answer[0]), int(answer[1]), answer[2] == "true") if len(answer) == 3 and answer[0].isdigit() else None

def votes(turn, players, empty=()):
    for p in players:
        if str(p.ask("InGame", "tostring(TB_vote)")) == "nil": say(f"   {p.name} was loaded again by itself, prepared again"); prepare([p])  # BGE reloads everyone after a desync.
        for line in marked(p.lua("InGame", (f"TB_empty = {'true' if p in empty else 'nil'}\n") + vote, 30)): say("  ", p.name, line)

KILL = """
    local p = Players[%d]
    local units, cities = {}, {}
    for _, u in p:GetUnits():Members() do units[#units + 1] = u end
    if %s then for _, c in p:GetCities():Members() do cities[#cities + 1] = c end end
    for _, u in ipairs(units) do UnitManager.Kill(u, false) end
    for _, c in ipairs(cities) do CityManager.DestroyCity(c) end
    print('@killed ' .. #units .. ' units and ' .. #cities .. ' cities')
"""
CAMPS = """
    local n, camp = 0, GameInfo.Improvements['IMPROVEMENT_BARBARIAN_CAMP'].Index
    for i = 0, Map.GetPlotCount() - 1 do
        local p = Map.GetPlotByIndex(i)
        if p:GetImprovementType() == camp then ImprovementBuilder.SetImprovementType(p, -1) n = n + 1 end
    end
    print('@' .. n)
"""
CONQUER = """
    local who
    for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do if not who and not Players[id]:IsHuman() then who = id end end
    for i = 0, 5 do local p = Players[i] if p and p:IsMajor() and p:IsAlive() then p:GetDiplomacy():ChangeFavor(100) end end
    for _, p in ipairs(PlayerManager.GetAliveMinors()) do
        for _, c in p:GetCities():Members() do
            local owner = p:GetID()
            Players[who]:GetDiplomacy():DeclareWarOn(owner, WarTypes.SURPRISE_WAR, true)
            local ok, e = pcall(CityManager.TransferCity, c, who, CityTransferTypes.BY_COMBAT)
            print('@conquer ' .. who .. ' takes the city of ' .. owner .. ' ' .. tostring(ok) .. ' ' .. tostring(e))
            return
        end
    end
"""
MEET = """
    local all = {}
    for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do if Players[id]:IsHuman() then all[#all + 1] = id end end
    for _, x in ipairs(all) do for _, y in ipairs(all) do if x ~= y then Players[x]:GetDiplomacy():SetHasMet(y) end end end
"""
RAZE = """
    local city, best = nil, 0
    for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
        local others = {}
        for _, c in Players[id]:GetCities():Members() do if c ~= Players[id]:GetCities():GetCapitalCity() and c:GetID() ~= Players[id]:GetCities():GetCapitalCity():GetID() then others[#others + 1] = c end end
        local value = #others + (#others > 0 and Players[0]:GetDiplomacy():IsAtWarWith(id) and 100 or 0)  -- the second time the same AI again
        if not Players[id]:IsHuman() and Players[0]:GetDiplomacy():HasMet(id) and value > best then city, best = others[1], value end
    end
    if not city then print('@raze: no city') return end
    local owner, name = city:GetOwner(), city:GetName()
    Players[0]:GetDiplomacy():DeclareWarOn(owner, WarTypes.SURPRISE_WAR, true)
    local ok, e = pcall(CityManager.TransferCity, city, 0, CityTransferTypes.BY_COMBAT)
    print('@0 takes ' .. name .. ' of ' .. owner .. ', one of ' .. best .. ' ' .. tostring(ok) .. ' ' .. tostring(e))
"""
RAZE_IT = """
    local how = {[UnitOperationTypes.PARAM_FLAGS] = CityDestroyDirectives.RAZE}
    for _, c in Players[Game.GetLocalPlayer()]:GetCities():Members() do
        if c:GetOriginalOwner() ~= Game.GetLocalPlayer() and CityManager.CanStartCommand(c, CityCommandTypes.DESTROY, how) then
            print('@razes ' .. c:GetName())
            CityManager.RequestCommand(c, CityCommandTypes.DESTROY, how)
            return
        end
    end
    print('@nothing to raze')
"""
HURT = """for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
        if not Players[id]:IsHuman() then for _, u in Players[id]:GetUnits():Members() do u:ChangeDamage(15) print('@hurt unit ' .. u:GetID() .. ' of ' .. id) return end end
    end"""
EXTRA = """for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
        if not Players[id]:IsHuman() then for _, c in Players[id]:GetCities():Members() do
            local before = {}
            for _, u in Players[id]:GetUnits():Members() do before[u:GetID()] = true end
            UnitManager.InitUnitValidAdjacentHex(id, 'UNIT_SCOUT', c:GetX(), c:GetY(), 1)
            for _, u in Players[id]:GetUnits():Members() do if not before[u:GetID()] then print('@extra unit ' .. u:GetID() .. ' of ' .. id) end end
            return
        end end
    end"""
# Listeners that act on the game when their event is delivered, as gameplay scripts of mods do. Not twice in one game.
DRAWS = """if not TB_draws then
        TB_draws = 0
        for _, e in ipairs({'CityProductionChanged', 'ImprovementAddedToMap', 'PlayerTurnDeactivated'}) do
            if Events[e] then Events[e].Add(function() TB_draws = TB_draws + 1 Game.GetRandNum(100, 'testbed ' .. e) end) end
        end
    end
    print('@draws so far ' .. TB_draws)"""
def start_check(turn):
    """twice=1: the game's own sync check at the start of the turn too, by the developers' command, asked by
    every client (the one who asks is compared with the host; nothing is repaired). The AIs have played, the
    people have not: what differs here came from the AI phase, what differs at the end of the turn from the people's."""
    TEST = re.compile(r"Net RECV \(\d+\) :NetSyncSnapshot : (numDelta.*?) numPriorities.*testSync=1")
    answers = lambda p: TEST.findall((p.logs / "net_message_debug.log").read_text(errors="replace"))
    clients, bad = [p for p in ALL if p is not A], []
    # The number of the turn goes up before the AIs have moved: a game that is a second behind would differ in all they did since.
    IDLE = "(function() for _, p in ipairs(PlayerManager.GetAlive()) do if not p:IsHuman() and p:IsTurnActive() then return 'no' end end return tostring(Players[Game.GetLocalPlayer()]:IsTurnActive()) end)()"
    if not wait(lambda: all(a == "true" for a in both(lambda p: p.ask("InGame", IDLE))), 30): bad.append("the AIs were still moving")
    for p in clients:
        for attempt in range(3):  # A real difference stays: the test repairs nothing.
            if attempt: time.sleep(3)
            before = len(answers(p))
            p.lua("InGame", "Network.TriggerTestSync()")
            said = answers(p)[-1] if wait(lambda: len(answers(p)) > before, 10) else "no answer"
            if said != "no answer" and not re.search(r"=[1-9]", said): break
        else: bad.append(f"{p.name}: {said}")
    with open(run / "start_checks.csv", "a") as f: f.write(f"{turn},{time.time():.0f},{'; '.join(bad)}\n")
    if bad: say(f"turn {turn}: DIFFERENT AFTER THE AI PHASE:", *bad)


TOLD = set()
def refused(turn):
    """A fix that did not start in one game is a difference waiting to happen: its host still counts on it."""
    for p in ALL:
        for line in (p.bge / "RolloverProxy.log").read_text(errors="replace").splitlines():
            if re.search(r"not installed|refusé|no hooks?\b|POL bits? .*lowered (to|for)|hooks removed", line) and not re.search(r"\(actif=off\)|=off\)", line):
                line = line.split("] ", 1)[-1][:170]
                if (p.name, line) not in TOLD: TOLD.add((p.name, line)); say(f"turn {turn}: FIX MISSING in {p.name}: {line}")


def lists(turn):
    """The shared table of a LuaEvent holds one list per context, weakly. InGame's list goes, and only b collects the garbage before a third context adds its own."""
    name = f"TB_lists{turn}"
    add = lambda who: f"LuaEvents.{name}.Add(function() LuaEvents.TB_called('{who}') end)"
    def one(p):
        p.lua("InGame", f"TB_order = '' if not TB_heard then TB_heard = true LuaEvents.TB_called.Add(function(who) TB_order = TB_order .. who .. ' ' end) end LuaEvents.{name}.Add(function() end)")
        p.lua("WorldCongressIntro", add("first"))
        p.lua("InGame", f"rawset(LuaEvents, '{name}', nil)" + (" collectgarbage() collectgarbage()" if p is B else ""))
        p.lua("WorldCongressPopup", add("second"))
        p.lua("WorldCongressIntro", f"LuaEvents.{name}()")
        return p.ask("InGame", "TB_order")
    say(f"turn {turn}: listeners called:", *[f"{p.name}: {o}" for p, o in zip(ALL, both(one))])

# b's trade window without the screen: open a session with every AI, rate offers, read what the window gets, close.
TRADE_AIS = """
    local me, ais = Game.GetLocalPlayer(), {}
    for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
        if not Players[id]:IsHuman() and Players[me]:GetDiplomacy():HasMet(id) and not Players[me]:GetDiplomacy():IsAtWarWith(id) then ais[#ais + 1] = id end
    end
"""
# In every game: a city for player 1 where no AI has ever looked, so that an AI does not know it when it is offered.
FOUND = """
    local best, far = nil, 0
    for i = 0, Map.GetPlotCount() - 1 do
        local p = Map.GetPlotByIndex(i)
        if not p:IsWater() and not p:IsImpassable() and p:GetOwner() == -1 and p:GetUnitCount() == 0 and p:GetDistrictType() == -1 then
            local near, seen = 99, false
            for _, q in ipairs(PlayerManager.GetAlive()) do
                for _, c in q:GetCities():Members() do near = math.min(near, Map.GetPlotDistance(p:GetX(), p:GetY(), c:GetX(), c:GetY())) end
                if q:IsMajor() and not q:IsHuman() and PlayersVisibility[q:GetID()]:IsRevealed(p:GetX(), p:GetY()) then seen = true end
            end
            if near >= 4 and near > (seen and 0 or -100) and (seen and near or near + 100) > far then best, far = p, seen and near or near + 100 end
        end
    end
    if not best then print('@no place') return end
    local c = Players[1]:GetCities():Create(best:GetX(), best:GetY())
    print('@founded at ' .. best:GetX() .. ',' .. best:GetY() .. ' seen by an AI: ' .. tostring(far < 100) .. ', cities of 1: ' .. Players[1]:GetCities():GetCount())
"""
ASK = TRADE_AIS + """
    if TB_asked then print('@asked ' .. TB_asked .. ' times on ' .. TB_frames .. ' frames, ' .. TB_got .. ' cities listed') end
    TB_asked = nil
    ContextPtr:ClearUpdate()
    if %s then
        TB_asked, TB_frames, TB_got = 0, 0, 0
        for _, id in ipairs(ais) do DiplomacyManager.RequestSession(me, id, 'MAKE_DEAL') end  -- Without one nothing is rated.
        ContextPtr:SetUpdate(function()
            TB_frames = TB_frames + 1
            for _, id in ipairs(ais) do for _, way in ipairs({{me, id}, {id, me}}) do
                local ok, items = pcall(DealManager.GetPossibleDealItems, way[1], way[2], DealItemTypes.CITIES)
                TB_asked = TB_asked + 1 if ok and items then TB_got = TB_got + #items end
            end end
        end)
        print('@asking about ' .. #ais .. ' AIs')
    else
        for _, id in ipairs(ais) do local s = DiplomacyManager.FindOpenSessionID(me, id) if s then DiplomacyManager.CloseSession(s) end end
    end
"""
TRADE_OPEN = TRADE_AIS + """
    for _, id in ipairs(ais) do DiplomacyManager.RequestSession(me, id, 'MAKE_DEAL') end
    print('@sessions asked with ' .. table.concat(ais, ','))
"""
TRADE = TRADE_AIS + """
    local names, out = {}, {}
    for k, v in pairs(DealProposalAction) do names[v] = k end
    local function deal(way, id)
        local d, t = DealManager.GetWorkingDeal(way, me, id), {}
        if d then for i in d:Items() do t[#t + 1] = i:GetFromPlayerID() .. (i:GetType() == DealItemTypes.CITIES and ' city ' .. i:GetValueType() or i:GetType() == DealItemTypes.GOLD and ' gold ' .. i:GetAmount() .. '/' .. i:GetDuration() or ' type ' .. i:GetType() .. '/' .. i:GetValueType() .. ' x' .. i:GetAmount()) end end
        return '[' .. table.concat(t, ', ') .. ']'
    end
    -- What the trade window gets: the answer and the offer of the AI.
    BGE_TRADES = {}
    if BGE_TRADE_HEARD then Events.DiplomacyIncomingDeal.Remove(BGE_TRADE_HEARD) end
    BGE_TRADE_HEARD = function(from, to, action) BGE_TRADES[#BGE_TRADES + 1] = '@from ' .. from .. ': ' .. tostring(names[action] or action) .. ' ' .. deal(DealDirection.INCOMING, from) end
    Events.DiplomacyIncomingDeal.Add(BGE_TRADE_HEARD)
    -- The screen picks its text from these.
    if BGE_TRADE_SAID then Events.DiplomacyStatement.Remove(BGE_TRADE_SAID) end
    BGE_TRADE_SAID = function(from, to, all)
        local t = {}
        for k, v in pairs(all) do if type(v) ~= 'table' then
            t[#t + 1] = k .. '=' .. tostring((k == 'DealAction' or k == 'RespondingToDealAction') and names[v] or (k == 'StatementType' or k == 'StatementSubType') and DiplomacyManager.GetKeyName(v) or v)
        end end
        table.sort(t) BGE_TRADES[#BGE_TRADES + 1] = '@' .. from .. ' says to ' .. to .. ': ' .. table.concat(t, ' ') .. ' ' .. deal(DealDirection.INCOMING, from == me and to or from)
    end
    Events.DiplomacyStatement.Add(BGE_TRADE_SAID)
    local function city(d, owner, which)
        local i = d:AddItemOfType(DealItemTypes.CITIES, owner)
        if i then i:SetValueType(which) if not i:IsValid(d) then d:RemoveItemByID(i:GetID()) end end
    end
    local function cities(owner)
        local t = {}
        for _, c in Players[owner]:GetCities():Members() do if not c:IsCapital() then t[#t + 1] = c:GetID() end end
        table.sort(t) return t
    end
    -- What the screen lists as cities to trade, with all it gets about each.
    local function possible(from, to)
        local ok, items = pcall(DealManager.GetPossibleDealItems, from, to, DealItemTypes.CITIES)
        if not ok or not items then print('@possible ' .. from .. ' to ' .. to .. ' ' .. tostring(items)) return end
        for _, item in ipairs(items) do
            local t = {}
            for k, v in pairs(item) do t[#t + 1] = tostring(k) .. '=' .. (type(v) == 'table' and 'table' or tostring(v)) end
            table.sort(t) print('@possible ' .. from .. ' to ' .. to .. ': ' .. table.concat(t, ' '))
        end
    end
    for _, id in ipairs(ais) do
        possible(me, id) possible(id, me)
        local offers = {{gold = 1}, {take = cities(id)[1], gold = 100}}
        for _, c in ipairs(cities(me)) do offers[#offers + 1] = {give = c, gold = 0} end
        for _, offer in ipairs(offers) do
            local ok, why = pcall(function()
                DealManager.ClearWorkingDeal(DealDirection.OUTGOING, me, id)
                local d = DealManager.GetWorkingDeal(DealDirection.OUTGOING, me, id)
                if offer.give then city(d, me, offer.give) end
                if offer.take then city(d, id, offer.take) end
                if offer.gold > 0 then local g = d:AddItemOfType(DealItemTypes.GOLD, me) if g then g:SetDuration(0) g:SetAmount(offer.gold) end end
                for _, a in ipairs({'INSPECT', 'EQUALIZE', 'INSPECT', 'EQUALIZE'}) do
                    local before = deal(DealDirection.OUTGOING, id)
                    local result = DealManager.SendWorkingDeal(DealProposalAction[a], me, id)
                    print('@session ' .. tostring((DiplomacyManager.FindOpenSessionID(me, id))) .. ' valid ' .. tostring(d:IsValid()) .. ' ' .. me .. ' to ' .. id .. ' ' .. a .. ' ' .. before .. ' result ' .. tostring(result) .. ' answer ' .. deal(DealDirection.INCOMING, id))
                end
            end)
            if not ok then print('@' .. me .. ' with ' .. id .. ' failed: ' .. tostring(why)) end
        end
    end
"""
TRADE_CLOSE = TRADE_AIS + """
    for _, x in ipairs(BGE_TRADES) do print(x) end
    for _, id in ipairs(ais) do
        DealManager.ClearWorkingDeal(DealDirection.OUTGOING, me, id) DealManager.ClearWorkingDeal(DealDirection.INCOMING, me, id)
        local s = DiplomacyManager.FindOpenSessionID(me, id)
        if s then DiplomacyManager.CloseSession(s) end
    end
"""
# Asks for a special session about everything the player could propose, as the tab "available proposals" of the popup does.
PROPOSE = """
    local me = Game.GetLocalPlayer()
    if not Players[me]:IsAlive() then return end
    for kind, c in pairs(Game.GetWorldCongress():GetEmergencies(me).Proposals or {}) do
        for _, p in pairs(c.ProposalsOfType or {}) do
            print('@proposal ' .. tostring(kind) .. ' type ' .. tostring(p.Type) .. ' against ' .. tostring(p.Target) .. ' disabled ' .. tostring(p.Disabled) .. ' favor ' .. Players[me]:GetFavor())
            if not p.Disabled then UI.RequestPlayerOperation(me, PlayerOperations.WORLD_CONGRESS_DISCUSSION_SELECTION, {
                [PlayerOperations.PARAM_OTHER_PLAYER] = p.Target, [PlayerOperations.PARAM_DISCUSSION_TYPE] = p.Type}) end
        end
    end
"""
def hang(p, on=True): p.name != "w" and os.kill(p.pid(), signal.SIGSTOP if on else signal.SIGCONT)
UNREADY = "UI.RequestAction(ActionTypes.ACTION_UNREADYTURN)"
def race(turn, stage, slow):
    """Both have voted and b has ended its turn. Now a ends its own while b takes its turn back; `slow` hears of both late."""
    both(lambda p: p.lua("InGame", SUBMIT)); B.lua("InGame", END); time.sleep(1.5)
    say("   before:", *[f"{p.name} {seg(p)}" for p in ALL])
    other = A if slow is B else B
    order = {A: END, B: UNREADY}
    hang(slow)
    try:
        t = threading.Thread(target=lambda: slow.lua("InGame", order[slow], 20)); t.start()
        time.sleep(0.3); other.lua("InGame", order[other]); time.sleep(1.2)
        say("   while", slow.name, "hangs:", other.name, seg(other))
    finally: hang(slow, False)
    t.join()
    for _ in range(3): time.sleep(1); say("   after:", *[f"{p.name} {seg(p)}" for p in ALL])
    congresses(turn, f"stage{stage}-race")

def session(turn, stage):
    """The turn stands in the congress until every human has voted."""
    say(f"turn {turn}: congress, stage {stage}")
    congresses(turn, f"stage{stage}-before")
    if trick("during", turn) or trick("restart", turn):
        if trick("restart", turn) and "cfg_later" in opt: (B.bge / "rollover_proxy.cfg").write_text("\n".join(["maj_auto=off", "job_queue=on"] + opt["cfg_later"].split(",")) + "\n")
        civ.rejoin("b" if trick("restart", turn) else "none", 0, build); prepare([B])
        say("   b is back,", *[f"{p.name} {seg(p)}" for p in ALL]); congresses(turn, f"stage{stage}-rejoined"); modifiers(turn, "rejoined")
    others = [p for p in ALL if p is not B]
    if trick("late", turn):
        votes(turn, others); [p.lua("InGame", SUBMIT + END) for p in others]
        time.sleep(15); congresses(turn, f"stage{stage}-b-not-yet"); votes(turn, [B]); B.lua("InGame", SUBMIT + END); return
    if trick("race_a", turn) or trick("race_b", turn):
        votes(turn, ALL); time.sleep(0.5); race(turn, stage, A if trick("race_a", turn) else B); return
    if trick("back", turn) or trick("back_a", turn):
        who = A if trick("back_a", turn) else B
        votes(turn, ALL); who.lua("InGame", SUBMIT + END); time.sleep(1.5); who.lua("InGame", UNREADY); time.sleep(1.5)
        say("   taken back:", *[f"{p.name} {seg(p)}" for p in ALL]); congresses(turn, f"stage{stage}-taken-back")
        who.lua("InGame", "TB_vote = TB_vote + 1"); votes(turn, [who]); time.sleep(1); congresses(turn, f"stage{stage}-second-vote")
        both(lambda p: p.lua("InGame", SUBMIT + END)); return
    votes(turn, [p for p in ALL if (seg(p) or (0, 0, 0))[2]], [B] if trick("empty", turn) else [])  # After slow_ one has voted already.
    time.sleep(1.5); congresses(turn, f"stage{stage}-voted")
    both(lambda p: p.lua("InGame", (END if p is B and trick("empty", turn) else SUBMIT + END)))

def one_turn(turn):
    """False when the match cannot go on."""
    new = [p for p in ALL if p.ask("InGame", "TB_seed == nil") == "true"]
    if new: say(f"turn {turn}: loaded again:", *[p.name for p in new]); prepare(new)
    for name in ("war", "peace"):
        if trick(name, turn): both(lambda p: p.lua("InGame", f"TB_{name} = {turn}"))
    orders = both(lambda p: marked(p.lua("InGame", bot, 30)))
    if opt.get("bot") == "next":
        for p, lines in zip(ALL, orders): say(f"turn {turn}: {p.name}", *lines)
        if any("offer=" in l for lines in orders for l in lines):
            for step in (1, 2, 3):
                time.sleep(0.8)
                for p, lines in zip(ALL, both(lambda p: marked(p.lua("InGame", reply.replace("= Game.GetLocalPlayer(), STEP", f"= Game.GetLocalPlayer(), {step}"), 30)))):
                    if lines: say(f"turn {turn}: {p.name}", *lines)
            time.sleep(0.8)
        # A talk with a leader that stays open on the host's screen stops the turn for everybody.
        for p in ALL:
            if p.ask("DiplomacyActionView", "not ContextPtr:IsHidden()") == "true": p.lua("DiplomacyActionView", "Close()"); say(f"turn {turn}: {p.name} leaves the leader's screen")
    for p, lines in zip(ALL, both(lambda p: marked(p.lua("InGame", PROPOSE)))):
        for line in lines: say(f"turn {turn}: {p.name}", line)
    time.sleep(0.7)
    if trick("rejoin", turn) or trick("leave", turn) or trick("reboot", turn) or trick("away", turn):
        others = [p for p in ALL if p is not B]
        def alone():
            if trick("away", turn):  # The others play on, with an AI in b's place.
                for n in range(turn, turn + int(opt.get("away", 4))):
                    if n > turn: [marked(p.lua("InGame", bot, 30)) for p in others]; time.sleep(1)
                    for p in others: p.lua("InGame", END)
                    if not finish(n, others): break
                    time.sleep(1)
            if trick("leave", turn):
                A.lua("InGame", END); finish(turn, [A])
        if trick("reboot", turn):  # A new game starts its logs again: keep these.
            keep_logs([B])
        civ.rejoin("b" if trick("reboot", turn) else "none", 0, BED / "builds" / opt["then"] if "then" in opt else build, alone); prepare([B]); draws and B.lua("GameCore_Tuner", DRAWS); say("   b is back,", *[f"{p.name} {seg(p)}" for p in ALL])
        modifiers(turn, "rejoined"); units(turn, "b is back")
        if trick("leave", turn) or trick("away", turn): return True
    if trick("edge", turn): B.lua("InGame", EDGE % "true")
    if trick("early", turn):
        for p in ALL: p.lua("InGame", END); time.sleep(4)
    else: both(lambda p: p.lua("InGame", END))
    for slow, other in ((A, B), (B, A)):
        if trick("slow_" + slow.name, turn):
            time.sleep(1); hang(slow)
            try:
                if wait(lambda: (seg(other) or (0, 0))[1], 7, 0.2):
                    say(f"turn {turn}: {other.name} votes while {slow.name} hangs"); votes(turn, [other]); other.lua("InGame", SUBMIT + END)
                    time.sleep(2); say("  ", other.name, seg(other))
                else: say(f"turn {turn}: {other.name} did not get to the vote while {slow.name} hung", seg(other))
            finally: hang(slow, False)
    done = finish(turn, ALL)
    if trick("edge", turn): say("  ", marked(B.lua("InGame", EDGE % "false")))
    return done

def finish(turn, players):
    began, met, hurried = time.monotonic(), 0, 0
    while time.monotonic() - began < 90:
        civ.network_check()
        now = [seg(p) for p in players]
        if not all(p.pid() for p in players): say("LOST a game"); return False
        if all(n and n[0] > turn for n in now): return True
        if all(n and n[1] and n[1] == now[0][1] for n in now) and met != now[0][1]:
            met = now[0][1]
            if len(players) == len(ALL): session(turn, met); began = time.monotonic()
            else: say(f"turn {turn}: congress, stage {met}, b is away"); votes(turn, players); [p.lua("InGame", SUBMIT + END) for p in players]
        elif time.monotonic() - began > 12 + 10 * hurried:  # An order may have come too late, or the vote is waited for.
            hurried += 1
            for p in players:  # Somebody has won: everybody plays on, as with the button "Just one more turn". The screen pauses the game.
                try:
                    if p.ask("EndGameMenu", "not ContextPtr:IsHidden()") == "true": say(f"turn {turn}: {p.name} plays on after the end of the game"); p.lua("EndGameMenu", "OnBack()")
                except civ.TunerError: pass
            for p, n in zip(players, now):
                if n and n[2]: p.lua("InGame", (SUBMIT if n[1] else "") + END)
        time.sleep(0.2)
    say(f"STUCK at turn {turn}:", now); worst_is(f"STUCK at turn {turn}"); civ.net_tail(run)
    for p in players:
        try: say(p.name, "screenshot", p.shot().rename(run / f"stuck.{p.name}.png"))
        except (Exception, SystemExit) as e: say(p.name, "no screenshot", e)
    return False

def worst_is(what):
    global worst
    worst = what if worst == "ok" else f"{worst}; {what}"

old, run, times, began = {}, None, None, time.time()
civ.quiet(ALL)  # Waits for the runs of others.
if any(p.pid() for p in ALL): sys.exit("one of the games already runs")
signal.alarm(int(opt.get("seconds", 1500)))
try:
    for p in ALL:
        p.setup()
        cfg = p.bge / "rollover_proxy.cfg"; old[cfg] = cfg.read_bytes()
        cfg.write_text("\n".join(["maj_auto=off", "job_queue=on"] + [x for x in opt.get("cfg_b" if p is B and "cfg_b" in opt else "cfg", "").split(",") if x]) + "\n")
    began, run = time.time(), civ.new_run("congress"); say("options:", *sys.argv[1:])
    if "save" in opt: civ.resume(opt["save"], dylibs=build)
    else:
        civ.start(build)
        host = A.lua
        def lua(where, code, *more, **named): return host(where, code.replace("Network.HostGame", SETUP + "\n" + ("" if "GAME_REALISM" in opt.get("set", "") else "GameConfiguration.SetValue('GAME_REALISM', 0)\n") + "Network.HostGame", 1), *more, **named)
        A.lua = lua
        try: civ.lobby()
        finally: del A.lua
        for p in ALL: p.lua("StagingRoom", EASY)
        if "team" in opt: [p.lua("StagingRoom", "local id = Network.GetLocalPlayerID() PlayerConfigurations[id]:SetTeam(1) Network.BroadcastPlayerInfo(id)") for p in (A, B)]; time.sleep(1)
        if "noai" in opt: say("seats closed:", *marked(A.lua("StagingRoom", NO_AI)))
        time.sleep(1); civ.launch(); time.sleep(3)
    civ.need(wait(lambda: all(both(lambda p: p.ask("InGame", "1"))), 30), "Lua in all games")
    prepare(ALL)
    for p in ALL: say(p.name, *marked(p.lua("InGame", CHECK, 30)))
    times = open(run / "turns.csv", "w"); times.write("turn,rollover_s\n")
    turn, kept = civ.need_turn(), 0
    first, draws = turn, False
    while turn < until:
        different = civ.compare(run, state)
        if different: say(f"DESYNC at turn {turn}, {len(different)} lines:", " | ".join(different[:8])); worst_is(f"DESYNC at turn {turn}, {len(different)} lines")
        if civ.random_check(run) and "RANDOM" not in worst:
            worst_is(f"RANDOM DIFFERS at turn {civ.random_check(run)}"); say(worst)
            if opt.get("until") == "random": break
        if (congresses(turn, "turn") or worst != "ok") and "go" not in opt: break
        left = re.search(r"\d+", A.ask("InGame", "Game.GetWorldCongress():GetMeetingStatus().TurnsLeft") or "")
        soon = left and int(left[0]) == 0 and (turn == first or before == 1)  # 0 on every turn while no congress is held yet.
        before = left and int(left[0])
        for name, code in (("rng", "Game.GetRandNum(100, 'testbed')"), ("terrain", "TerrainBuilder.GetRandomNumber(100, 'testbed')"), ("favor", "Players[0]:GetDiplomacy():ChangeFavor(50)"), ("hurt", HURT)):
            if trick(name, turn): B.lua("GameCore_Tuner", code); say(f"turn {turn}: b alone: {code}")
        if trick("raze", turn):
            say(f"turn {turn}:", both(lambda q: marked(q.lua("GameCore_Tuner", RAZE)))); time.sleep(1.5)
            say("  ", marked(A.lua("InGame", RAZE_IT))); time.sleep(1.5); modifiers(turn, "razed")
        for p in (A, B):
            if trick("city_" + p.name, turn): say(f"turn {turn}: only {p.name}:", marked(p.lua("GameCore_Tuner", FOUND)))
            if trick("extra_" + p.name, turn): say(f"turn {turn}: only {p.name}:", marked(p.lua("GameCore_Tuner", EXTRA)))
        if trick("lists", turn): lists(turn)
        if trick("draws", turn): draws = True
        refused(turn)
        if "twice" in opt: start_check(turn)
        if "ask" in opt: say(f"turn {turn}: asked:", *[f"{p.name}: {p.ask('InGame', opt['ask'])}" for p in ALL])
        if draws: say(f"turn {turn}:", both(lambda q: marked(q.lua("GameCore_Tuner", DRAWS))))
        if trick("ban", turn): say(f"turn {turn}: ban on clearing", both(lambda q: marked(q.lua("GameCore_Tuner", "Players[0]:AttachModifierByID('WC_RES_DEFORESTATION_BAN') print('@done')"))))
        if trick("found", turn): say(f"turn {turn}:", both(lambda q: marked(q.lua("GameCore_Tuner", FOUND))))
        for kind in ("trade", "trade_cut", "trade_one"):
            if not trick(kind, turn): continue
            # trade_one: one AI after the other, at most four; the first two kinds talk to all at once.
            for n in range(1, 5) if kind == "trade_one" else (0,):
                only = lambda lua: lua.replace(TRADE_AIS, TRADE_AIS + f"    ais = {{ais[{n}]}}\n") if n else lua
                offers = only(TRADE)
                if kind != "trade": offers = offers.replace("{'INSPECT', 'EQUALIZE', 'INSPECT', 'EQUALIZE'}", "n == 1 and {'INSPECT'} or {'INSPECT', 'EQUALIZE'}").replace("for _, offer in", "for n, offer in")
                say(f"turn {turn}: b", *marked(B.lua("InGame", only(TRADE_OPEN)))); time.sleep(3)
                say("\n   ".join([f"turn {turn}: b trades:", *marked(B.lua("InGame", offers))])); time.sleep(2)
                say("\n   ".join([f"turn {turn}: b heard:", *marked(B.lua("InGame", only(TRADE_CLOSE)))])); time.sleep(3)
        if trick("conquer", turn): say(f"turn {turn}:", both(lambda q: marked(q.lua("GameCore_Tuner", CONQUER))))
        if trick("meet", turn): both(lambda q: q.lua("GameCore_Tuner", MEET)); say(f"turn {turn}: the people have met")
        if trick("delegate", turn):  # a sends b a delegation; nobody clicks.
            A.lua("InGame", "DiplomacyManager.RequestSession(Game.GetLocalPlayer(), %s, 'DIPLOMATIC_DELEGATION')" % B.ask("InGame", "Game.GetLocalPlayer()"))
            time.sleep(4); say(f"turn {turn}: delegation of a at b:", both(lambda p: p.ask("InGame", "tostring(Players[%s]:GetDiplomacy():HasDelegationAt(%s)) .. ' teams ' .. Players[0]:GetTeam() .. ' ' .. Players[1]:GetTeam() .. ' gold ' .. Players[Game.GetLocalPlayer()]:GetTreasury():GetGoldBalance()" % (0, 1))), "leader screen hidden:", [p.ask("DiplomacyActionView", "ContextPtr:IsHidden()") for p in ALL])
        if trick("camps", turn): say(f"turn {turn}: camps cleared", both(lambda q: marked(q.lua("GameCore_Tuner", CAMPS))))
        for i, p in enumerate((A, B)):
            if trick("weak_" + p.name, turn): both(lambda q: q.lua("GameCore_Tuner", KILL % (i, "false")))
            if trick("kill_" + p.name, turn):
                say(f"turn {turn}: {p.name} is eliminated:", both(lambda q: marked(q.lua("GameCore_Tuner", KILL % (i, "true"))))); time.sleep(2)
                say("   alive:", both(lambda q: q.ask("InGame", "tostring(Players[%d]:IsAlive()) .. ', I am ' .. tostring(Game.GetLocalPlayer())" % i)))
        if trick("plots", turn):
            for where in ("InGame", "GameCore_Tuner"):
                for p, tiles in zip(ALL, both(lambda p: marked(p.lua(where, civ.PLOTS, 30)))): (run / f"{turn}-plots-{where}.{p.name}").write_text("\n".join(tiles))
        if turn % 10 == 0 or soon: say(f"turn {turn}: congress in {left and left[0]}, alive", A.ask("InGame", "#PlayerManager.GetAliveMajorIDs()"))
        if soon and "poor" not in opt:  # For more than the free vote.
            both(lambda p: p.lua("GameCore_Tuner", "for i = 0, 5 do local p = Players[i] if p and p:IsMajor() and p:IsAlive() and p:IsHuman() then p:GetDiplomacy():ChangeFavor(150) end end"))
        if "keep" in opt and (soon or turn % 25 == 0) and turn > first: civ.save(f"{opt['keep']}_t{turn}")
        if trick("ask", turn): say(f"turn {turn}: b", *marked(B.lua("InGame", ASK % "true")))
        t0 = time.monotonic()
        if not one_turn(turn): break
        if trick("ask", turn): time.sleep(3); say(f"turn {turn}: b", *marked(B.lua("InGame", ASK % "false")))
        times.write(f"{turn},{time.monotonic() - t0:.2f}\n"); times.flush()
        turn = civ.need_turn()
        if soon or trick("leave", turn - 1): time.sleep(1); congresses(turn, "results")
        modifiers(turn, "turn")
        if trick("resume", turn):  # As people do who go on another day: all save, close the game and load the match.
            civ.save("mid"); keep_logs(ALL)
            for p in ALL: p.stop()
            civ.resume("mid", dylibs=build); prepare(ALL); say(f"turn {civ.need_turn()}: everybody is back in the saved match")
            turn = civ.need_turn()
except civ.NetworkChanged as e: say(f"NETWORK: {e}"); worst = f"NETWORK: {e}"
except (OSError, civ.TunerError) as e:
    kind = "HARNESS error, the games run" if all(p.pid() for p in ALL) else "LOST a game"
    say(f"{kind}:", repr(e)); worst_is(f"{kind}: {e!r}"); time.sleep(5)
except BaseException as e:
    if run: say(repr(e)); worst_is(repr(e))
    raise
finally:
    signal.alarm(0)
    if run:
        if times: times.close()
        else: (run / "turns.csv").write_text("turn,rollover_s\n")
        if civ.reports_since(began): worst = "CRASH, " + worst
        (run / "result").write_text(worst + "\n"); print("result:", worst)
        for p in ALL: print("repairs in", p.name + ":", *(repairs(p) or ["none"]))
        os.environ["CIV_NOTE"] = "congress.py " + " ".join(sys.argv[1:])
        civ.archive(run, ALL, began, ":".join(dict.fromkeys(p.dylibs() for p in ALL)))
    for p in ALL: p.stop()
    for cfg, text in old.items(): cfg.write_bytes(text)
    civ.restore_preference()
