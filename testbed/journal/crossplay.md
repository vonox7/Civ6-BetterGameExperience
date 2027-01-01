# Mac and PC in one match

How to run it: `CIV_SEATS=a,w` (Mac hosts), `w,a` (PC hosts), `a,w,b` (two Macs, one PC); `windows.py bridge` must run. The machine: README.md beside `win.sh` (private folder).

## What is possible

| players | how | works |
|---|---|---|
| Mac hosts, PC joins | LAN through the bridge, no Steam lobby | yes, 31 Dec 2026 |
| PC hosts, Mac joins | same | yes |
| two Macs and a PC | same; both Macs share one Steam account, which LAN accepts | yes |
| over a Steam lobby | one Mac and the PC only (two accounts) | not tried, LAN is enough |

So matches of Macs alone are no longer needed for a check: the PC takes one seat.

## 31 December 2026

Branch `all-prs` = `main` + #67, #68, #69, #60, #61, #62, #64 (without #18, interface only). Builds without `diag`: with it a PC announces another version and no fix is on.

| run | seats | what | result |
|---|---|---|---|
| `m1`, `allprs1` | three Macs (a,b,d), 3 AIs | `cong3_t81` to 96: ban, trade, rejoin, reboot | 30 checks, 0 repairs, random numbers equal |
| `x1`, `allprs1` | a,w + 2 AIs | new match, 1 to 59 | 0 differences, random numbers equal in 58 turns (31 of 127 fixes on, the PC lacked two) |
| `m2`, `allprs1`, PC with the three fixes ported | a,w,b + 3 AIs | `cong3_t81` to 95: ban 83, trade 85, PC leaves and is back 87, its game restarted 91 | 30 checks, **0 repairs**, random numbers equal; 127 of 127 fixes on |
| `x3`, same | w,a + 2 AIs | new match, random map (`seed=` is only for the bots) | **different map at turn 1**: two tribal villages one tile apart; "out of sync" twice, repaired by the sync check |
| maps, `allprs1` | w,a | `new_maps.py`, Pangaea, seeds 1 to 3 | 1 of 3 maps differs, again a village |
| maps, `allprs2` (comparisons fixed) | w,a | 8 map types, seed 1 | all the same, also the seed that differed |
| `x4`, `allprs3` (comparisons and `%` fixed) | w,a + 2 AIs | new match, another random map, 1 to 44; the Mac leaves and is back 20, its game restarted 32 | **0 repairs**, random numbers equal in 40 turns; 255 of 255 fixes on |
| `x5`, same | w,a,b + 3 AIs | `cong3_t81` to 95: ban 83, trade 85, a Mac leaves and is back 87, restarted 91 | **0 repairs**, random numbers equal in 14 turns; the PC log shows the ban and the raid fix at work |

| `x6`, `allprs4` | w,a,b + 3 AIs | new match, Continents seed 11, **disasters on**, 1 to 129: ban 40, trade 50, a player back 60, restarted 90 | random numbers equal in 128 turns, **1 repair**: turn 90, only the player who had restarted, `DynamicModifier -1-69-875`: the razed city, see below |

**Ported to Windows** (branch `all-prs`, 5d48763): ban on clearing a feature, remembered routes and shared layer, unit that started a raid. `proxy/src/clearing_ban.rs`, `remembered_map.rs`, `raid_trigger.rs`, `detours.rs`. Functions found by their bytes, checked on the installed 1.0.12.74 only.

(Explained and fixed on 1 January, see below.) "Digest differs" in the log of the host is not yet a repair: a client lists the loyalty of a new city one check before the host. "N on the host side only" is 0 then and `net_message_debug.log` has no "out of sync". The same between Macs.

### Scripts: two calculations (the cause of the different map)

`tools/lua_math.py` asks the games the same calculations. Two compilers built one script engine (HavokScript), and:

- **Comparisons with "not a number"** (`0/0`): on Windows `<`, `<=` and `==` are **true**, on the Mac false. `AddGoodiesBBM` of Better Balanced Map (`Data/BBS Maps/Utility/DW_MapUtilities.lua`) computes `iTiles / iImprovements` before the first village: 0/0. `goodyDensity < TilesPerGoody` then counts one tile on the PC and none on the Mac; the later villages come one tile earlier or later, if that tile is allowed. The game's own `AddGoodies` asks `iImprovements == 0` first and is not affected. The mod could do the same; not reported there yet.
- **`a % b` with fractions**: another last digit in 92 % of the inputs (`2.1277 % 0.7`). The Mac multiplies and subtracts with one rounding, the PC with two. 62 uses in the mods; no desync traced to it yet.

