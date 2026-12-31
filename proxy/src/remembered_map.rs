//! What the visibility manager remembers of the map: the routes the players remember and the shared
//! layer, the same two fixes as remembered_map_mac.rs, which explains them. POL fix with its own bit
//! (`POL_BIT_LOADED_GAME`, version.rs). The improvements the players remember: partie_chargee.rs.
//!
//! GameCore_XP2 1.0.12.74: route setter `18035d810` (manager, player, tile, route -> changed) and
//! getter `18035ae60`; the function that sets an improvement `18025d250` (improvements, tile, new one)
//! and the one that sets a route `180360f30` (manager, tile, route, ...), which both write the layers
//! only when there is something new. The event of a removed improvement shares its code with other
//! events here, so the improvement is taken out before the function runs: its listeners see the
//! layer as on macOS, and a new improvement is written after it.

use crate::partie_chargee;
use crate::remembered_map_rules::{self as rules, Pending};
use crate::version::POL_BIT_LOADED_GAME;
use crate::{detours, log, pe, pol};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

const SET_ROUTE: &str = "48 89 5C 24 08 48 89 74 24 10 57 48 83 EC 20 41 8B F0 41 8B D9 4C 8B D1 81 FA E8 03 00 00 75 06 48 8B 49 50 EB 13 49 8B 42 08 48 63 CA 48 63 14 88 49 8B 42 30 48 8B 0C D0 41 8B 7A 20 3B B9 40 02 00 00 73 49 48 81 C1 50 01 00 00 E8 ?? ?? ?? ?? 48 8D 14 7F 48 8B 80 D0 00 00 00";
const SET_ROUTE_PROLOGUE: usize = 15;
const GET_ROUTE: &str = "4C 8B C9 81 FA E8 03 00 00 75 06 48 8B 51 50 EB 28 83 FA FF 74 1F 83 FA 40 7D 1A 49 8B 41 08 48 63 CA 48 63 14 88 83 FA FF 74 0A 49 8B 41 30 48 8B 14 D0 EB 04 49 8B 51 48 41 8B 41 20 3B 82 40 02 00 00 73 2F 48 8D 0C 40 48 8B 82 30 02 00 00";
const PLACE_ROUTE: &str = "48 89 5C 24 08 48 89 6C 24 18 56 57 41 56 48 83 EC 30 0F BE 72 47 45 8B F1 41 8B F8 48 8B DA 48 8B E9 41 3B F0 0F 84";
const PLACE_ROUTE_PROLOGUE: usize = 14;
/// After `test rdx,rdx ; je`, whose jump cannot be copied: the stack is still as at the call.
const PLACE_IMPROVEMENT: &str = "48 85 D2 0F 84 ?? ?? ?? ?? 4C 8B DC 53 57 41 54 48 83 EC 60 48 8B 05 ?? ?? ?? ?? 48 8B DA 4C 8B E1";
const PLACE_IMPROVEMENT_SKIPPED: usize = 9;
/// From there: whole instructions, then `mov rax,[rip+...]` (7 bytes).
const PLACE_IMPROVEMENT_PROLOGUE: usize = 11;
/// The map of the running game, 0 without one: a function.
const MAP: &str = "48 8B 05 ?? ?? ?? ?? 48 85 C0 74 08 48 8B 80 48 02 00 00 C3 C3";

/// Of the map: width, number of tiles, visibility manager; of its table: tile by index; of a tile:
/// column and row, improvement, route.
const MAP_WIDTH: usize = 0x28;
const MAP_TILES: usize = 0x30;
const MAP_VISIBILITY: usize = 0x280;
const MAP_TILE_AT: usize = 0x90;
const TILE_X: usize = 0x28;
const TILE_Y: usize = 0x2a;
const TILE_IMPROVEMENT: usize = 0x44;
const TILE_ROUTE: usize = 0x47;

type Set = unsafe extern "system-unwind" fn(usize, i32, u32, i32) -> u64;
type Get = unsafe extern "system-unwind" fn(usize, i32, u32) -> i32;

