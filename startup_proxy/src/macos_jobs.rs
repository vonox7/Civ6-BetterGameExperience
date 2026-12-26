//! Game jobs under macOS: closes a race in the game's libtbb that very probably causes the
//! `__cxa_pure_virtual` crashes of 2026-12-17 and 2026-12-26 (analyses/macos/README.md, "Plantages").
//!
//! `Platform::JobManager` hands a `Platform::Job` to TBB inside a `JobTask` (job at + 8). The job often
//! lives on the caller's stack and is destroyed right after `JobManager::Wait`. In both crashes a TBB
//! thread runs a job that is already destroyed: its vtable is the base one left by `~Job`, whose entry
//! + 0x10 is `__cxa_pure_virtual`.
//!
//! **The race** (the game's libtbb: TBB 2017, interface 9006; arm64 addresses in libtbb.dylib).
//! `task_arena_base::internal_spawn` (`0x13c64`) stores the task, then reads the arena state
//! (`arena + 0xd8`, at `0x167e8`) with no full barrier in between. A thread looking for work
//! (`0x12f04`) can miss the task at that moment and declare the arena empty, while the sender still
//! reads "full" and wakes nobody. `internal_wait` then returns with the task still queued; the next
//! push wakes a thread, which runs it after its job was destroyed. `internal_enqueue` (`0x13e90`), the
//! path `internal_spawn` already takes when slot 0 of the arena is in use, has the barrier
//! (`0x12e60`). Reproduced outside the game (test `race`). That the two crashes come from it is
//! probable, **not proven**.
//!
//! 1. **Queue** (`job_queue=on|off|measure`, on by default, both architectures): the exe's import of
//!    `internal_spawn` leads to `internal_enqueue`. Tasks start in the order they were sent instead of
//!    last first. The time spent sending and the frame times are logged either way (arm64); `measure`
//!    switches between the two paths every 10 s and logs one line for each.
//! 2. **Safety net** (arm64): a task whose job is already destroyed is skipped and logged (job name,
//!    last push and last `Wait` of its group, whether it is on the main thread's stack) instead of
//!    stopping the game.
//! 3. **Crash log** (arm64): the crash handler names the job its thread was running (`current`). The
//!    name is noted at the push, so it is known even if the job's memory was overwritten.
//!
//! | role | arm64 |
//! |---|---|
//! | push of a job (job, group, name, id) | `0x1008cac90` |
//! | `JobManager::Wait` | `0x1008cac48` |
//! | `JobTask::execute` | `0x1008cbbac` |
//! | thread variable: thread number | `0x101bdc408` |
//! | vtable of `Platform::Job`, entry + 0x10 | `0x101aff848` |
//! | name "Water Update", pushed once per frame | `0x1019be479` |
//!
//! Job: task + 8, group + 0x10, name + 0x18, id + 0x20. `~Job` only rewrites the vtable: the other
//! fields stay readable until the stack is reused. Local, no effect on the game state.

use super::journal::log;
use super::options::lire;
use super::salon_texte::actif_off;
use super::{macho, patch};
use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct Function {
    name: &'static str,
    address: usize,
    size: usize,
    fingerprint: u64,
}

const PUSH: Function = Function { name: "push", address: 0x1_008c_ac90, size: 0x13c, fingerprint: 0x2e16_afa1_1bb6_07be };
const WAIT: Function = Function { name: "Wait", address: 0x1_008c_ac48, size: 0x48, fingerprint: 0xd552_705b_21ac_3404 };
const EXECUTE: Function = Function { name: "execute", address: 0x1_008c_bbac, size: 0x4c, fingerprint: 0x25d1_72cf_6b82_d386 };
const DESTRUCTOR: Function = Function { name: "~Job", address: 0x1_008c_7e88, size: 0x10, fingerprint: 0xb943_f505_342e_df35 };
const FUNCTIONS: [&Function; 4] = [&PUSH, &WAIT, &EXECUTE, &DESTRUCTOR];

