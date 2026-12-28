//! Faster file names on macOS: less time to load a match.
//!
//! For every file name, the file layer of the Mac version (Civ6 Aspyr 1.4.6) asks for the current
//! folder (`getcwd`) and opens and closes a text converter (`iconv_open`, `iconv_close`). A converter
//! takes a lock of the whole process, twice, so the threads that load wait for each other: about
//! 750,000 converters in one start with a match. Here each thread keeps its converters, and the
//! folder's name is asked for once: the exe has no import of `chdir`.
//!
//! In the exe, each of the ten calls of `iconv_open` sets its only option
//! (`ICONV_SET_DISCARD_ILSEQ`) right after it, and closes in the same function: a kept converter
//! starts like a new one. Three imports are replaced, no code of the game is written.

use super::journal::log;
use super::macho;
use super::options::lire;
use super::salon_texte::actif_off;
use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::null_mut;
use std::sync::OnceLock;

#[link(name = "iconv")]
extern "C" {
    fn iconv_open(to: *const c_char, from: *const c_char) -> *mut c_void;
    fn iconv_close(cd: *mut c_void) -> c_int;
    fn iconv(cd: *mut c_void, i: *mut *mut c_char, il: *mut usize, o: *mut *mut c_char, ol: *mut usize) -> usize;
}
extern "C" {
    fn getcwd(buffer: *mut c_char, size: usize) -> *mut c_char;
}

struct Converter {
    to: CString,
    from: CString,
    cd: *mut c_void,
    busy: bool,
}

impl Drop for Converter {
    fn drop(&mut self) {
        unsafe { iconv_close(self.cd) };
    }
}

/// Most converters kept by one thread.
const KEPT: usize = 8;

thread_local! {
    static CONVERTERS: RefCell<Vec<Converter>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn open(to: *const c_char, from: *const c_char) -> *mut c_void {
    let kept = CONVERTERS.try_with(|all| {
        let mut all = all.borrow_mut();
        let (t, f) = (CStr::from_ptr(to), CStr::from_ptr(from));
        if let Some(c) = all.iter_mut().find(|c| !c.busy && *c.to == *t && *c.from == *f) {
            iconv(c.cd, null_mut(), null_mut(), null_mut(), null_mut()); // back to the first state
            c.busy = true;
            return c.cd;
        }
        let cd = iconv_open(to, from);
        if cd as isize != -1 && all.len() < KEPT {
            all.push(Converter { to: t.into(), from: f.into(), cd, busy: true });
        }
        cd
    });
    kept.unwrap_or_else(|_| iconv_open(to, from)) // the thread is ending
}

unsafe extern "C" fn close(cd: *mut c_void) -> c_int {
    let kept = CONVERTERS.try_with(|all| all.borrow_mut().iter_mut().find(|c| c.cd == cd).map(|c| c.busy = false));
    if let Ok(Some(())) = kept { 0 } else { iconv_close(cd) }
}

unsafe extern "C" fn folder(buffer: *mut c_char, size: usize) -> *mut c_char {
    static FOLDER: OnceLock<CString> = OnceLock::new();
    if let Some(name) = FOLDER.get().map(|f| f.as_bytes_with_nul()) {
        if !buffer.is_null() && size >= name.len() {
            std::ptr::copy_nonoverlapping(name.as_ptr() as *const c_char, buffer, name.len());
            return buffer;
        }
    }
    let found = getcwd(buffer, size);
    if !found.is_null() {
        let _ = FOLDER.set(CStr::from_ptr(found).into());
    }
    found
}

pub unsafe fn install(mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    let cfg = lire().unwrap_or_default();
    if actif_off(&cfg) || cfg.lines().any(|l| l.trim() == "file_names=off") {
        log("file names: as in the original game (settings)");
        return Ok(());
    }
    // `close` first: it also takes converters it does not know.
    for (name, new) in [("_iconv_close", close as *const () as usize), ("_iconv_open", open as *const () as usize), ("_getcwd", folder as *const () as usize)] {
        if macho::hook_import(mh, slide, name, new)? == 0 {
            return Err(format!("import {name} not found, left as it is"));
        }
    }
    log("file names: converters and the folder's name are kept");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn convert(cd: *mut c_void, text: &[u8]) -> Vec<u8> {
        let mut out = [0u8; 64];
        let (mut i, mut il, mut o, mut ol) = (text.as_ptr() as *mut c_char, text.len(), out.as_mut_ptr() as *mut c_char, out.len());
        iconv(cd, &mut i, &mut il, &mut o, &mut ol);
        out[..64 - ol].to_vec()
    }

    #[test]
    fn a_kept_converter_works_like_a_new_one() {
        unsafe {
            let (utf8, utf16) = (c"UTF-8".as_ptr(), c"UTF-16".as_ptr());
            let first = open(utf16, utf8);
            let nested = open(utf16, utf8);
            assert_ne!(first, nested, "one in use is not given twice");
            let expected = convert(first, "Zoë".as_bytes()); // with its byte order mark
            convert(nested, &[b'a', 0xc3]); // ends in the middle of a character
            assert_eq!((close(first), close(nested)), (0, 0));
            for _ in 0..3 {
                let again = open(utf16, utf8);
                assert!(again == first || again == nested);
                assert_eq!(convert(again, "Zoë".as_bytes()), expected);
                close(again);
            }
            let other = open(utf8, utf16);
            assert!(other != first && other != nested);
            close(other);
            assert_eq!(open(c"no such text".as_ptr(), utf8) as isize, -1);
        }
    }

    #[test]
    fn the_folder() {
        unsafe {
            let (mut a, mut b) = ([0 as c_char; 1024], [0 as c_char; 1024]);
            getcwd(a.as_mut_ptr(), 1024);
            for _ in 0..2 {
                assert_eq!(folder(b.as_mut_ptr(), 1024), b.as_mut_ptr());
                assert_eq!(a, b);
            }
            assert!(folder(b.as_mut_ptr(), 2).is_null(), "too small, as the original");
        }
    }
}
