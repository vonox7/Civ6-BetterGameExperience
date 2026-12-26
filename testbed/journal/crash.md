# Journal: crashes

## Now (2026-12-26, 17:20)

- Turn 109 of `bench multi_t107 5` crashes in part of the runs, at `GameCore_XP2+0x3dba6c`. It also happens with BGE's
  options off (`actif=off`, run 1226-163154); BGE's loader and the testbed's shim were still loaded.
- Mechanism: something adds 1 to an int at +4 of 32-byte blocks already freed, about once a turn. A block reused for an
  AI listener then has a damaged vtable pointer. Who writes is not known yet: being caught with a hardware watchpoint.
- `Civ6_Exe_Child-2026-12-26-171146.ips` is no bug: our own tracing library caused it.
- Not looked into: SIGBUS while quitting (162515.ips), pure virtual call on a TBB thread (112532.ips, a real match).
