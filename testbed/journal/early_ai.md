# Journal: AI turns during the player's own turn (reading only)

## Now (2026-12-27): tried in the game twice, stuck twice, on hold

- Limit agreed beforehand: one small hook, no more built around it if that is not enough. **On hold for that reason.** Code: branch `testbed-early-ai` (`e26063e`), build `early-ai-1`,
  `early_ai=on`, off by default. `turn_log=on` works by itself and is useful: it gives the wait from the game's own log, without the tuner's 0.33 s.
- **The chain itself works:** on `late_t136` three AIs played during the human's turn, one after the other, within 1.4 to 1.7 s, start work once each.
- **It stops at player 3**, who opens a talk with the human (DIPLOMATIC_KUDO). The same talk comes with `early_ai=off` and does no harm there. In the second run the script closed the
  open talk, and the chain still did not go on. After that the turn cannot be ended ("Make Dedication" is shown as the blocker; it did not block with the option off).
- Cause not proven. Suspected: with the human's turn open the exe does not ask Game Core for the next update after the talk, so player 3 stays active. A fix would need
  at least a second hook in the exe (`0x10138f850`). First check, should this be taken up again: which players are active after the talk, and does an update come.
- With the option off the wait in the game's log is 3.16 to 3.58 s, mean 3.30 s (6 turns; event_speed=8, background_saves, quick_updates); from outside 3.61 s.
- No number for the gain: no turn was finished with the option on.

Below: the study before the runs, by reading only.

Mac arm64, Civ6 Aspyr 1.4.6. `gc` = GameCore_XP2, `exe` = Civ6_Exe_Child. **SHOWN** = read in the code or data, or measured in an existing profile.
**INFERRED** = follows from the reading, not seen in the game.

## 1. The loop

- SHOWN: `Game::Processor::Update` gc `0x642e9c`: begins a turn if wanted (`0x642338`), processes the active players (`0x641e80` list, `0x9f6578` each), ends the finished ones
  (`0x6421b4`, `0x9f5064`). Only when the count of active players is 0 (`0x6430f0 bl 0x9f6504`, `0x6430f4 cbnz`) it activates the next one (`0x641d28`).
- SHOWN: order = array gc `0x13935e4`, initialised 0..63 (`0x641350`). So human 0, then the AIs, city-states, free cities and barbarians by id, one at a time.
- SHOWN: mode = column `TurnMode` of the current segment's row in `TurnPhases`, read by gc `0x8ae6d0`. The rows are chosen by the configuration value `TURN_PHASE_TYPE`
  (`0x382648`, `0x8ad6e8`). Single player = `TURNPHASE_SINGLEPLAYER` = SEQUENTIAL (`Base/Assets/Gameplay/Data/TurnPhases.xml`).
- SHOWN: only `0x9bf1e4` ("simultaneous player") and `0x9bf27c` (may un-ready) read the mode, and `0x9bf1e4` requires a human. DYNAMIC: simultaneous unless at war (`0x9f6048`).
- SHOWN: turn state is saved: per-player arrays gc `0x1394150..0x1394290`, segment `0x138e460`, order (`0x6411e4` writes, `0x640f70` reads).
- SHOWN: network games (`0x382760`): `0x641d28` first plays **all AIs, one after the other, before** the humans' segment. Humans then start together (`0x642b28`).
- SHOWN (control flow): SIMULTANEOUS in single player: `0x641d28` activates the human and in the same call one AI. The rest wait for the human at `0x6430f0`.

## 2. Switching the mode of a running game

- SHOWN: the game supports it when loading: `0x64139c` compares `TURN_PHASE_TYPE` with `LAST_TURN_PHASE_TYPE` ("validating game state for turn mode change").
  The segments are built at load and start only (`0x8ad594`, `0x8ada30`), so changing the configuration alone does nothing before a reload (INFERRED).
- SHOWN: a patched answer of `0x8ae6d0` would act at once, but gains one AI only.
- What hangs on it, SHOWN: un-ready (`0x84ba98`), turn timer and its order (`0x9f6840`), activation at the start of a segment, checks at load, World Congress segments
  (`DLC/Expansion2/Data/Expansion2_TurnPhases.xml`), the "simultaneous/sequential turns" notifications, the end-turn button.
- Not found: combat order or war and peace rules that read the mode in GameCore, apart from DYNAMIC. In the BBG build of the testbed no use of turn phases or `IsTurnActive`.
  Achievements: not examined.

## 3. The narrowest hook

At gc `0x6430f0`, answer 0 instead of the count when all of these hold, else the true count:
1. the option is on and the game mode is SINGLEPLAYER (`0x382f7c` false; excludes hotseat and network),
2. exactly one player is active, the human, and its start-of-turn work is done (`0x1394150[human]` = 0),
3. the human has not ended its turn (`0x1394250[human]` = 0),
4. a sequential player is still pending (`0x9f6754` true).
5. to be safe, only in the first segment of the turn (`0x138e460` = 0): the World Congress segments keep the game's order.

- SHOWN: condition 4 keeps `0x641d28` away from the segment change `0x8adabc`, so no early World Congress. The second count check (`0x643118`, before the end of the
  game turn) stays, so the turn cannot end before the human's.
- SHOWN: activation (`0x9f50dc`) clears "pending" (`0x13941d0`). A played AI is not eligible again (`0x9f5f34`), so the human's later end skips it.
- SHOWN: start-of-turn work (`0xa5a1d8`, called by `0x9f6578`) is guarded by `0x1394150` and `0x1394190`, which only BeginTurn sets again. Once per player and turn.
  The order between players stays the same; only the human's orders now fall in between.
