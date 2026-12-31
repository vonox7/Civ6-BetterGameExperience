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
| `x3`, same | w,a + 2 AIs | new match, seed 202 | **different map at turn 1**: two tribal villages one tile apart; "out of sync" twice, repaired by the sync check |
| maps, `allprs1` | w,a | `new_maps.py`, Pangaea, seeds 1 to 3 | 1 of 3 maps differs, again a village |
| maps, `allprs2` (comparisons fixed) | w,a | 8 map types, seed 1 | all the same, also the seed that differed |
| `x4`, `allprs3` (comparisons and `%` fixed) | w,a + 2 AIs | seed 202 again, 1 to 44; the Mac leaves and is back 20, its game restarted 32 | **0 repairs**, random numbers equal in 40 turns; 255 of 255 fixes on |
| `x5`, same | w,a,b + 3 AIs | `cong3_t81` to 95: ban 83, trade 85, a Mac leaves and is back 87, restarted 91 | **0 repairs**, random numbers equal in 14 turns; the PC log shows the ban and the raid fix at work |

**Ported to Windows** (branch `all-prs`, 5d48763): ban on clearing a feature, remembered routes and shared layer, unit that started a raid. `proxy/src/clearing_ban.rs`, `remembered_map.rs`, `raid_trigger.rs`, `detours.rs`. Functions found by their bytes, checked on the installed 1.0.12.74 only.

"Digest differs" in the log of the host is not yet a repair: a client lists the loyalty of a new city one check before the host. "N on the host side only" is 0 then and `net_message_debug.log` has no "out of sync". The same between Macs.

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

### Tools

- `tools/watch.sh <log> <command>`: every wait for a run. Returns at once when the run ended, failed or finished no turn for a while. A plain `sleep` waited minutes for a script that had crashed at its start.
- `tools/new_maps.py`: many new maps, all tiles compared, about 45 s each.

### Not tried

An Intel Mac; a Steam lobby of Mac and PC; a network drop; more than three people; other game versions on Windows than 1.0.12.74.
