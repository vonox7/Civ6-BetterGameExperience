#!/usr/bin/env python3
"""Replaces the Steam IDs and names of the players in a save, so that it can be attached to a public issue.

    python clean_save.py <save.Civ6Save> [cleaned.Civ6Save] [--also <word>]... [--anyway]

The save itself is not changed; without a second name the result is <save>_clean.Civ6Save. Every replacement is as long as what it replaces, so the game
can still load it. Names also stand in the packed part, in the messages of the game (who built a wonder, who met whom). It is only packed again if
something in it was replaced. Then the result is unpacked and searched for the names and IDs of the header, as written there. If one is left, nothing is
written and the exit code is 1. README.md lists what this search does not find.
--also    another word to replace, for example your real name, or your name if the save has none in its header
--anyway  writes the save although something was found, for a player whose name is also an ordinary word of the game
"""
import argparse
import re
import struct
import sys
import uuid
from pathlib import Path

import civ6save
from civ6save import GAME_NAME, PLAYER_ACCOUNT, PLAYER_NAME

STEAM_ID = re.compile(rb"7656119\d{10}")
STEAM_FIRST = 76561197960265728  # Smaller numbers belong to nobody. As 8 bytes, the upper 4 are always the same.
SHORT = 4  # A shorter name may be found by chance among the bytes of the unpacked part.
ACCOUNT = 8  # A shorter account is not replaced: it could be any number.
ANY_ID = "a Steam ID"
PLACES = 5  # So many are printed of each kind, and how many there are.
TYPE = re.compile(rb"[A-Z][A-Z0-9]*(_[A-Z0-9]+)*")  # BARBARIAN, UNIT_WARRIOR
# LOC_MULTIPLAYER_DEFAULT_GAME_NAME in the text files of the game (Base/Assets/Text), {} is the host.
DEFAULT_GAME_NAMES = ("{}'s Game", "Spiel von {}", "Partie de {}", "Partida de {}", "Partita di {}", "Jogo de {}", "Gospodarz gry: {}", "Игра {}", "{}のゲーム",
                      "{}의 게임", "{}的游戏", "{}的遊戲")


def stand_in(prefix, number, size):
    """`Player1___`: as long as the original, in bytes. Different numbers stay different as long as there is room."""
    number = str(number).encode()
    return (prefix[:max(0, size - len(number))] + number).ljust(size, b"_")[:size]


def host_in(game_name):
    """The host's name in a default name of a match, in any language of the game, else None."""
    for form in DEFAULT_GAME_NAMES:
        before, after = (part.encode() for part in form.split("{}"))
        if game_name.startswith(before) and game_name.endswith(after) and len(game_name) > len(before) + len(after):
            return game_name[len(before):len(game_name) - len(after)]
    return None


def find(save):
    """(names, accounts) of the players: Steam IDs, or what Epic has instead."""
    names, accounts = {}, {}
    for tag, value in save.strings():
        if tag == PLAYER_NAME and not value.startswith(b"LOC_"):  # Those are the leaders of the AI.
            names[value] = None
        elif tag == PLAYER_ACCOUNT and b"@" in value:
            name, account = value.rsplit(b"@", 1)
            names[name] = accounts[account] = None
        elif tag == GAME_NAME and (host := host_in(value)):  # All that a single player save has.
            names[host] = None
    for raw, unpacked in save.parts:
        accounts.update(dict.fromkeys(a for a in STEAM_ID.findall(raw if unpacked is None else unpacked) if int(a) >= STEAM_FIRST))
    return [n for n in names if n], [a for a in accounts if a.strip(b"0")]


def word(text):
    """Finds it only as a word of its own: the player "Trajan" is not in LEADER_TRAJAN."""
    return re.compile(rb"(?<![A-Za-z0-9_])" + re.escape(text) + rb"(?![A-Za-z0-9_])")


def length_first(text):
    """A string of a packed part: length in 4 bytes, then the text."""
    return struct.pack("<I", len(text)) + text


