# Journal: remaining causes of differences between players

Found by reading only (scripts, BGE sources, logs of earlier runs). No game was started for this.

## Now (2026-12-27)

- **With BBG #690, BBM and BGE on every machine, no second cause like the camp shuffle was found**: nothing left in the scripts draws from a local generator, a clock or the interface during a match.
- **Left: 12 entries.** 5 can change units, cities or yields, but each needs a rare case or another setup (B1-B5). 3 are seen in our logs, stay different for many turns, effect unknown (A1-A3). 4 are harmless (C1-C4).
- **Look at A1-A3 first.** They happen with our setup, after one player comes back alone, and the game's repair does not remove them. None has been seen to change the match.
- Not proven by a test: everything in B. Tests for the top 5 are below.
- Paths: BBG = workshop `2865001760` with `builds/bbg-pr690`, BBM = workshop `3179425402`, runs = `testbed/runs/1227-<number>-congress`.

## Top 5

| # | Cause | Who has to do what | Changes the match? | How likely in a normal match | Confidence |
|---|---|---|---|---|---|
| A1 | An effect of the whole game lacks a player after a rejoin during the congress | one player rejoins while the congress is open | unknown, could be real | low: rejoin in that minute, then 1 of 2 runs | difference: certain; reason: guess |
| A2 | Policy and civics AI of one AI player stays different | one player restarts and rejoins | not seen in 10-13 turns | medium per rejoin: 3 of 3 with one save, 0 with others | difference: certain; reason: guess |
| A3 | Behaviour tree of the barbarians stays different | same | not seen in 12 turns | low per rejoin: 1 of 3 equal runs | difference: certain; reason: unknown |
| C1 | Remembered roads and improvements | any rejoin of one player | no | nearly every rejoin later than the first turns | certain |
| B1 | BBG hooks counted by who is alive at load | two players of the same kind, one eliminated, then one player rejoins | yes: faith pressure, experience, pillage yields | very low | code: high; never tested |

## A. Seen in our logs, stays different, effect unknown

**A1. `DynamicModifier -1-69-1192`** (run 120633, b, `during@101`).
- b came back while the congress of turn 101 was open. At the next check the effect had no subject on b, and player 3 as subject on the host.
- The game wrote the subject on b once. The archive still differed at each of the 22 checks up to turn 122, with "No desynced AutoVariables found". So something in it is different that the host does not send.
- Owner -1 is the game itself, so probably an effect of a resolution or of an era (guess). The type of the effect is not in the log.
- The other rejoin during a congress (130310) did not show it. There all machines had loaded the save of turn 101 just before, in 120633 the host had played on since turn 81. So it may need a host that has run for a while (guess).
- All CSV logs of the game were equal on a and b for turns 103-121, except the wording of diplomacy messages for the local player.
- Fix: unknown until the effect is named. Belongs in BGE (`partie_chargee`), since the fault is in loading by the game.

