//! Host only, on macOS: the counterpart of baisse_bits.rs (see its header: a player without all the POL
//! bits of the verdict joins a running match, so everyone reloads with the bits that all have). Same
//! log lines. The reload is the one of macos_reload.rs.

use super::journal::log;
use super::options::{lire, rendre, LuaCFn};
use super::reload;
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

static WANTED: AtomicBool = AtomicBool::new(false);
/// Last (turn, state) logged for a reload that cannot start.
static SAID: AtomicI64 = AtomicI64::new(-1);

/// `Civ6Proxy_MacBaisserBitsPol()`: `1` if the host will reload everyone to lower the bits.
unsafe extern "C-unwind" fn lua_lower(l: *mut c_void) -> c_int {
    let yes = reload::hote_pret(&lire().unwrap_or_default()) && super::pol::BgdPolActifs() != 0;
    if yes && !WANTED.swap(true, Ordering::Relaxed) {
        SAID.store(-1, Ordering::Relaxed);
        log("POL bits lowered: the host reloads everyone at the next turn-end check; every machine takes the lowered bits at that load");
    }
    rendre(l, if yes { "1" } else { "0" })
}

/// The host has handled a turn-end check of `player` (macos_sync_notes.rs).
pub fn after_check(player: i32) {
    let turn = super::resynchro_volume::turn();
    if turn < 0 || !WANTED.load(Ordering::Relaxed) {
        return;
    }
    // `reload_started` takes the request back.
    let state = unsafe { reload::lancer_pour(turn, player) };
    if state == reload::VERSIONS_MELANGEES {
        WANTED.store(false, Ordering::Relaxed);
        log("POL bits lowered: the POL fixes are off on the host, no reload needed");
    } else if state != reload::PEUT_LANCER {
        let key = i64::from(turn) << 8 | i64::from(state & 0xff);
        if SAID.swap(key, Ordering::Relaxed) != key {
            log(&format!("POL bits lowered: turn {turn}: no reload of everyone now (state {state}), the next check tries again"));
        }
    }
}

/// A reload of everyone has started, whatever its reason: every machine reads the lowered bits at that load.
pub fn reload_started() {
    if WANTED.swap(false, Ordering::Relaxed) {
        log("POL bits lowered: this reload of everyone lowers the POL bits on every machine");
    }
}

/// The interface of a match loads.
pub fn new_game() {
    WANTED.store(false, Ordering::Relaxed);
}

/// Native of `partie.lua`, and the function with a number that it expects.
pub(crate) const NATIVES_PARTIE: [(LuaCFn, &str); 1] = [(lua_lower, "Civ6Proxy_MacBaisserBitsPol\0")];
pub(crate) const CALE_PARTIE: &str = r#"
if Civ6Proxy_MacBaisserBitsPol ~= nil then
	Civ6Proxy_BaisserBitsPol = function() return tonumber(Civ6Proxy_MacBaisserBitsPol()) or 0; end
end
"#;
