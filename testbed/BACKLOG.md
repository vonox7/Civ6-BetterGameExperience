# Backlog

Goals: no desync, stuck turn or crash in multiplayer; turn rollover 10 times faster, above all late in the
game, with and without AI players. Fixes may go into BGE, BBG, or the game through BGE. Pull requests go to the
`fork` remote first.

## Sync

1. **Desync from `TerrainBuilder`'s random numbers** (seen in real matches at turns 60 to 65). BBG places barbarian camps with
   `TerrainBuilder.GetRandomNumber`, whose seed is only set when a map is generated. On macOS GameCore is never
   unloaded, so a player who restarted Civ and one who did not draw different numbers. On Windows
   `startup_proxy/src/chargeur.rs` (`fresh_gamecore`) avoids it. To do: reproduce here (load a multiplayer save
   with one game restarted and the other not), then fix in BGE.
2. Stuck turn at turn 59 of a real match: logs in `~/Library/Application Support/BetterGameExperience/stuck-turn-59`.
3. Long matches (50+ turns) with `play`, several seeds; then with reloads, a player leaving and coming back.

## Crashes

1. **SIGSEGV/SIGBUS on the GameCore thread at turn 109 of `bench multi_t107 5`**, in about one run of three, always with the same
   stack: a call through a wrong vtable at `GameCore_XP2+0x3dba6c`. First seen in `testbed/runs/crash-160927-turn109`,
   again in `1226-162512-bench-multi_t107`. Unknown: BGE's fault or the game's.
2. SIGBUS on WinMain while quitting a game (`Civ6_Exe_Child-2026-12-26-162515.ips`), `GameCore_XP2+0x43d118`.
3. Pure virtual call on a TBB thread (`Civ6_Exe_Child-2026-12-26-112532.ips`), from a real game.

## Performance

Baseline, BGE 0.17.0, M4 Pro, `bench multi_t107 5` (17 players, 83 cities, 433 units): 5.6 s a turn.

1. Profile whole turns. First look: GameCore works 70 % of the time and waits for the exe 30 %; the workers of
   TBB spend about 20 % of theirs in `swtch_pri`, giving up the CPU.
2. Saves of turns 100 to 250 from `grow` (AIs only): `bench` on them, and `resume` + `play` for the middle and the end
   of a multiplayer match. Not proven yet: autoplay in a network game, and b taking over an AI's seat when it joins.
3. Times with network players: the rollover `play` reports.

## Harness

1. The bot leaves governors, policies, religion, trade, envoys and diplomacy alone.
2. A player who leaves and rejoins while the other plays on (`resume` brings both back from a save).
3. x86_64 (Rosetta) is not covered by the FireTuner patches.
4. Loop time. The boot takes 20 s and more: about 8 s load every graphics library (`ArtDefManager` "IssueAllLoads", exe `0x1017886e4`, one
   worker does most of it while the main thread sleeps), about 10 s more until the menu, not looked into. Would also help players.
5. The queue is the bottleneck: only speed runs need the machine to themselves. Let desync and crash runs overlap.
