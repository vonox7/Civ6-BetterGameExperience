# Journal: players see different World Congresses

## Now (2026-12-27, 12:35)

- **The symptom is reproduced, but only by a provoked desync** (131027, see 13:13): one random number too many on one machine in the turn before the congress, and the two players vote on
  different resolutions. Without that, 20 congresses were equal, whatever the players did. Which real cause draws that number is open.
- Tool: `tools/congress.py` (its head lists every option), with `congress.lua` (everything the congress answers, for every player id) and `vote.lua` (real votes).
  Saves just before a congress: `cong_calm_t81`, `_t101`, `cong_weak_t101` (2 seats), `cong3_t61`, `_t81`, `_t101`, `_t121` (3 seats: `seats=3`).
- The alarm of 122113 (turn 101) is false, see 12:35.
- **Lead being followed:** after b joined again during the open vote of turn 101 (run 120633), the game's own check reported the same effect on almost every turn until the end:
  `DynamicModifier -1-69-1192`, variable `m_Subjects` (to whom it applies), player 1. Next: which effect, `save=cong3_t101 seats=3 seed=11 go=1 modifiers=1 do=during@101` until 105.
- Then, in this order, all with `go=1`: `save=cong_calm_t100 do=rng@101` (b alone draws a random number too many: does another desync change the congress, does the
  game repair it?), `do=rng@100`, `save=cong_calm_t81 cfg_later=macos_pol=off do=restart@81+back_a@101` (b comes back without the fixes of BGE that need all players),
  `do=favor@101`, `save=cong3_t81 seats=3 do=conquer@83` (special session), `do=terrain@100`, `blind=1`.
- The measuring lock is shared with other series: each run waits 1 to 15 minutes for it.

## What a player sees anyway, without any bug

- **The targets of resolutions about a player differ from seat to seat by design**: `WC_Validate_*` in the game's `WorldCongress.lua` only offers the civilizations that
  this player has met, so on turn 81 seat 0 could choose from 2 and seat 1 from 3 for the same `WC_RES_DIPLOVICTORY`. Resolutions, results and votes are the same.
- The vote travels as a **number in the voter's own list**. Every machine looks it up in its own copy of that list: a list that differs turns a vote into another target.

## Read, candidates for a real difference

1. `cachedLuxuryResources`: the game keeps the list of luxuries from the first call of each Lua state. Who has reloaded may have another one. BGE
   recalculates it for every session, only when all players have BGE of the same version (POL).
2. "Back to the vote" of BGE (POL): a player takes the end of the turn back while the last other one ends it. The game itself forbids that during the congress.
3. A machine that reaches the congress later than the vote of another one arrives.

## Runs

2 seats, 4 AI, Prince for all, `mp_calm_t76`, BBG 7.5.1 with #690, baseline-1, Online, unless said otherwise.

| run (1227-) | what | result |
|---|---|---|
| 110015-congress | turn 76 to 104, congresses on 81 and 101, real votes | equal on both: resolutions, targets, votes, results |
| 111148-congress | same, 81 to 87. `back@81`: b voted, took its turn back, voted again. a eliminated by cheat on 83 | equal |
| 111445-congress | 81 to 103, a loses its units every turn, b votes 15 s after a on 81 and 101. `early-ai-1`, event_speed on a only | votes and results equal; harness error on 103 |
| 112021-congress | turn 101, `race_a`: b takes its turn back while a, hanging, ends its own | both agree that b votes again; then harness error |
| 112323-congress | turn 101, `race_b`: b hangs while a ends the vote, b's wish to take back comes too late | equal, the game goes on; false alarm on 103 |
| 112922-congress | turn 101, `slow_b`: a votes while b hangs and has not reached the congress | equal; false alarm on 103 |
| 114135-congress | new match, **3 seats (a, b, d) on Settler, 3 AI on Prince**, Small map, turn 1 to 124: congresses on 61 (b votes 15 s late), 81 (`back`), 101 (`race_a`), 121 (`slow_a`) | equal in all three games every turn |
| 120633-congress | `cong3_t81` (saved just before a congress) resumed, 3 seats, 150 favor for each, 1 to 4 votes: `rejoin@81` (b back just before the vote), `during@101` (b leaves in the open vote and joins again), `edge@121` (b asks to end its turn at every event, 27 times) | equal; each vote reached the target that was chosen |
| 122113-congress | `cong_calm_t81`, seed 12: b votes only after its game was restarted on turn 81 | congress equal; alarm on turn 101, a was behind, see 12:35 |
| 123005-congress | `cong_calm_t81`, seed 13, `edge@81`, `slow_a@101` | equal |
| 123729-congress | as 122113, same seed: `restart@81`, `leave@101` (b is away during the congress and comes back on 102) | equal |
| 124733-congress | control without the restart: `leave@101` | equal |
| 130310-congress | `cong3_t101`, 3 seats, `during@101`, all effects (about 2600) compared until 105 | equal |
| 131027-congress | `cong_calm_t100`, `rng@101` | **other resolutions on b**, equal again on 102 |
| 132237-congress | the same one turn earlier, `rng@100` | equal: the check at the turn change put b right before the congress |

