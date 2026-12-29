//! `trade_window` on macOS: see trade_window.rs for the cause and the rule.
//!
//! No bit and no agreement in the lobby: it only undoes what this machine alone did to its copy of the
//! AI, so it brings this machine back to the others whether they have the fix or not. Network games
//! only; `trade_window=off` in `rollover_proxy.cfg` turns it off at the next start of the game.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): `0x428350` / `0x420490` (action, from, to,
//! deal, only here) treats a deal; the fifth argument is 1 only when `0x427eec` / `0x420040` (called
//! by `SendWorkingDeal`) keeps the action on this machine, 0 for the ones that come as a message.
//! Rating a city calls `0x3653e0` / `0x353bd0` (list, key) for every city of the partner, which adds
//! an entry or renews it; `0x366d94` / `0x355630` frees what an entry holds.
//!
//! The trade screen asks `DealManager.GetPossibleDealItems` (`0x768f88` / `0x76b600`, a function of the
//! interface's Lua only) when it opens. Each city in that list is rated too, so the AI has learned them
//! all before the first offer is made: this is where a match really parted.
//!
//! The turns of the AIs add cities to the same list on the thread of GameCore. So from the note to the
//! putting back we hold the lock under which that thread works, as many functions of the interface do
//! (`0x797668` for one): by the engine's object, virtual functions `+0x40` (take) and `+0x38` (give
//! back). The same thread can take it again.

use super::trade_window::Snapshot;
use super::journal::log;
use super::{absent_reactivation, patch};
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Function {
    address: usize,
    size: usize,
    /// FNV-1a 64 of the whole body.
    fingerprint: u64,
    /// Whole instructions copied into the trampoline, none relative; 0: only called.
    prologue: usize,
}

struct Game {
    items: Function,
    process: Function,
    learn: Function,
    free: Function,
    /// The pointer to the engine's object.
    engine: usize,
}

const ARM: Game = Game {
    items: Function { address: 0x768f88, size: 0x290, fingerprint: 0xb738_537f_51f7_caf2, prologue: 16 },
    process: Function { address: 0x428350, size: 0x1f4, fingerprint: 0x4ca2_1d7a_551f_212b, prologue: 16 },
    learn: Function { address: 0x3653e0, size: 0x134, fingerprint: 0xaf31_65d9_a064_e9e2, prologue: 16 },
    free: Function { address: 0x366d94, size: 0x74, fingerprint: 0x7a92_a3b4_aa6c_80fc, prologue: 0 },
    engine: 0x1390228,
};
#[allow(dead_code)]
const X86: Game = Game {
    items: Function { address: 0x76b600, size: 0x291, fingerprint: 0x7e21_70f3_6dec_e407, prologue: 17 },
    process: Function { address: 0x420490, size: 0x1b0, fingerprint: 0xf02c_f9cf_40ba_3898, prologue: 17 },
    learn: Function { address: 0x353bd0, size: 0x130, fingerprint: 0x68e0_a827_d508_34f3, prologue: 16 },
    free: Function { address: 0x355630, size: 0x90, fingerprint: 0x6a04_9720_25bb_8320, prologue: 0 },
    engine: 0x13dc0c0,
};
const GAME: Game = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

static BASE: AtomicUsize = AtomicUsize::new(0);
static ITEMS: AtomicUsize = AtomicUsize::new(0);
static PROCESS: AtomicUsize = AtomicUsize::new(0);
static LEARN: AtomicUsize = AtomicUsize::new(0);
static REMOVED: AtomicUsize = AtomicUsize::new(0);
/// Lines written: the window rates again at every change of the offer.
static LINES: AtomicUsize = AtomicUsize::new(0);
const MAX_LINES: usize = 40;

thread_local! {
    /// The lists noted during the rating in progress on this thread, None outside one.
    static RATING: RefCell<Option<Vec<Snapshot>>> = const { RefCell::new(None) };
}

/// `trade_window=off` (last occurrence) turns the fix off.
fn wanted(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("trade_window=")).last().map(str::trim) != Some("off")
}

/// The lock of GameCore, held from its creation to its end.
struct Lock;

const TAKE: usize = 0x40;
const GIVE_BACK: usize = 0x38;

