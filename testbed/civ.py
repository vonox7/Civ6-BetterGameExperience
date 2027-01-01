#!/usr/bin/env python3
"""Runs two Civilization VI on this Mac, each in its own home folder, and drives them through Lua.

    python3 civ.py start            both games, windowed, up to the main menu
    python3 civ.py lobby            a hosts a LAN game, b joins it
    python3 civ.py launch           both ready up; waits until both are on the map
    python3 civ.py save <save>      a saves the match as saves/<save>.Civ6Save
    python3 civ.py resume <save> [a|b|ab|none] [dylib dir]   a hosts that match again, b joins it. The games named are
                                    restarted first, the others only go back to the main menu
    python3 civ.py reload_test <save> [who] [turns] [runs] [dylib dir]   resume, then play, several times;
                                    a run with both restarted comes first
    python3 civ.py rejoin [b|none] [away] [dylib dir]   b leaves the running match, or is restarted, and joins it
                                    again after a played `away` turns alone
    python3 civ.py rejoin_test <save> [b|none] [before] [away] [after] [runs] [dylib dir]   turns before, during and after.
                                    `dir of a:dir of b` for a different BGE in each game, here and in resume and reload_test
    python3 civ.py new_save <save> [turns] [settings] [dylib dir]   plays a new match and keeps it. BARBS_SETTING=2: BBG
                                    adds camps nearly every turn (sync tests)
    python3 civ.py play 10 [seed]   both play 10 turns (bot.lua); every turn, compares the state of the two games
    python3 civ.py bench <save> 5 [dylib dir]   a third game, c (CIV_BENCH=d: a fourth): times 5 AI turns from saves/<save>.Civ6Save
    python3 civ.py grow <save> 250 25   a game e where AIs play every civilization; keeps <save>_t25, _t50... for
                                    bench and resume
    python3 civ.py load <save> [c]  loads a save in a game at the main menu
    python3 civ.py status           processes, Lua state, turn, new crash reports
    python3 civ.py lua a InGame 'print(Game.GetCurrentGameTurn())'
    python3 civ.py shot [a|b|c|d]     screenshots of the windows
    python3 civ.py stop [a|b|c|d]     all of them without a name

Without a dylib folder, games run the shared build in builds/baseline (its VERSION file says what is in it).
CIV_INSERT=<dylib> injects one more library, CIV_PROFILE=1 records a bench for turnprofile.py.

Runs are kept in ~/Library/Application Support/BetterGameExperience/testbed/runs, with the logs of the games. RUNS.md there
lists them all; CIV_NOTE="what this run is for" in the environment adds a note.

The player's own saves, options and logs are only read, once, by `setup`. See README.md.
"""
import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from itertools import zip_longest
from pathlib import Path

import saves
from tuner import Tuner, TunerError

HERE = Path(__file__).resolve().parent
HOME = Path.home()
SUPPORT = HOME / "Library/Application Support"
CIV = "Sid Meier's Civilization VI"
EXE = SUPPORT / "Steam/steamapps/common" / CIV / "Civ6.app/Contents/MacOS/Civ6_Exe_Child"
BGE = SUPPORT / "BetterGameExperience"
BED = BGE / "testbed"
SHIM = os.environ.get("CIV_SHIM", "shim")  # Another name keeps a changed shim.m out of the runs of others.
# The build every command uses when none is given. The orchestrator decides what goes in: see README.md.
BASELINE = BED / "builds/baseline" if (BED / "builds/baseline/VERSION").exists() else BGE / "dylib"
REPORTS = HOME / "Library/Logs/DiagnosticReports"
PLAYERS = {"a": 0, "b": 10, "c": 20, "d": 30, "e": 40, "f": 50}  # name -> offset of its ports; a and b play each other, c and d are
                                                         # for bench, e for grow, f to test the testbed
WINDOW = (1024, 768)
GAME_NAME = "bge-testbed" + ("-beside" if os.environ.get("CIV_BESIDE") == "1" else "")  # Nobody else may join a game beside a match.
# Both games log on to the same 2K account. At the same moment, one is refused (error 531 in
# FiraxisLive.log), and HostGame then never completes, even on a LAN.
STAGGER = 5
# Seconds without any Lua request after which a game quits by itself, should whoever started it be gone.
IDLE_QUIT = 600
# Seconds a turn of bench may take before it counts as stuck. CIV_TURN_LIMIT raises it for slow, instrumented runs.
# CIV_OFFLINE=1: Steam runs, but is not logged on, as while the player uses that login elsewhere. Single player only.
OFFLINE = os.environ.get("CIV_OFFLINE") == "1"
TURN_LIMIT = int(os.environ.get("CIV_TURN_LIMIT", 60))
# Every test game, unless its cfg names one of UNITS_SPEED: units of others speed up once they have held a turn for half of this (ms).
EVENT_LIMIT = "event_limit=350"
UNITS_SPEED = ("event_limit=", "event_speed=", "event_speed_moves=", "event_speed_fights=")


def with_limit(cfg, dylib):
    """`cfg` with EVENT_LIMIT, if it names no speed of units itself. Without it for a build that does not know it: RUNS.md shows what held."""
    if b"once they hold a turn" not in dylib:
        return "".join(line for line in cfg.splitlines(True) if line.strip() != EVENT_LIMIT)
    if any(line.strip().startswith(UNITS_SPEED) for line in cfg.splitlines()):
        return cfg
    return cfg.rstrip("\n") + f"\n{EVENT_LIMIT}\n"


