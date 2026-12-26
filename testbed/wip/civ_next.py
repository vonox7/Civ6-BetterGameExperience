# UNFINISHED and older than ../civ.py: take ideas from it, do not copy it over. See journal/harness.md, "Now".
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
    python3 civ.py play 10 [seed]   both play 10 turns (bot.lua); every turn, compares the state of the two games
    python3 civ.py bench <save> 5 [dylib dir]   a third game, c (CIV_BENCH=d: a fourth): times 5 AI turns from saves/<save>.Civ6Save
    python3 civ.py grow <name> 250 5   a new game e where AIs play every civilization and nobody can win; keeps <name>_t5,
                                    _t10... for bench and resume, <name>.txt says what it is. A save as 4th argument: goes on from it
    python3 civ.py load <save> [c]  loads a save in a game at the main menu
    python3 civ.py status           processes, Lua state, turn, new crash reports
    python3 civ.py lua a InGame 'print(Game.GetCurrentGameTurn())'
    python3 civ.py shot [a|b|c|d]     screenshots of the windows
    python3 civ.py stop [a|b|c|d]     all of them without a name

Without a dylib folder, games run the shared build in builds/baseline (its VERSION file says what is in it).
CIV_MISSING_MODS=1 loads a save although mods of it are not installed.
CIV_INSERT=<dylib> injects one more library, CIV_PROFILE=1 records a bench for turnprofile.py.

Runs are kept in ~/Library/Application Support/BetterGameExperience/testbed/runs, with the logs of the games. RUNS.md there
lists them all; CIV_NOTE="what this run is for" in the environment adds a note.

