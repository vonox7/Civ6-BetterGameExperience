"""Do units that the human cannot see hold the turn? No game is started.

    python3 testbed/tools/fog_waits.py <run>      a run of human_turns.py with CIV_VISIBLE=1 and the build evdiag (it logs each wait)

Each wait names one unit and the tile it went to. Sight is that of the human just before ending the turn; the way of a unit is where it stood,
where it went and the tiles on and next to the straight line between, as the real path is not known. Only 'all out of sight' is a wait for nothing for sure; a unit that
comes out of the fog, goes into it or may have crossed what the human sees is counted apart.
"""
import collections, re, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from civ import BED

run, turns = BED / "runs" / sys.argv[1], []
for line in (run / "seen.txt").read_text().splitlines():
    w = line.lstrip("@").split()
    if w[0] == "turn": turns.append({"turn": int(w[1]), "at": int(w[2]), "rows": {}, "units": {}})
    elif w[0] == "row": turns[-1]["rows"][int(w[1])] = w[2]
    elif w[0] == "unit": turns[-1]["units"][int(w[1]), int(w[2])] = (w[3][5:], int(w[4]), int(w[5]))

def cube(x, y): q = x - (y - (y & 1)) // 2; return q, y  # Odd rows are shifted to the right.
def near(x, y): o = y & 1; return [(x, y), (x - 1, y), (x + 1, y), (x - 1 + o, y - 1), (x + o, y - 1), (x - 1 + o, y + 1), (x + o, y + 1)]
def line_tiles(a, b):
    (q1, r1), (q2, r2) = cube(*a), cube(*b)
    n = max(abs(q1 - q2), abs(r1 - r2), abs(q1 + r1 - q2 - r2))
    for i in range(n + 1):
        q, z = q1 + (q2 - q1) * i / max(n, 1), r1 + (r2 - r1) * i / max(n, 1)
        d = -q - z; Q, Z, D = round(q), round(z), round(d)
        if abs(Q - q) > abs(Z - z) and abs(Q - q) > abs(D - d): Q = -Z - D
        elif abs(Z - z) > abs(D - d): Z = -Q - D
        yield Q + (Z - (Z & 1)) // 2, Z
def way(see, a, b):
    """How the human saw a move from a to b."""
    if a is None or see(*a) is None or see(*b) is None: return "start unknown, end " + SIGHT[see(*b)]
    if see(*a) == 2 and see(*b) == 2: return "seen all along"
    if see(*b) == 2: return "comes into sight"
    if see(*a) == 2: return "goes out of sight"
    if any(see(*n) == 2 for t in line_tiles(a, b) for n in near(*t)): return "may cross what is seen"
    return "all out of sight, " + ("tiles never seen" if max(see(*a), see(*b)) == 0 else "fog")

SIGHT, RELIGIOUS = {2: "seen now", 1: "fog", 0: "never seen", None: "?"}, {"APOSTLE", "MISSIONARY", "INQUISITOR", "GURU", "WARRIOR_MONK"}
waits, examples = collections.defaultdict(lambda: [0.0, 0]), []
for line in (run / "c/RolloverProxy.log").read_text(errors="replace").splitlines():
    m = re.match(r"\[(\d+)\] evdiag held .* ms=([\d.]+) .*objects=(\d+):1:(0x\w+) content=(\S+)", line)
    if not m or int(m[3]) == 0: continue
    now = [t for t in turns if t["at"] <= int(m[1])]
    if not now: continue
    t, ms, key = now[-1], float(m[2]), (int(m[3]), int(m[4], 16))
    see = lambda x, y: int(t["rows"][y][x]) if y in t["rows"] and 0 <= x < len(t["rows"][y]) else None
    x, y = (int(v, 16) for v in m[5].split(",")[-2:])
    name, ux, uy = t["units"].get(key, ("?", None, None))
    how = way(see, (ux, uy) if ux is not None else None, (x, y))
    group = "religious" if name in RELIGIOUS else "trader" if name == "TRADER" else "other"
    waits[how, group][0] += ms; waits[how, group][1] += 1
    if how.startswith("all out"): examples.append(f"turn {t['turn']} player {key[0]} {name} {ux},{uy} -> {x},{y} {how} {ms:.0f} ms")
total = sum(v[0] for v in waits.values()) or 1
for (sight, group), (ms, n) in sorted(waits.items(), key=lambda i: -i[1][0]): print(f"{sight:34} {group:10} {ms / 1000:6.2f} s {100 * ms / total:4.0f} %  {n:4} waits")
print(*examples[:25], sep="\n")
for t in turns:
    c = collections.Counter(SIGHT[int(t["rows"][y][x])] + (" religious" if n in RELIGIOUS else "") for (p, _), (n, x, y) in t["units"].items() if p)
    print("units of others, turn", t["turn"], dict(c))
