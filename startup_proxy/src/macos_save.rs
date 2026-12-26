//! Saves compressed by several threads under macOS (`parallel_saves=on|off`, on by default).
//!
//! The autosave of every turn is written on the Game Core thread, and nearly all of its time is one
//! `deflate`: about 0.7 s per turn on an M4 Pro at turn 107, 83 cities, during which the turn stands still.
//!
//! The exe's stream that compresses (constructor `0x1008c0368`, write `0x1008c060c`, end `0x1008c03a0` in arm64)
//! calls the system's zlib through the imports `deflateInit_`, `deflate` and `deflateEnd`. They are replaced for
//! this class only, recognised by its layout: its 64 KB output buffer directly follows its `z_stream`, at the
//! default level. The data is cut in blocks of 128 KB, compressed in parallel at the same level, each with the 32 KB
//! before it as dictionary, and joined into one ordinary zlib stream (as pigz does). The game waits for the end as
//! before: the save holds the state of the same moment, and any version of the game reads it. The compressed bytes
//! differ from those of a single thread, the content does not. As in the game, the stream ends with a
//! `Z_SYNC_FLUSH`: no final block, no checksum.
//!
//! No address of the game is used: the same code serves both architectures.
//!
//! Autosaves are left out while `background_saves` is on or on `verify` (macos_save_background.rs, which shares these
//! imports): there the bytes must be the game's.

use super::journal::log;
use super::macho;
use super::options::lire;
use super::salon_texte::actif_off;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

#[path = "macos_save_background.rs"]
mod background;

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
    fn deflateInit2_(s: *mut ZStream, level: c_int, method: c_int, bits: c_int, memory: c_int, strategy: c_int, version: *const c_char, size: c_int) -> c_int;
    fn deflateSetDictionary(s: *mut ZStream, dictionary: *const u8, len: c_uint) -> c_int;
    fn deflate(s: *mut ZStream, flush: c_int) -> c_int;
    fn deflateEnd(s: *mut ZStream) -> c_int;
    fn deflateBound(s: *mut ZStream, len: c_ulong) -> c_ulong;
    fn zlibVersion() -> *const c_char;
}

extern "C" {
    fn pthread_set_qos_class_self_np(class: c_uint, relative: c_int) -> c_int;
}
const USER_INITIATED: c_uint = 0x19;

const Z_NO_FLUSH: c_int = 0;
const Z_SYNC_FLUSH: c_int = 2;
const Z_OK: c_int = 0;
const Z_STREAM_ERROR: c_int = -2;
const Z_DEFLATED: c_int = 8;
const DEFAULT_LEVEL: c_int = -1;

/// Output buffer of the game's class, right after its `z_stream`.
const GAME_BUFFER: c_uint = 0x1_0000;
const BLOCK: usize = 128 * 1024;
const WINDOW: usize = 32 * 1024;
/// Saves logged per launch.
const MAX_LINES: u32 = 5;
static LINES: AtomicU32 = AtomicU32::new(0);
/// `parallel_saves`: without it, only autosaves in the background are ours.
static PARALLEL: AtomicBool = AtomicBool::new(true);

/// One block as raw deflate data, ending on a byte boundary, for the next one to follow.
fn compress(dictionary: &[u8], data: &[u8]) -> Vec<u8> {
    unsafe { raw_deflate(dictionary, data) }.unwrap_or_else(|| stored(data))
}

unsafe fn raw_deflate(dictionary: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let mut s: ZStream = std::mem::zeroed();
    let size = std::mem::size_of::<ZStream>() as c_int;
    if deflateInit2_(&mut s, DEFAULT_LEVEL, Z_DEFLATED, -15, 8, 0, zlibVersion(), size) != Z_OK {
        return None;
    }
    let mut ok = dictionary.is_empty() || deflateSetDictionary(&mut s, dictionary.as_ptr(), dictionary.len() as c_uint) == Z_OK;
    let mut out = Vec::with_capacity(deflateBound(&mut s, data.len() as c_ulong) as usize + 64);
    if ok {
        s.next_in = data.as_ptr();
        s.avail_in = data.len() as c_uint;
        s.next_out = out.as_mut_ptr();
        s.avail_out = out.capacity() as c_uint;
        ok = deflate(&mut s, Z_SYNC_FLUSH) == Z_OK && s.avail_in == 0 && s.avail_out != 0;
        out.set_len(out.capacity() - s.avail_out as usize);
    }
    deflateEnd(&mut s);
    ok.then_some(out)
}

