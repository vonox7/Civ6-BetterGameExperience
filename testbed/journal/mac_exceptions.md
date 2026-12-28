# C++ exceptions through our wrappers on the Mac (28 December, read only)

**Result: no fix needed.** The game does not throw while it reads the messages that BGE wraps: a message that is too short leaves the value unchanged (call graph of arm64, `tools/exceptions.py`; virtual calls followed only for the stream and its containers).

- The release is built with `panic = "abort"`. There, a C++ exception that reaches a Rust function declared `extern "C-unwind"` ends the process; the comment in `macos_messages.rs` says the opposite. Harmless today, correct it with some later pull request.
- A wrapper around a function that may throw: use the assembly form of BGE #47 (`macos_chargement.rs`), which lets the exception through.
- Not run: the real module with a throwing function below it, Windows.
- The full list of hooked places is on the local branch `testbed-merged` (f16904c), not published.
