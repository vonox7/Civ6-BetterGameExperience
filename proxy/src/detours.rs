//! Detours at functions found by their bytes instead of by address, so that they hold on every build of
//! the game that has the same code.

use crate::{log, patch, pe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Where, and the bytes to put back when the proxy goes.
static INSTALLED: Mutex<Vec<(usize, Vec<u8>)>> = Mutex::new(Vec::new());

/// The only place in `.text` with these bytes (`??`: any).
pub fn unique(image: &pe::Image, what: &str, pattern: &str) -> Result<u32, String> {
    let text = image.section(".text").ok_or("no .text")?;
    match pe::find_pattern(image.data(&text), &pe::pattern(pattern))[..] {
        [i] => Ok(text.rva + i as u32),
        ref all => Err(format!("{what}: found {} time(s) instead of once", all.len())),
    }
}

/// `hook` in place of the function at `at`; `trampoline` runs the original. `prologue`: what the
/// trampoline runs before it goes on at `at + resume`.
pub unsafe fn install(name: &str, at: usize, prologue: &[u8], resume: usize, hook: usize, trampoline: &AtomicUsize) -> Result<(), String> {
    let original = std::slice::from_raw_parts(at as *const u8, resume).to_vec();
    trampoline.store(patch::install_at(name, at, prologue, at + resume, hook)?, Ordering::Release);
    INSTALLED.lock().unwrap_or_else(|e| e.into_inner()).push((at, original));
    Ok(())
}

/// As `install`, for a function whose first `length` bytes are whole instructions, none relative.
pub unsafe fn install_whole(name: &str, at: usize, length: usize, hook: usize, trampoline: &AtomicUsize) -> Result<(), String> {
    let prologue = std::slice::from_raw_parts(at as *const u8, length).to_vec();
    install(name, at, &prologue, length, hook, trampoline)
}

/// `bytes`, at most `JMP_LEN`, in place of those at `at`.
pub unsafe fn replace(at: usize, bytes: &[u8]) -> Result<(), String> {
    let original = std::slice::from_raw_parts(at as *const u8, patch::JMP_LEN).to_vec();
    let mut new = original.clone();
    new[..bytes.len()].copy_from_slice(bytes);
    patch::restore_at(at, &new);
    if std::slice::from_raw_parts(at as *const u8, patch::JMP_LEN) != &new[..] {
        return Err(format!("cannot write at {at:#x}"));
    }
    INSTALLED.lock().unwrap_or_else(|e| e.into_inner()).push((at, original));
    Ok(())
}

/// A machine without one of these fixes must not announce the POL fixes.
pub fn report(name: &str, result: Result<(), String>) {
    match result {
        Ok(()) => log(&format!("{name}: installed (POL, multiplayer)")),
        Err(e) => {
            crate::STATUS.fetch_and(!crate::ST_POL, Ordering::Relaxed);
            log(&format!("{name}: {e}, not installed (POL fixes unavailable)"));
        }
    }
}

pub unsafe fn on_proxy_unload() {
    for (at, original) in INSTALLED.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        patch::restore_at(at, &original);
    }
}