class Player:
    def __init__(self, name):
        self.name = name
        self.offset = PLAYERS[name]
        self.home = BED / name
        self.support = self.home / "Library/Application Support"
        self.user = self.support / CIV / "Firaxis Games" / CIV
        self.logs = self.user / "Logs"
        self.bge = self.home / "bge"
        self.pidfile = self.home / "pid"
        self.menu = None  # Since when it is at the main menu.

    # --- files

    def setup(self):
        """Creates the home from the player's own settings, the first time only."""
        if not self.user.exists():
            (self.support / CIV).mkdir(parents=True, exist_ok=True)
            for sub in ("Firaxis Games", "Aspyr"):
                subprocess.run(["cp", "-cR", SUPPORT / CIV / sub, self.support / CIV], check=True)
            shutil.rmtree(self.logs, ignore_errors=True)
        (self.home / "Library/Preferences").mkdir(parents=True, exist_ok=True)
        (self.bge / "dylib").mkdir(parents=True, exist_ok=True)
        steam = self.support / "Steam"
        if not steam.is_symlink():
            steam.symlink_to(SUPPORT / "Steam")
        cfg = self.bge / "rollover_proxy.cfg"
        if not cfg.exists():
            shutil.copy(BGE / "rollover_proxy.cfg", cfg)

    def settings(self):
        """Before every start: the game rewrites these files when it exits."""
        options = self.user / "AppOptions.txt"
        text = options.read_text()
        for key, value in {"EnableTuner": 1, "FullScreen": 0, "RenderWidth": WINDOW[0], "RenderHeight": WINDOW[1],
                           "EnableAudio": 0, "EnableBugCollection": 0,
                           "SuppressInfoPopups": 1}.items():  # No timeline over the map after a load.
            text = re.sub(rf"(?m)^{key} .*$", f"{key} {value}", text)
        options.write_text(text)
        # No camera moves to fights and no animation of historic moments: nobody watches, and they cost time. The game has no setting for the natural
        # disaster screen (searched, journal/perf.md), so `bench` keeps its own way.
        options = self.user / "UserOptions.txt"
        text = options.read_text()
        for key in ("LookAtPlayerTurnCombat", "LookAtPlayerOffTurnCombat", "PlayHistoricMomentAnimation"):
            text = re.sub(rf"(?m)^{key} .*$", f"{key} 0", text)
        options.write_text(text)
        # Aspyr's preference wins over FullScreen, which the game then rewrites from it.
        prefs = self.support / CIV / "Aspyr/Data.json"
        data = json.loads(prefs.read_text())
        data.setdefault("Prefs", {})["ASL_DisplayFullScreen"] = False
        prefs.write_text(json.dumps(data, indent="\t"))

    def saves(self, kind):
        """Folder of the saves, `kind`: Single or Multi."""
        folder = self.support / CIV / CIV / "Saves" / kind
        folder.mkdir(parents=True, exist_ok=True)
        return folder

    # --- process

    def pid(self):
        """Pid of this player's game, None if it is not running (pids are reused: the name is checked)."""
        try:
            pid = int(self.pidfile.read_text())
        except (FileNotFoundError, ValueError):
            return None
        comm = subprocess.run(["ps", "-o", "comm=", "-p", str(pid)], capture_output=True, text=True).stdout
        return pid if comm.strip().endswith("Civ6_Exe_Child") else None

    def start(self, dylibs):
        if self.pid():
            return
        self.setup()
        self.settings()
        dylibs = str(dylibs).split(":")[self.name == "b" if ":" in str(dylibs) else 0]
        for lib in ("libBGE_Chargeur.dylib", "BGD_GameCore_XP2.dylib"):
            # A new file each time: macOS kills a process that maps a signed file rewritten in place.
            (self.bge / "dylib" / lib).unlink(missing_ok=True)
            shutil.copy(Path(dylibs) / lib, self.bge / "dylib" / lib)
        (self.bge / "dylib/source").write_text(build_name(dylibs))
        cfg = self.bge / "rollover_proxy.cfg"
        cfg.write_text(with_limit(cfg.read_text(), (Path(dylibs) / "libBGE_Chargeur.dylib").read_bytes()))
        shutil.copy(cfg, self.bge / "cfg_started")  # For RUNS.md: tools put the old cfg back before the run is written down.
        (self.bge / "RolloverProxy.log").unlink(missing_ok=True)
        (self.logs / "FiraxisLive.log").unlink(missing_ok=True)  # `ready` reads the one of this start.
        for f in (BEFORE, AWAY): (self.logs / f).unlink(missing_ok=True)
        env = dict(os.environ, HOME=str(self.home), CFFIXED_USER_HOME=str(self.home),
                   SteamAppId="289070", SteamGameId="289070",
                   BGE_DYLIBS=str(self.bge / "dylib"), CIV_IDLE_QUIT=str(IDLE_QUIT), CIV_TUNER_OFFSET=str(self.offset),
                   CIV_WINDOW={"a": "left", "b": "right"}.get(self.name, "middle"),
                   DYLD_INSERT_LIBRARIES=":".join(filter(None, [
                       str(self.bge / "dylib/libBGE_Chargeur.dylib"), str(BED / f"{SHIM}.dylib"), os.environ.get("CIV_INSERT"),
                       os.environ.get("CIV_PROFILE") and str(build("sampler", "sampler.c"))])))
        if (BED / "windows/bridge.json").exists():  # Its game is reached through the bridge.
            env["CIV_WINDOWS"] = json.loads((BED / "windows/bridge.json").read_text())["windows"]
        if own_bbg():
            env["CIV_BBG"] = str(own_bbg())
        else:
            env.pop("CIV_BBG", None)
        with open(self.home / "stdout.log", "wb") as out:
            # Own session: the game survives the shell or app that started it.
            # The argument overrides, for this process only, a macOS preference that ignores HOME: it is
            # shared with the player's own game, and would bring back full screen.
            p = subprocess.Popen([EXE, "-DisplayFullScreen", "0"], cwd=self.home, env=env, stdin=subprocess.DEVNULL,
                                 stdout=out, stderr=out, start_new_session=True)
        self.pidfile.write_text(str(p.pid))

    def dylibs(self):
        """The build it was started with, as in RUNS.md."""
        source = self.bge / "dylib/source"
        return source.read_text() if source.exists() else "?"

    def stop(self):
        pid = self.pid()
        if not pid:
            return
        try:  # SIGTERM only opens the "Exit to desktop" dialog.
            self.lua(None, "Events.UserConfirmedClose()", timeout=3)
        except (OSError, TunerError):
            pass
        if not wait(lambda: not self.pid(), 10):
            os.kill(pid, signal.SIGKILL)
            wait(lambda: not self.pid(), 5)

    # --- Lua

    def tuner(self, timeout=10):
        return Tuner(4318 + self.offset, timeout=timeout)

    def lua(self, state, code, timeout=10):
        """Runs code in a Lua state; None picks InGame, or MainMenu outside a game."""
        with self.tuner(timeout) as t:
            if state is None:
                state = "InGame" if "InGame" in t.states() else "MainMenu"
            return t.run(state, code, timeout)

    def ask(self, state, expression):
        """Value of a Lua expression as text, None while the game cannot answer."""
        try:
            out = self.lua(state, f"print(tostring({expression}))", timeout=5)
            return out[-1] if out else None
        except (OSError, TunerError):
            return None

    def turn(self):
        turn = self.ask("InGame", "Game.GetCurrentGameTurn()")
        return int(turn) if turn and turn.lstrip("-").isdigit() else None

    def ready(self):
        """At the main menu with the online services logged on: hosting before that hangs. Then the game asks 2K what the
        player owns, for half a second. A load in that time ends with "One or more Mods has not been purchased"."""
        if self.ask("MainMenu", "UI.IsInFrontEnd()" + ("" if OFFLINE else " and Network.IsInternetLobbyServiceAvailable()")) != "true":
            self.menu = None
            return False
        self.menu = self.menu or time.monotonic()
        log = self.logs / "FiraxisLive.log"
        return log.exists() and "OnGetGrantedEntitlements" in log.read_text(errors="replace") or time.monotonic() - self.menu > 5

    def shot(self):
        """Screenshot of the game's window, taken by the shim inside the game."""
        path = self.home / "shot.png"
        path.unlink(missing_ok=True)
        os.kill(self.pid(), signal.SIGUSR1)
        return need(wait(path.exists, 5, 0.1), f"{self.name}: screenshot") and path

    def status(self):
        pid = self.pid()
        if not pid:
            return "not running"
        turn = self.ask("InGame", "Game.GetCurrentGameTurn()")
        if turn:
            return f"pid {pid}, in game, turn {turn}"
        if self.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true":
            return f"pid {pid}, in the lobby"
        return f"pid {pid}, " + ("main menu" if self.ask("MainMenu", "1") else "loading")


class NetworkChanged(Exception):
    """The games of a LAN match keep sending to the address they started with. Without it they never hear of each other again (run 1227-190156)."""


NETWORK = None  # Address and interface of the match that runs.


def has_address(address):
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s: s.bind((address, 0))
        return True
    except OSError:
        return False


def network_check():
    """Raises NetworkChanged when this Mac no longer has the address at which b found the host."""
    global NETWORK
    if not NETWORK:
        log = B.logs / "net_connection_debug.log"
        found = re.findall(r"szPrivateAddress: ([\d.]+)", log.read_text(errors="replace")) if A.pid() and B.pid() and log.exists() else []
        if found and has_address(found[-1]):  # Else of an older run.
            name = re.search(rf"^(\w+):(?:(?!^\w).)*?inet {re.escape(found[-1])} ", subprocess.run(["ifconfig"], capture_output=True, text=True).stdout, re.M | re.S)
            NETWORK = found[-1], name[1] if name else "?"
    elif not has_address(NETWORK[0]):
        raise NetworkChanged(f"network changed: {NETWORK[1]} with {NETWORK[0]} is gone, repeat the run")


def net_tail(run):
    """For a turn that does not end: the last lines of the net logs of all games, printed and kept."""
    for p in ALL:
        log = p.logs / "net_message_debug.log"
        lines = log.read_text(errors="replace").split("\n")[-60:] if log.exists() else []
        (run / f"stuck.{p.name}.net.txt").write_text("\n".join(lines))
        print(f"{p.name}, net log:", *(line[:200] for line in lines[-7:] if line), sep="\n  ", flush=True)


def wait(condition, seconds, every=0.5):
    end, checked = time.monotonic() + seconds, 0
    while time.monotonic() < end:
        if time.monotonic() - checked > 3:
            network_check()
            checked = time.monotonic()
        value = condition()
        if value:
            return value
        time.sleep(every)
    return None


