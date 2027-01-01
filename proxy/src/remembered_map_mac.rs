//! What the visibility manager remembers of the map, macOS: `Visibility::Instance
//! .m_aExplicitLayers`, one instance per player and one shared by all (1000). A fix with a bit
//! (`POL_BIT_LOADED_GAME`, version.rs): only when every player has it. Windows: remembered_map.rs.
//!
//! **Routes the players remember**. The post-load pass (partie_chargee_mac.rs)
//! goes over the tiles and writes the route of the map into the memory of every player who sees the
//! tile. In play that write only happens when a route is made: a player who saw the tile later has
//! none. So the player who comes back differs from the host. As for the improvements, the write of
//! the pass is undone once the display has read it.
//!
//! GameCore_XP2 of Civ6 Aspyr 1.4.6 (arm64 / x86_64): step of the pass `0xac9cc8` / `0xad1e60`, for
//! each tile `0xac8d8c` / `0xad0ef0`, also called by the route made in play (`0xac8af0` /
//! `0xad0c80`): setter `0xa84dc8` / `0xa894a0` (manager, player, tile, route -> changed), getter
//! `0xa84d34` / `0xa89420`, route of the tile in `+0x47`.
//!
//! **Shared layer**. It holds the improvement and the route of each tile. The
//! game writes there what is made, but nothing when one disappears: the function that sets an
//! improvement (`0x737968` / `0x7446a9`) calls the writer `0x737e8c` / `0x744b40` only for a new one,
//! and the writer returns at once for -1; the route (`0xac8af0`) likewise. The layer is not in the
//! save, it is built from the map: after a rejoin such a tile has none, on the host still the old
//! one. We write "none" when one disappears: in the event of the removed improvement (`0x737af4` /
//! `0x744820`: event, tile, owner, improvement, pillaged; only called there, once the tile is empty;
//! a new improvement is written after it), and after the route function (manager, tile, route, ...)
//! when it left none. What a player remembers stays as it is. Setter of the improvements `0xa84b5c`
//! / `0xa89270`, getter `0xa84a78` / `0xa891a0` (partie_chargee_mac.rs).
//!
//! `pass_ends` says how many tiles of the shared layer differ from the map after a load.

use super::journal::log;
use super::remembered_map_rules::{self as rules, Pending};
use super::{patch, pol};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

struct Function {
    address: usize,
    size: usize,
    /// FNV-1a 64 of the whole body.
    hash: u64,
    /// Bytes copied into the trampoline: whole instructions, none relative.
    prologue: usize,
}

struct Game {
    set_route: Function,
    get_route: Function,
    /// The only caller of the setter, twice (players, then 1000).
    show_route: Function,
    improvement_removed: Function,
    place_route: Function,
    /// The writer of an improvement into the layers, which returns at once for -1.
    show_improvement: Function,
    set_improvement: usize,
    get_improvement: usize,
    /// The pointer to the game.
    game: usize,
}

/// Of the game: the map; of the map: width, number of tiles, visibility manager; of its table: tile
/// by index; of a tile: column and row, improvement, route.
const GAME_MAP: usize = 0x250;
const MAP_WIDTH: usize = 0x28;
const MAP_TILES: usize = 0x30;
const MAP_VISIBILITY: usize = 0x288;
const MAP_TILE_AT: usize = 0x58;
const TILE_X: usize = 0x28;
const TILE_Y: usize = 0x2a;
const TILE_IMPROVEMENT: usize = 0x44;
const TILE_ROUTE: usize = 0x47;

