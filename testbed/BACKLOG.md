# Backlog: where things stand

The only place for the state of the work. Details and exact commands: `Now` in the journal of each topic.

## Now (2027-01-01, 22:45): fix by impact, then the finish line

The user changed the rule: we fix what reaches a game and write down the rest (HANDOVER, "Fix by impact"). Target: README, goal 8. Results: [journal/finish_line.md](journal/finish_line.md).

**All our pull requests up to #78 are merged** (1 January); all branches below have upstream `a85e7a1` merged in. Still open: BBG #690.

1. **20 long matches** with the branch `finish-line` (build `fl7`), Mac only for now.
2. **The PC can start again**: the user had the limit in AWS Settings raised to $120 (the forecast blocked it). The real limit stays **$20 a month**, ours to watch: `win.sh cost`; `start` refuses when four more hours could pass $19. 8.4 hours are left in January.
3. **Leftover AI plans: mostly our test setup** (2 January, journal/finish_line.md). The game ends them itself when a human takes a seat during a match; they only survive in a loaded save. `leftover-plans-rest` lets them rest, in place of what BGE #79 does.

5. **Two PCs and two Macs: not on the rented machine.** With one game its processor is already at 80 % (4 cores, one match of 6 players at turn 60; 5 GB of 16 GB memory). It would need a second or larger machine, so more than the $20.

| branch | what | next |
|---|---|---|
| `finish-line` | upstream + the five branches below, no test logging | build for goal 8 |
| `windows-trade-window` | the trade window teaches an AI nothing, on Windows (shown: `k2` without, `k2w` with) | open as BGE #81 |
| `free-cities-raid` | the free cities' raid starts alike after a return (shown: `r5` without, `r6` with). A real desync, also between two PCs | open as BGE #80, builds on #79 |
| `divide-by-zero` | Mac: a division by zero gives a PC's result | **shown** (`r1`, `r2`). Draft 26 in the fork |
| `unanswered-offer` | an offer nobody answered counts as a talk only on that player's computer (on `free-cities-raid`) | **shown** 1 January: `cutA` without (1 repair on both), `cutB` with (0). Draft in the fork next |
| `leftover-ai-plans` | groups of a leftover plan count their units | open as BGE #79; replace by the next line (user decides) |
| `leftover-plans-rest` | an AI's plans rest while a human has the seat (on `leftover-ai-plans`) | **shown** (`g8`, `g11`: 0 repairs, before 2 and 1). Draft 25 in the fork; the user decides about #79 |
| `valuation-log` | logging, testbed only | never a pull request, not for goal 8 |

### Mac against Windows: nothing for desyncs is missing (code of `finish-line` read on 1 January)

Apple silicon and the PC (1.0.12.74) have the same fixes for desyncs, hangs and crashes. Left, none of it changes the turn time:

- **Mac lacks:** faster loading and two small features, see the planned pull requests below.
- **Windows lacks:** background autosaves (Goaterino: too little gain for its size). Its TBB was never checked for the race that `jobs` fixes on the Mac.
- **Intel Macs do not matter** (user, 1 January): only what is nearly free while writing a pull request. They have no bit fix by default, and one in the match switches them off for everybody.

### Planned pull requests: ports to the Mac (user, 1 January; after the desyncs)

Each as its own draft in the fork first. Measure the loading parts on the Mac before porting: only what really saves time there.