impl Lock {
    fn call(function: usize) {
        unsafe {
            let engine: usize = std::ptr::read((BASE.load(Ordering::Relaxed) + GAME.engine) as *const usize);
            let f: unsafe extern "C" fn(usize) = std::ptr::read((std::ptr::read(engine as *const usize) + function) as *const _);
            f(engine)
        }
    }

    fn take() -> Self {
        Self::call(TAKE);
        Lock
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        Self::call(GIVE_BACK);
    }
}

/// From its creation to its end the lists of cities are noted, and then put back, also if the game
/// leaves the function with an error.
struct Rating {
    what: &'static str,
    /// Given back after `drop` below. None only in the tests.
    _lock: Option<Lock>,
}

impl Rating {
    /// None in a rating already begun on this thread, and outside a network game.
    fn begin(what: &'static str) -> Option<Self> {
        (absent_reactivation::partie_reseau()
            && RATING.with_borrow_mut(|e| if e.is_none() { *e = Some(Vec::new()); true } else { false }))
        .then(|| Rating { what, _lock: Some(Lock::take()) }) // not then_some: a Rating built and dropped would end the outer one
    }
}

impl Drop for Rating {
    fn drop(&mut self) {
        let free: unsafe extern "C" fn(usize) -> usize = unsafe { std::mem::transmute(BASE.load(Ordering::Relaxed) + GAME.free.address) };
        for snapshot in RATING.take().unwrap_or_default() {
            let line = match unsafe { snapshot.put_back(|e| { free(e); }) } {
                Some(n) => {
                    let total = REMOVED.fetch_add(n, Ordering::Relaxed) + n;
                    format!("trade window, {}: {n} city(ies) the AI did not know taken out again, {total} so far", self.what)
                }
                None => format!("trade window, {}: the AI's list of cities shrank, left as it is", self.what),
            };
            if LINES.fetch_add(1, Ordering::Relaxed) < MAX_LINES {
                log(&line);
            }
        }
    }
}

/// `DealManager.GetPossibleDealItems`: a Lua function, which can end with an error.
unsafe extern "C-unwind" fn on_items(lua: usize) -> i32 {
    let original: unsafe extern "C-unwind" fn(usize) -> i32 = std::mem::transmute(ITEMS.load(Ordering::Acquire));
    let _rating = Rating::begin("list of items");
    original(lua)
}

unsafe extern "C-unwind" fn on_process(action: i32, from: i32, to: i32, deal: usize, only_here: u32) -> u64 {
    let original: unsafe extern "C-unwind" fn(i32, i32, i32, usize, u32) -> u64 = std::mem::transmute(PROCESS.load(Ordering::Acquire));
    let _rating = if only_here & 1 != 0 { Rating::begin("offer") } else { None };
    original(action, from, to, deal, only_here)
}

