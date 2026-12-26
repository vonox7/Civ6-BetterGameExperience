#!/usr/bin/env python3
"""Check archived rejoin_test runs with no process restart, using the first play folder after each rejoin.

    python3 testbed/tools/rejoin_camps.py --away 1 1226-182449-play
    python3 testbed/tools/rejoin_camps.py --before 2 --away 1 --shuffle /path/to/1226-123456-play

Use --shuffle for BBG #690. Installed BBG logs the AddBarbCamps call but not its terrain draws.
Requires a save already in the phase where BBG checks camps every turn. Exit 0 requires a clean
game and camp evidence in every phase. This checks calls, not successful placement of a camp.
"""
import argparse
import csv
import re
from collections import defaultdict
from pathlib import Path

RUNS = Path.home() / "Library/Application Support/BetterGameExperience/testbed/runs"
CHECK = "BBG - Check_Barbarians()"
ADD = "BBG - AddBarbCamps()"
SHUFFLE = "Shuffling table entry - Lua"


def draws(path):
    events = defaultdict(list)
    with path.open(errors="replace") as f:
        for row in csv.reader(f, skipinitialspace=True):
            if len(row) == 6 and row[5] in (CHECK, ADD, SHUFFLE):
                events[int(row[0])].append((row[5], int(row[1]), *row[2:5]))
    return events


def inspect(run, before, away, shuffle):
    result = (run / "result").read_text().strip()
    with (run / "turns.csv").open() as f:
        turns = [int(row["turn"]) for row in csv.DictReader(f)]
    # play compares at the start of each turn, before writing its rollover. A desync
    # stops before that write. The next turn after the last good rollover is unchecked.
    if match := re.match(r"DESYNC at turn (\d+)", result):
        turns.append(int(match[1]))
    elif result != "ok":
        return "FAILED", result
    if not turns or turns != list(range(turns[0], turns[-1] + 1)):
        raise ValueError("missing or nonconsecutive compared turns")
    joined = turns[0]
    left = joined - away
    a, b = [draws(run / p / "Logs/RandCalls.csv") for p in "ab"]
    issues, summary = [], []
    for phase, span in (("before", range(left - before + 1, left + 1)),
                        ("away", range(left + 1, joined + 1)),
                        ("after", range(joined + 1, turns[-1] + 1))):
        if phase == "away" and not away:
            continue
        covered = False
        counts = []
        for turn in span:
            rows = a[turn]
            if phase == "away":
                if b[turn]:
                    issues.append(f"b still drawing at {turn}")
            elif rows != b[turn]:
                issues.append(f"a/b calls differ at {turn}")
            labels = [r[0] for r in rows]
            if labels.count(CHECK) != 1 or labels.count(ADD) > 1:
                issues.append(f"missing or repeated camp check at {turn}")
            ranges = [r[1] for r in rows if r[0] == SHUFFLE]
            if shuffle and ADD in labels:
                complete = ranges and ranges == list(range(len(ranges), 0, -1))
                if not complete or labels.index(SHUFFLE) < labels.index(ADD):
                    issues.append(f"missing or incomplete shuffle at {turn}")
            if shuffle and ranges and ADD not in labels:
                issues.append(f"unattributed shuffle at {turn}")
            covered |= ADD in labels
            counts.append(f"{turn}={labels.count(ADD)}/{len(ranges)}")
        if not covered:
            issues.append(f"no AddBarbCamps {phase}")
        summary.append(f"{phase} " + " ".join(counts))
    status = "DESYNC" if result != "ok" else "INCONCLUSIVE" if issues else "PASS"
    return status, " | ".join([result, *summary, *issues])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--before", type=int, default=1)
    parser.add_argument("--away", type=int, required=True)
    parser.add_argument("--shuffle", action="store_true")
    parser.add_argument("runs", type=Path, nargs="+")
    args = parser.parse_args()
    if args.before < 1 or args.away < 0:
        parser.error("before must be positive and away nonnegative")
    print("Host turn=AddBarbCamps/shuffle draws. Both sides compared except while away.")
    failed = False
    for run in args.runs:
        try:
            status, report = inspect(run if run.is_dir() else RUNS / run, args.before, args.away, args.shuffle)
        except (OSError, ValueError, KeyError, csv.Error) as error:
            status, report = "ERROR", str(error)
        print(run.name, status, report)
        failed |= status != "PASS"
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
