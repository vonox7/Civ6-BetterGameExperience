"""Offline tests for `civ.py bench`: whatever goes wrong, the run is kept. No game is opened."""
import contextlib
import io
from pathlib import Path
import tempfile
import time
import unittest
from unittest import mock

import civ


class Game:
    """Plays the turns it is asked for, then fails as told."""
    name = "c"

    def __init__(self, folder, fail, reports):
        self.home = self.bge = self.logs = Path(folder)
        self.fail, self.reports, self.at, self.alive, self.stopped = fail, reports, 74, True, 0

    def pid(self):
        return 1 if self.alive else None

    def turn(self):
        self.at += 1
        return self.at

    def lua(self, state, code, timeout=10):
        if "getmetatable" in code or "add('turn'" in code:
            if self.fail == "crash":
                self.alive = False
                (self.reports / "Civ6_Exe_Child-x.ips").write_text("report")
            if self.fail in ("crash", "hang"):
                raise TimeoutError("timed out")
            return ["@turn 78", "@plots 1"]
        return []

    def ask(self, state, expression):
        self.asked = expression
        return "true"

    def start(self, dylibs):
        if self.fail == "load":
            raise civ.TunerError("c: in game")

    def stop(self):
        self.stopped += 1
        if self.fail == "quit" and self.stopped == 2:
            (self.reports / "Civ6_Exe_Child-y.ips").write_text("report")

    def dylibs(self):
        return "builds/x"


class Bench(unittest.TestCase):
    def bench(self, fail):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        bed = Path(tmp.name)
        for folder in ("runs", "reports", "game"):
            (bed / folder).mkdir()
        self.game = Game(bed / "game", fail, bed / "reports")
        out, code, real = io.StringIO(), 0, civ.wait
        nothing = mock.Mock(return_value=None)
        with mock.patch.multiple(civ, BED=bed, C=self.game, REPORTS=bed / "reports", take_save=nothing, quiet=nothing, build_shim=nothing,
                                 steam=nothing, keep_preference=nothing, menu=nothing, load=nothing, look=nothing, log_run=nothing,
                                 wait=lambda f, seconds, every=0.5: real(f, min(seconds, 0.05), 0.01)), \
                mock.patch.object(time, "sleep"), mock.patch.object(civ.shutil, "copytree"), contextlib.redirect_stdout(out):
            try:
                civ.bench("multi_t76", 2)
            except SystemExit as e:
                code = e.code
        run, = (bed / "runs").iterdir()
        self.assertEqual(self.game.stopped, 2)
        return code, (run / "result").read_text().strip(), len((run / "turns.csv").read_text().splitlines()) - 1, run, out.getvalue()

    def test_ok(self):
        code, result, turns, run, out = self.bench(None)
        self.assertEqual((code, result, turns), (0, "ok", 2))
        self.assertTrue((run / "c.state").exists())
        self.assertNotIn("although", out)
        self.assertIn("result: ok, 2 turns,", out)

    def test_crash_while_reading_the_state(self):
        code, result, turns, run, out = self.bench("crash")
        self.assertEqual((code, turns), (1, 2))
        self.assertTrue(result.startswith("CRASH, NO STATE after 2 turns, the game was gone"), result)
        self.assertTrue((run / "Civ6_Exe_Child-x.ips").exists())
        self.assertIn("run: ", out)

    def test_no_answer(self):
        code, result, turns, run, _ = self.bench("hang")
        self.assertEqual((code, turns), (1, 2))
        self.assertTrue(result.startswith("NO STATE after 2 turns, the game did not answer"), result)

    def test_crash_while_quitting(self):
        code, result, _, run, _ = self.bench("quit")
        self.assertEqual((code, result), (1, "CRASH, ok"))
        self.assertTrue((run / "Civ6_Exe_Child-y.ips").exists())

    def test_failed_load(self):
        code, result, turns, _, out = self.bench("load")
        self.assertEqual((code, turns), (1, 0))
        self.assertIn("\nresult: LOAD FAILED", out)


class Limit(unittest.TestCase):
    def test_default_of_the_units_speed(self):
        knows, old = b"..once they hold a turn for..", b"another build"
        base = "maj_auto=off\njob_queue=on\n"
        self.assertEqual(civ.with_limit(base, knows), base + "event_limit=350\n")
        self.assertEqual(civ.with_limit("a=b", knows), "a=b\nevent_limit=350\n")
        for own in ("event_limit=0", "event_limit=350", "event_speed=1", "event_speed_moves=4"):
            self.assertEqual(civ.with_limit(base + own + "\n", knows), base + own + "\n")
        self.assertEqual(civ.with_limit(base, old), base)
        self.assertEqual(civ.with_limit(base + "event_limit=350\n", old), base)


if __name__ == "__main__":
    unittest.main()
