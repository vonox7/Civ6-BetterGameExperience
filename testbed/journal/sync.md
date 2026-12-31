# Journal: desyncs and stuck turns

## Now (2026-12-27, 21:20)

- Stopped on order to do fewer things at once. Only one thing goes on: **a pull request for `analyseurs_charges`**, branch `culture-ai-after-load`, worktree `.worktrees/pr-culture-ai`.
- All fixes below are commits on `testbed-sync-relays` (worktree `.worktrees/sync-relays`, HEAD 30e8fbc), not pushed. Each has its own bit and off switch (`<name>=off`), all under POL. **Windows: none of them was run.**
- Every run: BBG #690 (needs `CIV_CONTROL=1`; never `CIV_BBG=none`), Online speed, one lock with the other agents.
- **`reparation_synchro=off` works only in builds with the feature `diag`.** All runs with sync-relays-1 and sync-src-* below 6 had the repair ON, whatever their command says. A count of 0 stays valid, and so does the first check after a restart. Later counts above 0 are with repair. For a build without repair: `tools/build.sh` without `--no-default-features`.
- Two matches with the same save and seed do **not** repeat (their random numbers part at the congress on 81), so two matches cannot be compared to show that a fix leaves the AI alone.

### Where each thing stands

`C` stands for `cfg=reparation_synchro=off,sync_notes=debug`; every command is `python3 -u testbed/tools/congress.py …` from `.worktrees/sync` with `go=1 until=random`. sync-src-6d has all six fixes and the repair really off.

| fix | cause | commit | shown | missing, next command |
|---|---|---|---|---|
| `analyseurs_charges` (1), macOS and Windows | the game empties four fields of `AI::CultureAi.m_resolutionAnalyzers` after reading them, also from a save | 6a7e5f5, c3c499c | below, 21:25 and 21:10 | review, then the pull request |
| `routes_memorisees` (2), macOS | a loaded game rebuilds the routes players remember | c9ebb80 | 192158 (sync-src-3): 0 after the restart; without it 191308 | with 4 and all others: `103 save=cong_calm_t81 seed=21 build=sync-src-6d C do=reboot@90` |
| `couche_commune` (4), macOS | the shared map layer is told what is built, not what disappears | e59eea2 | same runs; 192825: rejoin@85, 0 on b and d | same command |
| `interdiction_recolte` (8), macOS | a ban on clearing stores no yield and amount, the entry keeps stack memory | 2c5169f | **met a ban, 0 differences; off: 6 archives per client** (1228-164859, 1228-170252, see 28 December, 17:10) | a Windows part, then a pull request; branch `woods-ban` |
| `charges_batisseurs` (16), macOS | race between threads while cities rate the Pyramids | 42e8243 | 204702 (sync-src-4, 3 seats): 0 at 20 checks; without it 193210, 193510, 202554 differed with the same save and seed | one more match with sync-src-6d |
| `accord_essai` (32), macOS | the list of items of the trade screen (not only an offer) writes cities into `AI::Targets` of the AI, on that machine only (read in the code) | 74e1ffb | **0 differences, off: 3 checks of 3** (1228-181537, 1228-181943, see 28 December, 18:25) | review, merge; a Windows part |
| A3, `BehaviorTree.m_definitions` of player 63 | open: links of a node's fields or lengths of the tables | none | nothing yet | `103 save=cong_calm_t81 seed=21 build=sync-diag-4 C,diag_arbres=on do=reboot@90`, then compare `diag_arbres_*.log` in the `bge` folder of a and b |

- **Acceptance test, not run:** all fixes, repair really off, 0 at every check: `103 save=cong_calm_t81 seed=21 build=sync-src-6d C do=reboot@90` and `103 save=cong3_t81 seats=3 seed=33 build=sync-src-6d C do=rejoin@85`.
- **Control that the fixes leave the AI alone, not run:** one match with other bits on each machine: `97 save=cong_calm_t81 seed=22 build=sync-src-6f C,sources_ici=47 cfg_b=reparation_synchro=off,sync_notes=debug,sources_ici=1`. Bit 1 must be on both (21:10); 16 is left out, it changes the rating of the Pyramids on purpose. Expected: only Visibility.
- Single player with all fixes, not run: `python3 testbed/civ.py bench late_t136 5 <builds>/sync-src-7d`.
- Order of the user: the fixes are always active, also in single player and hotseat (30e8fbc). In a network game only those every machine announces.
- Diagnostics for the above: `testbed/wip/` (`a3_trees_diag.patch` with `diag_arbres_mac.rs`, `pyramids_diag.patch` with `diag_pyramides_mac.rs`, `sources_forced.patch`; all apply on `testbed-sync-relays`; `diffs.py <run>` lists what differed per turn).
- Missing for Windows: listed per fix at the top of `proxy/src/sources.rs`.
- Still valid from 12-26: **hold the BGE terrain reset**, it made rejoins in the same turn fail.

## 2026-12-29, 13:15 Trade window and the AI's thread (`trade-window-lock`)

Goaterino's point on #51 (`analyses/macos/REVERSE_RESTANT.md`): the turns of the AIs add cities to `AI::Targets` on GameCore's thread; one added between the note and the putting back is lost on this machine only.
The lock of that thread: engine object `[0x1390228]` (x86_64 `0x13dc0c0`), virtual functions `+0x40` take, `+0x38` give back; 109 functions of the game (arm64) take it so. Recursive.

Test: `84 save=cong3_t81 seats=3 seed=33 go=1 blind=1 do=found@81+ask@81+ask@82+ask@83`. `ask`: b asks for the cities to trade on every frame, in an open session, also during the turn change. Build with counters: `wip/trade_lock_measure.patch` on `trade-window-lock`, `cfg=trade_lock=off|on`.

| | ratings of b | GameCore's thread busy at the start | it added a city meanwhile | wait |
|---|---|---|---|---|
| no lock (without `found`) | 2,048 | 226 | 1 | - |
| no lock, `found` | 2,698 | 388 | 2 | - |
| lock, `found` | 2,500 | 232 | 0 | 0.5 s in all, longest 0.2 s |

- Never the list of the AI being asked (only one AI is known to b in this save), so no desync was seen, only the overlap.
- **Two runs before that showed nothing:** without a trade session the game rates nothing, and `GameCoreEventPublishComplete` only fires while the thread is idle.
- Product build `all-fixes-7`: `found@81+trade@81+trade@82+ask@83`: `AI::Targets` equal, random numbers equal.

## 2026-12-28, 18:25 Trade window (`accord_essai`): works, the cause was the list of items (branch `trade-window`)

**Cause, corrects 74e1ffb and "SendWorkingDeal" below:** when the trade screen opens, it asks `DealManager.GetPossibleDealItems` for all that could be traded. For its marks the AI rates each city in the list, and it learns a city it does not know before it rates it (`AI::Targets.m_knowledgeBase`). That happens on this machine only, seconds before the first offer. Offers do the same, but by then nothing is left to learn. So opening the screen is enough to part the games.

**Fix:** what the AI learns during `GetPossibleDealItems` and during an offer that stays on this machine is taken out again at the end. No bit, nothing asked of the other players: it only undoes what this machine did to its own copy, so it should also help beside a PC. Network games only, `accord_essai=off` turns it off.

All runs: `save=cong3_t81 seats=3 seed=33 go=1 cfg=macos_essai=on,sync_notes=debug`, arm64, BBG #690, the repair on. The pair: `85 do=found@81+trade@81+trade@82+trade@83 build=trade-window`.

| run | fix | result |
|---|---|---|
| 1228-181537 | on | **0 archives differ** at 3 checks; on b the fix acted 18 times (6 lists, 12 offers) |
| 1228-181943 | off | `AI::Targets` of one AI differs on b at all 3 checks, by just the offered city |
| 1228-174729 | off | the same, first version of the test |
| 1228-175732 | first version, offers only | differs like without it, never acted |
| 1228-180541, 1228-180836 | same, with more lines in the log | all conditions hold but nothing is learned in an offer; the call chain of the entry leads to `GetPossibleDealItems` |
| 1228-171928, 1228-173304 | on, off | say nothing: no session, or the AI knew all cities |

- **What the player sees is the same** in the pair, line by line: 21 cities in the lists with the AI's mark (`AiDesirability`), 60 offers and 60 answers (accepted, refused, counter-offers, no fair offer) with the keys of their texts, also about the city the AI did not know.
- The test needs a session (`MAKE_DEAL`), without it the AI does not answer, and a city the AI does not know (`do=found`).
- **Not shown:** a deal that is then really accepted; other kinds of items; many turns without the repair, where the unfixed AI would keep an old entry; single player (the fix is off there); x86_64 (compiles, bytes tested); a Mac with a PC.
- **Windows: not ported, not run.** Needed: `GetPossibleDealItems`, the function that treats a deal with "only here", the one that adds a city to the list, the one that frees an entry, and the layout of an entry. The older DLL in the Mac game with its `.map` can give names and byte patterns, not the addresses of the builds BGE supports.

**`AI::CityBuild.m_unitEvaluations` on turn 81 (read from logs only):** always the archive of the one city made by `do=found`, in 3 of 6 runs with it (174729, 175732, 181943), never later. All 144 ratings printed are the same on both machines, so only something the text does not show differs. In the other runs of the archive this variable differs only after a desync made on purpose. So it goes with the cheat, which founds between two checks and at another moment in each game; no sign of a gap in #40. Not tested: a city founded by a settler.

## 2026-12-28, 17:10 The fix for the ban on clearing works in a match (branch `woods-ban`)

- The branch is all-fixes plus this fix alone. `sources.rs` is not in all-fixes, so the fix has a bit of its own there (`POL_BIT_INTERDICTION_RECOLTE`, 32), set with `macos_essai=on`; `interdiction_recolte=off` takes only this bit out. A game without the bit (every PC today) turns it off for all.
- Both runs: `85 save=cong3_t81 seats=3 seed=33 go=1 modifiers=1 build=woods-ban do=ban@83 cfg=macos_essai=on,sync_notes=debug`, arm64, BBG #690, the repair on.