Fix for both: `startup_proxy/src/macos_lua_numbers.rs`, own bit 128, Apple silicon only; with an Intel Mac in the match it is off for all (its engine is built differently and was not looked at).

Left as it is:

| what | Mac and PC | matters? |
|---|---|---|
| `exp`, `log`, `log10`, `sin`, `cos`, `x ^ y` | another last digit in up to 5 % of inputs; `sqrt` and division never | no script of the mods or the game that runs in a match uses them, except the map `perfectworld6`, which cannot be selected. The rules themselves (C++) use `exp` and `pow`: no difference seen in about 130 turns |
| `string.format('%.0f', 2.5)` | 2 on the Mac, 3 on the PC | text; was a false alarm of our own state.lua, hence eight decimals there |
| `%d` of a number too large | 2147483647 and -2147483648 | text |
| order of `pairs` with names as keys | other at **every start of any game**, also between two Macs | a script that lets this order decide something in the rules desyncs everybody |

Careful: on the PC, sorting a list that contains `0/0` never ends, and a `%` in text printed to the tuner hangs the game.

With the PC as host and from turn 72 of `x6` on, the log also has "1 on the host side only" at many checks, with nothing to repair (`NetSyncSnapshot` with four zeros). By the code the short check is computed before the loyalty values are brought up to date, the game's own comparison after it; which row it is was not looked at.

### A razed city is forgotten by a loaded game

Known since 27 December (`A1`, `journal/congress.md` 21:15), seen again in `x6`: AI opinion `STANDARD_DIPLOMATIC_RAZED_MY_CITY`. The cause is there. Now product code for both platforms: branch `razed-city-after-load`, on top of #71, `proxy/src/razed_city_rules.rs` (shared), `razed_city.rs`, `razed_city_mac.rs`, own bit 256.
Windows 1.0.12.74: `Initialize` `1808ef2a0`, `LoadState` `18095cc00`. The Windows GameCore inside the Mac's game is an older one: fetch the PC's own with `win.sh get`.

### Found in the review of #70

The functions of the three fixes are only known in 1.0.12.74. On an older Windows version (Epic: 1.0.12.54) a function not found would have turned off **all** POL fixes of that PC. Now `pol_bits_for` (version.rs) leaves only these two bits out there. The maintainers have the old files and can test them: `BGE_GAMECORE_TEST=<GameCore> cargo test installed_gamecore`.

## 1 January 2027: differences at their source

Goal from the user: no difference at all by design, also where the sync check heals it. So the first different value counts, not the first desync.

### Natural wonders had other numbers (found from a report on #71, fixed: `wonder-numbers`, vonox7#16)