const THREAD_NUMBER: usize = 0x1_01bd_c408;
const PURE_ENTRY: usize = 0x1_01af_f848;
const WATER_NAME: usize = 0x1_019b_e479;
/// Instructions copied from the start of the push and of `Wait`: none is relative to its address.
const PROLOGUE: usize = 16;

const JOB_TASK: usize = 0x8;
const JOB_GROUP: usize = 0x10;
const JOB_NAME: usize = 0x18;
const JOB_ID: usize = 0x20;
/// Most safety net lines per launch.
const MAX_LINES: u32 = 40;
/// Measurement: one line per this much play time.
const PERIOD_NS: u64 = 60_000_000_000;
/// Frames further apart than this are separated by a pause (menu, loading), not by work.
const PAUSE_NS: u64 = 1_000_000_000;
/// `job_queue=measure`: time on each path before switching to the other.
const SWITCH_NS: u64 = 10_000_000_000;

const SPAWN: &CStr = c"_ZNK3tbb10interface78internal15task_arena_base14internal_spawnERNS_4taskERPS3_";
const ENQUEUE: &CStr = c"_ZNK3tbb10interface78internal15task_arena_base16internal_enqueueERNS_4taskERPS3_l";
const TBB_VERSION: &CStr = c"TBB_runtime_interface_version";
/// Interface version in which the race and the signatures were read.
const TBB_INTERFACE: i32 = 9006;

const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn pthread_self() -> usize;
    fn pthread_get_stackaddr_np(thread: usize) -> usize;
    fn pthread_get_stacksize_np(thread: usize) -> usize;
}

/// (arena, first task, link of the last one); `Enqueue` also takes a priority, 0 = normal.
type Spawn = unsafe extern "C-unwind" fn(usize, usize, usize);
type Enqueue = unsafe extern "C-unwind" fn(usize, usize, usize, isize);
type Push = unsafe extern "C-unwind" fn(usize, usize, usize, usize);
type Wait = unsafe extern "C-unwind" fn(usize, usize, usize);
type Run = unsafe extern "C-unwind" fn(usize, u32);

static ORIGINAL_PUSH: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_WAIT: AtomicUsize = AtomicUsize::new(0);
static SLIDE: AtomicUsize = AtomicUsize::new(0);
static PURE: AtomicUsize = AtomicUsize::new(0);
/// Address of the name "Water Update" in the loaded exe.
static WATER_NAME_LOADED: AtomicUsize = AtomicUsize::new(0);
/// `internal_spawn` and `internal_enqueue` of libtbb, and the path in use.
static TBB_SPAWN: AtomicUsize = AtomicUsize::new(0);
static TBB_ENQUEUE: AtomicUsize = AtomicUsize::new(0);
static QUEUE: AtomicBool = AtomicBool::new(false);
/// `job_queue=measure`: the path changes every `SWITCH_NS`.
static SWITCHING: AtomicBool = AtomicBool::new(false);
/// Stack of the thread that pushes the water (low, high), and address of the last water job.
static STACK_LOW: AtomicUsize = AtomicUsize::new(0);
static STACK_HIGH: AtomicUsize = AtomicUsize::new(0);
static WATER_JOB: AtomicUsize = AtomicUsize::new(0);
static DESTROYED: AtomicU32 = AtomicU32::new(0);

/// Sends since the last line: count, total time and longest (ns).
struct Sends {
    count: AtomicU64,
    total: AtomicU64,
    max: AtomicU64,
}

impl Sends {
    const fn new() -> Self {
        Sends { count: AtomicU64::new(0), total: AtomicU64::new(0), max: AtomicU64::new(0) }
    }

    fn add(&self, ns: u64) {
        self.count.fetch_add(1, Relaxed);
        self.total.fetch_add(ns, Relaxed);
        self.max.fetch_max(ns, Relaxed);
    }
}

/// Per path: 0 = original, 1 = queue.
static SENDS: [Sends; 2] = [Sends::new(), Sends::new()];

fn image(a: usize) -> usize {
    a.wrapping_add(SLIDE.load(Relaxed))
}