const ARM: Game = Game {
    set_route: Function { address: 0xa84dc8, size: 0x8c, hash: 0x1a68_5d20_4e94_dce1, prologue: 16 },
    get_route: Function { address: 0xa84d34, size: 0x94, hash: 0x6bd6_3c5c_fe9f_695b, prologue: 0 },
    show_route: Function { address: 0xac8d8c, size: 0x1bc, hash: 0x3e80_d94c_2a5f_e0df, prologue: 0 },
    improvement_removed: Function { address: 0x737af4, size: 0x1dc, hash: 0x6b0f_3e49_7e3c_eb66, prologue: 16 },
    place_route: Function { address: 0xac8af0, size: 0x1b8, hash: 0xc73d_ec58_388d_f04d, prologue: 16 },
    show_improvement: Function { address: 0x737e8c, size: 0x190, hash: 0x7fe6_0a18_b861_0d57, prologue: 0 },
    set_improvement: 0xa84b5c,
    get_improvement: 0xa84a78,
    game: 0x1390218,
};
#[allow(dead_code)]
const X86: Game = Game {
    set_route: Function { address: 0xa894a0, size: 0x74, hash: 0x4bb3_b6bb_3363_6913, prologue: 15 },
    get_route: Function { address: 0xa89420, size: 0x80, hash: 0x355a_6ee4_b9da_eeeb, prologue: 0 },
    show_route: Function { address: 0xad0ef0, size: 0x1b1, hash: 0x57f6_2579_6685_4386, prologue: 0 },
    improvement_removed: Function { address: 0x744820, size: 0x194, hash: 0x61e2_f836_afb6_cccf, prologue: 17 },
    place_route: Function { address: 0xad0c80, size: 0x1ac, hash: 0x131f_985a_4495_1638, prologue: 17 },
    show_improvement: Function { address: 0x744b40, size: 0x180, hash: 0xac02_8784_e764_cda5, prologue: 0 },
    set_improvement: 0xa89270,
    get_improvement: 0xa891a0,
    game: 0x13dc0b0,
};
const GAME: Game = if cfg!(target_arch = "x86_64") { X86 } else { ARM };

static BASE: AtomicUsize = AtomicUsize::new(0);
static IN_USE: AtomicU32 = AtomicU32::new(0);
static SET_ROUTE: AtomicUsize = AtomicUsize::new(0);
static IMPROVEMENT_REMOVED: AtomicUsize = AtomicUsize::new(0);
static PLACE_ROUTE: AtomicUsize = AtomicUsize::new(0);
/// Tiles written "none" since the game was loaded: improvements, routes.
static CLEARED: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static IN_PASS: AtomicBool = AtomicBool::new(false);
static UNDONE: AtomicU32 = AtomicU32::new(0);
/// Of the manager in the first field.
static PENDING: Mutex<(usize, Pending)> = Mutex::new((0, Pending::new()));

type Set = unsafe extern "C" fn(usize, i32, u32, i32) -> u64;
type Get = unsafe extern "C" fn(usize, i32, u32) -> i32;

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

/// The map of the running game, 0 without one.
unsafe fn map() -> usize {
    let game: usize = rd(BASE.load(Ordering::Relaxed) + GAME.game);
    if game == 0 { 0 } else { rd(game + GAME_MAP) }
}

unsafe fn tile_index(map: usize, tile: usize) -> u32 {
    (rd::<i32>(map + MAP_WIDTH) * rd::<i16>(tile + TILE_Y) as i32 + rd::<i16>(tile + TILE_X) as i32) as u32
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

const ROUTES: u32 = 1;
const SHARED: u32 = 2;

fn active(bit: u32) -> bool {
    IN_USE.load(Ordering::Relaxed) & bit != 0 && pol::bit(super::version::POL_BIT_LOADED_GAME)
}

/// Start of the post-load pass.
pub fn pass_begins() {
    UNDONE.store(0, Ordering::Relaxed);
    IN_PASS.store(active(ROUTES), Ordering::SeqCst);
}

/// End of the post-load pass.
pub unsafe fn pass_ends() {
    if IN_PASS.swap(false, Ordering::SeqCst) {
        undo(None);
        log(&format!("loaded game: {} remembered route(s) of players left as saved", UNDONE.load(Ordering::Relaxed)));
    }
    if active(SHARED) {
        for n in &CLEARED {
            n.store(0, Ordering::Relaxed);
        }
        compare();
    }
}

/// The shared layer against the map, all tiles: logged only.
unsafe fn compare() {
    let (base, map) = (BASE.load(Ordering::Relaxed), map());
    if map == 0 {
        return;
    }
    let visibility: usize = rd(map + MAP_VISIBILITY);
    let tile: unsafe extern "C" fn(usize, u32) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(map) + MAP_TILE_AT));
    let improvements: Get = std::mem::transmute(base + GAME.get_improvement);
    let routes: Get = std::mem::transmute(base + GAME.get_route.address);
    let count: u32 = rd(map + MAP_TILES);
    let mut others = [0u32; 2];
    for i in 0..count {
        let c = tile(map, i);
        let n = tile_index(map, c);
        others[0] += (improvements(visibility, rules::SHARED_LAYER, n) != rd::<i16>(c + TILE_IMPROVEMENT) as i32) as u32;
        others[1] += (routes(visibility, rules::SHARED_LAYER, n) != rd::<i8>(c + TILE_ROUTE) as i32) as u32;
    }
    log(&format!("loaded game: shared layer of {count} tiles, {} improvement(s) and {} route(s) other than on the map", others[0], others[1]));
}

