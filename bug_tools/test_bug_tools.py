"""python test_bug_tools.py: the tools on small invented saves and logs."""
import contextlib
import io
import random
import struct
import tempfile
import unittest
import uuid
import zlib
from pathlib import Path

import check_save
import civ6save
import clean_save
import compare_random

ID_A, ID_B = b"76561198000000001", b"76561198000000002"  # Invented.


def text(tag, value):
    value += b"\0"
    return tag + struct.pack("<I", 5) + struct.pack("<I", len(value) | 0x21000000) + struct.pack("<I", 1) + value


def length_first(value):
    return struct.pack("<I", len(value)) + value


def noise(seed, size):  # Does not get smaller when packed: more than one piece.
    return bytes(random.Random(seed).choices(range(256), k=size))


PICTURE = noise(2, 80_000)


def game(*extra):
    return noise(1, 200_000) + b"LOC_WONDER_SUMMARY" + length_first(b"Alice") + b"\0" + length_first(b"Bob") + b"".join(extra) + noise(3, 100)


def save(packed=None, alice=b"Alice", first_part=None):
    header = b"CIV6\1\0\0\0" + text(civ6save.GAME_SPEED, b"GAMESPEED_ONLINE")
    if first_part:
        header += civ6save.pack(first_part)
    header += text(civ6save.MOD_ID, b"{ABC-1}") + text(civ6save.MOD_TITLE, b'{"LOC_X":[{"locale":"de_DE","text":"Besser"},{"locale":"en_US","text":"[COLOR_RED]Better[ENDCOLOR]"}]}')
    header += text(civ6save.WORKSHOP_ID, b"12345")
    for name, account in ((alice, ID_A), (b"Bob", ID_B)):
        header += text(civ6save.PLAYER_ACCOUNT, name + b"@" + account) + text(civ6save.PLAYER_NAME, name) + text(b"BGE1", b"2#18f4~" + account)
    header += text(civ6save.PLAYER_NAME, b"LOC_LEADER_GANDHI_NAME") + text(civ6save.GAME_NAME, alice + b"'s Game")
    return header + civ6save.pack(packed or game()) + b"\0" * 8 + b"UnitHexRestrictions\0"


def quietly(function, *args):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        return function(*args), out.getvalue()


