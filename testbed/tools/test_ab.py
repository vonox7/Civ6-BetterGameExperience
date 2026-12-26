"""Offline regression tests for ab.sh. The fake driver never opens a game."""
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest


DRIVER = """#!/bin/bash
set -eu
[[ "$CIV_BENCH" == c ]]
echo "$2 $3" >> "$HOME/calls"
if [[ $2 == stop ]]; then [[ $3 == c && $MODE != stop_failed ]]; exit; fi
cat "$HOME/Library/Application Support/BetterGameExperience/testbed/c/bge/rollover_proxy.cfg" >> "$HOME/seen"
if [[ $MODE == interrupt ]]; then touch "$HOME/running"; exec sleep 15; fi
echo 'turn 51: 1.00 s'
if [[ $MODE == load ]]; then echo 'result: LOAD FAILED, the game did not answer, 0 turns'; exit 1; fi
if [[ $MODE == crash ]]; then echo 'result: CRASH, NO STATE after 1 turns, 1 turns'; echo 'run: /fake/1226-121212-bench-game'; exit 1; fi
echo 'state: abcdef012345'
echo 'result: ok, 1 turns, mean 1.00 s, total 1.0 s'
if [[ $MODE == incomplete ]]; then exit 0; fi
echo 'run: /fake/1226-121212-bench-game'
if [[ $MODE == fail ]]; then exit 1; fi
"""


class Series(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        home = Path(tmp.name)
        self.cfg = home / "Library/Application Support/BetterGameExperience/testbed/c/bge/rollover_proxy.cfg"
        self.cfg.parent.mkdir(parents=True)
        self.cfg.write_bytes(b"prior config\r\n")
        self.calls = home / "calls"
        self.out = home / "my series.txt"
        self.command = ["bash", str(Path(__file__).with_name("ab.sh").resolve()), str(self.out),
                        "game", "1", "1", "A:build:a=off,b=off", "B:build:b=off"]
        driver = home / "python3"
        driver.write_text(DRIVER)
        driver.chmod(0o755)
        self.env = dict(os.environ, HOME=str(home), PATH=f"{home}:/usr/bin:/bin:/usr/sbin:/sbin", CIV_BENCH="d")

    def series(self, mode="normal"):
        return subprocess.run(self.command, env=dict(self.env, MODE=mode), capture_output=True, timeout=5)

    def test_success_and_stale_file(self):
        result = self.series()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.cfg.read_bytes(), b"prior config\r\n")
        self.assertEqual(self.calls.read_text().splitlines(), ["bench game", "bench game", "stop c"])
        base = "maj_auto=off\njob_queue=on\n"
        self.assertEqual((self.out.parent / "seen").read_text(), base + "a=off\nb=off\n" + base + "b=off\n")
        text = self.out.read_text()
        self.assertTrue(text.endswith("\nDONE\n"))
        self.assertNotEqual(self.series().returncode, 0)
        self.assertEqual(self.out.read_text(), text)
        self.assertEqual(len(self.calls.read_text().splitlines()), 3)

    def test_failure_after_ok(self):
        self.assertNotEqual(self.series("fail").returncode, 0)
        self.assertTrue(self.out.read_text().endswith("\nINCOMPLETE\n"))
        self.assertEqual(self.calls.read_text().count("bench game"), 1)
        self.assertEqual(self.cfg.read_bytes(), b"prior config\r\n")

    def test_crash_ends_the_series(self):
        self.assertNotEqual(self.series("crash").returncode, 0)
        self.assertEqual(self.calls.read_text().count("bench game"), 1)
        self.assertEqual(self.calls.read_text().splitlines()[-1], "stop c")
        self.assertIn("CRASH, NO STATE", self.out.read_text())
        self.assertEqual(self.cfg.read_bytes(), b"prior config\r\n")

    def test_failed_load_is_tried_again(self):
        self.assertNotEqual(self.series("load").returncode, 0)
        self.assertEqual(self.calls.read_text().count("bench game"), 3)

    def test_no_archive_or_previous_config(self):
        self.cfg.unlink()
        self.assertNotEqual(self.series("incomplete").returncode, 0)
        self.assertFalse(self.cfg.exists())
        self.assertTrue(self.out.read_text().endswith("\nINCOMPLETE\n"))

    def test_stop_failure(self):
        self.assertNotEqual(self.series("stop_failed").returncode, 0)
        self.assertTrue(self.out.read_text().endswith("\nINCOMPLETE\n"))
        self.assertEqual(self.cfg.read_bytes(), b"prior config\r\n")

    def test_interrupted_series_keeps_backup(self):
        lock = self.cfg.with_suffix(".cfg.ab")
        lock.mkdir()
        (lock / "original").write_text("previous")
        self.assertNotEqual(self.series().returncode, 0)
        self.assertEqual((lock / "original").read_text(), "previous")
        self.assertEqual(self.cfg.read_bytes(), b"prior config\r\n")
        self.assertFalse(self.calls.exists())

    def test_interrupt(self):
        with subprocess.Popen(self.command, env=dict(self.env, MODE="interrupt")) as series:
            for _ in range(100):
                if (self.out.parent / "running").exists():
                    break
                time.sleep(0.02)
            series.terminate()
            self.assertEqual(series.wait(timeout=3), 143)
        self.assertEqual(self.calls.read_text().splitlines(), ["bench game", "stop c"])
        self.assertEqual(self.cfg.read_bytes(), b"prior config\r\n")
        self.assertNotIn("DONE", self.out.read_text())


if __name__ == "__main__":
    unittest.main()
