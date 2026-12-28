"""Offline tests for speed_series.sh, with the real ab.sh and ab_report.py. The fake civ.py never opens a game."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

# In place of python3: civ.py is replaced, everything else runs as it is.
PYTHON = f"""#!/bin/bash
if [[ $1 == *civ.py ]]; then shift; exec {sys.executable} "$HOME/fake.py" "$@"; fi
exec {sys.executable} "$@"
"""
CIV = """import hashlib, os, sys, time
from pathlib import Path
H = Path.home(); T = H / "Library/Application Support/BetterGameExperience/testbed"; mode = os.environ["MODE"]
assert os.environ.get("CIV_BENCH") == "c" or sys.argv[1] == "stop"
with open(H / "calls", "a") as f: f.write(" ".join(sys.argv[1:3]) + "\\n")
if sys.argv[1] == "stop": sys.exit(sys.argv[2] != "c")
if mode == "hang": time.sleep(30)
n = len((H / "calls").read_text().splitlines()); turns = int(sys.argv[3])
cfg = (T / "c/bge/rollover_proxy.cfg").read_text().split()[2:]
name = f"1226-{n:06}-bench-{sys.argv[2]}"; run = T / "runs" / name; (run / "c").mkdir(parents=True)
log = ["jobs: sent through the queue"]
log += ["saves: compressed by one thread"] if "parallel_saves=off" in cfg else ["saves: compressed by several threads", "saves: 9 bytes compressed to 3"]
if not (mode == "nohook" and "quick_updates=off" not in cfg):
    log.append("next player: asked for " + ("a frame later" if "quick_updates=off" in cfg else "as soon as"))
if "event_speed=8" in cfg: log.append("animations that hold up a turn: 8 times faster")
(run / "c/RolloverProxy.log").write_text("\\n".join(log))
state = f"turn {77 + turns}\\nplayer 0\\nplots {n if mode == 'states' else 1}"
(run / "c.state").write_text(state + "\\n"); (run / "result").write_text("ok\\n")
(run / "turns.csv").write_text("rollover_s\\n" + "2.00\\n" * turns)
with open(T / "runs/RUNS.md", "a") as f:
    f.write(f"| {name} | ok | {turns} | 2.00 | 3 |  | x | builds/perf-v2 (perf-v2, source 0a54f43 testbed-perf) {' '.join(cfg)} | bbg-pr690; {os.environ['CIV_NOTE']} |\\n")
for i in range(turns): print(f"turn {76 + i}: 2.00 s")
print("state:", hashlib.sha256(state.encode()).hexdigest()[:12])
print(f"result: ok, {turns} turns, mean 2.00 s, total 9 s\\nrun: {run}")
"""
PMSET = """#!/bin/bash
if [[ $* == "-g batt" ]]; then
    [[ -e "$HOME/calls" ]] && BATTERY=${LATER:-$BATTERY}
    echo "Now drawing from '$SOURCE Power'"; echo " -InternalBattery-0 $BATTERY%; discharging"
else echo " powermode $POWERMODE"; fi
"""
PGREP = """#!/bin/bash
if [[ $1 == -f ]]; then exit "$OTHER_CIV"; fi
exit "$GAMES"
"""


class SpeedSeries(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = home = Path(tmp.name)
        self.bed = home / "Library/Application Support/BetterGameExperience/testbed"
        for folder in ("c/bge", "builds/perf-v2", "saves", "perf", "bin"):
            (self.bed / folder if folder != "bin" else home / folder).mkdir(parents=True)
        (self.bed / "builds/perf-v2/VERSION").write_text("perf-v2, source 0a54f43 testbed-perf\n")
        (self.bed / "saves/multi_t76.Civ6Save").touch()
        self.cfg = self.bed / "c/bge/rollover_proxy.cfg"
        self.cfg.write_text("prior config\n")
        (home / "fake.py").write_text(CIV)
        for name, text in (("python3", PYTHON), ("pmset", PMSET), ("pgrep", PGREP), ("caffeinate", "#!/bin/bash\n")):
            (home / "bin" / name).write_text(text)
            (home / "bin" / name).chmod(0o755)
        self.command = ["bash", str(Path(__file__).with_name("speed_series.sh").resolve())]
        self.env = dict(os.environ, HOME=str(home), PATH=f"{home}/bin:/usr/bin:/bin:/usr/sbin:/sbin", MODE="ok", POWERMODE="0",
                        SOURCE="Battery", BATTERY="84", GAMES="1", OTHER_CIV="1", SPEED_POLL="0.05")

    def run_it(self, **env):
        return subprocess.run(self.command, env=dict(self.env, **env), capture_output=True, text=True, timeout=60)

    def calls(self):
        path = self.home / "calls"
        return path.read_text().splitlines() if path.exists() else []

    def clean(self):
        self.assertEqual(self.cfg.read_text(), "prior config\n")
        self.assertFalse(Path(str(self.cfg) + ".ab").exists())
        self.assertEqual(self.calls()[-1], "stop c")

    def test_complete(self):
        result = self.run_it()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.calls().count("bench multi_t76"), 14)
        report = (self.bed / "perf/ab2_report.txt").read_text()
        for name in ("saves", "quick", "speed8"):
            self.assertIn(f"{name}: 3/3 same-state pairs", report)
        self.clean()
        self.assertEqual(self.run_it().returncode, 2)  # ab2.txt exists now

    def test_refusals_touch_nothing(self):
        for env in (dict(GAMES="0"), dict(GAMES="3"), dict(OTHER_CIV="0"), dict(POWERMODE="1"), dict(POWERMODE=""), dict(BATTERY="49")):
            with self.subTest(env):
                self.assertEqual(self.run_it(**env).returncode, 2)
                self.assertEqual(self.calls(), [])
                self.assertEqual(list((self.bed / "perf").iterdir()), [])
        (self.bed / "perf/ab2.txt").touch()
        self.assertEqual(self.run_it().returncode, 2)
        self.assertEqual(self.calls(), [])

    def test_missing_hook_ends_after_trial(self):
        self.assertEqual(self.run_it(MODE="nohook").returncode, 1)
        self.assertEqual(self.calls().count("bench multi_t76"), 2)
        self.assertFalse((self.bed / "perf/ab2.txt").exists())
        self.clean()

    def test_different_states_reach_the_report(self):
        result = self.run_it(MODE="states")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.calls().count("bench multi_t76"), 14)
        self.assertIn("saves: no same-state pairs", result.stdout)
        self.clean()

    def test_battery_falls(self):
        result = self.run_it(MODE="hang", LATER="24")
        self.assertEqual(result.returncode, 3, result.stderr)
        self.assertIn("battery at 24%", result.stderr)
        self.clean()

    def test_terminated(self):
        with subprocess.Popen(self.command, env=dict(self.env, MODE="hang"), stdout=subprocess.DEVNULL) as series:
            for _ in range(200):
                if self.calls():
                    break
                time.sleep(0.02)
            series.terminate()
            self.assertEqual(series.wait(timeout=10), 143)
        self.clean()


if __name__ == "__main__":
    unittest.main()
