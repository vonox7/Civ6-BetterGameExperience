# Plan for 2026-12-28, about 10 hours without the user

Starts with the user's first message of the day. Written on 2026-12-27, 22:45. Results go into BACKLOG.md; delete this file when the day is reviewed.

## Rules of the day (user)

- **Allowed without asking:** start games, push `testbed*` and pull request branches to the fork, open pull requests (also on the main repositories), answer comments on our own pull requests.
- **Never without a go:** write on Discord. Drafts only.
- **Kept for the evening** (the user decides): comments on pull requests of others (test results for OzrielTheLost are drafted), the FireTuner question below, anything that changes how the game plays.
- Not merged, not force-pushed, nobody else's branch touched. At most 4 new pull requests in the day, each reviewed by a second agent and with steps to reproduce. Weak results: no pull request, a note instead.
- One topic at a time in the games. A topic stuck for 60 minutes is written down and left. Watcher on while games play; notes pushed after every block.
- BBG #690 in all runs; saves only cleaned and scanned; new code in English; Windows: compile and unit tests only, and said so.

## Blocks

| # | hours | what | done when |
|---|---|---|---|
| 0 | 0:15 | Keep the Mac awake, look at comments on #44, #45 and #690, check that `main` has not moved | state known |
| 1 | 1:15 | **Host crash after removing an absent player** (BACKLOG, "New bug in BGE main"). Branch on `origin/main`: BGE leaves absent turns alone until the match is loaded. Must still end turns of players who drop later | quick start: 0 crashes of 5, control crashes; a player who leaves in the match still gets their turns ended; reviewed; pull request |
| 2 | 3:00 | **Mac tests of OzrielTheLost's pull requests**: 34, 36, 40, then a short check of 31, 32, 35, 37. Steps in BACKLOG | a table for each: unit tests, installed or not, two-player game with the switch on and off; comments drafted for the evening |
| 3 | 1:45 | **Three sync features that never install on Apple Silicon** (list A, 1). Rebase `8704156`, long match, a provoked difference, `cache_synchro=verify` | installed in both games, 0 wrong hashes, a provoked difference is repaired; reviewed; pull request |
| 4 | 0:30 | **Skip the logos on the Mac by default** (list A, 2) | 10 starts of 10 reach the menu, time saved measured; pull request |
| 5 | 1:15 | **Testbed improvements for others** (list B): the small ones as options | pull request for what is useful to players; the rest prepared |
| 6 | 1:00 | **Other gaps on the Mac** (list A, 3 to 6): measure whether they are worth it, port at most one | numbers in the list, or a pull request |
| 7 | 0:45 | Evening report: results, pull requests, drafts for Discord and for OzrielTheLost, open decisions; notes, clean up | report ready |

About 15 minutes of reserve. If time runs out: 6 goes first, then 5. If a block ends early: 20 plain turns and the review for the changed network address (`testbed-reconnect-fix`).

**Order:** the crash comes before the Mac tests, because removing a missing player is in many of our own test recipes and would disturb them.

## List A: what is off or missing on the Mac

From BGE's own table (`analyses/macos/README.md`), its code, and the logs of our games on 2026-12-27.

| # | what | state on the Mac | our chance |
|---|---|---|---|
| 1 | Sync check cache of the host, sync notes with sync repair, queue flush after loading | **ported, but not installed in our games on Apple Silicon**: "pas de mémoire exécutable à moins de 120 Mo" (1227-221635, 1227-221958). Reason: no free memory near the exe for the detours | high: fix `8704156` exists, 2 short runs |
| 2 | Skipping the logos (`sauter_logos`) | off by default, as it hung the start. Fixed in `main` by #43 (23 Dec), not in 0.17.0 | high, small. Goaterino asked players on Discord to leave it off until a fix is out: ask in the pull request text |
| 3 | OzrielTheLost's Mac parts of 34, 36, 40 | in open pull requests, off until tested (`macos_essai=on`) | block 2 |
| 4 | Faster loading: `fin_chargement`, `sqlite_sans_stats`, `textes_directs`, `mods_lecture`, `ramasse_miettes`, `pool`, `assets`, `bdd`, `config_gardee`, `localisation`, `vsync` | absent; the table calls them specific to the Windows exe | unknown: measure where the Mac spends its loading time first (boot 21 s, 8 s of it graphics libraries) |
| 5 | Pictures and sounds of team pings (`medias`, mod `BGEPings`) | absent; a host leaves the mod out when a Mac plays, so **everyone in that lobby** loses them | medium: needs Mac textures and a Mac sound bank |
| 6 | `liste_parties` (lobby list drawn once per frame), `config_menu` (second mod setup in other languages) | Windows modules without a row in the table: check | small, if they apply |
| 7 | Compact sync check of 37, `controles_perimes` of 35 | not ported, by their author's description | only after 31 to 37 are merged |
| 8 | Points of `analyses/macos/TESTS.md` never tried on a Mac: provoked desync, large network pieces, a player leaving, two leaving at once | open | our testbed can do the ones between two Macs; note results in block 2 and 3 |
| - | `relecture_sur_place`, `journal_chokepoints`, `maths_communes` | absent on purpose or diagnostic | nothing to do |
| - | App not notarized (right-click to open) | needs an Apple developer account | Goaterino only |

## List B: testbed improvements to contribute

| # | what | today | how to contribute |
|---|---|---|---|
| 1 | No sound (menu, boot, game) | `shim.m`, macOS audio calls | option in BGE for the Mac, off by default; useful with two games or in the background |
| 2 | Match starts at once instead of after 10 s | `civ.py`, the lobby's own `Launch_Instant` | host option, off by default. First after block 1: the instant start is what showed the crash |
| 3 | Faster into the menu | logos | list A, 2 |
| 4 | Several games on one Mac, each with its own saves, options and logs; window position | `civ.py`, `shim.m` | short guide in `analyses/macos/` |
| 5 | Compare two players' random numbers (`tools/rand_turns.py`, `rejoin_camps.py`), read crash reports with BGE's offsets (`crash.py`), check a save (`save_check.py`), remove Steam ID and name from a save | testbed tools, the last one only as notes | own small pull request with the tools for bug reports |
| 6 | Watcher, scenario runs, speed runs, profiler | testbed, partly on side branches | with the whole testbed, see below |
| 7 | Clearing the notification panel completely | `77612a3`, not tried in the game | own fix, only if time is left |

**Decision for the evening:** the whole testbed as one contribution. It needs a patch that keeps the game's debug console open in network games. That patch must not get into BGE, because its absence is what stops players
from running commands in matches with others. Choices: contribute everything without the patch (then only single player runs work), or keep the testbed on the fork and link to it. Suggestion: the fork.
Before any of it: merge the `Harness:` commits of the side branches into `testbed`.
