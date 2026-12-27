//! Diagnostic, arm64 only, `diag_pyramides=on`: who asks for the value of the Pyramids and who
//! recalculates the best improvement of a city, in `diag_pyramides.log` next to the journal.

use super::journal::{data_dir, log};
use super::patch;
use std::io::Write;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIG: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];
static FICHIER: Mutex<Option<std::fs::File>> = Mutex::new(None);
static NUM: AtomicU64 = AtomicU64::new(0);

unsafe fn rd<T: Copy>(a: usize) -> T { std::ptr::read_unaligned(a as *const T) }

pub fn demande(cfg: &str) -> bool { cfg.lines().any(|l| l.trim() == "diag_pyramides=on") }

#[inline(always)]
fn fp() -> usize {
    let x: usize;
    #[cfg(target_arch = "aarch64")]
    unsafe { std::arch::asm!("mov {}, x29", out(reg) x) };
    #[cfg(not(target_arch = "aarch64"))]
    { x = 0; }
    x
}

unsafe fn pile(mut f: usize) -> String {
    let base = BASE.load(Ordering::Relaxed);
    let mut s = String::new();
    for _ in 0..22 {
        if f == 0 || f & 7 != 0 { break; }
        let (suivant, retour): (usize, usize) = (rd(f), rd::<usize>(f + 8) & 0xf_ffff_ffff_ffff);
        let r = retour.wrapping_sub(base);
        if r < 0x1000000 { s += &format!(" {r:x}"); } else { s += " -"; }
        if suivant <= f { break; }
        f = suivant;
    }
    s
}

unsafe fn ecrire(quoi: &str, f: usize) {
    let partie: usize = rd(BASE.load(Ordering::Relaxed) + 0x1390218);
    let tour: i32 = if partie == 0 { -1 } else { rd(partie + 0xc8) };
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let n = NUM.fetch_add(1, Ordering::Relaxed);
    let fil = std::thread::current().id();
    if let Some(o) = FICHIER.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let _ = writeln!(o, "{n} {ms} t{tour} {fil:?} {quoi} |{}", pile(f));
    }
}

/// Best improvement and its highest rating over the tiles of a CityBuild that have one.
unsafe fn meilleure(cb: usize) -> (i32, i32) {
    let b: i32 = rd(cb + 0x258);
    let (n, t): (u32, usize) = (rd(cb + 0x4e0), rd(cb + 0x4d0));
    let mut m = i32::MIN;
    if !(0..200).contains(&b) || n > 200 || t == 0 { return (b, m); }
    for i in 0..n as usize {
        let e = t + i * 0x78;
        let p: usize = rd(e + 0x30);
        if p != 0 && rd::<u8>(e + 0x5a) != 0 && rd::<i32>(e + 8) > -9999 { m = m.max(rd(p + 4 * b as usize)); }
    }
    (b, m)
}

unsafe fn ville(cb: usize) -> (i32, i32) {
    let v: usize = rd(cb + 0x98);
    (rd(v + 0xe0), rd(v + 0xb0))
}

unsafe extern "C" fn valeur(effet: usize, ctx: usize, x2: usize) -> u64 {
    let f: unsafe extern "C" fn(usize, usize, usize) -> u64 = std::mem::transmute(ORIG[0].load(Ordering::Acquire));
    let avant: i32 = rd(ctx + 0xc0);
    let r = f(effet, ctx, x2);
    let (def, joueur): (usize, usize) = (rd(ctx + 0x90), rd(ctx + 0x80));
    if x2 != 0 && def != 0 && joueur != 0 && rd::<i32>(def + 0x540) >= 1 {
        let mut s = format!("VALUE p{} {avant}->{}", rd::<i32>(joueur + 0xe0), rd::<i32>(ctx + 0xc0));
        let mut l: usize = rd(rd::<usize>(joueur + 0x6d8) + 0xd8);
        while l != 0 {
            let v: usize = rd(l);
            s += &format!(" {}:{:?}", rd::<i32>(v + 0xb0), meilleure(rd(v + 0x1958)));
            l = rd(l + 0x10);
        }
        ecrire(&s, fp());
    }
    r
}

macro_rules! autour {
    ($nom:ident, $i:expr, $texte:expr) => {
        unsafe extern "C" fn $nom(cb: usize, x1: usize, x2: usize, x3: usize) -> usize {
            let f: unsafe extern "C" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(ORIG[$i].load(Ordering::Acquire));
            let (v, a) = (ville(cb), meilleure(cb));
            let r = f(cb, x1, x2, x3);
            ecrire(&format!("{} p{} c{} {a:?}->{:?}", $texte, v.0, v.1, meilleure(cb)), fp());
            r
        }
    };
}
autour!(choisir, 1, "BEST");
autour!(preparer, 2, "PREP");
autour!(tuiles, 3, "TILES");
autour!(tout, 4, "FULL");

pub unsafe fn installer(base: usize) -> Result<String, String> {
    if cfg!(target_arch = "x86_64") { return Err("arm64 only".into()); }
    BASE.store(base, Ordering::Relaxed);
    let d = data_dir().ok_or("no folder")?.join("diag_pyramides.log");
    *FICHIER.lock().unwrap() = Some(std::fs::File::create(&d).map_err(|e| e.to_string())?);
    log(&format!("diag_pyramides in {}", d.display()));
    for (i, (a, h)) in [
        (0x6a3dc0, valeur as *const () as usize),
        (0x343304, choisir as *const () as usize),
        (0x34268c, preparer as *const () as usize),
        (0x3409cc, tuiles as *const () as usize),
        (0x341fb4, tout as *const () as usize),
    ].into_iter().enumerate() {
        patch::hook_with_trampoline_publie(base + a, 16, h, &ORIG[i])?;
    }
    Ok("diag_pyramides on".into())
}
