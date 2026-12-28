#!/usr/bin/env python3
"""Reads the profile of a `bench` run with CIV_PROFILE=1 (sampler.c): where the time of the turns went.

    python3 turnprofile.py <run> threads              time per thread, running or not
    python3 turnprofile.py <run> tree <thread> [min %] [root address]   call tree, inclusive times
    python3 turnprofile.py <run> flat <thread> [n]    functions by own time and by inclusive time
    python3 turnprofile.py <run> callers <thread> <function>   who calls it, inclusive

<thread>: part of its name, or its number. Times are ms per turn. Functions of the game have no names: their
address in the image (GameCore: gc:, exe: exe:), as in the disassembly.
"""
import bisect
import struct
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

GAME = Path.home() / "Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS"
SHORT = {"GameCore_XP2.dll": "gc", "Civ6_Exe_Child": "exe"}


def starts(name):
    out = subprocess.run(["dyld_info", "-arch", "arm64", "-function_starts", GAME / name], capture_output=True, text=True).stdout
    return [int(w[0], 16) for w in map(str.split, out.splitlines()) if w and w[0].startswith("0x")]


class Profile:
    def __init__(self, run):
        raw = (Path(run) / "profile.bin").read_bytes()
        cut = raw.index(b"\nsamples\n") + 9
        self.threads, self.name = {}, {}
        tables = {n: starts(n) for n in SHORT}
        for line in raw[:cut].decode(errors="replace").splitlines():
            kind, *rest = line.split(" ", 3)
            if kind == "thread":
                self.threads[int(rest[0], 16)] = " ".join(rest[1:])
            elif kind == "symbol":
                offset, symbol = rest[2].split(" ", 1)
                module, offset = rest[1], int(offset, 16)
                if module in tables:
                    base = 0x100000000 if module == "Civ6_Exe_Child" else 0
                    t = tables[module]
                    i = bisect.bisect_right(t, offset + base) - 1
                    self.name[int(rest[0], 16)] = f"{SHORT[module]}:{t[i]:x}"
                else:
                    self.name[int(rest[0], 16)] = f"{module.split('.')[0]}:{symbol}"
        marks = [line.split() for line in (Path(run) / "turns.txt").read_text().splitlines()]
        self.marks = [(int(a), float(b)) for a, b in marks]
        first, last = self.marks[0][1], self.marks[-1][1]
        self.turns = len(self.marks) - 1
        # human_turns.py: only the waits count, not the pauses between them.
        file = Path(run) / "windows.txt"
        windows = [tuple(map(float, line.split())) for line in file.read_text().splitlines()] if file.exists() else [(first, last)]
        self.samples = defaultdict(list)  # thread -> (time, running, [functions, innermost first])
        words = struct.unpack(f"<{(len(raw) - cut) // 8}Q", raw[cut:])
        i = 0
        while i < len(words):
            n = words[i + 1] & 0xffff
            t = words[i] / 1e9
            if any(a <= t <= b for a, b in windows):
                self.samples[words[i + 1] >> 32].append((t, words[i + 1] >> 16 & 1, words[i + 2:i + 2 + n]))
            i += 2 + n
        self.scale = sum(b - a for a, b in windows) * 1000 / self.turns  # ms per turn

    def stack(self, addresses):
        names = [self.name.get(a, "?") for a in addresses]
        # The link register is the caller only while the innermost function has not saved it.
        if len(names) > 1 and (names[0] == names[1] or (len(names) > 2 and addresses[1] == addresses[2])):
            del names[1]
        return names

    def thread(self, which):
        found = [t for t in self.samples if f"{t:x}" == which or which.lower() in self.threads.get(t, "").lower()]
        return max(found, key=lambda t: len(self.samples[t]))

    def of(self, which):
        rows = self.samples[self.thread(which)]
        ms = self.scale / len(rows)
        return [(t, r, self.stack(a)) for t, r, a in rows], ms


def main(run, command="threads", *args):
    p = Profile(run)
    if command == "threads":
        for t, rows in sorted(p.samples.items(), key=lambda x: -sum(r for _, r, _ in x[1])):
            busy = sum(r for _, r, _ in rows) / len(rows)
            waits = Counter(p.stack(a)[0] for _, r, a in rows)
            root = p.stack(rows[0][2])[-3:]
            print(f"{t:x} {p.threads.get(t, '')[:30]:30} {busy * p.scale:7.0f} ms/turn running, {len(rows)} samples, {waits.most_common(2)} {root}")
        return
    rows, ms = p.of(args[0])
    if command == "tree":
        least = float(args[1]) if len(args) > 1 else 2
        root = args[2] if len(args) > 2 else None
        tree = lambda: [0, 0, defaultdict(tree)]
        top = tree()
        for _, running, names in rows:
            names = names[::-1]
            if root:
                if root not in names:
                    continue
                names = names[names.index(root):]
            node = top
            node[0] += 1
            for n in names:
                node = node[2][n]
                node[0] += 1
            node[1] += 1

        def show(node, depth):
            for n, c in sorted(node[2].items(), key=lambda x: -x[1][0]):
                if c[0] * ms * 100 >= least * p.scale:
                    print(f"{'  ' * depth}{c[0] * ms:.0f} {n}" + (f" (own {c[1] * ms:.0f})" if c[1] * ms >= 5 else ""))
                    show(c, depth + 1)
        show(top, 0)
    elif command == "flat":
        own, total = Counter(), Counter()
        for _, _, names in rows:
            own[names[0]] += 1
            total.update(set(names))
        n = int(args[1]) if len(args) > 1 else 40
        for (a, x), (b, y) in zip(own.most_common(n), total.most_common(n)):
            print(f"{x * ms:7.0f} {a:45.45} | {y * ms:7.0f} {b}")
    elif command == "callers":
        count = Counter()
        for _, _, names in rows:
            if args[1] in names:
                i = len(names) - 1 - names[::-1].index(args[1])
                count[" < ".join(names[i + 1:i + 7])] += 1
        for k, v in count.most_common(25):
            print(f"{v * ms:7.0f} {k}")


if __name__ == "__main__":
    main(*sys.argv[1:])
