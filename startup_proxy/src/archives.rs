//! Archives du jeu (`AutoArchive`) et gestionnaire de synchro : décalages et lectures communs à
//! `creation_sur_place`, `loyaute` et `relecture_sur_place`, sous Windows et sous macOS.
//!
//! macOS (Civ6 Aspyr 1.4.6), relevé dans l'exe des deux architectures, où ils sont les mêmes : l'ensemble
//! des variables modifiées, un `std::set` de la libc++, y a 8 octets de plus, et tout ce qui le suit dans
//! l'archive est décalé d'autant (`FAutoArchive::SetID`, `0x1015fe61c` en arm64, `0x1016ee9e0` en x86_64 :
//! clé en `+0x60`, inscrite en `+0x50`, gestionnaire en `+0x58`). Le gestionnaire est le même : seaux en
//! `+0x18`, table virtuelle sans décalage (ses destructeurs sont à la fin).

use super::exe::rd;

/// Décalage sous Windows, puis sous macOS.
pub const fn selon(windows: usize, mac: usize) -> usize {
    if cfg!(target_os = "macos") {
        mac
    } else {
        windows
    }
}

// Archive : ses variables {début, fin, capacité}, inscrite, son gestionnaire, sa clé, le nom de son type
// {début, fin}.
pub const AR_VARS: usize = 0x08;
pub const AR_VARS_END: usize = 0x10;
pub const AR_VARS_CAP: usize = 0x18;
pub const AR_REGISTERED: usize = selon(0x48, 0x50);
pub const AR_MGR: usize = selon(0x50, 0x58);
pub const AR_KEY: usize = selon(0x58, 0x60);
pub const AR_TYPE: usize = selon(0x60, 0x68);
pub const AR_TYPE_END: usize = selon(0x68, 0x70);
/// La clé d'une archive que le jeu n'inscrit pas.
pub const SANS_CLE: u64 = 0xffff_ffff;
// Gestionnaire : ses archives inscrites, table de hachage de nœuds {clé, archive, suivant} ; sa table
// virtuelle : inscrire, désinscrire une archive.
pub const MGR_BUCKETS: usize = 0x18;
pub const MGR_NODE_ARCHIVE: usize = 0x08;
pub const MGR_NODE_NEXT: usize = 0x10;
pub const MGR_REGISTER: usize = 0x00;
pub const MGR_UNREGISTER: usize = 0x08;

pub unsafe fn wr<T: Copy>(at: usize, v: T) {
    std::ptr::write_unaligned(at as *mut T, v)
}

/// La fonction de l'emplacement `slot` de la table virtuelle de `obj`.
pub unsafe fn vfn<F: Copy>(obj: usize, slot: usize) -> F {
    std::mem::transmute_copy::<usize, F>(&rd::<usize>(rd::<usize>(obj) + slot))
}

/// Au-delà, la table n'est pas celle attendue.
const MAX_SEAUX: u32 = 1 << 20;

/// Nœuds d'une table de hachage du jeu : seaux en `[table]`, leur nombre (u32) en `[table+8]`, chaque
/// nœud donnant le suivant en `next`.
pub unsafe fn noeuds(table: usize, next: usize) -> Vec<usize> {
    let (seaux, n) = (rd::<usize>(table), rd::<u32>(table + 8));
    let mut out = Vec::new();
    if seaux == 0 || n > MAX_SEAUX {
        return out;
    }
    for k in 0..n as usize {
        let mut node = rd::<usize>(seaux + 8 * k);
        while node != 0 {
            out.push(node);
            node = rd::<usize>(node + next);
        }
    }
    out
}

/// Le nœud de `cle` dans une table de hachage du jeu, dont la clé est le premier champ de chaque nœud.
pub unsafe fn noeud(table: usize, next: usize, cle: u64) -> Option<usize> {
    let (seaux, n) = (rd::<usize>(table), rd::<u32>(table + 8));
    if seaux == 0 || n == 0 || n > MAX_SEAUX {
        return None;
    }
    let mut node = rd::<usize>(seaux + ((cle as u32) % n) as usize * 8);
    while node != 0 {
        if rd::<u64>(node) == cle {
            return Some(node);
        }
        node = rd::<usize>(node + next);
    }
    None
}

/// L'archive inscrite sous `cle` dans le gestionnaire.
pub unsafe fn inscrite(mgr: usize, cle: u64) -> Option<usize> {
    noeud(mgr + MGR_BUCKETS, MGR_NODE_NEXT, cle).map(|n| rd::<usize>(n + MGR_NODE_ARCHIVE))
}

/// Le type de cette archive s'appelle `nom`.
pub unsafe fn est_du_type(archive: usize, nom: &[u8]) -> bool {
    let (d, f) = (rd::<usize>(archive + AR_TYPE), rd::<usize>(archive + AR_TYPE_END));
    d != 0 && f >= d && f - d == nom.len() && std::slice::from_raw_parts(d as *const u8, nom.len()) == nom
}

/// Texte du jeu {début, fin}, 128 octets au plus.
pub unsafe fn texte(debut: usize, fin: usize) -> Option<String> {
    if debut == 0 || fin <= debut || fin - debut > 128 {
        return None;
    }
    let b = std::slice::from_raw_parts(debut as *const u8, fin - debut);
    Some(String::from_utf8_lossy(b).trim_end_matches('\0').to_string())
}

/// Nom du type de cette archive.
pub unsafe fn type_de(archive: usize) -> Option<String> {
    texte(rd::<usize>(archive + AR_TYPE), rd::<usize>(archive + AR_TYPE_END))
}