def need(value, what):
    if not value:
        for p in ALL:
            print(f"{p.name}: {p.status()}", file=sys.stderr)
        sys.exit(f"failed: {what}")
    return value


EVERY = [Player(n) for n in PLAYERS]
A, B = EVERY[:2]
C = Player(os.environ.get("CIV_BENCH", "c"))  # the game bench uses
ALL = [A, B]
if os.environ.get("CIV_SEATS"):  # Who plays in which seat, the host first; w is the game on the Windows machine (windows.py).
    import windows
    SEATS = {**{p.name: p for p in EVERY}, "w": windows.player(sys.modules[__name__])}
    ALL = [SEATS[n] for n in os.environ["CIV_SEATS"].split(",")]
    A, B = ALL[:2]


# The game writes its window mode to the player's own preferences: kept at start, put back at stop.
PREFERENCE = ("com.aspyr.civ6.steam", "DisplayFullScreen")
KEPT_PREFERENCE = BED / "player_fullscreen"


def keep_preference():
    if not KEPT_PREFERENCE.exists():
        r = subprocess.run(["defaults", "read", *PREFERENCE], capture_output=True, text=True)
        KEPT_PREFERENCE.write_text(r.stdout.strip())


def restore_preference():
    if KEPT_PREFERENCE.exists() and not any(p.pid() for p in EVERY):
        value = KEPT_PREFERENCE.read_text()
        if value in ("0", "1"):
            subprocess.run(["defaults", "write", *PREFERENCE, "-bool", "YES" if value == "1" else "NO"], check=True)
        KEPT_PREFERENCE.unlink()


def build_name(dylibs):
    """For RUNS.md: the folder, and the first line of its VERSION. Two baselines never look the same."""
    version = Path(dylibs) / "VERSION"
    name = str(dylibs).replace(str(BED / "builds"), "builds").replace(str(HOME), "~")
    return f"{name} ({version.read_text().splitlines()[0]})" if version.exists() else name


def own_bbg():
    """Folder with the files of BBG that differ from the installed one: builds/bbg-pr690, unless CIV_BBG names another.
    BBG as installed has a known cause of desyncs (camps drawn from numbers that are not synchronized), so CIV_BBG=none or a missing folder ends the run,
    unless CIV_CONTROL=1 says that this is wanted."""
    folder = os.environ.get("CIV_BBG", str(BED / "builds/bbg-pr690"))
    if folder != "none" and Path(folder).is_dir() and any(Path(folder).iterdir()): return Path(folder)
    if os.environ.get("CIV_CONTROL") == "1": return None
    sys.exit(f"BBG without its fix #690 (CIV_BBG={folder}{'' if folder == 'none' else ', which is missing or empty'}): known desyncs. CIV_CONTROL=1 as well if that is the purpose")


def build(name, source):
    """A library to inject, from its source in this folder."""
    lib, src = BED / f"{name}.dylib", HERE / source
    if not lib.exists() or lib.stat().st_mtime < src.stat().st_mtime:
        subprocess.run(["clang", "-dynamiclib", "-O2", "-Wall", "-fobjc-arc", "-framework", "Cocoa", "-framework", "ImageIO", "-liconv", "-arch", "arm64", "-arch", "x86_64",
                        "-o", f"{lib}.new", src], check=True)
        os.replace(f"{lib}.new", lib)  # Running games keep the old file.
    return lib


def build_shim():
    build(SHIM, "shim.m")


def steam():
    """The game exits at once unless Steam runs and is logged on. Uses the login Steam remembers. With CIV_OFFLINE=1 Steam only
    has to run, and is never opened."""
    if OFFLINE:
        if subprocess.run(["pgrep", "-xq", "steam_osx"]).returncode:
            sys.exit("failed: Steam does not run, and CIV_OFFLINE=1 does not start it")
        return
    def logged_on():
        if subprocess.run(["pgrep", "-xq", "steam_osx"]).returncode:
            return False
        log = SUPPORT / "Steam/logs/connection_log.txt"
        states = re.findall(r"(?m)^\[[^\]]*\] \[([^,\]]*),", log.read_text(errors="replace")[-20000:])
        return bool(states) and states[-1] == "Logged On"

    if not logged_on():
        print("starting Steam")
        subprocess.run(["open", "-g", "-a", "Steam"], check=True)
        if not wait(logged_on, 60, 1):
            sys.exit("failed: Steam is not logged on")


def menu(p, dylibs):
    """Waits for the main menu of a game just started; one that crashed or is not logged on gets a second start."""
    if not wait(lambda: p.ready() or not p.pid(), 60) or not p.pid():
        print(f"{p.name}: {'not logged on' if p.pid() else 'CRASHED while starting'}, starting it again", flush=True)
        p.stop()
        p.start(dylibs)
        need(wait(p.ready, 60), f"{p.name}: main menu, logged on")


def start(dylibs=BASELINE, players=None):
    BED.mkdir(parents=True, exist_ok=True)
    build_shim()
    steam()
    keep_preference()
    if not A.pid():
        global NETWORK
        NETWORK = None
    for p in players or ALL:
        if not p.pid():
            p.start(dylibs)
            time.sleep(STAGGER)
    for p in players or ALL:
        menu(p, dylibs)


def lobby(settings=""):
    host(A, settings)
    join()


def host(player, settings=""):
    """A new LAN match at Online speed. `settings`: more values of the game's configuration, `BARBS_SETTING=2,...`."""
    if OFFLINE:
        sys.exit("failed: a LAN match needs Steam's login, CIV_OFFLINE=1 is for single player")
    more = "".join(f"GameConfiguration.SetValue('{k}', {v})\n" for k, v in (s.split("=") for s in settings.split(",") if s))
    player.lua("MainMenu", f"""
        GameConfiguration.SetToDefaults(GameModeTypes.LAN)
        GameConfiguration.RegenerateSeeds()
        GameConfiguration.SetRuleSet('RULESET_EXPANSION_2')
        GameConfiguration.SetGameSpeedType(DB.MakeHash('GAMESPEED_ONLINE'))
        GameConfiguration.SetValue('GAME_NAME', '{GAME_NAME}')
        {more}
        Network.HostGame(ServerType.SERVER_TYPE_LAN)""")


def join():
    """The others (b, and d in a match of three) join the LAN game a is hosting."""
    need(wait(lambda: A.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 60), "a: hosting")
    name = A.ask("StagingRoom", "GameConfiguration.GetValue('GAME_NAME')")
    for p in ALL[1:]:
        find_and_join(name, p)
        need(wait(lambda: p.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 40), f"{p.name}: joining")
    print("\n".join(A.lua("StagingRoom", """
        for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
            local c = PlayerConfigurations[i]
            if c:GetSlotStatus() ~= SlotStatus.SS_CLOSED then
                print(i, c:GetPlayerName(), Network.IsPlayerConnected(i) and 'connected' or 'AI')
            end
        end""")))


def find_and_join(name, player=B, skip=0):
    """`skip`: entries of that name to pass over. On a LAN with a third computer a client shows the match too, and joining there never answers."""
    player.lua("Lobby", f"""
        if TB_update then Events.MultiplayerGameListUpdated.Remove(TB_update) end
        TB_joined, TB_seen = false, {{}}
        function TB_update(action, id)
            local game = Matchmaking.GetGameListEntry(id)
            if not TB_joined and game and game[1] and game[1].serverName == [==[{name}]==] and not TB_seen[id] then
                TB_seen[id] = true
                TB_seen.n = (TB_seen.n or 0) + 1
                if TB_seen.n > {skip} then
                    TB_joined = true
                    Network.JoinGame(game[1].serverID)
                end
            end
        end
        Events.MultiplayerGameListUpdated.Add(TB_update)
        Matchmaking.InitLobby(LobbyTypes.LOBBY_LAN)
        Matchmaking.RefreshGameList()""")


