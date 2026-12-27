"""Rollover as a player sees it: the human ends the turn (forced, no orders), time until the turn is theirs again.

    python3 testbed/tools/human_turns.py late_t136 6 event_speed=8,quick_updates=off <build> [name]      STARTS GAME C

CIV_THINK=<seconds> plays that long before each end of turn (default 1.5), as a player would; it is not part of the times.
CIV_PROFILE=1 records it for turnprofile.py, which then counts only the waits, not the pauses between them.
"""
import os, sys, time, hashlib, signal
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import C, BED, wait
signal.signal(signal.SIGTERM, lambda *a: sys.exit("terminated"))
# A talk begun before no_screens() was there stays open and holds back the AIs (early_ai lets them play as soon as the map is loaded).
CLOSE_TALKS = """
    local me, closed = Game.GetLocalPlayer(), 0
    for _, p in ipairs(PlayerManager.GetAliveMajors()) do
        local id = p:GetID() ~= me and DiplomacyManager.FindOpenSessionID(me, p:GetID())
        if id then DiplomacyManager.CloseSession(id) closed = closed + 1 print('@talk with ' .. p:GetID() .. ' closed') end
    end"""
# CIV_VISIBLE=1: what the human sees of each tile (2 seen now, 1 fog, 0 never seen) and the units of others, before each end of turn, in seen.txt.
SEEN = """
    local me = Game.GetLocalPlayer()
    local see, w, h = PlayersVisibility[me], Map.GetGridSize()
    for y = 0, h - 1 do
        local row = {}
        for x = 0, w - 1 do row[#row + 1] = see:IsVisible(x, y) and 2 or see:IsRevealed(x, y) and 1 or 0 end
        print('@row ' .. y .. ' ' .. table.concat(row))
    end
    for _, p in ipairs(PlayerManager.GetAlive()) do
        for _, u in p:GetUnits():Members() do
            print('@unit ' .. p:GetID() .. ' ' .. u:GetID() .. ' ' .. GameInfo.Units[u:GetType()].UnitType .. ' ' .. u:GetX() .. ' ' .. u:GetY())
        end
    end"""
def close_talks():
    for line in civ.marked(C.lua("DiplomacyActionView", CLOSE_TALKS)): print(line, flush=True)
# The World Congress waits for the vote of the human: an empty one, without its screens. Such a turn is no fair time and is left out of the mean.
CONGRESS = ("(Game.GetCurrentTurnSegment() == DB.MakeHash('TURNSEG_WORLDCONGRESS_1') or "
            "Game.GetCurrentTurnSegment() == DB.MakeHash('TURNSEG_WORLDCONGRESS_2'))")
def no_congress():
    C.lua("WorldCongressIntro", "function OnOpen() end")
    C.lua("WorldCongressPopup", "function ShowPopup() end")
def status():
    """Turn, whether the human can play, whether the congress waits, in one question: each one takes 0.3 s."""
    now = (C.ask("InGame", f"Game.GetCurrentGameTurn() .. ' ' .. tostring({mine}) .. ' ' .. tostring({CONGRESS})") or "").split()
    if len(now) == 3 and now[2] == "true":
        if turn not in voted: print(f"turn {turn}: voted in the World Congress", flush=True)
        voted.add(turn); C.lua("InGame", civ.VOTE); return None
    return (int(now[0]), now[1] == "true") if len(now) == 3 else None