| | fix on, 1228-164859 | `interdiction_recolte=off`, 1228-170252 |
|---|---|---|
| bits agreed by the host | 63 | 31 |
| ban in force on turn 84 (`modifiers=1`) | active, 6 majors, same in all 3 games | same |
| check after the ban | no archive differs | 6 `Player` archives on each client, only `m_aChopBehaviors`, repaired |
| later checks | 0 | 0 |

- With the fix on, all three games logged 6 entries each. The yield the game had left there was another number in each game (1111615368, 1157474184, 1233528712).
- **Limit:** `do=ban` attaches the effect without the target a congress vote gives, so the entries say feature -1, not woods. The code path is the same for a real feature, but nobody was shown to be unable to clear woods here. One ban per run.
- **Windows has the same fault**, read in the `GameCore_XP2_FinalRelease.dll` that lies in the Mac game (time stamp 5ee10d21; the `.map` beside it is of an older build, its names help, its addresses do not fit). `AddChopFeatureBehavior` is at 0x1802df8f0; for a ban `test r8b, r8b / jne +0x0d` jumps over the two stores. `AdjustPlayerBanChop::Apply` (0x18086a440) passes -1 and 0. Offsets there: list at player+0x5b0, not 0x5d0.
- A byte pattern from the start of the function to the call after `add rcx, 0x5b0` is found exactly once in that DLL.
- Missing for a pull request: check the pattern in the builds BGE supports (`BUILDS` in patch.rs, none of them is on this Mac); a hook that asks for the bit, or `75 0d` replaced by `90 90`; the bit in the Windows `POL_BITS` and in the tests; a run on a PC. Whether the plain two-byte change could do without the bit depends on nothing reading yield and amount of a ban: not checked.
- Not run: x86_64 (compiles, bytes tested), a Mac with a PC.
- **No pull request is opened**: a PC in the match turns the fix off for everyone, and no Windows GameCore build that BGE supports is here to check the pattern.

## 2026-12-27, 21:50 Reproducers for BBG #690 and BGE #44, the bug without BGE

Sections "How to reproduce", save and zip are in `BetterGameExperience/testbed/upload/` (`pr690.md`, `pr44.md`, `bbg690_barbarian_camps_t3.*`, `civilized.lua`). Nothing uploaded.

- Save: `sync_camps_t3` with the Steam ID (14 times) and the player's Steam name (8 times, found by the scan) replaced by placeholders of the same length. The packed part is unchanged and holds neither, also not in UTF-16 or as a number.
- **A save with foreign IDs keeps the seat of its host: the match does not start until the host removes that player** (X in the lobby, `Network.KickPlayer(0)`). Host and client then sit in slots 1 and 2.
- `builds/no-bge`: two empty libraries, so the game runs without BGE. b leaves on turn 4, a plays it alone, b rejoins on 5 without a restart, then on to 11.

| BBG | run (1227-) | result |
|---|---|---|
| installed (`CIV_BBG=none`, a control) | 213502 | desync at turn 8; RandCalls.csv differs from turn 8, right after `AddBarbCamps`; b loaded the whole match again on 8 and 10 (16 s a turn) |
| #690 | 214212 | ok; shuffles on 6 to 10 equal (64, 62, 55, 44, 65), only the rows of turn 5 are missing at b; no reload |

- So **BGE is not needed for the bug** (1 of 1). Without BGE GameCore was at another address after the rejoin, so it had been unloaded.
- Two starts without a result: 1227-212602 (the harness asked for slot 1, b was in 2), and one where a was gone during the load, no crash report, its log was lost.
- `RandCalls.csv` needs no option: GameCore creates and enables that log itself, on Windows too (`1805d7c60`); seen with `EnableGameCoreEventLog 0`.
- Test `race` of #44 at f1b38d7: 78 early waits in 390,783 rounds, 0 in 399,339 through the queue. Beside three games only 4,876 rounds and 0 early waits: no evidence, run it on an idle Mac.
- `Check_Barbarians()` with "Civilized" outside the game, one player rejoining: about 1,590 of 2,000 games differ, 0 with #690. Not tried in the game.

## 2026-12-27, 21:25 The pull request branch for the culture AI

Branch `culture-ai-after-load` (first a452a19, now 522a1ff, on origin/main fed7526), not pushed. The fix is a fourth part of `partie_chargee`, always on with POL, no setting, no announcement per machine. Windows: `cargo check` only, not run.

| run | build | match | archives that differed |
|---|---|---|---|
| 1227-210809 | pr-cult-d (branch, repair really off) | `cong_calm_t81`, restart on 90, to 101 | 90: 7 Visibility; then 0 at 10 checks |
| 1227-211253 | pr-base-d (origin/main, same) | same | 90: 16 CultureAi, 10 Visibility; 91 to 100: CultureAi of one player at every check |
| 1227-211739 | pr-cult-n (normal build) | `cong3_t81`, 3 seats, rejoin@84 | no CultureAi; 82: CityBuild (Pyramids), 84: 6 Visibility. No control of the same match |
| 1227-212041 | pr-cult-n | single player, `late_t136`, 3 turns | ok, no crash |

- Congress on the loaded turn 81: AIs without a choice 72 of 378 lines on origin/main, 0 with the branch.
- Without the fix, every completed run of `cong_calm_t81` in which a player came back (82, 83 or 90) had 16 CultureAi at the first check: 15 of 15. With it 0 of 3 (192158, 203735, 210809).
- "Repair off" checked: the log of these two builds has no line `sync repair: installed`; sync-src-4 has it.
- After a review the commit was amended (522a1ff): a machine without the hooks of `relecture` no longer announces POL. macOS: they count for `ST_POL`. Windows: `relecture` is installed after `vision_guerre`, the last module that sets the bit, and clears it if it fails. A diagnostic `ecouteurs_charges=off` no longer turns the fix off.
- Last check of 522a1ff, run 1227-213047-congress (pr-cult-n2, normal build): `84 save=cong_calm_t81 seed=20 cfg=relecture_fidele=off,sync_notes=debug do=reboot@82`: no CultureAi on 82 and 83, 5 Visibility on 82, ok. So with the fix 0 of 4.
- Final text for the pull request: `testbed/upload/pr-culture-ai.md` in the data folder.
- Not run: missing hooks, x86_64, Windows, any run without BBG.

## 2026-12-27, 21:10 After a load the AIs do not choose in a congress of the same turn

- `cong_calm_t81` and `cong3_t81` load on turn 81 with the first stage of a congress open. **Without `analyseurs_charges` no AI chose an option there: 72 of 378 lines (54 with 3 seats) say `OptionChosen = -1`, one vote each. With c3c499c all AIs chose, 0 lines.** 20 matches without, 7 with it, no exception (`81-stage1-voted.a` of each run folder).
- Run 1227-205706-congress (sync-src-4f, a with bits 1 to 8, b with none): the congress differed on 81 for exactly this reason: AIs of a chose, those of b did not. It was meant as the control for the AI's play and does not serve for that. From 82 to 96 only one Visibility archive differed at six checks, random numbers equal at all 15 turns (repair on).
- So this is more than a difference to repair: a player who comes back on the turn of a congress may have AIs that vote otherwise than on the host. That a rejoin does this in a match was not run.
- The variable is named in the log of run 1227-191308-congress: `m_resolutionAnalyzers`. Its first version (6a7e5f5) never applied to a save.

## 2026-12-27, 20:55 Results of the first four fixes

| run | build | match | archives that differed |
|---|---|---|---|
| 185653 | sync-relays-1 (none) | restart on 90 | 25 on 90, 1 on every turn to 102 |
| 191308 | sync-src-1 | same | 17 on 90, 1 on 91, then 0 |
| 192158 | sync-src-3 (1, 2, 4) | same | 0 after the restart; six `Player` on 101 |
| 203735 | sync-diag-2 (1 to 8) | same | 0 at all 13 checks, 90 to 102 |
| 192825 | sync-src-3 | 3 seats, rejoin@85 | 0 on b and d |
| 193817 | sync-src-3 | 3 seats, hurt@84 | `Unit 3-1-1310720` on b only, as provoked |
| 204702 | sync-src-4 (1 to 16) | 3 seats, no reload | 0 at 20 checks on b and d |

- After the ban: other places in the game where a structure is copied from the stack with unwritten parts were searched by script (`testbed/wip/uninit.py`, arm64). Apart from fill bytes and values behind a flag, the ban is the only one found. The script does not see memory from the heap, nor fields skipped in objects.

## 2026-12-27, 20:30 Pyramids: the cause is a race between threads (proven)

`congress.py 91 save=cong3_t81 seats=3 seed=33 go=1 until=random build=sync-diag-2 cfg=…,diag_pyramides=on`, run 1227-202554-congress, BBG #690. The diagnostic build logs every request of the effect (`0x6a3dc0`), every renewal of a city's best improvement, the thread and the calling functions, on all three machines.

