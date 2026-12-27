//! A LAN match survives a changed network address.
//!
//! Civ6 speaks ENet in a LAN match (also over a VPN). ENet knows a player by a number and drops,
//! without a word, a packet that names a player but comes from another IP address than before (read
//! in the exe of 2017, `140c0f1e8`, and in the one of macOS, `100ccb738`). Its own time limits are
//! never switched on, so nobody is dropped either: a cable pulled out while Wi-Fi goes on, or a new
//! address from the router, and the match waits forever for the end of the turn. Matches over Steam
//! or Epic do not come here: their transport knows players by their account.
//!
//! What BGE does: between ENet and its socket it translates the old address of a player into the
//! new one, both ways, once that player has proven to be the same (reseau_regle.rs: the rule, and
//! what protects a player's place). Both sides of a link need BGE; a player without it is as before.
//! After 20 s without a packet the player is told what helps: joining again.
//!
//! - ENet sends with `WSASendTo` and receives with `WSARecvFrom`: the two slots of the exe's import
//!   table are replaced, no address of the exe is used. The search for LAN matches uses `sendto` and
//!   `recvfrom`, other imports. Without the two imports nothing is installed.
//! - Windows reports a datagram that reached a closed port as an error (`WSAECONNRESET`) of the next
//!   receive, and the game then searches all its addresses, 0.25 s each. BGE hides that error, one
//!   for each datagram of its own at most (`regle::Resets`).
//! - `reseau_change=off` in `rollover_proxy.cfg`: nothing is installed.
//!
//! **Not run on Windows yet.** Read in the old exe 1.0.3.31 only: each of the two imports has ENet
//! as its one caller, without overlapped operation. `imports_in_the_exes` checks the current ones.

use crate::{exe, log, win};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[path = "reseau_regle.rs"]
mod regle;
#[path = "reseau_commun.rs"]
mod commun;
use commun::{on, with};
use regle::{Addr, Received, Resets};

const AF_INET: u16 = 2;
const WSAECONNRESET: u32 = 10054;
const DLL: &str = "ws2_32.dll";

/// `sockaddr_in` of Windows.
#[repr(C)]
#[derive(Clone, Copy)]
struct SockAddrIn {
    family: u16,
    port: [u8; 2],
    ip: [u8; 4],
    zero: [u8; 8],
}
const SIZE: i32 = std::mem::size_of::<SockAddrIn>() as i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct WsaBuf {
    len: u32,
    buf: *mut u8,
}

type SendTo = unsafe extern "system" fn(usize, *const WsaBuf, u32, *mut u32, u32, *const SockAddrIn, i32, *mut c_void, *mut c_void) -> i32;
type RecvFrom = unsafe extern "system" fn(usize, *const WsaBuf, u32, *mut u32, *mut u32, *mut SockAddrIn, *mut i32, *mut c_void, *mut c_void) -> i32;

static SEND: AtomicUsize = AtomicUsize::new(0);
static RECV: AtomicUsize = AtomicUsize::new(0);
static RESETS: Mutex<Resets> = Mutex::new(Resets::new());

/// `BCryptGenRandom` with the system's generator, looked up on first use (not under the loader lock).
fn random(out: &mut [u8]) -> bool {
    type Gen = unsafe extern "system" fn(*mut c_void, *mut u8, u32, u32) -> i32;
    const SYSTEM_GENERATOR: u32 = 2;
    static GEN: AtomicUsize = AtomicUsize::new(0);
    unsafe {
        if GEN.load(Ordering::Relaxed) == 0 {
            let dll = win::LoadLibraryW(win::wide("bcrypt.dll").as_ptr());
            if dll.is_null() {
                return false;
            }
            GEN.store(win::GetProcAddress(dll, c"BCryptGenRandom".as_ptr().cast()) as usize, Ordering::Relaxed);
        }
        let f = GEN.load(Ordering::Relaxed);
        if f == 0 {
            return false;
        }
        let f: Gen = std::mem::transmute(f);
        f(std::ptr::null_mut(), out.as_mut_ptr(), out.len() as u32, SYSTEM_GENERATOR) == 0
    }
}

fn address(a: &SockAddrIn) -> Addr {
    Addr { ip: a.ip, port: u16::from_be_bytes(a.port) }
}

fn raw(a: Addr) -> SockAddrIn {
    SockAddrIn { family: AF_INET, port: a.port.to_be_bytes(), ip: a.ip, zero: [0; 8] }
}

unsafe fn transmit(out: Vec<regle::Out>) {
    let send: SendTo = std::mem::transmute(SEND.load(Ordering::Relaxed));
    for mut o in out {
        let buf = WsaBuf { len: o.bytes.len() as u32, buf: o.bytes.as_mut_ptr() };
        let (to, mut sent) = (raw(o.to), 0);
        RESETS.lock().unwrap_or_else(|e| e.into_inner()).sent(commun::now_ms());
        send(o.socket, &buf, 1, &mut sent, 0, &to, SIZE, std::ptr::null_mut(), std::ptr::null_mut());
    }
}