def launch(players=None):
    players = players or ALL
    for p in players:  # The lobby's own countdown for games it starts at once, instead of 10 s.
        # Only the first time: the lobby checks again when BGE sends the host's configuration, and a second launch at once
        # loads the match twice, which destroys the game while the interface still asks it (host crash, GameCore+0x83754).
        p.lua("StagingRoom", "local used = false function StartLaunchCountdown() StartCountdown(used and 'Launch' or 'Launch_Instant') used = true end")
    def on_the_map():
        # A change of the configuration, which BGE sends again when the host is ready, unreadies: ask again.
        for p in reversed(players):
            if p.ask("StagingRoom", "PlayerConfigurations[Network.GetLocalPlayerID()]:GetReady()") == "false":
                p.lua("StagingRoom", "SetLocalReady(true)")
        if all(p.ask("InGame", "Game.GetCurrentGameTurn()") for p in players):
            return True
        # After a change of seats the lobby may miss that everybody is ready, and then never starts: it is asked to look again.
        if time.monotonic() - began > 12 * (nudged[0] + 1):
            nudged[0] += 1
            for p in players:
                answer = p.ask("StagingRoom", """(function()
                    if ContextPtr:IsHidden() or IsLaunchCountdownActive() then return nil end
                    local me = PlayerConfigurations[Network.GetLocalPlayerID()]
                    CheckGameAutoStart()
                    return 'ready ' .. tostring(me:GetReady()) .. ', mods ready ' .. tostring(me:GetModReady()) .. ', countdown now ' .. tostring(IsLaunchCountdownActive())
                end)()""")
                if answer and answer != "nil":
                    print(f"{p.name}: the lobby did not start, asked again: {answer}", flush=True)
    began, nudged = time.monotonic(), [0]
    # The first load after a start of the rented PC takes about 3 minutes.
    need(wait(on_the_map, 300 if any(p.name == "w" for p in players) else 150, 1), "everybody on the map")
    speed = players[0].ask("InGame", "GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType")
    if speed and speed != "GAMESPEED_ONLINE":
        sys.exit(f"failed: the match runs at {speed}, not GAMESPEED_ONLINE")


def save(name, player=A):
    """Keeps the running match in the testbed's saves."""
    files = player.saves("Multi")
    file = files / "testbed.Civ6Save"
    file.unlink(missing_ok=True)
    player.lua("InGame", """Network.SaveGame({Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE,
        Type = SaveTypes.NETWORK_MULTIPLAYER, IsAutosave = false, IsQuicksave = false})""")
    # Written when its size no longer changes.
    size = lambda: file.stat().st_size if file.exists() else 0
    need(wait(lambda: size() and (time.sleep(0.5), size())[1] == size(), 20), f"{player.name}: save written")
    shutil.copy(file, BED / "saves" / f"{name}.Civ6Save")


def take_save(name, folder=None):
    """Copies a save into a game's folder; without one, only checks it. Refused if mods of it are not installed."""
    file = BED / "saves" / f"{name}.Civ6Save"
    lost = saves.missing(file)
    if lost and not os.environ.get("CIV_MISSING_MODS"):
        sys.exit(f"failed: {name} needs mods that are not installed: {', '.join(lost)}. It would play with wrong rules. "
                 "CIV_MISSING_MODS=1 loads it all the same")
    if folder:
        shutil.copy(file, folder / "testbed.Civ6Save")
    return lost


LOAD_MATCH = """
    Network.LoadGame({Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.NETWORK_MULTIPLAYER,
        IsAutosave = false, IsQuicksave = false, Directory = SaveDirectories.DEFAULT}, ServerType.SERVER_TYPE_LAN)"""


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
    print(f"{p.name}: seat {was} -> {here()}, wanted {seat}", flush=True)
    return here() == str(seat)


def resume(name, restart="none", dylibs=BASELINE):
    """Both games back in a saved match, through the lobby."""
    for p in ALL:
        if p.name in restart.replace("none", ""):
            p.stop()
        elif p.turn():
            p.lua("InGame", "Events.ExitToMainMenu()")
    start(dylibs)
    take_save(name, A.saves("Multi"))
    A.lua("MainMenu", LOAD_MATCH)
    join()
    if name.startswith(("pub_", "ai")):  # Cleaned with clean_save.py, or played by AIs alone: nobody is recognized. Seats 0, 1, 2.
        time.sleep(1)
        need(all([take_seat(p, seat) for seat, p in enumerate(ALL)]), "everybody on the own seat")
        time.sleep(2)
        A.lua("StagingRoom", LEFT_SEATS)
        time.sleep(1)
    launch()
    print("turn", need_turn())
    time.sleep(3)  # The end of the load drops the connection of the tuner once more.


def rejoin(restart="none", away=0, dylibs=BASELINE, alone=None):
    """b leaves the match a is playing, over the main menu or by a restart of its game, and joins it again.
    Meanwhile a plays `away` turns alone, with an AI in b's place, or does what `alone` does."""
    name = A.ask("InGame", "GameConfiguration.GetValue('GAME_NAME')")
    seat = B.ask("InGame", "Game.GetLocalPlayer()")  # Not always 1: in a save the host may have another.
    drawn, left, away_file = "", A.turn(), B.logs / AWAY
    was_away = away_file.read_text() if away_file.exists() else ""
    if restart == "b":
        B.stop()
        for f in (BEFORE, "RandCalls.csv"):  # The game empties it at its start.
            if (B.logs / f).exists(): drawn += (B.logs / f).read_text(errors="replace") + "\nrestart\n"
    else:
        B.lua("InGame", "Events.ExitToMainMenu()")
    start(dylibs, [B])
    if drawn: (B.logs / BEFORE).write_text(drawn)
    need(wait(lambda: A.ask("InGame", f"Network.IsPlayerConnected({seat})") == "false", 60), f"{A.name}: {B.name} has left")
    if alone: alone()
    for _ in range(int(away)):
        turn = A.turn()
        A.lua("InGame", (HERE / "bot.lua").read_text(), 30)
        time.sleep(1)
        A.lua("InGame", "UI.RequestAction(ActionTypes.ACTION_ENDTURN)")
        need(wait(lambda: (A.turn() or 0) > turn, 90), "a: next turn, alone")
    find_and_join(name)
    asked, tries = time.monotonic(), 0
    def on_the_map():
        nonlocal asked, tries
        if time.monotonic() - asked > 40 and B.ask("JoiningRoom", "not ContextPtr:IsHidden()") == "true":
            tries += 1
            print(f"{B.name}: no answer after 40 s, tries the next entry of the list", flush=True)
            B.lua("JoiningRoom", "Network.LeaveGame()")
            time.sleep(3)
            find_and_join(name, skip=tries % 2)
            asked = time.monotonic()
        if B.ask("StagingRoom", "not ContextPtr:IsHidden() and not PlayerConfigurations[Network.GetLocalPlayerID()]:GetReady()") == "true":
            B.lua("StagingRoom", "SetLocalReady(true)")
        return B.turn()
    need(wait(on_the_map, 150, 1), "b: back on the map")
    print("rejoined, turn", back := need_turn(), flush=True)
    away_file.write_text(was_away + "".join(f"{t}\n" for t in range(left or back, back + 1)))
    time.sleep(3)


def marked(lines):
    """Only what our own scripts print: a mod's prints go to the same connection."""
    return [line[1:] for text in lines for line in text.split("\n") if line.startswith("@")]


def both(f):
    with ThreadPoolExecutor() as pool:
        return list(pool.map(f, ALL))


LOCK = None


