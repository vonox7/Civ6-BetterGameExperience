//! Two pauses of the loading screen on macOS. Only waiting changes: no rule, save or random number.
//!
//! Found in Civ6_Exe_Child (Civ6 Aspyr 1.4.6), exe addresses (base `0x100000000`). Each frame, the
//! main thread calls `LoadGameViewState`'s step (slot `+0x30` of its vtable):
//!
//! - **While the game loads** (`pause_chargement`, on by default): a job on another thread does the
//!   work, and the step sleeps 500 ms (20 ms once the job is done, state `+0x440` = 10). The
//!   durations of the loads suggest that the job also waits for the main thread: they fall on a grid
//!   of 500 ms. That wait was not found in the code. The sleep becomes the game's own 20 ms. The main
//!   thread also holds the critical section of the app (`+0x2c00`) during the sleep, which the loader
//!   of UI textures needs too. Steam's callbacks run once per frame as well, so more often than
//!   before; the keepalives of the connections come from the Steam transport thread, which does not
//!   depend on this.
//! - **At the end of the load** (`pause_fin_chargement`, on by default, the setting and the rules of
//!   Windows: fin_chargement.rs, fin_chargement_regle.rs): while `+0x4d8` is set, each step prepares a
//!   few tiles of the terrain (`WorldView_PostLoadUpdate`), and the frame loop waits until 16 ms have
//!   passed (`LoadGameTickIntervalInMS`). The interval is 0 during these steps, 3 s at most. With VSync
//!   on, each step still waits for the screen: macOS has no counterpart of vsync.rs.
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | step | `0x1013987c8` | `0x101440ec0` |
//! | slot of the vtable | `0x101b1e9d0` | `0x101c59b78` |
//! | its call of `usleep` | `0x1013989c4` | `0x1014410e5` |
//! | tick interval | `0x101bd05e0` | `0x101d07fe0` |
//! | the function that sets it | `0x1016c4a74` | `0x1017d1740` |
//! | the frame loop, which reads it | `0x1016c5d8c` | `0x1017d2e10` |
//!
//! No code of the game is written: one slot of a vtable and the import of `usleep`. The step, the
//! setter and the frame loop are checked by their FNV-1a fingerprint, the slot by its value, before
//! anything is changed; otherwise the game keeps its pauses.

use super::journal::log;
use super::macho;
use super::options::lire;
use super::salon_texte::actif_off;
use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

#[path = "fin_chargement_regle.rs"]
mod regle;
use regle::{apres, avant, Fenetre, Fin};

struct Fonction {
    adresse: usize,
    taille: usize,
    empreinte: u64,
}

struct Exe {
    step: Fonction,
    slot: usize,
    /// Return address of the step's call of `usleep`.
    after_sleep: usize,
    set_tick: Fonction,
    frame_loop: Fonction,
    tick: usize,
}

#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
const ARM: Exe = Exe {
    step: Fonction { adresse: 0x1_0139_87c8, taille: 0x790, empreinte: 0xbf78_e20d_3d14_d104 },
    slot: 0x1_01b1_e9d0,
    after_sleep: 0x1_0139_89c8,
    set_tick: Fonction { adresse: 0x1_016c_4a74, taille: 0xc, empreinte: 0x6673_4be2_8405_8f98 },
    frame_loop: Fonction { adresse: 0x1_016c_5d8c, taille: 0x578, empreinte: 0xbab1_5f83_0a2e_30dc },
    tick: 0x1_01bd_05e0,
};

#[cfg_attr(target_arch = "aarch64", allow(dead_code))]
const X86: Exe = Exe {
    step: Fonction { adresse: 0x1_0144_0ec0, taille: 0x920, empreinte: 0xe8b6_a077_3791_7527 },
    slot: 0x1_01c5_9b78,
    after_sleep: 0x1_0144_10ea,
    set_tick: Fonction { adresse: 0x1_017d_1740, taille: 0x10, empreinte: 0x3149_f516_a237_022b },
    frame_loop: Fonction { adresse: 0x1_017d_2e10, taille: 0x6e0, empreinte: 0xf81d_28a8_c29f_1d64 },
    tick: 0x1_01d0_7fe0,
};

