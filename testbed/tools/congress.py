"""A LAN match of 2 or 3 bots and AIs that compares the World Congress between all games: before, during and after the votes. Online speed.

    python3 testbed/tools/congress.py <until turn> [option=value ...]      STARTS GAMES A, B (AND D)

    save=<name>       goes on with that match, else a new one: map=MAPSIZE_TINY (4 majors) or MAPSIZE_SMALL (6)
    seats=2|3         humans; the third is game d
    build=baseline    a folder of builds/. cfg=<lines,...> goes into the settings of BGE in all games, cfg_b only into b
    keep=<name>       keeps saves/<name>_t<turn> before each congress and every 25 turns
    seed=1            of the bots and their votes
    seconds=1500      everything is stopped after that
    do=<what>@<turn>+...   what a plain run does not do, at the congress at the end of <turn> (or `all`):
        late      b votes 15 s after the others        empty   b ends its turn without a vote
        edge      b asks to end its turn at every change of segment and turn, as somebody who hits the space bar all the time
        early     the seats end their turns 4 s apart  leave   b leaves before the congress and is back after it
        rejoin    b leaves and is back in the same turn, before the congress
        during    b leaves while the vote is open and joins again; a votes when b is back
        restart   as during, with b's game restarted

Logs one folder in runs/: congress.log has every vote, <turn>-<when>.<game> what each game answered (tools `congress.lua`)."""
import os, re, signal, sys, time
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import civ
from civ import A, B, BED, both, marked, wait
def out(*_): sys.exit("stopped: time is up or terminated")
signal.signal(signal.SIGTERM, out); signal.signal(signal.SIGALRM, out)
opt = dict(a.split("=", 1) for a in sys.argv[2:])
until, build = int(sys.argv[1]), BED / "builds" / opt.get("build", "baseline")
if opt.get("seats") == "3": civ.ALL.append(civ.Player("d"))
ALL = civ.ALL
tricks = [t.split("@") for t in opt.get("do", "").split("+") if t]
def trick(name, turn): return any(n == name and at in ("all", str(turn)) for n, at in tricks)

SETUP = """
    MapConfiguration.SetMapSize('%s')
""" % opt.get("map", "MAPSIZE_SMALL")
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
seed = int(opt.get("seed", 1))

def say(*what):
    line = " ".join(map(str, what)); print(line, flush=True)
    with open(run / "congress.log", "a") as f: f.write(line + "\n")

def prepare(players):
    """Again after every load: the bots vote without the screens, which would stay open."""
    for p in players:
        p.lua("InGame", f"TB_seed = {seed} TB_vote = {seed}")
        for screen, name in (("WorldCongressIntro", "OnOpen"), ("WorldCongressPopup", "ShowPopup")): p.lua(screen, f"function {name}() end")

worst = "ok"
def congresses(turn, when):
    """Asks all games for the congress; the lines that differ. Kept when they do, and always around a vote."""
    global worst
    ask = lambda: both(lambda p: marked(p.lua("InGame", congress, 30)))
    core = lambda lines: [l for l in lines if l.startswith("core ")]
    answers = ask()
    if any(core(x) != core(answers[0]) for x in answers): time.sleep(2); answers = ask()
    different = sorted({l for x in answers for l in set(core(x)) ^ set(core(answers[0]))})
    if different or when != "turn":
        for p, x in zip(ALL, answers): (run / f"{turn}-{when}.{p.name}").write_text("\n".join(x))
    if different:
        worst = f"CONGRESS DIFFERS at turn {turn} ({when}), {len(different)} lines"
        say(worst); [say("   ", l) for l in different[:12]]
    if when != "turn":
        for p, x in zip(ALL, answers): say("  ", p.name, "sees:", "; ".join(l[7:] for l in x if l.startswith("screen ")))
    return different

def seg(p):
    answer = (p.ask("InGame", SEGMENT) or "").split()
    return (int(answer[0]), int(answer[1]), answer[2] == "true") if len(answer) == 3 and answer[0].isdigit() else None

def votes(turn, players, empty=()):
    for p in players:
        for line in marked(p.lua("InGame", (f"TB_empty = {'true' if p in empty else 'nil'}\n") + vote, 30)): say("  ", p.name, line)

def session(turn, stage):
    """The turn stands in the congress until every human has voted."""
    say(f"turn {turn}: congress, stage {stage}")
    congresses(turn, f"stage{stage}-before")
    if trick("during", turn) or trick("restart", turn):
        civ.rejoin("b" if trick("restart", turn) else "none", 0, build); prepare([B])
        say("   b is back,", *[f"{p.name} {seg(p)}" for p in ALL]); congresses(turn, f"stage{stage}-rejoined")
    others = [p for p in ALL if p is not B]
    if trick("late", turn):
        votes(turn, others); [p.lua("InGame", SUBMIT + END) for p in others]
        time.sleep(15); congresses(turn, f"stage{stage}-b-not-yet"); votes(turn, [B]); B.lua("InGame", SUBMIT + END); return
    votes(turn, ALL, [B] if trick("empty", turn) else [])
    time.sleep(1.5); congresses(turn, f"stage{stage}-voted")
    both(lambda p: p.lua("InGame", (END if p is B and trick("empty", turn) else SUBMIT + END)))

