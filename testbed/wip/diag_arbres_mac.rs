//! Diagnostic, arm64 only, `diag_arbres=on`: what the hash of `BehaviorTree.m_definitions` reads.
use super::journal::{data_dir, log};
use super::patch;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIG: AtomicUsize = AtomicUsize::new(0);
struct Etat { f: std::io::BufWriter<std::fs::File>, noeud: usize, debut: usize, tour: i32 }
static E: Mutex<Option<Etat>> = Mutex::new(None);

extern "C" {
    static mach_task_self_: u32;
    fn mach_vm_read_overwrite(t: u32, a: u64, n: u64, d: u64, l: *mut u64) -> i32;
}
unsafe fn sur(a: usize) -> Option<[u64; 3]> {
    if a & 7 != 0 || !(0x1_0000_0000..0x8000_0000_0000).contains(&a) { return None; }
    let (mut b, mut l) = ([0u64; 3], 0u64);
    (mach_vm_read_overwrite(mach_task_self_, a as u64, 24, b.as_mut_ptr() as u64, &mut l) == 0).then_some(b)
}
unsafe fn rd<T: Copy>(a: usize) -> T { std::ptr::read_unaligned(a as *const T) }
pub fn demande(cfg: &str) -> bool { cfg.lines().any(|l| l.trim() == "diag_arbres=on") }

unsafe extern "C" fn hachage(noeud: usize, flux: usize, genre: i32) -> usize {
    let f: unsafe extern "C" fn(usize, usize, i32) -> usize = std::mem::transmute(ORIG.load(Ordering::Acquire));
    let partie: usize = rd(BASE.load(Ordering::Relaxed) + 0x1390218);
    let tour: i32 = if partie == 0 { -1 } else { rd(partie + 0xc8) };
    let mut s = format!("{genre}");
    for i in 0..11 {
        let (p, e, k): (usize, i32, i32) = (rd(noeud + i * 16), rd(noeud + i * 16 + 8), rd(noeud + i * 16 + 12));
        s += &match (p, sur(p)) {
            (0, _) => format!(" 0:{e}:{k}"),
            (_, Some(t)) => format!(" L{}{}:{e}:{k}", t[2] as u32, if t[0] == 0 { "!" } else { "" }),
            _ => format!(" {p:x}:{e}:{k}"),
        };
    }
    if let Some(e) = E.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        if noeud != e.noeud + 0xb8 { e.debut += 1; let d = e.debut; let _ = writeln!(e.f, "# {d} t{tour}"); let _ = e.f.flush(); }
        e.tour = tour; e.noeud = noeud;
        let _ = writeln!(e.f, "{s}");
    }
    f(noeud, flux, genre)
}

pub unsafe fn installer(base: usize) -> Result<String, String> {
    if cfg!(target_arch = "x86_64") { return Err("arm64 only".into()); }
    BASE.store(base, Ordering::Relaxed);
    let d = data_dir().ok_or("no folder")?.join(format!("diag_arbres_{}.log", std::process::id()));
    *E.lock().unwrap() = Some(Etat { f: std::io::BufWriter::new(std::fs::File::create(&d).map_err(|e| e.to_string())?), noeud: 0, debut: 0, tour: 0 });
    log(&format!("diag_arbres in {}", d.display()));
    patch::hook_with_trampoline_publie(base + 0x868920, 16, hachage as *const () as usize, &ORIG)?;
    Ok("diag_arbres on".into())
}
