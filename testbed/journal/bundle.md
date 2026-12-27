# Journal: city-states in one batch (`batch_city_states`)

Branch `testbed-bundle`, worktree `.worktrees/bundle`, build `bundle-1`. Mac arm64, Civ6 Aspyr 1.4.6. `gc` = GameCore_XP2, `exe` = Civ6_Exe_Child.
**SHOWN** = read in the code, or measured. **INFERRED** = follows from the reading, not seen in the game.

## Now (2026-12-27, 12:30)

Built (`proxy/src/batch_city_states_mac.rs`, off by default), unit tests pass. In the game: installed, one request computes all 9 city-states, the order of the players is unchanged.
First numbers: the city-states take 0.12 instead of 0.29 s a turn. **End states not compared yet**: the two finished runs differ in length (4 and 5 turns).

Running: `sp.sh s1 <save> <event_speed> 5 off on off on` for `ai_t49` and `late_t121`, `event_speed` 8, then 1 (16 runs, logs `perf/bundle_s1_*`). Each run is

    python3 testbed/tools/human_turns.py ai_t49 5 event_speed=8,background_saves=on,quick_updates=on,parallel_saves=off,turn_log=on,batch_city_states=on bundle-1 batch-on-e8

Next: the two-player runs (`mp_options.py` from `mp_calm_t76`, option on the host a only, then on b only or both, against off), 8 turns, then one of more than 20 turns.
Not verified: end states, late saves, `event_speed=1`, two players, how it looks.

## Runs, single player

From the game's own log (`tools/batch_times.py <run folders>`), ms a turn, means. "block" = computing of the city-states. States are only comparable between runs of the same save and the same number of turns.

| run | save | turns | event_speed | option | wait | city-states (block) | end state |
|---|---|---|---|---|---|---|---|
| 1227-120530 | ai_t49 | 4 | 8 | on | 736 | 117 (79) | ec157adfbc6b |
| 1227-122006 | ai_t49 | 5 | 8 | off | 900 | 294 (82) | 6f23dede1a3a |

## How it works

- SHOWN: the request `0xb186b9fb` may carry a number (key `0xef0eacf9`, read at gc `0x523acc`, 1 if missing; the exe never sends it). It becomes `Passes` of the message
  `GameUpdate` (`0x8475e4`: sender `+0x18`, passes `+0x1c`, initial `+0x20`).
- SHOWN: `GameUpdate::Execute` (gc `0x84761c`) calls the step of the turn (`0x42d2c0`: `Update` `0x642e9c`, then `0x487154` and `0x859a8`) `Passes` times. No condition ends
  the loop early. One step computes one player, ends its turn and activates the next. So N passes = N messages without what happens between them.
- The option raises `Passes` at the one call gc `0x523b28` to the number of city-states that follow each other in the game's order, counted before the first of them is computed.
- Free cities (62) are included only if the game's list `GetAliveMinorIDs` (manager `+0x1aa0`) holds them; barbarians (63), majors and humans never.

## Network games

- SHOWN (logs of 16 matches): only the host sends `GameUpdate`; the client gets it from the host and never sends one. So the option acts on the host alone; a client needs neither the
  option nor BGE, as `Passes` is in the message. On the client alone it does nothing.
- SHOWN: messages have one order for all. In 16 matches of the testbed every script operation was carried out at the same place on both machines, 0 exceptions.
- A batch cannot end early "as soon as something is visible": both machines must stop at the same step, and a machine without the option knows only the number.

## `EXECUTE_SCRIPT` between the players

- SHOWN: BBG's interface script (`bbg_uitogameplay.lua`) sends them as answer to an event (promotion, trade route, governor, plot yields), on **every** machine, so each comes once per machine.
- SHOWN: their place relative to the next player's computing is a matter of timing already: usually one player later (1059 of about 1090), else 2 to 5 later or at the free cities. Three replays of the
  same 8 turns differ at 3 to 4 of 98 operations, always the other machine's copy. All machines agree within a match.
- With a batch, the operation for a city-state comes after the whole batch: later than today, still in one order for all. The order among the messages is kept.
- SHOWN for BBG 7.5.1: of a city-state's own events only the promotion has a live handler: experience of the promoted unit is raised to the minimum of its level (`OnGameplayPromotionFixExp`). A different
  result needs that unit to gain experience from another city-state of the same batch. With `BBCC_SETTING_YIELD` = 1 (off by default) also the yields of a city's plot. Other mods: not known.