def quiet(players):
    """Waits until no other measured run is on, and keeps others out until this process ends.
    An idle game still uses 3 to 6 cores: those of others go to the background (efficiency cores), as some may be
    matches that must stay connected. They come out of it when their own run begins."""
    global LOCK
    own_bbg()  # Ends a run without the fix before it waits.
    if os.environ.get("CIV_BESIDE") == "1":
        for p in players:
            if p.pid(): subprocess.run(["taskpolicy", "-b", "-p", str(p.pid())], check=True)
        return  # Beside another run, for games whose times do not count (ai_game.py grow).
    if not LOCK:
        LOCK = open(BED / "measuring.lock", "a")
        fcntl.flock(LOCK, fcntl.LOCK_EX)
        LOCK.truncate(0)  # For watch: who has it.
        LOCK.write(f"{os.getpid()} {' '.join(sys.argv[1:])[:80]}")
        LOCK.flush()
    names = [p.name for p in players]
    for p in EVERY:
        if p.pid():
            subprocess.run(["taskpolicy", "-B" if p.name in names else "-b", "-p", str(p.pid())], check=True)


def loud():
    """Lets another measured run go first."""
    global LOCK
    if not LOCK: return
    LOCK.close()
    LOCK = None
    time.sleep(2)


def new_run(kind):
    run = BED / "runs" / f"{time.strftime('%m%d-%H%M%S')}-{kind}"
    run.mkdir(parents=True)
    return run


def reports_since(began):
    return [r for r in REPORTS.glob("Civ6_Exe*.ips") if r.stat().st_mtime > began]


def archive(run, players, began, dylibs):
    """Everything needed to look into a run after the games are gone."""
    for p in players:
        shutil.copytree(p.logs, run / p.name / "Logs", dirs_exist_ok=True)
        for f in (p.bge / "RolloverProxy.log", p.home / "stdout.log"):
            if f.exists():
                shutil.copy(f, run / p.name / f.name)
    for r in reports_since(began):
        shutil.copy(r, run)
    print("run:", run)
    if len(players) > 1:
        (run / "random").write_text(random_summary([run / p.name / "Logs" for p in players], RANDOM.get(run, (0,))[0]) + "\n")
        print((run / "random").read_text().strip(), flush=True)
    log_run(run, dylibs)


def log_run(run, dylibs):
    """One line per run in runs/RUNS.md, so that whoever goes on later sees what was tried and what came out."""
    git = lambda *a: subprocess.run(["git", "-C", HERE, *a], capture_output=True, text=True).stdout.strip()
    source = f"{git('branch', '--show-current')}@{git('rev-parse', '--short', 'HEAD')}{'+' if git('status', '--porcelain') else ''}"
    times = [float(line.split(",")[-1]) for line in (run / "turns.csv").read_text().split("\n")[1:] if line]
    mean = f"{sum(times) / len(times):.2f}" if times else ""
    others = " ".join(p.name for p in EVERY if p.pid() and not (run / p.name).exists())
    # Switches of BGE in the first game, if they are not the usual ones.
    cfgs = [(p.bge / "cfg_started").read_text().split() for p in EVERY if (run / p.name).exists() and (p.bge / "cfg_started").exists()]
    cfg = "".join(f" {line}" for line in cfgs[0] if line not in ("maj_auto=off", "job_queue=on")) if cfgs else ""
    note = os.environ.get("CIV_NOTE", "") + (f"; {(run / 'random').read_text().strip()}" if (run / "random").exists() else "")
    index = BED / "runs/RUNS.md"
    if not index.exists():
        index.write_text("One line per run, written by civ.py. `+`: with uncommitted changes. Others: games open beside it at the end.\n\n"
                         "| run | result | turns | mean s | load | others | harness | BGE | note |\n|---|---|---|---|---|---|---|---|---|\n")
    with open(index, "a") as f:
        f.write(f"| {run.name} | {(run / 'result').read_text().strip()} | {len(times)} | {mean} | {os.getloadavg()[0]:.0f} | {others} "
                f"| {source} | {dylibs}{cfg} | {own_bbg().name if own_bbg() else 'BBG as installed'}; {note} |\n")


# The World Congress is a part of the turn of its own, which waits for the vote of every human. The bots submit an empty one, as the game's own
# screen does when there is nothing to choose.
VOTE = """
    local now = Game.GetCurrentTurnSegment()
    if now == DB.MakeHash('TURNSEG_WORLDCONGRESS_1') or now == DB.MakeHash('TURNSEG_WORLDCONGRESS_2') then
        UI.RequestPlayerOperation(Game.GetLocalPlayer(), PlayerOperations.WORLD_CONGRESS_SUBMIT_TURN, {})
        UI.RequestAction(ActionTypes.ACTION_ENDTURN)
        print('@voted')
    end"""


# What still holds the turn of a player when it does not end: named, a dedication is chosen, and the turn ended by force, as Shift+Enter does.
# The bot answers only a few of the questions a large empire is asked.
UNBLOCK = """
    local me = Game.GetLocalPlayer()
    if me >= 0 and Players[me]:IsTurnActive() then
        local why = 'nothing'
        local first = NotificationManager.GetFirstEndTurnBlocking(me)
        for k, v in pairs(EndTurnBlockingTypes) do if v == first then why = k end end
        if why == 'ENDTURN_BLOCKING_COMMEMORATION_AVAILABLE' then
            local eras = Game.GetEras()
            local choices = eras:GetPlayerCommemorateChoices(me)
            for i = 1, math.min(#choices, eras:GetPlayerNumAllowedCommemorations(me)) do
                UI.RequestPlayerOperation(me, PlayerOperations.COMMEMORATE, {[PlayerOperations.PARAM_COMMEMORATION_TYPE] = choices[i]})
            end
        end
        UI.RequestAction(ActionTypes.ACTION_ENDTURN, {REASON = 'UserForced'})
        print('@held by ' .. why)
    end"""


# What the checksum `plots` of state.lua is made of, tile by tile.
PLOTS = """
    local rows = {'@local player ' .. tostring(Game.GetLocalPlayer())}
    for i = 0, Map.GetPlotCount() - 1 do
        local p = Map.GetPlotByIndex(i)
        rows[#rows + 1] = string.format('@plot %d,%d improvement %d feature %d owner %d resource %d', p:GetX(), p:GetY(), p:GetImprovementType(), p:GetFeatureType(), p:GetOwner(), p:GetResourceType())
    end
    print(table.concat(rows, '\\n'))"""


BEFORE = "RandCalls.before.csv"  # What a game drew before `rejoin` restarted it.
AWAY = "RandCalls.away"  # The turns a game missed at least in part, written by `rejoin`.


def draws(logs):
    """The synchronized random numbers a game drew, by turn. Only whole turns: not the last one, which goes on, nor the first one after a start of
    the game or a load, nor those in which it was away. An older turn than the line before means that an older save was loaded: only what follows counts."""
    text = "".join((logs / f).read_text(errors="replace") for f in (BEFORE, "RandCalls.csv") if (logs / f).exists())
    away = {int(t) for t in (logs / AWAY).read_text().split()} if (logs / AWAY).exists() else set()
    turns, partial, last = {}, set(), None
    for line in text.split("\n")[:-1]:  # The last one may be half written.
        row = tuple(x.strip() for x in line.split(","))
        if line == "restart":
            partial.add(last)
            last = None
        elif len(row) >= 6 and row[0].isdigit():
            turn = int(row[0])
            if turns and turn < max(turns): turns, partial, last = {}, set(), None
            if last is None: partial.add(turn)
            last = turn
            turns.setdefault(turn, []).append(row[1:])
    return {turn: rows for turn, rows in turns.items() if turn not in partial | away | {last}}


def random_differs(logs):
    """On which turns the games of a match drew different random numbers: the seed of most desyncs, turns before anybody sees one.
    `logs`: the folder Logs of each game. Answers the turns compared, and those that differ as (turn, draw from 1, number of the other game, draw of the first game, of
    the other one). The draw is None where one game drew more at the end of the turn."""
    games = [draws(x) for x in logs]
    compared, different = set(), {}
    for i, other in enumerate(games[1:], 1):
        for turn in sorted(set(games[0]) & set(other)):
            compared.add(turn)
            if games[0][turn] != other[turn] and turn not in different:
                k, x, y = next((k, a, b) for k, (a, b) in enumerate(zip_longest(games[0][turn], other[turn]), 1) if a != b)
                different[turn] = (turn, k, i, x, y)
    return sorted(compared), [different[t] for t in sorted(different)]