static NEXT_SET_ROUTE: AtomicUsize = AtomicUsize::new(0);
static NEXT_PLACE_ROUTE: AtomicUsize = AtomicUsize::new(0);
static NEXT_PLACE_IMPROVEMENT: AtomicUsize = AtomicUsize::new(0);
static READ_ROUTE: AtomicUsize = AtomicUsize::new(0);
static MAP_OF_GAME: AtomicUsize = AtomicUsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// Tiles written "none" since the game was loaded: improvements, routes.
static CLEARED: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static IN_PASS: AtomicBool = AtomicBool::new(false);
static UNDONE: AtomicU32 = AtomicU32::new(0);
/// Of the manager in the first field.
static PENDING: Mutex<(usize, Pending)> = Mutex::new((0, Pending::new()));

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

fn active() -> bool {
    INSTALLED.load(Ordering::Relaxed) && pol::bit(POL_BIT_LOADED_GAME)
}

unsafe fn map() -> usize {
    let f: unsafe extern "system-unwind" fn() -> usize = std::mem::transmute(MAP_OF_GAME.load(Ordering::Relaxed));
    f()
}

unsafe fn tile_index(map: usize, tile: usize) -> u32 {
    (rd::<i32>(map + MAP_WIDTH) * rd::<i16>(tile + TILE_Y) as i32 + rd::<i16>(tile + TILE_X) as i32) as u32
}

/// Start of the post-load pass.
pub fn pass_begins() {
    UNDONE.store(0, Ordering::Relaxed);
    IN_PASS.store(active(), Ordering::SeqCst);
}

/// End of the post-load pass.
pub unsafe fn pass_ends() {
    if IN_PASS.swap(false, Ordering::SeqCst) {
        undo(None);
        log(&format!("loaded game: {} remembered route(s) of players left as saved", UNDONE.load(Ordering::Relaxed)));
        for n in &CLEARED {
            n.store(0, Ordering::Relaxed);
        }
        compare();
    }
}

/// The shared layer against the map, all tiles: logged only.
unsafe fn compare() {
    let map = map();
    if map == 0 {
        return;
    }
    let visibility: usize = rd(map + MAP_VISIBILITY);
    let tile: unsafe extern "system-unwind" fn(usize, u32) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(map) + MAP_TILE_AT));
    let routes: Get = std::mem::transmute(READ_ROUTE.load(Ordering::Relaxed));
    let count: u32 = rd(map + MAP_TILES);
    let mut others = [0u32; 2];
    for i in 0..count {
        let c = tile(map, i);
        let n = tile_index(map, c);
        others[0] += (partie_chargee::remembered_improvement(visibility, rules::SHARED_LAYER, n) != rd::<i16>(c + TILE_IMPROVEMENT) as i32) as u32;
        others[1] += (routes(visibility, rules::SHARED_LAYER, n) != rd::<i8>(c + TILE_ROUTE) as i32) as u32;
    }
    log(&format!("loaded game: shared layer of {count} tiles, {} improvement(s) and {} route(s) other than on the map", others[0], others[1]));
}

fn count(what: usize) {
    let n = CLEARED[what].fetch_add(1, Ordering::Relaxed) + 1;
    if n.is_power_of_two() {
        log(&format!("shared layer: {} that disappeared written, {n} so far", ["improvement", "route"][what]));
    }
}

unsafe extern "system-unwind" fn on_place_improvement(improvements: usize, tile: usize, new: *const i32, r9: usize) -> usize {
    let before = rd::<i16>(tile + TILE_IMPROVEMENT) as i32;
    if new.read_unaligned() != before && rules::disappeared(before, rules::NONE) && active() {
        let map = map();
        if map != 0 && partie_chargee::remember_improvement(rd(map + MAP_VISIBILITY), rules::SHARED_LAYER, tile_index(map, tile), rules::NONE) {
            count(0);
        }
    }
    let next: unsafe extern "system-unwind" fn(usize, usize, *const i32, usize) -> usize = std::mem::transmute(NEXT_PLACE_IMPROVEMENT.load(Ordering::Acquire));
    next(improvements, tile, new, r9)
}

