//! TESTBED ONLY. Fractions that are no number or too large for a whole one: a PC makes them the smallest
//! whole number, Apple silicon 0 or the nearest. Every conversion of the game to 32 bits gets a piece of code
//! that counts these; `report` names the places at the start of a turn.

use super::patch;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

const CODE: (usize, usize) = (0xcb8, 0xfc_86f0);
const PIECE: usize = 16;
const MOST: usize = 2048;
static COUNTS: [AtomicU32; MOST] = [const { AtomicU32::new(0) }; MOST];
static PLACES: OnceLock<Vec<usize>> = OnceLock::new();
static SAID: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// `fcvtzs w, d`; `fcvtzs`, `fcvtms`, `fcvtps w, s`.
fn conversion(word: u32) -> bool {
    matches!(word & 0xffff_fc00, 0x1e78_0000 | 0x1e38_0000 | 0x1e30_0000 | 0x1e28_0000) && !matches!(word & 31, 16 | 17 | 31)
}

fn piece(site: usize, word: u32, at: usize, table: usize, i: usize) -> Option<[u32; PIECE]> {
    let (d, n) = (word & 31, word >> 5 & 31);
    let t = (n + 1) % 32;
    let ordered = if word & 0x0040_0000 != 0 { 0x5e60_e400 } else { 0x5e20_e400 };
    let load = 0x5800_0000 | ((((table as i64 - (at + 36) as i64) >> 2) as u32 & 0x7_ffff) << 5) | 17;
    Some([
        word,
        0x3c80_0c00 | (-176i32 as u32 & 0x1ff) << 12 | 31 << 5 | t, // str q<t>, [sp, #-176]!
        0xa901_47f0,                                                // stp x16, x17, [sp, #16]
        word & !31 | 0x8000_0000 | 16,                              // the same to 64 bits, x16
        0xcb20_c000 | d << 16 | 16 << 5 | 16,                       // sub x16, x16, w<d>, sxtw
        ordered | n << 16 | n << 5 | t,                             // fcmeq: all ones for a number
        0x9e66_0000 | t << 5 | 17,                                  // fmov x17, d<t>
        0xb500_0000 | 2 << 5 | 16,                                  // cbnz x16, two on
        // cbnz x17, five on. Always on for `fcvtms`: the game then shifts by 8 bits, and "no number" gives 0 on both.
        if word & 0xffff_fc00 == 0x1e30_0000 { 0x1400_0005 } else { 0xb500_0000 | 5 << 5 | 17 },
        load,
        0xb940_0000 | (i as u32) << 10 | 17 << 5 | 16,
        0x1100_0610,
        0xb900_0000 | (i as u32) << 10 | 17 << 5 | 16,
        0xa941_47f0, // ldp x16, x17, [sp, #16]
        0x3cc0_0400 | 176 << 12 | 31 << 5 | t,
        u32::from_le_bytes(patch::branche(at + 60, site + 4)?),
    ])
}

/// Last of all: it takes what code of the game is left.
pub unsafe fn install(base: usize) -> Result<String, String> {
    if cfg!(target_arch = "x86_64") {
        return Err("not on Intel Macs".into());
    }
    let (start, words) = (base + CODE.0, std::slice::from_raw_parts((base + CODE.0) as *const u32, CODE.1 / 4));
    let places: Vec<(usize, u32)> = words.iter().enumerate().filter(|(_, w)| conversion(**w)).map(|(i, w)| (start + 4 * i, *w)).collect();
    if places.len() > MOST {
        return Err(format!("{} places", places.len()));
    }
    let page = patch::executable_near(&vec![0; 8 + places.len() * PIECE * 4], start + CODE.1 / 2, 100 << 20)?;
    let mut bytes = (COUNTS.as_ptr() as u64).to_le_bytes().to_vec();
    // One write for each page of the game.
    let mut pages: std::collections::BTreeMap<usize, Vec<u8>> = Default::default();
    const SIZE: usize = 0x4000;
    for (i, (site, word)) in places.iter().enumerate() {
        let at = page + 8 + i * PIECE * 4;
        bytes.extend(piece(*site, *word, at, page, i).ok_or("out of reach")?.iter().flat_map(|w| w.to_le_bytes()));
        let p = site & !(SIZE - 1);
        let code = pages.entry(p).or_insert_with(|| std::slice::from_raw_parts(p as *const u8, SIZE).to_vec());
        code[site - p..site - p + 4].copy_from_slice(&patch::branche(*site, at).ok_or("out of reach")?);
    }
    patch::write_code(page, &bytes)?;
    for (p, code) in &pages {
        patch::write_code(*p, code)?;
    }
    let n = places.len();
    let _ = PLACES.set(places.iter().map(|(site, _)| site - base).collect());
    Ok(format!("{n} conversions watched"))
}

/// The places that counted since the last call, with how often in all.
pub fn report() -> Option<String> {
    let places = PLACES.get()?;
    let mut said = SAID.lock().unwrap();
    said.resize(places.len(), 0);
    let mut text = String::new();
    for (i, at) in places.iter().enumerate() {
        let n = COUNTS[i].load(Ordering::Relaxed);
        if n != said[i] {
            text += &format!(" {at:#x}:{n}");
            said[i] = n;
        }
    }
    (!text.is_empty()).then(|| format!("conversion out of range:{text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_arch = "aarch64")]
    fn counts_what_a_pc_answers_differently() {
        const RET: u32 = 0xd65f_03c0;
        let build = |word: u32, i: usize| unsafe {
            let page = patch::executable_near(&[0; 128], counts_what_a_pc_answers_differently as *const () as usize, 100 << 20).unwrap();
            let site = page + 96;
            let mut bytes = (COUNTS.as_ptr() as u64).to_le_bytes().to_vec();
            bytes.extend(piece(site, word, page + 8, page, i).unwrap().iter().flat_map(|w| w.to_le_bytes()));
            bytes.resize(96, 0);
            bytes.extend(patch::branche(site, page + 8).unwrap());
            bytes.extend(RET.to_le_bytes());
            patch::write_code(page, &bytes).unwrap();
            site
        };
        let wide: extern "C" fn(f64) -> i32 = unsafe { std::mem::transmute(build(0x1e78_0000, 2000)) };
        let floor: extern "C" fn(f32) -> i32 = unsafe { std::mem::transmute(build(0x1e30_0000, 2001)) };
        let count = |i: usize| COUNTS[i].load(Ordering::Relaxed);
        for v in [0.0, -1.5, 2147483647.0, -2147483648.0, 7.9] {
            assert_eq!(wide(v), v as i32);
        }
        assert_eq!((floor(-1.5), floor(3.9), count(2000), count(2001)), (-2, 3, 0, 0));
        assert_eq!((wide(f64::NAN), wide(3e9), wide(-3e9), wide(f64::INFINITY)), (0, i32::MAX, i32::MIN, i32::MAX));
        assert_eq!((floor(f32::NAN), count(2000), count(2001)), (0, 4, 0));
        assert_eq!((floor(3e9), count(2001)), (i32::MAX, 1));
    }
}
