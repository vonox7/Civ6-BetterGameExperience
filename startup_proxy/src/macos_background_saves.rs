//! The autosave written by a thread of its own under macOS (`background_saves=on|off|verify`, off by default).
//!
//! The game writes the autosave of every turn on the Game Core thread, all in one go: it serializes into a buffer in
//! memory (`0x101312efc`), compressing the game state on the way with a single `deflate` stream (`0x10131b408`), then
//! creates the file under its final name and writes the buffer at once (`0x101323010`; no checksum, no seek, no `fsync`,
//! no rename). Nearly all of that time is `deflate`.
//!
//! With `on`, `deflate` only copies its input during an autosave (`0x101324a60`), and the game's buffer gets a
//! placeholder instead of the compressed chunks. When the game writes the buffer, the state is complete and nothing of it
//! belongs to the game any more: a thread compresses the copy the way the game does (same zlib, same level, same 64 KB
//! chunks), puts it in the placeholder's place, writes all to a temporary file of the same folder and renames it. The
//! file is the same byte for byte: what `deflate` gives does not depend on how its input is cut (see the tests).
//!
//! The game goes on as if the file were written. What could notice waits for the thread: the next autosave (before it
//! deletes old ones), any request to save or load (`0x101310d04`), listing the folder (`opendir`), quitting. Until the
//! rename, the final name is absent or holds the old file, never a part of the new one. If the thread fails, the player
//! gets a message in the game, and all later saves are written by the game, which reports errors itself.
//!
//! With `verify`, the game writes its file itself, as without this option. The thread builds ours in
//! `BetterGameExperience/save_check` and logs whether the two are equal. The player's files are only read.
//!
//! Manual saves, quicksaves and what is sent over the network stay as they are. arm64 and x86_64; the addresses in these
//! comments are those of arm64, `X86` has the others. All functions relied on are checked whole (FNV-1a) at the start.

