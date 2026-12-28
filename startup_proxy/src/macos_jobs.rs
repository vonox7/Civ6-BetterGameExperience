//! Crash fix under macOS: SIGABRT in a "TBB" thread (`__cxa_pure_virtual`, at `Civ6_Exe_Child+0x8cbbec` in
//! arm64). Closes a race in the game's libtbb that lets a wait return while a job is still queued. That
//! the crashes come from it is probable, **not proven**. README.md, "Crash fix on macOS: forgotten jobs".
//!
//! `Platform::JobManager` hands its jobs to TBB with `task_arena::internal_spawn`, then waits for them and
//! destroys them, often on its own stack.
//!
//! **The race** (TBB 2017, interface 9006; arm64 addresses in libtbb.dylib). `internal_spawn` (`0x13c64`)
//! stores the task, then reads the arena state (`arena + 0xd8`, at `0x167e8`) with no full barrier in
//! between. A thread looking for work (`0x12f04`) can miss the task at that moment and declare the arena
//! empty, while the sender still reads "full" and wakes nobody. `internal_wait` then returns with the
//! task still queued; the next push wakes a thread, which runs it after its job was destroyed.
//!
//! **The fix.** `internal_enqueue` (`0x13e90`), the path `internal_spawn` already takes when slot 0 of the
//! arena is in use, has the barrier (`0x12e60`). The exe's import of `internal_spawn` leads to it; no code
//! is patched. x86_64 has the same gap (wake-up at `0x13980`, no `mfence`) and the same barrier
//! (`0xfb51`), read in the code only. Jobs start in the order they were sent instead of last first.
//!
//! `actif=off` installs nothing; `job_queue=off` turns off this fix alone. An unexpected libtbb is left as
//! it is. Local, no effect on the game state.

use super::journal::log;
use super::macho;
use super::options::lire;
use super::salon_texte::actif_off;
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const SPAWN: &CStr = c"_ZNK3tbb10interface78internal15task_arena_base14internal_spawnERNS_4taskERPS3_";
const ENQUEUE: &CStr = c"_ZNK3tbb10interface78internal15task_arena_base16internal_enqueueERNS_4taskERPS3_l";
const TBB_VERSION: &CStr = c"TBB_runtime_interface_version";
/// Interface version in which the race and the signatures were read.
const TBB_INTERFACE: i32 = 9006;

const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// (arena, first task, link of the last one, priority: 0 = normal).
type Enqueue = unsafe extern "C-unwind" fn(usize, usize, usize, isize);

/// `internal_enqueue` of libtbb.
static TBB_ENQUEUE: AtomicUsize = AtomicUsize::new(0);

/// Replaces the exe's import `internal_spawn`: same arguments, through the queue.
unsafe extern "C-unwind" fn send(arena: usize, task: usize, link: usize) {
    let f: Enqueue = std::mem::transmute(TBB_ENQUEUE.load(Relaxed));
    f(arena, task, link, 0)
}

/// The `job_queue` setting (last occurrence wins; `on` by default).
fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("job_queue=")).last().map(str::trim) != Some("off")
}

/// Finds `internal_enqueue`, if libtbb is the version that was read.
unsafe fn find_tbb(handle: *mut c_void) -> Result<(), String> {
    let version = dlsym(handle, TBB_VERSION.as_ptr());
    if version.is_null() {
        return Err("libtbb not found".into());
    }
    let version: extern "C" fn() -> i32 = std::mem::transmute(version);
    if version() != TBB_INTERFACE {
        return Err(format!("unexpected libtbb (interface {})", version()));
    }
    let enqueue = dlsym(handle, ENQUEUE.as_ptr());
    if enqueue.is_null() {
        return Err("internal_enqueue not found in libtbb".into());
    }
    TBB_ENQUEUE.store(enqueue as usize, Relaxed);
    Ok(())
}