- 683 lines on each machine, same calls in the same number. **All requests come from the AI's jobs, none from the interface.**
- The AI rates the buildings of all cities in jobs that run at the same time on several threads (`0x335308`, then `0x339f48` per tile). The Pyramids are worth the best improvement still to make in any city of the player, and the jobs of these cities renew that number in the same moment.
- Turn 82, player 2, city 196610: host 4481, both clients 5538. On the host its job came 3 ms before the one of city 65536 had renewed its number: 102012 (turn before) instead of 126076. Exactly this one number then differed in the archive (4561 against 5618).
- So the guess in the table of 18:47 ("moment depends on the machine") was right, its reason was open; **the interface as the cause is refuted**.
- Correction for `causes.md` C2: not "only cities of humans", also cities of AIs (AI 5 in the player's match, AI 4 in 1227-185002); always and only the Pyramids; cause is the race above, not the interface.
- Fix `charges_batisseurs` (42e8243): the numbers are noted before the jobs of a player start, and the jobs use the noted ones. The save holds them, so a loaded game has the same.
- **It changes the AI a little, also in single player:** on a turn that changes the best improvement of a city, the Pyramids are rated with the number of the turn before. So far each job took whichever was there, mostly the new one.

## 2026-12-27, 20:15 Six `Player` archives on turn 101: the ban on clearing a feature

- Variable `m_aChopBehaviors`, all six majors, run 1227-192158. Client `m_eYield=2065845056, m_iAmount=118`, host `2030472320, 117`.
- On turn 101 the congress of this match banned clearing woods. The other three matches with a congress on 101 (181828, 185653, 191308) had other resolutions. So neither the restart nor a fix of ours is involved.
- The effect passes yield -1 and amount 0, but the function that adds the entry (`0x9c0b74`, x86_64 `0x9b7c50`) skips these two for a ban. The entry keeps what was on the stack. Certain from the code.
- Fix `interdiction_recolte` (2c5169f): the two values are stored.

## 2026-12-27, 19:01 One reload with the repair on: AI::CultureAi of player 8

`congress.py 103 save=cong_calm_t81 seed=20 go=1 until=random build=sync-relays-1 cfg=sync_notes=debug do=camps@82+camps@83+reboot@90+camps@96+camps@97+camps@98+camps@99+camps@100`, run 1227-185653-congress, BBG #690.

- Result ok, random numbers equal on all 19 turns, no desync. The barbarians' BehaviorTree did not differ this time.
- Turn 90: 16 CultureAi and 9 Visibility archives. From 91 on only CultureAi of player 8, at every check to the end.
- The host sent all 20 variables of the archive three times and gave up ("stock delta"). The client still found no differing variable. That fits only a reader that changes what it reads: the client reads the host's copy, resets it and compares it with its own reset copy.
  So the reset of `m_resolutionAnalyzers` is now very likely the cause. The name of the variable is still not in a log.
- So the repair does not help here. It hides nothing either: each difference is in the log before the repair.

## 2026-12-27, 18:56 Hash cache on, 3 seats, turns 121 to 141; the Pyramids reach a decision

`congress.py 142 save=cong3_t121 seats=3 build=sync-relays-1 go=1 seed=32 cfg=cache_synchro=on,sync_notes=debug`, run 1227-185002-congress, BBG #690.

- Result ok, no desync, no reload of everyone. 101,918 of 101,952 hashes reused for the second client.
- Host per check: 43 ms for the first client (median, 50 at most), 13 ms for the second (20 at most). So the cache saves 30 ms a turn with 3 seats: works, but nobody notices it.
- Estimate, not measured: the saving is 30 ms at 5,000 archives for each client after the first. 6 to 10 players: 0.12 to 0.24 s a turn, late in a match with 28,000 archives 0.7 to 1.3 s.
- **The Pyramids are not harmless.** At the check of turn 126 their rating in a city of AI 4 differed (5326 on b and d, 5248 on the host), and the same two numbers were the price of its order (`Control::Contract.m_extraPresentValue`,
  `BehaviorTree.m_presentValue`), one check later a tile reservation (`m_reservations`). The game repaired it and the match stayed equal, but another price can choose another order.
- `causes.md` C2 says "only cities of humans" and names the interface. Both do not hold: AI 5 in the player's match, AI 4 here, always the Pyramids.

## 2026-12-27, 18:47 Causes of the differences

Read from the arm64 GameCore and from the logs of the player's own match (12-26, turns 1-58, no reload in between, before BBG #690) and of our runs.

| class | what differs | cause | how sure |
|---|---|---|---|
| AI::Targets `m_knowledgeBase` | an AI knows a city on one machine only | trade screen | data and code |
| AI::CityBuild `m_buildingEvaluations` | the rating of the **Pyramids** only | read at a moment that depends on the machine | which building: certain. Moment: guessed |
| Visibility, players | road layer, few tiles | the pass after a load shows today's roads | data and code, field name inferred |
| Visibility 1000 | improvement layer | removed improvements stay on the running host | data and code |
| AI::CultureAi | player 8, constant hashes, for ever | the read of an analyser resets its last four fields | code certain, variable very likely |
| BehaviorTree of the barbarians | `m_definitions`, every turn, same text | links to the shared tables, or their length | narrowed down by the code |

- **AI::Targets.** 24 differences on 11 turns, all in the player's match. On each of these turns the owner of the differing archive is an AI with which one of the two humans had a trade open,
  and the surplus cities belong to that human and exist on his machine only (turn 30: host talks to 2, 3, 4, 5, and just their archives have the city of player 0).
  `SendWorkingDeal` lets the AI rate the deal on the machine of the human: `0x768c9c`, `0x427eec`, `0x428350`, `0x4a9dbc`, `0x4a5804`, `0x4a5974`, and there `0x3653e0` adds every city of the partner that the AI does not know yet.
  Proposal: take the entries out again after a rating that came from the interface, and put entries that were only refreshed back as they were. The human still sees the same offer.
- **AI::CityBuild.** The table has 37 tiles by 138 buildings. All 30 differing numbers of the player's match are in column 50, `BUILDING_PYRAMIDS`; the same in our runs with BBG #690 (120633, 114135, 144352, 184132).
  Its effect is one more charge for builders. `AdjustUnitChargesEffect` (`0x6a3dc0`) adds, per builder with charges left, the rating of the best improvement still to make in any city (`m_bestImprovementToMake`, `+0x258`). That rating changes while the turn runs.
  The task `0x335308` that recalculates hangs on the same event as `m_conversionInfo`, which BGE's `conversions` already treats. Skipping humans as there is not enough: the cities of AI 5 differ too (4 of 22).
  Proposal: let this one effect use the value from the start of the turn. It changes how an AI rates the Pyramids by a little.
- **Roads (C1 of `causes.md`).** The pass after a load (`0x82eae8`) runs `0xac9cc8` and `0xac8d8c`: every road of the map (`plot+0x47`) is written by `0xa84dc8` for each player who sees the tile now. The running host writes only when a road is made.
  Proposal: `partie_chargee` undoes this setter for players other than 1000 during the pass, as it does for improvements.
- **Visibility 1000 (C1).** `0x737968` puts the new improvement on the tile (`+0x44`) and calls `0x737e8c`, which returns at once for "none". So a removal never reaches layer 1000 and the running host is the stale one.
  Proposal: write "none" for 1000 there. Then host and loaded game have what is on the map.
- **AI::CultureAi, `m_resolutionAnalyzers` (A2).** The reader of an analyser (`0x3ea4ac`) reads all its fields and then sets the last four to 0, -1, 0, 0 (`0x3ea5f8`, Windows `180411781`).
  The other players recalculate them, player 8 does not. A repair goes through the same reader and is reset again. Proposal: skip the reset also during a load; the detour for the re-read in place is already there (`relecture`, both systems).
  The code is certain; that this variable is the differing one is very likely since 19:01.
- **BehaviorTree (A3).** The text shows each field's raw index. The hash (`0x868920`) writes the index only if the field is linked to its table and the table is longer than the index, otherwise -1.
  So the same text with another hash means that links or table lengths differ. The links are lost at each read (`0x33ad0`) and set again by `0x3278c`: after creation from a stream (`0x81ef1c`) and from a listener of the variable (`0x2e62c`).
  Which of the two is missing after the load: open. Next: log link, length and index of each field for player 63 on both machines. The fix follows from it: link again, or give the table the host's length, at the end of the load.
- All of them change what the archives hold, so they belong under POL and must be the same on Windows and Mac.
- Failed idea: the table `+0x4e8` as the per-tile table; it was not needed to find the column.

## 2026-12-27, 18:46 Hash cache in verify, 3 seats, turns 81 to 101

`python3 -u testbed/tools/congress.py 102 save=cong3_t81 seats=3 build=sync-relays-1 go=1 seed=31 cfg=cache_synchro=verify,sync_notes=debug`, run 1227-184132-congress, BBG #690.

- Result ok, no desync, no reload of everyone. 20 checks with 83,848 hashes compared, 0 wrong. In `verify` "reused" is always 0; "checked" shows what `on` would reuse.
- The host takes 33 ms (median, 40 at most) per client at 3,900 to 4,600 archives.
- The log still names each difference before the repair: 7 lines, all the Pyramids.

## 2026-12-26, 19:07 Rejoin during a camp shuffle

Same save and players as 18:36. Two LAN clients on one Mac, no process restart during the rejoin.
Testbed-sync `1311895`, no BGE terrain reset. Logs in `queue/{C2,B2}_rejoin_turn6.log`.

```bash
B="$HOME/Library/Application Support/BetterGameExperience/testbed/builds"
CIV_BBG="$B/bbg-pr690" CIV_NOTE="BBG 690, away on turn 6" python3 -u testbed/civ.py rejoin_test sync_camps_t3 none 2 1 5 3 "$B/main-fed7526"
CIV_BBG=none CIV_NOTE="control, away on turn 6" python3 -u testbed/civ.py rejoin_test sync_camps_t3 none 2 1 5 3 "$B/main-fed7526"
```

| BBG | post-rejoin runs (1226-) | game state on turns 6–10 | after all reloaded |
|---|---|---|---|
| #690 (C2) | 185435, 185633, 185830 | 3/3 clean | unnecessary |
| installed (B2) | 190032, 190315, 190558 | desync at 10, 8, 10 (10, 34, 10 lines) | 190117 clean, 190357 desync at 12, 190647 desync at 13 |

- `python3 testbed/tools/rejoin_camps.py --before 2 --away 1 --shuffle 1226-{185435,185633,185830}-play` passed all three.
  Both clients logged 73 draws on turn 4. On 6 a alone shuffled 60 times. Both shuffled on 7 (64, 57, 64 draws
  respectively). First and third pairs shuffled again on 9 and 10 (65 and 59 draws). Every shared shuffle row matched.
- B2 checked with the same tool without `--shuffle`. All had `AddBarbCamps` on 4 and 5 on both, 6 on a only,
  7 on both, then 9 and 10 in the first and third or 8 in the second. Terrain draws are not logged with installed BBG.
  All three state diffs include the plot hash and barbarian units. After reload, all three had another camp call on both
  clients on the next turn. Only the first stayed clean across five state comparisons.

## 18:52 The terrain reset alone regresses same-turn rejoining

Installed BBG and `pr-terrain-rng` (`c0d8e19`), same save. All six desynced at turn 6. Only b reset on rejoining,
after 73 draws. All differences were barbarian units and the plot hash.

| turns away | runs (1226-) | AddBarbCamps on a / b | differing lines | both reloaded, clean on 6–10 |
|---|---|---|---|---|
| 0 (D0) | 183805, 184043, 184321 | both 4, 5, 6 | 8 | 183845, 184127, 184400 |
| 1 (D1) | 184557, 184833, 185110 | 4, 5, 6 / 4, 6 | 12 | 184633, 184911, 185146 |

On reload a reset after 207 draws and b after 134 (D0) or 70 (D1). Both had camp calls on 7, 9 and 10.
Without the reset the same-turn control was clean 3/3.

## 18:36 Camp draws around a rejoin

One save `sync_camps_t3`, Online, Small Pangaea, `BARBS_SETTING=2` requested, two human slots, four AI.
Six leaders in the save header are Catherine de Medici, Gitarja, Hammurabi, Laurier, Pedro and Robert the Bruce.
Both processes start fresh on `main-fed7526`, play from turn 3 to 4, then b returns through the menu without restarting.

| BBG | turns away | post-rejoin runs (1226-) | result | AddBarbCamps on a / b |
|---|---|---|---|---|
| installed | 0 | 181354, 181544, 181738 | 3/3 clean over 5 turns | both 4, 5, 6, 7, 9 |
| installed (B) | 1 | 182449, 182706, 182943 | 3/3 desync at 6, 8 lines differ | 4, 5, 6 / 4, 6 |
| #690 (C) | 1 | 183215, 183412, 183610 | 3/3 clean over 5 turns | both 4, 6, 7, 9, 10 |

- B, both reloaded from a's save without restarting. 182527 desynced at 7 (21 lines), 182743 and 183019 stayed
  together for 5 turns. Both games logged `AddBarbCamps` again on turn 7 in all three.
- C, all three pairs of logs match exactly on the camp and shuffle rows. Each logged 73, 0, 60, 64, 0, 65, 59
  synchronized shuffle draws on turns 4 through 10 respectively. On turn 5 a logged only the BBG camp check.
  This tests camp placement after a rejoin. A shuffle during the absence remains untested with #690.
- The previous 1226-175443 lacked even a post-rejoin camp draw.

## 18:35 Variety, Martyr appears inactive

- In installed BBG 7.5.1 and #690, `scripts/bbg_script.lua:33` comments out the include of `bbg_unitcommands`.
  The manifest does not load it. `BBGCommand_Burn` is sent only in the legacy UnitPanel, while the manifest
  selects `unitpanel_bbg.lua`. Run 183215 registered `bbg_script.lua` and no separate unit command script.
- The draw in `scripts/bbg_unitcommands.lua:142` is inside that dormant handler. Even there the pressure argument
  is zero. No evidence of a live Martyr desync and no basis yet for changing #690. No condemnation was played.
  Recheck if the mod re-enables it. Then verify handler execution on both sides before changing the generator,
  since a synchronized draw on just one machine would itself split the games.

## 18:22 Resume with BBG #690

- On `sync_t3`, five turns, BGE `main-fed7526`, only b restarted. With BBG #690, 1226-182023, -182141 and -182250
  stayed in sync, as did the control 1226-181912 with both restarted. With BBG as installed, 5 of 5 desynced.
  Each resume with #690 had 68 synchronized shuffle draws on turn 4. A's log also retains preceding games in the series.
  No BGE terrain reset was needed in this case. Windows and the original real match remain untested.

## 18:00 Rejoining in the harness

- b leaves through the main menu, a stays on the map, b finds the running game in the LAN list and is back in about 20 s.
- First attempt (1226-174329) failed by my mistake: `start` waited for a at the main menu and restarted it in the match. Fixed.

## 17:38 Where 7654f5c can split two players who agreed before (reasoned, not run)

1. **A Mac player leaves and rejoins without restarting Civ.** Before: both generators had made the same draws, and still agreed
   if no camp was added meanwhile. With the fix the one who rejoins starts at 0 and the others go on: they differ at
   the next camp. Windows with `fresh_gamecore`, and anyone who restarted Civ, should have this problem already.
2. **One Mac with the fix, one without, neither restarted, same games played together.** Before: same state left over. After a
   resume, one starts at 0, the other does not. Nothing prevents it: the fix is not behind the POL gate.
- Not affected, as far as read: a new match (the map seeds the generator after the reset), and a reload of everyone if all
  have the fix (all at 0).
- A full cure needs draws from synchronised data on every machine: a reseed each turn, or BBG using `Game.GetRandNum`.

## 17:25 Terrain random numbers

- Cause: `TerrainBuilder.GetRandomNumber` draws from a static generator in GameCore (arm64 `0x1390d88`, x86_64 `0x13dcce0`),
  seeded only by a new map. macOS BGE never unloads GameCore. BBG shuffles the possible camp tiles with it.
- Save `sync_t3` (turn 3, BBG 7.5.1, two players), 5 turns, `reload_test`:

| build | restarted | result | runs |
|---|---|---|---|
| base | b | desync at turn 4, camp and its 2 units elsewhere: 5 of 5 | 1226-165102, 171016, 171123, 172914, 173026 |
| base | a and b | ok: 3 of 3 | 1226-170036, 170736, 172754 |
| fix | b | ok: 4 of 4 | 1226-171702, 171818, 171940, 172058 |
| fix | a and b | ok: 1 of 1 | 1226-171546 |

- In the fixed runs a's log says "back to their first state (the previous game left seed 0xb028d4ec after 68 draws)".
- Runs 170158, 170302, 170910 are no result: the harness lost the tuner connection just after a load. Handled since.
- Failed idea: resume on turn 9 (save `sync_t9`, run 1226-164140, 12 turns): no desync, as BBG had all its camps and added none.
  Camps are added on turns 3 to 7 of a new match, later only when one was cleared.
- In run 164140 no archive differed either (`numDeltaArchives=0`): no sign that the other statics GameCore keeps on
  macOS (counter of GameEffects ids, see analyses/chargement/README.md) matter. One run only.

## 16:55 Three BGE fixes are never installed on Apple Silicon

- `queue flush`, `sync hash cache` and `sync notes` (with it `reparation_synchro` and `resynchro_volume`) log "pas de mémoire
  exécutable à moins de 120 Mo", in the player's real games too. Measured in every log here.
- Reason: a `bl` reaches 128 MB, the exe is followed by about 215 MB of its own data, and no free memory was given before it.
- Work in `patch_mac.rs`: relays go into the empty space after the exe's load commands (7 KB). Commit `8704156`: all three
  log "installed", and `reload_test` was ok with both restarted (1226-173520) and with b restarted (1226-173649).
- These features had never run on such a Mac: long matches needed. The hash cache logs "0 reused, 2191 computed" at each
  sync check, so it saved nothing here.

## 16:55 Stuck turn 59 (logs only)

- The host ended turn 59 at 14:31:53 and waited in `StartGameSyncCheck`. The client still played turn 59 until 14:32:30.
- Before, 50 minutes without traffic, then "timeoutTime > ENET_PEER_TIMEOUT_MINIMUM / 2 … send_reliable" at 14:30:39 and 14:31:18.
- Guess: after the pause the link worked only from client to host. No log of the client to prove it. Not a rule of the game.

## 22:15 Host crash after removing the absent player from a save: BGE, not the harness

- Saves for the pull requests: `bge_culture_ai_t81` (BGE main), slot 0 removed in the lobby, host SIGSEGV while loading, GameCore+0x83754
  = `Game.GetCurrentGameTurn()` with no game object (global 0x1391220 is null).
- Build with a journal line before every such call in BGE's Lua: the last ones are `partie.lua:577` (host ends the turn of an
  absent player), then `:520` (`Volume`), then the crash. So `Civ6Proxy_EndTurnFor(0)` very likely ran while the match was still loading
  and set off a nested `GameCoreEventPublishComplete`. Our tuner had no command in flight (last socket closed 14 s before).
