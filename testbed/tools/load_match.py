#!/usr/bin/env python3
"""load_match.py <build folder of mac-loading-pauses> [save]: does a match stay equal when its games load at different speeds?

a keeps the pause of the loading screen (pause_chargement=off), b has it shortened (the default). A new match, or `save` resumed; 6 turns;
b leaves, joins again (its game loads the running match); 7 more turns. `play` compares the state of both games every turn.
At the end the synchronized random numbers (RandCalls.csv) of all whole turns are compared: at least 10 turns, all equal, or it fails.
NOT RUN YET (written 2026-12-28).
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ  # noqa: E402
from tools.load_times import loads, settings  # noqa: E402

BEFORE, AFTER, WANTED = 6, 7, 10
SHORTENED = "sleep(s) of 500 ms shortened"


def main(build, save=None):
    build = Path(build).resolve()
    civ.quiet(civ.ALL)
    for p in civ.ALL:
        p.stop()
        p.setup()
    old = {civ.A: settings(civ.A, pause_chargement="off"), civ.B: settings(civ.B, pause_chargement="on")}
    result = "not finished"
    try:
        if save:
            civ.resume(save, "ab", build)
        else:
            civ.start(build)
            civ.lobby()
            civ.launch()
        first = civ.need_turn()
        pictures = civ.new_run("load-match")
        picture = lambda name: [(pictures / f"{name}-{p.name}.png").write_bytes(p.shot().read_bytes()) for p in civ.ALL]
        picture("start")
        result = civ.play(BEFORE)
        if result == "ok":
            civ.rejoin("none", 0, build)
            picture("rejoined")
            result = civ.play(AFTER)
        for p in civ.ALL:
            log = (p.bge / "RolloverProxy.log").read_text(errors="replace")
            print(p.name, *[line for line in log.splitlines() if "load: " in line], sep="\n  ")
            print(p.name, len(loads(p)), "loads finished")
            if (SHORTENED in log) != (p is civ.B):
                result += f"; WORTHLESS: the setting did not take effect in {p.name}"
        compared, different = civ.random_differs([p.logs for p in civ.ALL])
        compared = [t for t in compared if t >= first]
        different = [d for d in different if d[0] >= first]
        print("random numbers compared on turns", *compared)
        for d in different:
            print(civ.random_line(d))
        if different or len(compared) < WANTED:
            result += f"; FAILED: {len(different)} of {len(compared)} turns differ, {WANTED} equal ones wanted"
    finally:
        for p in civ.ALL:
            p.stop()
            (p.bge / "rollover_proxy.cfg").write_text(old[p])
        civ.restore_preference()
        print("result:", result)
    return result != "ok"


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    sys.exit(main(*sys.argv[1:]))
