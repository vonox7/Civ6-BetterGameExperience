#!/usr/bin/env python3
"""Runs two Civilization VI on this Mac, each in its own home folder, and drives them through Lua.

    python3 civ.py start            both games, windowed, up to the main menu
    python3 civ.py lobby            a hosts a LAN game, b joins it
    python3 civ.py launch           both ready up; waits until both are on the map
    python3 civ.py status           processes, Lua state, turn, new crash reports
    python3 civ.py lua a InGame 'print(Game.GetCurrentGameTurn())'
    python3 civ.py shot [a|b]       screenshots of the windows
    python3 civ.py stop

The player's own saves, options and logs are only read, once, by `setup`. See README.md.
"""
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from tuner import Tuner, TunerError

HERE = Path(__file__).resolve().parent
HOME = Path.home()
SUPPORT = HOME / "Library/Application Support"
CIV = "Sid Meier's Civilization VI"
EXE = SUPPORT / "Steam/steamapps/common" / CIV / "Civ6.app/Contents/MacOS/Civ6_Exe_Child"
BGE = SUPPORT / "BetterGameExperience"
BED = BGE / "testbed"
REPORTS = HOME / "Library/Logs/DiagnosticReports"
PLAYERS = {"a": 0, "b": 10}  # name -> offset of its tuner port
WINDOW = (1024, 768)
GAME_NAME = "bge-testbed"
# Both games log on to the same 2K account. At the same moment, one is refused (error 531 in
# FiraxisLive.log), and HostGame then never completes, even on a LAN.
STAGGER = 5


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
                           "EnableAudio": 0, "EnableBugCollection": 0}.items():
            text = re.sub(rf"(?m)^{key} .*$", f"{key} {value}", text)
        options.write_text(text)
        # Aspyr's preference wins over FullScreen, which the game then rewrites from it.
        prefs = self.support / CIV / "Aspyr/Data.json"
        data = json.loads(prefs.read_text())
        data.setdefault("Prefs", {})["ASL_DisplayFullScreen"] = False
        prefs.write_text(json.dumps(data, indent="\t"))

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
        for lib in ("libBGE_Chargeur.dylib", "BGD_GameCore_XP2.dylib"):
            shutil.copy(Path(dylibs) / lib, self.bge / "dylib" / lib)
        (self.bge / "RolloverProxy.log").unlink(missing_ok=True)
        env = dict(os.environ, HOME=str(self.home), CFFIXED_USER_HOME=str(self.home),
                   SteamAppId="289070", SteamGameId="289070",
                   BGE_DYLIBS=str(self.bge / "dylib"), CIV_TUNER_OFFSET=str(self.offset),
                   CIV_WINDOW="right" if self.offset else "left",
                   DYLD_INSERT_LIBRARIES=f"{self.bge / 'dylib/libBGE_Chargeur.dylib'}:{BED / 'shim.dylib'}")
        with open(self.home / "stdout.log", "wb") as out:
            # Own session: the game survives the shell or app that started it.
            # The argument overrides, for this process only, a macOS preference that ignores HOME: it is
            # shared with the player's own game, and would bring back full screen.
            p = subprocess.Popen([EXE, "-DisplayFullScreen", "0"], cwd=self.home, env=env, stdin=subprocess.DEVNULL,
                                 stdout=out, stderr=out, start_new_session=True)
        self.pidfile.write_text(str(p.pid))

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

    def ready(self):
        """At the main menu with the online services logged on: hosting before that hangs."""
        return self.ask("MainMenu", "UI.IsInFrontEnd() and Network.IsInternetLobbyServiceAvailable()") == "true"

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


def wait(condition, seconds, every=0.5):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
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


ALL = [Player(n) for n in PLAYERS]
A, B = ALL


# The game writes its window mode to the player's own preferences: kept at start, put back at stop.
PREFERENCE = ("com.aspyr.civ6.steam", "DisplayFullScreen")
KEPT_PREFERENCE = BED / "player_fullscreen"


def keep_preference():
    if not KEPT_PREFERENCE.exists():
        r = subprocess.run(["defaults", "read", *PREFERENCE], capture_output=True, text=True)
        KEPT_PREFERENCE.write_text(r.stdout.strip())


