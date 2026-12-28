"""Offline checks for watch.py. Run with python3 -m unittest discover -s testbed."""
import io
import os
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

import civ
import watch


class WatchTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.now = int(time.time())
        self.rows = {}
        for mock in (patch.multiple(civ, HERE=self.root / "testbed", BED=self.root,
                                    REPORTS=self.root, EVERY=[]),
                     patch.object(watch, "ps", return_value=self.rows),
                     patch.object(watch, "git", return_value=str(self.now))):
            mock.start()
            self.addCleanup(mock.stop)

    def test_journal(self):
        journal = self.root / ".worktrees/sync/testbed/journal/sync.md"
        journal.parent.mkdir(parents=True)
        journal.touch()
        os.utime(journal, (0, self.now - watch.SILENT - 1))
        lines, problems = watch.look()
        self.assertTrue(any(line.startswith("sync: last commit") for line in lines))
        self.assertIn("sync: journal not written", problems)
        self.assertIn("crash: missing worktree", problems)

    def test_holder_needs_waiter(self):
        lock = self.root / "measuring.lock"
        lock.write_text("12 grow")
        os.utime(lock, (0, self.now - watch.HOLD - 5))
        self.rows[12] = ("S", 3600, 0, "/bin/Python -u testbed/civ.py grow ai 250 5")
        self.rows[13] = ("S", 20, 0, "bash -c python3 testbed/civ.py bench demo 5")
        self.rows[14] = ("S", 20, 0, "python3 civ.py rejoin b 1")
        lines, problems = watch.look()
        self.assertIn("run (measuring) grow ai 250 5: 60 min", lines)
        self.assertIn("run rejoin b 1: 0 min", lines)
        self.assertFalse(any("waiting" in p for p in problems))
        for command in ("new_save demo", "rejoin_test demo", "play 5", "reload_test demo", "bench demo"):
            with self.subTest(command=command):
                self.rows[15] = ("S", 70, 0, f"python3.11 -u /repo/testbed/civ.py {command}")
                lines, problems = watch.look()
                self.assertIn(f"run {command}: 1 min", lines)
                self.assertTrue(any("grow ai" in p and "waiting" in p for p in problems))

    def test_crash_wakes_on_first_poll(self):
        old = self.root / "Civ6_Exe_Child-old.ips"
        new = self.root / "Civ6_Exe_Child-new.ips"
        old.touch()
        with patch("sys.argv", ["watch.py", "15"]), patch("sys.stdout", new_callable=io.StringIO) as out, \
                patch("time.sleep") as sleep:
            def crash(_):
                new.touch()
                os.utime(new, (0, self.now + 1))
                sleep.side_effect = AssertionError("crash missed")
            sleep.side_effect = crash
            watch.main()
            self.assertIn(f"! new crash report: {new.name}", out.getvalue())
            self.assertNotIn(old.name, out.getvalue())


if __name__ == "__main__":
    unittest.main()