| # | what | size | Windows code |
|---|---|---|---|
| 1 | Accept teammates' delegations | about 10 lines; the changelog says "no effect on Mac" | `proxy/src/ui.rs:669`, goes to `startup_proxy/src/macos_ui.rs` |
| 2 | Ping pictures (and the sounds' bank); today the host leaves the media mod out if a Mac plays | medium | `startup_proxy/src/medias.rs`, `macos_signaux.rs:18` |
| 3 | Options tab: hide the loading settings that do nothing on a Mac, until they are ported | small: `windows = true` on those entries | `startup_proxy/src/options_proxy.lua:272` |
| 4 | Loading: `textes_directs`, `sqlite_sans_stats` | small to medium each | `startup_proxy/src/lib_windows.rs:280-295` |
| 5 | Loading: `bdd` + `config_gardee` keep the databases over a reload; also shortens "everyone reloads" | large | same |
| 6 | Loading, the others: `assets`, `ramasse_miettes`, `mods_lecture`, `vsync`, `pool` | measure first | same |

### What our matches did not do yet (bot: `congress.py bot=next`)

Policies, governments, governors, envoys, pantheon, religion, great people, war and peace between people, deals between people, a player away for several turns (`away@<turn>`), the whole match resumed after restarts (`resume@<turn>`), four people, spies, naval war, the host leaves, turn timer. A tester on #71 plays with BBG Expanded and MPH, which we do not have installed.

### Written down, not worked on (no effect on a game seen)

- **`Move Unit` after a return:** a plan an AI left in a human's seat fails once on the computer that joined in the middle of the turn (`k2n`, `k2x`, `k4`, `k5`). Random numbers equal; probably the start of the repair in `k5`, see 3 above. Two guesses were built and removed: making the
  list of reachable tiles again, and the AI's influence map. Neither helped (`k2n` had both).
- **City ratings of one AI, Mac against PC**: solved, branch `religious-targets`.
- **Pyramids rating** 20 apart between two Macs once (`k2m`, turn 80).
- 21 effects more after a city was taken (`x16`); 18 conditions of effects that can answer "never".
- An AI turn that never starts (`k1`, PC host, turn 71) **is** on the "fix" list if it comes back: letting the held event go after 12 s helped twice, the cause is not known.

## Before (2026-12-30, 10:00)

**Merged:** BGE #53 to #56, #58 (30 December), and OzrielTheLost's #31, #32, #34 to #37, #40, #41 (their bit fixes are now on by default on Apple silicon, off on Intel). **Open:** BGE #67, #68, #69 (below), BBG #690 and Goaterino/BetterBalancedGame#4. `all-fixes` and the fork's `main` hold BGE `main` b8b5048 (0.18.0 in preparation); newest tested build `all-fixes-9`: 6 turns, 3 players, a trade and a restart, no desync, random numbers equal (1230-224717). Before it `all-fixes-8`: 7 turns, 3 players, trades and a restart, no desync, all bit fixes on by default (1229, `m3`).
Merging main: `tools/merge_tables.py` joins the address tables of `patch.rs`, the only large conflict.

**First priority (user, 30 December, 22:45): Goaterino's list of sync parts missing on the Mac.** The user promised Goaterino on Discord to put it first, and to test all fixes on Mac **and** Windows from now on, with Mac and PC in one match "in the next ~week" (AWS machine, memory `windows-machine-aws`).

| Goaterino's list | state |
|---|---|
| `creation_sur_place`, `loyaute` | in #60 |
| `relecture`, 3 of 14 on the Mac | the other 11 in #60 |
| compact check, compressed repairs, `index_synchro` | in #60 |
| `controles_perimes` | in #60 (261 lines); our #66 closed |
| `baisse_bits` (Mac host) | in #60; our #65 closed |

**31 December: all of it is in our open BGE #67 (`mac-sync-parts`): both commits of #60 plus the fix for coastal cities. Tested on Apple silicon and with the unit tests on real Windows files. #65 and #66 are closed (31 December, the user's decision). Reviewed on 31 December: no important issues. Still to run: Intel Mac, Mac and PC, network drop in a compact check.**

**The two fixes for goal 6 are open on the main repository since 31 December, with the user's yes.** Merge order: #67, #68, #69, each builds on the one before.
1. BGE #68, `mac-clearing-ban`: a congress ban on clearing woods differed once on every player. Own bit; off with `clearing_ban=off`.
2. BGE #69, `mac-rejoin-same-state`: nothing differs after a return any more. Own bit, no switch of its own.

They are the drafts 10 and 11 of the fork (closed; branches `woods-ban-pr`, `loaded-game-pr`) with all names and log lines in English, the user's wish. Same logic; no multiplayer match since the renaming then; made up on 31 December (`m1`, `m2`, `x1` to `x5`). `all-fixes` still has the ban fix under its old names (`interdiction_recolte`): replace it when main is merged.

The Windows parts are written and ran in matches on 31 December: branch `windows-shared-fixes`, [journal/crossplay.md](journal/crossplay.md). #67 + both = build `prs1`: 152 checks, 0 repairs. `macos_essai=off` does **not** turn such fixes off on Apple silicon, the setting only counts on Intel. All in `journal/sync.md`, 31 December.

**So port nothing of this again: OzrielTheLost's open BGE #60 "macOS: port the remaining sync fixes" (30 December, 10,612 lines) has all of it, but it never ran on a Mac.** Our part is the test. Worktree `.worktrees/pr60` (local branch `test-pr60`), build `pr60`, results in `journal/sync.md`, 30 December. **First evening: 4 of 5 scenarios clean, no crash; one fault found (a city created in place cannot build ships, its AI data differs at every check).** Comment for #60 drafted in `wip/pr60_comment.md`, not posted: needs the user's yes. Next: matches of Mac and PC with it.

**Opened on the main repository on 30 December, closed on 31 December because #67 contains both**

1. **BGE #65 `mac-lower-bits`** (port of `baisse_bits`, 79 lines): a player with fewer bit fixes joins a Mac host. Without: everyone reloads at the end of 84, 85 and 86. With: one reload at 83, then no difference to 88 (`wip/bits.sh`).
2. **BGE #66 `mac-old-checks`** (port of `controles_perimes`, 81 lines instead of 486): the leftover check of the last match. Without: 888 false repairs, 7.7 MB, and the game of the joined player crashed (once in one run; left out of the pull request, it is public). With: dropped, 3 turns equal (`wip/old_check.py`).

Details of both: `journal/sync.md`, 30 December. 

**Windows-only parts that matter for desyncs** (all of `main` since 26 December read, 29 December 2026; modules of both platforms compared). Every other sync change of these days has its Mac part.

| order | part | what goes wrong on a Mac | size on Windows |
|---|---|---|---|
| 1, in #67 | `baisse_bits` (#34) | Mac host, a player with fewer bit fixes joins a running match (an Intel Mac: 0, Apple silicon: 5 since 29 December): the host only logs it, that player desyncs every turn. Windows lowers the bits and reloads everyone once. `macos_reload.rs` already has the three functions it needs | 131 lines |
| 2, in #67 | `controles_perimes` (#35) | Mac host leaves a match and hosts another without a restart: old checks compared with the new match, false repairs of MBs. Show it on the Mac first | 486 lines |
| 3 | `relecture` (#32) | a Mac client that got a repair loses what only a load builds: ships cannot enter cities, AI plans and city sites gone, the same difference returns. 3 of the reads are ported (`relecture_mac.rs`), about 10 are not. Start: map plots, settle sites, AI operations | 2,658 lines |
| later | `creation_sur_place`, `loyaute`, `synchro_commune` (#34) | full reload where Windows builds the missing object; loyalty never compared | about 4,900 lines |

- **Test for 1:** `interdiction_recolte=off` on the joining game gives it 31 bits against 63 in `all-fixes`; on `main` a build with fewer `MAC_SANS_ESSAI`.
- **Measured on 31 December for the scripts (up to 5 % of inputs differ in the last digit, journal/crossplay.md), no desync seen from it:** `exp`, `pow`, `expf`, `logf`, `powf` come from Apple's library on the Mac and from `ucrtbase` on Windows. They may round differently (Windows with and without FMA already did, `exp` in 0.14 % of inputs). Goaterino's notes say it does not desync in practice; nobody measured it. Cheap to measure: the same inputs on the AWS machine and here.
- Not a desync: #41, the option for teammates' delegations is shown on the Mac but `patch_delegations` is only called in `proxy/src/ui.rs` (about 10 lines).
- On both platforms, never tried in a match: Fair Wonders with the culture victory (466312b, 72235e8), Minimum War Duration (12e3480).

**Speed, later** (nothing to do for desyncs)
- `synchro_compacte`, `synchro_compacte_regle`, `index_synchro` (#37): smaller sync checks and a table index, 3,660 lines, Windows only. Gain with large mod lists (152 mods: 36 s to 3 s a turn) and 6 players; measure first what a Mac host spends there.
- Loading, Windows only: `assets`, `bdd`, `sqlite_sans_stats`, `textes_directs`, `config_gardee`, `mods_lecture`, `ramasse_miettes`, `pool`, `zones`, `vsync`. Most are about the Windows exe; look at `bdd` and `textes_directs` first.

**Opened on the main repository, drafts in the fork closed:**
- BGE #58 `trade-window-lock` (**merged 30 December**): gap in our #51, found by Goaterino by reading. The AI's thread can add a city while the trade window is undone. Seen in the game: 3 overlaps in 4,700 ratings, 0 in 2,500 with the lock; the desync itself not seen. `journal/sync.md`, 29 December.
- BGE #59 `ci-retry` (starts a CI job again that never got a Mac runner): **closed by the user on 29 December**, "we can do it if we think its really needed". Do not open it again unasked.

**Next for desyncs, in this order**
1. **Remembered map after a load** (`routes_memorisees` c9ebb80, `couche_commune` e59eea2 on `testbed-sync-relays`). The only difference left in 1229-125859 after a restart: `Visibility::Instance.m_aExplicitLayers` of 7 viewers, 360 KB. With both fixes 0 (1227-192158).
   **Must have its Windows part from the start:** a Mac that no longer rebuilds would differ from a PC when everybody loads. Windows addresses of about 5 functions are missing; the real 1.0.12.74 files are on the AWS machine, or Goaterino looks them up.
2. The table above, in its order. Without a Windows part, so it can be done first.
3. Ported but not tried in a match, by the table: `conversions`, `coalesce`, `relink`, `resynchro_volume`, `priorites` (new, it installs on Apple silicon).

## Before (2026-12-28, 20:30)

**All our pull requests on BGE are merged:** #49 at 19:19, #44, #45, #46, #47, #48, #50, #51 and #52 at 19:55. BGE's `main` is 15b8dd0. Open: BBG #690 (ours) and the same fix on Goaterino's fork, [Goaterino/BetterBalancedGame#4](https://github.com/Goaterino/BetterBalancedGame/pull/4). Of others, still open on BGE: #18, #31, #32, #34 to #37, #39, #40, #41.

**What Goaterino wrote on Discord (28 Dec, 19:15 to 19:43)**

- **No "features / fixes that bring very little return for the amount of code they add".** Example: our #52, "less than half a second on a late game rollover for a whopping 1.5k added lines" (it was merged all the same).
- "Sometimes the AI really overengineer solutions for problems that are pretty minor in comparison to much bigger changes that can be seeked elsewhere." The first target an AI chooses "is rarely the right one".
- The turn rollover "has already been mined quite a lot". **The menus before a game had very bad code, much time to gain there for little effort.**
- OzrielTheLost's 31, 32, 34, 35, 36, 37 ("very nice one") and 40 as **one pull request**, refactored to less code; Goaterino then reviews it, does the missing reverse engineering, and merges. For the 4 versions of the game (which four: ask). Goaterino adds #41 alone.

**What the user answered (19:54):** agrees; will make some changes only on the own fork, to go faster and with more confidence; would like the turn rollover at least 3 times faster and has found several possible gains, but it need not be the focus of the next weeks if Goaterino says so. **Goaterino's answer to that is not known yet.**

**New way to a pull request (user, 28 Dec):** idea first, smallest code, **draft in the user's fork, the user reviews summary and code there**, only then the main repository. All steps: HANDOVER.md, "From an idea to a pull request". No pull request is waiting to be opened directly any more.

| finished, not a pull request | product code | gain | where it goes (proposal) |
|---|---|---|---|
| Match list on the Mac (`mac-match-list`, 9b980aa) | 4 lines | the list of online matches is drawn once per frame; only Windows had it | **merged as BGE #53** |
| Animation limit (`animation-limit`, 097e57f) | 188 lines | 0.2 s a turn in a normal view, 1.3 s with many units of others in view | **stays in the fork** and on in the testbed: fails the new gate |
| Woods ban (c41ba9f), #36 beside the hash cache (24168b0) | | | go into the one pull request, they build on #34 and #36 |
| Message after 20 s without an answer from a player | about 200 lines | LAN matches only | dropped |

**Next, in this order**

1. Answer Goaterino on #55 and #56. #45 and #50 tested by somebody on Windows, then the Windows part of #51.
2. The one pull request of OzrielTheLost's seven. Speak with OzrielTheLost first, it is their work (user). Start: branch on `origin/main`, merge 34, 35, 36, 37, 32, 40, 31 (order and conflicts: journal/sync.md, `oz-all`), then shrink.
   Ideas: #37 without the sketch exchange (digest, else the game's own full table); addresses and relays of Windows and Mac in one table. Sizes in new lines: 34 8,160; 35 +536; 36 +2,717 on 34; 37 +4,293 on 36; 32 2,619; 40 3,106; 31 114.
3. Step back before any new speed work: measure the time in the menus and up to the first turn, as Goaterino suggests, next to the turn rollover.

**Found on the way, not started:** Confirm in the options can fail in `savePingPrefs`; volume and keys of the team pings may then not be saved, the other settings are.

**Opened on the main repository on 29 December, with the user's yes (drafts fork #4 and #5 closed):**
- BGE #55 `host-ready`: the first "Ready" holds. `tools/lobby_ready.py`: 2 players and 2 players + 1 AI, either one first, held in 4 of 4; without it the host's was lost in 2 of 2. Open: Windows.
- BGE #56 (**merged 29 December**) `mac-text-converter` (was `mac-file-names`): option and module renamed to `faster_text_converter_game_load` (user). First load of `late_t136` 11.8/12.1 -> 9.7/9.4 s. Match of 2 players + 1 AI, one game with and one without: equal for 6 turns (1229-085742). Open: the game as x86_64.
- Not merged into `all-fixes` yet: after they are in main. Idea left: countdown after "Ready" 3 s instead of 10 s, ask Goaterino.

**Saves in the pull requests:** #45, #46, #47, #51, #52 and BBG #690 link one. #50 has none: `ai10_t76` and `cong3_t121` went through without the fix (1228-193258, -194059); `multi_t76`, which hangs, is a real match with another person.

**Check of main (15b8dd0):** match 1228-200625, 3 players, turns 81 to 90, trade and restart: ok, random numbers equal on 8 of 8 turns, 32,325 hashes, 0 wrong. `AI::CityBuild` differed twice (that is what #40 fixes). Unit tests: `startup_proxy` passes; `proxy` crashes on our Mac
in our own test `code_runs_in_the_header` (from #46): only the test, not the game. Fix: 6 lines in the test, draft #3 in the fork. GitHub's `updater-macos` failures on #44, #51, #52 mean nothing: no Mac runner was free. That job does not run the tests of `proxy`.

**Match list: merged as BGE #53** (28 Dec, with the user's word: "its just a mac-backport"; fork #2 closed).
**Tests on the Mac: merged as BGE #54** (28 Dec, the user's yes; fork #3 closed; `test-header-relays`): the crashing test, and by the user's wish GitHub runs the tests of both proxies on macOS as it does on Windows (`updater-macos` tested only the updater and one variant of `startup_proxy`). Tried on GitHub (runs 52376638965 without the fix, 52376641309 with it): both pass, the crash depends on the linker, so GitHub would not have caught it.

**Windows, for each merged pull request** (looked up in the code, 28 Dec; sent to Goaterino on Discord at 20:12 by the user's wish, no answer yet)

| | needs a Windows version? | needs a test on Windows? |
|---|---|---|
| #51 trade screen | **yes, the only one.** The old Windows DLL of June 2020 has the same code path, never seen to fail; needs the current GameCore DLL and somebody who can run it | after that |
| #45 World Congress after a load | no, it has its Windows part | **yes, most important:** it changes what a load does, and has never run there. Save and steps are in the pull request |
| #50 notifications | no, the same Lua on both | yes, short: end an autoplay with many notifications |
| #47 loading pauses | no, Windows had it; its rules moved to a file both share | a normal load is enough |
| #44 crash in libtbb | not known: Windows has another TBB version, not checked for the same race | - |
| #46, #48 | no, Windows always had it | no |
| #52 background autosave | not wanted: too much code for the gain (Goaterino) | no |



**What all-fixes holds** (branch on the fork, worktree `.worktrees/all-fixes`, newest build `all-fixes-5`; the base for all next steps, rules in HANDOVER)

- BGE `main` 15b8dd0 with our #44 to #52; OzrielTheLost's 31, 32, 34 to 37, 40 (their Mac parts need `macos_essai=on`); match list on the Mac; ban on clearing woods; #36 and the hash cache side by side; trade window; three speed options, **off by default**, Apple silicon: `background_saves=on`, `event_limit=350`, `slow_log=350` (`speed`); this testbed.
- Left out, because not proven or not decided: remembered roads (`testbed-sync-relays`), changed network address, terrain random numbers, city-states in one batch, `quick_updates`, `parallel_saves`, `early_ai`, our Pyramids fix (40 does the same).
- **Acceptance match passed** (1228-182341, 28 Dec): 3 players, 39 turns, restart and rejoin, BGE's repair off (the game's own always runs): 78 of 80 checks found nothing, the other two only what a returning player sees, `Visibility::Instance`, about 400 KB each. Next: other leaders, maps and wars.
- Last match with `all-fixes-4` (1228-192057, trade, ban, restart, rejoin, turns 81 to 93): ok, random numbers equal on 11 of 11 turns, 44,536 hashes, 0 wrong. Lead: `AI::CityBuild` of player 1 differed once at the check after turn 81, the turn in which `do=found` founded a city. The same again in 1228-195757, and only for player 1, who also opened the trade screen on that turn. Not looked into: the script's city, or a second effect of the trade screen that #51 does not cover? To tell apart: one run with `found` and no `trade`.
- Second scenario (1228-185234, `cong_calm_t81`, conquest of a city-state, trade, restart): 38 of 40 checks clean, after the return a decision tree of an AI seat and its unit differed once. **Cause found** (1228-190341, `tree-after-return`): the AI's list of reachable tiles is built at the start of a turn and is not in the save, so after a load in the middle of a turn `Move Unit` fails on that machine. The game's fault, repaired by the game; proposal in the journal, low priority. The same match before (1228-184116): the returning player was given a wrong port and never got in, once in dozens of returns. Both in journal/sync.md, last section.
- BBG #690 is not in it, it belongs to BBG: the test games read it from `builds/bbg-pr690`, a player has to install it separately.
- Conflicts were small: `macos.rs` (both sides kept). From `testbed` only the folder `testbed/` was taken, as that branch still held an older diagnostic version of #44.

**State of each topic** (#44 to #52 are merged, also where a line below still says open)

1. Answer what Goaterino asks for first.
2. **Notification panel: open as BGE #50** (2026-12-28, 62fd341). Hotseat (`tools/hotseat.py`): no hang without it, but 46 entries released after their controls were destroyed, 0 with it. Nothing left to do but answer.
3. **Ban on clearing woods: works, in `all-fixes`** (`woods-ban`, c41ba9f, Mac only, own POL bit 32, needs `macos_essai=on`). With a ban in force: 0 archives differ with the fix (1228-164859), 6 `Player` archives per client without it (1228-170252). Not seen: a voted ban with a real target; the cheat `do=ban` sets none.
   **No pull request yet:** a PC in the match turns it off for everyone. The older Windows DLL has the same fault (`AddChopFeatureBehavior`, pattern found once, `75 0d` to `90 90`); needs a current Windows GameCore and somebody with a PC.
4. **#36 and the sync hash cache on the Mac: solved in `all-fixes`** (24168b0): `executions_mac.rs` now accepts exactly the branch that `messages_retenus_mac.rs` wrote into `0x848ba0`. 1228-164357 (3 players, `do=draws@82+reboot@85`): 44775 checked, 0 differed, 11 checks, random numbers equal on 11 of 11 turns. x86_64: compiles. Not told on #36 yet: offer the commit there, with the user's OK.
5. **Speed.** (Camera over the middle of the map in all these runs, see the table at the top.) `late_t136`, 6 turns, build `speed-1`, 2 runs each, same end state in all six: nothing on 5.68 and 5.65 s a turn, `background_saves` 5.28 and 5.28, with `event_limit=350` too 4.10 and 4.21. Two players: no desync in 4 matches, `event_limit` gains nothing there, `background_saves` about 0.2 s (one match).
   - `background_saves`: branch `background-saves` (a340ce8, on `fork`), reviewed, all points fixed: a lost autosave shows a message in the game, and the game then writes the next one itself. Text `upload/pr-background-saves.md`; **open as BGE #52** (2026-12-28). Not repeated after the fixes: times, two players, quitting.
   - `animation-limit` (2b5c842, on `fork`): **played by the user on 28 Dec (1228-193257), looks good**: becomes an opt-in setting. The waits of 1.3 to 3.5 s in that game (event `0x84`) were leaders talking to the player: left as they are.
   - Loading a save from inside a running game works. The crashes of 28 December were our tool: `civ.load` clicked the load screen away before its button was there. Fixed. **Idea for the loop:** load this way instead of restarting the game between runs.
6. **Message after 20 s without an answer from a player**, with an all-clear: small pull request (about 200 lines) cut out of `testbed-reconnect-fix`. The healing itself is not ready, see Sync 7.
7. **Trade window: open as BGE #51** (2026-12-28), in `all-fixes` (`trade-window`, e7720ce; Mac only, no bit, off with `accord_essai=off`): `AI::Targets` differs at 0 of 3 checks (1228-181537), without it at 3 of 3 (1228-181943). Clean branch `trade-window-desync` (264179b, setting `trade_window`), played by itself (1228-183151 on: 0 of 2 turns differ, 1228-183645 off: 2 of 2, same 40 answers), text `upload/pr-trade-window.md`. Razed city (A1, below): product code missing.

**Decisions of the user still open:** drop our Pyramids fix 42e8243 for #40 (recommended: #40 passed and covers more, only one can be in a build).

**Pull requests of OzrielTheLost (31, 32, 34 to 37, 40), tested on Apple Silicon on 2026-12-28.** Reports posted on #34, #36 (with a correction) and #40. Read them before starting a sync fix. Numbers: journal/sync.md.
- One build of all seven plus #44, #45 and #46 (`oz-all`): 2 matches with 3 seats, 39 turns, a restart and a rejoin each, 0 desyncs. `AI::CityBuild` differed 0 times with `macos_essai=on`, 2 times without.
- #36 installs on Apple Silicon only with #46. #45 and #32 conflict in `relecture.rs` (Windows): with both, #32's early return must go and its `CONVERSION_FIX` must stay behind the setting.
- 31, 32, 35 and 37 have no Mac switch of their own. Not tested: a Mac with a PC, Intel Macs.

**Known traps**
- The host crash while loading (`GameCore_XP2.dll+0x83754`) was our harness, not BGE: a lobby countdown of 0 s started the match twice (5 of 5 crashed, 0 of 6 with one launch). `civ.py` now shortens only the first countdown.
- GitHub takes no `.Civ6Save`, only zip; a new upload answers 404 for some seconds. Clean a save with `bug_tools/clean_save.py` (branch `bug-report-tools`) before it leaves this Mac.
- **While a game runs in GeForce NOW** it holds the Steam login: never open, restart or sign in to Steam then. Single player works with `CIV_OFFLINE=1`, two players do not.

**Community:** BBG's Discord "Better Balanced Game Mod" is also BGE's; the user is a member. Channels `bge-changelogs`, `bge-feedback`, `bug-reports`, `beta-build-feedback`. Merges in BBG: Pebbleton2. Never write there without the user's OK for the text.
BBG 7.6.2 beta (28 Dec) still has the 4 lines that #690 replaces.

**Goaterino's fork of BBG** (`Goaterino/BetterBalancedGame`, asked for on Discord 2026-12-28, 21:25): the source of the BBG beta 7.6.x, which has its own mod ID, so saves made with 7.5.1
do not load with it. Goaterino has no rights on the original repository, so fixes of BBG go to the fork. Our branch is `fix/barb-camp-desync-7.6` in `vonox7/BetterBalancedGame`, worktree
`BetterBalancedGame/.worktrees/barb-7.6`. Checked with `civilized.lua` (1,569 of 2,000 differ -> 0), not in the game. BGE does not contain BBG: it is a separate mod from the Workshop.

Starting Civ 6 for tests needs no question (user, 2026-12-27). Few repeats. The games of all agents wait for one another (lock in `civ.quiet`). The user's focus: **desyncs and the speed of late turns.** One topic at a time.

**Topics in detail** (paused unless named under "Next steps")

1. **Limit for held animations: `event_limit=350`** (`testbed-late-speed`, `journal/late_speed.md` there, build `late-3`). Per block of one player: normal speed for the first 175 ms that the game is held, then
   units 8 times faster; scenery, leaders and icons keep their time. 2 runs of each version, single player, end states all equal per save:

   | version | `late_t136`, 6 turns | `late_t121`, 5 turns |
   |---|---|---|
   | normal | 5.22 and 5.23 s | 6.45 and 6.56 s |
   | `event_limit=350` | 4.07 and 4.08 s | 4.42 and 4.42 s |
   | units 8 times faster (`event_speed=8`) | 3.64 and 3.63 s | 3.87 and 3.80 s |
   | whole picture 8 times faster (`early-ai-1`) | 3.69 and 3.67 s | 3.80 and 3.81 s |

   Played by the user on 28 Dec: looks good. Open: jumps on long routes, a leader talk while units are fast, wars.
   All animations of all players at once is not possible: the game starts none while Game Core computes.
2. **`slow_log=350`** (same branch and build) writes every wait over the limit with its cause, `tools/slow_sum.py` adds up the runs. No "unknown" so far. Longest: fights between two apostles (0.85 s), an
   apostle's walk (0.61 s), missionary (0.58 s). With the limit only the computing of one AI is above it (up to 0.48 s). Use it in all runs from now on; not tried with two players.
3. **Root causes of differences between players** (rule in HANDOVER: causes, not repairs; every run with BBG #690).
   - Congress: the synchronized random numbers part 4 to 9 turns before the congress in 4 of 4 matches without #690 (first on turns 92, 93, 93, 97), in 0 of 3 with it. The congress is only a late symptom. Nothing to add
     to #690. From now on every multiplayer run compares the random numbers each turn (`testbed-congress`, being built).
   - All gameplay scripts of the game, BBG and its helpers and BGE's own changes read (`testbed-causes`, `journal/causes.md` there): no second cause like the camp shuffle in Lua. Left, all from **one player loading alone**:
     A1, **fixed on 31 December for Mac and Windows** (branch `razed-city-after-load`, `journal/crossplay.md`), seen as a desync in a match of 129 turns: once a city is razed, the requirement "city razed" is always met, so the game drops it and the save lacks it; loading makes it new as "not met", and the AI opinion loses whom it is about. By the
     code 5 effects can be lost (razed: seen; culture bombed, 3 for liberated cities: not seen). A fix as a test hook: 0 effects differ after a rejoin (1227-210313), the control had the fault. The other four effects
     were not seen in a match.
   - **Fixes in test builds** (`testbed-sync-relays`, details `journal/sync.md` on `testbed-sync`), only active when every machine announces them. Windows: they compile, none was run, only the culture AI fix has its Windows sites.
     - Culture AI and remembered roads after a load: one game restarted on turn 90, first check 25 archives before (1227-185653), 0 now (1227-192158, 1227-203735). 3 seats with a rejoin: 0 after it (1227-192825).
     - The AI's rating of the Pyramids: parallel jobs read a number that another job renews at that moment; no reload needed. Fixed: 0 of 20 checks differ (1227-204702), before in 3 of 3 runs of that save. One run so far. Changes
       the AI's choice slightly; active in single player too, for simplicity (user, 2026-12-27).
     - World Congress bans clearing woods: the game leaves yield and amount unwritten, so chance memory is compared (turn 101 of 1227-192158). Fix built, not yet seen working.
     - `AI::Targets` (an open trade window teaches the AI on one machine only): fix built, not run. Barbarians' behaviour tree: diagnostic build queued.
   - State of every fix with the next command: `journal/sync.md` on `testbed-sync`, "Now". Not run yet: the acceptance test with all fixes and the repair really off.
   - **Trap:** `reparation_synchro=off` works only in builds with the feature `diag`. All runs up to 1227-204702 had the repair on: a 0 is valid and so is the first check after a restart, later counts above 0 are with repair. The final
     proof needs a `diag` build.
     Rare: B1 BBG hooks counted per living player.
   - Do not watch the clips (user).
4. **City-states in one batch** (`batch_city_states`; `testbed-bundle`, `journal/bundle.md`): about 0.2 s a turn in single player. With two players nothing (1.49 s with and without, 1228-190909 and -191703, no desync), because **the option never acted there**; why was not looked into. Dropped for now, not disproved.
5. **Game of 10 AIs** (`testbed-ai-game`, `journal/ai_game.md` there, saves `ai10_t*`, one a turn): finished, Canada won on turn 225 by diplomacy. Its scenarios load with 1 player (30, 75, 100, 210, 217,
   and 219 instead of 222 for the end). In the older 1-player boots no unit moved on turns 76, 101 and 211: the bot ordered too early, repaired. **Next, after the congress:** 2 players on `mid`, `congress`,
   `war` (each had an alarm, two of them false), `late`, `end`.

**Done since the morning**

- **The 7 reloads of the player's own match** (turns 61, 63, 64, 66, 68, 74, 75; `testbed-reloads`, `journal/reloads.md` there): all lead back to BBG's camp shuffle, which #690 fixes. Shown for 61, 63 and 68,
  well supported for 64 and 66, inferred for 74 and 75. It returns because the local generator is neither saved nor compared and survives a reload. None was unnecessary. #690 is not tested in a real match.
  Left over: on 66 and 74 nearly everything differs one turn after a repair in place, perhaps an incomplete repair. Chase it only if real differences are still repaired in place with #690.
- **Chart of the wait over a game** (`testbed-early-ai`, `tools/wait_curve.py`): seconds a turn without and with `event_speed=8`, `background_saves`, `quick_updates`: turn 2 0.8 and 0.6, 25 1.2 and 0.8,
  49 1.5 and 0.9, 76 5.0 and 2.3, 101 5.7 and 2.8, 111 5.0 and 3.0, 121 7.3 and 3.6, 136 5.1 and 3.3. Two different games (to 49, from 76), 2 to 4 turns each. Animations are most of it; the AIs compute 0.06 s
  at the start and 1.2 s at the end. Draw it again from the game of 10 AIs.

**Next**

- Reload by volume on Mac hosts (`resynchro_volume`, active since #46): it counts AI caches and visibility too, a returning player needed 482 of 500 KB. #45 and #31 take most of the worry away. Better: ignore `AI::*`, `BehaviorTree`, `Control::*`, `Visibility::*`.
- **Bug in BGE's `main`, Windows only, found while reading:** `production_modifiers` and `progression_unites` clear `ST_POL` when their hooks are missing, but `vision_guerre` runs later and sets it again. Own small pull request.
- Gaps of the Mac version, left from the survey of 28 December: other loading speedups of Windows (journal/mac_loading.md; `liste_parties` built, see the end of this file), pictures of team pings (`BGEPings`: the host leaves the mod out as soon as a Mac plays), points of `analyses/macos/TESTS.md` with a Mac and a PC.

**Started, not finished**

6. **`event_speed`** (`f0592e7`, branch `event-speed`, local): 5.62 to 4.06 s a turn on `late_t136`, nothing with two players. **Not to be shipped like this:** the user played it on 2026-12-27 (`tools/play.py`
   on `testbed-early-ai`). It speeds up the whole picture, so leader talks, windmills and city icons race; their own moves were fine. Item 1 replaces it; in `late-3` the option speeds up units only.
7. (`background_saves`: next step 5.)
   written, an independent review, a branch of its own on `main`.
8. (Notification panel: next step 2.)
9. (Relays for Apple Silicon: open as #46.)
10. **Terrain random numbers** (`c0d8e19`): on hold, 6 of 6 rejoins desynced with it.
11. **Harness**: all `Harness:` commits of the side branches are in `testbed` since 2026-12-28 (0ac00a7), and with it in `all-fixes`. `wip/` is unfinished, take pieces only.

**Dropped or on hold** (do not start again without a new reason)

- **AIs during the player's turn** (`early_ai`): stuck at the first talk of an AI in 2 of 2 runs. On hold, [journal/early_ai.md](journal/early_ai.md).
- `quick_updates` (0.1 s or less) and `parallel_saves` (no gain, `background_saves` replaces it for autosaves): recommended to drop, the user has not objected.
- **The fix of BBG #690 inside BGE**: only if BGE already patched BBG (user, 2026-12-27). It does not: BGE adapts to BBG's interface, but changes none of its gameplay scripts. Not started; #690 stays the way.
- `multi_t107` and its crash at turn 109: closed, the save lacked its mods.

**The speed goal in a normal view, both options together** (28 Dec, build `all-fixes-5`, `late_speed_runs.sh steps`, `late_t136`, 6 turns, 2 runs each, 1228-210413 to -211106, same end state in all six): nothing on 4.38 and 4.41 s, `background_saves` 4.07 and 4.04, with `event_limit=350` too 3.85 and 3.88: **12 % less waiting**. The goal is 0.44 s.
Page for the user with all of this: https://claude.ai/artifact/2aU29KirppGhBZXpd5D9xW (private; source is the page itself, update it with `edit_version`).

**Where the speed goal stands** (camera over the middle of the map; with a normal view the limit saves about 0.2 s)**:** `late_t136` 5.2 s without options, 4.1 s with `event_limit=350`, 3.6 s with units 8 times faster (all with `background_saves` and `quick_updates`). Of the 4.1 s, about 2.1 s are
computing, 0.7 s animations, 0.65 s the handover between players. 10 times faster is not in reach without less computing or AIs that play during the player's turn.

## Pull requests already open

The user's own, opened on 2026-12-26. Both fixes are in the default configuration. Check each run's build and BBG override.

| pull request | what it fixes | in our tests |
|---|---|---|
| [BetterBalancedGame#690](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/pull/690) | Synchronized camp shuffles and turn-based Civilized chances. Resume and rejoin results published. Civilized and Windows remain untested in game | `builds/bbg-pr690`, read by the test games instead of the installed file (`shim.m`, `CIV_BBG`; `CIV_BBG=none` for BBG as installed) |
| [Civ6-BetterGameExperience#45](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/45) (was fork#1, closed) | Fix desync after a reload or rejoin: AIs forget their World Congress plans (`culture-ai-after-load`, 6addd33), reviewed twice, opened on the main repository on 2026-12-27 | not in `builds/baseline` yet (`builds/pr-cult-n2`) |
| [Civ6-BetterGameExperience#49](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/49) | Tools for bug reports: compare random numbers, check a save, clean a save (`bug-report-tools`, e863fa6), reviewed twice, **merged 2026-12-28** | 36 tests; a cleaned save loaded and played 4 turns |
| [Civ6-BetterGameExperience#50](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/50) | Hang or crash when the notification panel is rebuilt (`notification-panel-fix`, 62fd341) | see "State of each topic" 2 |
| [Civ6-BetterGameExperience#52](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/52) | Mac: autosave written in the background, off by default (`background-saves`, a340ce8), opened 2026-12-28 | in `all-fixes-4`; see "State of each topic" 5 |
| [Civ6-BetterGameExperience#51](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/51) | Desync after opening the trade screen with an AI, Mac (`trade-window-desync`, 264179b), opened 2026-12-28 | build `pr-trade-window`; see "State of each topic" 7 |
| [Civ6-BetterGameExperience#48](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/48) | Mac: startup logos skipped by default (`mac-skip-logos`, da3ddea), opened 2026-12-28 | build `pr-logos`; start to menu 20.5 to 8.8 s, 13 starts, none hung; only for a release that has #43 |
| [Civ6-BetterGameExperience#47](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/47) | Mac: two pauses on the loading screen (`mac-loading-pauses`, 0ea8ed8), opened 2026-12-28 | build `pr-loading`; turn 136 save 13.6 to 11.5 s, again 11.8 to 10.5 s (2 starts each); two matches with one game on the old pauses: random numbers equal on 11 turns each. Assembly wrapper read by the orchestrator only |
| [Civ6-BetterGameExperience#46](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/46) | Apple Silicon: queue flush, sync hash cache, sync notes with sync repair were never installed (`mac-relay-room`, 4d491e0; was `8704156`), reviewed, opened 2026-12-28 | build `pr-relays`; 5 matches, 150,138 hashes, 0 wrong (1228-085143 to -091255). A normal return needs 482 of 500 KB before a reload of everyone: merge #45 first |
| [Civ6-BetterGameExperience#44](https://github.com/Goaterino/Civ6-BetterGameExperience/pull/44) | macOS crash in a TBB thread (`__cxa_pure_virtual`), the one known from real matches | in `builds/baseline` (source 5a2fe5d, the same code). **Not** in `main-fed7526`, `pr-terrain-rng` |

All open and mergeable on 2026-12-28, 16:30, no review yet. On our fork the tests of #45 to #49 passed. Check the build when one changes. The Martyr draw in `scripts/bbg_unitcommands.lua` appears inactive in installed BBG 7.5.1.
See the [script and manifest checks](journal/sync.md). No condemnation was played.

## On the way to a pull request

| improvement | commit | repository | what is missing |
|---|---|---|---|
| Terrain random numbers start afresh with every game (macOS) | `c0d8e19`, branch `macos-terrain-rng` | BGE | blocked by a same-turn rejoin regression |
| `background_saves` (off by default, Apple silicon) | a340ce8, branch `background-saves`, on `fed7526` | BGE | open as #52 |
| `parallel_saves` | `94128b5` | BGE | to be dropped: no gain, `background_saves` replaces it for autosaves |
| `quick_updates` | `a7149dd` (WIP, to be split) | BGE | to be dropped: 0.1 s or less a turn |
| `event_speed` (off by default, Apple silicon) | `f0592e7`, branch `event-speed`, on `fed7526`; not `a7149dd` | BGE | replaced by `Now` 1, unless that proves impossible |

### event_speed, before the pull request (only if `Now` 1 fails)

Review of 2026-12-26: no sign of a desync and the turn timer uses the system clock, both by reading only. In the game:

1. (In work.) A pair on a second late game: time and final state. `late_t136` was measured again at 4.06 s with the option, same final state; without it only once.
2. A turn played by hand: own moves and fights at normal speed, those of others faster after ending the turn. Watch camera, sound, interface.
3. A nuclear strike by bomber and by missile with `wmd_accel` on: normal speed afterwards.
4. (In work.) Two players, simultaneous turns, the option on one machine only: no desync in 40 and 60 turns. A turn timer is not tested.
5. Back to the menu, load another game, quit. Quitting is clean in all runs so far.

## Open work

### Variety: bugs that need a certain leader, map or setting (draft in `tools/variety.py`, preview only)

Many desyncs only show in rare situations: the camp desync needs a camp to be placed, the Martyr one a condemned unit with that promotion. Repeating one save
finds none of the others. So **new test games should differ from each other**, and rare events be provoked instead of waited for.

1. **Read first, it is the cheapest.** Search BBG and the other installed mods for what can differ between two machines: `TerrainBuilder.GetRandomNumber`,
   `math.random`, `Game.GetLocalPlayer` in gameplay code, values kept in script variables (lost on a rejoin), the order of `pairs`. First pass over BBG 7.5.1:
   three uses of the first (two fixed by #690, Martyr appears inactive), none of the second. The Macedon timer, a script variable, is kept in a property of the player and
   read again on loading, so a rejoin is fine. Other variables, the other mods and SQL are not looked at.
2. **All leaders, none is taken as safe.** Each of the four layers can be the cause:
   - *BBG, existing leaders:* most changes are in its data files (`sql/Base`, `XP1`, `XP2`, `NFP`, `LP`, `DLC_*`), so nearly every leader differs from the plain
     game. Code of their own in the scripts too, so these first: Mvemba, Qin (Unifier), Gilgamesh, Ludwig, Julius Caesar, Wu Zetian, Hammurabi, Basil; Inca,
     Sumeria, Macedon, Byzantium, Russia, Mali, Canada.
   - *BBG, new leaders* (`sql/BBG_Expanded`: Te Kinich, Trisong, Ahiram, Al Hasan, Thule, Olympia, Vercingetorix, Spearthrower, Goths, Austria, Taino,
     Stanislaw): they need the separate mod "BBG Expanded", not installed here. **Left out, decided by the user on 2026-12-26:** install it only if reading the code points to a bug.
     Read on 2026-12-26 (BetterBalancedGameExpanded acbf5c6): none found. Of its 12 gameplay scripts 4 are empty and in the others every hook that
     starts them is commented out; no unsynchronised generator; the one SQL file with `random()` is not loaded. The effects are database modifiers run by
     the game itself; those tables were only searched for random and chance, not read line by line. Look again only when a new version has scripts.
   - *BGE:* rewrites functions of the game that depend on leader and civilization, such as `improvements.rs` (may this player build this improvement: traits,
     remembered for each player). A wrong shortcut may show with one leader only. Such options have a mode `verify` that computes both ways and counts
     differences: **run varied games with it, it finds errors without waiting for a desync.**
   - *The plain game:* assume it has bugs of its own, in any leader's ability. Its Lua uses the unsynchronised generator for maps and in a few
     windows, which is no danger in itself; its compiled code is not searched.
3. **Settings read by BBG's scripts:** `BARBS_SETTING` (2 = more camps, 3 = "Civilized"), `BBCC_SETTING`, `BBCC_SETTING_YIELD`, `VICTORY_TRADITIONAL_DOMINATION`,
   `TRADITIONAL_DOMINATION_LEVEL`. Then map script and size, disaster intensity, city-states, number of AIs, game modes. What multiplayer groups commonly
   use comes before the exotic.
4. **Harness:** `new_save <name> <turns> <settings>` already takes settings; leaders and map are missing. Wanted: a run that draws leaders, map and settings
   from a seed, writes them into RUNS.md, plays about 30 turns with a and b, then a rejoin and 10 more. The seed repeats a failure. Vary everything at
   once, and only after a failure take things away one at a time.
5. **Provoke events** through FireTuner on both machines alike or, better, with a save just before them: condemn a Martyr, religious fights, disasters,
   captured cities, nukes, wonders, great people, emergencies, congress. One save for each, kept as a regression test.
6. **Whose bug is it?** Repeat a failure with the same seed: with BGE's options off, then without BBG, then the plain game. That decides where the fix goes
   (a bug of the plain game: through BGE). The harness needs a way to start without BBG and with all options of BGE off.
7. **Coverage table** in journal/sync.md: which leaders, maps, settings and events have run without a desync, and how many turns.

Speed the same way: a result counts once it holds on at least two different late games, as the share of AIs, city-states and units differs.


**Sync**
1. Test Civilized separately. The turn 6 absence already covers a missed camp shuffle followed by another on turn 7.
2. Decide whether the BGE reset still helps once BBG #690 is installed. Check mixed builds.
3. A bot that uses governors, policies, religion, envoys, trade and diplomacy (`tools/bot_next.lua`, never run).
4. (First ones done with 60 turns, see `Now` 1.) Matches of 50+ turns with several seeds, reloads, a player leaving and coming back.
5. **World congress differs between players** (seen by the user in real matches). Leads 1 to 3 in journal/streams.md. Not reproduced, cause unknown.
6. Stuck turn 59 of a real match: guess in journal/sync.md, a log of the client is missing. See 7, possibly the same cause: same ENet warning. macOS no longer has the network log of that hour.
7. **A match hangs for good when a player's network address changes** (1227-190156, the user unplugged the wired adapter). LAN matches only: ENet drops packets from a new address without a word and never gives a player up; Steam matches
   drop the player after 20 s. Turn 59 of the user's match was a LAN match and fits too (guess). Fix approved: BGE takes over the new address with a key for each link, and says so after 20 s of silence. **Paused**
   (2026-12-27, 21:10): code `testbed-reconnect-fix` 9b0c841, build `reconnect-6`. All 5 simulated changes with 2 games on one Mac heal in 3 to 4 s (1227-210102); the old build hung in the 3 it was tried with (1227-201429).
   One player without the fix: as today, plus the message (1227-205123). **Reviewed 2026-12-28, not ready:** its README promises more protection against strangers than there is, `actif=off` is ignored, never run on two machines, 2,089 lines. The reviewer's test `att_relay_takes_the_place` belongs to the repair. Also missing: 20 plain turns, 3 games, a move while a save is sent. Windows: compiles, not run.
   Next command: `journal/reconnect.md`, "Now".

**Crash**
1. (Closed: the crash at turn 109.)
2. Pure virtual call on a TBB thread, the only crash known from real matches (2 reports): BGE #44, see above. Probable, not proven.
3. New crashes on the saves of `grow`.
4. **Notification panel of the game: hang or crash, fix tried in the game (28 December).** `CIV_GAME_NOTIFICATIONS=1 civ.py bench multi_t76 5`: `main-fed7526` hung at the end in the first start
   (`0xa86fa0`, the function known from before), `pr-notifications` 3 of 3 ok with the same state (7fa12311269d). "Clear all" looked at and pressed by script. Text: upload/pr-notification-panel.md. Before that: `ClearNotifications()` in the game's
   `NotificationPanel.lua` calls `ReleaseNotificationEntry` while it walks the same list with `ipairs`, so stacked notifications keep an entry. The panel
   then destroys its controls, and the next callback on a dead one loops for ever or writes into freed memory
   ("memory corruption of free block", noticed anywhere, often in libcrypto).
   - Seen: `multi_t76` at the end of autoplay, 7 of 7 runs that finished their turns (the perf journal's 8 of 8 counts one that stuck earlier), also with `builds/baseline`. So not from BGE's speed options.
   - In the testbed only: `bench` clears until nothing is left (`CLEAR_NOTIFICATIONS` in `civ.py`, commit `18eff00` on `testbed-perf`). 16 of 16 clean since.
   - Fix `77612a3`: BGE wraps `ClearNotifications` and releases what the game left. It also repairs BGE's own "clear all" button, which was used
     again after the same destruction. Offline test: passes with the fix, fails without either part. The orchestrator read the diff and repeated the tests.
   - Reach, by reading only: a change of the local player (autoplay, hotseat with about 4 or more stacked notifications). No trigger found in
     normal turns of single player or network matches. Loading and rejoining are open. No crash report of a real match is linked to it.

**Speed**, in this order
1. **The waits between players** (assessed 2026-12-27, nothing built). The exe asks Game Core for the next player only once Game Core is idle and all events are played (`0x10138f850`),
   so animations and computing never overlap. `multi_t76`, a turn: 5.03 s, 0.76 s of it computing; with all options 2.30 s. Quick movement and quick combat are on already. Candidates:
   a. others' animations over at once or at the same time (in work, `Now` 1); b. several players in one go when nothing visible happened between them (now about
   18 to 45 ms of frames for each of 17 players even without animation); c. computing the next player while the last one's animations still play. c is the real parallel one and the riskiest: the
   map lags behind the state, and the refresh of the interface's copy (`0x10138fe60`) waits for held events. First a and b.
   **Match between humans with city-states only** (assessed 2026-12-27): first no reloads, then the sync check, then the city-states. The player's match with 2 humans, turns 60 to 74 (network log, whole
   seconds): 9 normal turns about 3 to 6 s, sync 0 to 2 s, others 2 to 5 s; 6 turns with a reload of everyone about 18 to 22 s. With 11 humans the check alone was 11 to 12 s (below); its cure, the hash cache,
   is on for Windows hosts since BGE 0.15.0 but never installed on Apple Silicon hosts: `8704156` matters there. Two-player test: 9 city-states 0.55 s of 1.63 s, 0.21 s of it computing.
2. **Measure a network turn, by part**: AIs, waits, sync check. BGE's analysis of a real match with 11 humans
   (`analyses/passage_de_tour_reseau/README.md`): turns 50 to 54 took 14 to 17 s, of which **11 to 12 s were the sync check**; after a player came back 59 to
   97 s. Our bench plays alone and does not see this part. Its proposals: the host's hash cache, larger pieces, a new Steam layer.
3. Read `rollover/README.md` before profiling again: Windows measurements of the same question, with fixes that BGE already has. It found a
   cascade of war declarations (2.7 s of one 9 s turn) that computes the yields of every city again and again (`rollover/cascade_guerre.md`).
4. (On hold.) AIs during the human's turn: one hook starts them, but the first talk of an AI stops everything. [journal/early_ai.md](journal/early_ai.md)
5. AIs that think less often (option, all players with BGE): which decisions cost most, and how much weaker do they get?
6. Benchmarks that match real games: single player with the defaults (small map, 6 players, 9 city-states, Prince); multiplayer with several humans,
   BBG and simultaneous turns. What is popular there exactly still has to be checked (community lobbies), not guessed.

**Harness**
1. Finish `wip/`: runs overlap and only speed runs are alone (the queue is the bottleneck), dialogs are closed and retried, every run ends with a
   reason.
2. `grow`: switch the victories off, save every 5 turns. Late single player saves exist (`late_*`, to turn 136), a late multiplayer one is in work (`mp_calm_*`).
3. The reference game: AIs only, turn 1 to the end, a save every 5 turns, once the baseline has enough fixes. The user or a review decides when.
4. Boot took 21 s, 9 s without the logos (#48): about 8 s load every graphics library (`ArtDefManager`, exe `0x1017886e4`, one worker does most of it), the rest is
   not explained. Easy wins only.
5. x86_64 (Rosetta) is not covered by the FireTuner patches.
6. A rented Windows machine, once something is worth testing there. Needs a graphics card. Before renting, check: may the user's Steam account run
   there beside the Mac, does Windows have the same game version as the Mac (1.0.12.54 here, BGE's Windows notes name .58 and .74), and does the
   testbed have to be ported (`shim.m` and the start are macOS only)?

Waiting, no pull request: `mac-match-list` (2cfd1cb, build `pr-list`, text ready). Works, but the real list here (17-23 matches) stalled only 163 ms, 74 ms with it; 72 invented matches 571 to 50 ms. See the table at the top.
