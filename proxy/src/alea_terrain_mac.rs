//! Terrain random numbers start afresh with every game on macOS, the counterpart of `fresh_gamecore`
//! (startup_proxy/src/chargeur.rs) for the only state of a previous game known to desync the next.
//!
//! `TerrainBuilder.GetRandomNumber` draws from a static generator of GameCore (`seed = seed *
//! 0x41c64e6d + 0x3039`) that is neither synchronised nor saved: only a new map seeds it, on every
//! machine alike. A loaded game goes on with whatever is there. On Windows, and without BGE, that is
//! the 0 of a freshly loaded GameCore. Here GameCore stays loaded, so a player who had already played
//! since starting Civ drew other numbers than one who had not. BBG (`GetShuffledCopyOfTable`) picks
//! the place of its barbarian camps with it: the two games then differ from the next camp on.
//!
//! The loader calls `BgdNouvellePartie` each time the exe opens GameCore, once per game and before
//! the game is created. The generator gets back what its constructor wrote, which is what a Windows
//! player's fresh GameCore has: no need for all players to have the fix, hence no POL.
//!
//! Not covered: a player who joins a running game. The others keep their state, the newcomer starts
//! at 0, on Windows too.
//!
//! Object, both architectures: seed `+8`, draws `+0xc`, seedings `+0x10`, `+0x14`, log `+0x18`.
//!
//! | | arm64 | x86_64 |
//! |---|---|---|
//! | generator | `0x1390d88` | `0x13dcce0` |
//! | `GetRandomNumber` of Lua, which names it | `0x7c2298` | `0x7bb950` |
//! | draw | `0xa984f0` | `0xa9d230` |
//! | constructor | `0xa98440` | `0xa9d170` |

use super::journal::log;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Jeu {
    generator: usize,
    /// (address, size, FNV-1a): Lua function, draw, constructor.
    functions: [(usize, usize, u64); 3],
}

const ARM: Jeu = Jeu {
    generator: 0x1390d88,
    functions: [(0x7c2298, 0x68, 0x6c98_d348_87fb_8844), (0xa984f0, 0xfc, 0xaded_624b_2431_4fc7), (0xa98440, 0x20, 0x9415_4209_86bc_e1a4)],
};
const X86: Jeu = Jeu {
    generator: 0x13dcce0,
    functions: [(0x7bb950, 0x61, 0x07c6_79bf_70b9_e6a9), (0xa9d230, 0xce, 0x8deb_a867_29d2_55f2), (0xa9d170, 0x22, 0x45f5_b9b2_2470_9552)],
};
const JEU: Jeu = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

/// Address of the generator, 0 as long as the game's code has not been recognised.
static GENERATOR: AtomicUsize = AtomicUsize::new(0);

fn fnv(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// The same setting as on Windows (last occurrence wins; `on` by default).
fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("fresh_gamecore=")).last().map(str::trim) != Some("off")
}

pub unsafe fn installer(base: usize, cfg: &str) -> Result<String, String> {
    if !enabled(cfg) {
        return Ok("fresh_gamecore=off, kept from one game to the next".into());
    }
    for (a, n, e) in JEU.functions {
        if fnv(std::slice::from_raw_parts((base + a) as *const u8, n)) != e {
            return Err(format!("unexpected GameCore ({a:#x}), kept from one game to the next"));
        }
    }
    GENERATOR.store(base + JEU.generator, Ordering::Release);
    Ok("back to their first state with every game".into())
}

/// What the constructor writes, apart from the log flag.
unsafe fn reset(generator: usize) -> (u32, u32) {
    let field = |offset: usize| (generator + offset) as *mut u32;
    let before = (*field(8), *field(0xc));
    for (offset, value) in [(8, 0), (0xc, 0), (0x10, 1), (0x14, 0)] {
        *field(offset) = value;
    }
    before
}

/// A new game is about to be created (called by the loader, startup_proxy/src/macos.rs).
#[no_mangle]
pub unsafe extern "C" fn BgdNouvellePartie() {
    let generator = GENERATOR.load(Ordering::Acquire);
    if generator == 0 {
        return;
    }
    let (seed, draws) = reset(generator);
    if (seed, draws) != (0, 0) {
        log(&format!("terrain random numbers: back to their first state (the previous game left seed {seed:#x} after {draws} draws)"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slice `cpu` of a universal binary (GameCore: addresses are offsets in the slice).
    fn slice(b: &[u8], cpu: u32) -> &[u8] {
        let be = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        (0..be(4)).find_map(|i| (be(8 + 20 * i) as u32 == cpu).then(|| &b[be(16 + 20 * i)..be(16 + 20 * i) + be(20 + 20 * i)])).unwrap()
    }

    #[test]
    fn gamecore_of_both_architectures() {
        let Some(b) = super::super::cibles::binaire("GameCore_XP2.dll") else { return };
        for (cpu, j) in [(0x0100_000cu32, &ARM), (0x0100_0007, &X86)] {
            let t = slice(&b, cpu);
            for (a, n, e) in j.functions {
                assert_eq!(fnv(&t[a..a + n]), e, "{cpu:#x} {a:#x}");
            }
        }
        // The generator the Lua function draws from: adrp + add in 0x7c22cc, lea in 0x7bb97a.
        let t = slice(&b, 0x0100_000c);
        let word = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap()) as usize;
        let (adrp, add) = (word(0x7c22cc), word(0x7c22d0));
        let pages = (adrp >> 29 & 3) | (adrp >> 5 & 0x7ffff) << 2;
        assert_eq!((0x7c22cc & !0xfff) + (pages << 12) + (add >> 10 & 0xfff), ARM.generator);
        let t = slice(&b, 0x0100_0007);
        assert_eq!(0x7bb981 + u32::from_le_bytes(t[0x7bb97d..0x7bb981].try_into().unwrap()) as usize, X86.generator);
    }

    #[test]
    fn reset_like_the_constructor() {
        let mut object = [7u32; 8];
        assert_eq!(unsafe { reset(object.as_mut_ptr() as usize) }, (7, 7));
        assert_eq!(object, [7, 7, 0, 0, 1, 0, 7, 7]);
    }

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(!enabled("fresh_gamecore=on\n fresh_gamecore=off \n"));
    }
}