use super::journal::{data_dir, log};
use super::options::{lire, publier, rendre, LuaCFn};
use super::salon_texte::actif_off;
use super::{macho, patch};
use std::cell::Cell;
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CStr, OsStr};
use std::fs::File;
use std::io::{Error, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[repr(C)]
struct ZStream {
    next_in: *const u8,
    avail_in: c_uint,
    total_in: c_ulong,
    next_out: *mut u8,
    avail_out: c_uint,
    total_out: c_ulong,
    msg: *const c_char,
    state: *mut c_void,
    zalloc: *mut c_void,
    zfree: *mut c_void,
    opaque: *mut c_void,
    data_type: c_int,
    adler: c_ulong,
    reserved: c_ulong,
}

#[link(name = "z")]
extern "C" {
    fn deflateInit_(s: *mut ZStream, level: c_int, version: *const c_char, size: c_int) -> c_int;
    fn deflate(s: *mut ZStream, flush: c_int) -> c_int;
    fn deflateEnd(s: *mut ZStream) -> c_int;
    fn zlibVersion() -> *const c_char;
}

const Z_NO_FLUSH: c_int = 0;
const Z_SYNC_FLUSH: c_int = 2;
const Z_OK: c_int = 0;
const DEFAULT_LEVEL: c_int = -1;
/// Output buffer of the game's compressing stream, right after its `z_stream`.
const GAME_BUFFER: c_uint = 0x1_0000;

struct Function {
    address: usize,
    size: usize,
    /// FNV-1a 64 of the whole body.
    print: u64,
    /// Whole instructions copied into the trampoline, none relative, at least as long as the jump (16 bytes on arm64, 14
    /// on x86_64); 0: not replaced.
    prologue: usize,
}

const fn replaced(address: usize, size: usize, print: u64, prologue: usize) -> Function {
    Function { address, size, print, prologue }
}

const fn relied_on(address: usize, size: usize, print: u64) -> Function {
    Function { address, size, print, prologue: 0 }
}

struct Exe {
    /// Writes the autosave of the turn: deletes an old one, requests the save and carries it out before it returns.
    autosave: Function,
    /// Writes the compressed game state to a stream in memory.
    state: Function,
    /// Opens a file for its object. 0: done.
    open: Function,
    /// Writes a buffer to the file of an object. 0: done.
    write: Function,
    /// Every request to save, load or list goes through here.
    request: Function,
    /// Not replaced, only relied on: writing the file, serialization and its parts, the compressing stream, the calls
    /// below them down to `fwrite`, the stream in memory, opening a file.
    relied_on: [Function; 9],
    /// Where the requested save goes. 1: a local file.
    location: usize,
    /// The import that lists a folder.
    opendir: &'static str,
}

impl Exe {
    fn functions(&self) -> impl Iterator<Item = &Function> {
        [&self.autosave, &self.state, &self.open, &self.write, &self.request].into_iter().chain(&self.relied_on)
    }
}

#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
const ARM: Exe = Exe {
    autosave: replaced(0x1_0132_4a60, 0x6b4, 0xd482_1ffa_be66_e2aa, 16),
    state: replaced(0x1_0131_b408, 0xfc, 0x3008_1302_ee48_1ee4, 16),
    open: replaced(0x1_0089_a664, 0x58, 0xbf00_5eb1_f237_fec5, 16),
    write: replaced(0x1_0089_a7c0, 0x50, 0xb843_75a0_c670_529b, 16),
    request: replaced(0x1_0131_0d04, 0x734, 0x02ef_a549_08df_0cec, 16),
    relied_on: [
        relied_on(0x1_0132_3010, 0x410, 0x24e3_7a43_eba3_f7e4),
        relied_on(0x1_0131_2efc, 0xa74, 0xaa1b_db56_0b79_7fd5),
        relied_on(0x1_0131_3970, 0x1ac, 0x5c47_f19a_f819_b8b1),
        relied_on(0x1_0131_3b1c, 0xe8, 0xfaf3_fb0d_1c61_6f5e),
        relied_on(0x1_008c_0368, 0x3cc, 0x3e30_bca3_3077_d291),
        relied_on(0x1_008c_72ec, 0xb4, 0x1093_3056_b8d9_8335),
        relied_on(0x1_0026_824c, 0x180, 0x78da_614e_74d2_8eef),
        relied_on(0x1_0089_bc10, 0xb0, 0x857b_272a_68f7_7fcd),
        relied_on(0x1_008c_7018, 0x154, 0xba47_0c24_5632_9891),
    ],
    location: 0x1_0e42_8610,
    opendir: "_opendir",
};

/// The same functions, in the same order. Here each prologue ends elsewhere: 16 bytes would cut an instruction of all but
/// `open`.
#[cfg_attr(target_arch = "aarch64", allow(dead_code))]
const X86: Exe = Exe {
    autosave: replaced(0x1_013b_7c60, 0x800, 0xb209_434f_5337_f5ef, 20),
    state: replaced(0x1_013a_dd70, 0xf0, 0xa4a4_d740_ab17_c24c, 15),
    open: replaced(0x1_0093_b6b0, 0x50, 0x9d59_f90c_a64b_1e27, 16),
    write: replaced(0x1_0093_b810, 0x40, 0xd5ec_23e0_93ea_ddf0, 17),
    request: replaced(0x1_013a_2d00, 0x820, 0x69eb_d9de_d781_f99a, 20),
    relied_on: [
        relied_on(0x1_013b_5f20, 0x480, 0xe3ce_708d_b636_0254),
        relied_on(0x1_013a_5100, 0xb60, 0x8688_f328_696b_6ab7),
        relied_on(0x1_013a_5c60, 0x170, 0x50cb_fb09_6655_a4c0),
        relied_on(0x1_013a_5dd0, 0xc0, 0xfa5b_d4b6_393b_f6cf),
        relied_on(0x1_0096_2610, 0x370, 0x22e3_1d83_a823_2ddd),
        relied_on(0x1_0096_8ac0, 0x90, 0xdb34_3f43_b341_0212),
        relied_on(0x1_002b_4df0, 0x180, 0x31b4_01d2_2cdb_e18e),
        relied_on(0x1_0093_cdc0, 0xe0, 0xc85c_b059_219a_56c3),
        relied_on(0x1_0096_8830, 0x130, 0xe4a9_abb1_c760_d0a3),
    ],
    location: 0x1_0f24_6890,
    opendir: "_opendir$INODE64",
};

const EXE: &Exe = if cfg!(target_arch = "x86_64") { &X86 } else { &ARM };

/// In a stream in memory: its buffer (address, length).
const STREAM_BUFFER: usize = 8;
/// From the `z_stream` back to the pointer to the stream that the compressing one writes to.
const Z_TO_STREAM: usize = 0x10;
/// In a file object: the game's handle (-1: none), the size of the file.
const FILE_HANDLE: usize = 8;
const FILE_SIZE: usize = 0x20;
/// In a handle: the `FILE`.
const HANDLE_FILE: usize = 0x18;

const MAGIC: [u8; 16] = *b"BGE: state here\0";
/// The placeholder in the game's buffer: one chunk.
const PLACEHOLDER: usize = 4 + MAGIC.len();
/// Reserved for the copy of the state (30 MB at turn 136); untouched pages cost nothing.
const RESERVED: usize = 64 << 20;
/// Larger states are compressed on the game's thread instead of being kept.
const MOST: usize = 512 << 20;
/// Longest wait for the thread.
const PATIENCE: Duration = Duration::from_secs(10);
const MAX_LINES: u32 = 40;

const OFF: u8 = 0;
const ON: u8 = 1;
const VERIFY: u8 = 2;
static MODE: AtomicU8 = AtomicU8::new(OFF);
/// Something went wrong: the game writes its autosaves itself until it is restarted.
static BROKEN: AtomicBool = AtomicBool::new(false);
/// For the player: why an autosave was not written, until the game has shown it.
static NOTICE: Mutex<Option<String>> = Mutex::new(None);
static SLIDE: AtomicUsize = AtomicUsize::new(0);
static LINES: AtomicU32 = AtomicU32::new(0);
static ORIGINAL_AUTOSAVE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_STATE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_OPEN: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_WRITE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_REQUEST: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    fn atexit(f: extern "C" fn()) -> c_int;
    fn fcntl(fd: c_int, command: c_int, ...) -> c_int;
    fn fileno(file: *mut c_void) -> c_int;
    fn fsync(fd: c_int) -> c_int;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn pthread_set_qos_class_self_np(class: c_uint, relative: c_int) -> c_int;
    /// On x86_64 the game reads the folder with the variant for 64-bit file numbers: it must also be opened with it.
    #[cfg_attr(target_arch = "x86_64", link_name = "opendir$INODE64")]
    fn opendir(path: *const c_char) -> *mut c_void;
    fn exit(code: c_int) -> !;
    fn _exit(code: c_int) -> !;
}