- A third client joins without trouble; about 4 s a turn, comparisons included. The first congress was on turn 61, then every 20 turns.
- While the host hangs, the vote and the end of the turn of b do not take effect in b's own game either (`slow_a`, turn 121: b still active): the host decides.

## 13:55 A real cause: the camp bug of BBG (installed 7.5.1, without #690)

1227-134559, `CIV_BBG=none`, `congress.py 104 save=cong_calm_t81 seed=18 go=1 do=camps@82+camps@83+camps@84+reboot@90+camps@100`: camps are cleared (by cheat, as players do by hand), BBG adds
new ones, b's game is restarted on turn 90 as after a crash. Nothing is drawn or changed on one machine only.

- `TerrainBuilder.GetRandomNumber`, which shuffles the tiles for a new camp, is not synchronized: b's restarted game puts the camp elsewhere. Desyncs of the state on 7 of 13 turns.
- `tools/rand_turns.py <run> 90`: on 4 of these 13 turns (93, 95, 97, 103) the synchronized numbers differed too, because the barbarians act differently. A congress on
  such a turn draws from different numbers, as in 131027. On turn 101 itself they were still the same, and **the congress was equal in this run**. So the chain is shown link by link, not yet in one piece.
- 133517, the first try: equal. Both games had just been started, so their unsynchronized numbers stood at the same place.
- Next: `rN3`, the same with #690 (should be clean), then `rN4`/`rN5` with camps cleared on 96 to 100, for the numbers to differ on 101.

## 13:13 One random number too many, and the players see different congresses

`python3 -u testbed/tools/congress.py 104 save=cong_calm_t100 seed=18 go=1 do=rng@101` (1227-131027, 2 seats, 4 AI, baseline-1, BBG 7.5.1 with #690). At the start of turn 101 b alone calls
`Game.GetRandNum(100)` once, in the same turn the congress opens:

| | a (host) | b |
|---|---|---|
| resolutions | Migration Treaty, World Ideology, Diplomatic Victory | World Ideology, **Border Control**, Diplomatic Victory |
| before the vote | favor and votes of the AIs differ too (769 lines) | |
| turn 102 | results equal: b's game was silently put right to those of the host | b's vote on Border Control counted nowhere |

- So the resolutions are drawn from the game's synchronized random numbers when the congress opens, and the game compares the machines too late, after the vote.
- **The window is that one turn.** The same number too many on turn 100 (132237) changes nothing: the check at the change to turn 101 repairs it (27 archives in 131027, on turn 102,
  among them `WorldCongress`, `Player::Congress`, `City`, `DynamicModifier`).
- RandCalls.csv names the draws: `World Congress Resolutions` and `Random congress resolution target` are the last ones of the turn.
- No desync of the state was reported on turns 102 to 104: afterwards nothing shows it but the screens the players saw.

## 12:35 The alarm of 1227-122113 (turn 101, 22 lines): one game was behind, no desync

- From b's restart on turn 81 up to turn 101 the logs of both games hold the same lines: 1953 of RandCalls, CombatLog 249, AI_Tactical 2146, UnitOperations (146 on turn 101), City_BuildQueue
  481, scores, Player_Stats, AI_Planning. In three AI logs a **ends earlier** (AI_Behavior_Trees 61625 lines, b 61712 on top of the same ones): b was a city-state further.
- The 22 lines fit: the units of player 3 still have all their moves on a and have moved on b. Turn 100 was equal.
- A game e (`grow` of another series) was open beside it. The comparison asked twice, 3 s apart. It now asks for up to 20 s and says so when a game was behind.
- Repeated with the same seed (123729): no desync, clean to turn 103. The control without the restart: the same. In both one game was behind at the start of most turns
  (13 and 16 times), always equal after 3 s. So being behind has nothing to do with the restart.
- The game's own check found something once, just after b was back (12:23:20): two archives `AI::CultureAi` with another hash, "No desynced AutoVariables found". All later
  checks found 0. Not looked into; nobody has checked whether it also happens without BGE.

## 11:30 The alarm of turn 97 (1227-105122) is false

- An eliminated player's game shows a harvested resource in its **interface** (`InGame`) for one turn longer. Its rules (`GameCore_Tuner`) are right.
- `mp_calm_t76` replayed with the same options did not raise it (1227-110821): a survived there. So a was made to die: `weak_a@all` takes its units, neighbours took its city on
  turn 102. Then 4 of 4 runs raised it on turn 103, always tile 58,24: a builder of player 3 harvested cattle there. Interface of a: cattle; interface of b, rules of a and b: none.
- Not only for eliminated players: 120633 showed the same on turn 101 for tile 28,15, all seats alive, after b had rejoined.
- Not BGE's options: 112922 is baseline-1 without `event_speed`. Turn 104: equal again everywhere (112613, 112922). RandCalls, CombatLog, scores, build queues equal, no delta archives.
- In 112323 the rules of a still said cattle when asked. Not explained; that run ended there. `civ.compare` now asks the rules when only tiles differ, for up to 12 s,
  and reports a desync if they still differ.
- Seen on this tile only. The tile of 105122 itself was not kept, so that it was the same thing is concluded, not seen.
