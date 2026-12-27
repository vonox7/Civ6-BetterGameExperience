"""What a player waits for after ending a turn, from the lines of `turn_log=on`. No game is started.

    python3 testbed/tools/wait_curve.py [out.json]      all runs named *-curve-off|on-<save>, one table, the turns as JSON

The time of a player runs from the start of its turn to the start of the next one: its computing (`block`) and what then holds the
game, mostly animations and pauses (`gap`). Turns with a World Congress have no fair time and are left out.
"""
import json, re, sys
from collections import defaultdict
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from civ import BED

LINE = re.compile(r"turn_log: turn (\d+) t=([\d.]+) (player|human) (\d+) (.*)")

def turns(log):
    """{turn, wait, before, parts: [[player, block, gap]], after, start} in ms for each complete turn."""
    end, parts, active = None, [], None
    for line in log.read_text(errors="replace").splitlines():
        if not (m := LINE.search(line)): continue
        turn, t, who, player, what = int(m[1]), float(m[2]), m[3], int(m[4]), m[5]
        if who == "human" and what.startswith("end of turn processed"): end, parts, active = (turn, t), [], None
        elif not end: continue
        elif who == "player" and (b := re.search(r"block ([\d.]+) ms", what)): parts.append([player, t, float(b[1])])
        elif what.startswith("active"): active = t
        elif what.startswith("can play"):
            if turn == end[0] + 1 and parts and parts[-1][0] == 63 and active:
                nexts = [p[1] - p[2] for p in parts[1:]] + [active]      # t is written when the block is over
                yield {"turn": end[0], "wait": t - end[1], "before": parts[0][1] - parts[0][2] - end[1], "start": t - active,
                       "parts": [[p, b, n - at] for (p, at, b), n in zip(parts, nexts)]}
            end = None

if __name__ == "__main__":
    out = []
    for run in sorted((BED / "runs").glob("*-curve-*")):
        m = re.search(r"curve-(off|on)-(.+)$", run.name); log = run / "c" / "RolloverProxy.log"
        if not m or not log.exists(): continue
        for t in turns(log): out.append({"save": m[2], "options": m[1], **t})
    print(f"{'save':10} {'opt':3} n  wait  before AIs(block) states(block) free barb  start   ms")
    groups = defaultdict(list)
    for t in out: groups[t["save"], t["options"]].append(t)
    for (save, options), ts in groups.items():
        def s(f): return sum(sum(f(p) for p in t["parts"]) for t in ts) / len(ts)
        first = 6 if save.startswith("ai_") else 7
        ai, cs = (lambda p: 0 < p[0] < first), (lambda p: first <= p[0] < 62)
        mean = lambda k: sum(t[k] for t in ts) / len(ts)
        both = lambda w: f"{s(lambda p: (p[1] + p[2]) * w(p)):5.0f}({s(lambda p: p[1] * w(p)):4.0f})"
        print(f"{save:10} {options:3} {len(ts)} {mean('wait'):5.0f} {mean('before'):6.0f}  {both(ai)}  {both(cs)} {both(lambda p: p[0] == 62)} {both(lambda p: p[0] == 63)} {mean('start'):5.0f}")
    if len(sys.argv) > 1: Path(sys.argv[1]).write_text(json.dumps(out))