/// Nanoseconds since the first call (never 0: 0 means "never seen").
fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64 + 1
}

/// Last push and last return of `Wait` per group, for the log only: one slot per hash value, taken over
/// by the last group that comes.
struct Group {
    address: AtomicUsize,
    push: AtomicU64,
    wait: AtomicU64,
}
#[allow(clippy::declare_interior_mutable_const)]
const NO_GROUP: Group = Group { address: AtomicUsize::new(0), push: AtomicU64::new(0), wait: AtomicU64::new(0) };
static GROUPS: [Group; 64] = [NO_GROUP; 64];

fn group_slot(group: usize) -> &'static Group {
    &GROUPS[(group >> 4 ^ group >> 10) % GROUPS.len()]
}

fn note(group: usize, wait: bool) {
    let g = group_slot(group);
    if g.address.swap(group, Relaxed) != group {
        g.push.store(0, Relaxed);
        g.wait.store(0, Relaxed);
    }
    if wait { &g.wait } else { &g.push }.store(now(), Relaxed);
}

/// Name given at the last push of a job, by address: it outlives the job's memory.
struct Name {
    job: AtomicUsize,
    name: AtomicUsize,
}
#[allow(clippy::declare_interior_mutable_const)]
const NO_NAME: Name = Name { job: AtomicUsize::new(0), name: AtomicUsize::new(0) };
static NAMES: [Name; 1024] = [NO_NAME; 1024];

fn name_slot(job: usize) -> &'static Name {
    &NAMES[(job >> 3 ^ job >> 13) % NAMES.len()]
}

fn note_name(job: usize, name: usize) {
    let n = name_slot(job);
    n.name.store(name, Relaxed);
    n.job.store(job, Relaxed);
}

/// The task this thread is running: job, group read before starting, and whether its code was called.
#[derive(Clone, Copy)]
struct Current {
    job: usize,
    group: usize,
    started: bool,
}
const IDLE: Current = Current { job: 0, group: 0, started: false };
thread_local! {
    static CURRENT: Cell<Current> = const { Cell::new(IDLE) };
}

/// "12.0 µs ago", or "unknown".
fn ago(when: u64, now: u64) -> String {
    if when == 0 {
        return "unknown".into();
    }
    format!("{:.1} µs ago", now.saturating_sub(when) as f64 / 1000.0)
}

/// Frame times of a period, from one water push to the next, per send path.
struct Frames {
    last: u64,
    total: [u64; 2],
    times: [Vec<u32>; 2],
}

impl Frames {
    const fn new() -> Self {
        Frames { last: 0, total: [0; 2], times: [Vec::new(), Vec::new()] }
    }

    /// A frame starts at `t`; the one before used `path`. Returns (seconds played, text) when the
    /// period of that path is over. A pause does not count.
    fn frame(&mut self, t: u64, path: usize) -> Option<(f64, String)> {
        let before = std::mem::replace(&mut self.last, t);
        let time = t.saturating_sub(before);
        if before == 0 || time == 0 || time >= PAUSE_NS {
            return None;
        }
        let (times, total) = (&mut self.times[path], &mut self.total[path]);
        times.push(time as u32);
        *total += time;
        if *total < PERIOD_NS {
            return None;
        }
        times.sort_unstable();
        let n = times.len();
        let rank = |p: usize| times[(n * p).div_ceil(100).max(1) - 1] as f64 / 1e6;
        let seconds = *total as f64 / 1e9;
        let text = format!(
            "{n} frames ({:.1} per second), mean {:.2} ms, median {:.2}, 99% under {:.2}, max {:.2}",
            n as f64 / seconds,
            1e3 * seconds / n as f64,
            rank(50),
            rank(99),
            rank(100)
        );
        times.clear();
        *total = 0;
        Some((seconds, text))
    }
}

static FRAMES: Mutex<Frames> = Mutex::new(Frames::new());

fn path_name(queue: bool) -> &'static str {
    if queue { "queue" } else { "original" }
}