unsafe extern "system-unwind" fn on_place_route(manager: usize, tile: usize, route: i32, r9: usize) -> usize {
    let next: unsafe extern "system-unwind" fn(usize, usize, i32, usize) -> usize = std::mem::transmute(NEXT_PLACE_ROUTE.load(Ordering::Acquire));
    let before = rd::<i8>(tile + TILE_ROUTE) as i32;
    let r = next(manager, tile, route, r9);
    if rules::disappeared(before, rd::<i8>(tile + TILE_ROUTE) as i32) && active() {
        let map = map();
        let set: Set = std::mem::transmute(NEXT_SET_ROUTE.load(Ordering::Acquire));
        if map != 0 && set(rd(map + MAP_VISIBILITY), rules::SHARED_LAYER, tile_index(map, tile), rules::NONE) & 0xff != 0 {
            count(1);
        }
    }
    r
}

unsafe fn undo(tile: Option<u32>) {
    let (manager, writes) = {
        let mut a = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        (a.0, a.1.to_undo(tile))
    };
    let set: Set = std::mem::transmute(NEXT_SET_ROUTE.load(Ordering::Acquire));
    for (player, tile, before) in writes {
        set(manager, player, tile, before);
        UNDONE.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe extern "system-unwind" fn on_set_route(manager: usize, player: i32, tile: u32, route: i32) -> u64 {
    let set: Set = std::mem::transmute(NEXT_SET_ROUTE.load(Ordering::Acquire));
    if !IN_PASS.load(Ordering::SeqCst) {
        return set(manager, player, tile, route);
    }
    undo(Some(tile));
    let get: Get = std::mem::transmute(READ_ROUTE.load(Ordering::Relaxed));
    let before = get(manager, player, tile);
    let r = set(manager, player, tile, route);
    if r & 0xff != 0 {
        let mut a = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        a.0 = manager;
        a.1.note(player, tile, before);
    }
    r
}

/// Route setter, getter, place a route, place an improvement, map of the game.
fn find(image: &pe::Image) -> Result<[u32; 5], String> {
    Ok([
        detours::unique(image, "remembered route setter", SET_ROUTE)?,
        detours::unique(image, "remembered route getter", GET_ROUTE)?,
        detours::unique(image, "route of a tile", PLACE_ROUTE)?,
        detours::unique(image, "improvement of a tile", PLACE_IMPROVEMENT)?,
        detours::unique(image, "map of the game", MAP)?,
    ])
}

pub unsafe fn on_gamecore_loaded(base: usize) {
    detours::report("remembered map", install(base));
}

unsafe fn install(base: usize) -> Result<(), String> {
    if !partie_chargee::installed() {
        return Err("hooks of the loaded game missing".into());
    }
    let image = pe::Image::mapped(base).ok_or("GameCore unreadable")?;
    let [set_route, get_route, place_route, place_improvement, map] = find(&image)?.map(|rva| base + rva as usize);
    READ_ROUTE.store(get_route, Ordering::Relaxed);
    MAP_OF_GAME.store(map, Ordering::Relaxed);
    let at = place_improvement + PLACE_IMPROVEMENT_SKIPPED;
    let load = at + PLACE_IMPROVEMENT_PROLOGUE;
    let global = (load as i64 + 7 + rd::<i32>(load + 3) as i64) as u64;
    // mov rax,[rip+...] becomes mov rax,global ; mov rax,[rax].
    let mut prologue = std::slice::from_raw_parts(at as *const u8, PLACE_IMPROVEMENT_PROLOGUE).to_vec();
    prologue.extend([0x48, 0xB8]);
    prologue.extend(global.to_le_bytes());
    prologue.extend([0x48, 0x8B, 0x00]);
    detours::install_whole("remembered route setter", set_route, SET_ROUTE_PROLOGUE, on_set_route as *const () as usize, &NEXT_SET_ROUTE)?;
    detours::install_whole("route of a tile", place_route, PLACE_ROUTE_PROLOGUE, on_place_route as *const () as usize, &NEXT_PLACE_ROUTE)?;
    detours::install("improvement of a tile", at, &prologue, PLACE_IMPROVEMENT_PROLOGUE + 7, on_place_improvement as *const () as usize, &NEXT_PLACE_IMPROVEMENT)?;
    INSTALLED.store(true, Ordering::Relaxed);
    Ok(())
}

pub fn on_proxy_unload() {
    INSTALLED.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_in_installed_gamecore() {
        let Ok(bytes) = std::fs::read(crate::patch::test_gamecore()) else {
            eprintln!("GameCore missing, test skipped");
            return;
        };
        find(&pe::Image::file(&bytes).unwrap()).unwrap();
    }
}
