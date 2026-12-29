//! Builds de diagnostic seulement (feature `diag`) : annonce dans le chat des départages de `priorites`
//! sous macOS, avec le bloc de Windows (proxy/src/ui_diag_priorites.lua) à la fin d'InGame.lua. La file est
//! dans le proxy de GameCore (proxy/src/priorites_diag.rs), lue par son export `BgdPrioritesDiag`.
//!
//! Une native macOS rend toujours une chaîne (macos_options.rs) : la cale change la chaîne vide en rien.

use super::journal::log;
use super::options::{publier, rendre, LuaCFn};
use super::salon::PROXY;
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::Ordering;

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

const BLOC: &str = include_str!("../../proxy/src/ui_diag_priorites.lua");

const CALE: &str = r#"
-- macOS : native à une seule chaîne (startup_proxy/src/macos_priorites_diag.rs).
if Civ6Proxy_MacDiagPriorites ~= nil and Civ6RolloverProxy_DiagPriorites == nil then
	Civ6RolloverProxy_DiagPriorites = function()
		local ligne = Civ6Proxy_MacDiagPriorites();
		if ligne ~= "" then return ligne; end
		return nil;
	end
end
"#;

/// Vide sans proxy de GameCore, ou s'il n'est pas un build de diagnostic.
unsafe fn prochaine() -> String {
    let h = PROXY.load(Ordering::Relaxed) as *mut c_void;
    if h.is_null() {
        return String::new();
    }
    let f = dlsym(h, c"BgdPrioritesDiag".as_ptr());
    if f.is_null() {
        return String::new();
    }
    let f: unsafe extern "C" fn(*mut u8, usize) -> usize = std::mem::transmute(f);
    let mut t = [0u8; 512];
    let n = f(t.as_mut_ptr(), t.len()).min(t.len());
    String::from_utf8_lossy(&t[..n]).into_owned()
}

unsafe extern "C-unwind" fn native(l: *mut c_void) -> c_int {
    rendre(l, &prochaine())
}

const NATIVES: [(LuaCFn, &str); 1] = [(native, "Civ6Proxy_MacDiagPriorites\0")];

/// InGame.lua déjà complété (`texte`), suivi de la cale et du bloc, si la native est posée.
pub unsafe fn partie(l: *mut c_void, mut texte: Vec<u8>) -> Vec<u8> {
    if !publier(l, &NATIVES) {
        log("priorites : native du diagnostic non posée, départages non annoncés");
        return texte;
    }
    texte.extend_from_slice(b"\r\n");
    texte.extend_from_slice(CALE.as_bytes());
    texte.extend_from_slice(BLOC.as_bytes());
    texte
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cale_et_bloc() {
        assert!(BLOC.contains("Civ6RolloverProxy_DiagPriorites") && CALE.contains("Civ6RolloverProxy_DiagPriorites = function()"));
        assert!(CALE.contains(NATIVES[0].1.trim_end_matches('\0')));
        // PROXY nul : rien n'est appelé.
        assert_eq!(unsafe { prochaine() }, "");
    }
}