The player's own saves, options and logs are only read, once, by `setup`. See README.md.
"""
import atexit
import contextlib
import fcntl
import hashlib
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

import saves
from tuner import Tuner, TunerError

HERE = Path(__file__).resolve().parent
HOME = Path.home()
SUPPORT = HOME / "Library/Application Support"
CIV = "Sid Meier's Civilization VI"
EXE = SUPPORT / "Steam/steamapps/common" / CIV / "Civ6.app/Contents/MacOS/Civ6_Exe_Child"
BGE = SUPPORT / "BetterGameExperience"
BED = BGE / "testbed"
# The build every command uses when none is given. The orchestrator decides what goes in: see README.md.
BASELINE = BED / "builds/baseline" if (BED / "builds/baseline/VERSION").exists() else BGE / "dylib"
REPORTS = HOME / "Library/Logs/DiagnosticReports"
PLAYERS = {"a": 0, "b": 10, "c": 20, "d": 30, "e": 40, "f": 50}  # name -> offset of its ports; a and b play each other, c and d are
                                                         # for bench, e for grow, f to test the testbed
WINDOW = (1024, 768)
GAME_NAME = "bge-testbed"
SPEED = "GAMESPEED_ONLINE"  # Of every game: the user's rule.
# Both games log on to the same 2K account. At the same moment, one is refused (error 531 in
# FiraxisLive.log), and HostGame then never completes, even on a LAN.
STAGGER = 5
# Seconds the log-on takes at most, from the main menu on. Normally 1.
LOGIN = 15
# Seconds without any Lua request after which a game quits by itself, should whoever started it be gone.
IDLE_QUIT = 600
# Seconds a turn may take before it counts as stuck: 5 times the longest of the run so far, within these. CIV_TURN_LIMIT
# replaces both, for slow, instrumented runs.
TURN_LIMITS = [int(os.environ["CIV_TURN_LIMIT"])] * 2 if "CIV_TURN_LIMIT" in os.environ else [30, 60]
# Seconds without an answer from Lua after which a game counts as hung. Loading a save takes up to 20 of them.
SILENT = 45
# Games of runs that overlap, at most.
SLOTS = 6


class Failed(SystemExit):
    """A run cannot go on: the reason, for people and for RUNS.md."""


class Dialog(Failed):
    """The game shows an error instead of doing what it was told."""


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
        self.process = None  # If this script started it.
        self.pids = set()  # All it had while this script ran.
        self.killed = False
        self.menu = None  # Since when it is at the main menu.
        self.heard = time.monotonic()  # Its last answer to Lua.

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
        (self.bge / "RolloverProxy.log").unlink(missing_ok=True)
        (self.logs / "FiraxisLive.log").unlink(missing_ok=True)  # `ready` reads the one of this start.
        env = dict(os.environ, HOME=str(self.home), CFFIXED_USER_HOME=str(self.home),
                   SteamAppId="289070", SteamGameId="289070",
                   BGE_DYLIBS=str(self.bge / "dylib"), CIV_IDLE_QUIT=str(IDLE_QUIT), CIV_TUNER_OFFSET=str(self.offset),
                   CIV_WINDOW={"a": "left", "b": "right"}.get(self.name, "middle"),
                   DYLD_INSERT_LIBRARIES=":".join(filter(None, [
                       str(self.bge / "dylib/libBGE_Chargeur.dylib"), str(BED / "shim.dylib"), os.environ.get("CIV_INSERT"),
                       os.environ.get("CIV_PROFILE") and str(build("sampler", "sampler.c"))])))
        with open(self.home / "stdout.log", "wb") as out:
            # Own session: the game survives the shell or app that started it.
            # The argument overrides, for this process only, a macOS preference that ignores HOME: it is
            # shared with the player's own game, and would bring back full screen.
            with open(BED / "start.lock", "a") as last:  # One start after the other, those of other runs too.
                fcntl.flock(last, fcntl.LOCK_EX)
                time.sleep(max(0, min(STAGGER, STAGGER + os.path.getmtime(last.name) - time.time())))
                p = subprocess.Popen([EXE, "-DisplayFullScreen", "0"], cwd=self.home, env=env, stdin=subprocess.DEVNULL,
                                     stdout=out, stderr=out, start_new_session=True)
                os.utime(last.name)
        self.pidfile.write_text(str(p.pid))
        self.pids.add(str(p.pid))
        self.process, self.killed, self.heard = p, False, time.monotonic()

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
            self.killed = True
            os.kill(pid, signal.SIGKILL)
            wait(lambda: not self.pid(), 5)

    def crashed(self):
        """True if the game ended by itself, or may have: not known for one that another script started."""
        return not self.pid() and not self.killed and (not self.process or (self.process.poll() or 0) != 0)

    # --- Lua

    def tuner(self, timeout=10):
        return Tuner(4318 + self.offset, timeout=timeout)

    def lua(self, state, code, timeout=10):
        """Runs code in a Lua state; None picks InGame, or MainMenu outside a game."""
        with self.tuner(timeout) as t:
            if state is None:
                state = "InGame" if "InGame" in t.states() else "MainMenu"
            out = t.run(state, code, timeout)
            self.heard = time.monotonic()
            return out

    def ask(self, state, expression, timeout=5):
        """Value of a Lua expression as text, None while the game cannot answer."""
        try:
            out = self.lua(state, f"print(tostring({expression}))", timeout)
            return out[-1] if out else None
        except (OSError, TunerError):
            return None

    def turn(self):
        turn = self.ask("InGame", "Game.GetCurrentGameTurn()")
        return int(turn) if turn and turn.lstrip("-").isdigit() else None

    def ready(self):
        """At the main menu with the online services logged on: hosting before that hangs. Then the game asks 2K what the
        player owns, for half a second. A load in that time ends with "One or more Mods has not been purchased"."""
        if self.ask("MainMenu", "UI.IsInFrontEnd() and Network.IsInternetLobbyServiceAvailable()") != "true":
            self.menu = None
            return False
        self.menu = self.menu or time.monotonic()
        log = self.logs / "FiraxisLive.log"
        return log.exists() and "OnGetGrantedEntitlements" in log.read_text(errors="replace") or time.monotonic() - self.menu > 5

    def dialog(self):
        """Text of the error dialog the main menu or the lobby shows, None without one."""
        return self.ask("FrontEndPopup", """(function()
            local out = {}
            local function read(control)
                if control:IsHidden() then return end
                local ok, text = pcall(function() return control:GetText() end)
                if ok and text and text ~= '' then out[#out + 1] = text end
                for _, child in ipairs(control:GetChildren() or {}) do read(child) end
            end
            read(ContextPtr)
            return (table.concat(out, ' / '):gsub('%[NEWLINE%]', ' '):gsub('%s+', ' '))
        end)()""", 1) or None

    def close_dialog(self):
        self.lua("FrontEndPopup", "OnPopupClose()")

    def trouble(self):
        """Why this game will not do what is waited for, None if nothing is known to be wrong."""
        if not self.pid():
            return Failed(f"{self.name}: the game is gone")
        text = self.dialog()
        if text:
            return Dialog(f"{self.name}: dialog \"{text}\"")
        if time.monotonic() - self.heard > SILENT:
            return Failed(f"{self.name}: no answer from Lua for {SILENT} s")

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
        raise Failed(f"failed: {what}")
    return value


def expect(condition, seconds, what, players, every=0.5):
    """Waits for `condition`. Fails with the reason, at once if a game is gone, hung or shows an error."""
    end, look = time.monotonic() + seconds, 0
    for p in players:
        p.heard = time.monotonic()
    while not (value := condition()):
        if time.monotonic() > look:
            for p in players:
                if why := p.trouble():
                    raise why
            look = time.monotonic() + 2
        if time.monotonic() > end:
            raise Failed(f"failed: {what}, not within {seconds} s; " + "; ".join(f"{p.name} {p.status()}" for p in players))
        time.sleep(every)
    return value


NOTES = []  # What went wrong without ending the run.


def persist(action, players):
    """Runs `action`; if the game answers with an error dialog, closes it and tries once more."""
    try:
        return action()
    except Dialog as e:
        print(f"{e}, trying again", flush=True)
        NOTES.append(f"second try after {e}")
        for p in players:
            if p.dialog():
                p.close_dialog()
        time.sleep(2)
        return action()


EVERY = [Player(n) for n in PLAYERS]
A, B = EVERY[:2]
C = Player(os.environ.get("CIV_BENCH", "c"))  # the game bench uses
ALL = [A, B]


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


def build(name, source):
    """A library to inject, from its source in this folder."""
    lib, src = BED / f"{name}.dylib", HERE / source
    if not lib.exists() or lib.stat().st_mtime < src.stat().st_mtime:
        subprocess.run(["clang", "-dynamiclib", "-O2", "-Wall", "-fobjc-arc", "-framework", "Cocoa", "-framework", "ImageIO", "-arch", "arm64", "-arch", "x86_64",
                        "-o", f"{lib}.new", src], check=True)
        os.replace(f"{lib}.new", lib)  # Running games keep the old file.
    return lib


def build_shim():
    build("shim", "shim.m")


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


def menu(p, dylibs):
    """Waits for the main menu of a game just started; one that crashed or is not logged on gets a second start."""
    since = None
    def ready():
        nonlocal since
        if p.ready():
            return True
        if since is None and p.ask("MainMenu", "UI.IsInFrontEnd()") == "true":
            since = time.monotonic()
        if since and time.monotonic() - since > LOGIN:
            raise Failed(f"{p.name}: at the main menu, but not logged on to 2K after {LOGIN} s")
    try:
        expect(ready, 60, "main menu, logged on", [p], 0.2)
    except Failed as e:
        print(f"{e}, starting it again", flush=True)
        NOTES.append(f"second start after {e}")
        p.stop()
        p.start(dylibs)
        expect(p.ready, 60, "main menu, logged on", [p], 0.2)


def start(dylibs=BASELINE, players=None):
    BED.mkdir(parents=True, exist_ok=True)
    build_shim()
    steam()
    keep_preference()
    for p in players or ALL:
        if not p.pid():
            p.start(dylibs)
    for p in players or ALL:
        menu(p, dylibs)


def lobby():
    host(A)
    join()


def host(player, endless=False):
    """A new LAN game, at Online speed like all games of the testbed. `endless`: nobody can win, and no last turn."""
    player.lua("MainMenu", f"""
        GameConfiguration.SetToDefaults(GameModeTypes.LAN)
        GameConfiguration.RegenerateSeeds()
        GameConfiguration.SetRuleSet('RULESET_EXPANSION_2')
        GameConfiguration.SetGameSpeedType(DB.MakeHash('{SPEED}'))
        if {str(endless).lower()} then
            for _, row in ipairs(DB.ConfigurationQuery('SELECT DISTINCT VictoryType FROM Victories')) do
                GameConfiguration.SetValue(row.VictoryType, false)
            end
            GameConfiguration.SetValue('GAME_TURN_LIMIT', DB.MakeHash('TURNLIMIT_NONE'))
            GameConfiguration.SetValue('GAME_MAX_TURNS', 0)
        end
        GameConfiguration.SetValue('GAME_NAME', '{GAME_NAME}')
        Network.HostGame(ServerType.SERVER_TYPE_LAN)""")


def hosting(player):
    expect(lambda: player.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 60, f"{player.name} hosting", [player])


def join():
    """b joins the LAN game a is hosting."""
    hosting(A)
    find_and_join(A.ask("StagingRoom", "GameConfiguration.GetValue('GAME_NAME')"))
    expect(lambda: B.ask("StagingRoom", "not ContextPtr:IsHidden()") == "true", 40, "b joining", ALL)
    print("\n".join(A.lua("StagingRoom", """
        for _, i in ipairs(GameConfiguration.GetMultiplayerPlayerIDs()) do
            local c = PlayerConfigurations[i]
            if c:GetSlotStatus() ~= SlotStatus.SS_CLOSED then
                print(i, c:GetPlayerName(), Network.IsPlayerConnected(i) and 'connected' or 'AI')
            end
        end""")))


def find_and_join(name):
    B.lua("Lobby", f"""
        if TB_update then Events.MultiplayerGameListUpdated.Remove(TB_update) end
        TB_joined = false
        function TB_update(action, id)
            local game = Matchmaking.GetGameListEntry(id)
            if not TB_joined and game and game[1] and game[1].serverName == [==[{name}]==] then
                TB_joined = true
                Network.JoinGame(game[1].serverID)
            end
        end
        Events.MultiplayerGameListUpdated.Add(TB_update)
        Matchmaking.InitLobby(LobbyTypes.LOBBY_LAN)
        Matchmaking.RefreshGameList()""")


def launch(players=None):
    players = players or ALL
    for p in players:  # The lobby's own countdown for games it starts at once, instead of 10 s.
        p.lua("StagingRoom", "function StartLaunchCountdown() StartCountdown('Launch_Instant') end")
    def on_the_map():
        # A change of the configuration, which BGE sends again when the host is ready, unreadies: ask again.
        for p in reversed(players):
            if p.ask("StagingRoom", "PlayerConfigurations[Network.GetLocalPlayerID()]:GetReady()") == "false":
                p.lua("StagingRoom", "SetLocalReady(true)")
        return all(p.ask("InGame", "Game.GetCurrentGameTurn()") for p in players)
    expect(on_the_map, 150, "everybody on the map", players)
    speed = players[0].ask("InGame", "GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType")
    if speed != SPEED:
        raise Failed(f"failed: the match runs at {speed}, not {SPEED}")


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
    if not file.exists():
        raise Failed(f"failed: no save {name}")
    lost = saves.missing(file)
    if lost and not os.environ.get("CIV_MISSING_MODS"):
        raise Failed(f"failed: {name} needs mods that are not installed: {', '.join(lost)}. It would play with wrong rules. "
                     "CIV_MISSING_MODS=1 loads it all the same")
    if folder:
        if lost:
            NOTES.append(f"missing mods ({len(lost)})")
        shutil.copy(file, folder / "testbed.Civ6Save")


LOAD_MATCH = """
    Network.LoadGame({Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.NETWORK_MULTIPLAYER,
        IsAutosave = false, IsQuicksave = false, Directory = SaveDirectories.DEFAULT}, ServerType.SERVER_TYPE_LAN)"""


def resume(name, restart="none", dylibs=BASELINE):
    """Both games back in a saved match, through the lobby."""
    for p in ALL:
        if p.name in restart.replace("none", ""):
            p.stop()
        elif p.turn():
            p.lua("InGame", "Events.ExitToMainMenu()")
    start(dylibs)
    take_save(name, A.saves("Multi"))
    def host_again():
        A.lua("MainMenu", LOAD_MATCH)
        hosting(A)
    persist(host_again, [A])
    join()
    launch()
    print("turn", need_turn())
    time.sleep(3)  # The end of the load drops the connection of the tuner once more.


def rejoin(restart="none", away=0, dylibs=BASELINE):
    """b leaves the match a is playing, over the main menu or by a restart of its game, and joins it again.
    Meanwhile a plays `away` turns alone, with an AI in b's place."""
    name = A.ask("InGame", "GameConfiguration.GetValue('GAME_NAME')")
    if restart == "b":
        B.stop()
    else:
        B.lua("InGame", "Events.ExitToMainMenu()")
    start(dylibs, [B])
    expect(lambda: A.ask("InGame", "Network.IsPlayerConnected(1)") == "false", 60, "a sees that b has left", [A])
    for _ in range(int(away)):
        turn = A.turn()
        A.lua("InGame", (HERE / "bot.lua").read_text(), 30)
        time.sleep(1)
        A.lua("InGame", "UI.RequestAction(ActionTypes.ACTION_ENDTURN)")
        expect(lambda: (A.turn() or 0) > turn, TURN_LIMITS[1], "a's next turn, alone", [A])
    find_and_join(name)
    def on_the_map():
        if B.ask("StagingRoom", "not ContextPtr:IsHidden() and not PlayerConfigurations[Network.GetLocalPlayerID()]:GetReady()") == "true":
            B.lua("StagingRoom", "SetLocalReady(true)")
        return B.turn()
    expect(on_the_map, 150, "b back on the map", ALL, 1)
    print("rejoined, turn", need_turn(), flush=True)
    time.sleep(3)


def marked(lines):
    """Only what our own scripts print: a mod's prints go to the same connection."""
    return [line[1:] for text in lines for line in text.split("\n") if line.startswith("@")]


def both(f):
    with ThreadPoolExecutor() as pool:
        return list(pool.map(f, ALL))


HELD = []  # The locks of this process.


def waiting():
    """True while another run waits for its turn."""
    with open(BED / "queue.lock", "a") as gate:
        try:
            fcntl.flock(gate, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return True
    return False


def quiet(players, alone=False):
    """Waits for this run's turn, and keeps it until the process ends or `loud`. Runs overlap, up to SLOTS games, except
    those that measure times: they are `alone`. First come, first served: whoever waits holds the gate.
    An idle game still uses 3 to 6 cores: during a run that is alone, those of others go to the background (efficiency
    cores), as some may be matches that must stay connected."""
    if not HELD:
        with open(BED / "queue.lock", "a") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            HELD.append(open(BED / "measuring.lock", "a"))
            fcntl.flock(HELD[0], fcntl.LOCK_EX if alone else fcntl.LOCK_SH)
            free = [] if alone else [open(BED / f"slot{i}.lock", "a") for i in range(SLOTS)]
            missing = min(len(players), len(free))
            while missing:
                for f in free[:]:
                    with contextlib.suppress(BlockingIOError):
                        fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        free.remove(f)
                        HELD.append(f)
                        missing -= 1
                    if not missing:
                        break
                else:
                    time.sleep(0.5)
        (BED / "active").mkdir(exist_ok=True)  # For watch.
        (BED / f"active/{os.getpid()}").write_text(f"{'alone' if alone else 'shared'} {' '.join(sys.argv[1:])[:80]}")
    names = [p.name for p in players]
    for p in EVERY:
        if alone or p.name in names:
            background(p, p.name not in names)


def background(p, on):
    if p.pid():
        subprocess.run(["taskpolicy", "-b" if on else "-B", "-p", str(p.pid())], stderr=subprocess.DEVNULL)


@atexit.register
def loud():
    """The turn of the others."""
    if HELD:
        for p in EVERY:
            background(p, False)
        (BED / f"active/{os.getpid()}").unlink(missing_ok=True)
    while HELD:
        HELD.pop().close()


@contextlib.contextmanager
def frozen(players):
    """Stops games that would only wait, so that they cost nothing."""
    pids = [p.pid() for p in players if p.pid()]
    for pid in pids:
        os.kill(pid, signal.SIGSTOP)
    try:
        yield
    finally:
        for pid in pids:
            with contextlib.suppress(ProcessLookupError):
                os.kill(pid, signal.SIGCONT)


def give_way(players, alone=False):
    """Lets the runs that wait go first; the games of this one stand still meanwhile."""
    with frozen(players):
        loud()
        quiet(players, alone)


class Run:
    """One folder in runs/ and one line in RUNS.md, whatever happens: if it fails with the reason, a picture and a sample."""

    def __init__(self, kind, players):
        self.path = BED / "runs" / f"{time.strftime('%m%d-%H%M%S')}-{kind}"
        self.players, self.result, self.turns, self.beside, self.alone = players, "ok", [], set(), False
        self.began = time.time()

    def __enter__(self):
        self.path.mkdir(parents=True)
        NOTES.clear()
        for p in self.players:
            if p.pid():
                p.pids.add(str(p.pid()))
        self.look()
        return self

    def look(self):
        """Notes which other games are open, from time to time."""
        running = subprocess.run(["pgrep", "-x", "Civ6_Exe_Child"], capture_output=True, text=True).stdout.split()
        mine = [p.name for p in self.players]
        for p in EVERY:
            if p.name not in mine and p.pidfile.exists() and p.pidfile.read_text() in running:
                self.beside.add(p.name)

    def turn(self, seconds):
        self.turns.append(seconds)
        self.look()

    def limit(self):
        """Seconds the next turn may take."""
        return min(max(5 * max(self.turns, default=TURN_LIMITS[1]), TURN_LIMITS[0]), TURN_LIMITS[1])

    def crashes(self, seconds=0):
        """Crash reports of this run's own games. macOS writes them a few seconds after the end of the process."""
        pids = set().union(*(p.pids for p in self.players))
        def find():
            found = [r for r in REPORTS.glob("Civ6_Exe*.ips") if r.stat().st_mtime > self.began]
            return [r for r in found if (m := re.search(r'"pid" : (\d+)', r.read_text(errors="replace"))) and m[1] in pids]
        return wait(find, seconds) or find()

    def stuck(self):
        """What the games that no longer move were doing."""
        for p in self.players:
            if p.pid():
                with contextlib.suppress(Failed, OSError):
                    shutil.copy(p.shot(), self.path / f"{p.name}.png")
                subprocess.run(["sample", str(p.pid()), "1", "-file", str(self.path / f"{p.name}.sample")], capture_output=True)

    def __exit__(self, _, error, __):
        self.look()
        if error is not None:
            self.result = f"FAILED, {error if isinstance(error, SystemExit) else repr(error)}"
        if self.result != "ok" and not self.result.startswith(("DESYNC", "ok")):
            self.stuck()
        if self.crashes(8 if any(p.crashed() for p in self.players) else 0):
            self.result = f"CRASH, {self.result}"
        self.result = " ".join("; ".join([self.result, *NOTES]).split()).replace("|", "/")
        (self.path / "result").write_text(self.result + "\n")
        (self.path / "turns.csv").write_text("rollover_s\n" + "".join(f"{t:.2f}\n" for t in self.turns))
        for p in self.players:
            shutil.copytree(p.logs, self.path / p.name / "Logs", dirs_exist_ok=True)
            for f in (p.bge / "RolloverProxy.log", p.home / "stdout.log"):
                if f.exists():
                    shutil.copy(f, self.path / p.name / f.name)
        for report in self.crashes():
            shutil.copy(report, self.path)
        print(f"result: {self.result}\nrun: {self.path}")
        self.log()
        return isinstance(error, (OSError, TunerError))  # A lost game ends the run, not the script.

    def log(self):
        """One line per run in runs/RUNS.md, so that whoever goes on later sees what was tried and what came out."""
        git = lambda *a: subprocess.run(["git", "-C", HERE, *a], capture_output=True, text=True).stdout.strip()
        source = f"{git('branch', '--show-current')}@{git('rev-parse', '--short', 'HEAD')}{'+' if git('status', '--porcelain') else ''}"
        mean = f"{sum(self.turns) / len(self.turns):.2f}" if self.turns else ""
        beside = "alone " * self.alone + " ".join(sorted(self.beside))
        # Switches of BGE, if they are not the usual ones.
        cfg = "".join(f" {line}" for line in (self.players[0].bge / "rollover_proxy.cfg").read_text().split()
                      if line not in ("maj_auto=off", "job_queue=on"))
        note = ", ".join(filter(None, [os.environ.get("CIV_NOTE")] + [f"with {Path(lib).name}" for lib in os.environ.get("CIV_INSERT", "").split(":") if lib]))
        builds = " : ".join(dict.fromkeys(p.dylibs() for p in self.players))
        index = BED / "runs/RUNS.md"
        if not index.exists():
            index.write_text("One line per run, written by civ.py. `+`: with uncommitted changes. Others: games open beside it.\n\n"
                             "| run | result | turns | mean s | load | others | harness | BGE | note |\n|---|---|---|---|---|---|---|---|---|\n")
        with open(index, "a") as f:
            f.write(f"| {self.path.name} | {self.result} | {len(self.turns)} | {mean} | {os.getloadavg()[0]:.0f} | {beside} "
                    f"| {source} | {builds}{cfg} | {note} |\n")


def play(turns=10, seed=1, before=None):
    """Both games play `turns` turns with bot.lua. Stops at the first desync or lost game. `before`: how they get there."""
    quiet(ALL)
    bot, state = ((HERE / f).read_text() for f in ("bot.lua", "state.lua"))
    states = lambda: both(lambda p: marked(p.lua("InGame", state, 30)))
    with Run("play", ALL) as run:
        if before:
            before()
        # Just after a load the game may drop the connection: asked until it answers.
        seeded = f"(function() TB_seed = {int(seed)} return 1 end)()"
        expect(lambda: all(both(lambda p: p.ask("InGame", seeded))), 30, "Lua in both games", ALL)
        for _ in range(int(turns)):
            turn = need_turn()
            a, b = states()
            if a != b:  # Once more: one game may still have been handling the start of the turn.
                time.sleep(3)
                a, b = states()
            if a != b:
                (run.path / "a.state").write_text("\n".join(a))
                (run.path / "b.state").write_text("\n".join(b))
                different = sorted(set(a) ^ set(b))
                print("\n".join(different[:20]))
                run.result = f"DESYNC at turn {turn}, {len(different)} lines differ"
                break
            orders = both(lambda p: marked(p.lua("InGame", bot, 30)))
            time.sleep(1)  # Orders travel and are carried out before the turn ends.
            t0 = time.monotonic()
            both(lambda p: p.lua("InGame", "UI.RequestAction(ActionTypes.ACTION_ENDTURN)"))
            wait(lambda: all((p.turn() or 0) > turn for p in ALL) or not all(p.pid() for p in ALL), run.limit(), 0.1)
            if not all(p.pid() for p in ALL):
                run.result = f"LOST a game at turn {turn}"
                break
            if not all((p.turn() or 0) > turn for p in ALL):
                run.result = f"STUCK at turn {turn}"
                break
            run.turn(time.monotonic() - t0)
            print(f"turn {turn} -> {run.turns[-1]:.1f} s", *(" | ".join(o) for o in orders), sep="\n  ", flush=True)
    return run.result


def need_turn():
    turns = wait(lambda: (lambda t: t if t[0] and t[0] == t[1] else None)([p.turn() for p in ALL]), 60)
    if not turns:
        raise TunerError("the games do not agree on the turn")
    return turns[0]


def load(save, player="c"):
    """Loads `saves/<save>.Civ6Save` of the testbed folder as a single player game, on a freshly started game."""
    p = Player(player)
    take_save(save, p.saves("Single"))
    def load_it():
        p.lua("MainMenu", """
            local g = {Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.SINGLE_PLAYER, IsAutosave = false,
                       IsQuicksave = false, Directory = SaveDirectories.DEFAULT}
            Network.LoadGame(g, ServerType.SERVER_TYPE_NONE)""")
        expect(p.turn, 60, f"{player} in game", [p])
    persist(load_it, [p])
    p.lua("LoadScreen", "OnActivateButtonClicked()")


def save_profile(run, marks):
    """Stops the sampler of a bench and keeps what it wrote, for turnprofile.py."""
    written = C.home / "profile.bin"
    written.unlink(missing_ok=True)
    os.kill(C.pid(), signal.SIGUSR2)
    if wait(written.exists, 30):
        shutil.move(written, run / "profile.bin")
        (run / "turns.txt").write_text("\n".join(marks) + "\n")


def bench(save, turns=5, dylibs=BASELINE):
    """Times `turns` turns played by the game's AI (autoplay) from a save, in a new single player game. The turns have the Mac to
    themselves, the start and the load do not. In game d, or with CIV_ALONE=0, other runs go on beside it (crashes)."""
    alone = os.environ.get("CIV_ALONE", "0" if C.name == "d" else "1") == "1"
    take_save(save)
    quiet([C])
    with Run(f"bench-{save}", [C]) as run:
        try:
            C.stop()
            build_shim(), steam(), keep_preference()
            C.start(dylibs)
            menu(C, dylibs)
            load(save, C.name)
            time.sleep(3)
            if alone:
                give_way([C], alone=True)
                run.alone, run.beside = True, set()
                time.sleep(2)
            time_turns(run, int(turns))
        except (Failed, OSError, TunerError) as e:
            run.result = f"FAILED, {e}" if C.pid() else f"LOST the game: {e}"
        if run.result != "ok":
            run.stuck()
        C.stop()  # Left open, it would slow down every other run.
        if run.result == "ok" and C.crashed():
            run.result = "ok, but it crashed while quitting"
    print(f"{len(run.turns)} turns, mean {sum(run.turns) / max(len(run.turns), 1):.2f} s, total {sum(run.turns):.1f} s")


def time_turns(run, turns):
    turn = first = expect(C.turn, 30, "the turn", [C])
    C.lua("InGame", f"""
        local me = Game.GetLocalPlayer()
        AutoplayManager.SetTurns({turns + 1}) AutoplayManager.SetReturnAsPlayer(me)
        AutoplayManager.SetObserveAsPlayer(me) AutoplayManager.SetActive(true)""")
    # The first change of turn also holds the switch to autoplay: not counted.
    t0, marks, profile = None, [], os.environ.get("CIV_PROFILE")
    while turn < first + turns + 1:
        now = wait(lambda: (lambda t: t if t and t > turn else None if C.pid() else -1)(C.turn()), run.limit(), 0.05)
        if not now or now < 0:
            run.result = f"STUCK at turn {turn}" if C.pid() else f"LOST the game at turn {turn}"
            return
        t = time.monotonic()
        if t0:
            run.turn(t - t0)
            print(f"turn {turn}: {t - t0:.2f} s", flush=True)
        elif profile:
            os.kill(C.pid(), signal.SIGUSR2)
        t0, turn = t, now
        marks.append(f"{turn} {t:.4f}")
    if profile:
        save_profile(run.path, marks)
    # Two builds that play the same turns must end in the same state.
    wait(lambda: C.ask("InGame", "AutoplayManager.IsActive()") == "false", 20)
    lines = marked(C.lua("InGame", (HERE / "state.lua").read_text(), 30))
    (run.path / "c.state").write_text("\n".join(lines) + "\n")
    print("state:", hashlib.sha256("\n".join(lines).encode()).hexdigest()[:12])


def grow(name, until=250, every=5, load_from=None, dylibs=BASELINE):
    """Game e hosts a LAN match alone and lets the AI play every civilization, up to turn `until`. Keeps a save
    `<name>_t<turn>` every `every` turns, for bench and for resume. `load_from`: goes on from such a save.
    Stands still while another run waits: it has no other player who would notice."""
    p, until, every = Player("e"), int(until), int(every)
    if load_from:
        take_save(load_from)
    quiet([p])
    with Run(f"grow-{name}", [p]) as run:
        try:
            p.stop()
            build_shim(), steam(), keep_preference()
            p.start(dylibs)
            menu(p, dylibs)
            if load_from:
                take_save(load_from, p.saves("Multi"))
            def host_it():
                p.lua("MainMenu", LOAD_MATCH) if load_from else host(p, endless=True)
                hosting(p)
            persist(host_it, [p])
            launch([p])
            p.lua("LoadScreen", "if not ContextPtr:IsHidden() then OnActivateButtonClicked() end")
            turn, short = expect(p.turn, 60, "the turn", [p]), 0
            describe(p, name, dylibs)
            while turn < until:
                turns = min(every - turn % every, until - turn)
                now = autoplay(run, p, turn, turns + short)
                short = max(short, turn + turns - now)  # Autoplay ends some turns before the number it is given.
                turn = now
                if turn % every == 0 or turn >= until:
                    save(f"{name}_t{turn}", p)
        finally:
            if p.pid() and sys.exc_info()[0]:
                run.stuck()
            p.stop()


def describe(p, name, dylibs):
    """What the saves of this game are, in saves/<name>.txt."""
    facts = marked(p.lua("InGame", """
        local majors, minors = 0, 0
        for _, i in ipairs(PlayerManager.GetAliveMajorIDs()) do majors = majors + 1 end
        for _, i in ipairs(PlayerManager.GetAliveMinorIDs()) do minors = minors + 1 end
        local open = {}
        for row in GameInfo.Victories() do if Game.IsVictoryEnabled(row.VictoryType) then open[#open + 1] = row.VictoryType end end
        print('@speed: ' .. GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType)
        print('@map: ' .. GameInfo.Maps[Map.GetMapSize()].MapSizeType .. ', ' .. tostring(MapConfiguration.GetScript())
              .. ', seed ' .. tostring(MapConfiguration.GetValue('RANDOM_SEED')) .. ', game seed ' .. tostring(GameConfiguration.GetValue('GAME_SYNC_RANDOM_SEED')))
        print('@players: ' .. majors .. ' civilizations, all played by the AI, ' .. minors .. ' city states')
        print('@victories: ' .. (#open > 0 and table.concat(open, ', ') or 'none'))
        for _, m in ipairs(Modding.GetActiveMods()) do print('@mod: ' .. Locale.Lookup(m.Name) .. ' ' .. m.Id) end"""))
    text = f"Game {name}, by `civ.py {' '.join(sys.argv[1:])}`, {time.strftime('%Y-%m-%d %H:%M')}\nBGE: {build_name(dylibs)}\n"
    with open(BED / f"saves/{name}.txt", "a") as f:  # Going on from a save adds a part.
        f.write(text + "\n".join(facts) + "\n\n")
    print("\n".join(facts[:4]))


def autoplay(run, p, turn, turns):
    """Plays `turns` turns, returns the turn it ends in. Stuck: no new turn within the limit."""
    p.lua("InGame", f"""
        local me = Game.GetLocalPlayer()
        AutoplayManager.SetTurns({turns}) AutoplayManager.SetReturnAsPlayer(me)
        AutoplayManager.SetObserveAsPlayer(me) AutoplayManager.SetActive(true)""")
    began, t0 = turn, time.monotonic()
    while True:
        time.sleep(1)
        if waiting():
            before = time.monotonic()
            give_way([p])
            t0 += time.monotonic() - before
        if not p.pid():
            raise Failed(f"the game is gone after turn {turn}")
        now = p.turn()
        if now and now > turn:
            run.turns += [(time.monotonic() - t0) / (now - turn)] * (now - turn)
            turn, t0 = now, time.monotonic()
        if turn > began and p.ask("InGame", "AutoplayManager.IsActive()") == "false":
            print(f"turn {turn}: {sum(run.turns[began - turn:]) / (turn - began):.2f} s a turn", flush=True)
            return turn
        if time.monotonic() - t0 > 2 * TURN_LIMITS[1]:
            raise Failed(f"STUCK at turn {turn}")


def reload_test(name, restart="b", turns=5, runs=3, dylibs=BASELINE):
    """Resumes a saved match and plays it on, `runs` times: which history of the two games desyncs?
    The first run starts both games afresh: it is a control, and gives a game that is not restarted its history."""
    take_save(name)
    quiet(ALL)  # Before the games start: waiting with two idle ones would spoil the times of others.
    results = []
    try:
        for i in range(int(runs) + 1):
            who = restart if i else "ab"
            results.append(f"restarted {who}: {play(turns, i + 1, lambda: resume(name, who, dylibs))}")
    finally:
        for p in ALL:  # Also after a failure: an idle game uses 5 to 6 cores.
            p.stop()
        restore_preference()
        print("\n".join(results))


def rejoin_test(name, restart="none", before=1, away=0, after=4, runs=3, dylibs=BASELINE):
    """Plays a saved match `before` turns, lets b leave and join again after `away` turns, and plays `after` more.
    Both games start afresh. A desync is followed by a reload of everyone, without restarts: does that heal it?"""
    take_save(name)
    results = []
    try:
        for i in range(int(runs)):
            quiet(ALL)
            result = play(before, i + 1, lambda: resume(name, "ab", dylibs))
            if result == "ok":
                result = play(after, i + 1, lambda: rejoin(restart, away, dylibs))
                if result.startswith("DESYNC"):
                    save("rejoin_test")
                    result += f"; everybody reloaded: {play(after, i + 1, lambda: resume('rejoin_test', 'none', dylibs))}"
            else:
                result = f"before the rejoin: {result}"
            results.append(f"rejoined, restarted {restart}, away {away} turns: {result}")
            print(results[-1], flush=True)
            for p in ALL:  # The next one starts both afresh: others first.
                p.stop()
            loud()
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
    elif command in ("start", "lobby", "launch", "play", "grow", "save", "resume", "reload_test", "rejoin", "rejoin_test", "load", "bench", "status"):
        began = time.monotonic()
        signal.signal(signal.SIGTERM, lambda *_: sys.exit("terminated"))  # Lets a frozen game go on, and logs the run.
        if command in ("start", "lobby", "launch", "resume", "rejoin"):
            quiet(ALL)
        globals()[command](*args)
        if command != "status":
            print(f"{command}: done in {time.monotonic() - began:.0f} s")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