- SHOWN: the exe asks for the next GameUpdate itself: `0x10138f850` checks every player for "active, start work pending" (gc `0x9f5eac`), not only the local one.
  INFERRED: so the chain runs by itself, with no hook in the exe.
- SHOWN: AI work outside its turn (`0x3dbcb8`) already runs during the human's turn.
- Building it: `proxy/src/coalesce_mac.rs` checks the fingerprint of the whole function `0x642e9c`. Patch the call after that check, or share the site; else coalesce refuses.

## 4. The interface

- SHOWN: orders go as messages to the Game Core thread, one after the other. GameCore checks the acting player's own active flag, so they are queued, not refused (as in
  multiplayer with several active players).
- SHOWN: `UI.IsProcessingMessages` calls exe `0x1013668b8`, which always returns 0. So `ActionPanel.lua` never refuses the end of turn for that reason.
- SHOWN: `UI.IsGameCoreBusy` = Game Core works on a message (`0x10137c160`). Meanwhile path preview, combat preview and hover are skipped (`WorldInput.lua:818,884,1163`,
  `UnitPanel.lua:3308,3892`, `SelectedUnit.lua:33,114`).
- SHOWN, existing profile of `late_t136` (run `1226-234345-human8`, 4 turns): 17 to 18 player blocks a turn, 1.45 to 1.59 s in sum, longest 0.29 to 0.39 s. In 2871 samples of the
  main thread during these blocks none waited for the game lock (`0x10137d06c`). That was an untouched interface: clicking, moving or opening a city may wait. Not settled.
- INFERRED: an order given during a long block reacts up to about 0.4 s late.
- SHOWN: a held animation keeps back the next GameUpdate and the refresh of the interface's copy (`0x10138fe60`). Not settled: whether the player's own move is drawn
  later behind a visible AI move, and whether the camera jumps. `event_speed` does not act during the own turn, so such animations run at normal speed.

## 5. Dangers

| case | what the reading says |
|---|---|
| An AI attacks a selected or moving unit | Messages are serial, so no half state (SHOWN). A path or preview can be out of date; the order is checked again when it runs (INFERRED) |
| Rules | The AI now reacts to the state at the **start** of the human's turn and hits before the human has moved. This changes the game, not only its speed |
| War, peace | A declaration can come mid-turn and push units out of borders (INFERRED) |
| Deals, leader screens | In single player an open session with the human keeps the AI active (`0x6421b4`), so the chain stops until answered (SHOWN). Pop-ups come mid-turn |
| Saving during an AI's turn | The arrays are saved (SHOWN). The interface allows saving (`LocalPlayerActionSupport.lua:28`). Loading with and without BGE is INFERRED to continue; must be tested |
| Human ends while an AI works | The message waits for the block, then the remaining AIs play as today (SHOWN by control flow) |
| Queued moves at the end | Can give the turn back (`0x9f54cc`, `0x9f56e4`), as today. The played AIs stay played |
| Wake-ups, notifications | Arrive during the turn, as in multiplayer (INFERRED). Scripts that clear lists at the start of the turn may drop or double entries |
| Hotseat, multiplayer | Excluded by condition 1 |
| Autosave | At BeginTurn, before any player: unchanged (SHOWN) |

## 6. Recommendation

| rank | candidate | effort | risk | wait left on `late_t136` (3.6 s today, all options) |
|---|---|---|---|---|
| 1 | Hook at `0x6430f0` | small: one call site, about 7 reads of state | medium: rules and interface, no known blocker | about 0.4 to 0.8 s if all AIs are done (INFERRED) |
| 2 | Same hook, but start only after N s or on a key | small more | as 1, fewer surprises for the first moves | as 1 |
| 3 | SIMULTANEOUS mode plus the hook | medium | higher: un-ready, timer, texts | no better than 1 |
| 4 | SIMULTANEOUS mode alone | small | medium | about today's, less one AI |

The estimate: autosave 0.11 s with `background_saves`, other work outside player blocks about 0.1 s, the human's own start work (at most one block, 0.4 s) and some frames.
The human's queued moves come on top.

### The one experiment

1. Testbed-only build: the hook above behind `early_ai=on`. Per Update log time, turn, active players, pending players, block length; per player the start-of-turn work.
2. Copy `testbed/tools/human_turns.py` (branch of the worktree `perf-v3`); after the own turn begins wait 15 s, then end the turn.
3. Game c, `late_t136`, 6 turns, `event_speed=8 background_saves=on quick_updates=on`: once `early_ai=off`, once `on`, same 15 s.
4. Compare: time from own turn to last AI done, longest block, seconds from end of turn to own turn, start work per player and turn, script errors.

| outcome | meaning |
|---|---|
| All AIs run while player 0 is active, wait below 1 s, start work once each | Works. Next: by hand on a small new game (move while AIs run, save and reload mid-chain, answer a deal, get attacked) |
| No AI or one AI runs early | The exe does not ask for updates as read: a second hook at exe `0x10138f850` |
| All AIs run early, wait stays above 1.5 s | The time is not in the AIs' turns: profile again before building more |
| Game stands still after the end of turn | A count or segment check was missed |
| Start work twice, or a crash | Reject this hook |

The final state will differ from `off`: the AIs draw random numbers and move at another moment. A different state is no error here; two equal `on` runs should agree if the
timing of the updates does not matter (not known).
