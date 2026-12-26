#!/usr/bin/env python3
"""For the orchestrator: ends as soon as something needs a look, or after `minutes`, and prints the state either way.

    python3 watch.py [minutes, 15]      run it in the background: its end is the wake-up call
    python3 watch.py 0                  the state now, including crashes in the last 15 minutes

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
TOPICS = ("sync", "crash", "perf")
# These call quiet() at the start. Only these can wait for measuring.lock.
MEASURED = {"bench", "play", "grow", "reload_test", "rejoin_test", "new_save"}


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


def drivers(rows, now, lines, problems):
    lock = civ.BED / "measuring.lock"
    holder = lock.read_text().split(None, 1) if lock.exists() else []
    owner = int(holder[0]) if holder and holder[0].isdigit() else None
    measured = {}
    for pid, (_, age, _, command) in rows.items():
        # Match the interpreter, not a shell whose arguments mention the same command.
        m = re.match(r"(?:\S*/)?python[\d.]*\s+(?:-\w+\s+)*(?:\S*/)?civ\.py\s+(\w+)(.*)", command, re.I)
        if not m or m[1] in ("lua", "shot", "status", "stop"):
            continue
        args = (m[1] + m[2]).split(" /", 1)[0][:70]
        if m[1] in MEASURED:
            measured[pid] = args
        lines.append(f"run {'(measuring) ' if pid == owner else ''}{args}: {age // 60} min")
    # grow can legitimately run for hours alone. It releases the lock between saves.
    if owner in measured and len(measured) > 1:
        held = now - lock.stat().st_mtime
        if held > HOLD:
            problems.append(f"`{measured[owner]}` keeps the others waiting, lock held for {int(held) // 60} min")


def look():
    """(lines on the state, problems)"""
    now, rows, lines, problems = time.time(), ps(), [], []
    for p in civ.EVERY:
        pid = p.pid()
        if not pid or pid not in rows:
            continue
        stat, age, cpu, _ = rows[pid]
        try:
            log = (p.home / "stdout.log").read_text(errors="replace")
        except FileNotFoundError:
            log = ""
        asked = [int(t) for t in re.findall(r"shim: \[(\d+)\] tuner close", log)]
        idle = int(now - asked[-1]) if asked else age
        frozen = stat.startswith("T")
        lines.append(f"game {p.name}: open {age // 60} min, {cpu:.0f} % CPU, last Lua request {idle} s ago{', frozen' if frozen else ''}")
        if idle > IDLE and cpu > 100 and not frozen:
            problems.append(f"game {p.name} uses {cpu:.0f} % CPU, nobody drives it for {idle} s")
    drivers(rows, now, lines, problems)
    for topic in TOPICS:
        tree = civ.HERE.parent / ".worktrees" / topic
        if not tree.exists():
            problems.append(f"{topic}: missing worktree")
            continue
        commit = int(now - int(git(tree, "log", "-1", "--format=%ct") or 0))
        path = tree / f"testbed/journal/{topic}.md"
        journal = int(now - path.stat().st_mtime) if path.exists() else None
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
    start = time.time()
    end, before = start + 60 * minutes, set()
    _, known = look() if minutes else ([], [])
    # What is wrong at the start is told at the end, not at once: the orchestrator knows it already.
    known = {re.sub(r"\d+", "", x) for x in known}
    while True:
        lines, problems = look()
        # A report is already evidence of a crash. Don't wait for two polls.
        reports = civ.reports_since(start if minutes else start - 900)
        problems += [f"new crash report: {r.name}" for r in sorted(reports)]
        found = {re.sub(r"\d+", "", x) for x in problems}
        lasting = (found & before) - known  # Twice in a row.
        if reports or lasting or time.time() >= end:
            print(time.strftime("%H:%M"), "PROBLEM" if reports or lasting else "review", *(f"  ! {x}" for x in problems), *lines, sep="\n")
            return
        before, known = found, known & found
        time.sleep(EVERY)


if __name__ == "__main__":
    main()
