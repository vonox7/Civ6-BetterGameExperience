//! A game that saves as Civ 6 does, with our functions in the places of the hooks. With `BGE_TEST_SAVES=<folder>`, the
//! saves of that folder (read only) are written again through all of it and compared byte by byte.

use super::*;
use std::sync::atomic::AtomicI32;

extern "C" {
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fclose(file: *mut c_void) -> c_int;
    fn fwrite(data: *const u8, size: usize, n: usize, file: *mut c_void) -> usize;
    fn inflateInit_(s: *mut ZStream, version: *const c_char, size: c_int) -> c_int;
    fn inflate(s: *mut ZStream, flush: c_int) -> c_int;
    fn inflateEnd(s: *mut ZStream) -> c_int;
}

/// The hooks' state is shared: one test at a time.
static ONE: Mutex<()> = Mutex::new(());
static PLACE: AtomicU32 = AtomicU32::new(1);
/// 0: works, 1: the temporary file cannot be opened, 2: the buffer changes after the file was opened, 3: the game opens the
/// file and never writes it.
static TROUBLE: AtomicI32 = AtomicI32::new(0);
static TEMPORARY: AtomicU32 = AtomicU32::new(0);

/// `Serialization::MemoryOStream`.
#[repr(C)]
struct Memory {
    table: usize,
    data: *const u8,
    len: usize,
    bytes: Vec<u8>,
}

impl Memory {
    fn write(&mut self, data: &[u8]) {
        self.bytes.extend_from_slice(data);
        (self.data, self.len) = (self.bytes.as_ptr(), self.bytes.len());
    }
}

/// The compressing stream of the exe.
#[repr(C)]
struct Compressing {
    table: usize,
    to: *mut Memory,
    flags: [u8; 8],
    z: ZStream,
    buffer: [u8; GAME_BUFFER as usize],
}

const NEW_Z: usize = std::mem::size_of::<ZStream>();

impl Compressing {
    unsafe fn new(to: *mut Memory) -> Box<Self> {
        let mut c: Box<Self> = Box::new(std::mem::zeroed());
        c.to = to;
        c
    }

    /// `0x1008c060c`
    unsafe fn write(&mut self, data: &[u8]) {
        let s = &raw mut self.z;
        if self.flags[1] == 0 {
            (*s).next_out = self.buffer.as_mut_ptr();
            (*s).avail_out = GAME_BUFFER;
            init_hook(s, -1, zlibVersion(), NEW_Z as c_int);
            self.flags[1] = 1;
        }
        (*s).next_in = data.as_ptr();
        (*s).avail_in = data.len() as c_uint;
        self.step(Z_NO_FLUSH);
    }

    unsafe fn step(&mut self, flush: c_int) {
        let s = &raw mut self.z;
        deflate_hook(s, flush);
        while (*s).avail_out == 0 {
            (*self.to).write(&GAME_BUFFER.to_le_bytes());
            (*self.to).write(&self.buffer);
            (*s).next_out = self.buffer.as_mut_ptr();
            (*s).avail_out = GAME_BUFFER;
            deflate_hook(s, flush);
        }
    }

    /// `0x1008c03a0`
    unsafe fn end(&mut self) {
        self.step(Z_SYNC_FLUSH);
        end_hook(&raw mut self.z);
        let n = GAME_BUFFER - self.z.avail_out;
        (*self.to).write(&n.to_le_bytes());
        (*self.to).write(&self.buffer[..n as usize]);
    }
}

struct Game {
    before: Vec<u8>,
    raw: Vec<u8>,
    after: Vec<u8>,
    path: PathBuf,
    /// Length of the n-th piece of the state.
    piece: fn(usize) -> usize,
    /// What the write of the file gave.
    result: Option<u32>,
}
thread_local!(static GAME: Cell<*mut Game> = const { Cell::new(std::ptr::null_mut()) });

unsafe extern "C-unwind" fn game_state(memory: usize) -> usize {
    let game = &*GAME.with(Cell::get);
    let mut c = Compressing::new(memory as *mut Memory);
    let (mut rest, mut n) = (&game.raw[..], 0);
    while !rest.is_empty() {
        let (now, later) = rest.split_at((game.piece)(n).clamp(1, rest.len()));
        c.write(now);
        rest = later;
        n += 1;
    }
    c.end();
    0
}