- With BGE: 3 of 3 crashed (2 `congress.py`, 1 traced) when started 2 s after the removal with the instant countdown; 1 of 1 fine
  with the normal 10 s countdown and no commands. Why the delay matters is not known.
- Without BGE: 0 of 5 crashed (2 culture save, 3 camps save), same quick way.
- Way out for the culture save: host takes seat 1 of the list (swap), client seat 2, then remove "Human", now on a seat of the AI. 1 of 1 with
  BGE, 1 of 1 without (camps save). Tried with the normal countdown only.
- Fix idea, not written: `Check` in `partie.lua` does nothing until `LoadScreenClose`. The Windows module has the same shared Lua.

## 22:30 Culture AI pull request: its steps checked with the published save and the changed seats

- Host seat 0, client seat 1, "Human" removed from seat 2 (an AI's in the save), normal countdown, BBG #690, client restarted on turn 82.
- main fed7526 (1227-221635): 16 `AI::CultureAi` at the check at the end of turn 82. 6addd33 (1227-221958): none. In both 5 `Visibility::Instance`.
- The next check (end of turn 83) had no differences in both, as the game's sync had repaired them.
- `NetMessageLogs 1` is the default: the game writes that line itself when it is missing.

## 28 December: OzrielTheLost's pull requests 34, 36 and 40 prepared for the Mac (no game started yet)

- Heads: 34 `cb2db1b`, 36 `97f1ff6` (contains 34), 40 `345a0d0`; all from 0.17.0, not on today's main. Worktrees `.worktrees/ozriel-<n>` on local branches `local/oz-<n>-relays` (head + `8704156`), never pushed.
- Read before building: nothing in them acts outside the game (no network, process, file write, build script or binary added).
- Builds, arm64: `oz-<n>` (head as it is), `oz-<n>-relays` (with `8704156`), `oz-<n>-relays-diag` (same, `reparation_synchro=off` really works).
- Tests: all pass, those that read the installed game included (table in the report: 34 149+140, 36 151+154, 40 154+139 without the relay commit). Compiled for Windows (`cargo check`), not run there. `test_partie`, `test_salon`, `test_sync_notes` fail under Lua 5.5 here as on main, and pass with the loop variables of partie.lua made assignable.

Found by reading:

- **36 cannot work on Apple Silicon as it is.** Both exe halves (bits 4 and 8) ask for memory within 120 MB of `0x1011e4cb8` / `0x10090fe64`; the exe's own data goes on to `0x10f194000`. The three fixes in main that need the same got none in 169 of 169 logs. Expected: `bit 4 refusé`, `bit 8 refusé`, the Mac announces 3, and a PC host then switches both fixes off for everybody. With `8704156` they fit: 7364 bytes are free, they need under 200. Not run.
- **34 on a Mac is only bits 1 and 2** (free slots, serial numbers). Building missing objects in place and comparing loyalty are Windows only, and a Mac host announces no sync level, so its PC clients do not get them either.
- 34, 36, 40: a GameCore fix that fails is refused only when the first match loads, after the first lobby announced it. That match would run with the fix on the PCs only. Written in their TESTS.md too.
- 40: a client that joins in the middle of a turn has no snapshot until the next turn, the host has one. Also in their list of limits. The restart run below measures it.
- The common rules (sorted slots, serial numbers, listener order, snapshot) and the registers the arm64 relays use: no mistake found. Lua numbers are doubles in the Mac exe too, as 36 assumes.

40 against our `42e8243` (charges_batisseurs):

| | 40 | 42e8243 |
|---|---|---|
| Pyramids, more builder charges | yes | yes |
| Other effect: districts on features (Panama Canal of a mod) | yes | no |
| Tile reservations that change during the jobs (7 checks) | yes | no |
| Byte `+0x51` of a tile of another city, never written | yes | no |
| Same rating outside the jobs | yes, from the snapshot | no, the game's |
| Moment of the values | start of the turn | when the player's jobs start; 40 says that moment itself differs between machines |
| Client that joins during a turn | no snapshot until the next turn | nothing to keep, notes are taken again at each start |
| Single player | off | on |
| Windows | written, by its author | sites unknown |
| Intel Mac | no | addresses there, not run |

40 covers more. Both change `0x6a3dc0` and `0x339f48`, and ours checks these functions whole, so only one can be in a build. If 40 passes, ours should be dropped.

New in the harness (`congress.py do=`): `extra_a`/`extra_b` (a unit in one game only), `lists` (order of listeners of three contexts), `draws` (gameplay listeners that draw random numbers). Never run: whether `rawset(LuaEvents, …, nil)` really frees a list is open; if both games print the same order with the switch off, `lists` proves nothing.

Runs, from `.worktrees/sync`, 2 players for 34 and 36, 3 for 40 (the save of 1227-204702), BBG #690:

```
# 34, on / off / on in one game only
python3 -u testbed/tools/congress.py 96 save=cong_calm_t81 seed=20 go=1 build=oz-34-relays cfg=macos_essai=on,sync_notes=debug do=extra_b@83+extra_a@86+reboot@90
python3 -u testbed/tools/congress.py 96 save=cong_calm_t81 seed=20 go=1 build=oz-34-relays cfg=sync_notes=debug do=extra_b@83+extra_a@86+reboot@90
python3 -u testbed/tools/congress.py 83 save=cong_calm_t81 seed=20 go=1 build=oz-34-relays cfg=macos_essai=on cfg_b=sync_notes=debug
# 36, as it is (refusals) / on / off
python3 -u testbed/tools/congress.py 82 save=cong_calm_t81 seed=20 go=1 build=oz-36 cfg=macos_essai=on
python3 -u testbed/tools/congress.py 90 save=cong_calm_t81 seed=20 go=1 build=oz-36-relays-diag cfg=macos_essai=on,reparation_synchro=off,sync_notes=debug do=draws@82+lists@83+reboot@86
python3 -u testbed/tools/congress.py 90 save=cong_calm_t81 seed=20 go=1 build=oz-36-relays-diag cfg=reparation_synchro=off,sync_notes=debug do=draws@82+lists@83+reboot@86
# 40, on / off / on with a restart
python3 -u testbed/tools/congress.py 101 save=cong3_t81 seats=3 seed=33 go=1 until=random build=oz-40-relays-diag cfg=macos_essai=on,reparation_synchro=off,sync_notes=debug
python3 -u testbed/tools/congress.py 101 save=cong3_t81 seats=3 seed=33 go=1 until=random build=oz-40-relays-diag cfg=reparation_synchro=off,sync_notes=debug
python3 -u testbed/tools/congress.py 95 save=cong3_t81 seats=3 seed=31 go=1 until=random build=oz-40-relays-diag cfg=macos_essai=on,reparation_synchro=off,sync_notes=debug do=reboot@87
```

Passed if: `bits des correctifs POL 3 sur 3` (34), `15 sur 15` (36), `16 sur 16` (40) in every game and no `refusé`; 34: with the switch on the `sync repair` lines end within two turns of each `extra`, off they go on; 36: `lists` prints the same order in both games and the random numbers stay equal, off they part; 40: no `AI::CityBuild` in `testbed/wip/diffs.py <run>`, off there is one. One fourth start each is kept for a repeat. These branches lack the culture AI fix: `CultureAi` and Visibility differences after a restart are not theirs. Two Macs say nothing about a Mac with a PC.

## 28 December: relays in the exe's header, prepared as a pull request (no game started yet)

- Branch `mac-relay-room` on fed7526, worktree `.worktrees/pr-mac-relays`, one commit, not pushed. `8704156` with English comments and errors, a lock around the used room, more tests. Builds `pr-relays`, `pr-relays-diag`. Text: `upload/pr-mac-relays.md`, `<RESULTS>` open.
- Unit tests 141 + 144 pass, with and without `diag`; x86_64-apple-darwin and windows-gnu compile. x86_64 tests cannot run here (no Rosetta).
- Checked: code put into the header of the test program runs, its header stays the same, unwinding and `dladdr` still work; 15 matches (5 to 22 turns) with the hardened, signed game ran with `8704156`, no crash. The game's file is untouched; its signature allows JIT memory, which all arm64 patches use.
- Only reasoned: crash reports (they read UUID and load commands, which are copied unchanged). None was written in a match with relays.
- Next game version with less room: the parts compare the game's functions first, so they stop before asking for room. If they did ask: refused, one log line.
- Two at once: the loader installs one after the other at start, now also behind a lock. The GameCore proxy has its own record and would use GameCore's header, not the exe's. Space that is not empty is refused.
- `resynchro_volume`: same rule file, same limits (500 KB, 30 archives), and all archives counted on Windows too. Existing behaviour, not worse on the Mac by reading, so not changed. New for Mac hosts all the same. Seen with relays: 39 archives, 498 KB on turn 81 of 1227-205706 reloaded everyone (sources switched on in one game only, so provoked); 25 archives, 582 KB on turn 90 of 1227-185653 did not, only because the client had left in that turn. 16 to 17 archives of such a return are the culture AI bug (#45).
- A plain repair writes to the host's log only (`partie : sync: player …`); the chat speaks when everyone is reloaded.

Runs, from `.worktrees/sync`:

```
python3 -u testbed/tools/congress.py 83 save=cong_calm_t81 seed=20 go=1 build=main-fed7526 cfg=sync_notes=debug
python3 -u testbed/tools/congress.py 116 save=cong3_t81 seats=3 seed=34 go=1 build=pr-relays cfg=cache_synchro=verify,sync_notes=debug
python3 -u testbed/tools/congress.py 94 save=cong_calm_t81 seed=20 go=1 build=pr-relays cfg=sync_notes=debug do=hurt@84+reboot@88
python3 -u testbed/tools/congress.py 90 save=cong_calm_t81 seed=20 go=1 build=pr-relays cfg=sync_notes=debug,resynchro_volume_archives=1 do=hurt@84
```

## 2026-12-28 09:00 The host crash came from our instant countdown, not from BGE (corrects 22:15)

- Traced (throwaway build of fed7526 with hooks on GameCore's context): `Network.LaunchGame` ran twice within one second, so the
  match loaded twice. The second load's content configuration runs on a worker thread and destroys the game (`DllDestroyGameContext`, called
  from exe+0x139d990 "CONFIGURE_CONTENT") while the main thread sends `GameCoreEventPublishComplete` to the interface. BGE's
  `partie.lua:520` asks for the turn just then: null pointer. `Civ6Proxy_EndTurnFor` was never called.
- Why twice: `civ.py` turned every launch countdown into one of 0 s. When the host gets ready, BGE sends its configuration again, the
  lobby checks again, starts a countdown again, and at 0 s that launches again.
- With the game's own 10 s the lobby starts the second countdown too, but it does not tick while the match loads.
- main fed7526, player removed from seat 0, host and client in seats 1 and 2: instant countdown once only 3 of 3 loads fine, the game's countdown
  2 of 2 fine (one start), before that 1 of 1. Every countdown instant: crashed 4 of 4 with BGE, plus once with the lobby traced.
- The comparison without BGE at 22:15 said nothing: there the countdown of 10 s was already running, so those matches were launched once.
- `civ.py` now uses the instant countdown once per lobby. The other testbed branches still have the old line.
- Not tried: matchmaking, where the game itself uses the countdown of 0 s.

## 28 December: the runs: relays, 36, 40 and 34 all work on the Mac

All with BBG #690, Online speed, Mac against Mac on one arm64 machine. No crash. Drafts for the author: `upload/comment-oz-34.md`, `-36.md`, `-40.md` (not posted).

Relays (`mac-relay-room`, now `4d491e09`: only tests and comments differ from the measured `44d18e5`):

| Run | Result |
|---|---|
| 1228-085143, main fed7526 (control) | the three "pas de mémoire exécutable" lines in both games |
| 1228-085318, 3 players, 35 turns, `cache_synchro=verify` | installed in all games, 150,138 kept hashes checked, 0 wrong |
| 1228-085926, client restarted, back on 88 | 23 archives, 493,183 bytes repaired, no reload of everyone; then 1 `AI::CultureAi` per turn (#45) |
| 1228-090650, unit damaged on the client | 1 archive repaired at that turn end, equal afterwards |
| 1228-091255, same, `resynchro_volume_archives=1` | one reload of everyone, chat message, equal afterwards |

- `hurt` gave 15 damage, which healed before the check: 1228-085926 and -090259 provoked nothing with it. Now 50.
- The return of a client is close to the limit of 512,000 bytes. #45 takes 16 of the 23 archives away.
- The queue fix was never seen acting.

36:

| Run | Fixes on | Result |
|---|---|---|
| 1228-090519, head as it is | 3 of 15 | bits 4 and 8 refused in both games, as predicted |
| 1228-092351 and -094150, with relays | 15 of 15 | no desync (to turn 83 and 90) |
| 1228-092537 and -094516, with relays | none | desync on turn 83 in both, 22 and 26 lines |
| 1228-095049, build of 34 | 34's two | desync on turn 83, 74 lines: so it is 36's own part that prevents it |

- Provoked by `draws@82`. In -094516 and -095049 the random numbers part at the same draw 47: `PlayerTurnDeactivated` against `GetNextBuyablePlot picker`. -092537 was stopped by the harness before that comparison.
- `lists` proves nothing: same order with the fix off. `LuaEvents.X = nil` does not free the list of a context. The order of listeners (bit 4) is therefore installed but not shown.

40 (3 players, `reparation_synchro=off`):

| Run | Result |
|---|---|
| 1228-090843, on, 20 turns | 0 `AI::CityBuild` |
| 1228-091514, off, same seed | 5, on turns 82, 89, 90, 100, all `m_buildingEvaluations` |
| 1228-091926, on, seed 31, client restarted on 87 | 0 in 14 turns; no control with this seed |

- The log lines seen say `0 cases réservées`: the part about reserved tiles may never have been used.
- 40 passes, so our `42e8243` should be dropped.

34:

| Run | Result |
|---|---|
| 1228-092742 on, -093208 off, `extra_b@83+extra_a@86+reboot@90` | both: everyone reloaded after each extra unit, which hides the fix. After the restart one `BehaviorTree` (`m_definitions`) differs at all 6 checks when off, never when on |
| 1228-093652 on, `used@82+born@84` | same numbers everywhere |
| 1228-093912, on in the host's game only, so verdict 0 | the AI's trader is 2424849 in one game and 2621459 in the other, desync on turn 83 |

- `used` (new): b alone makes three scouts and removes them. `born` (new) gave the same numbers on turn 84 with the fix off too, as the game had repaired itself by then; the trader built on turn 82 is the evidence.
- The passing criterion written above (repairs end within two turns) was wrong for 34: the reload ends them with the fix off too.

## 28 December: 31, 32, 34, 35, 36, 37, 40 and our 44, 45, 46 in one build (no game started)

- Worktree `.worktrees/ozriel-all`, branch `local/oz-all`, never pushed: origin/main fed7526, then 34, 35, 36, 37, 40, 31, 32, 44, 45, 46. Build `oz-all` (arm64, not `diag`).
- Unit tests 173 + 166 pass, 1 left out as always (the race test of 44). windows-gnu compiles, not run. Lua: the same results as main; salon, partie and sync_notes pass once the loop variables of partie.lua are made assignable for Lua 5.5.

| Merge | Conflict | Solved |
|---|---|---|
| 34 | `proxy/install.ps1`: two long lines, main added three settings, 34 one | both lists |
| 34 | `startup_proxy/src/motifs.rs`: both added a function at the same place | both |
| 35, 36 | none | |
| 37 | `proxy/install.ps1` again, `startup_proxy/README.md`: two new sections at one place | both |
| 40, 31, 32 | none | |
| 44 | `startup_proxy/README.md`: two new sections | both |
| 45 against 32 | `proxy/src/relecture.rs` (4 places), `proxy/README.md` | below |
| 46 | none | |

45 and 32 in `relecture.rs` (Windows only; the Mac has `relecture_mac.rs`, which 32 does not touch):

- 45 installs the hooks with `relecture_fidele=off` too, as `partie_chargee` needs one of them. 32 stops before installing them and has 15 vtable or function hooks and 2 relays instead of 4 hooks.
- Read: every hook of 32 checks the setting itself or does nothing without what a checked one noted (`KEPT`, `HIDDEN`). So the early return can go, as 45 wants.
- Only the byte patch of 32 (`CONVERSION_FIX`) has no check: it stays behind the setting.
- Side effect for Windows: 45 withdraws the POL announcement if `relecture` is not installed. With 32 that depends on all its sites, not on 4.

Read for faults that hit the Mac: 32, 35, 37 do nothing there (not ported); 31 does, by the shared rule.

- 31: a client's return over the limit no longer reloads everyone, only a second check over it does. This removes the worry of 482 of 500 KB. The log then says `the host reloads everyone only if the next check is also over the limit`. The test with `resynchro_volume_archives=1` and one damaged unit no longer reloads: the second check is clean. A client that leaves and returns within two turns still counts as in a row (written in their code).
- 32: a Mac client keeps the losses after a repair that 32 describes for Windows (ships and city tiles, settling places, AI plans). Whether the Mac's reads have the same faults was not checked, except the three already in `relecture_mac.rs`. The religious AI's byte keeps differing with a Mac in the match, as both sides need 32.
- 35: not ported, so a Mac host may still use old checks in its next match. Not reproduced.
- 37: a Mac announces no protocol and gets the game's own messages. The options tab shows its two settings, and `creation_sur_place` of 34, on the Mac too, where they do nothing.

Two starts for later, 3 players, 40 turns, client b restarted on turn 90, leaving over the main menu and back on turn 103:

```
python3 -u testbed/tools/congress.py 121 save=cong3_t81 seats=3 seed=33 go=1 build=oz-all cfg=macos_essai=on,cache_synchro=verify,sync_notes=debug do=reboot@90+rejoin@103
python3 -u testbed/tools/congress.py 121 save=cong3_t81 seats=3 seed=33 go=1 build=oz-all cfg=cache_synchro=verify,sync_notes=debug do=reboot@90+rejoin@103
```

- Must be 0 in the first: `DESYNC`, turns with other random numbers, `AI::CityBuild`, `AI::CultureAi`, `BehaviorTree`, `Unit`, `City`, reloads of everyone, `refusé`, `événements non distribués`, hashes that `verify` finds wrong, crash reports. Bits `31 sur 31` in all games.
- May differ: `Visibility::Instance` (`m_aExplicitLayers`, 4 to 7 archives) at the one check after each return.
- The second start has only the switch off and is the control: `AI::CityBuild` must appear there, else the first proves nothing about 40. `CultureAi` must stay 0 there too (45 has no switch).
- Neither start says anything about 32, 35 and 37, nor about 36, which needs `do=draws@82`.

## 28 December: `oz-all` played, 3 players, 40 turns, with the Mac switch on and off

Both ended with `ok`. Client b restarted on turn 90, and left over the main menu and came back on turn 103 (works with 3 players).

| | 1228-104602, `macos_essai=on` | 1228-105449, control |
|---|---|---|
| Bits | 31 of 31 in all games | none |
| Desyncs, turns with other random numbers | 0, 0 of 39 | 0, 0 of 39 |
| `AI::CityBuild` | 0 | 2 (turns 82, 90) |
| `AI::CultureAi`, `BehaviorTree`, `Unit`, `City` | 0 | 0 |
| `Player.m_aChopBehaviors` | 0 | 6 per client on turn 101 |
| `Visibility::Instance` at the return on 90 / 103 | 8 / 8 | 8 / 7 |
| Largest repair | 410,824 bytes | 410,824 bytes |
| Reloads of everyone, `refusé`, undelivered events, crash reports | 0 | 0 |
| Hashes checked by `verify` | **none, the cache was off** | 176,328, 0 wrong |
| Turn change, median | 3.63 s | 3.58 s |
| Return on 90 / 103 (turn change included) | 55.3 / 32.3 s | 53.8 / 32.2 s |

- The control did show `AI::CityBuild`, but only twice.
- `m_aChopBehaviors` is the known ban on clearing (`interdiction_recolte`, 2c5169f). Only the control's congress on turn 101 had that resolution (DEFORESTATION_TREATY, ban), so the switch did not prevent it. In none of the ten pull requests.
- `Visibility::Instance` was 8, one more than expected (4 to 7), and only at the check of the return.
- **New: 36 switches the hash cache off on the Mac.** `messages_retenus_mac.rs` replaces the test at 0x848bec, `executions_mac.rs` then finds another fingerprint for the function 0x848ba0 and installs nothing: `le cache des contrôles de synchro reste coupé`. Also in 1228-092351 and -094150 (36 on), not in the runs with 34 or 40 only. Both check the whole function, so another order alone does not help. Costs time at the host's check, not correctness. The comment on 36 said it needs no change: correction in `upload/comment-oz-36-followup.md`, not posted.
- The wait for listeners took 57 to 98 ms on average with 3 games on one Mac, up to 2.0 s; one game gave up twice after 2000 ms. The median turn change did not suffer.

## 28 December, evening: `all-fixes`

| | 1228-163816, build `all-fixes` | 1228-164357, `all-fixes-2` (hash cache beside #36) |
|---|---|---|
| Scenario, 3 players, `cong3_t81`, 11 turns | restart on 85, rejoin on 89 | extra random draws from 82, restart on 85 |
| Turns with other random numbers | 0 of 11 | 0 of 11 |
| Archives repaired | 8 and 9, only at the checks after a return | 8, same |
| Which | `Visibility::Instance`, all 17 | `Visibility::Instance`, all 8 |
| Hash cache, `verify` | off, clash with #36 | 44775 checked, 0 differed, 11 checks |

## 28 December, 18:30: acceptance match, everything in one build, BGE's repair off

1228-182341: `all-fixes-3-diag` (0953568), 3 players, turns 81 to 120, b restarted on 90, left and joined again on 103. `macos_essai=on, reparation_synchro=off, cache_synchro=verify, background_saves=on, event_limit=350`.

- Random numbers equal on 39 of 39 turns. `ok`.
- Archives that differ: `Visibility::Instance`, 8 at the check after the return on 90 and 7 on 103, only on b, repaired by the game's own check (410 and 360 KB). The other 78 of 80 checks found nothing.
- Hash cache: 174,696 checked, 0 differed.
- **`reparation_synchro=off` turns off only BGE's stronger repair (`sync repair: …`). The game's own repair always runs** (`sync notes: … archives repaired`). A 0 still counts: each check counts what differs before it repairs.
- Not in it: a ban on clearing (the congress did not pass one), real trades, wars between humans, other leaders and maps, a PC.


## 28 December, 18:41: second scenario, a returning player gets a wrong address

1228-184116: `cong_calm_t81`, seed 21, `all-fixes-3-diag`, same settings as the acceptance match, `do=conquer@84+trade@86+reboot@92`.

- Turns 81 to 92: random numbers equal on 10 of 10 turns, 22 checks without a difference, an AI's conquest of a city-state and a trade included (the trade fix had nothing to do: the AI knew all cities).
- **Failed at the return on 92.** b restarted, reached the host (`JoinRoomComplete: Success`), and the host told it player 2's address with port 62066. That is b's own port; player 2 is at 62086, as in all other matches. b waited for that connection for good. Host log: nothing unusual.
- First time in dozens of returns. Not known: whether the game, BGE or our port offsets are at fault. Ports differ only because all games run on one Mac; between machines all use 62056 and the IP address would have to be mixed up in the same way.
- Repeated once, 1228-185234: b came back normally (port 62086), `ok` to turn 101, random numbers equal on 19 of 19 turns, hash cache 66,943 checked, 0 differed. So the wrong address is rare. 38 of 40 checks without a difference.
- **New at the check after the return on 92:** `BehaviorTree 2-63-12976131` missing on b, `AI::BehaviorTree::Manager 2-62-0` and `Unit 2-1-1769472` different, besides `Visibility::Instance` (9, and again 9 at the next check: with BGE's repair off the game's own does not settle it at once). Repaired by the game. Being looked into.

## 28 December, 19:05: the tree missing after a return in the middle of a turn (1228-185234)

- **One event, not three.** On b the tree "Seek Civic Boost CIVIC_GUILDS, Build Trigger Building" of player 2 ended, on the host it went on. So b has no `BehaviorTree 2-63-12976131`, its entry is gone from `m_blackboard` (`2-62-0`), and the builder has no `m_aiController` (`Unit 2-1-1769472`: b 4294967295, host 13107205).
- The tree was in the save: it runs since 86, the snapshot was written at 18:56:31 on 92, b had loaded at 18:56:47. Player 2's trees ran at the end of his turn, 18:56:52. First evaluation on b: all rows of `AI_Behavior_Trees.csv` equal except `Move Unit`: host and d `RUNNING, Moving unit to 38 12`, b `FAILURE`.
- **Cause (read in the code, fits the logs):** `Move Unit` asks the AI's unit planning (`AI::Planning::Manager`) which tiles the unit can reach. That list is made when a player's turn starts (`DoTurnActivate`, arm64 `0xbf566c`) and emptied when it ends (`0xbf5924`). The save holds only a version and the player's id (`0xbf2af4`, read `0xbf2b54`), so after a load in the middle of a turn the list is empty until the next turn starts; `unit+0xbc8` is 0 and `Move Unit` (`0x674dc`) fails. `AI_Planning.csv`, turn 92: a and d 204 rows, b none; the builder's row on a has 38:12.
- **The game's own fault as far as read**, none of our or #34's code is in that path; not proven with a run without BGE. **Not A3** (that one: barbarians, tree present, same text, other hash).
- Needs a tree with `Move Unit` that runs after the load in the same turn. Here a human sits in an AI's seat, and the AI's old trees go on at the end of his turn. In about 45 other runs no tree ran in the turn of the load.
- **Proposal, not built:** after a load, call the game's `DoTurnActivate` once for each player whose turn is active. Open before that: units that moved between turn start and save (the running host has the reach from the turn's start, b would compute it from now), whether the planning draws random numbers, addresses for x86_64 and Windows. All machines need the same behaviour, so it would be a POL fix. The game's repair settles the difference within a turn, so low priority.
- **Reproduced at another turn, 1228-190341** (same command, return on 88): the same tree fails on b at `Move Unit` in the turn of the load, `BehaviorTree 2-63-12976131` missing at the next check. `AI_Planning.csv`, turn 88: a and d 198 rows, b none; turn 89: 207 on all three. After the game's repair the tree's rows are equal again on 89. Random numbers equal on 8 of 8 turns. Quick reproducer: `do=conquer@84+trade@86+reboot@88`.
- Windows names for a fix: `AI::Planning::Manager::DoTurnActivate(ControlPriority, bool)` and `DoTurnDeactivate(ControlPriority)`; the first argument has to equal the manager's `+0xb8`, else the call does nothing.


## 30 December: two Windows fixes on the Mac host

**Joining player with fewer bit fixes** (`mac-lower-bits`; `wip/bits.sh`; 3 players, `cong3_t81`, b back at 82 with `MAC_SANS_ESSAI = 0`)
- `main-cfcf793`: 14 lines differ at 83, reloads of everyone at the end of 84, 85, 86 (79, 96, 74 archives, 0.9 MB each).
- `bits-fix`: first check "no reload of everyone now (state 6)", the next one starts it at 83; bits 0 on all three, 84 to 87 without a difference. 83 differs in both.

**Check left over from the last match** (`mac-old-checks`; `wip/old_check.py`, measuring build `wip/old_check_measure.patch`)
- Order at a turn end, from `net_message_debug.log`: all ended, "Turn Phase: End of Game Turn", each machine `StartGameSyncCheck()`, client sends its check, host compares, `GameSyncComplete`, only then the turns of the AIs. So the check waits only while the host has not started its own: milliseconds here.
- Freezing the host with SIGSTOP never hit it (b sends nothing before the host has confirmed the turn end; after that the host is as fast). What works: the host starts its comparison 2 s late (patch), and a leaves 1 s after the turn end with `Network.LeaveGame()`.
- **The second match must be another one.** From the same save with the same moves the old check fits and shows 0 repairs.
- Next match from `mp_calm_t51`: without 888 archives, 7,670,201 bytes, then a crash of b (SIGSEGV, GameCore+0x6a898, turn of the barbarians). With: check dropped, 3 turns without a repair, random numbers equal.
- `StagingRoom.lua` loads once per return to the menu, not at a load inside a match: seen in all runs.


## 30 December, evening: BGE #60 (OzrielTheLost, all missing sync parts for the Mac) on a Mac for the first time

Head 8c6ea33 on main b8b5048, builds `pr60`, `pr60-none` (`MAC_SANS_ESSAI = 0`), `pr60-m` (host compares 2 s late). M4 Pro, arm64, 3 players and 3 AIs, `cong3_t81`, seed 33, BBG with #690. All modules install, 244 and 296 unit tests pass, no crash.

| run | what | result |
|---|---|---|
| 1230-225047-congress | trade, b restarts | ok, random numbers equal. A check without a difference: 57 bytes instead of about 107,000. The repair of `Visibility::Instance` after the restart: 8,961 instead of 359,638 |
| 1230-225356-congress | a unit only on the host (82), one only on b (83), damage (84), favor (85) | ok, **no reload**, unit and modifiers created and removed in place. `all-fixes-9` in the same match (1230-225640-congress): 2 reloads of everyone |
| 1230-225948-congress | a city only on the host (82), one only on b (84) | no reload, city, district, AI and loyalty created and removed. **Fault, see below.** `all-fixes-9` (1230-230239-congress): 2 reloads, nothing differs after them |
| 1230-230543-congress | b returns with fewer bit fixes | as our #65: one reload at 83, then equal |
| 1230-231253-play | leftover check, next match from another save | as our #66: dropped, 3 turns equal |

**Fault: a city created in place does not know that it lies on the coast** (1230-230919-congress). City of player 1 at 30,3, made on the host only. From the repair on, on both clients: `IsCoastalLand()` true, but `CanProduce(UNIT_GALLEY)` false; on the host true. So its owner cannot build ships there. The check shows it as `AI::CityBuild` differing at **every** check until the end (75 KB each time): `m_unitEvaluations` of the new city, only UNIT_GALLEY (-9999, host 3 to 11), and `m_districtEvaluations` of the city 131073, only entry 1192 (228, host 193; district 4 = harbor if the table is by plot). A full load repairs it. Whether Windows has it: not known. Not looked for: the function the load calls for this.

Not a fault, as far as seen: the client has rows the host lacks at the first check (29, exactly the loyalties) and at turn 86 (1, both runs), with 0 repairs. Probably the host adds loyalties only once a client reports them.

Not run: Intel, Mac and PC in one match, network cut during a sketch, the settings switched off, AI operations and trees on one side only.

## 2026-12-31, 00:20 The barbarian tree that never becomes equal: cause found (A3)

Runs `y2`, `vars1` (cong3_t121, seed 42, reboot of b at 126). One `BehaviorTree` of player 63 differs at every check after a return.
- **It is `m_trigger`, not `m_definitions`.** The game names the wrong variable. `wip/dump_vars.patch` writes the bytes of each variable of chosen objects (`$HOME/dumpkeys`, keys in hex): only variable 16 differs. So the notes of 26 December about links and table lengths are wrong.
- The trigger (`GameModifierAnalysis`) holds raw pointers: `+0x78` city, `+0x80` player, `+0x88` plot, `+0x90` unit. Writing (Mac arm64 `0x6b7820`) reads owner and number from the unit; reading (`0x6b8594`) looks the unit up and sets none if it is gone.
- By reading: once the barbarian unit that started the raid has died, a running game still points at it (freed memory), a loaded game has none. A repair cannot help, the client finds no unit. Two running games agree, so it shows only after a load.
- Same on Windows by the names in the map (`operator<<`/`operator>>` of `GameModifierAnalysis`, `GameEffects.obj`).
- Proposal: when a unit is removed, or before the trigger is written, set the pointer to none if the unit is no longer in the game. On all machines, both systems. Not written yet.

## 2026-12-31, 00:45 BGE #67 opened: #60 plus coastal cities, what was run

Build `sync1` (= `mac-sync-parts` 5952877) unless named otherwise; seeds 33 to 45; BBG #690.
- `y1` (cong3_t81 to 101), `y2` (cong3_t121 to 136): random numbers equal on every turn, no reload of everyone. Differences only at a return, see goal 6.
- `resend1`, `resend3` (`wip/resend_all.patch`, file `resend` in the HOME of game a with the checks, e.g. `3,5`): the host sends every object again. Equal at the next check, except the tree of the entry above. In the game's names the difference always reads `m_definitions`: the first variable, not the right one.
- `force1` (extra_a, extra_b, hurt, reboot): each repaired in one check, no reload. `off1`: all new settings off, 5 turns, nothing differs.
- Windows machine: 220 and 303 unit tests pass against 1.0.12.74, `check_hooks` OK. Machine stopped again.
- **Small waste, not a fault:** the host compares its digest before `loyaute` copies the two derived fields, so a changed loyalty costs one more exchange (4.6 KB) and then agrees. By reading the same on Windows.
- **Names of the Windows game:** the Mac game ships `DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll` **and its `.map`** with the names of all functions (also Expansion1). The map is of a slightly other build: addresses are off by up to some hundred bytes or more, the order inside an object file holds. The dll is older than 1.0.12.72.
- Rosetta is not installed on this Mac, so the Intel half cannot run here.

## 2026-12-31, 02:00 Prototype `load-equal`: nothing differs after a return; and an AI blocked by a notification on one machine

**Prototype** (branch `load-equal` on top of `mac-sync-parts`, builds `equal1`, `equal2`; Apple silicon only, no pull request yet, the idea goes to the user first). Two causes from the entries above:
- `carte_memorisee_mac.rs`: the pass after a load writes routes into the memory of players who never learned of them; that is undone once the display has read them. And the layer shared by all forgets an improvement or route when it disappears from the map (the game only ever adds there, and a loaded game builds the layer from the map).
- `declencheur_mac.rs`: before a raid trigger is written, a unit that is no longer in the game becomes none.
- Missing: Windows (addresses for 1.0.12.54, .58/.72, .74) and Intel. All machines of a match must have it. On Intel the installer returns an error today, which would switch off all POL fixes: solve that before any pull request.

| run | what | result |
|---|---|---|
| `q2` (121 to 136, seed 42, as `y2`) | trade, reboot of b | **30 checks, 0 repairs** (`y2` with #67: 10 repairs), random numbers equal |
| `q7` (81 to 101, seed 41) | trade, conquest, rejoin at 92, reboot at 97 | **40 checks, 0 repairs**, random numbers equal on all 19 turns |
| `q4` (81 to 96, seed 52) | 2 trades, conquest, reboot, rejoin | 30 checks, 1 repair: `AI::Diplomatic`, see below; random numbers equal |
| `q3` (121 to 133, seed 51) | conquest, reboot, trade, rejoin | 24 checks, 2 repairs: the same; random numbers equal |

**(Solved 03:20: caused by our script, no fault for players.)** **`AI::Diplomatic`: an AI is blocked towards one player on that player's machine only.** Not from loading (`q5`, `dip1`: no return, build `sync1`, so #67 as it is has it too).
- What differs: `DesiredActions` of the AI towards the player and back, in `m_diplomaticStates`: some actions on the host, none on the trader's machine, at **every** check afterwards. The repair arrives, but the game empties the list again on the next turn.
- Why: `Player::Diplomacy::IsDiplomaticActionValid` (arm64 `0x921238`) says no to every action of that AI except the two that open a talk, since `HasPendingNotificationForAction` (`0x922be0`, `0x922c8c`) finds a `NOTIFICATION_DIPLOMACY_SESSION` of that AI about `MAKE_DEAL`. The check runs only when the AI asks (last argument 1), so Lua shows the action as valid everywhere.
- Trade talks and their notifications exist only on the machine of the player who trades.
- Proof: `dip7` (`do=trade_cut`) differs; the same match with `wip/pending_notification.patch`, which ignores the check, has 0 differences (`dip10`).
- When: the last question to the AI was EQUALIZE ("what would make this work?") and the AI ended the talk itself. `congress.py` did that by an error of its own (fixed: `do=trade` ends properly and nothing differs; `do=trade_cut` does it on purpose). It explains all repairs left in `q3`, `q4`, `q5`. **Not known: whether the real trade screen can leave such a notification.** Test that by hand before any fix.
- Risk by reading: until the notification is gone that AI can do nothing towards the player on one machine. In 3 turns nothing else differed and the random numbers stayed equal.
- Idea for a fix: in a multiplayer match the AI does not count notifications that only one machine has. Other notifications of that kind are on every machine (`3>1 action 0` in `dip10`), those must keep counting. Same function on Windows.

## 2026-12-31, 02:25 `all-fixes` has #67; everything together reaches 0 repairs

- `all-fixes`: our two older Mac ports (#65, #66) taken out again, then `mac-sync-parts` merged, no conflict. 310 and 245 tests pass, Windows and Intel compile. Build `all-fixes-10`.

| run | build | what | result |
|---|---|---|---|
| `n1` (new match, 1 to 32, seed 61) | `sync1` = #67 | trade 14, rejoin 20, reboot 26 | 62 checks, 2 repairs (`Visibility`, at the returns), random numbers equal |
| `w1` (121 to 134, seed 62) | `equal2` = #67 + `load-equal` | `ban` 123 | 26 checks, repairs only at 123: `m_aChopBehaviors` of all players |
| `w2` (same) | `all-fixes-10` = #67 + `woods-ban` | `ban` 123, trade 125, reboot 128 | 26 checks, 6 with repairs: only `Visibility` and the raid tree after the return |
| `w3` (same as `w2`) | `zero1` = `all-fixes` + `load-equal` | same | **26 checks, 0 repairs** |

So Mac to Mac needs #67, `woods-ban` and `load-equal`. `zero1` is made by merging `load-equal` into `all-fixes` (no conflict); it is not in `all-fixes` itself as long as Windows and Intel lack their part.

## 2026-12-31, 03:00 Both missing fixes ready as branches; 132 checks, 0 repairs

- Branch `woods-ban-pr` (on `mac-sync-parts`): the ban fix alone, own POL bit 32, Apple silicon and Intel addresses. 
- Branch `load-equal` (on `woods-ban-pr`): the return fix now has its **own POL bit 64** (`POL_BIT_LOADED_GAME`). So it works only when every player has it, is off for everybody with a PC in the match, and a failed install refuses this bit instead of switching all POL fixes off. This solves the two problems noted at 02:00. The raid trigger has its Intel addresses (`0x6bf250`, `0x6cb190`), checked by a test against the installed game file; never run on an Intel Mac.
- 247 and 297 tests pass, Windows and Intel compile. Not tried: a match where one player lacks bit 64 (same way as bit 32, tried on 30 December).

| run (build `prs1`) | what | checks | repairs |
|---|---|---|---|
| `z1`, 81 to 101, seed 71 | trade, ban, conquest, rejoin, reboot | 40 | 0 |
| `z2`, 121 to 136, seed 72 | ban, trade, reboot, rejoin | 30 | 0 |
| `z3`, new match, 1 to 32, seed 61 (as `n1`) | trade, rejoin, reboot | 62 | 0 |

- **Windows part, for later:** with a PC in the match both faults remain until it exists. Names in the map of the shipped dll: writer of the trigger `operator<<(OStream, GameModifierAnalysis)` 1804639a0, reader 180462dc0 (`GameEffects.obj`); remembered route `SetRevealedRouteType` 18033b1a0, `GetRevealedRouteType` 1803388a0 (`Player_Visibility_Manager.obj`); `SetRouteType` 18033e370 (`Route_Builder.obj`). Map of an older build: find them again in the 1.0.12.74 files. Function of the ban on clearing: not found by name.

## 2026-12-31, 03:20 The AI blocked after a trade: our script, not the game

- `congress.py` `do=trade` opened talks with **all** AIs at once. The game's trade screen holds one (`ms_ActiveSessionID` in `DiplomacyActionView.lua`). The answers of the second AI then became a waiting notification, which blocks that AI on the trader's machine.
- `t1` (`do=trade_one`, new: one AI after the other, same questions, last one EQUALIZE; same save and seed as `dip7`; build `prs1`): the talk keeps its number, the AI answers each question, 20 checks, **0 repairs**.
- So no fix and no pull request for it. `wip/pending_notification.patch` stays as a tool only. Use `trade_one` for matches from now on.
- By reading only: a turn timer that runs out while the trade screen is open; the screen then rejects and closes the talk itself.
- Real votes: every match from `cong3_t81` and `cong3_t121` starts with one, all three players vote differently. So they were in `z1`, `z2`, `w3`, `q7`, all without a repair.

## 2026-12-31 #67 reviewed, #65 and #66 closed, two drafts in the fork

- #67 keeps both commits of OzrielTheLost unchanged (same hashes and author), ours is one commit on top. No force push was needed.
- #65 and #66 closed on the main repository, each with a comment that #67 contains the part.
- Whole change of #67 read twice: no important issues. Not covered by reading or matches: Intel Mac in the game, Mac and PC in one match, a match where one player lacks a new bit.
- Drafts in the user's fork: 10 (`woods-ban-pr`, base `mac-sync-parts`) and 11 (`loaded-game-pr`, base `woods-ban-pr`; same content as `load-equal`, 96821d7, in one commit).
- Later that day: both opened on the main repository as #68 (`mac-clearing-ban`) and #69 (`mac-rejoin-same-state`), every name we added in English, drafts closed. 247 and 297 unit tests pass, Intel and Windows compile, build `english1` loads `late_t136` offline and installs all fixes. Compiled code as before except for a few instructions. Setting renamed: `interdiction_recolte=off` is now `clearing_ban=off`. Next multiplayer run: build `english1`.
