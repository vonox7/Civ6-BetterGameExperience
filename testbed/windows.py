"""The game on the rented Windows machine as one more player of the testbed: `w`. TESTBED ONLY.

    python3 testbed/windows.py bridge     connects, and stays: tunnel, agent (winagent.py), the network between the games
    python3 testbed/windows.py ask '<PowerShell>'

A match is played with the tools as usual, CIV_SEATS names who: CIV_SEATS=a,w (Mac hosts), w,a (Windows hosts), a,b,w (two Macs, one PC).
The games play a LAN match: shim.m sends what goes to the address of the PC into the bridge, and shows what comes out as from there.
Needs the machine started and the desktop signed in: see README.md beside win.sh.
"""
import base64, json, os, re, signal, socket, struct, subprocess, sys, threading, time, zlib
from pathlib import Path

BED = Path.home() / "Library/Application Support/BetterGameExperience/testbed"
WIN = BED / "windows/win.sh"
STATE = BED / "windows/bridge.json"  # Written by the bridge: the addresses, for the shim.
RELAY = 62800  # UDP, on this Mac: the shim talks to the bridge here.
TUNER, AGENT, NET = 14318, 15555, 15556


def call(op, **q):
    with socket.create_connection(("127.0.0.1", AGENT), 900) as s:
        s.sendall(json.dumps(dict(q, op=op)).encode() + b"\n")
        line = s.makefile("rb").readline()
    if not line: raise OSError("the bridge to the Windows machine is down")
    out = json.loads(line)
    if "error" in out: raise OSError(f"Windows, {op} {q.get('name', '')}: {out['error']}")
    return out["ok"]


def put(place, name, data): return call("write", place=place, name=name, data=base64.b64encode(data).decode())


def get(place, name, at=0):
    parts = []
    while True:
        part = zlib.decompress(base64.b64decode(call("read", place=place, name=name, at=at + sum(map(len, parts)))))
        parts.append(part)
        if len(part) < 1 << 24: return b"".join(parts)


def bridge():
    signal.signal(signal.SIGTERM, lambda *_: subprocess.run(["pkill", "-P", str(ssh.pid)]) and ssh.terminate() or os._exit(0))  # Else the tunnel stays, and keeps the ports.
    mac = [l.split()[1] for l in subprocess.run(["ifconfig"], capture_output=True, text=True).stdout.splitlines() if l.strip().startswith("inet ") and "127.0.0.1" not in l][0]
    subprocess.run([WIN, "put", Path(__file__).parent / "winagent.py", "C:/tools/winagent.py"], check=True)
    ssh = subprocess.Popen([WIN, "bridge", mac], stdout=subprocess.PIPE, text=True)
    for line in ssh.stdout:
        print("w:", line.strip(), flush=True)
        if line.startswith("own address"): break
    else: sys.exit("no connection")
    own = line.split()[2]
    threading.Thread(target=lambda: [print("w:", l.strip(), flush=True) for l in ssh.stdout] and os._exit(1), daemon=True).start()
    time.sleep(0.5)
    tcp = socket.create_connection(("127.0.0.1", NET)); tcp.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); udp.bind(("127.0.0.1", RELAY))
    STATE.write_text(json.dumps({"windows": own, "mac": mac, "relay": RELAY}))
    count = [0, 0]
    def up():
        while True:  # From a game here: <u16 target port><payload>
            data, (_, source) = udp.recvfrom(65536)
            count[0] += 1; tcp.sendall(struct.pack("<HH", len(data) - 2, source) + data)
    threading.Thread(target=up, daemon=True).start()
    def tell():
        before = None
        while True:
            time.sleep(60)
            if count != before: before = list(count); print("packets to Windows, from Windows:", *count, flush=True)
    threading.Thread(target=tell, daemon=True).start()
    print("bridge up:", own, flush=True)
    f = tcp.makefile("rb")
    try:
        while len(head := f.read(6)) == 6:
            n, source, port = struct.unpack("<HHH", head)
            data = f.read(n); count[1] += 1
            udp.sendto(struct.pack("<H", source) + data, ("127.0.0.1", port))
    finally:
        STATE.unlink(missing_ok=True); ssh.terminate()


