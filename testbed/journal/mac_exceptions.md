# C++ exceptions through our wrappers on the Mac (28 December, read only)

Both crates are released with `panic = "abort"`. A C++ exception that reaches a frame of Rust declared `extern "C-unwind"` then ends the process (tried on arm64, rustc 1.100).
The comment in `macos_messages.rs` says the opposite. It is wrong, but harmless there, because nothing throws. **No fix needed.**

**So far: the game never throws while it reads those messages.** The read of a field checks the bounds and leaves the value alone when the message is too short. Nothing it reaches throws:
not the seven readers, not one of the slots of the stream's and the containers' vtables. (`tools/exceptions.py`, a call graph of arm64, virtual calls followed only where named here.)

**Who catches.** In GameCore and in the game's own part of the exe every `catch` guards something small (an allocation, a line of text). At the bottom of the main thread the only `try` is around the locale.
Left as possible catchers above game code: a job of TBB, and Steam's callbacks (`SteamAPI_RunCallbacks`), both not looked at yet.


**Which frame does what** (small program, `-O`, `panic=abort`, rustc 1.100, C++ below throws, C++ above catches):

| Frame of Rust | arm64, run | Windows (MSVC), only compiled |
|---|---|---|
| `extern "C-unwind"` | the process ends ("panic in a function that cannot unwind") | same call to `panic_cannot_unwind`, so presumably the same |
| `extern "C"` | the exception passes and is caught above, but **the destructors of the frame do not run** (a lock or a guard would stay taken). Undefined by the Rust reference, so no promise | plain call without a handler, so presumably the same |
| assembly with unwind information (`macos_chargement.rs`) | passes | not needed there |

The wrappers of the messages themselves were not run with a throwing function below them: they are `C-unwind`, which is the first row.

**The other wrappers.** Of 207 hooked places in GameCore and the exe, three quarters reach no throw (virtual calls not followed, so this is a lower bound). None is likely:

- What the rest reaches is a container or text that grows too large, a failed allocation, or Aspyr's own library (files, tasks). In 39 crash reports on arm64 only the `catch` of the locale is on a stack. So with or without us, such an exception most likely ends the game.
- GameCore, unlikely: `absent_reactivation`, `citoyens`, `coalesce`, `conversions`, `drop_slot`, `echange`, `fin_tour`, `partie_chargee`, `progression_unites`, `relecture`, `rendements`, `rendements_empire`, `tours`, `vision_guerre`, `wmd`.
- The exe, unlikely: `macos_cache_synchro`, `macos_relink`, `macos_sync_notes`, `macos_pings`, `macos_messages` (only the processing of `NetGameConfig`). A little less unlikely, because they reach Aspyr's file code: `macos_logos`, `macos_remap`.
- `macos_chargement` (BGE #47) reaches throws in the same file code and has the assembly wrapper. No throw found: all others.

**When it matters:** a new hook around a function that throws in normal use, with a catcher above it (jobs of TBB carry exceptions to whoever waits for them). Then use the assembly wrapper of `macos_chargement.rs`.
Not settled: whether Steam's callbacks have a catcher around them (the symbols are stripped).

`tools/exceptions.py` is a module: `load('exe')`, `load('gc')`, then `reach`, `table`.