unsafe extern "C-unwind" fn game_autosave(_: usize, _: usize, _: usize, _: usize) -> usize {
    let game = &mut *GAME.with(Cell::get);
    let mut m = Memory { table: 0, data: std::ptr::null(), len: 0, bytes: Vec::new() };
    m.write(&game.before);
    state_hook(&raw mut m as usize);
    m.write(&game.after);
    let mut object = [0usize; 8];
    object[1] = usize::MAX;
    let path: Vec<u32> = game.path.to_str().unwrap().chars().map(|c| c as u32).chain([0]).collect();
    let this = object.as_mut_ptr() as usize;
    game.result = Some(3);
    if open_hook(this, path.as_ptr()) == 0 {
        match TROUBLE.load(Relaxed) {
            2 => m.bytes[game.before.len() + 5] ^= 1,
            3 => {
                game_close(this);
                return 0;
            }
            _ => {}
        }
        game.result = Some(write_hook(this, (&raw const m.data).cast()));
        game_close(this);
    }
    0
}

unsafe fn game_close(object: usize) {
    let handle = (object + FILE_HANDLE) as *mut usize;
    if *handle != usize::MAX {
        let h = Box::from_raw(*handle as *mut [usize; 4]);
        fclose(h[3] as *mut c_void);
        *handle = usize::MAX;
    }
}

unsafe extern "C-unwind" fn game_open(object: usize, path: *const u32) -> u32 {
    game_close(object);
    let path: String = (0..).map(|i| *path.add(i)).take_while(|&c| c != 0).map(|c| char::from_u32(c).unwrap()).collect();
    if path.ends_with(".tmp") {
        TEMPORARY.fetch_add(1, Relaxed);
        if TROUBLE.load(Relaxed) == 1 {
            return 1;
        }
    }
    let file = fopen(std::ffi::CString::new(path).unwrap().as_ptr(), c"wb".as_ptr());
    if file.is_null() {
        return 1;
    }
    *((object + FILE_HANDLE) as *mut usize) = Box::into_raw(Box::new([0usize, 0, 0, file as usize])) as usize;
    0
}

unsafe extern "C-unwind" fn game_write(object: usize, buffer: *const [usize; 2]) -> u32 {
    let handle = *((object + FILE_HANDLE) as *const usize) as *const [usize; 4];
    let [data, len] = *buffer;
    (fwrite(data as *const u8, 1, len, (*handle)[3] as *mut c_void) != len) as u32
}

unsafe extern "C-unwind" fn game_request(a: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
    a
}

fn hooks(mode: u8) {
    SLIDE.store((&raw const PLACE as usize).wrapping_sub(EXE.location), Relaxed);
    MODE.store(mode, Relaxed);
    BROKEN.store(false, Relaxed);
    *locked(&NOTICE) = None;
    PLACE.store(1, Relaxed);
    TROUBLE.store(0, Relaxed);
    TEMPORARY.store(0, Relaxed);
    LINES.store(MAX_LINES, Relaxed);
    ORIGINAL_AUTOSAVE.store(game_autosave as *const () as usize, Relaxed);
    ORIGINAL_STATE.store(game_state as *const () as usize, Relaxed);
    ORIGINAL_OPEN.store(game_open as *const () as usize, Relaxed);
    ORIGINAL_WRITE.store(game_write as *const () as usize, Relaxed);
    ORIGINAL_REQUEST.store(game_request as *const () as usize, Relaxed);
}

/// A folder of its own, removed at the end. The log goes there too.
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let f = std::env::temp_dir().join(format!("bge_background_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&f).unwrap();
        std::env::set_var("BGE_DYLIBS", f.join("dylib"));
        Self(f.canonicalize().unwrap())
    }
    fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.retain(|n| n != "RolloverProxy.log");
        v.sort();
        v
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn autosave_of(game: &mut Game) {
    GAME.with(|g| g.set(game));
    unsafe { autosave_hook(1, 0, 0, 0) };
}

/// Text and noise in turns.
fn data(len: usize) -> Vec<u8> {
    let mut x = 7u32;
    (0..len)
        .map(|i| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if i / 50_000 % 3 != 0 { b"city plot unit "[(i + (x >> 30) as usize) % 15] } else { (x >> 24) as u8 }
        })
        .collect()
}

