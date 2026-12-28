"""On which turns did the games of a match draw different random numbers? Only whole turns, see civ.draws. The resolutions of the World Congress come from the same numbers,
at the end of its turn.

    python3 testbed/tools/rand_turns.py <run folder> [...]"""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
for run in map(Path, sys.argv[1:]):
    logs = [run / g / "Logs" for g in "abd" if (run / g / "Logs").exists()]
    print(run.name, civ.random_summary(logs))
    for found in civ.random_differs(logs)[1]: print("  ", civ.random_line(found))