unsafe extern "system" fn hook_send(s: usize, bufs: *const WsaBuf, count: u32, sent: *mut u32, flags: u32, to: *const SockAddrIn, tolen: i32, overlapped: *mut c_void, done: *mut c_void) -> i32 {
    let send: SendTo = std::mem::transmute(SEND.load(Ordering::Relaxed));
    let known = on() && !bufs.is_null() && count > 0 && !to.is_null() && tolen >= SIZE && (*to).family == AF_INET;
    if !known || !overlapped.is_null() || !done.is_null() {
        return send(s, bufs, count, sent, flags, to, tolen, overlapped, done);
    }
    let wanted = address(&*to);
    let parts = std::slice::from_raw_parts(bufs, count as usize);
    let parts = parts.iter().filter(|b| !b.buf.is_null() && b.len > 0).map(|b| std::slice::from_raw_parts(b.buf as *const u8, b.len as usize));
    let (actual, out) = with(|r, now| r.send(now, s, wanted, parts));
    // First, as the caller reads the error of its own datagram.
    transmit(out);
    if actual != wanted {
        let there = raw(actual);
        return send(s, bufs, count, sent, flags, &there, SIZE, overlapped, done);
    }
    send(s, bufs, count, sent, flags, to, tolen, overlapped, done)
}

unsafe extern "system" fn hook_recv(s: usize, bufs: *const WsaBuf, count: u32, received: *mut u32, flags: *mut u32, from: *mut SockAddrIn, fromlen: *mut i32, overlapped: *mut c_void, done: *mut c_void) -> i32 {
    let recv: RecvFrom = std::mem::transmute(RECV.load(Ordering::Relaxed));
    let known = on() && !bufs.is_null() && count == 1 && !received.is_null() && !flags.is_null() && !from.is_null() && !fromlen.is_null();
    if !known || !overlapped.is_null() || !done.is_null() || *flags != 0 {
        return recv(s, bufs, count, received, flags, from, fromlen, overlapped, done);
    }
    transmit(commun::tick()); // ENet asks all the time, also when nothing arrives.
    let room = *fromlen;
    loop {
        let r = recv(s, bufs, count, received, flags, from, fromlen, overlapped, done);
        if r != 0 {
            if win::GetLastError() == WSAECONNRESET && RESETS.lock().unwrap_or_else(|e| e.into_inner()).is_mine(commun::now_ms()) {
                (*flags, *fromlen) = (0, room);
                continue;
            }
            return r;
        }
        let buf = *bufs;
        if buf.buf.is_null() || *fromlen < SIZE || (*from).family != AF_INET {
            return r;
        }
        let bytes = std::slice::from_raw_parts(buf.buf as *const u8, (*received).min(buf.len) as usize);
        let source = address(&*from);
        let (got, out) = with(|r, now| r.receive(now, s, source, bytes));
        transmit(out);
        match got {
            Received::Mine => (*flags, *fromlen) = (0, room),
            Received::Game(a) => {
                if a != source {
                    *from = raw(a);
                }
                return r;
            }
        }
    }
}

/// `Civ6Proxy_Reseau()`: see `commun::notes`.
pub(crate) unsafe extern "C-unwind" fn lua_reseau(l: *mut c_void) -> i32 {
    let Some(h) = crate::options::hks() else { return 0 };
    crate::options::push_str(h, l, &commun::notes(|c| crate::relink::player_of(c)));
    1
}

/// In DllMain: the import table of the exe is filled, the game has no socket yet.
pub unsafe fn install(module: usize) {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if !regle::enabled(&cfg) {
        log("network change: off (reseau_change=off)");
        return;
    }
    let slots = (exe::iat_slot(module, DLL, "WSARecvFrom"), exe::iat_slot(module, DLL, "WSASendTo"));
    let (Some(recv), Some(send)) = slots else {
        log("network change: imports WSARecvFrom and WSASendTo not found in the exe, nothing installed");
        return;
    };
    RECV.store(exe::rd::<usize>(recv), Ordering::Relaxed);
    SEND.store(exe::rd::<usize>(send), Ordering::Relaxed);
    // Each hook alone only passes on: `on` once both are there.
    if exe::write_slot(recv, hook_recv as RecvFrom as usize) && exe::write_slot(send, hook_send as SendTo as usize) {
        commun::ON.store(true, Ordering::Relaxed);
        log("network change: a LAN match survives a new address");
    } else {
        log("network change: imports of the exe not writable, nothing changed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two imports, by name, in every known exe that is there.
    #[test]
    fn imports_in_the_exes() {
        crate::motifs::pour_chaque_exe(|path, _, image| unsafe {
            for f in ["WSARecvFrom", "WSASendTo"] {
                assert!(exe::iat_slot(image, DLL, f).is_some(), "{path}: {f}");
            }
        });
    }
}
