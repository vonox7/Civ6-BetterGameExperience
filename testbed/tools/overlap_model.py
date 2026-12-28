"""What other ways to play the animations between two turns could save, from a run with event_diag=on. No game is started.

    python3 testbed/tools/overlap_model.py <run>

Reads the waits (evdiag phase) and the events in play (evdiag life) and computes each turn again. All are upper limits:
  first step   the next player computes while the animations already begun go on. No further event begins meanwhile: the game
               plays none while Game Core works (0x1011e409c), so only the longest animation of each player overlaps
  pipeline     as before, but the events of a player go on meanwhile; the players' animations stay one after the other
  all at once  the animations of all players independent of each other
  one <= 350   no single animation longer than 350 ms
  block <= 350 the animations after each player's computing not longer than 350 ms together
  event_limit  they run at normal speed for 175 ms, then 8 times faster (event_limit=350)
"""
import re, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
PHASE = re.compile(r"evdiag phase t=([\d.]+) wait=(\w+) ms=([\d.]+)")
LIFE = re.compile(r"evdiag life ms=([\d.]+) type=(\w+) flags=\w+ objects=(\d+):")
LIMIT = 350


def turns(lines):
    """For each turn its blocks [computing, held, rest, [lengths of the animations]]. The player's own moves are not among them."""
    blocks = None
    for line in lines:
        if "end of turn processed" in line: blocks = []
        elif blocks is None: continue
        elif "can play" in line:
            yield blocks
            blocks = None
        elif m := PHASE.search(line):
            wait, ms = m[2], float(m[3])
            if wait == "Busy": blocks.append([ms, 0, 0, []])
            elif blocks: blocks[-1][1 if wait in ("Held", "BusyHeld") else 2] += ms
        elif (m := LIFE.search(line)) and blocks: blocks[-1][3].append(float(m[1]))


def model(blocks):
    now = sum(b[0] + b[1] + b[2] for b in blocks)
    # Saved: what of the longest animation fits beside the computing of the next player.
    first = now - sum(min(max(b[3], default=0), b[1], n[0]) for b, n in zip(blocks, blocks[1:]))
    core = shown = 0
    for c, h, o, _ in blocks:
        core += c + o
        shown = max(shown, core) + h
    core2 = end = 0
    for c, h, o, _ in blocks:
        core2 += c + o
        end = max(end, core2 + h)
    one = now - sum(min(max(max(b[3], default=0) - LIMIT, 0), b[1]) for b in blocks)
    block = now - sum(max(b[1] - LIMIT, 0) for b in blocks)
    return {"now": now, "computing": sum(b[0] for b in blocks), "held": sum(b[1] for b in blocks), "first step": first, "pipeline": max(core, shown),
            "all at once": max(core2, end), "one <= 350": one, "block <= 350": block, "event_limit": now - sum(max(b[1] - LIMIT / 2, 0) * 7 / 8 for b in blocks), "longest block": max(b[1] for b in blocks)}


if __name__ == "__main__":
    from civ import BED
    log = BED / "runs" / sys.argv[1] / "c" / "RolloverProxy.log"
    rows = [model(b) for b in turns(log.read_text(errors="replace").splitlines()) if b]
    if not rows: sys.exit("no complete turn: needs event_diag=on and turn_log=on")
    for k in rows[0]:
        v = [r[k] for r in rows]
        print(f"{k:14}{sum(v) / len(v) / 1e3:6.2f} s   " + " ".join(f"{x / 1e3:5.2f}" for x in v))