fn image(a: usize) -> usize {
    a.wrapping_add(SLIDE.load(Relaxed))
}

unsafe fn read<T: Copy>(a: usize) -> T {
    std::ptr::read_volatile(a as *const T)
}

fn note(text: &str) {
    if LINES.fetch_add(1, Relaxed) < MAX_LINES {
        log(&format!("background saves: {text}"));
    }
}

fn give_up(why: &str) {
    BROKEN.store(true, Relaxed);
    log(&format!("background saves: {why}. The game writes its autosaves itself until it is restarted"));
}

/// An autosave is lost: the player learns it in the game, not only from the log.
fn lost(why: &str) {
    *locked(&NOTICE) = Some(why.to_string());
    give_up(&format!("autosave NOT written, {why}"));
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- The bytes ----

/// The game's compressing stream (`0x1008c060c`, `0x1008c03a0`): the same calls, the same output buffer, the same
/// chunks, each with its length in front.
struct Compressor {
    /// In its own place: zlib's state points back to it.
    s: Box<ZStream>,
    buffer: Box<[u8; GAME_BUFFER as usize]>,
    out: Vec<u8>,
    begun: bool,
}

/// zlib keeps nothing per thread.
unsafe impl Send for Compressor {}

impl Compressor {
    fn new() -> Self {
        Self { s: Box::new(unsafe { std::mem::zeroed() }), buffer: Box::new([0; GAME_BUFFER as usize]), out: Vec::new(), begun: false }
    }

    unsafe fn step(&mut self, flush: c_int) {
        deflate(&mut *self.s, flush);
        while self.s.avail_out == 0 {
            self.chunk(GAME_BUFFER);
            self.s.next_out = self.buffer.as_mut_ptr();
            self.s.avail_out = GAME_BUFFER;
            deflate(&mut *self.s, flush);
        }
    }

    fn chunk(&mut self, len: c_uint) {
        self.out.extend_from_slice(&len.to_le_bytes());
        self.out.extend_from_slice(&self.buffer[..len as usize]);
    }

    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        unsafe {
            if !self.begun {
                self.s.next_out = self.buffer.as_mut_ptr();
                self.s.avail_out = GAME_BUFFER;
                let r = deflateInit_(&mut *self.s, DEFAULT_LEVEL, zlibVersion(), std::mem::size_of::<ZStream>() as c_int);
                if r != Z_OK {
                    return Err(format!("deflateInit: {r}"));
                }
                self.begun = true;
            }
            for piece in data.chunks(1 << 30) {
                self.s.next_in = piece.as_ptr();
                self.s.avail_in = piece.len() as c_uint;
                self.step(Z_NO_FLUSH);
                if self.s.avail_in != 0 {
                    return Err("deflate did not take all of the state".into());
                }
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<u8>, String> {
        // Without any data the game writes nothing at all, which cannot happen here.
        self.write(&[])?;
        unsafe { self.step(Z_SYNC_FLUSH) };
        self.chunk(GAME_BUFFER - self.s.avail_out);
        Ok(std::mem::take(&mut self.out))
    }
}

impl Drop for Compressor {
    fn drop(&mut self) {
        if self.begun {
            unsafe { deflateEnd(&mut *self.s) };
        }
    }
}

/// The game state on its way: kept as it is or, if there is no memory for that, compressed at once.
enum State {
    Raw(Vec<u8>),
    Compressing(Box<Compressor>, Result<(), String>),
    Compressed(Vec<u8>),
}

impl State {
    fn new() -> Self {
        let mut raw = Vec::new();
        let _ = raw.try_reserve_exact(RESERVED);
        Self::Raw(raw)
    }

    fn add(&mut self, data: &[u8]) {
        match self {
            Self::Raw(raw) => {
                if raw.len() + data.len() <= MOST && raw.try_reserve(data.len()).is_ok() {
                    return raw.extend_from_slice(data);
                }
                let mut c = Box::new(Compressor::new());
                let result = c.write(raw).and_then(|()| c.write(data));
                note(&format!("no memory for more than {} bytes of the state, compressed on the game's thread", raw.len()));
                *self = Self::Compressing(c, result);
            }
            Self::Compressing(c, result) => {
                if result.is_ok() {
                    *result = c.write(data);
                }
            }
            Self::Compressed(_) => {}
        }
    }

    /// The chunks of the file.
    fn compress(self) -> Result<Vec<u8>, String> {
        match self {
            Self::Raw(raw) => {
                let mut c = Compressor::new();
                c.write(&raw)?;
                c.finish()
            }
            Self::Compressing(c, result) => {
                result?;
                c.finish()
            }
            Self::Compressed(chunks) => Ok(chunks),
        }
    }

    /// For another thread.
    fn settled(self) -> Result<Self, String> {
        match self {
            Self::Compressing(..) => self.compress().map(Self::Compressed),
            other => Ok(other),
        }
    }
}

/// A whole save: what the game wrote around the game state, and that.
struct Content {
    before: Vec<u8>,
    state: State,
    after: Vec<u8>,
}

impl Content {
    fn build(self) -> Result<Vec<u8>, String> {
        let mut all = self.before;
        all.extend(self.state.compress()?);
        all.extend(self.after);
        Ok(all)
    }
}

// ---- The thread ----

enum Task {
    /// To the open temporary file, then to its final name.
    Replace { file: File, temporary: PathBuf, to: PathBuf },
    /// Compared with what the game wrote: the bytes and the file.
    Compare { game: Vec<u8>, file: Option<PathBuf> },
}

#[derive(Default)]
struct Progress {
    done: bool,
    /// Too late: must not touch the final name any more.
    cancelled: bool,
}

struct Job {
    progress: Mutex<Progress>,
    changed: Condvar,
    /// The folder of the save (device, number).
    folder: Option<(u64, u64)>,
}

/// The save on its way. Locked before its progress, never after it.
static JOB: Mutex<Option<Arc<Job>>> = Mutex::new(None);

/// Both at once: whoever sees that it is done finds no job any more, and a late one never removes the next.
fn finished(job: &Arc<Job>) {
    let mut current = locked(&JOB);
    locked(&job.progress).done = true;
    if current.as_ref().is_some_and(|j| Arc::ptr_eq(j, job)) {
        *current = None;
    }
    job.changed.notify_all();
}

fn folder(path: &Path) -> Option<(u64, u64)> {
    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

/// Waits until no save is on its way. False if that takes too long.
fn wait(what: &str) -> bool {
    let Some(job) = locked(&JOB).clone() else { return true };
    let began = Instant::now();
    let progress = locked(&job.progress);
    let (progress, _) = job.changed.wait_timeout_while(progress, PATIENCE, |p| !p.done).unwrap_or_else(|e| e.into_inner());
    note(&format!("{what} waited {:.0} ms for the autosave", began.elapsed().as_secs_f64() * 1e3));
    progress.done
}

/// Starts the task on a thread, or does it here if there is none.
fn start(content: Content, task: Task) {
    let place = match &task {
        Task::Replace { to, .. } => to.parent().and_then(folder),
        Task::Compare { .. } => None,
    };
    let job = Arc::new(Job { progress: Mutex::default(), changed: Condvar::new(), folder: place });
    *locked(&JOB) = Some(job.clone());
    let work = Arc::new(Mutex::new(Some((content, task))));
    let run = {
        let (work, job) = (work.clone(), job.clone());
        move || {
            let taken = locked(&work).take();
            if let Some((content, task)) = taken {
                carry_out(&job, content, task);
            }
            finished(&job);
        }
    };
    let here = run.clone();
    let thread = std::thread::Builder::new().name("BGE autosave".into()).spawn(move || {
        const USER_INITIATED: c_uint = 0x19;
        unsafe { pthread_set_qos_class_self_np(USER_INITIATED, 0) };
        run();
    });
    if let Err(e) = thread {
        note(&format!("no thread ({e}), written on the game's thread"));
        here();
    }
}

fn carry_out(job: &Job, content: Content, task: Task) {
    let began = Instant::now();
    match task {
        Task::Replace { file, temporary, to } => {
            let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
            match replace(job, content, file, &temporary, &to) {
                Ok((bytes, compressing)) => note(&format!(
                    "{name}: {bytes} bytes in place after {:.0} ms, {compressing:.0} of them compressing",
                    began.elapsed().as_secs_f64() * 1e3
                )),
                Err(e) => {
                    let _ = std::fs::remove_file(&temporary);
                    if locked(&job.progress).cancelled {
                        note(&format!("{name} given up, {e}")); // The player has been told.
                    } else {
                        lost(&format!("{name}: {e}"));
                    }
                }
            }
            sweep(&temporary);
        }
        Task::Compare { game, file } => match compare(content, &game, file.as_deref()) {
            // Always logged, whatever the number of lines.
            Ok(what) => log(&format!("background saves: verify: EQUAL, {what}, {:.0} ms", began.elapsed().as_secs_f64() * 1e3)),
            Err(what) => log(&format!("background saves: verify: DIFFERENT, {what}")),
        },
    }
}

fn replace(job: &Job, content: Content, mut file: File, temporary: &Path, to: &Path) -> Result<(usize, f64), String> {
    let began = Instant::now();
    let all = content.build()?;
    let compressing = began.elapsed().as_secs_f64() * 1e3;
    file.write_all(&all).map_err(|e| format!("write: {e}"))?;
    // The game does without; here it keeps the old file until the new one is on the disk.
    if unsafe { fsync(file.as_raw_fd()) } != 0 {
        return Err(format!("fsync: {}", Error::last_os_error()));
    }
    drop(file);
    let progress = locked(&job.progress);
    if progress.cancelled {
        return Err("too late".into());
    }
    std::fs::rename(temporary, to).map_err(|e| format!("rename: {e}"))?;
    Ok((all.len(), compressing))
}

const PREFIX: &str = "BGE_autosave_";

/// The temporary files of games that were killed, once per launch.
fn sweep(ours: &Path) {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Relaxed) {
        return;
    }
    let Some(files) = ours.parent().and_then(|d| std::fs::read_dir(d).ok()) else { return };
    for path in files.flatten().map(|f| f.path()) {
        let pid = path.file_name().and_then(OsStr::to_str).and_then(|n| n.strip_prefix(PREFIX)?.strip_suffix(".tmp")?.parse::<c_int>().ok());
        const ESRCH: i32 = 3;
        if pid.is_some_and(|pid| pid > 0 && unsafe { kill(pid, 0) } != 0 && Error::last_os_error().raw_os_error() == Some(ESRCH)) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Where two contents first differ, in words.
fn difference(ours: &[u8], theirs: &[u8]) -> Option<String> {
    (ours != theirs).then(|| {
        let at = ours.iter().zip(theirs).position(|(a, b)| a != b).unwrap_or(ours.len().min(theirs.len()));
        format!("{} bytes here, {} from the game, first difference at {at}", ours.len(), theirs.len())
    })
}

fn compare(content: Content, game: &[u8], file: Option<&Path>) -> Result<String, String> {
    let ours = content.build()?;
    let name = file.and_then(Path::file_name).unwrap_or(OsStr::new("autosave")).to_string_lossy().into_owned();
    let folder = data_dir().ok_or("no folder of BetterGameExperience")?.join("save_check");
    let path = folder.join(&name);
    std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, &ours)).map_err(|e| format!("{}: {e}", path.display()))?;
    let written = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some(d) = difference(&written, game) {
        let _ = std::fs::write(folder.join(format!("{name}.game")), game);
        return Err(format!("{name}: {d}; both kept in {}", folder.display()));
    }
    // The game closes its file right after it has written it.
    let file = file.ok_or(format!("{name}: equal in memory, but the game's file is not known"))?;
    let end = Instant::now() + Duration::from_secs(2);
    while std::fs::metadata(file).map_or(0, |m| m.len()) < game.len() as u64 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    let theirs = std::fs::read(file).map_err(|e| format!("{name}: equal in memory, the game's file cannot be read: {e}"))?;
    if let Some(d) = difference(&written, &theirs) {
        return Err(format!("{name}: equal in memory, not to the game's file: {d}"));
    }
    let _ = std::fs::remove_file(&path);
    Ok(format!("{name}, {} bytes", written.len()))
}

// ---- The autosave in progress, on the thread that writes it ----

struct Save {
    /// The game compresses itself, and ours is only compared.
    verify: bool,
    /// The stream in memory while the game state is written to it, and its `z_stream`.
    stream: usize,
    z: usize,
    state: State,
    /// Of the stream, once the state is complete: where the chunks begin and end.
    complete: Option<(usize, usize, usize)>,
    target: Target,
}

enum Target {
    /// The game's own file, written by the game.
    Game,
    /// Temporary file, its path, the final one.
    Ours(File, PathBuf, PathBuf),
}

thread_local! {
    /// Null outside of an autosave.
    static SAVE: Cell<*mut Save> = const { Cell::new(std::ptr::null_mut()) };
}

/// The autosave written by this thread, if any.
unsafe fn current<'a>() -> Option<&'a mut Save> {
    SAVE.with(Cell::get).as_mut()
}

/// Is this thread writing an autosave?
fn autosave() -> bool {
    !SAVE.with(Cell::get).is_null()
}

/// `deflateInit_`. `None`: not the stream of the game state, for zlib.
unsafe fn init(s: *mut ZStream) -> Option<c_int> {
    let save = current()?;
    if save.stream == 0 || save.z != 0 || read::<usize>(s as usize - Z_TO_STREAM) != save.stream {
        return None;
    }
    save.z = s as usize;
    if save.verify {
        return None;
    }
    (*s).total_in = 0;
    (*s).total_out = 0;
    (*s).msg = std::ptr::null();
    (*s).state = std::ptr::null_mut();
    Some(Z_OK)
}

/// `deflate`. `None`: for zlib.
unsafe fn run(s: *mut ZStream, flush: c_int) -> Option<c_int> {
    let save = current().filter(|save| save.z == s as usize)?;
    let s = &mut *s;
    if save.verify {
        // Only what zlib takes: with a full output buffer, the game comes back with the rest.
        let (from, before) = (s.next_in, s.avail_in);
        let result = deflate(s, flush);
        if before != s.avail_in {
            save.state.add(std::slice::from_raw_parts(from, (before - s.avail_in) as usize));
        }
        return Some(result);
    }
    if s.avail_in != 0 {
        save.state.add(std::slice::from_raw_parts(s.next_in, s.avail_in as usize));
    }
    s.next_in = s.next_in.add(s.avail_in as usize);
    s.total_in += s.avail_in as u64;
    s.avail_in = 0;
    if flush == Z_SYNC_FLUSH && s.avail_out == GAME_BUFFER {
        std::ptr::copy_nonoverlapping(MAGIC.as_ptr(), s.next_out, MAGIC.len());
        s.next_out = s.next_out.add(MAGIC.len());
        s.avail_out -= MAGIC.len() as c_uint;
        s.total_out += MAGIC.len() as u64;
    }
    Some(Z_OK)
}

/// `deflateEnd`. `None`: for zlib.
unsafe fn end(s: *mut ZStream) -> Option<c_int> {
    let save = current().filter(|save| save.z == s as usize)?;
    (!save.verify).then_some(Z_OK)
}

/// The game's import of `deflateInit_`. Its compressing stream is known by its layout: the output buffer right after the
/// `z_stream`, at the default level.
unsafe extern "C" fn init_hook(s: *mut ZStream, level: c_int, version: *const c_char, size: c_int) -> c_int {
    let layout = !s.is_null()
        && level == DEFAULT_LEVEL
        && size as usize == std::mem::size_of::<ZStream>()
        && (*s).avail_out == GAME_BUFFER
        && (*s).next_out as usize == s as usize + size as usize;
    let ours = if layout { init(s) } else { None };
    ours.unwrap_or_else(|| deflateInit_(s, level, version, size))
}

unsafe extern "C" fn deflate_hook(s: *mut ZStream, flush: c_int) -> c_int {
    run(s, flush).unwrap_or_else(|| deflate(s, flush))
}

unsafe extern "C" fn end_hook(s: *mut ZStream) -> c_int {
    end(s).unwrap_or_else(|| deflateEnd(s))
}

unsafe extern "C-unwind" fn autosave_hook(turn: usize, b: usize, c: usize, d: usize) -> usize {
    let original: unsafe extern "C-unwind" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(ORIGINAL_AUTOSAVE.load(Acquire));
    let began = Instant::now();
    if !wait("the next autosave") {
        // The job may still hold the lock for its rename, which then comes first.
        let mut late = false;
        if let Some(job) = locked(&JOB).take() {
            let mut progress = locked(&job.progress);
            late = !progress.done;
            progress.cancelled = late;
        }
        if late {
            lost("the last one was not finished after 10 s");
        }
    }
    if BROKEN.load(Relaxed) || autosave() {
        return original(turn, b, c, d);
    }
    let verify = MODE.load(Relaxed) == VERIFY;
    let mut save = Save { verify, stream: 0, z: 0, state: State::new(), complete: None, target: Target::Game };
    SAVE.with(|s| s.set(&mut save));
    let result = original(turn, b, c, d);
    SAVE.with(|s| s.set(std::ptr::null_mut()));
    super::event_speed::slow_log::saved(began);
    if let Target::Ours(_, temporary, _) = save.target {
        let _ = std::fs::remove_file(temporary);
        lost("the game did not hand it over");
    }
    note(&format!("the autosave of turn {} held the game for {:.0} ms", turn as u32, began.elapsed().as_secs_f64() * 1e3));
    result
}

unsafe extern "C-unwind" fn state_hook(stream: usize) -> usize {
    let original: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(ORIGINAL_STATE.load(Acquire));
    let length = stream + STREAM_BUFFER + 8;
    if let Some(save) = current().filter(|s| s.complete.is_none() && s.stream == 0) {
        if read::<u32>(image(EXE.location)) == 1 {
            save.stream = stream;
            let begin = read::<usize>(length);
            let result = original(stream);
            if save.z != 0 {
                save.complete = Some((stream, begin, read::<usize>(length)));
            }
            save.stream = 0;
            save.z = 0;
            return result;
        }
    }
    original(stream)
}

/// Is the placeholder where the state belongs, and nothing else?
fn intact(bytes: &[u8], begin: usize, end: usize) -> bool {
    let place = begin.checked_add(PLACEHOLDER).filter(|&e| e == end).and_then(|_| bytes.get(begin..end));
    place.is_some_and(|p| p[..4] == (MAGIC.len() as u32).to_le_bytes() && p[4..] == MAGIC)
}

/// The path of the file that the object has open.
unsafe fn real_path(object: usize) -> Option<PathBuf> {
    const F_GETPATH: c_int = 50;
    let handle: usize = read(object + FILE_HANDLE);
    if handle == 0 || handle == usize::MAX {
        return None;
    }
    let file: usize = read(handle + HANDLE_FILE);
    if file == 0 {
        return None;
    }
    let mut buffer = [0u8; 1024];
    if fcntl(fileno(file as *mut c_void), F_GETPATH, buffer.as_mut_ptr()) == -1 {
        return None;
    }
    let path = CStr::from_bytes_until_nul(&buffer).ok()?;
    Some(PathBuf::from(OsStr::from_bytes(path.to_bytes())))
}

/// Disk space for the save before the game is told that it is written. False only if the disk is full.
fn reserve(file: &File, bytes: usize) -> bool {
    #[repr(C)]
    struct FStore {
        flags: c_uint,
        from: c_int,
        offset: i64,
        length: i64,
        allocated: i64,
    }
    const F_PREALLOCATE: c_int = 42;
    const F_ALLOCATEALL: c_uint = 4;
    const F_PEOFPOSMODE: c_int = 3;
    const FULL: [i32; 2] = [28, 69]; // ENOSPC, EDQUOT
    let mut f = FStore { flags: F_ALLOCATEALL, from: F_PEOFPOSMODE, offset: 0, length: bytes as i64, allocated: 0 };
    let r = unsafe { fcntl(file.as_raw_fd(), F_PREALLOCATE, &mut f as *mut FStore) };
    r != -1 || !Error::last_os_error().raw_os_error().is_some_and(|e| FULL.contains(&e))
}

/// Lets the game create a temporary file in the folder of `path`: it converts its paths itself.
unsafe fn open_temporary(object: usize, path: *const u32, original: unsafe extern "C-unwind" fn(usize, *const u32) -> u32, state: usize) -> Option<Target> {
    let len = (0..1024).find(|&i| *path.add(i) == 0)?;
    let path = std::slice::from_raw_parts(path, len);
    let begin = path.iter().rposition(|&c| c == '/' as u32 || c == '\\' as u32)? + 1;
    let name: String = path[begin..].iter().map(|&c| char::from_u32(c).filter(|c| c.is_ascii() && !c.is_ascii_control())).collect::<Option<_>>()?;
    if !name.ends_with(".Civ6Save") {
        return None;
    }
    let temporary = format!("{PREFIX}{}.tmp", std::process::id());
    let wide: Vec<u32> = path[..begin].iter().copied().chain(temporary.chars().map(|c| c as u32)).chain([0]).collect();
    if original(object, wide.as_ptr()) != 0 {
        return None;
    }
    let real = real_path(object).filter(|p| p.file_name() == Some(OsStr::new(&temporary)))?;
    let file = std::fs::OpenOptions::new().write(true).open(&real).ok();
    let Some(file) = file.filter(|f| reserve(f, state / 4 + (1 << 20))) else {
        let _ = std::fs::remove_file(&real);
        return None;
    };
    let to = real.with_file_name(name);
    Some(Target::Ours(file, real, to))
}

unsafe extern "C-unwind" fn open_hook(object: usize, path: *const u32) -> u32 {
    let original: unsafe extern "C-unwind" fn(usize, *const u32) -> u32 = std::mem::transmute(ORIGINAL_OPEN.load(Acquire));
    if let Some(save) = current().filter(|s| !s.verify && matches!(s.target, Target::Game)) {
        if let Some((stream, begin, end)) = save.complete {
            // All that can go wrong with the content comes before any file is opened: opening the final name empties an
            // older save. An error here makes the game report the save as failed, and it leaves its files alone.
            let [data, len] = read::<[usize; 2]>(stream + STREAM_BUFFER);
            if data == 0 || !intact(std::slice::from_raw_parts(data as *const u8, len), begin, end) {
                save.complete = None;
                lost("the game state is not where it should be");
                return 1;
            }
            let size = match &save.state {
                State::Raw(raw) => raw.len(),
                _ => RESERVED,
            };
            let mut state = std::mem::replace(&mut save.state, State::Compressed(Vec::new())).settled();
            if state.is_ok() {
                if let Some(target) = open_temporary(object, path, original, size) {
                    save.target = target;
                } else {
                    note("no temporary file, written on the game's thread");
                    state = state.and_then(State::compress).map(State::Compressed);
                }
            }
            match state {
                Ok(state) => save.state = state,
                Err(e) => {
                    save.complete = None;
                    lost(&e);
                    return 1;
                }
            }
            if matches!(save.target, Target::Ours(..)) {
                return 0;
            }
        }
    }
    // Closes the temporary file first, if one is open.
    original(object, path)
}

/// `buffer`: address and length.
unsafe extern "C-unwind" fn write_hook(object: usize, buffer: *const [usize; 2]) -> u32 {
    let original: unsafe extern "C-unwind" fn(usize, *const [usize; 2]) -> u32 = std::mem::transmute(ORIGINAL_WRITE.load(Acquire));
    let Some(save) = current() else { return original(object, buffer) };
    let Some((_, begin, end)) = save.complete.filter(|c| c.0 + STREAM_BUFFER == buffer as usize) else { return original(object, buffer) };
    save.complete = None;
    let state = std::mem::replace(&mut save.state, State::Compressed(Vec::new()));
    let bytes = std::slice::from_raw_parts((*buffer)[0] as *const u8, (*buffer)[1]);
    let content = |state| Content { before: bytes[..begin].to_vec(), state, after: bytes[end..].to_vec() };
    if save.verify {
        let result = original(object, buffer);
        if result == 0 && begin <= end && end <= bytes.len() {
            match state.settled() {
                Ok(state) => start(content(state), Task::Compare { game: bytes.to_vec(), file: real_path(object) }),
                Err(e) => log(&format!("background saves: verify: {e}")),
            }
        }
        return result;
    }
    let target = std::mem::replace(&mut save.target, Target::Game);
    let failure = if !intact(bytes, begin, end) {
        "the game state is not where it should be".to_string()
    } else {
        match target {
            Target::Ours(file, temporary, to) => {
                start(content(state), Task::Replace { file, temporary, to });
                return 0;
            }
            Target::Game => match content(state).build() {
                Ok(all) => return original(object, &[all.as_ptr() as usize, all.len()]),
                Err(e) => e,
            },
        }
    };
    if let Target::Ours(_, temporary, _) = target {
        let _ = std::fs::remove_file(temporary);
    }
    lost(&failure);
    // The game would delete an empty file, and with it an older save of this name.
    *((object + FILE_SIZE) as *mut usize) = 1;
    1
}

unsafe extern "C-unwind" fn request_hook(a: usize, b: usize, c: usize, d: usize, e: usize) -> usize {
    let original: unsafe extern "C-unwind" fn(usize, usize, usize, usize, usize) -> usize = std::mem::transmute(ORIGINAL_REQUEST.load(Acquire));
    wait("a save or load");
    original(a, b, c, d, e)
}

unsafe extern "C" fn opendir_hook(path: *const c_char) -> *mut c_void {
    if !path.is_null() {
        let place = locked(&JOB).as_ref().and_then(|j| j.folder);
        if place.is_some() && place == folder(Path::new(OsStr::from_bytes(CStr::from_ptr(path).to_bytes()))) {
            wait("listing the saves");
        }
    }
    opendir(path)
}

extern "C" fn at_exit() {
    wait("quitting");
}

/// Before the game takes itself apart.
unsafe extern "C" fn exit_hook(code: c_int) -> ! {
    at_exit();
    exit(code)
}

unsafe extern "C" fn fast_exit_hook(code: c_int) -> ! {
    at_exit();
    _exit(code)
}

// ---- The message in the game ----

/// The panel with the lines at the top of the screen that the game uses for gossip and lost connections, in single player
/// too. The block calls the panel's own function: the game's event for such a line, sent by a script while others are
/// handled, left the game waiting for its own locks for ever.
pub const PANEL: &str = "statusmessagepanel.lua";
const NOTICE_BLOCK: &str = r#"
-- BetterGameExperience: an autosave that could not be written (startup_proxy/src/macos_background_saves.rs).
if Civ6Proxy_AutosaveLost ~= nil then
	local function Show()
		local why = Civ6Proxy_AutosaveLost();
		if why ~= nil and why ~= "" then
			OnStatusMessage("[COLOR_RED]BGE - An autosave was NOT written (" .. why .. "). Please save the game yourself. From now on the game writes its autosaves without BGE.[ENDCOLOR]", 20, ReportingStatusTypes.DEFAULT);
		end
	end
	for _, name in ipairs({ "LocalPlayerTurnBegin", "GameCoreEventPublishComplete" }) do
		if Events[name] ~= nil then Events[name].Add(function() pcall(Show); end); end
	end
end
"#;

/// Why an autosave was lost, once; "" if there is nothing to tell.
unsafe extern "C-unwind" fn autosave_lost(l: *mut c_void) -> c_int {
    let why = locked(&NOTICE).take().unwrap_or_default();
    // Into a line of the interface: no markup from a file name or a system message.
    rendre(l, &why.replace(['[', ']'], " "))
}

const NATIVES: [(LuaCFn, &str); 1] = [(autosave_lost, "Civ6Proxy_AutosaveLost\0")];

/// The panel with the message, only with the option on.
pub unsafe fn panel_lua(l: *mut c_void, source: &[u8]) -> Option<Vec<u8>> {
    if MODE.load(Relaxed) == OFF {
        return None;
    }
    if !publier(l, &NATIVES) {
        log("background saves: no message in the game, a lost autosave is only logged");
        return None;
    }
    Some([source, NOTICE_BLOCK.as_bytes()].concat())
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn mode(cfg: &str) -> u8 {
    match cfg.lines().filter_map(|l| l.trim().strip_prefix("background_saves=")).last().map(str::trim) {
        Some("on") => ON,
        Some("verify") => VERIFY,
        _ => OFF,
    }
}

pub unsafe fn install(mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    let mode = mode(&cfg);
    if mode == OFF || actif_off(&cfg) {
        return Ok(());
    }
    SLIDE.store(slide as usize, Relaxed);
    for f in EXE.functions() {
        if fnv(std::slice::from_raw_parts(image(f.address) as *const u8, f.size)) != f.print {
            return Err(format!("not installed, unknown version of the game ({:#x})", f.address));
        }
    }
    // Outside of an autosave, all of them pass everything on.
    for (name, hook) in [
        ("_deflateEnd", end_hook as *const () as usize),
        ("_deflate", deflate_hook as *const () as usize),
        ("_deflateInit_", init_hook as *const () as usize),
        (EXE.opendir, opendir_hook as *const () as usize),
        ("_exit", exit_hook as *const () as usize),
        ("__exit", fast_exit_hook as *const () as usize),
    ] {
        if macho::hook_import(mh, slide, name, hook)? == 0 {
            return Err(format!("not installed, import {name} not found or not writable in the exe"));
        }
    }
    // Quitting through AppKit.
    atexit(at_exit);
    MODE.store(mode, Relaxed);
    // The autosave last: until it is in place, the others pass everything on.
    for (f, hook, original) in [
        (&EXE.request, request_hook as *const () as usize, &ORIGINAL_REQUEST),
        (&EXE.write, write_hook as *const () as usize, &ORIGINAL_WRITE),
        (&EXE.open, open_hook as *const () as usize, &ORIGINAL_OPEN),
        (&EXE.state, state_hook as *const () as usize, &ORIGINAL_STATE),
        (&EXE.autosave, autosave_hook as *const () as usize, &ORIGINAL_AUTOSAVE),
    ] {
        patch::hook_with_trampoline_publie(image(f.address), f.prologue, hook, original)?;
    }
    log(match mode {
        VERIFY => "background saves: verify, the game writes its autosaves itself and ours are compared with them",
        _ => "background saves: on, autosaves are compressed and written by a thread of their own",
    });
    Ok(())
}

#[cfg(test)]
#[path = "macos_background_saves_tests.rs"]
mod tests;