const EXE: &Exe = if cfg!(target_arch = "x86_64") { &X86 } else { &ARM };

/// In LoadGameViewState: the post-load runs.
const POST_LOAD: usize = 0x4d8;
/// The sleep of a step while the job loads, and what it becomes: the game's own value once the job is done.
const SLEEP_US: u32 = 500_000;
const SHORT_US: u32 = 20_000;

type Step = unsafe extern "C-unwind" fn(usize, usize) -> usize;

static STEP: AtomicUsize = AtomicUsize::new(0);
/// Where the step goes on after its call of `usleep`: only this sleep is changed, no other one of the game.
static SITE: AtomicUsize = AtomicUsize::new(0);
static TICK: AtomicUsize = AtomicUsize::new(0);
static END: AtomicBool = AtomicBool::new(false);
static WINDOW: Mutex<Option<Fenetre>> = Mutex::new(None);
/// The step that runs is one of the post-load.
static STEPPING: AtomicBool = AtomicBool::new(false);
/// Sleeps shortened since the last line in the log.
static SHORTENED: AtomicU32 = AtomicU32::new(0);

extern "C" {
    fn usleep(us: u32) -> c_int;
}

fn sleep_for(us: u32, from_step: bool) -> u32 {
    if from_step && us == SLEEP_US { SHORT_US } else { us }
}

