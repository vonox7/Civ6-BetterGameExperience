//! Testbed only, macOS arm64: city-states that follow each other in the order of play are computed by one request
//! (`batch_city_states=on`, off by default: nothing is checked or patched).
//!
//! **Today.** Game Core computes one player per message `GameUpdate`, then stands still until the exe asks for the next one,
//! a few frames later and only once all events are played. The message holds a number, `Passes`: `GameUpdate::Execute`
//! (`0x84761c`) runs the step of the turn (`0x42d2c0`) that often, and each step computes the active player, ends its
//! turn and activates the next one. The game always asks for 1.
//!
//! **The hook.** The request is turned into the message at `0x523b28 bl 0x8475e4` (message, sender, initial, passes). That one call
//! goes to `new_update`, which raises `Passes` to the number of city-states that would come next anyway, one request each. Same
//! steps in the same order; only what other threads or machines do between them comes after the last one.
//!
//! **Network games.** Only the host asks, and its message goes to all machines, `Passes` included. So the option matters on the
//! host alone, and machines without it, or without BGE, run the same steps. This is also why a batch has a fixed length and does not
//! end early when something becomes visible: every machine has to stop at the same step.
//!
//! The request comes from the exe's main thread, only while Game Core is idle (`0x10138f850`), so its state can be read.

#![cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]

use super::early_ai::{self as turns, f, known, read, Function};
#[cfg(any(target_arch = "aarch64", test))]
use super::patch;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const SEND: Function = f("request to message", 0x522e0c, 0xf50, 0xead2_da28_a6a7_af72);
const NEW_UPDATE: Function = f("new GameUpdate", 0x8475e4, 0x38, 0x6692_d9a6_a092_18b6);
/// Read only, not called: what `Passes` and the state below rely on.
const EXECUTE: Function = f("GameUpdate::Execute", 0x84761c, 0x258, 0xa8e0_4b35_5f6e_644d);
const STEP: Function = f("step of the turn", 0x42d2c0, 0x18, 0xfda8_299b_10e2_1550);
/// The Lua function `GetAliveMinorIDs`, which walks the list at `MINORS` of the player manager.
const ALIVE_MINORS: Function = f("living city-states", 0x7e57ec, 0xb0, 0x5fbf_5485_c3c1_9e8a);

const USED: [&Function; 12] = [
    &SEND, &NEW_UPDATE, &EXECUTE, &STEP, &ALIVE_MINORS, &turns::UPDATE, &turns::ACTIVATE_NEXT, &turns::COUNT, &turns::ELIGIBLE,
    &turns::SIMULTANEOUS, &turns::IS_HUMAN, &turns::PLAYERS,
];

/// `bl 0x8475e4` in `SEND`.
const SITE: usize = 0x523b28;
/// In the player manager: ids (u32) from, to.
const MINORS: usize = 0x1aa0;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// `batch_city_states=on|off` (last occurrence), off by default.
fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("batch_city_states=")).last().is_some_and(|v| v.trim() == "on")
}

/// The state of the turns, players as bits.
#[derive(Clone, Debug, Default)]
struct Turns {
    /// Active players by the game's own count.
    count: u32,
    active: u64,
    start_to_do: u64,
    ended: u64,
    new_turn: bool,
    city_states: u64,
    /// Those that the game would activate, in its order.
    waiting: Vec<u32>,
}

/// How many players the next request may compute: more than 1 only if a city-state is about to start its turn, and then
/// only the city-states directly behind it.
fn passes(t: &Turns) -> u32 {
    let own = t.active;
    let starts = t.count == 1 && own.count_ones() == 1 && own & t.city_states & t.start_to_do & !t.ended == own && !t.new_turn;
    if !starts {
        return 1;
    }
    1 + t.waiting.iter().take_while(|&&id| id < 64 && t.city_states >> id & 1 != 0).count() as u32
}

/// None if something is not as expected.
unsafe fn state(base: usize) -> Option<Turns> {
    let players = turns::players(base)?;
    let manager = turns::call(base, &turns::PLAYERS, 0);
    let (from, to): (usize, usize) = (read(manager + MINORS), read(manager + MINORS + 8));
    if to < from || (to - from) % 4 != 0 || to - from > 4 * 64 {
        return None;
    }
    let mut city_states = 0u64;
    for at in (from..to).step_by(4) {
        let id: u32 = read(at);
        let player = *players.get(id as usize)?;
        if player != 0 && !turns::ask(base, &turns::IS_HUMAN, player) {
            city_states |= 1 << id;
        }
    }
    let mut waiting = Vec::new();
    for i in 0..64 {
        let id: u32 = read(base + turns::ORDER + 4 * i);
        let player = *players.get(id as usize)?;
        if player != 0 && turns::ask(base, &turns::ELIGIBLE, player) {
            waiting.push(id);
        }
    }
    let new_turn: [u8; 3] = read(base + turns::NEW_TURN);
    Some(Turns {
        count: turns::call(base, &turns::COUNT, 0) as u32,
        active: turns::players_with(&players, |p| read::<u8>(p + 0x260) != 0 && read::<u8>(p + 0x290) != 0),
        start_to_do: turns::flags(base + turns::START_TO_DO),
        ended: turns::flags(base + turns::ENDED) | turns::flags(base + turns::TO_END),
        new_turn: new_turn.contains(&1),
        city_states,
        waiting,
    })
}