fn game(folder: &Folder, name: &str, len: usize) -> Game {
    Game { before: b"CIV6 header".to_vec(), raw: data(len), after: b"the end".to_vec(), path: folder.0.join(name), piece: |_| 4, result: None }
}

/// What the game itself writes.
fn plain(game: &mut Game) -> Vec<u8> {
    BROKEN.store(true, Relaxed);
    autosave_of(game);
    BROKEN.store(false, Relaxed);
    assert_eq!(game.result, Some(0));
    let bytes = std::fs::read(&game.path).unwrap();
    std::fs::remove_file(&game.path).unwrap();
    bytes
}

const PIECES: [fn(usize) -> usize; 5] =
    [|_| usize::MAX, |_| 65536, |_| 4, |n| 1 + n.wrapping_mul(2_654_435_761) % 16, |n| if n % 4 == 0 { 1 + n.wrapping_mul(40_503) % 100_000 } else { 1 + n % 8 }];

#[test]
fn same_file() {
    let _one = locked(&ONE);
    let folder = Folder::new("same");
    hooks(ON);
    for len in [1, 1000, 65536, 3_000_001] {
        let mut g = game(&folder, "AutoSave_0001.Civ6Save", len);
        let expected = plain(&mut g);
        for piece in PIECES {
            g.piece = piece;
            let before = TEMPORARY.load(Relaxed);
            autosave_of(&mut g);
            assert!(wait("test"));
            assert_eq!(g.result, Some(0));
            assert_eq!(TEMPORARY.load(Relaxed), before + 1);
            assert!(std::fs::read(&g.path).unwrap() == expected, "{len}");
        }
        assert_eq!(folder.files(), ["AutoSave_0001.Civ6Save"]);
    }
}

/// Last chunk just full, empty or nearly so: noise of all lengths around it.
#[test]
fn chunk_borders() {
    let _one = locked(&ONE);
    let folder = Folder::new("borders");
    hooks(ON);
    let noise: Vec<u8> = data(150_000 * 3).chunks(50_000).step_by(3).flatten().copied().collect();
    for len in 65_480..65_540 {
        let mut g = game(&folder, "AutoSave_0001.Civ6Save", 0);
        g.raw = noise[..len].to_vec();
        g.piece = |_| 999;
        let expected = plain(&mut g);
        autosave_of(&mut g);
        assert!(wait("test"));
        assert!(std::fs::read(&g.path).unwrap() == expected, "{len}");
    }
}

#[test]
fn several_in_a_row() {
    let _one = locked(&ONE);
    let folder = Folder::new("row");
    hooks(ON);
    let mut g = game(&folder, "x", 2_000_000);
    let expected = plain(&mut g);
    for i in 0..5 {
        g.path = folder.0.join(format!("AutoSave_{i:04}.Civ6Save"));
        autosave_of(&mut g);
        // The one before is complete.
        assert!(i == 0 || std::fs::read(folder.0.join(format!("AutoSave_{:04}.Civ6Save", i - 1))).unwrap() == expected);
    }
    // A request to load, and listing the folder, wait too.
    unsafe { request_hook(0, 2, 0, 0, 0) };
    assert_eq!(folder.files().len(), 5);
    autosave_of(&mut g);
    let path = std::ffi::CString::new(folder.0.to_str().unwrap()).unwrap();
    assert!(!unsafe { opendir_hook(path.as_ptr()) }.is_null());
    assert!(locked(&JOB).is_none());
    assert!(std::fs::read(&g.path).unwrap() == expected);
}

#[test]
fn no_temporary_file() {
    let _one = locked(&ONE);
    let folder = Folder::new("direct");
    hooks(ON);
    let mut g = game(&folder, "AutoSave_0001.Civ6Save", 1_000_000);
    let expected = plain(&mut g);
    TROUBLE.store(1, Relaxed);
    autosave_of(&mut g);
    assert_eq!(g.result, Some(0));
    assert!(locked(&JOB).is_none());
    assert!(std::fs::read(&g.path).unwrap() == expected);
}