def random_line(found):
    turn, k, i, x, y = found
    show = lambda draw: f"{draw[4]} {draw[1]} of {draw[0]}" if draw else "nothing more"
    return f"RANDOM DIFFERS at turn {turn}, draw {k}: {show(x)} / {show(y)} (game {i + 1})"


def random_summary(logs, since=0):
    compared, different = random_differs(logs)
    compared, different = [t for t in compared if t >= since], [d for d in different if d[0] >= since]
    return f"random numbers differ on {len(different)} of {len(compared)} turns" + (f", first {different[0][0]}" if different else "")


def random_evidence(run, found, players):
    """What it takes to find the cause of a first difference, kept at once in <run>/random-differs: the draws around it, the logs of all games, and
    the autosaves of the turns around it (the game writes one a turn; those of older runs lie beside them)."""
    turn, k, i, *_ = found
    folder = run / "random-differs"
    folder.mkdir(exist_ok=True)
    text = [random_line(found)]
    for p in (players[0], players[i]):
        rows = draws(p.logs)[turn]
        text += ["", f"{p.name}: turn {turn}, {len(rows)} draws (number, range, value, seed, kind, label)"]
        text += [f"{'>' if n == k else ' '} {n}: {', '.join(row)}" for n, row in enumerate(rows, 1) if k - 15 <= n <= k + 10]
    (folder / "first.txt").write_text("\n".join(text) + "\n")
    for p in players:
        (folder / p.name).mkdir(exist_ok=True)
        saves = [p.saves("Multi") / f"auto/AutoSave_{t:04d}.Civ6Save" for t in (turn - 1, turn, turn + 1)]
        for f in [p.logs / x for x in (BEFORE, AWAY, "RandCalls.csv", "net_message_debug.log", "net_connection_debug.log")] + [f for f in saves if f.exists() and f.stat().st_mtime > run.stat().st_birthtime]:
            if f.exists(): shutil.copy2(f, folder / p.name)


RANDOM = {}  # Of each run: its first turn, and the first turn with different random numbers.


def random_check(run):
    """Reports the first turn with different random numbers once a run, keeps the evidence, and answers the turn (None: none yet).
    Turns before the run do not count: `play` may go on in games that have played before."""
    since, first = RANDOM.setdefault(run, (A.turn() or 0, None))
    if first is None:
        different = [d for d in random_differs([p.logs for p in ALL])[1] if d[0] >= since]
        if not different: return None
        first = different[0][0]
        RANDOM[run] = since, first
        print(random_line(different[0]), flush=True)
        random_evidence(run, different[0], ALL)
    return first


# The units that are on no tile, as the rules know them: dead or used ones about to go, travelling spies.
GONE = """
    local rows = {'@units off the map'}
    for id = 0, 63 do
        if Players[id] and Players[id]:IsAlive() then
            for _, u in Players[id]:GetUnits():Members() do
                if u:GetX() < 0 then rows[#rows + 1] = string.format('@unit %d id %d type %d damage %d', id, u:GetID(), u:GetType(), u:GetDamage()) end
            end
        end
    end
    print(table.concat(rows, '\\n'))"""


def compare(run, state):
    """The lines of state.lua that differ between the games of a match. If any do, the states and all tiles are kept in the run.
    Tiles count as the rules know them: the interface of an eliminated player may show a tile as it was (a harvested resource, runs 1227-112323 and -112613)."""
    ask = lambda code, where="InGame": both(lambda p: marked(p.lua(where, code, 30)))
    random_check(run)
    differ = lambda answers: sorted({line for x in answers for line in set(x) ^ set(answers[0])})
    different = differ(states := ask(state))
    late = time.monotonic()  # One game may still be playing the turn of an AI: seen 3 s behind while other games used the cores (run 1227-122113).
    while different and time.monotonic() - late < 20 and not all(line.startswith("plots ") or "at -9999,-9999 " in line for line in different):
        time.sleep(3)
        different = differ(states := ask(state))
        if not different: print(f"the games agree only after {time.monotonic() - late:.0f} s: one was behind", flush=True)
    gone, listed = lambda line: "at -9999,-9999 " in line, lambda lines: [line for line in lines if not gone(line)]
    if any(map(gone, different)):  # Units that are gone, still in the list of the interface (after a load, run 1227-190156).
        units = ask(GONE, "GameCore_Tuner")
        if not differ(units):
            print(f"only the interface of a game still lists {sum(map(gone, different))} units that are gone, the rules agree", flush=True)
            different = listed(different)
        else: print("units off the map, as the rules know them:", *differ(units)[:20], sep="\n  ", flush=True)
    if not different: return []
    began, shown = time.monotonic(), None
    while all(line.startswith("plots ") for line in different):
        tiles = [x[1:] for x in ask(PLOTS, "GameCore_Tuner")]  # Without the line about the local player.
        shown = shown or [x[1:] for x in ask(PLOTS)]
        late = time.monotonic() - began
        if not differ(tiles):
            print(f"only the interface differs, the rules agree after {late:.0f} s more:", *differ(shown)[:6], sep="\n  ", flush=True)
            return []
        if late > 12:
            print("tiles differ:", *differ(tiles)[:20], sep="\n  ", flush=True)
            for p, x in zip(ALL, tiles): (run / f"{p.name}.plots").write_text("\n".join(x))
            break
        time.sleep(2)
        again = differ(states := ask(state))
        different = listed(again) or different
    for p, x in zip(ALL, states): (run / f"{p.name}.state").write_text("\n".join(x))
    return different


def play(turns=10, seed=1):
    """Both games play `turns` turns with bot.lua. Stops at the first desync, different random number or lost game."""
    quiet(ALL)
    began, run = time.time(), new_run("play")
    bot, state = ((HERE / f).read_text() for f in ("bot.lua", "state.lua"))
    result = "ok"
    try:
        with open(run / "turns.csv", "w") as csv:
            csv.write("turn,rollover_s\n")
            # Just after a load the game may drop the connection: asked until it answers.
            seeded = f"(function() TB_seed = {int(seed)} return 1 end)()"
            need(wait(lambda: all(both(lambda p: p.ask("InGame", seeded))), 30), "Lua in both games")
            for _ in range(int(turns)):
                turn = need_turn()
                different = compare(run, state)
                if different:
                    print("\n".join(different[:20]))
                    result = f"DESYNC at turn {turn}, {len(different)} lines differ" + (f"; RANDOM DIFFERS at turn {random_check(run)}" if random_check(run) else "")
                    break
                if random_check(run):  # Before anything else shows it.
                    result = f"RANDOM DIFFERS at turn {random_check(run)}"
                    break
                a = marked(A.lua("InGame", state, 30))  # To compare two runs with different builds.
                print("state", turn, hashlib.sha256("\n".join(a).encode()).hexdigest()[:12], flush=True)
                # The number of the turn comes before the turn of the player: orders given then reach no unit (seen in late matches).
                wait(lambda: all(both(lambda p: p.ask("InGame", "Players[Game.GetLocalPlayer()]:IsTurnActive()") == "true")), 15)
                orders = both(lambda p: marked(p.lua("InGame", bot, 30)))
                time.sleep(1)  # Orders travel and are carried out before the turn ends.
                t0 = time.monotonic()
                both(lambda p: p.lua("InGame", "UI.RequestAction(ActionTypes.ACTION_ENDTURN)"))
                over = lambda: all((p.turn() or 0) > turn for p in ALL) or not all(p.pid() for p in ALL)
                for _ in range(10):  # Asked only when a turn takes long, for a normal one to be timed undisturbed.
                    if wait(over, 5, 0.1): break
                    if any(both(lambda p: marked(p.lua("InGame", VOTE)))): print(f"turn {turn}: voted in the World Congress", flush=True)
                    held = both(lambda p: marked(p.lua("InGame", UNBLOCK)))
                    if any(held): print(f"turn {turn}: {held}", flush=True)
                if not wait(over, 40, 0.1) \
                        or not all(p.pid() for p in ALL):
                    result = f"STUCK at turn {turn}" if all(p.pid() for p in ALL) else f"LOST a game at turn {turn}"
                    net_tail(run)
                    for p in ALL:  # What it shows.
                        try:
                            if p.pid(): shutil.copy(p.shot(), run / f"stuck_{p.name}.png")
                        except (SystemExit, OSError) as e: print("no picture:", e)
                    time.sleep(5)  # The crash report is written after the process ends.
                    break
                took = time.monotonic() - t0
                csv.write(f"{turn},{took:.2f}\n")
                csv.flush()
                print(f"turn {turn} -> {took:.1f} s", *(" | ".join(o) for o in orders), sep="\n  ", flush=True)
    except NetworkChanged as e:
        result = f"NETWORK: {e}"
    except (OSError, TunerError) as e:
        result = f"LOST a game: {e!r}"
        time.sleep(5)  # The crash report is written after the process ends.
    if reports_since(began):
        result = f"CRASH, {result}"
    (run / "result").write_text(result + "\n")
    print("result:", result)
    archive(run, ALL, began, ":".join(dict.fromkeys(p.dylibs() for p in ALL)))
    return result


