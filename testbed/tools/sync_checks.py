#!/usr/bin/env python3
"""What each end-of-turn sync check found, and where the two sides first rolled differently.

  python3 testbed/tools/sync_checks.py <host Logs folder> [<client Logs folder>]

Reads only. Per check: turn, archives repaired in place, created and deleted on the client, KB sent, whether
everyone (or the client) reloaded, and the archive types. With a client folder, the first row of RandCalls.csv
that differs in each turn; rows of a turn that one side did not play completely are compared as far as they go.
Archives of units, cities, map, players count as "game", the rest (AI::*, Visibility, Control ...) as "cache".
"""
import collections, itertools, os, re, sys

CACHE = re.compile(r"^(AI::|GlobalAI|BehaviorTree|Control::|Visibility::|Player::Units)")


def checks(folder):
    turn, out, cur = None, [], collections.Counter()
    for line in open(os.path.join(folder, "net_message_debug.log"), errors="replace"):
        if m := re.search(r"Game Turn Ended: (\d+)", line):
            turn = int(m[1])
        elif m := re.search(r"AutoArchive out of sync .*AutoArchive=(\S+) ", line):
            cur[m[1]] += 1
        elif m := re.search(r"Net SEND.*size=(\d+).*NetSyncSnapshot : numDeltaArchives=(\d+).*numDeleteArchives=(\d+), numCreateArchives=(\d+)", line):
            out.append([turn, int(m[2]), int(m[4]), int(m[3]), int(m[1]) // 1024, cur, ""])
            cur = collections.Counter()
        elif out and re.search(r"Net RECV \([1-9]\d*\) :NetSnapshotRequest", line):
            out[-1][6] = "RELOAD"
    return out


def rolls(folder):
    turns = collections.defaultdict(list)
    for line in open(os.path.join(folder, "RandCalls.csv"), errors="replace"):
        parts = [p.strip() for p in line.split(",")]
        if parts[0].isdigit():
            turns[int(parts[0])].append(parts[1:])
    return turns


def main():
    host = sys.argv[1]
    diff = {}
    if len(sys.argv) > 2:
        a, b = rolls(host), rolls(sys.argv[2])
        for t in sorted(set(a) & set(b)):
            for i, (x, y) in enumerate(itertools.zip_longest(a[t], b[t])):
                if x != y:
                    diff[t] = f"roll {i}: {x and x[0] + ' ' + x[-1]} / {y and y[0] + ' ' + y[-1]}, after {a[t][i - 1][-1] if i else '-'}"
                    break
            else:
                diff[t] = f"all {len(a[t])} rolls equal"
    for t, delta, create, delete, kb, kinds, reload in checks(host):
        game = {k: n for k, n in kinds.items() if not CACHE.match(k)}
        print(f"{t}: {delta} repaired, {create} created, {delete} deleted, {kb} KB {reload}")
        if kinds:
            print("    game: " + (", ".join(f"{k} {n}" for k, n in sorted(game.items())) or "none") + f"; cache: {sum(kinds.values()) - sum(game.values())}")
        if t in diff and not (reload == "" and delta == 0 and "equal" in diff[t]):
            print("    " + diff.pop(t))


main()
