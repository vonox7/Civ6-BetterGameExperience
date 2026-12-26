# Journal: turn times

## Now (2026-12-26, 17:20)

- Baseline, BGE 0.17.0, nothing else running: `bench multi_t107 5` 5.6 s a turn (run 1226-162337). **Do not trust the bench
  times from 16:28 to 17:14**: idle games left open beside them doubled many of them (10 to 15 s a turn).
- Compressing the autosave holds the turn for about 0.7 s. `parallel_saves` (startup_proxy/src/macos_save.rs) does it on
  several threads: committed on this branch, gain not verified at the time of this entry.
- End states of identical runs mostly agree (`c.state`), not always: to be explained before it can prove anything.