unsafe extern "C" fn on_learn(list: usize, key: usize) {
    let original: unsafe extern "C" fn(usize, usize) = std::mem::transmute(LEARN.load(Ordering::Acquire));
    RATING.with_borrow_mut(|e| {
        if let Some(e) = e {
            if !e.iter().any(|r| r.is(list)) {
                e.push(Snapshot::new(list));
            }
        }
    });
    original(list, key);
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    if !wanted(cfg) {
        return Ok("trade_window=off".into());
    }
    let j = &GAME;
    for f in [&j.items, &j.process, &j.learn, &j.free] {
        if fnv(std::slice::from_raw_parts((base + f.address) as *const u8, f.size)) != f.fingerprint {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.address));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    patch::hook_with_trampoline_publie(base + j.learn.address, j.learn.prologue, on_learn as *const () as usize, &LEARN)?;
    patch::hook_with_trampoline_publie(base + j.items.address, j.items.prologue, on_items as *const () as usize, &ITEMS)?;
    let m = patch::hook_with_trampoline_publie(base + j.process.address, j.process.prologue, on_process as *const () as usize, &PROCESS)?;
    Ok(format!("installed ({m})"))
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second rating inside the first neither starts nor ends anything.
    #[test]
    fn a_rating_in_a_rating() {
        let begun = || RATING.with_borrow(|e| e.is_some());
        assert!(Rating::begin("no network game").is_none() && !begun());
        RATING.set(Some(Vec::new()));
        assert!(Rating::begin("inner").is_none());
        assert!(begun(), "the outer one goes on");
        drop(Rating { what: "outer", _lock: None });
        assert!(!begun());
    }

    #[test]
    fn setting() {
        assert!(wanted("") && wanted("trade_window=on\n"));
        assert!(!wanted("a=b\n trade_window=off \n"));
        assert!(wanted("trade_window=off\ntrade_window=on\n"), "last occurrence");
    }

    /// The functions in both slices of the installed GameCore, and who calls them how.
    #[test]
    fn gamecore_of_both_architectures() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        for (t, j) in [(arm, &ARM), (x86, &X86)] {
            for f in [&j.items, &j.process, &j.learn, &j.free] {
                assert_eq!(fnv(&t[f.address..f.address + f.size]), f.fingerprint, "{:#x}", f.address);
            }
        }
        let word = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        for (site, target) in [(0x4280c4, ARM.process.address), (0x8464b8, ARM.process.address), (0x4a62f8, ARM.learn.address), (0x3654dc, ARM.free.address)] {
            assert_eq!(patch::cible_branche(site, word(site)), Some(target), "{site:#x}");
        }
        assert_eq!([word(0x428080), word(0x4280c0), word(0x8464b4)], [0x5280_0024, 0x5280_0004, 0x5280_0004], "w4 = 1 here, 0 for all, 0 from a message");
        for (site, target) in [(0x4201af, X86.process.address), (0x4201e8, X86.process.address), (0x353cc5, X86.free.address)] {
            assert_eq!(patch::cible_rel32_x86(site, &x86[site..site + 5]), Some(target), "{site:#x}");
        }
        assert_eq!(x86[0x4201a9..0x4201af], [0x41, 0xb8, 1, 0, 0, 0]);
        // The copied prologues: no address relative to the code.
        for m in [&ARM.items, &ARM.process, &ARM.learn].iter().flat_map(|f| (0..4).map(|k| word(f.address + 4 * k))) {
            assert!(m & 0x1f00_0000 != 0x1000_0000 && m & 0x7c00_0000 != 0x1400_0000 && m & 0x7e00_0000 != 0x3400_0000, "{m:#x}");
        }
        assert_eq!(x86[X86.learn.address..][..16], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x81, 0xec, 0xe8, 0, 0, 0]);
        assert_eq!(x86[X86.items.address..][..17], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x38]);
        // The function registered under that name: adrp and add of it, then of the name.
        let adrp_add = |a: usize| {
            let (p, o) = (word(a), word(a + 4));
            let pages = ((((p >> 5) & 0x7_ffff) << 2 | (p >> 29) & 3) as i32) << 11 >> 11;
            ((a & !0xfff) as i64 + pages as i64 * 0x1000) as usize + ((o >> 10) & 0xfff) as usize
        };
        assert_eq!(adrp_add(0x768b14), ARM.items.address);
        assert!(arm[adrp_add(0x768b1c)..].starts_with(b"GetPossibleDealItems\0"));
        // The lock, in two functions of the interface: the engine's object, then take and give back.
        assert_eq!(adrp_add(0x79768c), ARM.engine);
        let ldr = |offset: usize| 0xf940_0108 | (offset as u32 / 8) << 10; // ldr x8, [x8, #offset]
        assert_eq!([word(0x79769c), word(0x79773c)], [ldr(TAKE), ldr(GIVE_BACK)]);
        assert_eq!(x86[0x72c54..0x72c57], [0x4c, 0x8d, 0x25], "lea r12, [rip + ...]");
        assert_eq!(0x72c5b + u32::from_le_bytes(x86[0x72c57..0x72c5b].try_into().unwrap()) as usize, X86.engine);
        assert_eq!([&x86[0x72c62..0x72c65], &x86[0x72c89..0x72c8c]], [[0xff, 0x50, TAKE as u8], [0xff, 0x50, GIVE_BACK as u8]]);
        assert_eq!(x86[X86.process.address..][..17], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x18]);
    }
}
