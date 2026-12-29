# Journal: loading times on the Mac

## Now (2026-12-28, 09:20): read only, no game started

Sources: the exe (arm64 and x86_64 slice, Aspyr 1.4.6), 703 loads in `LoadGameViewState.log` of the runs so far. Every address was looked up in the exe.
**Proven by reading** means the code is there; what it saves is an estimate until `tools/load_times.py` has run.

- **"Specific to the DX exe" is wrong for nearly all rows.** The same functions, with the same texts, are in the Mac exe. Only the ways to hook them differ.
- **The Mac has a brake that Windows does not show:** while a game loads, every step of the main thread sleeps 500 ms (`usleep`, arm64 `0x1013989c4`, x86_64
  `0x1014410e5`; 20 ms once the loading thread is done). The loading thread waits for the main thread, so it waits for the end of such a sleep.
  In the logs: CONFIGURE_CONTENT takes 3.3, 3.8, 4.3 or 4.9 s, hardly anything between (558 loads of matches: 80 at 3.3, 258 at 3.8, 14 at 4.0, 26 at 4.3 to 4.4).
- **The last phase is a pause, as on Windows:** `PostLoadTime` never falls under 2.58 s (558 matches, median 2.75, VSync off): about 160 steps with 16 ms each.

### Where the time goes

Start to menu, about 21 s (527 starts, logs to the second):

| seconds | what |
|---|---|
| 0 to 3 | start of the program's parts |
| 3 to 11 | graphics libraries, "configuring consumers" 6.4 s |
| 11 to 20 | mostly the two logos: 4.0 + 7.5 s of video. Skipping them is branch `mac-skip-logos`, time not measured yet |

"Launch" to the map, medians (first load of a process):

| phase | match (558) | single player (146) |
|---|---|---|
| mods and databases (CONFIGURE_CONTENT) | 3.8 | 3.8 |
| read the save, load assets (UNSERIALIZE) | 5.1 | 3.3 |
| INITIALIZATION_DONE | 1.2 | 1.0 |
| StartupGame (terrain) | 3.2 | 1.5 |
| PostLoadTime | 2.75 | not logged: the testbed clicks "continue" at once |
| whole load | 16 to 17 | 12 to 13 |

Not known: what fills UNSERIALIZE and CONFIGURE_CONTENT, how many waits for the main thread there are, what a post-load step costs without the pause.
No existing profile covers a load, all begin on the map. (A later load of the same process can have UNSERIALIZE at 0.9 s instead of 5.1.)

### The Windows modules

Seconds on Windows are BGE's own numbers. Effort: S up to a day, M a few days, L more.

| module | saves on Windows | same code in the Mac exe | how | effort | risk |
|---|---|---|---|---|---|
| `fin_chargement` | post-load 1.37 to 0.1-0.2 s (small map) | **yes**: `WorldView_PostLoadUpdate` `0x101390ae0`, its only call `0x101398834`, interval `0x101bd05e0`, setter `0x1016c4a74`, read by the frame loop `0x1016c61e0`; flag "post-load runs" `+0x4d8` | wrap the update method in the vtable of LoadGameViewState (slot `0x101b1e9d0`): interval 0 while `+0x4d8`, then back | S | low: picture only |
| `vsync` | 1.8 to 2.9 s of StartupGame, only with VSync on | cause (D3D12 lock during Present) not on Metal; `setDisplaySyncEnabled:` is there | method of CAMetalLayer | S to M | low; needed for `fin_chargement` on 60 Hz screens with VSync |
| `bdd` | 1.4 to 1.5 s a load, not the first | **yes**: UpdateContent `0x101179fa4`, same steps and texts | several calls inside one function, C++ objects with other offsets | L | high: a wrong database is a desync |
| `localisation` | 1.6 s, with `bdd` | **yes**, text update after `0x10139ea14` (revert) | with `bdd` | L | medium to high |
| `config_gardee` | about 0.9 to 1.35 s on a reload from within the game | **yes**: configuration step `0x1011777bc`, path "matches target configuration" at `0x10117841c` | set the kept change counter, offsets to be found | M | medium |
| `config_menu` | 1.2 to 4.6 s at the start, not in English | not found yet; the step it avoids is the one above | with `config_gardee` | M | medium |
| `textes_directs` | with the next two 530 to 60 ms (Proton) | **yes**: the same SQL text, used once, `0x100933cac` | the text's address in code (adrp/add), or a longer text in place is not possible | S | low |
| `sqlite_sans_stats` | see above | **yes**: SQLite 3.13.0 in the exe itself, `sqlite3Config` at `0x101b4ed48`, `bMemstat` = 1 | write one number | S | low; `malloc_size` is cheap on the Mac, so little gain |
| `mods_lecture` | see above, mostly a cost of Proton | yes, SQLite in the exe | hook the configuration step | M | low, little gain expected |
| `ramasse_miettes` | about 2 s before a remap or on leaving | **yes**: `0x1009135c8` (cpcall, then `lua_gc(L, 2, 0)`), `lua_gc` `0x10099e168` | count depth around the shutdown of contexts (not located) | M | medium: caused a crash on Windows once |
| `assets` | 3.5 to 4 s, first load from the menu | jobs yes (`SharedDataUpdateOwnership` `0x1015ee254`, `SharedDataLoad` `0x1015edcd8`); file test goes through Aspyr's layer (opendir/readdir), cost unknown | profile first | M | low |
| `pool` | turn 1 s CPU, not loading time | TBB is a separate library (`libtbb.dylib`) | another code base | M | medium |
| `liste_parties` | 3 to 3.7 s freeze in the list of matches | **yes**, plain Lua (`Lobby.lua`), "Windows and Proton only" is only a missing line in the Mac's list of scripts | add the block to the Mac's Lua list | S | low; whether Steam delivers in bursts on the Mac is unknown |