/// `tile` has lost its improvement (0) or route (1): "none" in the shared layer too.
unsafe fn clear(what: usize, tile: usize, set: usize) {
    let map = map();
    if map == 0 {
        return;
    }
    let set: Set = std::mem::transmute(set);
    if set(rd(map + MAP_VISIBILITY), rules::SHARED_LAYER, tile_index(map, tile), rules::NONE) & 0xff != 0 {
        let n = CLEARED[what].fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_power_of_two() {
            log(&format!("shared layer: {} that disappeared written, {n} so far", ["improvement", "route"][what]));
        }
    }
}

unsafe extern "C" fn on_improvement_removed(event: usize, tile: usize, owner: usize, before: i32, pillaged: usize) {
    let next: unsafe extern "C" fn(usize, usize, usize, i32, usize) = std::mem::transmute(IMPROVEMENT_REMOVED.load(Ordering::Acquire));
    if rules::disappeared(before, rd::<i16>(tile + TILE_IMPROVEMENT) as i32) && active(SHARED) {
        clear(0, tile, BASE.load(Ordering::Relaxed) + GAME.set_improvement);
    }
    next(event, tile, owner, before, pillaged);
}

unsafe extern "C" fn on_place_route(manager: usize, tile: usize, route: i32, x3: usize) -> usize {
    let next: unsafe extern "C" fn(usize, usize, i32, usize) -> usize = std::mem::transmute(PLACE_ROUTE.load(Ordering::Acquire));
    let before = rd::<i8>(tile + TILE_ROUTE) as i32;
    let r = next(manager, tile, route, x3);
    if rules::disappeared(before, rd::<i8>(tile + TILE_ROUTE) as i32) && active(SHARED) {
        clear(1, tile, BASE.load(Ordering::Relaxed) + GAME.set_route.address);
    }
    r
}