/// The rename fails (a folder has the name): nothing broken stays, and the game takes over.
#[test]
fn failed_write() {
    let _one = locked(&ONE);
    let folder = Folder::new("failed");
    hooks(ON);
    let mut g = game(&folder, "AutoSave_0001.Civ6Save", 1_000_000);
    let expected = plain(&mut g);
    std::fs::create_dir(&g.path).unwrap();
    autosave_of(&mut g);
    assert!(wait("test"));
    assert!(BROKEN.load(Relaxed));
    let notice = locked(&NOTICE).take().unwrap();
    assert!(notice.starts_with("AutoSave_0001.Civ6Save: rename: "), "{notice}");
    assert_eq!(folder.files(), ["AutoSave_0001.Civ6Save"]);
    std::fs::remove_dir(&g.path).unwrap();
    autosave_of(&mut g);
    assert_eq!(TEMPORARY.load(Relaxed), 1);
    assert!(std::fs::read(&g.path).unwrap() == expected);
}

/// Whatever goes wrong on the game's thread: the placeholder never reaches a file, the older save of the name stays, no
/// temporary file is left, and the player is told.
#[test]
fn state_missing() {
    let _one = locked(&ONE);
    let folder = Folder::new("missing");
    unsafe extern "C-unwind" fn damaged(memory: usize) -> usize {
        game_state(memory);
        (*(memory as *mut Memory)).write(b"more");
        0
    }
    // (the state is damaged, trouble) -> what the game sees, temporary files opened.
    for (state_damaged, trouble, result, temporary) in [(true, 0, 3, 0), (true, 1, 3, 0), (false, 2, 1, 1), (false, 3, 3, 1)] {
        hooks(ON);
        TROUBLE.store(trouble, Relaxed);
        if state_damaged {
            ORIGINAL_STATE.store(damaged as *const () as usize, Relaxed);
        }
        let mut g = game(&folder, "AutoSave_0001.Civ6Save", 1000);
        std::fs::write(&g.path, b"old").unwrap();
        autosave_of(&mut g);
        assert_eq!((g.result, TEMPORARY.load(Relaxed)), (Some(result), temporary), "{trouble}");
        assert!(BROKEN.load(Relaxed) && locked(&NOTICE).is_some());
        assert_eq!(std::fs::read(&g.path).unwrap(), b"old");
        assert_eq!(folder.files(), ["AutoSave_0001.Civ6Save"]);
    }
}

/// A thread that ends late neither removes the job after its own nor hides it from those who wait.
#[test]
fn late_thread() {
    let _one = locked(&ONE);
    let job = || Arc::new(Job { progress: Mutex::default(), changed: Condvar::new(), folder: None });
    let (old, new) = (job(), job());
    *locked(&JOB) = Some(new.clone());
    finished(&old);
    assert!(locked(&old.progress).done && !locked(&new.progress).done);
    assert!(locked(&JOB).as_ref().is_some_and(|j| Arc::ptr_eq(j, &new)));
    finished(&new);
    assert!(locked(&JOB).is_none() && locked(&new.progress).done);
}

