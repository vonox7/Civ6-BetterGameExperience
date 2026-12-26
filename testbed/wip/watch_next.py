# UNFINISHED, belongs to civ_next.py. Use ../watch.py.
#!/usr/bin/env python3
"""For the orchestrator: ends as soon as something needs a look, or after `minutes`, and prints the state either way.

    python3 watch.py [minutes, 15]      run it in the background: its end is the wake-up call
    python3 watch.py 0                  the state now

Looks at: games using CPU that nobody drives, one measured run holding the others up, runs waiting long, worktrees without
a commit or with a journal left behind, new crash reports, free disk space.
"""
import re
import shutil
import subprocess
import sys
import time

import civ

IDLE, HOLD, SILENT, EVERY = 120, 900, 2700, 20  # seconds
TOPICS = {"sync": "sync", "crash": "crash", "perf": "perf"}


def ps():
    out = subprocess.run(["ps", "-axo", "pid=,stat=,etime=,pcpu=,command="], capture_output=True, text=True).stdout
    rows = {}
    for line in out.splitlines():
        pid, stat, etime, cpu, command = line.split(None, 4)
        days, _, clock = etime.rpartition("-")
        seconds = sum(int(x) * 60 ** i for i, x in enumerate(reversed(clock.split(":")))) + int(days or 0) * 86400
        rows[int(pid)] = (stat, seconds, float(cpu.replace(",", ".")), command)
    return rows


def git(tree, *args):
    return subprocess.run(["git", "-C", str(tree), *args], capture_output=True, text=True).stdout.strip()


def look():
    """(lines on the state, problems)"""
    now, rows, lines, problems = time.time(), ps(), [], []
    for p in civ.EVERY:
        pid = p.pid()
        if not pid or pid not in rows:
            continue
        stat, age, cpu, _ = rows[pid]
        log = (p.home / "stdout.log").read_text(errors="replace")
        asked = [int(t) for t in re.findall(r"shim: \[(\d+)\] tuner close", log)]
        idle = int(now - asked[-1]) if asked else age
        frozen = stat.startswith("T")
        lines.append(f"game {p.name}: open {age // 60} min, {cpu:.0f} % CPU, last Lua request {idle} s ago{', frozen' if frozen else ''}")
        if idle > IDLE and cpu > 100 and not frozen:
            problems.append(f"game {p.name} uses {cpu:.0f} % CPU, nobody drives it for {idle} s")
    runs = {}  # pid -> (what, since when it has its turn)
    for f in (civ.BED / "active").glob("*"):
        if int(f.name) in rows:
            runs[int(f.name)] = (f.read_text().split(None, 1)[0], f.stat().st_mtime)
        else:
            f.unlink(missing_ok=True)  # Killed.
    for pid, (_, age, _, command) in rows.items():
        m = re.search(r"python\S* (?:-u )?\S*civ\.py (.*)", command, re.I)
        if not m or "zsh" in command or m.group(1).split()[0] in ("lua", "shot", "status", "stop"):
            continue
        how, since = runs.get(pid, ("waiting", now - age))
        minutes = int(now - since) // 60
        lines.append(f"run ({how}, {minutes} min) {m.group(1)[:70]}")
        if how == "alone" and now - since > HOLD or how == "waiting" and now - since > HOLD:
            problems.append(f"`{m.group(1)[:50]}`: {how} for {minutes} min")
    for topic, name in TOPICS.items():
        tree = civ.HERE.parent.parent / f"civ-6-bge-{topic}"
        if not tree.exists():
            continue
        commit = int(now - int(git(tree, "log", "-1", "--format=%ct") or 0))
        journal = int(now - (tree / f"testbed/journal/{name}.md").stat().st_mtime) if (tree / f"testbed/journal/{name}.md").exists() else None
        lines.append(f"{topic}: last commit {commit // 60} min ago, journal " + (f"{journal // 60} min ago" if journal is not None else "none")
                     + f", {len(git(tree, 'status', '--porcelain').splitlines())} files not committed: {git(tree, 'log', '-1', '--format=%s')[:70]}")
        if commit > SILENT:
            problems.append(f"{topic}: no commit for {commit // 60} min")
        if journal is None or journal > SILENT:
            problems.append(f"{topic}: journal not written")
    free = shutil.disk_usage(civ.BED).free // 10 ** 9
    lines.append(f"load {__import__('os').getloadavg()[0]:.0f}, {free} GB free")
    if free < 20:
        problems.append(f"only {free} GB free")
    index = civ.BED / "runs/RUNS.md"
    if index.exists():
        lines += ["last runs:"] + index.read_text().splitlines()[-6:]
    return lines, problems


def main():
    minutes = float(sys.argv[1]) if len(sys.argv) > 1 else 15
    end, before = time.time() + 60 * minutes, set()
    _, known = look() if minutes else ([], [])
    # What is wrong at the start is told at the end, not at once: the orchestrator knows it already.
    known = {re.sub(r"\d+", "", x) for x in known}
    while True:
        lines, problems = look()
        found = {re.sub(r"\d+", "", x) for x in problems}
        lasting = (found & before) - known  # Twice in a row.
        if lasting or time.time() >= end:
            print(time.strftime("%H:%M"), "PROBLEM" if lasting else "review", *(f"  ! {x}" for x in problems), *lines, sep="\n")
            return
        before, known = found, known & found
        time.sleep(EVERY)


main()