def one_turn(turn):
    """False when the match cannot go on."""
    both(lambda p: marked(p.lua("InGame", bot, 30)))
    time.sleep(0.7)
    if trick("rejoin", turn) or trick("leave", turn):
        def alone():
            if trick("leave", turn):
                A.lua("InGame", END); finish(turn, [A])
        civ.rejoin("none", 0, build, alone); prepare([B]); say("   b is back,", *[f"{p.name} {seg(p)}" for p in ALL])
        if trick("leave", turn): return True
    if trick("edge", turn): B.lua("InGame", EDGE % "true")
    if trick("early", turn):
        for p in ALL: p.lua("InGame", END); time.sleep(4)
    else: both(lambda p: p.lua("InGame", END))
    done = finish(turn, ALL)
    if trick("edge", turn): say("  ", marked(B.lua("InGame", EDGE % "false")))
    return done

def finish(turn, players):
    began, met, hurried = time.monotonic(), 0, 0
    while time.monotonic() - began < 90:
        now = [seg(p) for p in players]
        if not all(p.pid() for p in players): say("LOST a game"); return False
        if all(n and n[0] > turn for n in now): return True
        if all(n and n[1] and n[1] == now[0][1] for n in now) and met != now[0][1]:
            met = now[0][1]
            if len(players) == len(ALL): session(turn, met)
            else: say(f"turn {turn}: congress, stage {met}, b is away"); votes(turn, players); [p.lua("InGame", SUBMIT + END) for p in players]
        elif time.monotonic() - began > 12 + 10 * hurried:  # An order may have come too late, or the vote is waited for.
            hurried += 1
            for p, n in zip(players, now):
                if n and n[2]: p.lua("InGame", (SUBMIT if n[1] else "") + END)
        time.sleep(0.2)
    say(f"STUCK at turn {turn}:", now); worst_is(f"STUCK at turn {turn}")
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
        cfg.write_text("\n".join(["maj_auto=off", "job_queue=on"] + [x for x in opt.get("cfg", "").split(",") + (opt.get("cfg_b", "").split(",") if p is B else []) if x]) + "\n")
    began, run = time.time(), civ.new_run("congress"); say("options:", *sys.argv[1:])
    if "save" in opt: civ.resume(opt["save"], dylibs=build)
    else:
        civ.start(build)
        host = A.lua
        def lua(where, code, *more): return host(where, code.replace("Network.HostGame", SETUP + "\nGameConfiguration.SetValue('GAME_REALISM', 0)\nNetwork.HostGame", 1), *more)
        A.lua = lua
        try: civ.lobby()
        finally: del A.lua
        for p in ALL: p.lua("StagingRoom", EASY)
        time.sleep(1); civ.launch(); time.sleep(3)
    civ.need(wait(lambda: all(both(lambda p: p.ask("InGame", "1"))), 30), "Lua in all games")
    prepare(ALL)
    for p in ALL: say(p.name, *marked(p.lua("InGame", CHECK, 30)))
    times = open(run / "turns.csv", "w"); times.write("turn,rollover_s\n")
    turn, kept = civ.need_turn(), 0
    first = turn
    while turn < until:
        different = civ.compare(run, state)
        if different: say(f"DESYNC at turn {turn}, {len(different)} lines:", *different[:8], sep="\n    "); worst_is(f"DESYNC at turn {turn}, {len(different)} lines"); break
        if congresses(turn, "turn") or worst != "ok": break
        left = re.search(r"\d+", A.ask("InGame", "Game.GetWorldCongress():GetMeetingStatus().TurnsLeft") or "")
        soon = left and int(left[0]) == 0
        if turn % 10 == 0 or soon: say(f"turn {turn}: congress in {left and left[0]}, alive", A.ask("InGame", "#PlayerManager.GetAliveMajorIDs()"))
        if "keep" in opt and (soon or turn % 25 == 0) and turn > first: civ.save(f"{opt['keep']}_t{turn}")
        t0 = time.monotonic()
        if not one_turn(turn): break
        times.write(f"{turn},{time.monotonic() - t0:.2f}\n"); times.flush()
        turn = civ.need_turn()
        if soon or trick("leave", turn - 1): time.sleep(1); congresses(turn, "results")
except (OSError, civ.TunerError) as e:
    say("LOST a game:", repr(e)); worst_is(f"LOST a game: {e!r}"); time.sleep(5)
except SystemExit as e:
    if run: say(e); worst_is(str(e))
    raise
finally:
    signal.alarm(0)
    if run:
        if times: times.close()
        else: (run / "turns.csv").write_text("turn,rollover_s\n")
        if civ.reports_since(began): worst = "CRASH, " + worst
        (run / "result").write_text(worst + "\n"); print("result:", worst)
        os.environ["CIV_NOTE"] = "congress.py " + " ".join(sys.argv[1:])
        civ.archive(run, ALL, began, ":".join(dict.fromkeys(p.dylibs() for p in ALL)))
    for p in ALL: p.stop()
    for cfg, text in old.items(): cfg.write_bytes(text)
    civ.restore_preference()
