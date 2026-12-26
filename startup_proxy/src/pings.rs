//! Pings stuck at "0 ms" in the player list.
//!
//! The ping shown in the player list (`Network.GetPingTime`) is measured by the Steam transport
//! thread (`FSteamTransportThread`, `140864130` in the DX12 exe): every 5 s it sends each player an
//! "SP" packet and waits for the "Sp" answer; the ping is the time between the two. While an answer
//! is missing, it sends that player no new request and writes instead the time elapsed since the
//! start of the measuring round, which it has just reset: 0 ms. A single unanswered request
//! therefore freezes the link at 0 ms until a reconnection (the code meant to ask again after 10 s,
//! but measures from the wrong moment and never gets there).
//!
//! The other player ignores a request from a Steam account whose connection it has not registered
//! yet ("Received a Steam transport ping request from steamID without a registered connection"):
//! this happens when joining a game, while the links open one after the other. The link works; but
//! players rejoin "to fix the 0 ms", and a reconnection often costs a desync. Seen on 2026-11-11:
//! 0 ms to the host (who can never be relayed) and two directly linked players, 127 ms to a third.
//!
//! The fix removes the "answer pending" jump (`jnz` after `cmp qword [rdi+30h],0`): every measuring
//! round sends a new request, and the ping updates at the next answer. The other players need
//! nothing: they already answer every request from a registered account. Only the machine with BGE
//! sees correct pings.
//!
//! **EOS transport** (`FNetEOSTransportThread`: the only one of the Epic exe, 1.0.12.54, and the
//! crossplay one of the Steam exes). Same measuring round, same bug: `cmp qword [rdi+30h],0 ; jnz`
//! skips the request while an answer is pending and writes the time since the round start, reset
//! just before (`[r12+0D8h]`), then never reaches the 10 s check. The other side drops a request
//! from a player without a registered connection the same way ("Received an EOS transport ping
//! request from player %s without a registered connection"). Same fix: the `jnz` becomes two `nop`.
//! The comparison bytes are unique in each of the six exes (see `analyses/epic/README.md`).
//!
//! Settings in `rollover_proxy.cfg`: `actif=off` installs nothing (BGE's main switch);
//! `resend_pings=off` turns off this fix alone (`on` by default).

use crate::{log, win};
use std::ffi::c_void;

const BASE: u64 = 0x1_4000_0000;

/// An exe and the address of the "answer pending" comparison in one of its transport threads.
struct Exe {
    name: &'static str,
    site: u64,
}

/// Exes of 2026-11-05: same code in both, at different addresses.
const EXES: [Exe; 4] = [
    Exe { name: "DX12 1.0.12.74", site: 0x1_4086_4e91 },
    Exe { name: "DX11 1.0.12.74", site: 0x1_4086_2881 },
    Exe { name: "DX12 1.0.12.58", site: 0x1_4085_e531 },
    Exe { name: "DX11 1.0.12.58", site: 0x1_4085_e251 },
];

/// The same comparison in the EOS transport thread, in the six exes (Epic: EOS only).
const EOS_EXES: [Exe; 6] = [
    Exe { name: "DX12 1.0.12.74", site: 0x1_4082_387a },
    Exe { name: "DX11 1.0.12.74", site: 0x1_4082_22ca },
    Exe { name: "DX12 1.0.12.58", site: 0x1_4081_d45a },
    Exe { name: "DX11 1.0.12.58", site: 0x1_4081_cfaa },
    Exe { name: "DX12 1.0.12.54", site: 0x1_407e_903a },
    Exe { name: "DX11 1.0.12.54", site: 0x1_407e_65ba },
];

/// `cmp qword [rdi+30h],0 ; jnz +1Ah ; mov r14b,'P' ; mov dl,1 ; xor ecx,ecx ;
/// mov [rsp+51h],r14b ; call` (EOS transport).
const EOS_EXPECTED: [u8; 20] = [
    0x48, 0x83, 0x7f, 0x30, 0x00, 0x75, 0x1a, 0x41, 0xb6, 0x50, 0xb2, 0x01, 0x33, 0xc9, 0x44, 0x88, 0x74, 0x24, 0x51, 0xe8,
];

/// `cmp qword [rdi+30h],0 ; jnz +19h ; mov dl,1 ; mov byte [rbp+291h],'P' ; xor ecx,ecx ; call`
const EXPECTED: [u8; 19] = [
    0x48, 0x83, 0x7f, 0x30, 0x00, 0x75, 0x19, 0xb2, 0x01, 0xc6, 0x85, 0x91, 0x02, 0x00, 0x00, 0x50, 0x33, 0xc9, 0xe8,
];
/// Offset of the `jnz` in these bytes (both transports): replaced by two `nop`.
const JUMP: usize = 5;
const NOPS: [u8; 2] = [0x90, 0x90];

/// The `resend_pings` setting (last occurrence wins; `on` by default).
pub fn enabled(cfg: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix("resend_pings=")).last().map(str::trim) != Some("off")
}

