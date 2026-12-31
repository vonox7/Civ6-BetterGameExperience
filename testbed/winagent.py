"""Runs on the rented Windows machine, started by windows.py over SSH. TESTBED ONLY, never in BGE.

Port 5555: one JSON request a line, one JSON answer a line: files, processes, the start of the game.
Port 5556: the network of a LAN match. The games on the Mac appear here as `mac` (their real address, added to the loopback
adapter), so the game on Windows needs no change. Frames both ways: <u16 length><u16 source port><u16 target port><payload>.
"""
import base64, ctypes, glob, json, os, re, socket, socketserver, struct, subprocess, sys, threading, time, zlib
from ctypes import wintypes as w

LOCAL = os.environ["LOCALAPPDATA"]
GAME = os.path.join(LOCAL, "Firaxis Games", "Sid Meier's Civilization VI")
PLACES = {"logs": os.path.join(GAME, "Logs"), "game": GAME, "bge": os.path.join(LOCAL, "Civ6RolloverProxy"),
          "multi": os.path.join(os.environ["USERPROFILE"], "Documents", "My Games", "Sid Meier's Civilization VI", "Saves", "Multi"),
          "tools": r"C:\tools", "workshop": r"C:\Program Files (x86)\Steam\steamapps\workshop\content\289070"}
# Two jumps of Civ 6 1.0.12.74 (DX11): the tuner is closed when a network game begins, and not updated during a game.
SITES = (("kept open", 0x4f80e8, "740d", "eb0d"), ("updated in game", 0x4f5a49, "0f84dc070000", "909090909090"))
k = ctypes.WinDLL("kernel32", use_last_error=True)
ps = ctypes.WinDLL("psapi", use_last_error=True)
k.OpenProcess.restype, k.OpenProcess.argtypes = w.HANDLE, [w.DWORD, w.BOOL, w.DWORD]
k.CloseHandle.argtypes = [w.HANDLE]
k.GetExitCodeProcess.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]
for f in (k.ReadProcessMemory, k.WriteProcessMemory): f.argtypes = [w.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p]
k.VirtualProtectEx.argtypes = [w.HANDLE, ctypes.c_void_p, ctypes.c_size_t, w.DWORD, ctypes.POINTER(w.DWORD)]
k.FlushInstructionCache.argtypes = [w.HANDLE, ctypes.c_void_p, ctypes.c_size_t]
ps.EnumProcessModules.argtypes = [w.HANDLE, ctypes.c_void_p, w.DWORD, ctypes.POINTER(w.DWORD)]
known = 0  # The game's process, checked cheaply once found.


def alive(pid):
    h = k.OpenProcess(0x1000, False, pid)
    if not h: return False
    code = w.DWORD(); k.GetExitCodeProcess(h, ctypes.byref(code)); k.CloseHandle(h)
    return code.value == 259


def pid():
    global known
    if known and alive(known): return known
    known = 0
    for line in subprocess.run(["tasklist", "/fo", "csv", "/nh", "/fi", "imagename eq CivilizationVI.exe"], capture_output=True, text=True).stdout.splitlines():
        c = line.split('","')
        if c[0].strip('"').lower() == "civilizationvi.exe": known = int(c[1])
    return known


def patch_tuner(p):
    h = k.OpenProcess(0x1F0FFF, False, p)
    if not h: return [f"cannot open {p}: {ctypes.get_last_error()}"]
    mods, need, said = (ctypes.c_void_p * 1)(), w.DWORD(), []
    ps.EnumProcessModules(h, mods, 8, ctypes.byref(need))
    for name, at, old, new in SITES:
        a, old, new = mods[0] + at, bytes.fromhex(old), bytes.fromhex(new)
        b = ctypes.create_string_buffer(len(old)); k.ReadProcessMemory(h, a, b, len(old), None)
        if b.raw != old: said.append(f"{name}: {'already done' if b.raw == new else 'FAILED, found ' + b.raw.hex()}"); continue
        before, x = w.DWORD(), w.DWORD(); k.VirtualProtectEx(h, a, len(new), 0x40, ctypes.byref(before))
        ok = k.WriteProcessMemory(h, a, new, len(new), None)
        k.VirtualProtectEx(h, a, len(new), before.value, ctypes.byref(x)); k.FlushInstructionCache(h, a, len(new)); said.append(f"{name}: {'done' if ok else 'FAILED'}")
    k.CloseHandle(h)
    return said


def settings(options):
    """`options`: file -> {key: value}. The game rewrites these files when it exits."""
    for name, keys in options.items():
        path = os.path.join(GAME, name)
        text = open(path, encoding="utf-8", errors="surrogateescape").read()
        for key, value in keys.items(): text = re.sub(rf"(?m)^{key} .*$", f"{key} {value}", text)
        open(path, "w", encoding="utf-8", errors="surrogateescape").write(text)


def powershell(*args):
    r = subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", *args], capture_output=True, text=True, errors="replace", timeout=900)
    return (r.stdout + r.stderr).strip()