/// In place of the constructor of `GameUpdate`, at `SITE` only.
unsafe extern "C" fn new_update(message: usize, sender: i32, initial: u32, asked: u32) -> usize {
    let base = BASE.load(Relaxed);
    let mut n = asked;
    if initial & 0xff == 0 && asked == 1 {
        if let Some(t) = state(base) {
            n = passes(&t);
            if n > 1 && turns::logging() {
                let first = t.active.trailing_zeros();
                turns::line(base, |turn, at| format!("batch_city_states: turn {turn} t={at:.1} player {first} and the next {}", n - 1));
            }
        }
    }
    let new: unsafe extern "C" fn(usize, i32, u32, u32) -> usize = std::mem::transmute(base + NEW_UPDATE.at);
    new(message, sender, initial, n)
}

unsafe fn check(base: usize) -> Result<(), String> {
    match USED.iter().find(|f| !known(base, f)) {
        Some(f) => Err(format!("unknown version of `{}` ({:#x}), nothing installed", f.name, f.at)),
        None => Ok(()),
    }
}

#[cfg(target_arch = "aarch64")]
pub unsafe fn install(base: usize, cfg: &str) -> Result<String, String> {
    if !enabled(cfg) {
        return Ok("off, nothing installed".into());
    }
    check(base)?;
    let site = base + SITE;
    let page = patch::executable_near(&patch::jump(new_update as *const () as usize), site, 120 << 20)?;
    let branch = u32::from_le_bytes(patch::branche(site, page).ok_or("hook out of reach")?);
    BASE.store(base, Relaxed);
    // `b` to `bl`.
    patch::write_code(site, &(branch | 0x8000_0000).to_le_bytes())?;
    Ok("on, installed (in network games it acts on the host)".into())
}

#[cfg(not(target_arch = "aarch64"))]
pub unsafe fn install(_base: usize, cfg: &str) -> Result<String, String> {
    Ok(if enabled(cfg) { "arm64 only, nothing installed" } else { "off, nothing installed" }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_unless_on() {
        assert!(!enabled(""));
        assert!(!enabled("batch_city_states=on\nbatch_city_states=off"));
        assert!(!enabled("batch_city_states=1"));
        assert!(enabled("batch_city_states=off\n batch_city_states= on\n"));
    }

    /// Players 0 and 1 are human, 2 and 3 AIs, 4 to 7 city-states, 62 free cities, 63 barbarians.
    fn fourth_starts() -> Turns {
        Turns {
            count: 1,
            active: 1 << 4,
            start_to_do: 1 << 4,
            city_states: 0xf0,
            waiting: vec![5, 6, 7, 62, 63],
            ..Default::default()
        }
    }

    #[test]
    fn a_batch_holds_the_city_states_in_a_row() {
        assert_eq!(passes(&fourth_starts()), 4);
        for (what, waiting, n) in [
            ("nobody waits", vec![], 1),
            ("an AI is next", vec![3, 5, 6], 1),
            ("an AI in between", vec![5, 3, 6], 2),
            ("barbarians are next", vec![63], 1),
            ("a human in between", vec![5, 6, 0, 7], 3),
            ("not a player", vec![5, 64, 6], 2),
        ] {
            assert_eq!(passes(&Turns { waiting, ..fourth_starts() }), n, "{what}");
        }
    }

    #[test]
    fn everything_else_stays_one_player() {
        type Change = fn(&mut Turns);
        let changes: [(&str, Change); 8] = [
            ("an AI starts", |t| (t.active, t.start_to_do) = (1 << 3, 1 << 3)),
            ("barbarians start", |t| (t.active, t.start_to_do) = (1 << 63, 1 << 63)),
            ("nobody active", |t| (t.active, t.count) = (0, 0)),
            ("a human too", |t| (t.active, t.count) = (0b10001, 2)),
            ("the counts disagree", |t| t.count = 2),
            ("already computed", |t| t.start_to_do = 0),
            ("its turn is over", |t| t.ended = 1 << 4),
            ("a new turn is due", |t| t.new_turn = true),
        ];
        for (what, change) in changes {
            let mut t = fourth_starts();
            change(&mut t);
            assert_eq!(passes(&t), 1, "{what}");
        }
    }

    #[test]
    fn game_code() {
        let Some(b) = super::super::cibles::binaire("GameCore_XP2.dll") else { return };
        let t = super::super::macho::tranche_arm64(&b).expect("arm64 slice");
        let word = |a: usize| u32::from_le_bytes(t[a..a + 4].try_into().unwrap());
        unsafe { check(t.as_ptr() as usize).unwrap() };
        assert_eq!(patch::cible_branche(SITE, word(SITE)), Some(NEW_UPDATE.at));
        // `Execute` runs the step `[+0x1c]` times.
        assert_eq!(word(0x847648), 0xb940_1c14, "ldr w20, [x0, #0x1c]");
        assert_eq!(patch::cible_branche(0x84766c, word(0x84766c)), Some(STEP.at));
        assert_eq!(patch::cible_branche(STEP.at + 8, word(STEP.at + 8)), Some(0x642e9c));
    }
}