/// Checks that the expected bytes are at this exe's address; `read(address, n)` returns n bytes.
fn fingerprint<'a>(exe: &Exe, expected: &[u8], read: impl Fn(u64, usize) -> &'a [u8]) -> Result<(), String> {
    let found = read(exe.site, expected.len());
    if found != expected {
        return Err(format!("unexpected bytes at {:#x}: {found:02x?}", exe.site));
    }
    Ok(())
}

unsafe fn write_code(at: usize, bytes: &[u8]) -> bool {
    let mut old = 0u32;
    if win::VirtualProtect(at as *mut c_void, bytes.len(), win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return false;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
    win::VirtualProtect(at as *mut c_void, bytes.len(), old, &mut old);
    win::FlushInstructionCache(win::GetCurrentProcess(), at as *const c_void, bytes.len());
    true
}

/// Called by DllMain: the transport threads are not running yet.
pub unsafe fn install() {
    let cfg = crate::options::read_config().map(|(t, _)| t).unwrap_or_default();
    if crate::salon::actif_off(&cfg) {
        log("pings: not installed (actif=off)");
        return;
    }
    if !enabled(&cfg) {
        log("pings: turned off (resend_pings=off)");
        return;
    }
    let module = win::GetModuleHandleW(std::ptr::null()) as usize;
    patch(module, "Steam", &EXES, &EXPECTED);
    patch(module, "EOS", &EOS_EXES, &EOS_EXPECTED);
}

/// Removes the jump in one transport thread, if this exe has it at a known address.
unsafe fn patch(module: usize, transport: &str, exes: &[Exe], expected: &[u8]) {
    let image = |address: u64| module + (address - BASE) as usize;
    let mut reasons = Vec::new();
    let Some(exe) = exes.iter().find(|exe| {
        crate::exe::for_this_game(exe.name)
            && fingerprint(exe, expected, |address, n| std::slice::from_raw_parts(image(address) as *const u8, n))
                .map_err(|e| reasons.push(format!("{}: {e}", exe.name)))
                .is_ok()
    }) else {
        log(&format!("pings: {transport} transport not patched ({})", crate::exe::no_table(&reasons)));
        return;
    };
    if write_code(image(exe.site) + JUMP, &NOPS) {
        log(&format!("pings: resend of unanswered pings installed, {transport} transport ({})", exe.name));
    } else {
        log(&format!("pings: VirtualProtect failed, {transport} transport not patched"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE_DIR: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\Base\Binaries\Win64Steam";
    const FILES: [&str; 6] = ["CivilizationVI_DX12.exe", "CivilizationVI.exe", "CivilizationVI_DX12.exe", "CivilizationVI.exe", "CivilizationVI_DX12.exe", "CivilizationVI.exe"];

    /// File offset of a virtual address, from the PE section table.
    fn offset(file: &[u8], address: u64) -> Option<usize> {
        let rd32 = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap()) as usize;
        let rd16 = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap()) as usize;
        let nt = rd32(0x3c);
        let sections = nt + 24 + rd16(nt + 20);
        let rva = (address - BASE) as usize;
        (0..rd16(nt + 6)).map(|i| sections + 40 * i).find_map(|s| {
            let (va, size, raw) = (rd32(s + 12), rd32(s + 16), rd32(s + 20));
            (rva >= va && rva < va + size).then(|| rva - va + raw)
        })
    }

    /// Each address matches its own exe, and only that one; the bytes occur once in it. Steam
    /// transport: not in the 1.0.12.54 exes (Epic, EOS only). EOS transport: in all six.
    #[test]
    fn bytes_in_exes() {
        for (i, name) in FILES.iter().enumerate() {
            let Ok(file) = std::fs::read(crate::test_exe(EXE_DIR, i, name)) else {
                eprintln!("{name} missing, test skipped");
                continue;
            };
            let read = |address: u64, n: usize| offset(&file, address).map_or(&[][..], |o| &file[o..][..n]);
            for (exes, expected) in [(&EXES[..], &EXPECTED[..]), (&EOS_EXES[..], &EOS_EXPECTED[..])] {
                for (j, exe) in exes.iter().enumerate() {
                    let r = fingerprint(exe, expected, read);
                    if i == j {
                        assert_eq!(r, Ok(()), "{} on {name}", exe.name);
                    } else {
                        assert!(r.is_err(), "the {} address must not match {name}", exe.name);
                    }
                }
                let count = file.windows(expected.len()).filter(|w| *w == expected).count();
                assert_eq!(count, usize::from(i < exes.len()), "the comparison bytes must be unique in {name} ({i})");
            }
        }
    }

    #[test]
    fn replaced_jump() {
        assert_eq!(EXPECTED[JUMP], 0x75, "short jnz");
        assert_eq!(EXPECTED[JUMP + 1], 0x19, "to the code that writes the 0 ping");
        assert_eq!(EOS_EXPECTED[JUMP], 0x75, "short jnz (EOS)");
        assert_eq!(EOS_EXPECTED[JUMP + 1], 0x1a, "to the code that writes the 0 ping (EOS)");
    }

    #[test]
    fn setting() {
        assert!(enabled(""));
        assert!(!enabled("resend_pings=off\r\n"));
        assert!(enabled("resend_pings=off\nresend_pings=on\n"), "the last occurrence wins");
    }
}
