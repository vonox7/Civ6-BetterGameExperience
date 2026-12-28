# Journal: city-states in one batch (`batch_city_states`)

Branch `testbed-bundle`, worktree `.worktrees/bundle`, build `bundle-1`. Mac arm64, Civ6 Aspyr 1.4.6. `gc` = GameCore_XP2, `exe` = Civ6_Exe_Child.
**SHOWN** = read in the code, or measured. **INFERRED** = follows from the reading, not seen in the game.

## Now (2026-12-27, evening)

Built (`proxy/src/batch_city_states_mac.rs`, commit `203de76` and before, off by default), unit tests pass. Single player is measured: **0.12 to 0.19 s a turn less with 9 city-states, end states identical** in all
16 runs. **Never run with two players.** Steam is signed in again since 18:12; this test comes after the congress and the saves of the 10-AI game.

**Recommendation:** keep it as a test option, for matches between humans with city-states; decide after the one test below. In single player with AIs it is 2 to 5 % of a late turn: not worth a pull request for that alone.

### The one test that settles it

Two players, option on the host only (that is how it would be used: the client just gets the message), 24 turns, no speed-up of the animations:

    CIV_RESUME=mp_calm_t76 python3 testbed/tools/mp_options.py 24 \
      event_speed=1,background_saves=off,parallel_saves=off,quick_updates=off,turn_log=on,batch_city_states=on \
      event_speed=1,background_saves=off,parallel_saves=off,quick_updates=off,turn_log=on bundle-1 1200

- Pass: no desync in 24 turns (`play` compares both games every turn), and `turn_log` of **both** a and b shows the city-states back to back. Any difference: stop, keep the run, repeat once with the option off.
  Known: the `mp_calm` match raised an alarm at turn 97 without this option (1227-105122, checksum of the tiles only, after a seat was eliminated). Only a difference before that turn, or of another kind, points here.
- Time: `tools/batch_times.py <run>`, turns 77 to 83, against 1227-105704 (option off, same settings, build `early-ai-1`): wait 1.67 s, city-states 0.53 s, 0.21 s of it computing.
  INFERRED: up to about 0.3 s of 1.67 s less. Worth a pull request if it is 0.2 s or more; else drop.

## Runs, single player (build `bundle-1`, 5 turns, option off/on alternating, `quick_updates` and `background_saves` on in all)

From the game's own log (`tools/batch_times.py <run folders>`), ms a turn, means; late_t121 without turn 122 (World Congress), so 4 turns. "city-states" = start of the first to start of the player behind them,
animations included; "computing" = the part of it in Game Core.

| save, event_speed | runs off / on (1227-) | wait off | wait on | less | city-states off | on | computing |
|---|---|---|---|---|---|---|---|
| ai_t49, 8 | 122006, 123524 / 122859, 124352 | 900, 892 | 735, 713 | 172 | 294, 300 | 122, 118 | 81 |
| ai_t49, 1 | 132548, 135440 / 133759, 141436 | 1126, 1117 | 942, 923 | 189 | 303, 305 | 122, 119 | 82 |
| late_t121, 8 | 125306, 130723 / 130008, 131420 | 3522, 3507 | 3348, 3327 | 177 | 1080, 1078 | 904, 905 | 360 |
| late_t121, 1 | 142922, 144731 / 144038, 145829 | 6309, 6349 | 6198, 6217 | 122 | 2372, 2395 | 2205, 2218 | 362 |

- End state: ai_t49 `6f23dede1a3a` in 8 of 8, late_t121 `b539e5bc475a` in 8 of 8. `c.state` is byte-identical, nothing differs. RandCalls, CombatLog and Player_Stats are identical too.
  In ai_t49 seven logs of the AI differ between runs, for example the value of one wonder on turn 53 (451 or 453). Not from the option: both versions come once with it and once without at each speed.
- The trial 1227-120530 (4 turns, on) ended in `ec157adfbc6b`; there is no run of 4 turns without the option to compare.
- The saving is nearly fixed, about 0.02 s for each city-state: the pauses between them. **Animations are not shortened**: they are held back and played after the batch, one after the other as before. On late_t121
  at normal speed 1.8 s of the 2.2 s are animations, so there the batch hardly shows.
- `quick_updates` was on in all runs and already saves a frame per player. Without it the gain may be larger: not measured.

## Not verified

Two players at all; more city-states than 9; without `quick_updates` in single player; how it looks (all moves of the city-states come after they are all computed); a city-state promoted or killed within a
batch; other mods than BBG with scripts that answer events; Windows and x86_64 (the message has the same field, no hook there). If two city-states die within one batch, the last passes compute the
players behind them (free cities, barbarians) in the same order: INFERRED harmless, not seen.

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
