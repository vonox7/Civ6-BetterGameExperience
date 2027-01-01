//! TESTBED ONLY. Which units an AI's operation is offered when it looks for more, and by whom.

use super::{journal::log, patch};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    static mach_task_self_: u32;
    fn mach_vm_read_overwrite(task: u32, addr: u64, size: u64, data: u64, outsize: *mut u64) -> i32;
}

unsafe fn readable(at: usize) -> bool {
    let (mut buf, mut read) = ([0u8; 0x48], 0u64);
    mach_vm_read_overwrite(mach_task_self_, at as u64, 0x48, buf.as_mut_ptr() as u64, &mut read) == 0 && read == 0x48
}

/// Memory as 32-bit words; addresses as `P`, what they point to one level deeper.
unsafe fn words(at: usize, n: usize, depth: u32) -> String {
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let long = *((at + i) as *const usize);
        if i % 8 == 0 && (0x1_0000_0000..0x8000_0000_0000).contains(&long) && long % 8 == 0 && long >> 32 != 0xffff {
            let deeper = depth > 0 && readable(long);
            out.push(if deeper { format!("{i:x}=P[{}]", words(long, 0x40, depth - 1)) } else { format!("{i:x}=P") });
            i += 8;
            continue;
        }
        let w = long as u32;
        if w != 0 {
            out.push(format!("{i:x}={w:x}"));
        }
        i += 4;
    }
    out.join(" ")
}

unsafe extern "C" fn recruit(op: usize, units: *const usize, c: u32, d: u32) -> u64 {
    let (first, n) = (*units as *const usize, *(units.add(2) as *const u32) as usize);
    let ids: Vec<String> = (0..n.min(40)).map(|i| *first.add(i)).map(|u| format!("{}:{:x}/{:x}", *((u + 0x130) as *const i32), *((u + 0xd0) as *const u32), *((u + 0x308) as *const u32))).collect();
    let mut frame: *const usize;
    std::arch::asm!("mov {}, x29", out(reg) frame);
    let mut from = Vec::new();
    for _ in 0..9 {
        if frame.is_null() { break; }
        from.push(format!("{:x}", (*frame.add(1) & 0xf_ffff_ffff).wrapping_sub(BASE.load(Ordering::Relaxed))));
        frame = *frame as *const usize;
    }
    if ids.first().is_some_and(|i| i.starts_with("0:")) {
        log(&format!("recruit object: {}", words(op, 0x2f8, 0)));
        let (team, teams) = (*((op + 0x158) as *const usize), *((op + 0x168) as *const u32) as usize);
        for t in 0..teams.min(6) {
            log(&format!("recruit team {t}: {}", words(team + t * 0x118, 0x118, 1)));
        }
        for i in 0..n.min(40) {
            log(&format!("recruit unit {i}: {}", words(*first.add(i), 0x400, 0)));
        }
    }
    let next: unsafe extern "C" fn(usize, *const usize, u32, u32) -> u64 = std::mem::transmute(NEXT.load(Ordering::Acquire));
    let r = next(op, units, c, d);
    log(&format!("recruit {c} {d} -> {r:x}, offered {n}: {} from {}", ids.join(" "), from.join(" ")));
    r
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    BASE.store(base, Ordering::Relaxed);
    let m = patch::hook_with_trampoline_publie(base + 0x88963c, 16, recruit as *const () as usize, &NEXT)?;
    Ok(m.to_string())
}