/// Uncompressed deflate blocks, should zlib refuse.
fn stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    for p in data.chunks(0xffff) {
        let n = p.len() as u16;
        out.push(0);
        out.extend(n.to_le_bytes());
        out.extend((!n).to_le_bytes());
        out.extend(p);
    }
    out
}

type Task = Box<dyn FnOnce() + Send>;

/// The threads, started by the first save and then kept asleep.
fn pool() -> &'static Mutex<Sender<Task>> {
    static POOL: OnceLock<Mutex<Sender<Task>>> = OnceLock::new();
    POOL.get_or_init(|| {
        let (send, receive) = channel::<Task>();
        let receive = Arc::new(Mutex::new(receive));
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(2)).clamp(1, 8) {
            let receive = receive.clone();
            let _ = std::thread::Builder::new().name("BGE save".into()).spawn(move || {
                unsafe { pthread_set_qos_class_self_np(USER_INITIATED, 0) };
                loop {
                    let task = receive.lock().map(|r| r.recv());
                    match task {
                        Ok(Ok(task)) => task(),
                        _ => return,
                    }
                }
            });
        }
        Mutex::new(send)
    })
}

/// A stream being written by the game.
#[derive(Default)]
struct Stream {
    /// The 32 KB before `block`.
    dictionary: Vec<u8>,
    block: Vec<u8>,
    sent: Vec<Receiver<Vec<u8>>>,
    /// The whole zlib stream, once finished, and how much of it the game has taken.
    out: Option<(Vec<u8>, usize)>,
    began: Option<Instant>,
    len: usize,
}

impl Stream {
    fn write(&mut self, mut data: &[u8]) {
        self.began.get_or_insert_with(Instant::now);
        self.len += data.len();
        while !data.is_empty() {
            if self.block.len() == BLOCK {
                self.send();
            }
            let n = data.len().min(BLOCK - self.block.len());
            self.block.reserve_exact(if self.block.is_empty() && !self.sent.is_empty() { BLOCK } else { 0 });
            self.block.extend_from_slice(&data[..n]);
            data = &data[n..];
        }
    }

    fn send(&mut self) {
        let block = std::mem::take(&mut self.block);
        let next = block[block.len() - WINDOW..].to_vec();
        let dictionary = std::mem::replace(&mut self.dictionary, next);
        let (send, receive) = channel();
        let task: Task = Box::new(move || {
            let _ = send.send(compress(&dictionary, &block));
        });
        // A pool without threads gives the task back: done here.
        let refused = match pool().lock() {
            Ok(p) => p.send(task).err().map(|e| e.0),
            Err(e) => e.into_inner().send(task).err().map(|e| e.0),
        };
        if let Some(task) = refused {
            task();
        }
        self.sent.push(receive);
    }

    /// `None` if a block was lost: the stream cannot be completed.
    fn finish(&mut self) -> Option<Vec<u8>> {
        let last = compress(&self.dictionary, &self.block);
        let mut out = vec![0x78, 0x9c];
        let blocks = std::mem::take(&mut self.sent);
        let count = blocks.len() + 1;
        for bytes in blocks.into_iter().map(|r| r.recv().ok()).chain([Some(last)]) {
            out.extend_from_slice(&bytes?);
        }
        if count > 8 && LINES.fetch_add(1, Relaxed) < MAX_LINES {
            let ms = self.began.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1e3);
            log(&format!("saves: {} bytes compressed to {} in {count} blocks, {ms:.0} ms with the writing of the game state", self.len, out.len()));
        }
        Some(out)
    }
}

/// The game's streams, by the address of their `z_stream`.
static STREAMS: Mutex<Option<HashMap<usize, Stream>>> = Mutex::new(None);