class Files(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def write(self, name, data):
        (self.folder / name).write_bytes(data)
        return str(self.folder / name)


class CleanTests(Files):
    def clean(self, data, *more, keep=False):
        target = self.folder / "clean.Civ6Save"
        if not keep:
            with contextlib.suppress(FileNotFoundError):
                target.unlink()
        result, out = quietly(clean_save.main, [self.write("a.Civ6Save", data), str(target), *more])
        return result, out, target.read_bytes() if target.exists() else None

    def test_names_and_accounts_go_everywhere(self):
        before = save(game(ID_A))
        result, _, after = self.clean(before)
        self.assertEqual(result, 0)
        old, new = civ6save.Save(before), civ6save.Save(after)
        everything = b"".join(u or r for r, u in new.parts)
        for gone in (b"Alice", b"Bob", ID_A, ID_B):
            self.assertNotIn(gone, everything)
        self.assertEqual([len(u or r) for r, u in new.parts], [len(u or r) for r, u in old.parts])
        self.assertEqual(new.values(civ6save.PLAYER_NAME), ["Play1", "Pl2", "LOC_LEADER_GANDHI_NAME"])
        self.assertEqual(len(new.values(civ6save.PLAYER_ACCOUNT)), 2)

    def test_the_original_stays(self):
        data = save()
        self.clean(data)
        self.assertEqual((self.folder / "a.Civ6Save").read_bytes(), data)

    def test_a_packed_part_without_names_keeps_its_bytes(self):
        packed = game().replace(b"Alice", b"Nobod").replace(b"Bob", b"Nob")
        before = save(packed, first_part=PICTURE)
        result, _, after = self.clean(before)
        self.assertEqual(result, 0)
        for i in (1, 3):
            self.assertEqual(civ6save.Save(after).parts[i], civ6save.Save(before).parts[i])

    def test_what_is_left_stops_it(self):
        data = save(game(b" by Alice "))  # Not a string with its length.
        result, out, after = self.clean(data)
        self.assertEqual((result, after), ("Nothing written.", None))
        self.assertIn("Alice in the packed part", out)
        self.assertEqual(self.clean(data, "--anyway")[0], 0)

    def test_every_place_is_counted(self):
        # A harmless place first must not hide the others from somebody who uses --anyway.
        data = save(game(b" by Alice ", noise(4, 50), b" Alice's army ", *[b" to Alice."] * 6))
        _, out, _ = self.clean(data, "--anyway")
        self.assertIn("Alice in the packed part: 8 places, the first 5", out)
        self.assertIn("Alice's army", out)

    def test_other_forms_of_an_id_are_found(self):
        number = int(ID_A)
        short = number - clean_save.STEAM_FIRST
        for form, name in ((number.to_bytes(8, "little"), "as a number"), (number.to_bytes(8, "big"), "as a number"), (b"%x" % number, "as hexadecimal"),
                           (ID_A.decode().encode("utf-16-le"), "as UTF-16"), (b"[U:1:%d]" % short, "[U:1:"), (b" %d " % short, "short form"),
                           (b"STEAM_0:%d:%d" % (short & 1, short >> 1), "STEAM_0")):
            result, out, after = self.clean(save(game(form)))
            self.assertEqual((result, after), ("Nothing written.", None), name)
            self.assertIn(name, out)

    def test_forms_of_an_epic_account_are_found(self):
        account = "0123456789abcdef0123456789abcdef"
        number = uuid.UUID(account)
        for form in (account.upper().encode(), str(number).encode(), str(number).upper().encode(), number.bytes, number.bytes_le, account.encode("utf-16-le")):
            data = save(game(b" ", form, b" "))
            data = data[:8] + text(civ6save.PLAYER_ACCOUNT, b"Carol@" + account.encode()) + data[8:]
            result, out, after = self.clean(data)
            self.assertEqual((result, after), ("Nothing written.", None), form)
            self.assertIn("account", out)

    def test_ids_in_four_bytes_are_only_a_warning(self):
        result, out, _ = self.clean(save(game((int(ID_A) - clean_save.STEAM_FIRST).to_bytes(4, "little"))))
        self.assertEqual(result, 0)
        self.assertIn("the 4 bytes of a Steam ID", out)

    def test_names_in_any_case_and_inside_words_are_only_a_warning(self):
        for form in (b" ALICE ", b" MyAliceTown ", "aLiCe".encode("utf-16-le")):
            result, out, _ = self.clean(save(game(form)))
            self.assertEqual(result, 0)
            self.assertIn("WARNING: probably harmless", out)
            self.assertIn("in any case", out)
        self.assertNotIn("probably harmless", self.clean(save())[1])

    def test_nothing_to_search_for_is_no_success(self):
        data = b"CIV6" + text(civ6save.GAME_NAME, b"Friday night") + civ6save.pack(game())
        result, _, after = self.clean(data)
        self.assertIn("nothing to search for", result)
        self.assertIn("--also", result)
        self.assertIsNone(after)
        result, out, after = self.clean(data, "--also", "Alice")
        self.assertEqual(result, 0)
        self.assertIn("only for the words you gave", out)
        self.assertNotIn(b"Alice", civ6save.Save(after).parts[1][1])

    def test_default_game_names_of_all_languages(self):
        for form in clean_save.DEFAULT_GAME_NAMES:
            data = b"CIV6" + text(civ6save.GAME_NAME, form.format("Alice").encode()) + civ6save.pack(game())
            self.assertEqual(clean_save.find(civ6save.Save(data))[0], [b"Alice"], form)

    def test_one_letter_names_are_refused(self):
        result, _, after = self.clean(save(alice=b"X"))
        self.assertIn("One letter", result)
        self.assertIsNone(after)

    def test_names_that_are_types_or_keys_of_the_game_give_a_warning(self):
        result, out, _ = self.clean(save(game(length_first(b"BARBARIAN")), alice=b"BARBARIAN"))
        self.assertEqual(result, 0)
        self.assertIn("BARBARIAN may also be a type", out)
        self.assertIn("LOC_ME looks like a text key", self.clean(save(alice=b"LOC_ME"))[1])

    def test_a_short_account_does_not_count_as_replaced(self):
        data = save().replace(text(civ6save.PLAYER_ACCOUNT, b"Bob@" + ID_B), text(civ6save.PLAYER_ACCOUNT, b"Bob@1234")).replace(ID_B, b"0" * 17)
        result, out, after = self.clean(data)
        self.assertEqual((result, after), ("Nothing written.", None))
        self.assertIn("too short to be replaced", out)
        self.assertIn("1 accounts", self.clean(data, "--anyway")[1])

    def test_a_packed_part_nobody_would_search_is_refused(self):
        small = civ6save.pack(b"Alice " * 50)  # Shorter than one piece, so it does not look like the others.
        result, _, after = self.clean(save() + small)
        self.assertIn("another packed part", result)
        self.assertIsNone(after)

    def test_bytes_after_the_end_of_a_packed_part_are_refused(self):
        stream = zlib.compress(game()) + b"Alice"
        packed = b"".join(length_first(stream[at:at + civ6save.PIECE]) for at in range(0, len(stream), civ6save.PIECE))
        self.assertIn("unknown bytes", self.clean(b"CIV6" + text(civ6save.PLAYER_NAME, b"Alice") + packed)[0])

    def test_a_leader_named_like_the_player(self):
        result, _, after = self.clean(save(alice=b"GANDHI"))
        self.assertEqual(result, 0)
        self.assertIn(b"LOC_LEADER_GANDHI_NAME", after)

    def test_single_player_has_the_name_only_in_the_game_name(self):
        data = b"CIV6" + text(civ6save.GAME_NAME, b"Alice's Game") + civ6save.pack(game())
        result, _, after = self.clean(data)
        self.assertEqual(result, 0)
        self.assertNotIn(b"Alice", civ6save.Save(after).parts[1][1])

    def test_another_word(self):
        result, _, after = self.clean(save(game(b"\0Smith-Town")), "--also", "Smith")
        self.assertEqual(result, 0)
        self.assertIn(b"_____-Town", civ6save.Save(after).parts[1][1])

    def test_a_missing_folder(self):
        source = self.write("a.Civ6Save", save())
        result, _ = quietly(clean_save.main, [source, str(self.folder / "missing" / "b.Civ6Save")])
        self.assertIn("does not exist", result)

    def test_nothing_is_overwritten(self):
        self.clean(save())
        self.assertIn("exists already", self.clean(save(), keep=True)[0])


class CheckTests(Files):
    def check(self, data):
        return quietly(check_save.report, self.write("a.Civ6Save", data))

    def test_a_good_save(self):
        ok, out = self.check(save(first_part=PICTURE))
        self.assertTrue(ok)
        self.assertIn("can be unpacked", out)
        self.assertNotIn("complete", out)
        self.assertIn("GAMESPEED_ONLINE", out)
        self.assertIn("Better (Workshop 12345) abc-1", out)

    def test_damaged_saves(self):
        data = save()
        for bad in (b"", b"PK\3\4", data[:100], data[:len(data) // 2], data[:150_000] + b"\0" * 100 + data[150_000:]):
            self.assertFalse(self.check(bad)[0], len(bad))


class RandomTests(Files):
    """`play` draws like the game: each seed follows from the one before it."""

    def play(self, turns, change=None, count=3):
        rows, seed = [], 1
        for turn in turns:
            for k in range(count):
                seed = (seed * 1103515245 + 12345) % 2**32
                rows.append((turn, f"{turn}, 100, {99 if (turn, k) == change else k}, {seed}, sync, Reason, with a comma {k}"))
        return rows

    def compare(self, a, b):
        paths = [self.write(name, "\r\n".join(["Game Turn, Range, Value, Seed, Type, Location"] + [line for _, line in rows] + [""]).encode()) for name, rows in (("a", a), ("b", b))]
        return quietly(compare_random.main, paths)

    def test_equal(self):
        game = self.play(range(5, 12))
        result, out = self.compare(game, [r for r in game if 7 <= r[0] < 11])
        self.assertEqual(result, 0)
        self.assertIn("2 turns compared (8 to 9), 0 differ", out)

    def test_first_difference(self):
        result, out = self.compare(self.play(range(5, 12)), self.play(range(5, 12), (8, 1)))
        self.assertEqual(result, 1)
        self.assertIn("turn 8, draw 2", out)
        self.assertIn("Reason, with a comma 1: 99 of 100", out)

    def test_the_first_and_the_last_turn_do_not_count(self):
        self.assertEqual(self.compare(self.play(range(5, 12), (5, 0)), self.play(range(5, 12), (11, 2)))[0], 0)

    def test_only_what_follows_an_older_save_counts(self):
        game = self.play(range(5, 14))
        a = self.play(range(5, 12), (6, 0)) + [r for r in game if r[0] >= 8]
        self.assertIn("compared (9 to 12)", self.compare(a, game)[1])

    def test_a_rejoin_without_a_restart(self):
        # b leaves in turn 7 after one draw, misses turn 8 and comes back in the middle of turn 9.
        game = self.play(range(5, 14))
        b = [r for r in game if r[0] <= 6] + [r for r in game if r[0] == 7][:1] + [r for r in game if r[0] == 9][2:] + [r for r in game if r[0] >= 10]
        for files in ((game, b), (b, game)):
            result, out = self.compare(*files)
            self.assertEqual(result, 0, out)
            self.assertIn("6 turns compared (6 to 7, 9 to 12), 0 differ", out)
            self.assertIn("around turn 7, 9:", out)

    def test_a_difference_after_a_rejoin(self):
        game, other = self.play(range(5, 14)), self.play(range(5, 14), (10, 1))
        b = [r for r in other if r[0] <= 6] + [r for r in other if r[0] >= 9]
        self.assertIn("turn 10, draw 2", self.compare(game, b)[1])

    def test_a_difference_in_a_turn_that_ends_with_a_repair(self):
        # b draws something else in turn 8, and gets the state of a before turn 9. Leaving turn 8 out would hide the desync.
        game, other = self.play(range(5, 14)), self.play(range(5, 14), (8, 1))
        b = [r for r in other if r[0] < 8] + [r for r in other if r[0] == 8] + [(8, "8, 7, 1, 12345, sync, One more")] + [r for r in game if r[0] >= 9]
        self.assertIn("turn 8, draw 2", self.compare(game, b)[1])

    def test_a_turn_loaded_and_drawn_twice(self):
        game = self.play(range(5, 14))
        eight = [r for r in game if r[0] == 8]
        twice = [r for r in game if r[0] < 8] + eight[:2] + eight + [r for r in game if r[0] > 8]
        for files in ((game, twice), (twice, game), (twice, twice)):
            result, out = self.compare(*files)
            self.assertEqual(result, 0, out)
            self.assertIn("around turn 8:", out)

    def test_a_turn_without_draws_in_both_games(self):
        game = self.play([5, 6, 8, 9, 10])  # The seeds go on: nobody was away.
        self.assertIn("4 turns compared (6 to 9)", self.compare(game, game)[1])

    def test_a_turn_with_draws_in_one_game_only(self):
        self.assertIn("turn 7, draw 1", self.compare(self.play([5, 6, 7, 8, 9]), self.play([5, 6, 8, 9]))[1])

    def test_a_turn_that_shares_no_seed_is_not_equal(self):
        game = self.play(range(5, 14))

        def jumped(turn, *seeds):  # Each start gives a piece of two draws, which nothing leads to and nothing follows.
            return [(turn, f"{turn}, 100, 1, {s}, sync, Elsewhere") for seed in seeds for s in (seed, (seed * 1103515245 + 12345) % 2**32)]
        rest = [r for r in game if r[0] < 8], [r for r in game if r[0] > 8]
        two, three = jumped(8, 1000, 2000), jumped(8, 3000, 4000, 5000)
        for a, b in ((game, rest[0] + jumped(8, 1000) + rest[1]), (rest[0] + two + rest[1], rest[0] + three + rest[1])):
            for files in ((a, b), (b, a)):
                result, out = self.compare(*files)
                self.assertEqual(result, 1, out)
                self.assertIn("NOT COMPARABLE: turn 8.", out)
                self.assertIn("6 turns compared (6 to 7, 9 to 12), 0 differ", out)

    def test_two_pieces_against_three(self):
        # The last pieces are equal, but nothing was compared with the others.
        game = self.play(range(5, 14), count=8)
        eight = [r for r in game if r[0] == 8]
        two = eight[:2] + eight[4:]
        three = eight[:2] + [(8, "8, 9, 1, 777, sync, Elsewhere")] + eight[4:]
        a, b = ([r for r in game if r[0] < 8] + part + [r for r in game if r[0] > 8] for part in (two, three))
        result, out = self.compare(a, b)
        self.assertEqual(result, 1)
        self.assertIn("NOT COMPARABLE: turn 8.", out)

    def test_nothing_in_common(self):
        self.assertEqual(self.compare(self.play(range(3)), self.play(range(50, 60)))[0], 1)


if __name__ == "__main__":
    unittest.main()