/// In place of the exe's import of `usleep`: adds the return address of its caller as second argument.
#[cfg(target_arch = "aarch64")]
#[unsafe(naked)]
unsafe extern "C" fn usleep_detour(us: u32) -> c_int {
    core::arch::naked_asm!("mov x1, x30", "b {sleep}", sleep = sym shorter_usleep);
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
unsafe extern "C" fn usleep_detour(us: u32) -> c_int {
    core::arch::naked_asm!("mov rsi, qword ptr [rsp]", "jmp {sleep}", sleep = sym shorter_usleep);
}

unsafe extern "C" fn shorter_usleep(us: u32, caller: usize) -> c_int {
    let new = sleep_for(us, caller == SITE.load(Ordering::Relaxed));
    if new != us {
        SHORTENED.fetch_add(1, Ordering::Relaxed);
    }
    usleep(new)
}

/// In place of LoadGameViewState's step: `before`, the original, `after`. In assembly because a C++
/// exception of the step must pass through: in the release (`panic = "abort"`) a frame of Rust would
/// end the game instead. `after` is then skipped, and the next step or `::End()` puts things right.
#[cfg(target_arch = "aarch64")]
#[unsafe(naked)]
unsafe extern "C-unwind" fn step(state: usize, frame: usize) -> usize {
    core::arch::naked_asm!(
        ".cfi_startproc",
        "stp x29, x30, [sp, #-48]!",
        ".cfi_def_cfa_offset 48",
        ".cfi_offset x29, -48",
        ".cfi_offset x30, -40",
        "mov x29, sp",
        "stp x0, x1, [sp, #16]",
        "str d0, [sp, #32]",
        "bl {before}", // returns the original step
        "mov x8, x0",
        "ldp x0, x1, [sp, #16]",
        "ldr d0, [sp, #32]",
        "blr x8",
        "mov x8, x0",
        "ldr x0, [sp, #16]",
        "str x8, [sp, #24]",
        "bl {after}",
        "ldr x0, [sp, #24]",
        "ldp x29, x30, [sp], #48",
        "ret",
        ".cfi_endproc",
        before = sym before,
        after = sym after,
    );
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
unsafe extern "C-unwind" fn step(state: usize, frame: usize) -> usize {
    core::arch::naked_asm!(
        ".cfi_startproc",
        "push rbp",
        ".cfi_def_cfa_offset 16",
        ".cfi_offset rbp, -16",
        "mov rbp, rsp",
        ".cfi_def_cfa_register rbp",
        "sub rsp, 32",
        "mov [rbp - 8], rdi",
        "mov [rbp - 16], rsi",
        "movsd [rbp - 24], xmm0",
        "call {before}", // returns the original step
        "mov rdi, [rbp - 8]",
        "mov rsi, [rbp - 16]",
        "movsd xmm0, [rbp - 24]",
        "call rax",
        "mov [rbp - 16], rax",
        "mov rdi, [rbp - 8]",
        "call {after}",
        "mov rax, [rbp - 16]",
        "add rsp, 32",
        "pop rbp",
        "ret",
        ".cfi_endproc",
        before = sym before,
        after = sym after,
    );
}

unsafe fn post_load_runs(state: usize) -> bool {
    std::ptr::read_volatile((state + POST_LOAD) as *const u8) != 0
}

/// Before each step. Returns the original one.
unsafe extern "C" fn before(state: usize) -> usize {
    if post_load_runs(state) {
        STEPPING.store(true, Ordering::Relaxed);
        lift_pause();
    }
    STEP.load(Ordering::Relaxed)
}

unsafe extern "C" fn after(state: usize) {
    if STEPPING.swap(false, Ordering::Relaxed) {
        restore_pause(post_load_runs(state));
    }
}

unsafe fn lift_pause() {
    let shortened = SHORTENED.swap(0, Ordering::Relaxed);
    if shortened > 0 {
        log(&format!("load: {shortened} sleep(s) of {} ms shortened to {} ms", SLEEP_US / 1000, SHORT_US / 1000));
    }
    if !END.load(Ordering::Relaxed) {
        return;
    }
    let tick = TICK.load(Ordering::Relaxed) as *mut u32;
    let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = avant(&mut window, std::ptr::read_volatile(tick), None, Instant::now()) {
        std::ptr::write_volatile(tick, v);
    }
}

unsafe fn restore_pause(running: bool) {
    if !END.load(Ordering::Relaxed) {
        return;
    }
    let tick = TICK.load(Ordering::Relaxed) as *mut u32;
    let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    let Some((v, end)) = apres(&mut window, running, Instant::now()) else { return };
    std::ptr::write_volatile(tick, v);
    if let Some(w) = *window {
        log(&format!(
            "post-load: {} step(s) without pause in {} ms, tick interval back to {v} ms ({})",
            w.pas,
            w.debut.elapsed().as_millis(),
            match end {
                Fin::Cuit => "terrain done",
                Fin::Plafond => "time cap",
            }
        ));
    }
}

/// The setting `pause_chargement` (the last one counts; on by default).
fn sleep_enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("pause_chargement=")).last().map(str::trim) != Some("off")
}

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

