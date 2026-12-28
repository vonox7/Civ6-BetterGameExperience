"""Adds up the lines of slow_log=<ms> over all runs: what held the end of a turn longer than the limit. No game is started.

    python3 testbed/tools/slow_sum.py [part of a run's name] [from MMDD-HHMMSS]

One row for each cause with its unit or event type: how often, median, maximum, and the run and turn of the maximum. Then the
sums of all causes in seconds a turn, from the summary lines. Logs of older builds have no such lines and are skipped.
"""
import re, statistics, sys
from collections import defaultdict
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

CASE = re.compile(r"slow: turn (-?\d+) player (-?\d+) ms=(\d+) (animation|event|computing|handover|autosave|main thread|screen|other player|unknown)\b ?(.*)")
TURN = re.compile(r"slow turn: turn (-?\d+) wait=(\d+)((?: \w+=\d+)*) lines=(\d+) more=(\d+)")


def kind(cause, rest):
    """Cause with what tells its cases apart: the units of a fight, the type of an event, the state of a pause."""
    units, event = re.findall(r"unit=(\S+)", rest), re.search(r"type=(\S+)", rest)
    if cause in ("animation", "event"): return " ".join([cause, event[1] if event else "?", " + ".join(units)]).strip()
    if cause in ("main thread", "autosave"): return f"{cause} {rest}".strip()
    if cause == "unknown": return "unknown " + re.sub(r" active=.*", "", rest)
    return cause


def read(logs):
    """(cases {kind: [(ms, run, turn)]}, turns [(run, turn, wait, {cause: ms}, more)]) of (run, text) pairs."""
    cases, turns = defaultdict(list), []
    for run, text in logs:
        for line in text.splitlines():
            if m := CASE.search(line): cases[kind(m[4], m[5])].append((int(m[3]), run, int(m[1])))
            elif m := TURN.search(line):
                turns.append((run, int(m[1]), int(m[2]), {k: int(v) for k, v in re.findall(r"(\w+)=(\d+)", m[3])}, int(m[5])))
    return cases, turns


if __name__ == "__main__":
    from civ import BED
    part, since = (sys.argv[1:] + ["", ""])[:2]
    logs = sorted(l for l in (BED / "runs").glob("*/**/RolloverProxy.log") if part in str(l.relative_to(BED / "runs")) and str(l.relative_to(BED / "runs")) >= since)
    cases, turns = read((l.relative_to(BED / "runs").parts[0], l.read_text(errors="replace")) for l in logs)
    print(f"{'n':>5} {'median':>7} {'max':>7}  what, run and turn of the maximum")
    for what, c in sorted(cases.items(), key=lambda i: -sum(x[0] for x in i[1])):
        top = max(c)
        print(f"{len(c):5} {statistics.median(x[0] for x in c):7.0f} {top[0]:7}  {what}  ({top[1]}, turn {top[2]})")
    if turns:
        sums = defaultdict(int)
        for t in turns:
            for k, v in t[3].items(): sums[k] += v
        print(f"\n{len(turns)} turns of {len({t[0] for t in turns})} runs, {sum(t[2] for t in turns) / len(turns) / 1e3:.2f} s a turn: "
              + ", ".join(f"{k} {v / len(turns) / 1e3:.2f}" for k, v in sorted(sums.items(), key=lambda i: -i[1])) + f"; {sum(t[4] for t in turns)} cases over the limit of lines")