**A2. `AI::CultureAi 8-47-0`** (runs 135942, 181321, 181828, all with #690; also in runs without it).
- After b's restart on turn 90, player 8 differs at every check until the match ends (13 checks). The other 15 players are equal after one or two checks.
- The host's own value does not change, so its repair does not contain it. The same pattern was found before for AI preferences (header of `proxy/src/partie_chargee.rs`, `preferences_chargees`). So a second value set by loading is likely missed there (guess).
- `AI_GovtPolicies.csv` and `AI_Research.csv` were equal on a and b for turns 92-101. An AI that later picks another policy would be a real desync.
- Fix: BGE, next to `preferences_chargees`, once the variable is known.

**A3. `BehaviorTree 63-63-...`, `m_definitions`** (run 181828, 13 checks from turn 90; run 123729, turn 102, just before its end).
- Player 63 is the barbarians. The text the game prints for both sides is identical, so the difference is in a part it does not print.
- Runs 135942 and 181321 did the same restart without it, so it depends on timing.
- Run 144352 shows a harmless relative without any load: unused fields 0 on one side and -1 on the other, gone at the next check.
- Fix: unknown. BGE.

## B. Can change the match, but rare or another setup

**B1. BBG hooks are added once for each living player.** `scripts/bbg_script.lua:4298-4335`.
- Basil and Theodora are both `CIVILIZATION_BYZANTIUM`, so `OnByzantiumCombatOccurred` is added twice. The same for two Gilgamesh and two Caesar.
- If one of them is eliminated and a player rejoins alone, that player adds it once, the others still have it twice. The next fight gives other religious pressure, experience or yields.
- Guess: that the game calls a function twice that was added twice.
- Fix: BBG, add each hook once, whoever plays.

**B2. BBG's copies of BBG Expanded change the match from view events.** `lua/BBG_Expanded/`: `Goth.lua:73` (population), `Te_Kinich.lua:135` (damage, experience), `Thule.lua:58` (population, resource), `Al_Hasan.lua:116-121` (unit and plot properties).
- `Events.*` runs when the view of each machine gets there, so before or after an order of another player. A loading machine may raise them again or not at all (guess).
- They run in every match with BBG: `Modding.log` of run 105453 registers all five. Their criterion `BBGExpanded` is defined nowhere in the modinfo, only `BBGExpanded_WIP` and `BBGExpanded_Release`.
- Without the mod BBG Expanded no player has these leaders, so nothing happens. With it and one of these leaders: medium.
- Fix: BBG, use `GameEvents.*` or modifiers, and name an existing criterion.

**B3. Macedon's timer is filled by a view event.** `scripts/bbg_script.lua:4171` and `:4234` (`Events.LoadGameViewStateDone`).
- If a rejoining machine computes a conquest by Macedon, or the turn on which the bonus ends, before that event, it misses the dummy resource (+100 or its removal). The others do not.
- Guess: that the game computes anything in this window of seconds. Very low.
- Fix: BBG, fill the table in `Initialize`, or read the property each time.

**B4. Luxuries in the congress, only without BGE.** Game, `DLC/Expansion2/Scripts/WorldCongress.lua:63-75`.
- The list is kept from the first call. After a rejoin it is new, and a vote is a position in the list. If a luxury was added or used up, the vote means another one.
- With BGE on all machines it is fixed (known, see `congress.md` on `testbed-congress`).

**B5. A player without BGE, or with another version, joins a running match.** `startup_proxy/src/partie.lua:28-36`.
- The others keep the fixes that change the simulation, the new one does not have them. Run 143225 shows the result (fixes off on b): desync on the next turn.
- The host is told in the chat, nothing prevents it. Rejoining after a change of host is handled now (`partie.lua:166`); the README of `startup_proxy` still lists it as open.
- Fix: BGE, refuse the start of that player, or switch the fixes off for all at the same point.

## C. Harmless

**C1. Remembered roads and improvements after one player loads alone** (`Visibility::Instance.m_aExplicitLayers`).
- BGE's fix `visibilite_chargee` covers improvements of the players. The logs show two leftovers.
- `VISIBILITY_LAYER_ROUTES`: the loading machine remembers roads (1) that the others do not (-1). With the next point 5 to 9 archives per rejoin on turns 90-102.
- `VISIBILITY_LAYER_IMPROVEMENTS` of the shared instance 1000: the running machine has improvements (17-19 tiles on turn 90) that the loaded one lacks. Probably improvements that are gone from the map (guess).
- Gone after one repair. Nothing found that reads them for the match.
- Fix: BGE, treat roads like improvements in the same pass. For instance 1000 the comment in `partie_chargee.rs` ("always rebuilt") is right, but the running machine is the stale one.

**C2. `AI::CityBuild.m_buildingEvaluations`, only cities of humans.** Without any rejoin, about 15 of 80 checks with three players (run 114135).
- Known: the interface of the owner asks for recommendations and the answer is stored in the match state. Repaired each time.
- Could count if that player's seat is given to the AI before the repair (guess).
- Fix: BGE, do not store it for humans, like `conversions.rs` does for the religious AI.

**C3. BBG rewrites `P_CAPITALS` at each load.** `scripts/bbg_script.lua:155-168`, called at `:4226`.
- One row for each living player, so other content on a player who rejoins after an elimination. Nothing active reads it.
- Not certain that it writes at all: it calls `Game.SetProperty` with a dot, elsewhere BBG uses a colon.
- Fix: BBG, remove it or write only if it is empty.

**C4. The camp function reads what players see.** `scripts/bbg_script.lua:1454` and `:1517`.
- With #690 the number of synchronized draws is the number of tiles nobody sees. If sight ever differs, the random numbers differ too.
- It needs another cause first. In the checks right after a rejoin only remembered things differed, never the count of sight.
- Fix: BBG, one draw to choose a tile instead of shuffling the whole list.

## Checked, no problem

- **Each machine creates the map itself.** Run 103059: both show `GAMECORE_NEW_GAME` in the same 9 seconds, and no map is sent. This answers the open question in `analyses/chargement/README.md`. So map scripts must be exact, also between Mac and Windows.
- BBM map scripts: no local random numbers, no `math.sin`, `exp` or `log`. The loops with `pairs` that were looked at have numbers or text as keys, not tables. Such keys give the same order on machines with the same Lua (not checked between Mac and PC). `os.time` only goes into a printed ID.
- `perfectworld6.lua:660-680` uses `math.random` of the system, which is different on Mac and Windows. BBM does not offer this map. If it ever does, Mac and PC would get different maps.
- BBM has no gameplay script: its modinfo names `Data/BBS_D.lua`, which does not exist.
- BBG: camp chance, domination victory, promotions, spies, monks, Gilgamesh, BCY. `Martyr` in `bbg_unitcommands.lua` is not loaded.
- Game: scripts of the interface do not draw synchronized numbers (only WorldBuilder does). The only gameplay script outside scenarios is `WorldCongress.lua`.
- BGE: memory for yields lives only while the AI's tasks are waited for. Memory for improvements is dropped with each new game. `coalesce` touches only data for the interface. Votes, war vision, spectators and tourism keep only counters for the log. No clock and no unordered map decides anything there.
- The three stops of the 10-AI matches (144334, 150123, 150454): already explained in `ai_game.md` as one game being behind, the third not completely.

## Tests for the top 5

Two players, about 3 minutes each, #690 on both. `congress.py` is on `testbed-congress`. After each: `RandCalls.csv` and state equal on a and b? Which archives in `net_message_debug.log` of b still differ two turns after the rejoin?

1. **A1.** `congress.py 106 save=cong3_t81 seats=3 seed=11 do=during@101`, longer than 3 minutes because the host must have played from turn 81. Not `cong3_t101`: that start (130310) did not show it. Up to 5 times. Compare: `DynamicModifier -1-*`. If it appears, list the active modifiers of the game on a and b through FireTuner (the option `modifiers=1` of run 130310) and name the missing one. Then compare the yields and the units of player 3.
2. **A2.** `congress.py 94 save=cong_calm_t81 seed=19 go=1 do=reboot@90` (3 of 3 runs with #690 showed it from this start). Compare `AI::CultureAi` for all players, expected 8 only. In a diagnostic build print the archive's variables on both sides. For an effect: a long run of 40 turns, compare `AI_GovtPolicies.csv` for player 8.
3. **A3.** The same run as 2, five times. Compare `BehaviorTree 63-*`, then `Barbarians.csv` and the units of player 63 for the turns after it.
4. **C1.** `civ.py rejoin_test cong_calm_t81 b 1 0 2 3 <build>`. Before and after a fix: number of `m_aExplicitLayers` by layer in the first check. Expected now about 7 (run 183756, turn 82), after the fix 0. No effect on the match expected.
5. **B1.** Needs a new save: Basil and Theodora, one human, the other an AI with one city left. Capture that city, b rejoins alone, then a wins a fight with Basil next to a city. Compare the religious pressure in that city on a and b. First check, in the running match, that the pressure is given twice.

B2 needs BBG Expanded, which is not installed: match with Te' K'inich, one player triggers a boost while the other fights with his units. Compare damage and experience.

## Not read

- The code of the game itself, except what BGE's notes already explain. A1-A3 need it.
- Scenarios, the tutorial and WorldBuilder. The map scripts of the game were only searched for clocks and local random numbers.
- BBM's map scripts were searched and read at the suspicious places, not line by line.
- BBG functions that are switched off (about 700 lines).
- BGE: for `delaunay`, `unites_promises`, `echange`, `ports`, `empilement` and `citoyens` only headers, stored values and conditions, not each line.
- MPH and Better Spectator Mod are not installed here. MPH's known faults are in `docs/netcode/README.md`.
- Windows. Nothing here was compared between a Mac and a PC.