pub unsafe fn installer(mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    let (sleep, end) = (sleep_enabled(&cfg), regle::enabled(&cfg));
    if actif_off(&cfg) || !(sleep || end) {
        log("load: pauses of the loading screen kept (settings)");
        return Ok(());
    }
    let image = |a: usize| (a as isize + slide) as usize;
    for f in [&EXE.step, &EXE.set_tick, &EXE.frame_loop] {
        if fnv(std::slice::from_raw_parts(image(f.adresse) as *const u8, f.taille)) != f.empreinte {
            return Err(format!("pauses of the loading screen kept: unknown exe (function at {:#x})", f.adresse));
        }
    }
    let slot = image(EXE.slot);
    if std::ptr::read(slot as *const usize) != image(EXE.step.adresse) {
        return Err(format!("pauses of the loading screen kept: unexpected vtable at {:#x}", EXE.slot));
    }
    STEP.store(image(EXE.step.adresse), Ordering::Relaxed);
    SITE.store(image(EXE.after_sleep), Ordering::Relaxed);
    TICK.store(image(EXE.tick), Ordering::Relaxed);
    END.store(end, Ordering::Relaxed);
    if !super::reload::poser_case(slot, step as Step as usize) {
        return Err("pauses of the loading screen kept: vtable not writable".into());
    }
    // Harmless without the step in place, and the other way round.
    let sleep = sleep
        && match macho::hook_import(mh, slide, "_usleep", usleep_detour as unsafe extern "C" fn(u32) -> c_int as usize) {
            Ok(0) => {
                log("load: import of usleep not found, sleep while loading kept");
                false
            }
            Ok(_) => true,
            Err(e) => {
                log(&format!("load: import of usleep not writable, sleep while loading kept ({e})"));
                false
            }
        };
    let word = |on| if on { "shortened" } else { "kept" };
    log(&format!("load: sleep while loading {}, pause at the end of a load {} ({})", word(sleep), word(end), std::env::consts::ARCH));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings() {
        assert!(sleep_enabled("") && sleep_enabled("pause_fin_chargement=off\n"));
        assert!(!sleep_enabled("pause_chargement=on\r\npause_chargement=off\r\n"));
        assert!(regle::enabled("pause_chargement=off\n") && !regle::enabled("pause_fin_chargement=off\n"));
    }

    #[test]
    fn only_the_sleep_of_the_step_changes() {
        assert_eq!(sleep_for(500_000, true), 20_000);
        for (us, in_step) in [(500_000, false), (20_000, true), (1_000, true), (0, false)] {
            assert_eq!(sleep_for(us, in_step), us);
        }
    }

    /// Calls the detour as the step does, and is told apart by the address after the call.
    #[unsafe(naked)]
    unsafe extern "C" fn caller(us: u32) -> c_int {
        #[cfg(target_arch = "aarch64")]
        core::arch::naked_asm!("stp x29, x30, [sp, #-16]!", "bl {d}", "ldp x29, x30, [sp], #16", "ret", d = sym usleep_detour);
        #[cfg(target_arch = "x86_64")]
        core::arch::naked_asm!("push rbp", "call {d}", "pop rbp", "ret", d = sym usleep_detour);
    }

    /// One test for all, as they share the statics. A made-up state and original step: the interval is 0
    /// during the post-load only, the arguments and the result pass, and so does an exception.
    #[test]
    fn a_whole_load() {
        static LEFT: AtomicU32 = AtomicU32::new(0);
        static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        unsafe extern "C-unwind" fn game(state: usize, frame: usize) -> usize {
            let tick = std::ptr::read_volatile(TICK.load(Ordering::Relaxed) as *const u32);
            SEEN.lock().unwrap().push(tick);
            if frame == 99 {
                std::panic::resume_unwind(Box::new(()));
            }
            let flag = (state + POST_LOAD) as *mut u8;
            if std::ptr::read_volatile(flag) != 0 {
                std::ptr::write_volatile(flag, (LEFT.fetch_sub(1, Ordering::Relaxed) > 1) as u8);
            }
            frame + 1
        }
        let mut tick = 16u32;
        let mut state = [0u8; POST_LOAD + 8];
        let at = state.as_mut_ptr();
        STEP.store(game as Step as usize, Ordering::Relaxed);
        TICK.store(&raw mut tick as usize, Ordering::Relaxed);
        END.store(true, Ordering::Relaxed);
        let throws = || std::panic::catch_unwind(|| unsafe { step(STATE.load(Ordering::Relaxed), 99) }).is_err();
        static STATE: AtomicUsize = AtomicUsize::new(0);
        STATE.store(at as usize, Ordering::Relaxed);
        unsafe {
            assert_eq!(step(at as usize, 7), 8);
            assert!(throws(), "while loading");
            std::ptr::write_volatile(at.add(POST_LOAD), 1);
            LEFT.store(3, Ordering::Relaxed);
            assert_eq!(step(at as usize, 1), 2);
            assert!(throws(), "during the post-load");
            assert_eq!((step(at as usize, 2), step(at as usize, 3)), (3, 4));
            assert_eq!(std::ptr::read_volatile(&raw const tick), 16);
            step(at as usize, 0);
        }
        assert_eq!(*SEEN.lock().unwrap(), [16, 16, 0, 0, 0, 0, 16]);

        let timed = || {
            let t = Instant::now();
            unsafe { caller(SLEEP_US) };
            t.elapsed().as_millis()
        };
        assert!(timed() >= 500, "another caller");
        assert_eq!(SHORTENED.load(Ordering::Relaxed), 0);
        SITE.store(caller as *const () as usize + if cfg!(target_arch = "x86_64") { 6 } else { 8 }, Ordering::Relaxed);
        assert!(timed() < 400, "the step");
        assert_eq!(SHORTENED.load(Ordering::Relaxed), 1);
    }

    fn exe() -> Option<Vec<u8>> {
        let home = std::env::var_os("HOME")?;
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/Civ6_Exe_Child");
        std::fs::read(p).ok()
    }

    /// `n` bytes at address `a` of the slice `cpu` in the universal file.
    fn octets(b: &[u8], cpu: u32, a: usize, n: usize) -> Vec<u8> {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let t = (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| &b[be(16 + 20 * i)..][..be(20 + 20 * i)])).unwrap();
        let u32_ = |o: usize| u32::from_le_bytes(t[o..o + 4].try_into().unwrap()) as usize;
        let u64_ = |o: usize| u64::from_le_bytes(t[o..o + 8].try_into().unwrap()) as usize;
        let mut o = 32;
        for _ in 0..u32_(16) {
            if u32_(o) == 0x19 {
                let (vm, fo, fs) = (u64_(o + 24), u64_(o + 40), u64_(o + 48));
                if (vm..vm + fs).contains(&a) {
                    return t[fo + a - vm..][..n].to_vec();
                }
            }
            o += u32_(o + 4);
        }
        panic!("{a:#x} is in no segment");
    }

    #[test]
    fn both_architectures_in_the_installed_exe() {
        let Some(b) = exe() else { return };
        let word = |cpu, a| u32::from_le_bytes(octets(&b, cpu, a, 4).try_into().unwrap());
        for (cpu, e) in [(0x0100_000c, &ARM), (0x0100_0007, &X86)] {
            for f in [&e.step, &e.set_tick, &e.frame_loop] {
                assert_eq!(fnv(&octets(&b, cpu, f.adresse, f.taille)), f.empreinte, "{cpu:#x}: {:#x}", f.adresse);
            }
            // A pointer of the file: plain, or chained (the lower 36 bits).
            let slot = u64::from_le_bytes(octets(&b, cpu, e.slot, 8).try_into().unwrap()) & 0xf_ffff_ffff;
            assert_eq!(slot as usize, e.step.adresse, "{cpu:#x}: slot");
            assert_eq!(word(cpu, e.tick), 16, "{cpu:#x}: tick interval before the settings are read");
        }
        // The call before `after_sleep`: bl (arm64), call rel32 (x86_64).
        assert_eq!(word(0x0100_000c, ARM.after_sleep - 4) >> 26, 0x25);
        assert_eq!(octets(&b, 0x0100_0007, X86.after_sleep - 5, 1), [0xe8]);
        // x86_64: mov [rip+tick], edi in the setter; mov edi, [rip+tick] in the frame loop; mov edi, 500000 in the step.
        const X: u32 = 0x0100_0007;
        assert_eq!(0x1_017d_174a + word(X, 0x1_017d_1746) as usize, X86.tick);
        assert_eq!(0x1_017d_33d6 + word(X, 0x1_017d_33d2) as usize, X86.tick);
        assert_eq!(octets(&b, X, 0x1_0144_10dd, 5), [0xbf, 0x20, 0xa1, 0x07, 0x00]);
        // arm64: str w0, [x8, #0x5e0]; ldr w8, [x8, #0x5e0]; mov w9, #0xa120 ; movk w9, #7, lsl #16.
        const A: u32 = 0x0100_000c;
        assert_eq!((word(A, 0x1_016c_4a78), word(A, 0x1_016c_61e0)), (0xb905_e100, 0xb945_e108));
        assert_eq!((word(A, 0x1_0139_89b0), word(A, 0x1_0139_89b4)), (0x5294_2409, 0x72a0_00e9));
    }
}