### BGEPings

- **Pictures:** nothing known is missing. They are uncompressed 32-bit DDS files, imported with `ImportFiles`. The installed mods of the testbed have no DDS file, so not tried.
- **Sounds:** the bank does not fit. Ours is Wwise bank version 113, all 552 banks of the Mac game have 140, and the exe rejects others ("incompatible bank version"). The folder
  `Platforms/Windows/Audio` is right: the Mac game keeps its own banks there. The WAV files the Mac proxy plays already do instead, or the owner of the Wwise project exports the bank with 2021.1.
- **The mod check looks only at the ID.** The game's own check is `SELECT ModRowId FROM Mods WHERE ModId = ?` (`0x1008e3930`), and `Mods.sqlite` has no hash or size of files.
  So a Mac needs a mod with this ID, not the same content. `AffectsSavedGames` is 0, and both actions are pictures and sounds, not rules.
- **So the host can add it with a Mac in the match**, if the Mac has the mod and says so (`Civ6Proxy_MediasPings`, player value `BGD_MEDIAS`). Today one Mac takes the pictures and sounds from all Windows players.
  The host's code stays as it is. On the Mac: write a mod with the same ID and version, the pictures and no `UpdateAudio`, into the player's `Mods` folder (not into the signed app), before the game
  looks for mods; and split `BGD_PingsSansMedias` in catalog.lua, pictures yes, bank events no. Effort S to M, risk medium: if the Mac announces the mod and does not have it, it is kicked.
  Needs a match of Mac and Windows before anybody gets it.

## Recommendation

