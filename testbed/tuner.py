"""FireTuner client: runs Lua in a live Civilization VI started with `EnableTuner 1`.

Wire format, both ways: <u32 length><u32 tag><payload, NUL-terminated>, little endian.
Requests: tag 4 for APP:/LSQ:, tag 3 for CMD:<state>:<lua>. `print` output comes back as separate
messages, so a call prints its result between two markers unique to that call.
"""
import socket
import struct
import time
import uuid


class TunerError(Exception):
    pass


class Tuner:
    def __init__(self, port=4318, host="127.0.0.1", timeout=10):
        # One client at a time: the game stops listening while one is connected, and starts again
        # a moment after it leaves.
        deadline = time.monotonic() + timeout
        self.timeout = timeout
        while True:
            self.buf = b""
            try:
                self.sock = socket.create_connection((host, port), timeout)
                self.states()  # The game may take a new client only to drop it at once.
                break
            except (ConnectionRefusedError, ConnectionResetError, BrokenPipeError, TunerError):
                if time.monotonic() > deadline:
                    raise
                time.sleep(0.2)

    def close(self):
        self.sock.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def send(self, tag, text):
        data = text.encode() + b"\0"
        self.sock.sendall(struct.pack("<II", len(data), tag) + data)

    def recv(self, deadline):
        while True:
            if len(self.buf) >= 8:
                n, tag = struct.unpack_from("<II", self.buf)
                if len(self.buf) >= 8 + n:
                    data, self.buf = self.buf[8:8 + n], self.buf[8 + n:]
                    return tag, data
            left = deadline - time.monotonic()
            if left <= 0:
                raise TimeoutError("no answer from the tuner")
            self.sock.settimeout(left)
            chunk = self.sock.recv(1 << 16)
            if not chunk:
                raise TunerError("connection closed by the game")
            self.buf += chunk

    def states(self):
        """{name: id} of the Lua states alive now. Ids change at every load."""
        self.send(4, "LSQ:")
        deadline = time.monotonic() + self.timeout
        while True:
            tag, data = self.recv(deadline)
            if tag == 4:
                parts = [p.decode(errors="replace") for p in data.split(b"\0") if p]
                if parts and parts[0].startswith("LSQ:"):
                    parts = parts[1:]
                return {n: int(i) for i, n in zip(parts[::2], parts[1::2]) if i.isdigit()}

    def run(self, state, lua, timeout=None):
        """Runs `lua` in the state named `state`; returns what it printed, line by line."""
        ids = self.states()
        for _ in range(8):  # A busy game sometimes answers with an empty list: ask again.
            if ids: break
            time.sleep(1); ids = self.states()
        if state not in ids:
            raise TunerError(f"no Lua state {state!r}; alive: {', '.join(sorted(ids))}")
        mark = uuid.uuid4().hex[:12]
        code = (f"local ok, e = pcall(function() {lua}\nend) "
                f"if not ok then print('{mark}!' .. tostring(e)) end print('{mark}.')")
        self.send(3, f"CMD:{ids[state]}:{code}")
        deadline = time.monotonic() + (timeout or self.timeout)
        out = []
        while True:
            _, data = self.recv(deadline)
            text = data.replace(b"\0", b"\n").decode(errors="replace").strip("\n")
            if text.startswith("ERR:"):
                raise TunerError(text)
            if f"{mark}!" in text:
                raise TunerError(text.split(f"{mark}!", 1)[1])
            if f"{mark}." in text:
                return out
            # Printed lines arrive as "O\n<state>: <text>".
            text = text.removeprefix("O\n")
            out.append(text.removeprefix(f"{state}: "))