def clean(save, also=()):
    names, accounts = find(save)
    by_name = {name: stand_in(b"Player", i, len(name)) for i, name in enumerate(names, 1)}
    # 17 digits that no Steam account has. The numbers stay different, as the game tells the players apart by them.
    by_account = {a: str(i).encode().rjust(len(a), b"0") for i, a in enumerate(accounts, 1) if len(a) >= ACCOUNT}

    def everywhere(part):
        for account in sorted(by_account, key=len, reverse=True):  # Also inside longer strings, such as those of BetterGameExperience.
            part = part.replace(account, by_account[account])
        for text in sorted((w.encode() for w in also), key=len, reverse=True):
            part = word(text).sub(b"_" * len(text), part)
        return part

    def plain(part):
        new = bytearray(part)
        for tag, at, value in civ6save.strings(part):
            if tag == PLAYER_NAME and value in by_name:
                new[at:at + len(value)] = by_name[value]
            elif tag == PLAYER_ACCOUNT and b"@" in value:
                name = value.rsplit(b"@", 1)[0]
                new[at:at + len(name)] = by_name.get(name, name)
            elif tag == GAME_NAME:
                new[at:at + len(value)] = stand_in(b"Game", 1, len(value))
        return everywhere(bytes(new))

    def packed(part):
        for name, other in by_name.items():
            part = part.replace(length_first(name), length_first(other))
        return everywhere(part)

    parts = []
    for raw, unpacked in save.parts:
        if unpacked is None:
            parts.append((plain(raw), None))
        else:
            new = packed(unpacked)
            parts.append((raw if new == unpacked else civ6save.pack(new), new))
    return parts, names, accounts


def wide(text):
    return text.decode(errors="replace").encode("utf-16-le")


def forms(account):
    """(what it is, its bytes) for the ways to write an account."""
    yield "an account", account
    yield "an account as UTF-16", wide(account)
    if re.fullmatch(rb"[0-9A-Fa-f]{32}", account):  # Epic's.
        digits, number = account.decode(), uuid.UUID(account.decode())
        yield "an Epic account in another case or with dashes", re.compile(b"-?".join(
            digits[a:b].encode() for a, b in ((0, 8), (8, 12), (12, 16), (16, 20), (20, 32))), re.IGNORECASE)
        for order in (number.bytes, number.bytes_le):
            yield "an Epic account as 16 bytes", order
    if account.isdigit() and STEAM_FIRST <= int(account) < STEAM_FIRST + (1 << 32):
        number = int(account)
        short = number - STEAM_FIRST
        for order in ("little", "big"):
            yield "a Steam ID as a number", number.to_bytes(8, order)
        for digits in (b"%x" % number, b"%X" % number):
            yield "a Steam ID as hexadecimal digits", digits
        for kind, texts in (("a Steam ID as [U:1:...]", (b"[U:1:%d]" % short, b"U:1:%d" % short)),
                            ("a Steam ID as STEAM_0:...", tuple(b"STEAM_%d:%d:%d" % (u, short & 1, short >> 1) for u in (0, 1)))):
            for text in texts:
                yield kind, text
        if len(str(short)) >= ACCOUNT:  # A smaller one is a number like any other.
            yield "the short form of a Steam ID", re.compile(rb"(?<!\d)%d(?!\d)" % short)


def search(save, wanted, any_case=False):
    """`wanted`: (what it is, bytes or pattern). One line for each kind and part, then its first places. A place counts once for each kind."""
    lines = []
    for raw, unpacked in save.parts:
        where, part = ("plain part", raw) if unpacked is None else ("packed part", unpacked)
        places, text = {}, part.lower() if any_case else part  # Only a to z change, so every byte keeps its place.
        for what, form in wanted:
            for m in (re.compile(re.escape(form)) if isinstance(form, bytes) else form).finditer(text):
                if what == ANY_ID and int(m[0]) < STEAM_FIRST:
                    continue
                places.setdefault(what, {}).setdefault(m.start(), m.end())
        for what, found in places.items():
            lines.append(f"{what} in the {where}: {len(found)} place{'s' * (len(found) > 1)}" + (f", the first {PLACES}" if len(found) > PLACES else ""))
            for start in sorted(found)[:PLACES]:
                near = part[max(0, start - 24):found[start] + 24].decode("ascii", "replace")
                lines.append(f"  at byte {start}: {''.join(c if c.isprintable() else '.' for c in near)}")
    return lines


def left_over(save, names, accounts, also=()):
    """What is still there although it should not be."""
    wanted = []
    for text in [n for n in names if len(n) >= SHORT] + [w.encode() for w in also]:
        shown = text.decode(errors="replace")
        wanted += [(shown, word(text)), (f"{shown} as UTF-16", wide(text))]
    for account in accounts:
        wanted += forms(account) if len(account) >= ACCOUNT else [("an account too short to be replaced", b"@" + account + b"\0")]
    wanted.append((ANY_ID, STEAM_ID))
    return search(save, wanted)


