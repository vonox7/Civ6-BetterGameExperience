"""Audit synthetic archives without running Civ or reading personal data."""
from contextlib import redirect_stdout
import hashlib
from io import StringIO
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import ab_report


class Archive(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        mock = patch.object(ab_report, "RUNS", self.root)
        mock.start()
        self.addCleanup(mock.stop)
        self.series = self.root / "series.txt"
        self.index = self.root / "RUNS.md"
        self.build = "builds/perf-v2 (perf-v2, source abcdef0)"
        self.lines = []
        self.rows = []
        self.variants = {"off": "parallel_saves=off,quick_updates=off", "quick": "parallel_saves=off"}
        for name, cfg in self.variants.items():
            self.lines.append(f"# {name} = {self.build} {cfg}")

    def append(self, name, seconds, plots=1, others=""):
        cfg = self.variants[name]
        key = f"1226-1800{len(self.rows):02}-bench-save"
        run = self.root / key
        (run / "c").mkdir(parents=True)
        mode = "as soon as" if name == "quick" else "a frame later"
        (run / "c/RolloverProxy.log").write_text(
            "jobs: sent through the queue\nsaves: compressed by one thread\nnext player: asked for " + mode)
        (run / "result").write_text("ok\n")
        (run / "turns.csv").write_text(f"rollover_s\n{seconds}\n")
        state = f"turn 3\nplayer 0\nplots {plots}"
        (run / "c.state").write_text(state + "\n")
        digest = hashlib.sha256(state.encode()).hexdigest()[:12]
        self.lines.append(f"{name} load=6 2:{seconds} s state: {digest} result: ok, 1 turns, run: {run} ")
        self.rows.append(f"| {key} | ok | 1 | {seconds} | 6 | {others} | testbed@abcdef0 | "
                         f"{self.build} {cfg.replace(',', ' ')} | bbg-pr690; {name}: {cfg} |")
        return run

    def audit(self, rounds=1):
        self.series.write_text("\n".join(self.lines + ["DONE"]))
        self.index.write_text("\n".join(self.rows))
        self.output = StringIO()
        with redirect_stdout(self.output):
            ab_report.report(self.series, "save", 1, rounds)

    def test_retry(self):
        self.lines.append("off load=5 failed: menu")
        self.append("off", "1.25")
        self.append("quick", "1.00")
        self.audit()
        self.assertIn("lost 1", self.output.getvalue())
        self.assertIn("mean +0.250", self.output.getvalue())

    def test_state_diff(self):
        self.append("off", "1.25")
        self.append("quick", "1.00", plots=2)
        with self.assertRaises(ValueError):
            self.audit()
        self.assertIn("no same-state pairs", self.output.getvalue())

    def test_bad_round_does_not_shift_pairs(self):
        self.append("off", "1.00", others="e")
        self.append("quick", "0.10")
        self.append("off", "2.00")
        self.append("quick", "1.50")
        with self.assertRaises(ValueError):
            self.audit(2)
        self.assertIn("1/2 same-state pairs", self.output.getvalue())
        self.assertIn("mean +0.500", self.output.getvalue())

    def test_hook_absent(self):
        self.append("off", "1.25")
        run = self.append("quick", "1.00")
        (run / "c/RolloverProxy.log").write_text("jobs: sent through the queue")
        with self.assertRaises(ValueError):
            self.audit()
        self.assertIn("setting missing", self.output.getvalue())


if __name__ == "__main__":
    unittest.main()