def player(civ):
    """The class needs civ.py, which reads this file."""
    class Windows(civ.Player):
        def __init__(self):
            self.name, self.offset, self.menu = "w", 0, None
            self.home = BED / "w"; self.bge = self.home / "bge"; self.pidfile = self.home / "pid"; self.mirror = self.home / "Logs"
            self.lock, self.last, self.sizes = threading.Lock(), 0, {}
            for d in (self.bge / "dylib", self.mirror, self.home / "Multi"): d.mkdir(parents=True, exist_ok=True)

        def setup(self):
            cfg = self.bge / "rollover_proxy.cfg"
            if not cfg.exists(): cfg.write_text("maj_auto=off\njob_queue=on\n")

        @property
        def logs(self):
            """The logs as they are now, copied here; what only grew is continued."""
            with self.lock:
                if time.monotonic() - self.last > 2.5:
                    self.fetch("logs", self.mirror); self.fetch("bge", self.bge, "RolloverProxy.log"); self.last = time.monotonic()
            return self.mirror

        def fetch(self, place, folder, what="*"):
            have = {name: v for (p, name), v in self.sizes.items() if p == place and (folder / name).exists()}
            for name, (at, size, when, data) in call("changes", place=place, what=what, have=have).items():
                with open(folder / name, "r+b" if at else "wb") as f: f.seek(at); f.write(zlib.decompress(base64.b64decode(data)))
                self.sizes[place, name] = [size, when]

        def saves(self, kind): return self.home / kind

        def pid(self):
            try: return call("pid") or None
            except OSError: return None

        def start(self, dylibs):
            if self.pid(): return
            self.setup()
            call("listen", on=civ.A is not self)  # A host listens itself.
            cfg = civ.with_limit((self.bge / "rollover_proxy.cfg").read_text(), b"once they hold a turn")
            (self.bge / "cfg_started").write_text(cfg); put("bge", "rollover_proxy.cfg", cfg.replace("\n", "\r\n").encode())
            (self.bge / "dylib/source").write_text("windows"); self.sizes.clear()
            for f in self.mirror.glob("*"): f.is_file() and f.unlink()
            (self.bge / "RolloverProxy.log").unlink(missing_ok=True)
            quick = {"LookAtPlayerTurnCombat": 0, "LookAtPlayerOffTurnCombat": 0, "PlayHistoricMomentAnimation": 0,
                     "QuickCombat": 1, "QuickMovement": 1, "AutoUnitCycle": 0, "AutoProdQueue": 1, "TutorialLevel": -1, "HasChosenTutorialLevel": 1,
                     "HasSeenXP2FeaturesScreen": 1, "HideXP2FeaturesScreen": 1}  # as on the Macs
            print("w:", call("start", clear=[("bge", "RolloverProxy.log"), ("logs", "FiraxisLive.log"), ("logs", "RandCalls.csv")], options={
                "UserOptions.txt": quick, "GraphicsOptions.txt": {"VSync": 0}, "AppOptions.txt": {"UserSawCloudNew": 1, "EnableTuner": 1, "FullScreen": 0, "RenderWidth": 1024, "RenderHeight": 768, "EnableAudio": 0,
                "EnableBugCollection": 0, "SuppressInfoPopups": 1, "PlayIntroVideo": 0, **LOGGED}}), flush=True)
            log = lambda: (self.logs, (self.bge / "RolloverProxy.log").exists() and (self.bge / "RolloverProxy.log").read_text(errors="replace"))[1]
            print("w:", civ.wait(lambda: re.findall(r"BetterGameExperience [\w.-]+", log() or ""), 20), flush=True)

        def stop(self):
            if not self.pid(): return
            try: self.lua(None, "Events.UserConfirmedClose()", timeout=3)
            except (OSError, civ.TunerError): pass
            if not civ.wait(lambda: not self.pid(), 15): call("kill")

        def tuner(self, timeout=10): return civ.Tuner(TUNER, timeout=timeout)

        def lua(self, state, code, timeout=10):
            if "Network.LoadGame" in code:
                file = self.home / "Multi/testbed.Civ6Save"; put("multi", file.name, file.read_bytes())
            if "Network.SaveGame" not in code: return super().lua(state, code, timeout)
            name = "testbed.Civ6Save"; there = lambda: call("list", place="multi", what=name).get(name)
            old, out = there(), super().lua(state, code, timeout)
            stable = lambda: (now := there()) and now != old and (time.sleep(0.5), there())[1] == now
            if civ.wait(stable, 20): (self.home / "Multi" / name).write_bytes(get("multi", name))
            return out

        def shot(self):
            path = self.home / "shot.png"
            call("ps", code=r"& C:\tools\shot.ps1"); path.write_bytes(get("tools", "shot.png"))
            return path

    return Windows()


# Written by every game of the testbed; the names are those of AppOptions.txt.
LOGGED = {"EnableGameCoreEventLog": 1, "EnableDebugMenu": 1, "TelemetryUploadNecessary": 0, "TutorialState": 258646658}

if __name__ == "__main__":
    if sys.argv[1:2] == ["bridge"]: bridge()
    elif sys.argv[1:2] == ["ask"]: print(call("ps", code=sys.argv[2]))
    else: print(__doc__)
