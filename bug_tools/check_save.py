#!/usr/bin/env python3
"""Can a save be unpacked, and what is needed to load it?

    python check_save.py <save.Civ6Save> [...]

Prints game version, speed, map size, the saved player's leader, players, and the mods with their Workshop number. Exit code 1 if a save is damaged.
"A packed part breaks off" is what a save looks like whose upload or download was cut. The other way round, a save that can be unpacked need not be
good: the game writes no checksum, a cut in the last bytes that are not packed is not seen, and whether the game loads it is not tried.
"""
import json
import re
import sys

import civ6save


def title(raw):
    """The English title of a mod from its JSON {"LOC_…": [{"locale": …, "text": …}]}, else the key or the text itself."""
    try:
        (key, texts), = json.loads(raw).items()
        by_language = {t.get("locale"): t.get("text") for t in texts}
        name = by_language.get("en_US") or next(filter(None, by_language.values()), key)
    except (ValueError, AttributeError, TypeError):
        name = raw
    return re.sub(r"\[[^\]]*\]", "", name).strip()  # Without [COLOR_…] and [ICON_…].


def mods(save):
    """(id, title, Workshop number or "") of each mod."""
    found, current = {}, None
    for tag, value in save.strings():
        text = value.decode(errors="replace")
        if tag == civ6save.MOD_ID:
            current = found.setdefault(text.strip("{}").lower(), ["", ""])
        elif current and tag == civ6save.MOD_TITLE:
            current[0] = current[0] or title(text)
        elif current and tag == civ6save.WORKSHOP_ID:
            current[1] = current[1] or text
    return [(mod, *rest) for mod, rest in found.items()]


def report(path):
    try:
        save = civ6save.read(path)
    except (OSError, civ6save.Damaged) as e:
        print(f"{path}\n  DAMAGED: {e}")
        return False
    print(f"{path}\n  can be unpacked: {len(save.data)} bytes, the game itself {len(save.parts[-2][1])} unpacked")
    for name, tag in (("game version", civ6save.GAME_VERSION), ("speed", civ6save.GAME_SPEED), ("map size", civ6save.MAP_SIZE), ("leader", civ6save.LEADER),
                      ("players", civ6save.PLAYER_NAME)):
        print(f"  {name}: {', '.join(save.values(tag)) or '-'}")
    found = mods(save)
    print(f"  {len(found)} mods and DLCs:")
    for mod, name, number in sorted(found, key=lambda m: (not m[2], m[1].lower())):
        print(f"    {name or '?'}{f' (Workshop {number})' if number else ''} {mod}")
    return True


if __name__ == "__main__":
    civ6save.plain_output()
    if len(sys.argv) < 2 or sys.argv[1] in ("-h", "--help"):
        sys.exit(__doc__)
    sys.exit(0 if all([report(path) for path in sys.argv[1:]]) else 1)