fn sends_line(queue: bool, seconds: f64, n: u64, total: u64, max: u64) -> String {
    format!(
        "jobs: {} path, {n} sends in {seconds:.0} s of play, mean {:.2} µs, max {:.1} µs, {:.3}% of the time",
        path_name(queue),
        total as f64 / n.max(1) as f64 / 1e3,
        max as f64 / 1e3,
        100.0 * total as f64 / 1e9 / seconds
    )
}

/// Replaces the exe's import `internal_spawn`: same arguments, through the queue when asked.
unsafe extern "C-unwind" fn send(arena: usize, task: usize, link: usize) {
    let start = now();
    let queue = QUEUE.load(Relaxed);
    if queue {
        let f: Enqueue = std::mem::transmute(TBB_ENQUEUE.load(Relaxed));
        f(arena, task, link, 0);
    } else {
        let f: Spawn = std::mem::transmute(TBB_SPAWN.load(Relaxed));
        f(arena, task, link);
    }
    SENDS[queue as usize].add(now().saturating_sub(start));
}

unsafe fn word(a: usize) -> usize {
    std::ptr::read_volatile(a as *const usize)
}

/// Counts the finished frame, writes the line of a finished period, and changes path when asked.
fn new_frame() {
    let t = now();
    let path = QUEUE.load(Relaxed) as usize;
    let period = FRAMES.lock().ok().and_then(|mut f| f.frame(t, path));
    if let Some((seconds, frames)) = period {
        let s = &SENDS[path];
        let (n, total, max) = (s.count.swap(0, Relaxed), s.total.swap(0, Relaxed), s.max.swap(0, Relaxed));
        log(&format!("{}; {frames}", sends_line(path == 1, seconds, n, total, max)));
    }
    if SWITCHING.load(Relaxed) {
        QUEUE.store(t / SWITCH_NS % 2 == 0, Relaxed);
    }
}

/// The push of a job, noted for the log. The water, pushed once per frame, gives the frame times.
unsafe extern "C-unwind" fn push(job: usize, group: usize, name: usize, id: usize) {
    if name != 0 && name == WATER_NAME_LOADED.load(Relaxed) {
        if STACK_HIGH.load(Relaxed) == 0 {
            let high = pthread_get_stackaddr_np(pthread_self());
            STACK_LOW.store(high.saturating_sub(pthread_get_stacksize_np(pthread_self())), Relaxed);
            STACK_HIGH.store(high, Relaxed);
        }
        WATER_JOB.store(job, Relaxed);
        new_frame();
    }
    note(group, false);
    note_name(job, name);
    let f: Push = std::mem::transmute(ORIGINAL_PUSH.load(Relaxed));
    f(job, group, name, id)
}

unsafe extern "C-unwind" fn wait(group: usize, name: usize, id: usize) {
    let f: Wait = std::mem::transmute(ORIGINAL_WAIT.load(Relaxed));
    f(group, name, id);
    note(group, true);
}

/// Where a job is: the main thread's stack, the address of the last "Water Update".
fn place(job: usize) -> &'static str {
    if job == WATER_JOB.load(Relaxed) {
        "at the water job's address"
    } else if (STACK_LOW.load(Relaxed)..STACK_HIGH.load(Relaxed)).contains(&job) {
        "on the main thread's stack, not at the water job's address"
    } else {
        "not on the main thread's stack"
    }
}

/// Runs the job, or returns `false` without touching it if it is destroyed: the entry to call is
/// `pure`. The entry is read only once, so the one checked is the one called.
unsafe fn run(job: usize, pure: usize, number: impl FnOnce() -> u32) -> bool {
    let entry = word(word(job) + 0x10);
    if entry == pure {
        return false;
    }
    CURRENT.with(|c| c.set(Current { started: true, ..c.get() }));
    std::ptr::write_volatile((job + JOB_TASK) as *mut usize, 0);
    std::ptr::write_volatile((job + JOB_GROUP) as *mut usize, 0);
    let f: Run = std::mem::transmute(entry);
    f(job, number());
    true
}

