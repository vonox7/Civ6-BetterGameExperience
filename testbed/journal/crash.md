# Journal: crashes

## Now (2026-12-26, 17:35)

- **Turn 109 crash: the writer is found.** `AI::Military` (function `0x854c9c`, called by its `DoTurnActivate` `0x855648`) does at
  `GameCore+0x8552e0..0x8552f0`: `array[operation[+0xd4]] += 1`, array at `Military+0x1a8`, its count at `+0x1b8`. A negative
  index is refused, one that is too high is not. It writes past the end of the array, into any neighbour on the heap.
- **Being looked at:** what sizes the array, and why an operation has a higher index. Then the fix.
- It also happens with `actif=off`, so BGE's GameCore patches and its job queue are not needed for it. **Not verified:** a run
  with no BGE at all; BGE's loader, some of its exe patches and the testbed's shim were still loaded.
- No fix yet. A fix needs 8 clean runs in a row at least.
- Not looked into: SIGBUS while quitting (162515.ips), pure virtual call on a TBB thread (112532.ips, a real match).
- The cfg of game d is on `actif=off` now; put back `maj_auto=off`, `job_queue=on` alone to test a fix.

## 17:22 The watchpoint names the writer; the hang was the tool

Run 1226-172127: watchpoints on 0x77438fc884 and 0x77149d8e44, stopped at `GC+8552f0 < 855680 < 3db790 < 9f6614 < 643068`.
The run then stood still at turn 109. **Not a hang of the game**: the handler of `freewatch.c` did not recognise the
exception as its own (printed as `TR signal 5`), so it left the watchpoint on and the same instruction stopped for ever.
The entry of 17:05 speaks of writes "to freed memory": the blocks were free by chance, it is a write past an array.

## 17:20 Start crash 171146.ips: ours, no bug

A tracing library that put guards behind allocations. The exe relies on `malloc_size` and wrote into the guards.

## 17:05 Freed memory is written to in every run

Run 1226-170427 (freed blocks up to 512 bytes filled with a pattern, kept back, scanned twice a second; no crash): 32-byte blocks
change from `5555dead5555beef` to `5555deae5555beef`, so +1 at offset 4. Always the same four addresses (0x75bd5cc5c0,
0x75d77fedc0, 0x75bb09d8c0, 0x75bb2a2c40), each about once a turn. So the corruption is constant and only the victim is luck.
The stacks of the frees printed there differ each time, the first free was already overwritten: they do not name the owner.

This explains the crash of 1226-163655 exactly: it read a vtable at 0x7107f865a8, and GameCore's base 0x7006ca0000 + 0x12e65a8
(listener of `AI::Military`) is 0x7007f865a8. The upper half is 1 too high. In the other crashes the damaged pointer falls into
system code, hence the "instructions" used as a function pointer; that it is the same listener there is a guess.

## 16:54 The heap itself breaks too

Run 1226-165320 (`MallocScribble=1` and tracing): SIGTRAP in `_xzm_xzone_malloc_freelist_outlined`, a damaged free list, below
GameCore+0x2bdb58. Same cause probably, not proven. `MallocScribble` does nothing in this macOS allocator: useless here.

## 16:40 What the function is (measured, from the RTTI and the Windows map)

`0x3db308` is `AI::Control::Manager::DoTurnActivate(bool)`. It sends the player's off-turn signal (`[player+0x7a0]+0x258`) through
`0x3db944`, `ProtoSignal::Dispatch`; listeners are CityManager, CultureAi, Diplomatic, Economic, Espionage, Governors,
GrandStrategic, Military, Religious and Research. Each is a `std::function` whose 32-byte object is on the heap.
Ruled out: a fault in the listener list itself. This is from reading the code
(reference counts balance on one thread); the list was never seen in memory at a crash.
BGE's `partie_chargee`, which reorders such lists after a load, was suspected; it is off with `actif=off`.

## Counts, `bench multi_t107 5`, game d, `actif=off`

| runs | crashed |
|---|---|
| plain: 163154, 163425 | 1 of 2 (163154, same stack) |
| allocation tracing only: 163807, 164252, 164601, 164900, 165320 | 1 of 5 (165320, in malloc) |
| freed blocks kept back: 165755, 170427 | 0 of 2, expected: a kept block has no new owner |

Other games ran beside most of these (not recorded then). With BGE's options on, by other agents: 162829 and 163655 crashed.
