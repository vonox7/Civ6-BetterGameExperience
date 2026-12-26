"""Offline checks for tools/rejoin_camps.py. Run with python3 -m unittest discover -s testbed."""
import tempfile
import unittest
from pathlib import Path

from tools import rejoin_camps as camps


class RejoinCampsTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.run_dir = Path(folder.name)
        (self.run_dir / "turns.csv").write_text("turn,rollover_s\n6,1\n7,1\n8,1\n")
        (self.run_dir / "result").write_text("ok\n")

    def check(self, absent=6, adds=(4, 6, 7), bad_seed=None, missing=None, no_shuffle=None):
        for player in "ab":
            logs = self.run_dir / player / "Logs"
            logs.mkdir(parents=True, exist_ok=True)
            with (logs / "RandCalls.csv").open("w") as f:
                for turn in range(4, 10):
                    if turn == missing or (player == "b" and turn == absent):
                        continue
                    f.write(f"{turn}, 100, 8, 1, sync, {camps.CHECK}\n")
                    if turn in adds:
                        f.write(f"{turn}, 100, 9, 2, sync, {camps.ADD}\n")
                        if turn != no_shuffle:
                            seed = 4 if turn == bad_seed and player == "b" else 3
                            f.write(f"{turn}, 1, 0, {seed}, sync, {camps.SHUFFLE}\n")
        return camps.inspect(self.run_dir, before=2, away=1, shuffle=True)

    def test_compares_draws_and_seeds_on_both_sides(self):
        self.assertEqual(self.check()[0], "PASS")
        self.assertIn("a/b calls differ at 7", self.check(bad_seed=7)[1])
        self.assertIn("b still drawing", self.check(absent=None)[1])
        self.assertIn("missing or repeated camp check", self.check(missing=8)[1])

    def test_requires_actual_shuffle_during_absence(self):
        self.assertIn("no AddBarbCamps away", self.check(adds=(4, 7))[1])
        self.assertIn("incomplete shuffle at 6", self.check(no_shuffle=6)[1])

    def test_final_rollover_is_unchecked_unless_desync(self):
        status, report = self.check(adds=(4, 6, 9))
        self.assertEqual(status, "INCONCLUSIVE")
        self.assertIn("no AddBarbCamps after", report)
        (self.run_dir / "result").write_text("DESYNC at turn 9, 8 lines differ\n")
        status, report = self.check(adds=(4, 6, 9))
        self.assertEqual(status, "DESYNC")
        self.assertIn("9=1/1", report)

    def test_rejects_lost_run(self):
        (self.run_dir / "result").write_text("LOST a game at turn 7\n")
        self.assertEqual(self.check()[0], "FAILED")