def answer(q):
    op = q["op"]
    if op == "pid": return pid()
    if op == "ps": return powershell("-Command", q["code"])
    if op == "start":
        if pid(): return ["already running"]
        settings(q.get("options", {}))
        for name in q.get("clear", ()):
            try: os.remove(os.path.join(PLACES[name[0]], name[1]))
            except OSError: pass
        said = [powershell("-File", r"C:\tools\start11.ps1")]
        for _ in range(60):
            if pid(): break
            time.sleep(0.5)
        else: return said + ["the game did not start"]
        time.sleep(2)
        return said + patch_tuner(pid())
    if op == "listen": return hear(q["on"])
    if op == "patch": return patch_tuner(pid())
    if op == "kill": return subprocess.run(["taskkill", "/f", "/pid", str(pid())], capture_output=True, text=True).stdout
    folder = PLACES[q["place"]]
    if op == "list": return {os.path.relpath(f, folder): [os.path.getsize(f), os.path.getmtime(f)] for f in glob.glob(os.path.join(folder, q.get("what", "*")), recursive=True) if os.path.isfile(f)}
    if op == "changes":  # Of all files at once: name -> [from, size, time, data]; what only grew is continued.
        out = {}
        for f in glob.glob(os.path.join(folder, q.get("what", "*"))):
            name = os.path.relpath(f, folder)
            if not os.path.isfile(f) or name.endswith((".blp", ".sqlite")): continue
            size, when = os.path.getsize(f), os.path.getmtime(f); had = q["have"].get(name)
            if had and had == [size, when]: continue
            at = had[0] if had and size >= had[0] else 0
            try:
                with open(f, "rb") as r: r.seek(at); data = r.read()
            except OSError: continue
            out[name] = [at, at + len(data), when, base64.b64encode(zlib.compress(data, 1)).decode()]
        return out
    path = os.path.join(folder, q["name"])
    if op == "read":
        with open(path, "rb") as f: f.seek(q.get("at", 0)); return base64.b64encode(zlib.compress(f.read(q.get("size", 1 << 24)), 1)).decode()
    if op == "write":
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f: f.write(base64.b64decode(q["data"]))
        return len(q["data"])


class Requests(socketserver.StreamRequestHandler):
    def handle(self):
        for line in self.rfile:
            try: out = {"ok": answer(json.loads(line))}
            except Exception as e: out = {"error": repr(e)}
            self.wfile.write(json.dumps(out).encode() + b"\n")


class Threads(socketserver.ThreadingTCPServer):
    daemon_threads = allow_reuse_address = True


heard = None  # Set while the Mac is connected: hears searches for LAN games of the game here, or leaves their port to a game that hosts.


def hear(on): return heard(on) if heard else "no connection"


def relay(mac, own, listen):
    """One connection from the Mac at a time. `listen`: the port on which searches for LAN games are heard."""
    global heard
    server = socket.create_server(("127.0.0.1", 5556))
    while True:
        tcp, _ = server.accept(); tcp.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        sockets, lock, count = {}, threading.Lock(), [0, 0]
        def up(s, port):
            while True:
                try: data, (address, source) = s.recvfrom(65536)
                except ConnectionResetError: continue  # Windows says so when nobody listened to an earlier packet.
                except OSError: return
                if port == listen and address == mac: continue
                with lock:
                    count[0] += 1
                    try: tcp.sendall(struct.pack("<HHH", len(data), source, port) + data)
                    except OSError: return
        def of(port):
            if port not in sockets:
                s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind((mac, port)); sockets[port] = s
                threading.Thread(target=up, args=(s, port), daemon=True).start(); print("the Mac's port", port, flush=True)
            return sockets[port]
        def heard(on, sockets=sockets, up=up):
            if on == ("search" in sockets): return on
            if not on: sockets.pop("search").close(); return on
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind(("0.0.0.0", listen)); sockets["search"] = s
            threading.Thread(target=up, args=(s, listen), daemon=True).start()
            return on
        try: heard(True)
        except OSError as e: print("searches are not heard:", e, flush=True)
        for port in range(62056, 62116, 10): of(port)  # The games on the Mac: a joining game speaks first.
        f = tcp.makefile("rb")
        try:
            while True:
                head = f.read(6)
                if len(head) < 6: break
                n, source, port = struct.unpack("<HHH", head); data = f.read(n); count[1] += 1
                try: of(source).sendto(data, (own, port))
                except OSError as e: print("to the game:", source, port, e, flush=True)
        except OSError: pass
        print("the Mac left,", count, flush=True)
        for s in sockets.values(): s.close()


if __name__ == "__main__":
    mac = sys.argv[1]
    own = next(a[4][0] for a in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET) if a[4][0] != mac)
    # Only the loopback adapter: an own address on the real one switches DHCP off and cuts the machine off (31 December 2026).
    print(powershell("-Command", f"""Set-NetIPInterface -InterfaceIndex 1 -AddressFamily IPv4 -WeakHostSend Enabled -WeakHostReceive Enabled
if(-not (Get-NetIPAddress -IPAddress {mac} -EA SilentlyContinue)){{ New-NetIPAddress -InterfaceIndex 1 -IPAddress {mac} -PrefixLength 32 -SkipAsSource $true -PolicyStore ActiveStore | Out-Null }}"""))
    print("own address", own, "the Mac", mac, flush=True)
    threading.Thread(target=relay, args=(mac, own, 62900), daemon=True).start()
    Threads(("127.0.0.1", 5555), Requests).serve_forever()
