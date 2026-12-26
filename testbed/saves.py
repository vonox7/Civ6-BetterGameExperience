#!/usr/bin/env python3
"""The speed of a save, which mods it needs, and whether they are installed here.

    python3 saves.py [save]...     all saves of the testbed without a name

The game's own menus refuse a save whose mods are missing; `Network.LoadGame`, which civ.py uses, does not. The match then
goes on with wrong rules: the crash at turn 109 of multi_t107 came from its missing AI mod.
"""
import re
import sys
from functools import cache
from pathlib import Path

SUPPORT = Path.home() / "Library/Application Support"
STEAM = SUPPORT / "Steam/steamapps"
SAVES = SUPPORT / "BetterGameExperience/testbed/saves"
# In the header of a save: a list of mods, each with its id and its title (JSON, one text for each language).
ID = re.compile(rb"\x54\x5f\xc4\x04\x05\x00\x00\x00.\x00\x00\x21\x01\x00\x00\x00([^\x00]+)\x00", re.S)
TITLE = re.compile(rb"\x72\xe1\x34\x30\x05\x00\x00\x00...\x21\x01\x00\x00\x00([^\x00]+)\x00", re.S)


def plain(mod_id):
    return mod_id.decode().strip("{}").lower()


@cache
def installed():
    """Ids of the mods on this Mac: the game's, those of Steam's workshop, the player's own."""
    ids = set()
    for root in (STEAM / "common/Sid Meier's Civilization VI/Civ6.app/Contents/Assets", STEAM / "workshop/content/289070",
                 SUPPORT / "Sid Meier's Civilization VI"):
        for sub in ("DLC", "Base") if root.name == "Assets" else (".",):
            for file in (root / sub).rglob("*.modinfo"):
                if m := re.search(rb'<Mod\s[^>]*?id="([^"]+)"', file.read_bytes(), re.I | re.S):
                    ids.add(plain(m[1]))
    return ids


def mods(save):
    """{id: name} of the mods a save was played with."""
    data, found = Path(save).read_bytes(), {}
    for m in ID.finditer(data):
        title = TITLE.match(data, m.end())
        title = title[1].decode(errors="replace") if title else ""
        name = re.search(r'"en_US",\s*"text":\s*"([^"]*)"', title) or re.match(r'\{"([^"]*)', title)
        found.setdefault(plain(m[1]), re.sub(r"\[[^\]]*\]", "", name[1]) if name else m[1].decode())
    return found


def speed(save):
    m = re.search(rb"GAMESPEED_(\w+)", Path(save).read_bytes()[:1000])
    return m[1].decode().capitalize() if m else "?"


def missing(save):
    """Names of the mods of a save that are not installed."""
    return sorted(name for mod, name in mods(save).items() if mod not in installed())


if __name__ == "__main__":
    for file in [SAVES / f"{name}.Civ6Save" for name in sys.argv[1:]] or sorted(SAVES.glob("*.Civ6Save")):
        lost = missing(file)
        print(f"{file.stem}: {speed(file)} speed, {len(mods(file))} mods, " + (f"NOT INSTALLED: {', '.join(lost)}" if lost else "all installed"))
