//! A LAN match survives a changed network address, on macOS: reseau.rs says what and why,
//! reseau_regle.rs is the rule. The game's ENet sends with `sendto` and receives with `recvfrom`,
//! both imported by the exe: their import slots are replaced at the start (as `_dlopen`, macos.rs),
//! so there is no address of the exe here. The game's search for LAN matches uses the same two
//! imports; the rule only touches datagrams of links that ENet has opened.

use super::journal::log;
use super::macho;
use super::options::{lire, rendre, LuaCFn};
use std::ffi::{c_int, c_void};

#[path = "reseau_regle.rs"]
mod regle;
#[path = "reseau_commun.rs"]
mod commun;
use commun::{on, with};
use regle::{Addr, Received};

const AF_INET: u8 = 2;
/// `struct sockaddr_in` of macOS.
#[repr(C)]
#[derive(Clone, Copy)]
struct SockAddrIn {
    len: u8,
    family: u8,
    port: [u8; 2],
    ip: [u8; 4],
    zero: [u8; 8],
}
const SIZE: u32 = std::mem::size_of::<SockAddrIn>() as u32;

extern "C" {
    fn sendto(fd: c_int, buf: *const c_void, len: usize, flags: c_int, to: *const SockAddrIn, tolen: u32) -> isize;
    fn recvfrom(fd: c_int, buf: *mut c_void, len: usize, flags: c_int, from: *mut SockAddrIn, fromlen: *mut u32) -> isize;
    fn getentropy(buf: *mut c_void, len: usize) -> c_int;
}

fn random(out: &mut [u8]) -> bool {
    out.len() <= 256 && unsafe { getentropy(out.as_mut_ptr().cast(), out.len()) } == 0
}

fn address(a: &SockAddrIn) -> Addr {
    Addr { ip: a.ip, port: u16::from_be_bytes(a.port) }
}

fn raw(a: Addr) -> SockAddrIn {
    SockAddrIn { len: SIZE as u8, family: AF_INET, port: a.port.to_be_bytes(), ip: a.ip, zero: [0; 8] }
}

unsafe fn transmit(out: Vec<regle::Out>) {
    for o in out {
        let to = raw(o.to);
        sendto(o.socket as c_int, o.bytes.as_ptr().cast(), o.bytes.len(), 0, &to, SIZE);
    }
}

unsafe extern "C" fn hook_sendto(fd: c_int, buf: *const c_void, len: usize, flags: c_int, to: *const SockAddrIn, tolen: u32) -> isize {
    if !on() || buf.is_null() || to.is_null() || tolen < SIZE || (*to).family != AF_INET {
        return sendto(fd, buf, len, flags, to, tolen);
    }
    let mut there = *to;
    let wanted = address(&there);
    let bytes = std::slice::from_raw_parts(buf as *const u8, len);
    let (actual, out) = with(|r, now| r.send(now, fd as usize, wanted, std::iter::once(bytes)));
    // First, as the caller reads `errno` after its own datagram.
    transmit(out);
    if actual != wanted {
        there = raw(actual);
        return sendto(fd, buf, len, flags, &there, SIZE);
    }
    sendto(fd, buf, len, flags, to, tolen)
}

unsafe extern "C" fn hook_recvfrom(fd: c_int, buf: *mut c_void, len: usize, flags: c_int, from: *mut SockAddrIn, fromlen: *mut u32) -> isize {
    if on() {
        transmit(commun::tick()); // ENet asks all the time, also when nothing arrives.
    }
    loop {
        let n = recvfrom(fd, buf, len, flags, from, fromlen);
        if n <= 0 || !on() || buf.is_null() || from.is_null() || fromlen.is_null() || *fromlen < SIZE || (*from).family != AF_INET || flags != 0 {
            return n;
        }
        let bytes = std::slice::from_raw_parts(buf as *const u8, (n as usize).min(len));
        let source = address(&*from);
        let (got, out) = with(|r, now| r.receive(now, fd as usize, source, bytes));
        transmit(out);
        match got {
            Received::Mine => *fromlen = SIZE,
            Received::Game(a) => {
                if a != source {
                    *from = raw(a);
                }
                return n;
            }
        }
    }
}

/// `Civ6Proxy_Reseau()`: see `commun::notes`.
unsafe extern "C-unwind" fn lua_reseau(l: *mut c_void) -> c_int {
    rendre(l, &commun::notes(|c| super::relink::player_of(c as u64)))
}

/// Native of `partie.lua`, published with those of macos_salon.rs.
pub(crate) const NATIVES_PARTIE: [(LuaCFn, &str); 1] = [(lua_reseau, "Civ6Proxy_Reseau\0")];

/// Before the game opens a socket.
pub(crate) unsafe fn install(mh: *const macho::MachHeader64, slide: isize) -> Result<(), String> {
    if !regle::enabled(&lire().unwrap_or_default()) {
        log("network change: off (reseau_change=off)");
        return Ok(());
    }
    let r = macho::hook_import(mh, slide, "_recvfrom", hook_recvfrom as *const () as usize)?;
    if r == 0 {
        return Err("import recvfrom not found in the exe".into());
    }
    let s = macho::hook_import(mh, slide, "_sendto", hook_sendto as *const () as usize)?;
    if s == 0 {
        return Err("import sendto not found in the exe".into());
    }
    commun::ON.store(true, std::sync::atomic::Ordering::Relaxed);
    log(&format!("network change: a LAN match survives a new address ({r} + {s} imports)"));
    Ok(())
}