fn streams<T>(f: impl FnOnce(&mut HashMap<usize, Stream>) -> T) -> T {
    f(STREAMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

unsafe extern "C" fn init(s: *mut ZStream, level: c_int, version: *const c_char, size: c_int) -> c_int {
    let ours = !s.is_null()
        && level == DEFAULT_LEVEL
        && size as usize == std::mem::size_of::<ZStream>()
        && (*s).avail_out == GAME_BUFFER
        && (*s).next_out as usize == s as usize + size as usize;
    if ours {
        if let Some(result) = background::init(s) {
            return result;
        }
    }
    if !ours || !PARALLEL.load(Relaxed) || background::autosave() {
        return deflateInit_(s, level, version, size);
    }
    (*s).total_in = 0;
    (*s).total_out = 0;
    (*s).msg = std::ptr::null();
    (*s).state = std::ptr::null_mut();
    streams(|m| m.insert(s as usize, Stream::default()));
    Z_OK
}

unsafe extern "C" fn run(s: *mut ZStream, flush: c_int) -> c_int {
    if let Some(result) = background::run(s, flush) {
        return result;
    }
    if !PARALLEL.load(Relaxed) || background::autosave() {
        return deflate(s, flush);
    }
    // Taken out of the table meanwhile: other threads may write other streams.
    let Some(mut stream) = streams(|m| m.remove(&(s as usize))) else { return deflate(s, flush) };
    let result = step(&mut stream, &mut *s, flush);
    streams(|m| m.insert(s as usize, stream));
    result
}

/// `deflate` as zlib documents it, for the two ways the game calls it.
unsafe fn step(stream: &mut Stream, s: &mut ZStream, flush: c_int) -> c_int {
    if s.avail_in != 0 {
        if s.next_in.is_null() || stream.out.is_some() {
            return Z_STREAM_ERROR;
        }
        stream.write(std::slice::from_raw_parts(s.next_in, s.avail_in as usize));
        s.next_in = s.next_in.add(s.avail_in as usize);
        s.total_in += s.avail_in as c_ulong;
        s.avail_in = 0;
    }
    match flush {
        Z_NO_FLUSH => return Z_OK,
        Z_SYNC_FLUSH => {}
        _ => return Z_STREAM_ERROR,
    }
    if stream.out.is_none() {
        let Some(out) = stream.finish() else {
            log("saves: a block was lost, the save is incomplete");
            return Z_STREAM_ERROR;
        };
        stream.out = Some((out, 0));
    }
    let Some((out, taken)) = &mut stream.out else { return Z_STREAM_ERROR };
    let n = (out.len() - *taken).min(s.avail_out as usize);
    std::ptr::copy_nonoverlapping(out.as_ptr().add(*taken), s.next_out, n);
    *taken += n;
    s.next_out = s.next_out.add(n);
    s.avail_out -= n as c_uint;
    s.total_out += n as c_ulong;
    Z_OK
}

unsafe extern "C" fn end(s: *mut ZStream) -> c_int {
    if let Some(result) = background::end(s) {
        return result;
    }
    match streams(|m| m.remove(&(s as usize))) {
        Some(_) => Z_OK,
        None => deflateEnd(s),
    }
}

pub unsafe fn install(mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) {
        return Err("not installed (actif=off)".into());
    }
    let background = background::install(mh, slide, &cfg).unwrap_or_else(|e| {
        log(&e);
        false
    });
    let parallel = cfg.lines().filter_map(|l| l.trim().strip_prefix("parallel_saves=")).last().map(str::trim) != Some("off");
    PARALLEL.store(parallel, Relaxed);
    if !parallel && !background {
        log("saves: compressed by one thread (parallel_saves=off)");
        return Ok(());
    }
    // `init` last: until it is in place, no stream is ours and the two others pass everything on.
    for (name, hook) in [("_deflateEnd", end as *const () as usize), ("_deflate", run as *const () as usize), ("_deflateInit_", init as *const () as usize)] {
        if macho::hook_import(mh, slide, name, hook)? == 0 {
            return Err(format!("import {name} not found or not writable in the exe"));
        }
    }
    log(match (parallel, background) {
        (true, false) => "saves: compressed by several threads",
        (true, true) => "saves: compressed by several threads, but not the autosaves",
        _ => "saves: compressed by one thread (parallel_saves=off)",
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" {
        fn inflateInit_(s: *mut ZStream, version: *const c_char, size: c_int) -> c_int;
        fn inflate(s: *mut ZStream, flush: c_int) -> c_int;
        fn inflateEnd(s: *mut ZStream) -> c_int;
    }

    /// The game's class: the `z_stream`, then its buffer.
    #[repr(C)]
    struct Game {
        s: ZStream,
        buffer: [u8; GAME_BUFFER as usize],
    }

    /// Writes `pieces` the way the game does and returns the joined chunks.
    fn save(pieces: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        unsafe {
            let mut g: Box<Game> = Box::new(std::mem::zeroed());
            let (s, b) = (&raw mut g.s, g.buffer.as_mut_ptr());
            (*s).next_out = b;
            (*s).avail_out = GAME_BUFFER;
            assert_eq!(init(s, -1, zlibVersion(), std::mem::size_of::<ZStream>() as c_int), Z_OK);
            for p in pieces {
                (*s).next_in = p.as_ptr();
                (*s).avail_in = p.len() as c_uint;
                run(s, Z_NO_FLUSH);
                assert_ne!((*s).avail_out, 0);
            }
            run(s, Z_SYNC_FLUSH);
            while (*s).avail_out == 0 {
                out.extend(std::slice::from_raw_parts(b, GAME_BUFFER as usize));
                (*s).next_out = b;
                (*s).avail_out = GAME_BUFFER;
                run(s, Z_SYNC_FLUSH);
            }
            assert_eq!(end(s), Z_OK);
            out.extend(std::slice::from_raw_parts(b, (GAME_BUFFER - (*s).avail_out) as usize));
        }
        out
    }

    /// Everything the stream gives: it has no end mark.
    fn read(compressed: &[u8], len: usize) -> Vec<u8> {
        let mut out = vec![0; len + 1];
        unsafe {
            let mut s: ZStream = std::mem::zeroed();
            assert_eq!(inflateInit_(&mut s, zlibVersion(), std::mem::size_of::<ZStream>() as c_int), Z_OK);
            s.next_in = compressed.as_ptr();
            s.avail_in = compressed.len() as c_uint;
            s.next_out = out.as_mut_ptr();
            s.avail_out = out.len() as c_uint;
            assert_eq!(inflate(&mut s, Z_SYNC_FLUSH), Z_OK);
            assert_eq!(s.avail_in, 0);
            out.truncate(s.total_out as usize);
            inflateEnd(&mut s);
        }
        out
    }

    /// Half text, half noise, so that both kinds of block occur.
    fn data(len: usize) -> Vec<u8> {
        let mut x = 1u32;
        (0..len)
            .map(|i| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if i / 50_000 % 2 == 0 { b"city plot unit "[i % 15] } else { (x >> 24) as u8 }
            })
            .collect()
    }

    /// For tests that use `PARALLEL`, or the hooks of the autosave.
    pub static ONE: Mutex<()> = Mutex::new(());

    #[test]
    fn read_back() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        for len in [0, 1, 1000, WINDOW, BLOCK - 1, BLOCK, BLOCK + 1, 2 * BLOCK, 3_000_001] {
            let d = data(len);
            assert!(read(&save(&[&d]), len) == d, "{len} at once");
            let pieces: Vec<&[u8]> = d.chunks(4099).collect();
            assert!(read(&save(&pieces), len) == d, "{len} in pieces");
        }
    }

    #[test]
    fn stored_blocks() {
        for len in [1, 0xffff, 0x1_0000, 200_000] {
            let d = data(len);
            let mut z = vec![0x78, 0x9c];
            z.extend(stored(&d));
            assert!(read(&z, len) == d, "{len}");
        }
    }

    #[test]
    fn other_streams_untouched() {
        unsafe {
            let mut s: ZStream = std::mem::zeroed();
            let mut out = [0u8; 100];
            s.next_out = out.as_mut_ptr();
            s.avail_out = 100;
            assert_eq!(init(&mut s, 6, zlibVersion(), std::mem::size_of::<ZStream>() as c_int), Z_OK);
            assert!(!s.state.is_null());
            s.next_in = b"abc".as_ptr();
            s.avail_in = 3;
            assert_eq!(run(&mut s, Z_SYNC_FLUSH), Z_OK);
            end(&mut s);
            assert_eq!(read(&out[..s.total_out as usize], 3), b"abc");
        }
    }
}