pub unsafe fn install(mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    if !enabled(&cfg) {
        log("jobs: turned off (job_queue=off)");
        return Ok(());
    }
    find_tbb(RTLD_DEFAULT).map_err(|e| format!("not installed: {e}"))?;
    let symbol = format!("_{}", SPAWN.to_str().unwrap_or_default());
    match macho::hook_import(mh, slide, &symbol, send as *const () as usize)? {
        0 => Err("not installed: import not found or not writable in the exe".into()),
        n => {
            log(&format!("jobs: sent through libtbb's queue ({n} import(s))"));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;
    use std::sync::Mutex;
    use std::time::Instant;

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(!enabled("job_queue=off\r\n"));
        assert!(enabled("job_queue=off\njob_queue=on"), "the last occurrence wins");
    }

    const GAME: &str = "Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS";

    /// TBB's `task_arena_base`, as the game fills it (`0x1008cad68` in arm64).
    #[repr(C)]
    struct Arena {
        arena: usize,
        context: usize,
        threads: i32,
        masters: i32,
        version: usize,
        ready: bool,
    }

    static DONE: AtomicU64 = AtomicU64::new(0);
    unsafe extern "C" fn nothing(_: usize) -> usize {
        0
    }
    unsafe extern "C" fn work(_: usize) -> usize {
        DONE.fetch_add(1, Relaxed);
        0
    }
    /// Vtable of a `tbb::task`: two destructors, `execute`, `note_affinity`.
    static VTABLE: [unsafe extern "C" fn(usize) -> usize; 4] = [nothing, nothing, work, nothing];

    type Send = unsafe extern "C-unwind" fn(usize, usize, usize);

    struct Tbb {
        spawn: Send,
        allocate: unsafe extern "C" fn(*const usize, usize) -> usize,
        wait: unsafe extern "C" fn(*const Arena),
        arena: Arena,
    }

    /// The installed game's libtbb with an arena of its own. None without the game.
    unsafe fn tbb() -> Option<Tbb> {
        extern "C" {
            fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
        }
        let p = std::path::Path::new(&std::env::var_os("HOME")?).join(GAME).join("libtbb.dylib");
        if !p.is_file() {
            return None;
        }
        let h = dlopen(std::ffi::CString::new(p.to_str()?).unwrap().as_ptr(), 2);
        assert!(!h.is_null(), "libtbb does not open");
        find_tbb(h).unwrap();
        let s = |n: &CStr| {
            let f = dlsym(h, n.as_ptr());
            assert!(!f.is_null(), "{n:?}");
            f
        };
        let initialize: unsafe extern "C" fn(*mut Arena) =
            std::mem::transmute(s(c"_ZN3tbb10interface78internal15task_arena_base19internal_initializeEv"));
        let mut arena = Arena { arena: 0, context: 0, threads: 3, masters: 1, version: 0x10000, ready: false };
        initialize(&mut arena);
        arena.ready = true;
        Some(Tbb {
            spawn: std::mem::transmute(s(SPAWN)),
            allocate: std::mem::transmute(s(c"_ZNK3tbb8internal32allocate_root_with_context_proxy8allocateEm")),
            wait: std::mem::transmute(s(c"_ZNK3tbb10interface78internal15task_arena_base13internal_waitEv")),
            arena,
        })
    }

    impl Tbb {
        unsafe fn task(&self) -> usize {
            let t = (self.allocate)(&self.arena.context, 16);
            *((t - 0xb) as *mut u8) = 1;
            *(t as *mut usize) = VTABLE.as_ptr() as usize;
            t
        }
        /// Sends `n` linked tasks, like the game's `SpawnList`, with `f`.
        unsafe fn send(&self, f: Send, n: usize) {
            let t: Vec<usize> = (0..n).map(|_| self.task()).collect();
            for p in t.windows(2) {
                *((p[0] - 8) as *mut usize) = p[1];
            }
            *((t[n - 1] - 8) as *mut usize) = 0;
            f(&self.arena as *const Arena as usize, t[0], t[n - 1] - 8);
        }
    }

    /// The two tests below share `DONE`.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// With the game's libtbb: single tasks and lists, all run exactly once when the wait returns.
    #[test]
    fn queue_of_the_game_libtbb() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let Some(b) = tbb() else { return };
            for round in 0..2_000 {
                let before = DONE.load(Relaxed);
                let n = 1 + round % 17;
                b.send(send, 1);
                b.send(send, n);
                b.send(send, 1);
                (b.wait)(&b.arena);
                assert_eq!(DONE.load(Relaxed) - before, n as u64 + 2, "round {round}");
            }
        }
    }

    /// The race of `internal_spawn`, 20 s per path: the second send aims at the moment a thread declares
    /// the arena empty. Prints the waits that returned too early; none through the queue.
    /// `cargo test --release race -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn race() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let Some(b) = tbb() else { return };
            let state = (b.arena.arena + 0xd8) as *const isize;
            let mut random = std::process::id().wrapping_mul(2_654_435_761) | 1;
            for (path, f) in [("original", b.spawn), ("queue", send as Send)] {
                let (mut delays, mut rounds, mut early) = ([0f64; 64], 0usize, 0u64);
                let start = Instant::now();
                while start.elapsed().as_secs() < 20 {
                    let before = DONE.load(Relaxed);
                    let t = Instant::now();
                    let us = || t.elapsed().as_nanos() as f64 / 1e3;
                    b.send(f, 1);
                    if rounds % 8 == 0 || rounds < 64 {
                        while std::ptr::read_volatile(state) == -1 && us() < 3000.0 {}
                        delays[rounds / if rounds < 64 { 1 } else { 8 } % 64] = us();
                    } else {
                        random ^= random << 13;
                        random ^= random >> 17;
                        random ^= random << 5;
                        let target = delays[random as usize % 64] + ((random >> 8) % 2000) as f64 / 1e3 - 1.0;
                        while us() < target {
                            std::ptr::read_volatile(state);
                        }
                    }
                    b.send(f, 1);
                    (b.wait)(&b.arena);
                    if DONE.load(Relaxed) - before != 2 {
                        early += 1;
                        // The next send wakes a thread, which runs the forgotten task.
                        b.send(f, 1);
                        while DONE.load(Relaxed) - before < 3 {
                            std::thread::yield_now();
                        }
                    }
                    rounds += 1;
                }
                println!("{path} path: {rounds} rounds, {early} waits returned too early");
                assert!(path == "original" || early == 0);
            }
        }
    }
}
