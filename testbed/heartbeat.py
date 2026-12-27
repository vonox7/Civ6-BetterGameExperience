#!/usr/bin/env python3
"""For the orchestrator: is there PROGRESS? A process that runs proves nothing: on 2026-12-27 a match crawled for 25 minutes unseen.

    python3 testbed/heartbeat.py [minutes, 12]     run it in the background, its end is the wake-up call; start it again each time

Ends with exit code 1 as soon as something stands still, else after `minutes`, and prints the state either way:
no run finished and no turn of the AI match for STILL seconds, the lock held by one run for HELD seconds, a pace of the AI match
above SLOW seconds a turn, a turn that needed a push, a new crash report.
"""
import os
import re
import subprocess
import sys
import time

import civ

STILL, HELD, SLOW, PUSH = 480, 900, 20, re.compile(r"had ended, on again|: slow|FAILED|GAVE UP|GAP")
RUNS, GROW, LOCK = civ.BED / "runs/RUNS.md", civ.BED / "ai_game/grow.log", civ.BED / "measuring.lock"


def drivers():
    out = subprocess.run(["ps", "-axo", "pid=,etime=,command="], capture_output=True, text=True).stdout
    return [l.strip()[:170] for l in out.splitlines() if "/zsh" not in l and re.search(r"Python -u testbed/|Python testbed/civ\.py|Python -u .*testbed/tools/", l)]


def elapsed(line):
    """Seconds since the start of a line of drivers(): `pid [[dd-]hh:]mm:ss command`."""
    days, _, clock = line.split()[1].rpartition("-")
    seconds = 0
    for part in clock.split(":"):
        seconds = seconds * 60 + int(part)
    return int(days or 0) * 86400 + seconds


def age(path):
    return time.time() - path.stat().st_mtime if path.exists() else 1e9


def problems(began, grow_at):
    found, active = [], drivers()
    # A break before the first run is no standstill: count from the start of the oldest run at the earliest.
    still = min([age(RUNS), age(GROW), max(map(elapsed, active), default=0)])
    if still > STILL:
        found.append(f"nothing finished for {still / 60:.0f} min, though {len(active)} runs are on")
    owner = LOCK.read_text().split(maxsplit=1) if LOCK.exists() else []
    if owner and any(l.split()[0] == owner[0] for l in active) and age(LOCK) > HELD:
        found.append(f"lock held for {age(LOCK) / 60:.0f} min: {' '.join(owner)}")
    new = GROW.read_text(errors="replace")[grow_at:].splitlines() if GROW.exists() else []
    pushed = [l for l in new if PUSH.search(l)]
    if len(pushed) > 1:
        found.append(f"the AI match needs pushing, {len(pushed)} times: {pushed[-1][:150]}")
    pace = [float(m[1]) for l in new if (m := re.search(r"turn \d+: ([\d.]+) s", l))]
    if len(pace) >= 3 and sorted(pace[-5:])[len(pace[-5:]) // 2] > SLOW:
        found.append(f"the AI match is slow: {pace[-5:]} s a turn")
    found += [f"crash report {r.name}" for r in civ.reports_since(began)]
    return found


def main():
    minutes, began = float(sys.argv[1]) if len(sys.argv) > 1 else 12, time.time()
    grow_at = GROW.stat().st_size if GROW.exists() else 0
    while not (found := problems(began, grow_at)) and time.time() < began + 60 * minutes:
        time.sleep(20)
        if GROW.exists() and GROW.stat().st_size < grow_at:
            grow_at = 0  # A new match.
    print("PROBLEM:" if found else "all moving", *found, sep="\n  ")
    print("runs on:", *drivers(), sep="\n  ")
    print("last runs:", *RUNS.read_text().splitlines()[-6:], sep="\n  ")
    if GROW.exists():
        print("AI match:", *[l[:120] for l in GROW.read_text(errors="replace").splitlines()[-2:]], sep="\n  ")
    sys.exit(bool(found))


if __name__ == "__main__":
    main()