unsafe fn undo(tile: Option<u32>) {
    let (manager, writes) = {
        let mut a = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        (a.0, a.1.to_undo(tile))
    };
    let set: Set = std::mem::transmute(SET_ROUTE.load(Ordering::Acquire));
    for (player, tile, before) in writes {
        set(manager, player, tile, before);
        UNDONE.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe extern "C" fn on_set_route(manager: usize, player: i32, tile: u32, route: i32) -> u64 {
    let set: Set = std::mem::transmute(SET_ROUTE.load(Ordering::Acquire));
    if !IN_PASS.load(Ordering::SeqCst) {
        return set(manager, player, tile, route);
    }
    undo(Some(tile));
    let get: Get = std::mem::transmute(BASE.load(Ordering::Relaxed) + GAME.get_route.address);
    let before = get(manager, player, tile);
    let r = set(manager, player, tile, route);
    if r & 0xff != 0 {
        let mut a = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        a.0 = manager;
        a.1.note(player, tile, before);
    }
    r
}

pub unsafe fn install(base: usize) -> Result<String, String> {
    let wanted = ROUTES | SHARED;
    let j = &GAME;
    for f in [&j.set_route, &j.get_route, &j.show_route, &j.improvement_removed, &j.place_route, &j.show_improvement] {
        if fnv(std::slice::from_raw_parts((base + f.address) as *const u8, f.size)) != f.hash {
            return Err(format!("unexpected GameCore ({:#x}), not installed", f.address));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    let hooks: [(u32, &Function, usize, &AtomicUsize); 3] = [
        (ROUTES, &j.set_route, on_set_route as *const () as usize, &SET_ROUTE),
        (SHARED, &j.improvement_removed, on_improvement_removed as *const () as usize, &IMPROVEMENT_REMOVED),
        (SHARED, &j.place_route, on_place_route as *const () as usize, &PLACE_ROUTE),
    ];
    let mut method = "";
    for (bit, f, hook, trampoline) in hooks {
        if wanted & bit != 0 {
            method = patch::hook_with_trampoline_publie(base + f.address, f.prologue, hook, trampoline)?;
        }
    }
    IN_USE.store(wanted, Ordering::Relaxed);
    Ok(format!("installed, bits {wanted} ({method})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The functions in both slices of the installed GameCore, and who calls the setter.
    #[test]
    fn gamecore_on_both_architectures() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let p = std::path::Path::new(&home).join("Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/GameCore_XP2.dll");
        let Ok(b) = std::fs::read(p) else { return };
        let arm = super::super::macho::tranche_arm64(&b).expect("arm64");
        let x86 = super::super::spectateurs::tranche_x86_64(&b).expect("x86_64");
        let mut wrong = Vec::new();
        for (t, j) in [(arm, &ARM), (x86, &X86)] {
            for f in [&j.set_route, &j.get_route, &j.show_route, &j.improvement_removed, &j.place_route, &j.show_improvement] {
                let e = fnv(&t[f.address..f.address + f.size]);
                if e != f.hash {
                    wrong.push(format!("{:#x}: {e:#x}", f.address));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        let word = |a: usize| u32::from_le_bytes(arm[a..a + 4].try_into().unwrap());
        for (site, target) in [(0xac8e70, ARM.set_route.address), (0xac8e90, ARM.set_route.address), (0xac8eb8, ARM.get_route.address), (0xac9d14, ARM.show_route.address), (0x737a28, ARM.improvement_removed.address), (0x737acc, ARM.show_improvement.address), (0x737f64, ARM.set_improvement), (0x737f8c, ARM.get_improvement), (0xac8c48, ARM.show_route.address)] {
            assert_eq!(patch::cible_branche(site, word(site)), Some(target), "{site:#x}");
        }
        for (site, target) in [(0xad0fdf, X86.set_route.address), (0xad0fff, X86.set_route.address), (0xad1027, X86.get_route.address), (0xad1e94, X86.show_route.address), (0x744766, X86.improvement_removed.address), (0x7447ff, X86.show_improvement.address), (0x744c16, X86.set_improvement), (0x744c3e, X86.get_improvement), (0xad0dce, X86.show_route.address)] {
            assert_eq!(patch::cible_rel32_x86(site, &x86[site..site + 5]), Some(target), "{site:#x}");
        }
        // The copied prologues: no address relative to the code.
        for m in [&ARM.set_route, &ARM.improvement_removed, &ARM.place_route].iter().flat_map(|f| (0..4).map(|k| word(f.address + 4 * k))) {
            assert!(m & 0x1f00_0000 != 0x1000_0000 && m & 0x7c00_0000 != 0x1400_0000 && m & 0x7e00_0000 != 0x3400_0000, "{m:#x}");
        }
        let a = X86.set_route.address;
        assert_eq!(x86[a..a + 15], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x50, 0x89, 0xcb, 0x41, 0x89, 0xd6]);
        for f in [&X86.improvement_removed, &X86.place_route] {
            assert_eq!(x86[f.address..f.address + 16], [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec]);
        }
        // Tile by index and the number of tiles, in the pass; the manager of the map; the width.
        for (a, m, what) in [(0xac9ce0, 0xb940_3008u32, "ldr w8, [x0, #0x30]"), (0xac9cf8, 0xf940_2d08, "ldr x8, [x8, #0x58]"), (0x82ec58, 0xf941_4400, "ldr x0, [x0, #0x288]"), (0x3bbe28, 0xf941_2900, "ldr x0, [x8, #0x250]"), (0xa8d674, 0xb940_280a, "ldr w10, [x0, #0x28]")] {
            assert_eq!(word(a), m, "{what}");
        }
        assert_eq!(x86[0x80ab64..0x80ab6b], [0x48, 0x8b, 0x87, 0x88, 0x02, 0, 0]);
        assert_eq!(x86[0x3ae700..0x3ae707], [0x48, 0x8b, 0x80, 0x50, 0x02, 0, 0]);
        assert_eq!(0x3ae6fb + i32::from_le_bytes(x86[0x3ae6f7..0x3ae6fb].try_into().unwrap()) as usize, X86.game);
    }
}