def restore_preference():
    if KEPT_PREFERENCE.exists() and not any(p.pid() for p in ALL):
        value = KEPT_PREFERENCE.read_text()
        if value in ("0", "1"):
            subprocess.run(["defaults", "write", *PREFERENCE, "-bool", "YES" if value == "1" else "NO"], check=True)
        KEPT_PREFERENCE.unlink()


def build_shim():
    lib, src = BED / "shim.dylib", HERE / "shim.m"
    if not lib.exists() or lib.stat().st_mtime < src.stat().st_mtime:
        subprocess.run(["clang", "-dynamiclib", "-O2", "-Wall", "-fobjc-arc", "-framework", "Cocoa", "-framework", "ImageIO", "-arch", "arm64", "-arch", "x86_64",
                        "-o", lib, src], check=True)


def steam():
    """The game exits at once unless Steam runs and is logged on. Uses the login Steam remembers."""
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


def start(dylibs=BGE / "dylib"):
    BED.mkdir(parents=True, exist_ok=True)
    build_shim()
    steam()
    keep_preference()
    for p in ALL:
        if not p.pid():
            p.start(dylibs)
            time.sleep(STAGGER)
    for p in ALL:
        if not wait(p.ready, 60):
            print(f"{p.name}: not logged on, restarting it")
            p.stop()
            p.start(dylibs)
            need(wait(p.ready, 60), f"{p.name}: main menu, logged on")


def lobby():
    A.lua("MainMenu", f"""
        GameConfiguration.SetToDefaults(GameModeTypes.LAN)
        GameConfiguration.RegenerateSeeds()
        GameConfiguration.SetRuleSet('RULESET_EXPANSION_2')
        GameConfiguration.SetValue('GAME_NAME', '{GAME_NAME}')
        Network.HostGame(ServerType.SERVER_TYPE_LAN)""")
    need(wait(lambda: A.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 40), "a: hosting")
    B.lua("Lobby", f"""
        if TB_update then Events.MultiplayerGameListUpdated.Remove(TB_update) end
        TB_joined = false
        function TB_update(action, id)
            local game = Matchmaking.GetGameListEntry(id)
            if not TB_joined and game and game[1] and game[1].serverName == '{GAME_NAME}' then
                TB_joined = true
                Network.JoinGame(game[1].serverID)
            end
        end
        Events.MultiplayerGameListUpdated.Add(TB_update)
        Matchmaking.InitLobby(LobbyTypes.LOBBY_LAN)
        Matchmaking.RefreshGameList()""")
    need(wait(lambda: B.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 40), "b: joining")
    print("\n".join(A.lua("StagingRoom", """
        for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
            local c = PlayerConfigurations[i]
            if c:GetSlotStatus() ~= SlotStatus.SS_CLOSED then
                print(i, c:GetPlayerName(), Network.IsPlayerConnected(i) and 'connected' or 'AI')
            end
        end""")))


def launch():
    def on_the_map():
        # A change of the configuration, which BGE sends again when the host is ready, unreadies: ask again.
        for p in (B, A):
            if p.ask("StagingRoom", "PlayerConfigurations[Network.GetLocalPlayerID()]:GetReady()") == "false":
                p.lua("StagingRoom", "SetLocalReady(true)")
        return all(p.ask("InGame", "Game.GetCurrentGameTurn()") for p in ALL)
    need(wait(on_the_map, 150, 1), "both on the map")


def status():
    for p in ALL:
        print(f"{p.name}: {p.status()}")
    first = min((p.pidfile.stat().st_mtime for p in ALL if p.pidfile.exists()), default=time.time())
    for r in REPORTS.glob("Civ6_Exe*.ips"):
        if r.stat().st_mtime > first:
            print("crash report:", r)


def main(argv):
    command, args = (argv or ["status"])[0], argv[1:]
    if command == "lua":
        player, state, code = args
        print("\n".join(Player(player).lua(state, code, timeout=30)))
    elif command == "shot":
        for name in args or PLAYERS:
            print(Player(name).shot())
    elif command == "stop":
        with ThreadPoolExecutor() as pool:
            list(pool.map(Player.stop, ALL))
        restore_preference()
        status()
    elif command in ("start", "lobby", "launch", "status"):
        began = time.monotonic()
        globals()[command](*args)
        if command != "status":
            print(f"{command}: done in {time.monotonic() - began:.0f} s")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
