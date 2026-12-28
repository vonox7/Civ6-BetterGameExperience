"""Offline checks for civ.random_differs. Run with python3 -m unittest discover -s testbed. The saved runs are only looked at where they are."""
import os
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import civ

HEAD = "Game Turn, Range, Value, Seed, Type, Location\n"
# Turns whose numbers differ; the congress of turn 101 differed only in 140451.
WITHOUT_690 = {"1227-134559": [93, 95, 97, 103], "1227-140451": [92, 94, 96, 101, 102], "1227-141918": [93, 94, 95, 96, 99, 102],
               "1227-145049": [97, 98, 102], "1227-182312": [93, 95, 97, 102]}
WITH_690 = ["1227-135942", "1227-181321", "1227-181828"]


def lines(turn, values):
    return "".join(f"{turn}, 100, {v}, {turn * 1000 + i}, sync, Roll\n" for i, v in enumerate(values))


class RandomTests(unittest.TestCase):
    def differs(self, *texts, before=None, away=()):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        logs = []
        for i, text in enumerate(texts):
            logs.append(Path(folder.name) / str(i))
            logs[-1].mkdir()
            (logs[-1] / "RandCalls.csv").write_text(HEAD + text)
        if before: (logs[1] / civ.BEFORE).write_text(HEAD + before + "\nrestart\n")
        if away: (logs[1] / civ.AWAY).write_text("".join(f"{t}\n" for t in away))
        compared, different = civ.random_differs(logs)
        return compared, [(d[0], d[1], d[2]) for d in different]

    def test_first_draw_that_differs(self):
        a = lines(1, [1]) + lines(2, [1, 2, 3]) + lines(3, [1])
        self.assertEqual(self.differs(a, a), ([2], []))
        self.assertEqual(self.differs(a, a.replace("2, 100, 2,", "2, 100, 9,")), ([2], [(2, 2, 1)]))

    def test_unfinished_turn_and_half_line(self):
        a = lines(1, [1]) + lines(2, [1, 2]) + lines(3, [1, 2])
        self.assertEqual(self.differs(a, lines(1, [1]) + lines(2, [1, 2]) + lines(3, [1]) + "3, 100, 2")[1], [])
        self.assertEqual(self.differs(a, lines(1, [1]) + lines(2, [1])), ([], []))

    def test_away_for_a_part_of_the_turn(self):
        a = lines(1, [1]) + lines(2, [1, 2, 3]) + lines(3, [4, 5, 6]) + lines(4, [1])
        b = lines(1, [1]) + "".join(lines(2, [1, 2, 3]).splitlines(True)[:2]) + "".join(lines(3, [4, 5, 6]).splitlines(True)[1:]) + lines(4, [1])
        self.assertEqual(self.differs(a, b, away=(2, 3)), ([], []))

    def test_one_draw_more_at_the_end(self):  # Run 1227-184559, turn 90.
        a = lines(1, [1]) + lines(2, [1, 2]) + lines(3, [1])
        self.assertEqual(self.differs(a, lines(1, [1]) + lines(2, [1, 2, 3]) + lines(3, [1])), ([2], [(2, 3, 1)]))
        self.assertIn("nothing more / Roll 3 of 100", civ.random_line((2, 3, 1, None, ("100", "3", "2002", "sync", "Roll"))))

    def test_restart_keeps_what_was_before(self):
        a = "".join(lines(t, [1, 2, 3]) for t in range(1, 7))
        before = lines(1, [1]) + lines(2, [1, 9, 3]) + lines(3, [1, 2])
        after = lines(4, [7]) + lines(5, [1, 2, 3]) + lines(6, [1])
        self.assertEqual(self.differs(a, after, before=before), ([2, 5], [(2, 2, 1)]))

    def test_older_save_loaded(self):
        old = lines(1, [1]) + lines(2, [1, 2]) + lines(3, [1])
        new = lines(2, [5]) + lines(3, [6, 7]) + lines(4, [1])
        self.assertEqual(self.differs(old + new, new), ([3], []))

    def test_three_seats(self):
        a = lines(1, [1]) + lines(2, [1, 2]) + lines(3, [1])
        self.assertEqual(self.differs(a, a, a.replace("2, 100, 2,", "2, 100, 9,"))[1], [(2, 2, 2)])

    def test_evidence(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        players, a = [], lines(1, [1]) + lines(2, range(30)) + lines(3, [1])
        for name, text in (("a", a), ("b", a.replace("2, 100, 20,", "2, 100, 99,"))):
            logs, multi = Path(folder.name) / name / "Logs", Path(folder.name) / name / "Multi"
            logs.mkdir(parents=True)
            (multi / "auto").mkdir(parents=True)
            (logs / "RandCalls.csv").write_text(HEAD + text)
            players.append(SimpleNamespace(name=name, logs=logs, saves=lambda kind, multi=multi: multi, turn=lambda: 1))
        run = Path(folder.name) / "run"
        run.mkdir()
        for t, age in ((1, 0), (2, 0), (3, 9999)):  # The third one is of an older run.
            f = Path(folder.name) / f"a/Multi/auto/AutoSave_{t:04d}.Civ6Save"
            f.write_text("save")
            os.utime(f, (time.time() + 1 - age,) * 2)
        with patch.multiple(civ, ALL=players, A=players[0], RANDOM={}), patch("builtins.print") as said:
            self.assertEqual((civ.random_check(run), civ.random_check(run)), (2, 2))
            self.assertEqual(said.call_count, 1)
        kept = run / "random-differs"
        self.assertEqual(sorted(f.name for f in (kept / "a").iterdir()), ["AutoSave_0001.Civ6Save", "AutoSave_0002.Civ6Save", "RandCalls.csv"])
        text = (kept / "first.txt").read_text()
        self.assertIn("> 21: 100, 20, 2020, sync, Roll", text)
        self.assertIn("> 21: 100, 99, 2020, sync, Roll", text)
        self.assertIn("  20: 100, 19, 2019, sync, Roll", text)

    def test_only_the_fixed_bbg(self):
        with tempfile.TemporaryDirectory() as folder, patch.object(civ, "BED", Path(folder)):
            for env in ({}, {"CIV_BBG": "none"}, {"CIV_BBG": folder + "/nowhere"}, {"CIV_BBG": "none", "CIV_CONTROL": "0"}):
                with self.subTest(env), patch.dict(os.environ, env):
                    if "CIV_CONTROL" not in env: os.environ.pop("CIV_CONTROL", None)
                    if "CIV_BBG" not in env: os.environ.pop("CIV_BBG", None)
                    with self.assertRaisesRegex(SystemExit, "#690"): civ.own_bbg()
            with patch.dict(os.environ, {"CIV_BBG": "none", "CIV_CONTROL": "1"}): self.assertIsNone(civ.own_bbg())
            (Path(folder) / "builds/bbg-pr690/scripts").mkdir(parents=True)
            with patch.dict(os.environ):
                os.environ.pop("CIV_BBG", None)
                self.assertEqual(civ.own_bbg().name, "bbg-pr690")

    def test_network(self):
        with tempfile.TemporaryDirectory() as folder:
            game = SimpleNamespace(pid=lambda: 1, logs=Path(folder))
            (game.logs / "net_connection_debug.log").write_text("x\tszPublicAddress: , szPrivateAddress: 127.0.0.1:62056\n")
            with patch.multiple(civ, A=game, B=game, NETWORK=None):
                self.assertEqual(civ.wait(lambda: 5, 1), 5)
                self.assertEqual(civ.NETWORK, ("127.0.0.1", "lo0"))
                with patch.object(civ, "has_address", return_value=False), self.assertRaisesRegex(civ.NetworkChanged, "lo0 with 127.0.0.1 is gone, repeat"): civ.wait(lambda: None, 1)
        self.assertFalse(civ.has_address("192.0.2.1"))
        with patch.multiple(civ, A=SimpleNamespace(pid=lambda: None), NETWORK=None): self.assertIsNone(civ.network_check())

    def test_units_gone_only_from_the_interface(self):
        gone, near = "unit 1 id 5 type 20 at -9999,-9999 damage 100 moves 3.00", "unit 1 id 5 type 20 at 3,4 damage 0 moves 3.00"
        for line, rules, desync in ((gone, [["x"], ["x"]], False), (gone, [["x"], ["x", "unit"]], True), (near, [["x"], ["x"]], True)):
            with self.subTest(line=line, rules=rules), tempfile.TemporaryDirectory() as folder, patch("builtins.print"), \
                    patch.object(civ, "random_check"), patch.object(civ.time, "sleep"), patch.object(civ.time, "monotonic", side_effect=range(0, 10000, 5)):
                games = [SimpleNamespace(name=n, lua=lambda where, code, t, i=i: "\n".join("@" + x for x in (rules[i] if where == "GameCore_Tuner" else ["turn 1"] + [line] * i)).split("\n"))
                         for i, n in enumerate("ab")]
                with patch.object(civ, "ALL", games): self.assertEqual(bool(civ.compare(Path(folder), "state")), desync)

    def test_saved_runs(self):
        for name, turns in [("1227-184559", [90]), *WITHOUT_690.items(), *((name, []) for name in WITH_690)]:
            run = civ.BED / f"runs/{name}-congress"
            if not run.exists(): continue
            with self.subTest(name):
                self.assertEqual([d[0] for d in civ.random_differs([run / g / "Logs" for g in "ab"])[1]], turns)


if __name__ == "__main__":
    unittest.main()
