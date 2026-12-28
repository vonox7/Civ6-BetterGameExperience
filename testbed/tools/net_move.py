"""Plays a change of network address in a LAN match of two games, without touching the network (CIV_MOVED in shim.m). STARTS GAMES A AND B.

    python3 testbed/tools/net_move.py <phase>[+<phase>...] [option=value ...]

    phases   host, client: that game gets another address, the old one is dead        both: each gets one, as on two machines
             one: this machine, with both games, gets another address (they still reach each other over 127.0.0.1)
             play: no change, turns=20 plain turns with all checks of `civ.py play`
             host_keep, client_keep: packets leave from another address, the old one still works (a second adapter took over)
    save=cong_calm_t81   build=baseline (of builds/; x:y: x in a, y in b)   cfg=<lines,...> for BGE in both games
    seconds=42           how long the address stays changed; the game warns after about 36 s
    limit=420            the whole run ends after that many seconds
    events=1             counts, while the address is changed, which events the interface of a still gets (who could show a message there)
    back=1               then the old address returns, and how long the match takes to go on is measured; 0: the run ends there

Before each phase a normal turn is timed. In a phase both players end their turn; every 6 s each game says whom it still waits for.
Expected without a fix: no turn ends while the address is changed. With one: the turn ends within seconds."""
import os, re, signal, subprocess, sys, time
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
os.environ["CIV_SHIM"] = "shim-moved"
import civ
from civ import A, B, ALL, BED, both, marked, wait
MOVED = BED / "moved.txt"
os.environ["CIV_MOVED"] = str(MOVED)
opt = dict(a.split("=", 1) for a in sys.argv[2:])
phases, build = sys.argv[1].split("+"), ":".join(str(BED / "builds" / x) for x in opt.get("build", "baseline").split(":"))
NEW = {"a": "10.99.99.1", "b": "10.99.99.2"}
WAITS = "tostring(Players[0]:IsTurnActive()) .. ' ' .. tostring(Players[1]:IsTurnActive()) .. ' ' .. tostring(Network.IsPlayerConnected(1 - Network.GetLocalPlayerID()))"


def steam():  # Never opens Steam, as civ.steam does.
    log = (civ.SUPPORT / "Steam/logs/connection_log.txt").read_text(errors="replace")[-20000:]
    states = re.findall(r"(?m)^\[[^\]]*\] \[([^,\]]*),", log)
    if not subprocess.run(["pgrep", "-x", "GeForceNOW"], capture_output=True).returncode: sys.exit("GeForce NOW is open: nothing started")
    if subprocess.run(["pgrep", "-xq", "steam_osx"]).returncode or not states or states[-1] != "Logged On": sys.exit("Steam is not logged on: nothing started")


def move(phase):
    """Tells the games who has which address now."""
    lines = []
    if phase:
        found = re.findall(r"szPrivateAddress: ([\d.]+)", (B.logs / "net_connection_debug.log").read_text(errors="replace"))
        lines = [f"real {found[-1]}"]
        for p in ALL:
            if phase in ("both", "one") or phase.split("_")[0] == {"a": "host", "b": "client"}[p.name]:
                lines.append(f"{62056 + p.offset} {NEW['a' if phase == 'one' else p.name]}{' keep' if phase.endswith('_keep') else ''}")
        if phase == "one": lines.append("one")
    part = MOVED.with_suffix(".part")
    part.write_text("\n".join(lines) + "\n")
    os.replace(part, MOVED)


def say(*what):
    line = " ".join(map(str, what))
    print(line, flush=True)
    with open(run / "net_move.log", "a") as f: f.write(line + "\n")


def count_events():
    """Event name: times in 10 s, in a's interface."""
    ui = civ.SUPPORT / "Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/Assets"
    names = sorted({n for f in ui.rglob("*.lua") if "UI" in f.parts for n in re.findall(r"\bEvents\.(\w+)\.Add", f.read_text(errors="replace"))})
    A.lua("InGame", "TB_ev = {} for _, n in ipairs({'" + "','".join(names) + "'}) do local e = Events[n] if e then pcall(function() e.Add(function() TB_ev[n] = (TB_ev[n] or 0) + 1 end) end) end end", 30)
    time.sleep(10)
    say("  events in 10 s:", *marked(A.lua("InGame", "for n, c in pairs(TB_ev) do print('@' .. n .. '=' .. c) end")))


def bge(p):
    """What BGE wrote about the network in this run."""
    log = p.bge / "RolloverProxy.log"
    return [l for l in log.read_text(errors="replace").splitlines() if "network change" in l or "_NET_" in l] if log.exists() else []


