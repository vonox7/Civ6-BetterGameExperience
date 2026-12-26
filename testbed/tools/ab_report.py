#!/usr/bin/env python3
"""Audit an ab.sh series comparing the three perf-v2 options on one build.

    python3 testbed/tools/ab_report.py "$T/perf/ab2.txt" multi_t76 5 3

Use the first variant as control. Pair within each round only. Check the
archives against the series file and RUNS.md. Installation logs show which
options loaded. Matching state.lua output covers only what it records.
"""
from collections import Counter
import hashlib
from pathlib import Path
import re
from statistics import mean
import sys

RUNS = Path.home() / "Library/Application Support/BetterGameExperience/testbed/runs"


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def installed(log, cfg):
    options = dict(field.split("=", 1) for field in cfg.split(",") if field)
    parallel = options.get("parallel_saves", "on") == "on"
    quick = options.get("quick_updates", "on") == "on"
    speed = int(options.get("event_speed", "1"))
    check("jobs: sent through the queue" in log, "job queue missing")
    check(("saves: compressed by several threads" if parallel else "saves: compressed by one thread") in log,
          "parallel_saves setting missing")
    if parallel:
        check(re.search(r"saves: \d+ bytes compressed to", log), "no parallel save observed")
    check(("next player: asked for as soon as" if quick else "next player: asked for a frame later") in log,
          "quick_updates setting missing")
    speeds = re.findall(r"animations that hold up a turn: (\d+) times faster", log)
    check(speeds == ([] if speed == 1 else [str(speed)]) and "event speed:" not in log, "wrong event_speed")


def audit(line, run, row, build, name, cfg, turns):
    result, count, _, _, others, _, bge, note = row
    check(result == "ok" and (run / "result").read_text().strip() == "ok", "run failed")
    check(not others, f"other games open at end: {others}")
    check(bge == (build + " " + cfg.replace(",", " ")).strip(), "wrong build or switches")
    check(note == f"bbg-pr690; {name}: {cfg}".strip(), "unexpected BBG or variant")
    check(not (run / "profile.bin").exists(), "profiled")
    installed((run / "c/RolloverProxy.log").read_text(errors="replace"), cfg)
    times = (run / "turns.csv").read_text().splitlines()[1:]
    labels = re.findall(r" (\d+):([\d.]+) s\b", line)
    check(len(labels) == len(times) == int(count) == turns, "wrong turn count")
    first = int(labels[0][0])
    check(labels == [(str(first + i), value) for i, value in enumerate(times)], "wrong turn list")
    state = (run / "c.state").read_text().removesuffix("\n")
    check(state.startswith(f"turn {first + turns + 1}\nplayer ") and re.search(r"\nplots \d+$", state),
          "state truncated or not from the human player's turn after autoplay")
    digest = hashlib.sha256(state.encode()).hexdigest()[:12]
    check(f"state: {digest} " in line, "state hash mismatch")
    return mean(map(float, times)), state


def report(path, save, turns, rounds):
    index = {}
    for line in (RUNS / "RUNS.md").read_text().splitlines():
        if line.startswith("| ") and "-bench-" in line:
            key, *row = [part.strip() for part in line.strip("|").split("|")]
            index[key] = row
    lines = path.read_text().splitlines()
    variants, seen, values = {}, set(), []
    losses = Counter()
    previous = None
    finished = lines[-1:] == ["DONE"]
    check(not any(line in ("DONE", "INCOMPLETE") for line in lines[:-1]), "multiple series in one file")
    for line in lines:
        if line.startswith("# "):
            header = re.fullmatch(r"# (\S+) = (builds/.+\)) ?(.*)", line)
            check(header, "missing build metadata")
            name, build, cfg = header.groups()
            check(name not in variants and not values, "multiple series in one file")
            variants[name] = (build, cfg)
            continue
        if line in ("DONE", "INCOMPLETE"):
            break
        name, load, *_ = line.split()
        build, cfg = variants[name]
        match = re.search(r"run: .*/(\d{4}-\d{6}-bench-\S+)", line)
        number = match[1] if match else "-"
        # Collapse consecutive retries of one variant. Each control starts a fresh round.
        if name != previous:
            if name == next(iter(variants)):
                values.append({})
            check(values and len(values[-1]) < len(variants) and name == list(variants)[len(values[-1])],
                  "unexpected variant order")
            values[-1][name] = None
        previous = name
        check(values[-1][name] is None, "duplicate successful run")
        try:
            check(match and f"result: ok, {turns} turns," in line and not re.search(r"exit=[1-9]", line),
                  "failed or not archived")
            check(number.endswith("-bench-" + save) and number not in seen, "wrong save or duplicate run")
            seen.add(number)
            seconds, state = audit(line, RUNS / number, index[number], build, name, cfg, turns)
            print(f"{number} {name:8} {load} {seconds:.3f}s {hashlib.sha256(state.encode()).hexdigest()[:12]}")
            values[-1][name] = seconds, state
        except (OSError, KeyError, ValueError) as error:
            losses[name] += 1
            print(f"{number} {name} lost: {error}")
    check(len(variants) >= 2 and len({build for build, cfg in variants.values()}) == 1, "expected one build")
    control, *options = variants
    complete = finished and len(values) == rounds
    for name in variants:
        valid = [row[name] for row in values if row.get(name)]
        complete &= len(valid) == rounds
        times = f"{mean(value[0] for value in valid):.3f}s" if valid else "-"
        print(f"{name}: valid {len(valid)}/{rounds}, lost {losses[name]}, mean {times}, states {len({v[1] for v in valid})}")
    for name in options:
        pairs = [(r[control][0], r[name][0]) for r in values
                 if r.get(control) and r.get(name) and r[control][1] == r[name][1]]
        complete &= len(pairs) == rounds
        if pairs:
            delta = [a - b for a, b in pairs]
            print(f"{name}: {len(pairs)}/{rounds} same-state pairs, {control} minus {name} (s/turn) "
                  f"{' '.join(f'{d:+.3f}' for d in delta)}, mean {mean(delta):+.3f}")
        else:
            print(f"{name}: no same-state pairs")
    if not complete:
        raise ValueError("incomplete series or mismatched pairs, inspect individual runs")


if __name__ == "__main__":
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    try:
        report(Path(sys.argv[1]), sys.argv[2], int(sys.argv[3]), int(sys.argv[4]))
    except (OSError, KeyError, ValueError) as error:
        sys.exit(str(error))