def need_turn():
    turns = wait(lambda: (lambda t: t if t[0] and len(set(t)) == 1 else None)([p.turn() for p in ALL]), 60)
    if not turns:
        raise TunerError("the games do not agree on the turn")
    return turns[0]


def load(save, player="c"):
    """Loads `saves/<save>.Civ6Save` of the testbed folder as a single player game, on a freshly started game."""
    p = Player(player)
    take_save(save, p.saves("Single"))
    p.lua("MainMenu", """
        local g = {Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.SINGLE_PLAYER, IsAutosave = false,
                   IsQuicksave = false, Directory = SaveDirectories.DEFAULT}
        Network.LoadGame(g, ServerType.SERVER_TYPE_NONE)""")
    need(wait(p.turn, 60, 1), f"{player}: in game")
    if not os.environ.get("CIV_EARLY_CLICK"):  # As a player: the button comes once the game is ready. Clicked away earlier, the next load in this game crashes it.
        began = time.time()
        need(wait(lambda: p.ask("LoadScreen", "Controls.ActivateButton:IsHidden()") == "false", 60, 0.2), f"{player}: the button of the load screen")
        print(f"{player}: button of the load screen after {time.time() - began:.1f} s", flush=True)
    p.lua("LoadScreen", "OnActivateButtonClicked()")


def save_profile(run, marks):
    """Stops the sampler of a bench and keeps what it wrote, for turnprofile.py."""
    written = C.home / "profile.bin"
    written.unlink(missing_ok=True)
    os.kill(C.pid(), signal.SIGUSR2)
    if wait(written.exists, 30):
        shutil.move(written, run / "profile.bin")
        (run / "turns.txt").write_text("\n".join(marks) + "\n")


def look(run):
    """What the bench game is doing although it does not go on, kept in `run` before it is closed."""
    pid = C.pid()
    if not pid:
        return
    try:
        subprocess.run(["sample", str(pid), "2", "-file", str(run / "stuck.sample")], capture_output=True, timeout=30)
        C.shot()
        shutil.copy(C.home / "shot.png", run / "stuck.png")
    except (OSError, TunerError, subprocess.SubprocessError) as e:
        print("look:", repr(e))


# The game's NotificationPanel.lua clears its list while it walks through it, so a stack of notifications keeps an entry. When autoplay ends, the
# panel destroys its controls and then sets a callback on that dead one: an endless loop in the game, or a crash from the damaged heap
# (journal/perf.md). Clearing until nothing is left avoids it. The counters show whether it would have happened.
CLEAR_NOTIFICATIONS = """
    if not TestbedClear then
        TestbedClear, TestbedLeft, TestbedRefreshed = ClearNotifications, 0, 0
        local release, again = ReleaseNotificationEntry, false
        function ReleaseNotificationEntry(...)
            if again then TestbedLeft = TestbedLeft + 1 end
            return release(...)
        end
        function ClearNotifications()
            TestbedClear()
            again = true
            for i = 1, 20 do
                local before = TestbedLeft
                TestbedClear()
                if TestbedLeft == before then break end
            end
            again = false
        end
        Events.NotificationRefreshRequested.Add(function() TestbedRefreshed = TestbedRefreshed + 1 end)
    end"""


# Full screen scenes with a camera flight. The game has no setting for them, unlike for historic moments (see `settings`): their events are cut off.
SCREENS = {"WonderBuiltPopup": ("WonderCompleted", "OnWonderCompleted"), "NaturalWonderPopup": ("NaturalWonderRevealed", "OnNaturalWonderRevealed"),
           "EraCompletePopup": ("LocalPlayerTurnBegin", "OnCheckGameEraChanged"), "ProjectBuiltPopup": ("CityProjectCompletedNarrative", "OnProjectComplete"),
           "RockBandMoviePopup": ("PostTourismBomb", "OnRockBandConcert"),
           "EspionagePopup": ("SpyMissionCompleted", "OnSpyMissionCompleted")}


def no_screens(p):
    """Nothing opens over the map: disasters, wonders, eras, projects, rock bands, leaders who want to talk."""
    # In single player the natural disaster screen holds the game until somebody closes it.
    p.lua("NaturalDisasterPopup", """
        if UI.GetInterfaceMode() == InterfaceModeTypes.CINEMATIC then Close() end
        function ShowRandomEvent() end""")
    # Leaders who want to talk hold the turn of a human until somebody answers. Without this capability the game closes the talk itself.
    p.lua("DiplomacyActionView", """
        if not TestbedCapability then
            TestbedCapability = HasCapability
            function HasCapability(name) return name ~= "CAPABILITY_DIPLOMACY" and TestbedCapability(name) end
        end""")
    for state, (event, handler) in SCREENS.items():
        if p.ask(state, f"(function() if not {handler} then return 'no' end Events.{event}.Remove({handler}) return 'cut' end)()") != "cut":
            print(f"screens: {state} not cut off", flush=True)


def timed_turns(turns, run, times):
    """The turns of a bench: adds the seconds of each to `times`, returns "ok" or why it ended."""
    turn = first = C.first = C.turn()
    no_screens(C)
    if os.environ.get("CIV_GAME_NOTIFICATIONS") == "1":  # The game's own clearing, to see its hang or crash and a fix for it.
        print("notifications: cleared by the game, without the testbed's workaround", flush=True)
    else:
        C.lua("NotificationPanel", CLEAR_NOTIFICATIONS)
    C.lua("InGame", f"""
        local me = Game.GetLocalPlayer()
        AutoplayManager.SetTurns({turns + 1}) AutoplayManager.SetReturnAsPlayer(me)
        AutoplayManager.SetObserveAsPlayer(me) AutoplayManager.SetActive(true)""")
    # The first change of turn also holds the switch to autoplay: not counted.
    t0, marks = None, []
    while turn < first + turns + 1:
        now = wait(lambda: (lambda t: t if t and t > turn else None if C.pid() else -1)(C.turn()), TURN_LIMIT, 0.05)
        if not now or now < 0:
            return f"STUCK at turn {turn}" if C.pid() else f"LOST the game at turn {turn}"
        t = time.monotonic()
        if t0:
            times.append(t - t0)
            print(f"turn {turn}: {t - t0:.2f} s", flush=True)
        if not t0 and os.environ.get("CIV_PROFILE"):
            os.kill(C.pid(), signal.SIGUSR2)
        t0, turn = t, now
        marks.append(f"{turn} {t:.4f}")
    if marks and os.environ.get("CIV_PROFILE") and C.pid():
        save_profile(run, marks)
    return "ok"