- Report: 0.18.0, PC hosts, Mac with Apple silicon: `Map.m_aPlots` differs on turn 1, objects of the AI missing and everyone reloads on turn 2, only with bit 2 (serial numbers).
- Every tile of a natural wonder carries the wonder's number (tile `+0x3e`, written in `0xb3bb30`, store in the module at `0x1393898`). Mac 0,1,2,3, PC 1,2,3,4: 13 tiles on Continents, map seed 20261231.
- Our fault: `numeros_serie_mac.rs` chose the relay for the one site that counts in `w9` by the address of a constant (`std::ptr::eq`). The compiler keeps the constant once or twice, depending on the rest of the file. Builds with it twice: 0.18.0, everything up to 60387fd. Once: eda9398 and later, so #71 was right by luck. **Never decide by the address of a `const`.**
- 0.18.0 with only this change: turns 1 to 5 without a difference, 0 repairs.
- The missing AI objects on turn 2 also stop with a05a2c2 (re-read fixes, #67).

### "digest differs" with nothing to repair (fixed: `loyalty-before-check`; for #71 alone `loyalty-list-first`)

The client brings its list of loyalty values up to date before it computes the short check, the host only after comparing. One row per city (13 first, then 1 per new city). Now the host does it first, and the log names what differs ("differs in City 3-2-7 (other value)").

### Free City and city-state: loyalty by chance on Windows (fixed: `free-city-pressure`, vonox7#15)

Runs x7 to x10. The game for Windows reads a place of the stack it has not written. 10 of 16 checks with a repair without, 0 of 32 with.

### Sight that a war leaves behind (fixed: `shared-sight-at-war`, bit 1024)

- x12: after a conquest of a city-state a player who rejoined counted less sight on 35 tiles (`Visibility::Instance m_aCombinedLayers`).
- Cause, in the game on both platforms: shared sight has two layers (ordinary, and the one named at manager `+0x24`). Start and end of sharing, a moving unit and a loaded game handle both. A war blocks the sharing (`0xa87b74` / Windows `180359d70`) and takes back only the first, peace (`0xa87d60` / `18035d180`) gives back only the first.
- So every war against somebody who shared sight leaves it behind, not only a conquest.

- The first version of the fix was active nowhere: `vision_guerre` hooks the same "free again" function first, so ours refused (unit tests read the file only). Since 080047d peace is handled inside that hook. **x14** (a,w,b, `isles_t50`, conquest on 52, returns on 54 and 58): same 43 tiles on all three, 12 of 12 start checks equal. Draft vonox7#17.
- `congress.py` now says "FIX MISSING in <game>" for every fix that did not start.

### A raid keeps pointing at a razed city (fixed in `all-prs`, no pull request yet)

x13 from turn 78, only on the Mac that had come back: `BehaviorTree 63-63-*`, named `m_definitions`, really `m_trigger`. The trigger holds pointers to unit, city and district; the running host keeps one to a razed city, a loaded game has none. Part of the fixes of #69 (Mac) and #70 (Windows) treated only the unit. **x15** (`terra_t50`, conquest, razing, return, until 86): no difference; no log line yet that shows a city or district being dropped.

### Arithmetic: what Mac and PC calculate differently (read and measured on 1 January)

Every kind of difference two compilers and two systems can make, for GameCore:
- **One instruction for `a * b + c`:** only Apple silicon, 115 places in 34 functions (map noise, war weariness, unit strength, AI). Rounds once, the PC twice. With the percentages of the game and BBG (5 to 100 in steps of 5) war weariness differs only at 35 %, which nothing uses. Not seen in a match.
- **`powf`, `expf`, `logf`, `pow`, `exp`:** 16 calls. `tools/mathcmp.py` runs the values of the game on both systems: border growth, costs, damage, barbarians: 0 different of 826,000; city growth: from size 547; AI rating of an operation: `0.97^10` differs in the last digit. Windows is always the exact value rounded, with and without FMA.
- Both are fixed in `mac-multiply-add` (`arithmetic_mac.rs`, bit 2048): two steps, and double precision for the three functions. Windows needs nothing.
- **Fraction to whole number:** "no number" or too large gives the smallest number on a PC, 0 or the largest on Apple silicon. 1,866 places; `conversion_probe_mac.rs` (branch `valuation-log`, testbed only) counts when it happens ("conversion out of range"). Found so far: `0x6a429c` (0/0) and city growth at size 0, both equal in the end because the game shifts the value away.

### A turn of an AI that never starts (open)

AI-only games: `aipang` turns 44 and 61, `aiseas` 92 and 105, `aicont` never. The turn of the next player is switched on, its AI writes no line. The last message of the interface to the game (`EXECUTE_SCRIPT`, sent at every end of a turn) is sent and never received, the game thread is idle. 2 s later BGE: "événements encore gardés par une animation ou une fenêtre après 2000 ms". No talk, no unit, no open window. After a restart from the last save it goes on. Build `val6` and later log "events held for N s" with the events that hold the queue.

### 1 January, evening: matches that go on from a game of AIs

Humans take two or three seats of a game that AIs played to turn 60, 80, 100 or 120 (`aicont`, `aipang`, `aiseas`, `aiprim`, `aihigh`), leave, return, take and raze cities. `congress.py modifiers=<turn>` compares every effect of all games from that turn on (names of tile subjects are ignored, they only looked different).

| Run | Seats | Save, turns | Result |
|---|---|---|---|
| m5 | a,b,d | no AI, 1 to 40, two returns, a trade | clean: 78 checks, effects equal |
| m1, p1, q1, q2 | a,b | `aicont` 60 on, return on 64 | the same difference on 64 every time: operation, tree and one unit of a seat an AI had before |
| m3, p2 | a,b,d | `aiseas` 100 to 112, returns on 103 and 109, razing on 106 | differences only on the two turns of the returns, same kind; effects equal |
| **q5** | a,b | as q1, with the count below | **0 differences, turns 60 to 67** |

- **Cause:** every group of units in an AI's plan counts how many units of each kind it has (group `+0x30`). The count is not in the save. After a load it is empty, the group seems to have nobody and takes one more unit; the running game does not. Found by writing the whole group of both games to the log just before the decision (`recruit_probe_mac.rs`, `valuation-log`).
- **Fix** (`leftover-ai-plans`, bit 8192): the game's own count (`0x880d4c`, Intel `0x8606b0`, Windows `1804e1bf0`) also runs before a group looks for units (one call, `0x889888`, `0x86a264`, `1804db3bf`). Places found and unique on the PC (`cargo test installed_gamecore`).
- The same branch makes the planning's list of reachable tiles again at the end of a human's turn. That was the first guess; it did not remove the difference above (p1). Meant for `Move Unit` (28 December, `sync.md`); **not shown there yet**.
- **Extra sight on a city-state's improvement** (`unit-on-improvement`, bit 4096): seen in h4 on turn 60, PC and running Mac without it, freshly loaded Mac with it. The test "stands on improvement" answered "never" instead of "not now" when the unit's civilization cannot build it. Fixed on both systems; not yet compared with and without in a match. 18 more conditions can answer "never", not checked.
- **An AI's turn that never starts** (above): in `aiseas2` twice. `valuation-log` lets an event go that is held for 12 s (type 112, a unit whose death is delayed), the game went on both times, to turn 122. Who holds it is unknown. Idea for players, not proposed yet.
- Open: 21 effects more on one machine after a city was taken (x16, turn 70). Not seen again in m1, m3, p2.
- Only `a` can host among Macs on one machine (the client connects to the standard port).
- **The Mac slept during runs** (17:12 to 17:36): a match looks stuck then, and goes on by itself. Check `pmset -g log` before stopping anything.
- The PC now starts with quick moves and quick combat, no unit cycling, no cap of 60 frames (`windows.py`). BGE's settings are the same on both.

### How to see a difference early

- `twice=1` (`tools/congress.py`): each client runs a test check at the start of the turn, before anyone moves. `start_checks.csv`; "DIFFERENT AFTER THE AI PHASE" splits what the AIs did from what the players did.
- `sync_notes=debug`: names of the archives that differ.
- For one array: dump it on the client before and after the host's answer is read, and compare bytes (that found the wonders in one run).

### Open: the AI's plan is gone after a load in the middle of a turn

See `sync.md`, 28 December 19:05. Only where a human sits in a seat an AI had before. Read on 1 January: the list is not a virtual call, `DoTurnActivate` of `AI::Planning::Manager` (`0xbf566c`) is a listener of the player's off-turn signal (`0x3db944`, sent by `0x3db308`). Building it again on the loading machine alone is wrong: the others hold the reach from the start of the turn. It has to be made at a moment all machines share, e.g. just before the human's leftover AI trees run at the end of the turn (`0x3dbcb8`, from `0xa5ac8c`). Not built.

### Tools

- `tools/watch.sh <log> <command>`: every wait for a run. Returns at once when the run ended, failed or finished no turn for a while. A plain `sleep` waited minutes for a script that had crashed at its start.
- The first load after a start of the PC takes about 3 minutes (cold disk). AWS may have no machine free (`InsufficientInstanceCapacity`): repeat `win.sh start` about every minute; larger types were not free either.
- An old disconnected window of the remote desktop app blocks a new connection (error 0x204): close it first.
- `tools/new_maps.py`: many new maps, all tiles compared, about 45 s each.

- A game beside a match answers the search for LAN games in the host's place ("failed: w: joining"). `CIV_BESIDE=1` now moves that port (shim.m).
- `tools/valcmp.py w,a,b`: the AI's valuation tables (`valuation-log`) of all games compared.

### Not tried

An Intel Mac; a Steam lobby of Mac and PC; a network drop; more than three people; other game versions on Windows than 1.0.12.74.

## 1 January 2027, evening: games of AIs taken over, hosts varied (build `val16`, BBG #690)

| Run | Seats, host first | Save, turns | Result |
|---|---|---|---|
| k2n | a,b | `aipang` 80 to 86, trade and return on 84 | random numbers equal, no repair in 6 checks; on 84 one unit and one behavior tree differ |
| k2x | a,w | same | same |
| k3 | w,a,b | `aiseas` 100 on | our script failed at the return on 103 (below); equal until then |
| k4 | a,w | `aicont` 120 to 132, returns on 123 and 129, conquest on 126 | random numbers equal, no repair in 12 checks; the same small difference after each return |
| k5 | a,b | `aipang` 100 to 112, return on 103, conquest on 106 | random numbers equal, **one repair** in 12 checks (contract of a leftover plan, BACKLOG) |
| n1 | w,a,b | new, no AI, 39 turns, returns on 12 and 30, trade on 20 | **no difference at all** |

- **Match list with three computers:** a Mac that hosts nothing still shows the match it plays in to others on the network, and joining that entry never answers. `civ.py rejoin` now tries the next entry when the join screen is still there after 40 s.
- **Who holds which value:** `net_message_debug.log` prints local and remote values of a variable that differs; that is enough to tell the kinds apart without a special build.
- **Turn time from `turns.csv` holds the script's own key presses** (now and then 12.7 s too much, in every build). Compare builds with the game's network log: "End of Game Turn" to "Player 0 set TurnActive 1".