save, turns, options = sys.argv[1], int(sys.argv[2]), sys.argv[3]
think = float(os.environ.get("CIV_THINK") or 1.5)
name = sys.argv[5] if len(sys.argv) > 5 else "human"
build = BED / "builds" / sys.argv[4]; cfg = C.bge / "rollover_proxy.cfg"; old = cfg.read_bytes() if cfg.exists() else None
civ.quiet([C]); began = time.time(); C.stop(); run = civ.new_run(f"{name}-{save}"); times, windows, voted, result = [], [], set(), "ok"
try:
    cfg.write_text(f"maj_auto=off\njob_queue=on\n" + options.replace(",", "\n") + "\n")
    civ.build_shim(), civ.steam(), civ.keep_preference()
    C.start(build); civ.menu(C, build); civ.load(save, "c"); time.sleep(3)
    civ.no_screens(C); no_congress(); close_talks(); C.lua("NotificationPanel", civ.CLEAR_NOTIFICATIONS)
    mine = "Players[Game.GetLocalPlayer()]:IsTurnActive()"
    print("local player", C.ask("InGame", "Game.GetLocalPlayer()"), "turn", C.turn(), "active", C.ask("InGame", mine), flush=True)
    # How long an answer of the game takes: a part of every time below that no player has.
    asked = []
    for _ in range(9): t = time.monotonic(); C.ask("InGame", "1"); asked.append(time.monotonic() - t)
    print("an answer takes", " ".join(f"{t * 1000:.0f}" for t in sorted(asked)), "ms", flush=True)
    if os.environ.get("CIV_PROFILE"): os.kill(C.pid(), signal.SIGUSR2)
    can_play = lambda now: now and now[0] > turn and now[1]
    for _ in range(turns):
        turn = C.turn(); time.sleep(think); close_talks()
        # Shift+Enter, again each second while the turn has not ended; the time counts from the one that worked.
        if os.environ.get("CIV_VISIBLE"):
            with open(run / "seen.txt", "a") as out: out.write("\n".join([f"turn {turn} {time.time():.0f}"] + civ.marked(C.lua("InGame", SEEN, 30))) + "\n")
        first = time.monotonic()
        for _ in range(8):
            t0 = time.monotonic()
            C.lua("InGame", "UI.RequestAction(ActionTypes.ACTION_ENDTURN, {REASON = 'UserForced'})")
            if wait(lambda: status() != (turn, True), 1, 0.05): break
        else:
            print("blocked by", C.ask("InGame", "(function() local b = NotificationManager.GetFirstEndTurnBlocking(Game.GetLocalPlayer()) "
                  "for k, v in pairs(EndTurnBlockingTypes) do if v == b then return k end end return tostring(b) end)()"), flush=True)
            result = f"BLOCKED at turn {turn}"; civ.look(run); break
        if not wait(lambda: not C.pid() or can_play(status()), 45, 0.05) or not C.pid():
            result = f"STUCK at turn {turn}" if C.pid() else "LOST"; civ.look(run); break
        windows.append((turn, t0, time.monotonic())); times.append(windows[-1][2] - t0); print(f"turn {turn}: {times[-1]:.2f} s, from the first press {windows[-1][2] - first:.2f} s", flush=True)
    if os.environ.get("CIV_PROFILE") and windows and C.pid():
        civ.save_profile(run, [f"{turn} {a:.4f}" for turn, a, _ in windows] + [f"{windows[-1][0] + 1} {windows[-1][2]:.4f}"])
        (run / "windows.txt").write_text("".join(f"{a:.4f} {b:.4f}\n" for _, a, b in windows))
    if result == "ok":
        state = civ.marked(C.lua("InGame", (civ.HERE / "state.lua").read_text(), 30))
        print("state", hashlib.sha256("\n".join(state).encode()).hexdigest()[:12]); (run / "c.state").write_text("\n".join(state) + "\n")
finally:
    C.stop()
    (run / "turns.csv").write_text("\n".join(["rollover_s"] + [f"{t:.2f}" for t in times]) + "\n"); (run / "result").write_text(result + "\n")
    civ.archive(run, [C], began, C.dylibs())
    if old is None: cfg.unlink(missing_ok=True)
    else: cfg.write_bytes(old)
    civ.restore_preference()
    fair = [t for (n, _, _), t in zip(windows, times) if n not in voted]
    print(f"{name} {options}: {result}, mean {sum(fair)/max(len(fair),1):.2f} s of {len(fair)} turns, congress on {sorted(voted)}", [r.name for r in civ.reports_since(began)], flush=True)