def bench(save, turns=5, dylibs=BASELINE):
    """Times `turns` turns played by the game's AI (autoplay) from a save, in a new single player game. Whatever goes wrong:
    result, logs and crash reports are kept. Exit code 1 unless the turns were played and the state was read, without a crash."""
    lost, turns = take_save(save), int(turns)
    quiet([C])
    began, run = time.time(), new_run(f"bench-{save}")
    times, state, step = [], None, "LOAD FAILED"  # Only this may be tried again: ab.sh looks for it.
    try:
        C.stop()
        build_shim(), steam(), keep_preference()
        C.start(dylibs)
        menu(C, dylibs)
        load(save, C.name)
        time.sleep(3)
        step = "FAILED while playing"
        result = timed_turns(turns, run, times)
        if result == "ok":  # Two builds that play the same turns must end in the same state.
            step = f"NO STATE after {len(times)} turns"
            # At one moment only: autoplay is over and the human player has the turn. Before, one of two equal games said turn 78, the other 79.
            if not wait(lambda: not C.pid() or C.ask("InGame", "not AutoplayManager.IsActive() and Game.GetCurrentGameTurn() > "
                                                     f"{C.first + turns + 1} and Players[Game.GetLocalPlayer()]:IsTurnActive()") == "true", 20):
                print("state: read although the human player does not have the turn")
            state = marked(C.lua("InGame", (HERE / "state.lua").read_text(), 30))
            if os.environ.get("CIV_GAME_NOTIFICATIONS") != "1":
                print("notifications: list left over", C.ask("NotificationPanel", "TestbedLeft"), "times, panel destroyed",
                      C.ask("NotificationPanel", "TestbedRefreshed"), "times")
    except (OSError, TunerError) as e:
        result = f"{step}, the game {'did not answer' if C.pid() else 'was gone'}: {e!r}"
    print(f"bench: {result} at {time.strftime('%T')}", flush=True)
    if state:
        (run / "c.state").write_text("\n".join(state) + "\n")
        print("state:", hashlib.sha256("\n".join(state).encode()).hexdigest()[:12])
    elif result == "ok":
        result = "NO STATE, empty answer"
    if result != "ok":
        look(run)
    C.stop()  # Left open, it would slow down every other run.
    # A crash may come only at the end, and macOS writes the report after the process is gone.
    if wait(lambda: reports_since(began), 3 if result == "ok" else 15):
        result = f"CRASH, {result}"
    good = result == "ok"
    if lost:
        result += f", missing mods ({len(lost)})"
    (run / "turns.csv").write_text("\n".join(["rollover_s"] + [f"{t:.2f}" for t in times]) + "\n")
    (run / "result").write_text(result + "\n")
    print(f"result: {result}, {len(times)} turns, mean {sum(times) / max(len(times), 1):.2f} s, total {sum(times):.1f} s")
    archive(run, [C], began, C.dylibs())
    if not good:
        sys.exit(1)


def grow(name, until=250, every=25, load_from=None, dylibs=BASELINE):
    """Game e hosts a LAN match alone and lets the AI play every civilization, up to turn `until`. Keeps a save
    `<name>_t<turn>` every `every` turns, for bench and for resume. `load_from`: goes on from such a save."""
    p, until, every = Player("e"), int(until), int(every)
    quiet([p])
    p.stop()
    build_shim(), steam(), keep_preference()
    p.start(dylibs)
    menu(p, dylibs)
    if load_from:
        take_save(load_from, p.saves("Multi"))
        p.lua("MainMenu", LOAD_MATCH)
    else:
        host(p)
    need(wait(lambda: p.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 60), "e: hosting")
    launch([p])
    p.lua("LoadScreen", "if not ContextPtr:IsHidden() then OnActivateButtonClicked() end")
    while (turn := need(wait(p.turn, 60), f"{p.name}: an answer")) < until:  # Slow just after it was frozen.
        turns = min(every - turn % every, until - turn)
        t0 = time.monotonic()
        p.lua("InGame", f"""
            local me = Game.GetLocalPlayer()
            AutoplayManager.SetTurns({turns}) AutoplayManager.SetReturnAsPlayer(me)
            AutoplayManager.SetObserveAsPlayer(me) AutoplayManager.SetActive(true)""")
        time.sleep(2)
        if not wait(lambda: not p.pid() or p.ask("InGame", "AutoplayManager.IsActive()") == "false", 60 * turns, 1) or not p.pid():
            sys.exit(f"failed: autoplay stopped after turn {turn}")
        now = need(wait(p.turn, 60), f"{p.name}: an answer")
        print(f"turn {now}: {(time.monotonic() - t0) / max(now - turn, 1):.2f} s a turn", flush=True)
        if now == turn:
            sys.exit("failed: autoplay does not advance")
        save(f"{name}_t{now}", p)
        # Others first, with this game frozen: it has no other player who would notice.
        os.kill(p.pid(), signal.SIGSTOP)
        try:
            loud()
            quiet([p])
        finally:
            os.kill(p.pid(), signal.SIGCONT)
    p.stop()


def reload_test(name, restart="b", turns=5, runs=3, dylibs=BASELINE):
    """Resumes a saved match and plays it on, `runs` times: which history of the two games desyncs?
    The first run starts both games afresh: it is a control, and gives a game that is not restarted its history."""
    quiet(ALL)  # Before the games start: waiting with two idle ones would spoil the times of others.
    results = []
    try:
        for i in range(int(runs) + 1):
            who = restart if i else "ab"
            resume(name, who, dylibs)
            results.append(f"restarted {who}: {play(turns, i + 1)}")
    finally:
        for p in ALL:  # Also after a failure: an idle game uses 5 to 6 cores.
            p.stop()
        restore_preference()
        print("\n".join(results))


def new_save(name, turns=2, settings="", dylibs=BASELINE):
    """A new match, played `turns` turns and kept as `saves/<name>.Civ6Save`."""
    quiet(ALL)
    try:
        start(dylibs)
        lobby(settings)
        launch()
        time.sleep(3)
        print("speed:", A.ask("InGame", "GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType"))
        if play(turns) == "ok":
            save(name)
    finally:
        for p in ALL:
            p.stop()
        restore_preference()


def rejoin_test(name, restart="none", before=1, away=0, after=4, runs=3, dylibs=BASELINE):
    """Plays a saved match `before` turns, lets b leave and join again after `away` turns, and plays `after` more.
    Both games start afresh. A desync is followed by a reload of everyone, without restarts: does that heal it?"""
    quiet(ALL)
    results = []
    try:
        for i in range(int(runs)):
            for p in ALL:  # Restarted by resume; stopped first so that no number of an earlier run is left.
                p.stop()
            resume(name, "ab", dylibs)
            result = play(before, i + 1)
            if result == "ok":
                rejoin(restart, away, dylibs)
                result = play(after, i + 1)
                if result.startswith("DESYNC"):
                    save("rejoin_test")
                    resume("rejoin_test", "none", dylibs)
                    result += f"; everybody reloaded: {play(after, i + 1)}"
            else:
                result = f"before the rejoin: {result}"
            results.append(f"rejoined, restarted {restart}, away {away} turns: {result}")
            print(results[-1], flush=True)
    finally:
        for p in ALL:
            p.stop()
        restore_preference()
        print("\n".join(results))


def status():
    for p in EVERY:
        print(f"{p.name}: {p.status()}")
    first = min((p.pidfile.stat().st_mtime for p in EVERY if p.pidfile.exists()), default=time.time())
    for r in REPORTS.glob("Civ6_Exe*.ips"):
        if r.stat().st_mtime > first:
            print("crash report:", r)


def main(argv):
    command, args = (argv or ["status"])[0], argv[1:]
    if command == "lua":
        player, state, code = args
        print("\n".join(Player(player).lua(state, code, timeout=30)))
    elif command == "shot":
        for name in args or [p.name for p in EVERY if p.pid()]:
            print(Player(name).shot())
    elif command == "stop":
        with ThreadPoolExecutor() as pool:
            list(pool.map(Player.stop, [Player(n) for n in args] or EVERY))
        restore_preference()
        status()
    elif command in ("start", "lobby", "launch", "play", "grow", "save", "resume", "reload_test", "rejoin", "rejoin_test", "new_save", "load", "bench", "status"):
        began = time.monotonic()
        globals()[command](*args)
        if command != "status":
            print(f"{command}: done in {time.monotonic() - began:.0f} s")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
