#!/usr/bin/env python3
"""On which turn did the games of a match first draw different random numbers?

    python compare_random.py <RandCalls.csv of a player> <RandCalls.csv of another> [...]

Civilization VI writes each synchronized random number into RandCalls.csv, with the reason. All players of a match must draw the same ones. The first
difference is often turns before anybody notices a desync, and its reason tells where to look. Exit code 1 if there is a difference, or a
turn that cannot be compared.
"""
import sys
from itertools import zip_longest

SEED = 2  # In a row without its turn: range, value, seed, type, reason.
NOTHING_SHARED = "nothing shared"


class Piece:
    """Draws of one turn without an interruption. `begun`, `ended`: the turn was drawn from its begin, to its end."""

    def __init__(self, begun):
        self.rows, self.begun, self.ended = [], begun, True


def follows(seed, before):
    """The game computes each seed from the one before. If it does not follow, the state was replaced: a load, a rejoin, or a repair after a desync."""
    return seed == (before * 1103515245 + 12345) % 2**32


def draws(path):
    """{turn: pieces}, without the first and the last turn of the file, which may be there only in part. A turn is missing if the player was away. If
    the turn goes back, an older save was loaded: only what follows counts."""
    turns, first, last, seed = {}, None, None, None
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            row = [x.strip() for x in line.split(",", 5)]
            if len(row) < 6 or not row[0].isdigit() or not row[1 + SEED].isdigit():  # Title line, or a line written in part.
                continue
            turn, new = int(row[0]), int(row[1 + SEED])
            goes_on = seed is not None and follows(new, seed)
            if last is None or turn < last:
                turns, first = {turn: [Piece(False)]}, turn
            elif turn > last:
                if goes_on:  # Turns between without any draw.
                    turns.update((t, [Piece(True)]) for t in range(last + 1, turn))
                else:
                    turns[last][-1].ended = False
                turns[turn] = [Piece(goes_on)]
            elif not goes_on:  # Loaded within the turn: what follows may repeat draws, or some may be missing.
                turns[last][-1].ended = False
                turns[turn].append(Piece(False))
            last, seed = turn, new
            turns[turn][-1].rows.append(tuple(row[1:]))
    return {turn: pieces for turn, pieces in turns.items() if turn not in (first, last)}


def whole(pieces):
    return len(pieces) == 1 and pieces[0].begun and pieces[0].ended


def differ(x, y):
    """(number of the draw, row in x or None, row in y or None) of the first difference, else None, or NOTHING_SHARED. A piece may begin later or end
    earlier than the other one if it was interrupted there."""
    if not (x.begun and y.begun) and x.rows and y.rows:
        seeds = [[row[SEED] for row in piece.rows] for piece in (x, y)]
        if not y.begun and seeds[1][0] in seeds[0]:
            i, j = seeds[0].index(seeds[1][0]), 0
        elif not x.begun and seeds[0][0] in seeds[1]:
            i, j = 0, seeds[1].index(seeds[0][0])
        else:
            return NOTHING_SHARED
    else:
        i = j = 0
    for k, (a, b) in enumerate(zip_longest(x.rows[i:], y.rows[j:]), max(i, j) + 1):
        if a != b and not (a is None and not x.ended or b is None and not y.ended):
            return k, a, b
    return None


def compare(a, b):
    """(turns compared, those of them that are not whole in both files, turns that cannot be compared, [(turn, number of the draw, row in a or None, row in
    b or None)])"""
    turns, partial, unclear, different = [], [], [], []
    for turn in sorted(set(a) & set(b)):
        x, y = a[turn], b[turn]
        if len(x) == len(y):
            pairs = zip(x, y)
        elif 1 in (len(x), len(y)):  # One player left and came back in the same turn.
            pairs = [(p, q) for p in x for q in y]
        else:
            pairs = [(x[-1], y[-1])]
        results = [differ(p, q) for p, q in pairs]
        found = next((r for r in results if r and r != NOTHING_SHARED), None)
        # Without a difference, every piece must have been compared with one of the other file.
        if not found and (NOTHING_SHARED in results or len(results) < max(len(x), len(y))):
            unclear.append(turn)
            continue
        turns.append(turn)
        if not (whole(x) and whole(y)):
            partial.append(turn)
        if found:
            different.append((turn, *found))
    return turns, partial, unclear, different


def show(row):
    return f"{row[4]}: {row[1]} of {row[0]}, seed {row[2]}" if row else "nothing more on this turn"


def ranges(turns):
    """[3, 4, 5, 9] -> "3 to 5, 9"."""
    parts = []
    for turn in turns:
        if parts and turn == parts[-1][1] + 1:
            parts[-1][1] = turn
        else:
            parts.append([turn, turn])
    return ", ".join(f"{a} to {b}" if b > a else str(a) for a, b in parts)


def main(paths):
    try:
        games = [draws(p) for p in paths]
    except OSError as e:
        return str(e)
    result = 0
    for path, game in zip(paths[1:], games[1:]):
        turns, partial, unclear, different = compare(games[0], game)
        print(f"{paths[0]}\n{path}")
        if unclear:
            print(f"  NOT COMPARABLE: turn {ranges(unclear)}. Both files have it, but parts of it share no random number: the two games may differ there.")
            result = 1
        if not turns:
            print("  nothing compared" if unclear else "  no turn in both files: nothing compared")
            result = 1
            continue
        print(f"  {len(turns)} turns compared ({ranges(turns)}), {len(different)} differ" + (f", first turn {different[0][0]}" if different else ""))
        if partial:
            print(f"  a game was loaded or repaired around turn {ranges(partial)}: compared there only as far as both files go")
        if not different:
            continue
        result = 1
        turn, number, x, y = different[0]
        print(f"  turn {turn}, draw {number}:\n    first file:  {show(x)}\n    second file: {show(y)}")
        before = next((p.rows[max(0, number - 6):number - 1] for p in games[0][turn] if x is None or x in p.rows), [])
        if before:
            print("  the draws before it, in the first file:")
            for row in before:
                print(f"    {show(row)}")
    return result


if __name__ == "__main__":
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="replace")
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1:]))
