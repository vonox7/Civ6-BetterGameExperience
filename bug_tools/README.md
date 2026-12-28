# Tools for bug reports

Three small scripts for desync and crash reports. Python 3.8 or later, nothing to install, on Windows, macOS and Linux. They only read the files you name;
`clean_save.py` writes a new file next to them. On Windows, `py` starts Python.

| script | answers |
|---|---|
| `compare_random.py` | On which turn did two players of a match first draw different random numbers, and for what? |
| `check_save.py` | Can a save be unpacked, and which mods does it need? |
| `clean_save.py` | Replaces the Steam IDs and names of the players, so that a save can be attached to a public issue |

## Where did a desync begin?

Each player sends `RandCalls.csv`. The game writes it anew at each start, so copy it before starting the game again.

- Windows: `%LOCALAPPDATA%\Firaxis Games\Sid Meier's Civilization VI\Logs\`
- macOS: `~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Logs/`

```
> python compare_random.py host\RandCalls.csv client\RandCalls.csv
  5 turns compared (6 to 10), 1 differ, first turn 6
  a game was loaded or repaired around turn 6: compared there only as far as both files go
  turn 6, draw 61:
    first file:  Barbarian camp location: 0 of 1, seed 997663602
    second file: Barbarian camp location: 1 of 2, seed 997663602
```

Here both games had drawn the same numbers up to the 61st of turn 6. Then one of them saw one possible place for a camp, the other two. So the
difference is in what the games know about the map, before that draw.

- The first and the last turn of a file are left out, as they may be there only in part. If an older save was loaded, only the turns that follow count.
- A player who left and came back has turns that are missing or there only in part. Missing turns are left out. In the others both games are compared as far
  as both files go, and the script names these turns. It sees them by the seeds: the game computes each one from the one before.
- If the host repaired a player's game after a desync, the seeds jump in the same way. The draws before the repair are compared like any others.
- One case cannot be told apart: a player whose game stopped drawing too early and was then repaired looks like one who left. The script then reports no
  difference. If nobody left or loaded, treat the turns it names, and any missing between them, as suspicious.
- "NOT COMPARABLE" means that both files have the turn, but parts of it share no random number. That is no good sign: the two games may differ there.
- If a draw has another reason in both games, one of them did something the other did not. The draws before it are printed too.
- No difference does not mean that there is no desync: not everything draws a random number.

## Is the save any good?

```
> python check_save.py AutoSave_0076.Civ6Save
```

It unpacks the save completely, so a file that was cut in an upload is found. It also prints game version, speed, map size, players and the mods with their
Workshop numbers.

It says "can be unpacked", not more: the game writes no checksum, so a few wrong bytes may stay unseen, and so does a cut in the last bytes, which are not
packed. It does not try whether the game loads the save, and does not know which mods are installed.

## Sharing a save

```
> python clean_save.py AutoSave_0076.Civ6Save
```

This writes `AutoSave_0076_clean.Civ6Save`. A save of a match holds the Steam ID and the name of every human, not only yours. Names are also in the messages
of the game, which are packed.

- The result is searched for the names and IDs of the header, as written there; IDs also in the other forms they have (Steam: `[U:1:...]`, `STEAM_0:...`, the
  short number, hexadecimal, 8 bytes; Epic: another case, with dashes, 16 bytes; both: UTF-16 as Windows writes it). If one is left, nothing is written, and you see how often it is there and the first places.
- If a player is called like something in the game, the search may find that instead: look at the places it prints, then use `--anyway`.
- Names in another case or inside other words are only a warning. Most of them are harmless, such as a player "Rome" and the text key
  `LOC_CITY_NAME_ROME`. The same name as a word of its own stops the script.
- If the header has neither a name nor an account, there is nothing to search for, and nothing is written. Then say what to replace: `--also <name>`.
- `--also <word>` replaces another word, for example a real name in the name of a city.
- A name of one letter cannot be replaced. If a player is called like a type of the game (`BARBARIAN`), load the cleaned save before you share it.
- Not replaced: the mods, leaders, version, and the random marks BetterGameExperience puts into a lobby.
- The seats stay as they are. In a cleaned multiplayer save nobody has the account of a seat any more, so the game puts them on
  other seats. Before the start, each player changes to a seat of the match in the lobby, and the host sets a seat that is left over to AI. Otherwise the
  lobby waits for a player who never comes.

**What it does not find:**

- the earlier name of a player who was renamed during the match, and names of people who are not in the header
- a name in parts or in other spellings: without the clan tag, a nickname, other letters or accents, other encodings than UTF-8 and
  UTF-16 as Windows writes it (little-endian)
- names of cities, units and religions that somebody typed, unless you name them with `--also`
- names of two or three letters outside the places where the game keeps names
- IP addresses, paths and e-mail addresses

**Before you share it:**

- Read what the script prints, and do not post that: it holds the names, and the path of the save with your user name.
- The name of the file is public too, and so is the name of a zip. Rename it if it says who you are.
- Zip only the cleaned file, not the folder with the original.

## Tests

`python test_bug_tools.py`, on small invented saves.
