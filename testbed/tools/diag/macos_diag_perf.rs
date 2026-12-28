use super::journal::log;
use super::patch;
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
extern "C" { fn backtrace(a: *mut *mut c_void, n: c_int) -> c_int; }
static S: AtomicUsize = AtomicUsize::new(0);
static T1: AtomicUsize = AtomicUsize::new(0);
static T2: AtomicUsize = AtomicUsize::new(0);
static N: AtomicUsize = AtomicUsize::new(0);
extern "C" { fn clock_gettime_nsec_np(c: c_int) -> u64; }
fn ms() -> f64 { unsafe { clock_gettime_nsec_np(8) as f64 / 1e6 } }
type F3 = unsafe extern "C-unwind" fn(usize, usize, usize, usize) -> usize;
unsafe extern "C-unwind" fn update(a: usize, b: usize, c: usize, d: usize) -> usize {
    let mut f = [std::ptr::null_mut(); 14];
    let n = backtrace(f.as_mut_ptr(), 14);
    let s: Vec<String> = f[1..n as usize].iter().map(|x| format!("{:x}", (*x as usize).wrapping_sub(S.load(Relaxed)))).collect();
    log(&format!("DIAG {:.2} update from={} {}", ms(), b as i32, s.join(" ")));
    let g: F3 = std::mem::transmute(T1.load(Relaxed));
    g(a, b, c, d)
}
extern "C" { fn _dyld_image_count() -> u32; fn _dyld_get_image_name(i: u32) -> *const std::ffi::c_char; fn _dyld_get_image_header(i: u32) -> usize; }
static T3: AtomicUsize = AtomicUsize::new(0);
static G: AtomicUsize = AtomicUsize::new(0);
type F8 = unsafe extern "C-unwind" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> usize;
unsafe extern "C-unwind" fn request(a: usize, b: usize, c: usize, d: usize, e: usize, f6: usize, g7: usize, h: usize) -> usize {
    if [a, b, c, d].iter().any(|x| *x as u32 == 0xc602a4da) {
        let mut f = [std::ptr::null_mut(); 24];
        let n = backtrace(f.as_mut_ptr(), 24);
        let gb = G.load(Relaxed);
        let s: Vec<String> = f[1..n as usize].iter().map(|x| { let x = *x as usize; if x > gb && x < gb + 0x1000000 { format!("gc{:x}", x - gb) } else { format!("{:x}", x.wrapping_sub(S.load(Relaxed))) } }).collect();
        log(&format!("DIAG {:.2} request {}", ms(), s.join(" ")));
    }
    let g: F8 = std::mem::transmute(T3.load(Relaxed));
    g(a, b, c, d, e, f6, g7, h)
}
unsafe fn gc() {
    for i in 0.._dyld_image_count() {
        if std::ffi::CStr::from_ptr(_dyld_get_image_name(i)).to_bytes().ends_with(b"/GameCore_XP2.dll") {
            let b = _dyld_get_image_header(i);
            G.store(b, Relaxed);
            let r = patch::hook_with_trampoline_publie(b + 0x522e0c, 16, request as *const () as usize, &T3);
            log(&format!("DIAG gc {b:x} {r:?}"));
        }
    }
}
unsafe extern "C-unwind" fn drain(a: usize, b: usize, c: usize, d: usize) -> usize {
    if G.load(Relaxed) == 0 { gc(); }
    let t = ms();
    let g: F3 = std::mem::transmute(T2.load(Relaxed));
    let r = g(a, b, c, d);
    if N.fetch_add(1, Relaxed) < 100000 { log(&format!("DIAG {:.2} drained {:.2}", ms(), ms() - t)); }
    r
}
static T4: AtomicUsize = AtomicUsize::new(0);
static T5: AtomicUsize = AtomicUsize::new(0);
static LASTF: AtomicUsize = AtomicUsize::new(0);
unsafe fn state(o: usize) -> String {
    let sl = S.load(Relaxed);
    let m: unsafe extern "C" fn() -> usize = std::mem::transmute(sl + 0x101380000);
    let m = m();
    if m == 0 { return String::from("no manager"); }
    let b = |a: usize| *(a as *const u8);
    let w = |a: usize| *(a as *const u32);
    let busy = *((sl + 0x10f09b8b0) as *const usize);
    let busy = if busy == 0 { 99 } else { w(busy + 0x40) };
    let q = sl + 0x10d41b740;
    let q = q + 0x20 + 0x90 * w(q + 4) as usize;
    format!("f7={} f9={} req={} forced={} m8={} m9={} lock={} on={} busy={} back={} front={}", b(o + 0x11f7), b(o + 0x11f9), b(m + 6), b(m + 7), b(m + 8), b(m + 9), b(m + 10), b(m + 11), busy, w(q + 0x10 + 0x18 * (w(q + 0x30) & 1) as usize), w(q + 0x10 + 0x18 * (!w(q + 0x30) & 1) as usize))
}
unsafe extern "C-unwind" fn frame(o: usize, dt: f32) {
    let t = ms();
    let a = state(o);
    let sl = S.load(Relaxed);
    let w = |a: usize| *(a as *const u32);
    let q = sl + 0x10d41b740;
    let q = q + 0x20 + 0x90 * w(q + 4) as usize;
    let mut a = a;
    for k in [!w(q + 0x30) & 1, w(q + 0x30) & 1] {
        let b = q + 0x18 * k as usize;
        let (p, n) = (*(b as *const usize), w(b + 0x10) as usize);
        let mut i = 0;
        let mut c = 0;
        a.push_str(" [");
        while i + 8 <= n && c < 12 {
            let size = w(p + i) as usize;
            a.push_str(&format!(" {:x}:{:x}", w(p + i + 4), size));
            if c < 2 && size <= 0x100 { for j in (8..size.min(0x60)).step_by(4) { a.push_str(&format!(",{:x}", w(p + i + j))); } }
            if size < 8 { break; }
            i += size;
            c += 1;
        }
        a.push(']');
    }
    let g: unsafe extern "C-unwind" fn(usize, f32) = std::mem::transmute(T4.load(Relaxed));
    g(o, dt);
    if LASTF.fetch_add(1, Relaxed) < 60000 { log(&format!("DIAG {:.2} frame dt={:.1} took={:.2} | {} | {}", t, dt * 1e3, ms() - t, a, state(o))); }
}
unsafe extern "C-unwind" fn ask(m: usize, f: usize, c: usize, d: usize) -> usize {
    log(&format!("DIAG {:.2} ask forced={}", ms(), f as u8));
    let g: F3 = std::mem::transmute(T5.load(Relaxed));
    g(m, f, c, d)
}
pub unsafe fn installer(slide: isize) -> Result<(), String> {
    S.store(slide as usize, Relaxed);
    patch::hook_with_trampoline_publie((0x1013efa6cisize + slide) as usize, 16, update as *const () as usize, &T1)?;
    patch::hook_with_trampoline_publie((0x10137b5bcisize + slide) as usize, 16, drain as *const () as usize, &T2)?;
    patch::hook_with_trampoline_publie((0x10138f850isize + slide) as usize, 16, frame as *const () as usize, &T4)?;
    patch::hook_with_trampoline_publie((0x10137fcccisize + slide) as usize, 16, ask as *const () as usize, &T5)?;
    log("DIAG installed");
    Ok(())
}
