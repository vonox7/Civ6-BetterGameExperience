"""Plays a save forward by autoplay in game c until tanks are common, keeps late_t<turn> saves (refuses to overwrite one).

    python3 testbed/tools/advance.py multi_t76 170 2400      STARTS GAME C; last turn, seconds at most
"""
import sys, time, shutil, signal
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
from civ import C, BED, wait, need
signal.signal(signal.SIGTERM, lambda *a: sys.exit("terminated"))
start_save, cap, limit = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
build = BED / "builds/perf-v2"
COUNT = """(function()
  local owners, tanks, techs, majors, units = 0, 0, 0, 0, 0
  for _, p in ipairs(PlayerManager.GetAliveMajors()) do
    majors = majors + 1
    if p:GetTechs():HasTech(GameInfo.Technologies['TECH_COMBUSTION'].Index) then techs = techs + 1 end
    local n = 0
    for _, u in p:GetUnits():Members() do
      units = units + 1
      local t = GameInfo.Units[u:GetType()].UnitType
      if t == 'UNIT_TANK' or t == 'UNIT_MODERN_ARMOR' then n = n + 1 end
    end
    tanks = tanks + n
    if n > 0 then owners = owners + 1 end
  end
  return tanks .. ' ' .. owners .. ' ' .. techs .. ' ' .. majors .. ' ' .. units
end)()"""
def keep(name):
    # The game writes one at the start of every turn.
    file = C.saves("Single") / "auto" / f"AutoSave_{int(name.split('_t')[1]):04d}.Civ6Save"
    size = lambda: file.stat().st_size if file.exists() and file.stat().st_mtime > began else 0
    need(wait(lambda: size() and (time.sleep(0.5), size())[1] == size(), 30), "autosave written")
    target = BED / "saves" / f"{name}.Civ6Save"
    if target.exists(): sys.exit(f"{target.name} exists")
    shutil.copy(file, target); print("saved", name, flush=True)
cfg = C.bge / "rollover_proxy.cfg"; old = cfg.read_bytes() if cfg.exists() else None
civ.quiet([C]); began = time.time(); C.stop()
try:
    cfg.parent.mkdir(parents=True, exist_ok=True)
    cfg.write_text("maj_auto=off\njob_queue=on\nevent_speed=8\n")
    civ.build_shim(), civ.steam(), civ.keep_preference()
    C.start(build); civ.menu(C, build); civ.load(start_save, "c"); time.sleep(3)
    print("speed", C.ask("InGame", "GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType"), "turn", C.turn(), flush=True)
    civ.no_screens(C)
    C.lua("NotificationPanel", civ.CLEAR_NOTIFICATIONS)
    reached = None
    while True:
        turn = need(wait(C.turn, 60), "an answer"); t0 = time.monotonic()
        C.lua("InGame", """local me = Game.GetLocalPlayer()
            AutoplayManager.SetTurns(5) AutoplayManager.SetReturnAsPlayer(me)
            AutoplayManager.SetObserveAsPlayer(me) AutoplayManager.SetActive(true)""")
        time.sleep(2)
        ok = wait(lambda: not C.pid() or C.ask("InGame", "AutoplayManager.IsActive()") == "false", 240, 1)
        if not C.pid(): sys.exit(f"LOST after turn {turn}")
        now = need(wait(C.turn, 60), "an answer")
        if not ok or now == turn:
            print("screenshot", C.shot()); sys.exit(f"STUCK at turn {now}")
        wait(lambda: C.ask("InGame", "Players[Game.GetLocalPlayer()]:IsTurnActive()") == "true", 20)
        got = C.ask("InGame", COUNT); print(f"turn {now}: {(time.monotonic()-t0)/(now-turn):.1f} s a turn; tanks owners combustion majors units = {got}", flush=True)
        tanks, owners, *_ = map(int, got.split())
        if reached is None and tanks >= 10 and owners >= 3: reached = now; print("tank era reached", flush=True)
        done = (reached and now >= reached + 10) or now >= cap or time.time() - began > limit
        if done or (now // 5) % 2 == 0: keep(f"late_t{now}")
        if done: print("DONE at", now); break
finally:
    C.stop()
    if old is None: cfg.unlink(missing_ok=True)
    else: cfg.write_bytes(old)
    civ.restore_preference()
    print("crash reports:", [r.name for r in civ.reports_since(began)])