def doubtful(save, names, accounts, also=()):
    """Harmless most of the time, so only shown: names in another case or inside other words, and the 4 bytes of a Steam ID."""
    wanted = []
    for text in [n for n in names if len(n) >= SHORT] + [w.encode() for w in also]:
        shown = text.decode(errors="replace")
        for form in dict.fromkeys(t.encode() for t in (shown.lower(), shown.upper(), shown.title())):  # Letters beyond a to z.
            wanted.append((f"{shown}, in any case and inside words,", form.lower()))
            wanted.append((f"{shown} as UTF-16, in any case,", wide(form).lower()))
    numbers = [("the 4 bytes of a Steam ID (may be chance)", (int(a) - STEAM_FIRST).to_bytes(4, "little"))
               for a in accounts if a.isdigit() and STEAM_FIRST + (1 << 16) <= int(a) < STEAM_FIRST + (1 << 32)]
    return search(save, wanted, any_case=True) + search(save, numbers)


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("save", type=Path)
    parser.add_argument("cleaned", type=Path, nargs="?")
    parser.add_argument("--also", action="append", default=[], metavar="word")
    parser.add_argument("--anyway", action="store_true")
    args = parser.parse_args(argv)
    target = args.cleaned or args.save.with_name(args.save.stem + "_clean" + args.save.suffix)
    if target.exists():
        return f"{target} exists already"
    if any(len(w.encode()) < SHORT for w in args.also):
        return f"--also: at least {SHORT} letters, a shorter word is found by chance"
    if not target.parent.is_dir():
        return f"The folder {target.parent} does not exist. Nothing written."
    try:
        save = civ6save.read(args.save)
        if places := save.hidden():
            return f"{args.save}: another packed part at byte {places[0]}, which this script does not know. Nothing written."
        parts, names, accounts = clean(save, args.also)
        data = b"".join(raw for raw, _ in parts)
        cleaned = civ6save.Save(data)
    except (OSError, civ6save.Damaged) as e:
        return f"{args.save}: {e}"
    if not names and not accounts and not args.also:
        return ("This save has no name and no account in its header, so there was nothing to search for. That does not mean that it holds none: the name of a "
                "player may be in the messages of the game.\nNothing written. Say what to replace: --also <name>")
    if single := [n for n in names if len(n.decode(errors="replace")) == 1]:
        return f"A player is called {single[0].decode(errors='replace')}. One letter cannot be told from the other bytes of a save. Nothing written."
    if cleaned.parts != parts or [len(u or r) for r, u in parts] != [len(u or r) for r, u in save.parts]:
        return "the cleaned save cannot be read back: nothing written"
    left = left_over(cleaned, names, accounts, args.also)
    if left:
        print("Still there:", *left, sep="\n  ")
        if not args.anyway:
            return "Nothing written."
    target.write_bytes(data)
    replaced = [a for a in accounts if len(a) >= ACCOUNT]
    print(f"{target}\n  replaced: {len(names)} names, {len(replaced)} accounts, the name of the game"
          + (", also in the packed part" if any(new[1] != old[1] for new, old in zip(parts, save.parts)) else ""))
    if not left:
        print("  searched for the names and IDs of the header, as written there: none left" if names or accounts else "  searched only for the words you gave: none left")
    for name in names:
        shown = name.decode(errors="replace")
        if len(name) < SHORT:
            print(f"  WARNING: {shown} is too short to search for it again")
        if name.startswith(b"LOC_"):
            print(f"  WARNING: {shown} looks like a text key of the game")
        elif TYPE.fullmatch(name) and any(length_first(name) in unpacked for _, unpacked in save.parts if unpacked):
            print(f"  WARNING: {shown} may also be a type of the game, which was replaced too. Load the cleaned save before you share it.")
    if warnings := doubtful(cleaned, names, accounts, args.also):
        print("  WARNING: probably harmless, but look at it:", *warnings, sep="\n    ")
    print("  Read README.md for what this does not find, such as the names of cities.")
    return 0


if __name__ == "__main__":
    civ6save.plain_output()
    sys.exit(main(sys.argv[1:]))