MINE = "Players[Game.GetLocalPlayer()]:IsTurnActive()"
def end_turn():
    """An order before the own turn has begun is lost."""
    civ.need(wait(lambda: all(both(lambda p: p.ask("InGame", MINE) == "true")), 30, 0.2), "the turn of both players has begun")
    both(lambda p: p.lua("InGame", "UI.RequestAction(ActionTypes.ACTION_ENDTURN)"))
def step(seconds, every=0.2):
    """Whether the turn ended. The World Congress waits for a vote of every player, also in the middle of a phase."""
    if wait(over, seconds, every): return True
    if any(both(lambda p: marked(p.lua("InGame", civ.VOTE)))): say("  voted in the World Congress")
    return False
def warnings(p): return (p.logs / "net_message_debug.log").read_text(errors="replace").count("timeoutTime >")


def out(*_): sys.exit("stopped: time is up or terminated")
signal.signal(signal.SIGTERM, out); signal.signal(signal.SIGALRM, out)
civ.steam = steam
steam()
civ.quiet(ALL)
steam()  # The wait for the others may have been long.
if any(p.pid() for p in ALL): sys.exit("a game of another run is still open: nothing started, nothing stopped")
signal.alarm(int(opt.get("limit", 420)))
kept = {p: (p.bge / "rollover_proxy.cfg").read_text() for p in ALL}
run, began, result = civ.new_run("net_move"), time.time(), []
try:
    move(None)
    for p in ALL:
        (p.bge / "rollover_proxy.cfg").write_text("\n".join(["maj_auto=off", "job_queue=on", *filter(None, opt.get("cfg", "").split(","))]) + "\n")
    civ.resume(opt.get("save", "cong_calm_t81"), "ab", build)
    bot = (HERE.parent / "bot.lua").read_text()
    with open(run / "turns.csv", "w") as csv:
        csv.write("turn,rollover_s\n")
        over = lambda: all((p.turn() or 0) > turn for p in ALL)
        for phase in phases:
            if phase == "play":
                result.append(f"play: {civ.play(opt.get('turns', 20))}")
                for p in ALL:
                    for line in bge(p): say("  ", p.name, line)
                continue
            turn = civ.need_turn()
            both(lambda p: p.lua("InGame", bot, 30))
            time.sleep(1)
            end_turn()
            t = time.monotonic()
            civ.need(any(step(5) for _ in range(12)), "a normal turn")
            csv.write(f"{turn},{time.monotonic() - t:.2f}\n")
            say(f"turn {turn}: {time.monotonic() - t:.1f} s, address as it was")
            time.sleep(3)
            turn, warned = civ.need_turn(), [warnings(p) for p in ALL]
            move(phase)
            time.sleep(0.5)
            end_turn()
            t = time.monotonic()
            if "events" in opt and not step(8): count_events()
            while time.monotonic() - t < float(opt.get("seconds", 42)) and not step(5):
                for p in ALL: say(f"  {time.monotonic() - t:4.0f} s, {p.name}: host's turn active, client's turn active, other connected: {p.ask('InGame', WAITS)}; "
                                  f"new warnings {warnings(p) - warned[p.name == 'b']}")
            if over():
                result.append(f"{phase}: went on after {time.monotonic() - t:.0f} s")
            else:
                result.append(f"{phase}: STUCK for {time.monotonic() - t:.0f} s")
            say(result[-1])
            for p in ALL:
                for line in bge(p)[-6:]: say("  ", p.name, line)
            move(None)
            if "STUCK" in result[-1] and opt.get("back", "1") == "1":
                t = time.monotonic()
                healed = any(step(5) for _ in range(18))
                result[-1] += f", old address back: {'went on' if healed else 'still stuck'} after {time.monotonic() - t:.0f} s"
                say(result[-1])
                if not healed: break
except (OSError, civ.TunerError, SystemExit, civ.NetworkChanged) as e:
    result.append(f"{type(e).__name__}: {e}")
finally:
    signal.alarm(0)
    move(None)
    (run / "result").write_text("; ".join(result) + "\n")
    if not (run / "turns.csv").exists(): (run / "turns.csv").write_text("turn,rollover_s\n")
    civ.archive(run, ALL, began, ':'.join(map(civ.build_name, build.split(':'))))
    for p in ALL:
        p.stop()
        (p.bge / "rollover_proxy.cfg").write_text(kept[p])
    civ.restore_preference()
    print("result:", (run / "result").read_text(), flush=True)