/// The disk is full while the thread writes, although the space was reserved: the estimate was too low. With
/// `BGE_TEST_DISK=<folder on a small empty disk>`, for example
/// `hdiutil create -size 5m -fs HFS+ -volname small small.dmg; hdiutil attach small.dmg`.
#[test]
fn full_disk() {
    let Some(disk) = std::env::var_os("BGE_TEST_DISK").map(PathBuf::from) else { return };
    let _one = locked(&ONE);
    let log = Folder::new("full");
    hooks(ON);
    let folder = disk.join("saves");
    std::fs::create_dir_all(&folder).unwrap();
    let noise: Vec<u8> = data(15_000_000).chunks(50_000).step_by(3).flatten().copied().collect();
    let mut g = game(&log, "AutoSave_0001.Civ6Save", 0);
    (g.raw, g.piece) = (noise[..4_400_000].to_vec(), |_| 65536);
    let expected = plain(&mut g);
    assert!(expected.len() > 4_300_000);
    // Leaves room for what is reserved (2.1 MB), not for the save (4.4 MB).
    let mut file = File::create(disk.join("filler")).unwrap();
    file.write_all(&noise[..1_200_000]).unwrap();
    unsafe { fsync(file.as_raw_fd()) };
    g.path = folder.join("AutoSave_0001.Civ6Save");
    std::fs::write(&g.path, b"old").unwrap();
    autosave_of(&mut g);
    assert!(wait("test"));
    // The game was told that all is well; the player hears otherwise.
    assert_eq!((g.result, TEMPORARY.load(Relaxed)), (Some(0), 1));
    let notice = locked(&NOTICE).take().unwrap();
    assert!(notice.contains("write: No space left on device"), "{notice}");
    assert!(BROKEN.load(Relaxed));
    let names: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["AutoSave_0001.Civ6Save"]);
    assert_eq!(std::fs::read(&g.path).unwrap(), b"old");
    // The game writes the next one itself, elsewhere, as a small disk frees its space late.
    g.path = log.0.join("AutoSave_0002.Civ6Save");
    autosave_of(&mut g);
    assert_eq!((g.result, TEMPORARY.load(Relaxed)), (Some(0), 1));
    assert!(std::fs::read(&g.path).unwrap() == expected);
}

/// Without memory for the copy.
#[test]
fn compressed_at_once() {
    let raw = data(400_000);
    let mut whole = Compressor::new();
    whole.write(&raw).unwrap();
    let whole = whole.finish().unwrap();
    let mut state = State::Raw(raw[..100_000].to_vec());
    let State::Raw(first) = &state else { unreachable!() };
    let mut c = Box::new(Compressor::new());
    let result = c.write(first);
    state = State::Compressing(c, result);
    raw[100_000..].chunks(77).for_each(|p| state.add(p));
    assert!(state.settled().unwrap().compress().unwrap() == whole);
}

#[test]
fn verified() {
    let _one = locked(&ONE);
    let folder = Folder::new("verified");
    hooks(VERIFY);
    let mut g = game(&folder, "AutoSave_0001.Civ6Save", 1_000_000);
    let expected = plain(&mut g);
    LINES.store(0, Relaxed);
    autosave_of(&mut g);
    assert!(wait("test"));
    assert_eq!(TEMPORARY.load(Relaxed), 0);
    assert!(std::fs::read(&g.path).unwrap() == expected);
    let log = std::fs::read_to_string(folder.0.join("RolloverProxy.log")).unwrap();
    assert!(log.contains("verify: EQUAL, AutoSave_0001.Civ6Save"), "{log}");
    assert_eq!(std::fs::read_dir(folder.0.join("save_check")).unwrap().count(), 0);
    // Pieces that fill the game's output buffer: it then comes back with the rest of the same piece.
    for piece in PIECES {
        let mut g = game(&folder, "AutoSave_0002.Civ6Save", 3_000_001);
        g.piece = piece;
        LINES.store(0, Relaxed);
        autosave_of(&mut g);
        assert!(wait("test"));
        let log = std::fs::read_to_string(folder.0.join("RolloverProxy.log")).unwrap();
        assert!(!log.contains("DIFFERENT"), "{log}");
        assert_eq!(std::fs::read_dir(folder.0.join("save_check")).unwrap().count(), 0);
    }
    let content = Content { before: vec![1], state: State::Compressed(vec![2]), after: vec![3] };
    assert!(compare(content, &[1, 2, 4], Some(&g.path)).unwrap_err().contains("first difference at 2"));
    assert_eq!(std::fs::read_dir(folder.0.join("save_check")).unwrap().count(), 2);
}

#[test]
fn left_temporary_files() {
    let folder = Folder::new("sweep");
    let ours = folder.0.join(format!("{PREFIX}{}.tmp", std::process::id()));
    for f in [ours.clone(), folder.0.join(format!("{PREFIX}99999999.tmp")), folder.0.join("AutoSave_0001.Civ6Save"), folder.0.join(format!("{PREFIX}x.tmp"))] {
        std::fs::write(f, b"").unwrap();
    }
    sweep(&ours);
    // Another test may have swept already: then nothing is removed, never too much.
    assert!(ours.exists() && folder.files().len() >= 3);
}