/// Printable C text, 64 bytes at most. None if empty or unreadable.
fn text(start: usize, read: &dyn Fn(usize) -> Option<u64>) -> Option<String> {
    let mut s = String::new();
    'text: while start != 0 && s.len() < 64 {
        let Some(w) = read(start.wrapping_add(s.len())) else { break };
        for b in w.to_le_bytes() {
            if !(0x20..0x7f).contains(&b) {
                break 'text;
            }
            s.push(b as char);
        }
    }
    (!s.is_empty()).then_some(s)
}

/// Name, group and id of a job. `read` returns None for an unreadable address. The name noted at the
/// last push from this address is given when it differs: the memory was overwritten, or another job
/// took the place.
pub(super) fn describe(job: usize, read: &dyn Fn(usize) -> Option<u64>) -> String {
    let field = |d: usize| read(job.wrapping_add(d)).unwrap_or(0) as usize;
    let name = text(field(JOB_NAME), read);
    let slot = name_slot(job);
    let pushed = (slot.job.load(Relaxed) == job).then(|| text(slot.name.load(Relaxed), read)).flatten();
    let pushed = match pushed {
        Some(p) if name.as_ref() != Some(&p) => format!(", last pushed from this address as \"{p}\""),
        _ => String::new(),
    };
    format!(
        "job {job:#x} \"{}\"{pushed} ({}), group {:#x}, id {:#x}",
        name.as_deref().unwrap_or("?"),
        place(job),
        field(JOB_GROUP),
        field(JOB_ID)
    )
}

/// Last push and last return of `Wait` of a group, for the log.
fn times(group: usize) -> String {
    let (g, t) = (group_slot(group), now());
    let known = group != 0 && g.address.load(Relaxed) == group;
    let (p, w) = if known { (g.push.load(Relaxed), g.wait.load(Relaxed)) } else { (0, 0) };
    format!("last push to the group {}, last return of Wait {}", ago(p, t), ago(w, t))
}

/// For the crash handler: the job of the current thread, and what the safety net saw before.
pub(super) fn current(read: &dyn Fn(usize) -> Option<u64>) -> String {
    let net = format!("{} path, {} destroyed job(s) skipped before", path_name(QUEUE.load(Relaxed)), DESTROYED.load(Relaxed));
    match CURRENT.try_with(Cell::get) {
        Ok(c) if c.job != 0 => format!(
            "jobs: this thread was {}: {}, group when it started {:#x}, {}; {net}",
            if c.started { "running a game job" } else { "about to start a game job, probably destroyed" },
            describe(c.job, read),
            c.group,
            times(c.group)
        ),
        _ => format!("jobs: this thread was not running a game job; {net}"),
    }
}

/// Replaces `JobTask::execute`.
unsafe extern "C-unwind" fn execute(task: usize) -> usize {
    let job = word(task + 8);
    let number = || {
        // Thread variable descriptor: its first word is the function that returns the address.
        let d = image(THREAD_NUMBER);
        let f: unsafe extern "C" fn(usize) -> *const u32 = std::mem::transmute(word(d));
        *f(d)
    };
    // A job that waits can run another one on the same thread: the old one is put back afterwards.
    let before = CURRENT.with(|c| c.replace(Current { job, group: 0, started: false }));
    CURRENT.with(|c| c.set(Current { group: word(job + JOB_GROUP), ..c.get() }));
    if !run(job, PURE.load(Relaxed), number) {
        report(job);
    }
    CURRENT.with(|c| c.set(before));
    0
}

