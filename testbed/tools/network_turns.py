#!/usr/bin/env python3
"""Read the host's network log for the turns of one or more two-player play runs.

    python3 testbed/tools/network_turns.py 1226-183215-play

The network log rounds to seconds. A zero means the events share a second,
a dash means we never saw the event. A transfer on joining (NetSnapshot)
is separate from archive deltas at a turn boundary (NetSyncSnapshot).
"""
import csv
from datetime import datetime
from pathlib import Path
import re
import sys

RUNS = Path.home() / "Library/Application Support/BetterGameExperience/testbed/runs"


def transitions(lines):
    current = None
    joined = None
    for line in lines:
        if not (match := re.match(r"\[(.+?)\]\s+(.+)", line)):
            continue
        stamp, msg = match.groups()
        if m := re.match(r"Net SEND \(1\): size=(\d+): .*NetSnapshot :", msg):
            joined = int(m[1])
        elif m := re.match(r"Game Turn Ended: (\d+)", msg):
            if current is not None:
                yield number, current
            number = int(m[1])
            current = {"end": stamp, "join_bytes": joined or "-"}
            joined = None
        elif current is None:
            continue
        elif msg.startswith("StartGameSyncCheck"):
            current["check"] = stamp
        elif msg.startswith("GameSyncComplete"):
            current["synced"] = stamp
        elif m := re.match(r"Net RECV \(1\) :NetGameSyncCheck .*numAutoArchives=(\d+)", msg):
            current["archives"] = int(m[1])
        elif m := re.match(r"Net SEND \(1\): size=(\d+): .*NetSyncSnapshot : numDeltaArchives=(\d+)", msg):
            current["sync_bytes"], current["deltas"] = map(int, m.groups())
        elif msg.startswith("Game Turn: "):
            current["start"] = stamp
        elif "start" in current and msg.startswith("Player 0 set TurnActive 1"):
            current["active"] = stamp
            yield number, current
            current = None
    if current is not None:
        yield number, current


def elapsed(row, a, b):
    if a not in row or b not in row:
        return "-"
    return int((datetime.fromisoformat(row[b]) - datetime.fromisoformat(row[a])).total_seconds())


def report(run):
    with (run / "a/Logs/net_message_debug.log").open(errors="replace") as log:
        # A reload can leave several games in the log. Use the latest occurrence of a turn.
        rows = dict(transitions(log))
    print(run.name, (run / "result").read_text().strip())
    print("turn  play_s  join_bytes  archives  deltas  sync_bytes  sync_s  start_to_active_s  end_to_active_s")
    with (run / "turns.csv").open() as csvfile:
        for turn in csv.DictReader(csvfile):
            number = int(turn["turn"])
            row = rows.get(number, {})
            sizes = [row.get(k, "-") for k in ("join_bytes", "archives", "deltas", "sync_bytes")]
            print(f"{number:4} {turn['rollover_s']:>7} {sizes[0]:>11} {sizes[1]:>9} {sizes[2]:>7} {sizes[3]:>11}"
                  f" {elapsed(row, 'check', 'synced'):>7} {elapsed(row, 'start', 'active'):>18} {elapsed(row, 'end', 'active'):>16}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for name in sys.argv[1:]:
        report(RUNS / name)