#[test]
fn setting() {
    for (cfg, expected) in [("", OFF), ("background_saves=on", ON), ("background_saves=verify\n", VERIFY), ("background_saves=on\n background_saves= off", OFF), ("background_saves=yes", OFF)] {
        assert_eq!(mode(cfg), expected, "{cfg}");
    }
}

/// The chunks at `at`: their end and the zlib stream.
fn chunks(file: &[u8], at: usize) -> Option<(usize, Vec<u8>)> {
    let (mut p, mut z) = (at, Vec::new());
    loop {
        let n = u32::from_le_bytes(file.get(p..p + 4)?.try_into().ok()?);
        z.extend_from_slice(file.get(p + 4..p + 4 + n as usize)?);
        p += 4 + n as usize;
        if n != GAME_BUFFER {
            return (n < GAME_BUFFER).then_some((p, z));
        }
    }
}

fn inflated(z: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(200 << 20);
    unsafe {
        let mut s: ZStream = std::mem::zeroed();
        assert_eq!(inflateInit_(&mut s, zlibVersion(), NEW_Z as c_int), Z_OK);
        (s.next_in, s.avail_in) = (z.as_ptr(), z.len() as c_uint);
        (s.next_out, s.avail_out) = (out.as_mut_ptr(), out.capacity() as c_uint);
        let r = inflate(&mut s, Z_SYNC_FLUSH);
        let whole = r == Z_OK && s.avail_in == 0;
        out.set_len(s.total_out as usize);
        inflateEnd(&mut s);
        whole.then_some(out)
    }
}

#[test]
fn real_saves() {
    let Some(saves) = std::env::var_os("BGE_TEST_SAVES") else { return };
    let _one = locked(&ONE);
    let folder = Folder::new("real");
    hooks(ON);
    let mut paths: Vec<PathBuf> = std::fs::read_dir(saves).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension() == Some(OsStr::new("Civ6Save"))).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().unwrap().to_str().unwrap();
        let file = std::fs::read(&path).unwrap();
        // The largest stream is the state; the others are small, in the header.
        let found = (0..file.len() - 6)
            .filter(|&i| file[i..i + 6] == [0, 0, 1, 0, 0x78, 0x9c])
            .filter_map(|i| chunks(&file, i).and_then(|(end, z)| Some((i, end, inflated(&z)?))))
            .max_by_key(|f| f.2.len());
        let Some((at, end, raw)) = found else { panic!("{name}: no state") };
        let mut g = Game { before: file[..at].to_vec(), raw, after: file[end..].to_vec(), path: folder.0.join(name), piece: PIECES[0], result: None };
        let written = PIECES.map(|piece| {
            g.piece = piece;
            autosave_of(&mut g);
            assert!(wait("test") && g.result == Some(0));
            std::fs::read(&g.path).unwrap()
        });
        assert!(written.iter().all(|w| *w == written[0]), "{name}: depends on the pieces");
        let single = plain(&mut g);
        assert!(single == written[0], "{name}: not what the game's calls give");
        println!("{name}: {} bytes, state {}, equal: {}", file.len(), g.raw.len(), file == written[0]);
        assert!(file == written[0], "{name}: not the original file");
    }
}

/// The functions in both parts (arm64 and x86_64) of the installed game, if there is one.
#[test]
fn functions_of_the_game() {
    const GAME: &str = "Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child";
    let Ok(file) = std::fs::read(Path::new(&std::env::var_os("HOME").unwrap()).join(GAME)) else { return };
    let word = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
    for (cpu, exe) in [(0x0100_000c, &ARM), (0x0100_0007, &X86)] {
        let Some(slice) = (0..word(4) as usize).map(|i| 8 + 20 * i).find(|&a| word(a) == cpu).map(|a| word(a + 8) as usize) else { continue };
        for f in exe.functions() {
            let at = slice + f.address - 0x1_0000_0000;
            assert_eq!(fnv(&file[at..at + f.size]), f.print, "{:#x}", f.address);
        }
    }
}