#[cold]
unsafe fn report(job: usize) {
    let n = DESTROYED.fetch_add(1, Relaxed) + 1;
    if n > MAX_LINES {
        return;
    }
    log(&format!(
        "jobs: task skipped, its job is already destroyed (no. {n}, {} path): {}; {}, thread {:?}",
        path_name(QUEUE.load(Relaxed)),
        describe(job, &|p| super::plantage::lire_u64(p)),
        times(word(job + JOB_GROUP)),
        std::thread::current().id()
    ));
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Path {
    Queue,
    Original,
    Measure,
}

/// `job_queue=on|off|measure` (last occurrence), on by default.
fn path(cfg: &str) -> Path {
    match cfg.lines().filter_map(|l| l.trim().strip_prefix("job_queue=")).last().map(str::trim) {
        Some("off") => Path::Original,
        // The switching follows the water push, located in arm64 only.
        Some("measure") if cfg!(target_arch = "aarch64") => Path::Measure,
        _ => Path::Queue,
    }
}

/// Finds the two send functions of libtbb, if it is the version that was read.
unsafe fn find_tbb(handle: *mut c_void) -> Result<(), String> {
    let version = dlsym(handle, TBB_VERSION.as_ptr());
    if version.is_null() {
        return Err("libtbb not found".into());
    }
    let version: extern "C" fn() -> i32 = std::mem::transmute(version);
    if version() != TBB_INTERFACE {
        return Err(format!("unexpected libtbb (interface {})", version()));
    }
    let (s, e) = (dlsym(handle, SPAWN.as_ptr()), dlsym(handle, ENQUEUE.as_ptr()));
    if s.is_null() || e.is_null() {
        return Err("send functions of libtbb not found".into());
    }
    TBB_SPAWN.store(s as usize, Relaxed);
    TBB_ENQUEUE.store(e as usize, Relaxed);
    Ok(())
}

pub unsafe fn install(mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    now();
    if let Err(e) = redirect(mh, slide, path(&cfg)) {
        log(&format!("jobs: original path kept: {e}"));
    }
    if cfg!(target_arch = "x86_64") {
        return Err("safety net not ported to x86_64".into());
    }
    safety_net(slide)
}

unsafe fn redirect(mh: *const macho::MachHeader64, slide: isize, path: Path) -> Result<(), String> {
    find_tbb(RTLD_DEFAULT)?;
    QUEUE.store(path != Path::Original, Relaxed);
    let symbol = format!("_{}", SPAWN.to_str().unwrap_or_default());
    match macho::hook_import(mh, slide, &symbol, send as *const () as usize)? {
        0 => Err("import not found or not writable in the exe".into()),
        n => {
            log(&format!(
                "jobs: {} ({n} import(s))",
                match path {
                    Path::Queue => "sent through the queue, without the libtbb race",
                    Path::Original => "original path, measured (job_queue=off)",
                    Path::Measure => "queue and original path in turn (job_queue=measure)",
                }
            ));
            SWITCHING.store(path == Path::Measure, Relaxed);
            Ok(())
        }
    }
}

unsafe fn safety_net(slide: isize) -> Result<(), String> {
    SLIDE.store(slide as usize, Relaxed);
    for f in FUNCTIONS {
        if fnv(std::slice::from_raw_parts(image(f.address) as *const u8, f.size)) != f.fingerprint {
            return Err(format!("unknown exe ({}), safety net not installed", f.name));
        }
    }
    let pure = word(image(PURE_ENTRY));
    if pure == 0 {
        return Err("pure virtual entry not found, safety net not installed".into());
    }
    PURE.store(pure, Relaxed);
    patch::write_code(image(EXECUTE.address), &patch::jump(execute as *const () as usize))?;
    log("jobs: a task whose job is already destroyed will be skipped and logged");
    patch::hook_with_trampoline_publie(image(WAIT.address), PROLOGUE, wait as *const () as usize, &ORIGINAL_WAIT)?;
    WATER_NAME_LOADED.store(image(WATER_NAME), Relaxed);
    patch::hook_with_trampoline_publie(image(PUSH.address), PROLOGUE, push as *const () as usize, &ORIGINAL_PUSH)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting() {
        assert_eq!(path(""), Path::Queue);
        assert_eq!(path("job_queue=off\n"), Path::Original);
        assert_eq!(path("job_queue=off\njob_queue=on"), Path::Queue);
        #[cfg(target_arch = "aarch64")]
        assert_eq!(path("job_queue=measure"), Path::Measure);
    }

    unsafe extern "C-unwind" fn real(job: usize, number: u32) {
        *((job + 0x28) as *mut usize) = 100 + number as usize;
    }
    unsafe extern "C-unwind" fn pure(_: usize, _: u32) {
        panic!("pure entry called");
    }

    /// A live job runs (task and group cleared, thread number passed); a destroyed one does not and
    /// keeps its fields.
    #[test]
    fn live_or_destroyed() {
        let (r, p) = ([1usize, 2, real as *const () as usize], [1usize, 2, pure as *const () as usize]);
        let mut j = [r.as_ptr() as usize, 7, 8, 9, 10, 0];
        assert!(unsafe { run(j.as_mut_ptr() as usize, p[2], || 3) });
        assert_eq!(j[1..], [0, 0, 9, 10, 103]);
        let mut j = [p.as_ptr() as usize, 7, 8, 9, 10, 0];
        assert!(!unsafe { run(j.as_mut_ptr() as usize, p[2], || unreachable!()) });
        assert_eq!(j[1..], [7, 8, 9, 10, 0]);
    }

    #[test]
    fn description() {
        let name = b"Water Update\0\0\0\0";
        let j = [0usize, 0, 0xabc0, name.as_ptr() as usize, 0x12, 0];
        let read = |a: usize| Some(unsafe { std::ptr::read_unaligned(a as *const u64) });
        let d = describe(j.as_ptr() as usize, &read);
        assert!(d.contains("\"Water Update\" (") && d.ends_with("group 0xabc0, id 0x12"), "{d}");
        assert!(describe(0x5000, &|_| None).contains("\"?\" (not on the main thread's stack), group 0x0"));
    }

    /// The name noted at the push serves when the job's memory says nothing any more; the crash line
    /// names the thread's job.
    #[test]
    fn name_after_overwrite() {
        let read = |a: usize| (a >= 0x10000).then(|| unsafe { std::ptr::read_unaligned(a as *const u64) });
        let mut j = [0usize, 0, 0, c"Terrain View Render".as_ptr() as usize, 7];
        let at = j.as_mut_ptr() as usize;
        note_name(at, j[3]);
        assert!(!describe(at, &read).contains("last pushed"));
        unsafe { std::ptr::write_volatile((at + JOB_NAME) as *mut usize, 3) };
        let d = describe(at, &read);
        assert!(d.contains("\"?\", last pushed from this address as \"Terrain View Render\""), "{d}");
        assert!(current(&read).contains("was not running a game job"));
        CURRENT.with(|c| c.set(Current { job: at, group: 0, started: false }));
        let d = current(&read);
        CURRENT.with(|c| c.set(IDLE));
        assert!(d.contains("about to start") && d.contains("Terrain View Render"), "{d}");
    }

    /// Frames of 10 ms and one of 20; a two-minute pause stays out of the period.
    #[test]
    fn frames_per_period() {
        let (mut f, mut t) = (Frames::new(), 1u64);
        assert_eq!(f.frame(t, 1), None);
        let mut end = None;
        for k in 0..5_999 {
            t += if k == 5_000 { 20_000_000 } else { 10_000_000 };
            if k == 3_000 {
                assert_eq!(f.frame(t + 120_000_000_000, 1), None);
                t += 120_000_000_000 + 10_000_000;
            }
            end = f.frame(t, 1);
            assert_eq!(end.is_some(), k == 5_998, "{k}");
        }
        let (s, l) = end.unwrap();
        assert!((s - 60.0).abs() < 0.001, "{s}");
        assert_eq!(l, "5999 frames (100.0 per second), mean 10.00 ms, median 10.00, 99% under 10.00, max 20.00");
        assert!(sends_line(true, 60.0, 1000, 600_000, 9_000).ends_with("1000 sends in 60 s of play, mean 0.60 µs, max 9.0 µs, 0.001% of the time"));
    }

    const GAME: &str = "Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS";

    /// TBB's `task_arena_base`, as the game fills it (`0x1008cad68`).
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

    struct Tbb {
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
        /// Sends `n` linked tasks, like `SpawnList` (`0x1008caf0c`), through the redirection.
        unsafe fn send(&self, n: usize) {
            let t: Vec<usize> = (0..n).map(|_| self.task()).collect();
            for p in t.windows(2) {
                *((p[0] - 8) as *mut usize) = p[1];
            }
            *((t[n - 1] - 8) as *mut usize) = 0;
            send(&self.arena as *const Arena as usize, t[0], t[n - 1] - 8);
        }
    }

    /// The two tests below share `DONE` and the path in use.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// With the game's libtbb: single tasks and lists, all run exactly once when the wait returns.
    #[test]
    fn queue_of_the_game_libtbb() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let Some(b) = tbb() else { return };
            QUEUE.store(true, Relaxed);
            for round in 0..2_000 {
                let before = DONE.load(Relaxed);
                let n = 1 + round % 17;
                b.send(1);
                b.send(n);
                b.send(1);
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
            for queue in [false, true] {
                QUEUE.store(queue, Relaxed);
                let (mut delays, mut rounds, mut early) = ([0f64; 64], 0usize, 0u64);
                let start = Instant::now();
                while start.elapsed().as_secs() < 20 {
                    let before = DONE.load(Relaxed);
                    let t = Instant::now();
                    let us = || t.elapsed().as_nanos() as f64 / 1e3;
                    b.send(1);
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
                    b.send(1);
                    (b.wait)(&b.arena);
                    if DONE.load(Relaxed) - before != 2 {
                        early += 1;
                        // The next send wakes a thread, which runs the forgotten task.
                        b.send(1);
                        while DONE.load(Relaxed) - before < 3 {
                            std::thread::yield_now();
                        }
                    }
                    rounds += 1;
                }
                println!("{} path: {rounds} rounds, {early} waits returned too early", path_name(queue));
                assert!(!queue || early == 0);
            }
        }
    }

    /// What the log adds to each push and each run (without the send itself).
    /// `cargo test --release log_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn log_cost() {
        let n = 5_000_000u64;
        let t = Instant::now();
        for k in 0..n as usize {
            let start = now();
            note(0x4000, false);
            note_name(0x1000 + 8 * (k & 63), k);
            SENDS[0].add(now() - start);
        }
        let push = t.elapsed().as_nanos() as f64 / n as f64;
        let t = Instant::now();
        for k in 1..=n as usize {
            let before = CURRENT.with(|c| c.replace(Current { job: k, group: 0, started: false }));
            CURRENT.with(|c| c.set(Current { started: true, ..std::hint::black_box(c.get()) }));
            CURRENT.with(|c| c.set(before));
        }
        println!("push: {push:.0} ns, run: {:.1} ns", t.elapsed().as_nanos() as f64 / n as f64);
    }

    /// Installed exe: functions, water name, and prologues without relative instructions.
    #[test]
    fn exe_arm64() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join(GAME).join("Civ6_Exe_Child");
        let Ok(b) = std::fs::read(p) else { return };
        let t = macho::tranche_arm64(&b).expect("arm64 slice");
        // __TEXT starts at the beginning of the slice, at 0x100000000.
        let bytes = |a: usize, n: usize| &t[a - 0x1_0000_0000..a - 0x1_0000_0000 + n];
        for f in FUNCTIONS {
            assert_eq!(fnv(bytes(f.address, f.size)), f.fingerprint, "{}", f.name);
        }
        assert_eq!(bytes(WATER_NAME, 13), b"Water Update\0");
        for f in [&PUSH, &WAIT] {
            for i in bytes(f.address, PROLOGUE).chunks(4) {
                let i = u32::from_le_bytes(i.try_into().unwrap());
                assert_ne!(i & 0x1f00_0000, 0x1000_0000, "adr/adrp");
                assert_ne!(i & 0x1c00_0000, 0x1400_0000, "branch");
                assert_ne!(i & 0x3b00_0000, 0x1800_0000, "relative ldr");
            }
        }
        assert!(patch::jump(0).len() <= PROLOGUE && EXECUTE.size >= PROLOGUE);
    }
}