**Shorten the two pauses of the loading screen on the Mac, as one change:** the 500 ms sleep becomes 20 ms (the game's own other value), and the post-load runs without the 16 ms pause.
Both by data only (import slot of `_usleep` with a check of the return address, one vtable slot), no code page is written, no rule, save or random number touched.
Estimate, not measured: 0.5 to 1.5 s from the sleep; up to 2 s from the post-load with VSync off, about 1 s on a 120 Hz screen, nothing on 60 Hz with VSync on. Of 16 to 17 s.
The time of the loading thread itself may grow if the main thread takes processor time from it: that is what the sleep may have been for, and what the runs must show.

## Prepared: three starts, not run

`tools/load_times.py <build> profile`, then `tick0`, then `both`: the same start, load of `late_t136` and reload within the game each time. `profile` records the three phases (sampler.c), all of
them write down every 500 ms sleep (`load_waits.c`, tried on a small program, not on the game). If `both` is not at least 1 s faster than `profile`, twice, there is nothing to port.
Open: whether the post-load runs without a click in single player; if not the script stops after 90 s, and `multi_t76` hosted alone is the way.

## The product code, and why the sleep is there (28 December, read only, no game run)

Branch `mac-loading-pauses` (local), build `pr-loading`; `mac-match-list` (2cfd1cb, local), build `pr-list`. Both also type-check for the MSVC target.
The sleep is recognised by its return address. The wrapper of the step is assembly with unwind information: the release is built with `panic = "abort"`, and then any frame of Rust, also
`extern "C-unwind"` and without anything to drop, ends the process when a C++ exception passes through (tried with a small program, rustc 1.100). `cargo test` does not show it, it unwinds.

- **Step** (arm64 `0x1013987c8`, x86_64 `0x101440ec0`): serves one request of the save, then either one step of the post-load, or the sleep. Never both.
- **x86_64:** vtable slot `0x101c59b78`, tick `0x101d07fe0`, setter `0x1017d1740`, frame loop `0x1017d2e10`.
- **Who works meanwhile:** the load is a TBB job. The timings suggest that it waits for the main thread (grid of 500 ms), but that wait was not found in the code: the request the step serves only makes the picture of a save. Presumably the sleep leaves the processor to that job.
- **Lock:** yes, the main thread sleeps inside the critical section of the app (`+0x2c00`, entered `0x1011e4870`, left `0x1011e49dc`). The only other user is `TemporaryUITextureLoader`. Shorter is better for it.
- **Network:** Steam's transport thread sends the keepalives itself (`0x100c2185c`). `SteamAPI_RunCallbacks` and the messages run once per frame, today about twice a second while loading, with 20 ms about 25 to 50 times. So the risk of a timeout can only fall; not tried in a match.

Measure with `load_times.py <pr-loading> pauses`: whole loads with each of the two settings on and off, alone on the Mac. `load_match.py <pr-loading>`: two games that load at different speeds, random numbers compared. `match_list_times.py main-fed7526 pr-list` for the list.

## Measured in the game (28 December, M4 Pro, VSync on)

`late_t136`, median of 2 starts, seconds from the click to "Continue Game". The pull request is BGE #47.

| sleep shortened | end without pause | first load | load again |
|---|---|---|---|
| no | no | 13.56 | 11.77 |
| yes | no | 12.73 | 12.00 |
| no | yes | 12.23 | 10.72 |
| yes | yes | 11.48 | 10.54 |

- The loading thread does not get slower (UNSERIALIZE 3.2 s in all four on the first load).
- `load_match.py`, a with the sleep and b without: a new match and `multi_t76`, each with a rejoin, random numbers equal on all 11 whole turns compared in each.
- A load in the second in which the game gets its answer about owned content is refused ("has not been purchased"). `load_times.py` waits for that answer.

**Match list** (`match_list_times.py`, longest pause, without -> with): real list of 17 to 23 matches 163 -> 74 ms, 37 invented 192 -> under 50 ms, 72 invented 571 -> about 50 ms. Small on this Mac.
**Logos** (`start_times.py`): menu after 8.8 s instead of 20.5 s, 10 of 10 starts without the logos and 3 of 3 with them reached the menu.
**A cleaned save of a match** puts the players on other seats, and the lobby then waits for the absent player. Change seats with `Network.RequestPlayerIDChange`, set the seat left over to AI. `civ.py resume` does not do this by itself.

## From the start to the first turn (28 December, 21:25 to 21:55, BGE main 15b8dd0, M4 Pro)

`tools/menu_times.py`, every button by the game's own function. Game without Multiplayer Helper, so its lobby is not covered. Windows: not run.

- **The menus are fast on this Mac.** The longest pause of any click is 0.16 s (opening "Create Game"); a leader 0.05 to 0.08 s, map, size, speed and rules under 0.07 s.
  Goaterino's "much to gain in the menus" does not show here; it may be true for Windows or with Multiplayer Helper.
- The time is in the waits: start to menu 8.7 to 9.2 s, "Confirm" to lobby 0.7 s freeze, countdown after "Ready" 10 s, loading a new small match 9 to 12 s, back to the menu 3 s freeze, exit 2.2 s.

**Found: file names cost a quarter of the loading time.** For every file name Aspyr's file layer asks for the current folder (`getcwd`) and opens and closes a text converter (`iconv_open`,
which takes a lock of the whole process). In one start with a match: 754,000 converters, 560,000 folder names. The eight worker threads spend about 900 of their 1,040 busy samples of the start in it, mostly
waiting for each other (`sample`, 2 ms). Only the Mac has this layer. Probe `file_names.c` keeps both (a measurement, not a fix):

| seconds | without | with the probe |
|---|---|---|
| loading screen of a new match, 3 pairs | 12.4, 12.1, 9.2 | 9.8, 9.8, 6.4 |
| first load of `late_t136`, 2 pairs | 11.5, 11.5 | 9.3, 9.3 |
| the same load again within the game | 10.6, 10.8 | 10.2, 10.4 |
| start to the menu, 5 pairs | 8.7 to 9.2 | 8.3 to 8.8 |

For a fix: import slots of the exe, `_iconv_open` `0x101B35430`, `_iconv_close` `0x101B35428`, `_getcwd` `0x101B35388` (arm64), as #47 does with `_usleep`. Open: what the exe sets with `iconvctl`
(a kept converter keeps it), x86_64, and which share the folder name has alone.

**Found: the host's first "Ready" does not hold with BGE.** 7 of 7 starts with BGE needed a second press, without BGE (`no-bge`) the first one held (1 start). When the host gets ready, BGE sends the configuration
again, and the game then takes "Ready" away. The guard against that compares with the settings seen when the lobby opened. After that the game drops GAMEMODE_BARBARIAN_CLANS,
GAMEMODE_TREE_RANDOMIZER and MAX_UNIQUE_PLAYERS from its list without `GameConfigChanged`, which looked like a change. Fixed in branch `host-ready` (settings remembered when a player gets ready).
`civ.launch` presses again, which hid it.

**29 December: both are pull requests**, BGE #55 (Ready) and #56 (text converter, `faster_text_converter_game_load`). With a second player the host's first press was lost as well (2 of 2), a joined player's held.
