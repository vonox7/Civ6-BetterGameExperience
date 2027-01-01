//! The rules of the network message guard that do not depend on the exe: which counts are
//! impossible, which configuration messages are not applied, and the counters said in the chat.
//! Shared by the Windows module (`messages.rs`) and the macOS loader (`macos_messages.rs`): the
//! deserializer reads the same fields in both games (`Data_Variant.cpp`), only the addresses differ.

use std::sync::atomic::{AtomicU32, Ordering};

/// Plus d'entrées qu'aucune carte ou liste d'un message n'en a (quelques dizaines en pratique).
pub const MAX_ENTREES: u32 = 100_000;
/// Tampon brut d'un variant (chaîne, tableau d'octets) : un message fait quelques Ko.
pub const MAX_TAMPON: u64 = 16 << 20;
/// Scalaire d'un variant : élément × longueur, 8 octets en pratique.
pub const MAX_SCALAIRE: u64 = 4096;
/// Written before the root map count; still there after the read, the read failed. Not a possible
/// count.
pub const NON_LU: u32 = 0x7fff_fffe;
/// The count of the 2026-11-09 freeze ("Cata" read as an integer), injected by test mode.
pub const COMPTE_DU_GEL: u32 = 0x6174_6143;
/// Messages read with a correction and not processed yet: at most this many are remembered.
pub const MAX_ABIMES: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Regle {
    /// Un nombre d'entrées.
    Compte,
    /// Un nombre d'entrées, ou, négatif, le mot de drapeaux du format nommé (laissé tel quel).
    CompteOuDrapeaux,
    /// La longueur d'un variant. Ses drapeaux sont lus avant elle, et rangés juste après elle en
    /// mémoire : à destination + 4 (`DeserializeDataVariant`, drapeaux en variant + 0xC, longueur
    /// en variant + 8 ; vérifié dans Ghidra le 2026-11-10, et dans l'exe macOS le 2026-12-17).
    Longueur,
}

/// The seven reads, in the order of each exe table's return addresses.
pub const SITES: [(&str, Regle); 7] = [
    ("carte : paires", Regle::Compte),
    ("carte : entrées", Regle::Compte),
    ("carte nommée : compte", Regle::CompteOuDrapeaux),
    ("carte nommée : compte après drapeaux", Regle::Compte),
    ("liste : compte", Regle::Compte),
    ("variant : longueur", Regle::Longueur),
    ("configuration : clés changées", Regle::Compte),
];
/// The read where test mode injects the freeze count: "carte : entrées".
pub const SITE_INJECTION: usize = 1;
/// The root map count of `NetGameConfig` and `NetPlayerInfo`: "carte nommée : compte".
pub const SITE_RACINE: usize = 2;

/// The messages whose handler clears a configuration before copying the received map into it.
pub const MESSAGES: [&str; 2] = ["NetGameConfig", "NetPlayerInfo"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Off,
    On,
    /// La garde, plus une injection du compte du gel à la première lecture « carte : entrées ».
    Test,
}

/// Le réglage `garde_messages` de `rollover_proxy.cfg` (dernière occurrence ; `on` par défaut).
/// Lu seulement avec la feature `diag` sous Windows.
#[allow(dead_code)]
pub fn mode(cfg: &str) -> Mode {
    match cfg.lines().filter_map(|l| l.trim().strip_prefix("garde_messages=")).last().map(str::trim) {
        Some("off") => Mode::Off,
        Some("test") => Mode::Test,
        _ => Mode::On,
    }
}

/// Pourquoi la valeur lue est impossible, ou `None` si elle est plausible. `drapeaux` ne sert qu'à
/// la règle `Longueur`.
pub fn absurde(regle: Regle, valeur: u32, drapeaux: u32) -> Option<&'static str> {
    match regle {
        Regle::CompteOuDrapeaux if valeur & 0x8000_0000 != 0 => None,
        Regle::Compte | Regle::CompteOuDrapeaux => (valeur > MAX_ENTREES).then_some("compte"),
        Regle::Longueur => {
            // Carte ou liste (bits 25 à 28, 30) : la longueur ne sert pas.
            if drapeaux & 0x5e00_0000 != 0 {
                return None;
            }
            let octets = u64::from(drapeaux & 0xff_ffff) * u64::from(valeur);
            let limite = if drapeaux & 0x0100_0000 != 0 { MAX_TAMPON } else { MAX_SCALAIRE };
            (octets > limite).then_some("longueur")
        }
    }
}

/// L'identifiant d'un `NetPlayerInfo` est-il applicable ? -1 (aucun joueur) : le jeu ne fait rien ;
/// sinon, un emplacement existant.
pub fn joueur_valide(id: i32, emplacements: usize) -> bool {
    id == -1 || usize::try_from(id).is_ok_and(|i| i < emplacements)
}

#[cfg(any(windows, test))]
pub fn game_view_active(game: usize, current: usize) -> bool {
    game != 0 && game == current
}

#[cfg(any(windows, test))]
pub fn stale_player_info(in_game: bool, current: Option<u32>, incoming: Option<u32>) -> bool {
    let resolved = |id: Option<u32>| id.is_some_and(|id| id != u32::MAX);
    in_game && resolved(current) && !resolved(incoming)
}

/// Would this `NetGameConfig` wipe the game configuration? No changed key (whole replacement) and an
/// empty map (first entry = end marker).
pub fn wipes_configuration(changed_keys: u32, first: usize, end: usize) -> bool {
    changed_keys == 0 && first == end
}

/// Corrections made since startup (logged).
pub static CORRECTIONS: AtomicU32 = AtomicU32::new(0);
/// Impossible counts not yet said in the chat (`a_annoncer`): each would have frozen the game.
static A_ANNONCER: AtomicU32 = AtomicU32::new(0);
/// Configuration wipes refused, not yet said in the chat (`wipes_to_announce`).
static WIPES: AtomicU32 = AtomicU32::new(0);

/// An impossible count replaced (log, chat: a freeze prevented); the total of corrections.
pub fn compter() -> u32 {
    A_ANNONCER.fetch_add(1, Ordering::Relaxed);
    compter_seul()
}

/// A correction logged only; the total.
pub fn compter_seul() -> u32 {
    CORRECTIONS.fetch_add(1, Ordering::Relaxed) + 1
}

/// A configuration wipe refused (log, chat); the total of corrections.
pub fn compter_wipe() -> u32 {
    WIPES.fetch_add(1, Ordering::Relaxed);
    compter_seul()
}

/// Freezes prevented since the last call, reset to 0: `Civ6Proxy_GardeMessages()`, which
/// `partie.lua` asks in game to say it in the chat.
pub fn a_annoncer() -> u32 {
    A_ANNONCER.swap(0, Ordering::Relaxed)
}

/// Configuration wipes refused since the last call, reset to 0: `Civ6Proxy_GardeWipes()`.
pub fn wipes_to_announce() -> u32 {
    WIPES.swap(0, Ordering::Relaxed)
}

/// Should this correction be logged? The first twenty, then one in a hundred.
pub fn journaliser(total: u32) -> bool {
    total <= 20 || total % 100 == 0
}

/// Messages read with a correction and not processed yet (addresses). Bounded: a message destroyed
/// without being processed does not stay.
static ABIMES: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// After a message was read: `abime` if a correction was made during its read. An address reused by
/// a new message starts clean.
pub fn noter_lecture(msg: usize, abime: bool) {
    let mut liste = ABIMES.lock().unwrap_or_else(|e| e.into_inner());
    liste.retain(|&m| m != msg);
    if abime {
        if liste.len() >= MAX_ABIMES {
            liste.remove(0);
        }
        liste.push(msg);
    }
}

/// Before a message is processed: was it damaged when read? Forgotten either way.
pub fn prendre_abime(msg: usize) -> bool {
    let mut liste = ABIMES.lock().unwrap_or_else(|e| e.into_inner());
    let position = liste.iter().position(|&m| m == msg);
    position.map(|p| liste.remove(p)).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_is_allowed_in_the_lobby_even_after_a_game() {
        let picked = Some(42);
        let (lobby, loading, game) = (1, 2, 3);
        assert!(!game_view_active(0, 0));
        for incoming in [None, Some(u32::MAX)] {
            for (view, stale) in [(lobby, false), (loading, false), (game, true), (lobby, false)] {
                assert_eq!(stale_player_info(game_view_active(game, view), picked, incoming), stale);
            }
        }
    }

    #[test]
    fn only_a_resolved_leader_can_be_lost() {
        let unresolved = [None, Some(u32::MAX)];
        for current in unresolved {
            for incoming in unresolved {
                assert!(!stale_player_info(true, current, incoming));
            }
        }
        for leader in [0, 42, 0x8000_0001] {
            for missing in unresolved {
                assert!(stale_player_info(true, Some(leader), missing));
                assert!(!stale_player_info(true, missing, Some(leader)));
            }
            for current in [Some(leader), Some(55)] {
                assert!(!stale_player_info(true, current, Some(leader)));
            }
        }
    }

    #[test]
    fn reglage() {
        assert_eq!(mode(""), Mode::On);
        assert_eq!(mode("mode=coalesce\r\n"), Mode::On);
        assert_eq!(mode("garde_messages=off\r\n"), Mode::Off);
        assert_eq!(mode("garde_messages=test\r\n"), Mode::Test);
        assert_eq!(mode("garde_messages=off\ngarde_messages=on\n"), Mode::On, "la dernière occurrence compte");
    }

    #[test]
    fn annonce_remise_a_zero() {
        A_ANNONCER.store(3, Ordering::Relaxed);
        assert_eq!(a_annoncer(), 3);
        assert_eq!(a_annoncer(), 0, "une correction n'est annoncée qu'une fois");
        WIPES.store(2, Ordering::Relaxed);
        assert_eq!(wipes_to_announce(), 2);
        assert_eq!(wipes_to_announce(), 0, "a wipe is said once");
    }

    #[test]
    fn empty_whole_replacement_wipes() {
        let end = 0x1000_0030;
        assert!(wipes_configuration(0, end, end), "no changed key, empty map");
        assert!(!wipes_configuration(0, 0x2000_0000, end), "whole replacement with entries");
        assert!(!wipes_configuration(3, end, end), "only the changed keys are touched");
    }

    #[test]
    fn identifiant_du_joueur() {
        assert!(joueur_valide(-1, 0), "aucun joueur : le jeu ne fait rien");
        assert!(joueur_valide(0, 12));
        assert!(joueur_valide(11, 12));
        assert!(!joueur_valide(12, 12), "hors des emplacements");
        assert!(!joueur_valide(COMPTE_DU_GEL as i32, 64), "identifiant abîmé");
        assert!(!joueur_valide(-2, 64));
    }

    #[test]
    fn regles() {
        assert_eq!(absurde(Regle::Compte, 50, 0), None);
        assert_eq!(absurde(Regle::Compte, MAX_ENTREES, 0), None);
        assert_eq!(absurde(Regle::Compte, COMPTE_DU_GEL, 0), Some("compte"), "le compte du gel");
        assert_eq!(absurde(Regle::CompteOuDrapeaux, 0x8000_0001, 0), None, "mot de drapeaux");
        assert_eq!(absurde(Regle::CompteOuDrapeaux, 0x7fff_ffff, 0), Some("compte"));
        assert_eq!(absurde(Regle::Compte, NON_LU, 0), Some("compte"), "NON_LU n'est pas un compte possible");
        // Chaîne de 1 000 octets : plausible ; 20 Mo : non.
        assert_eq!(absurde(Regle::Longueur, 1000, 0x0100_0001), None);
        assert_eq!(absurde(Regle::Longueur, 20 << 20, 0x0100_0001), Some("longueur"));
        // Carte imbriquée : la longueur ne sert pas, quelle qu'elle soit.
        assert_eq!(absurde(Regle::Longueur, 0xffff_ffff, 0x0200_0000), None);
        // Scalaire de 4 octets : 1 élément oui, 2 000 non.
        assert_eq!(absurde(Regle::Longueur, 1, 4), None);
        assert_eq!(absurde(Regle::Longueur, 2000, 4), Some("longueur"));
    }

    #[test]
    fn messages_abimes() {
        noter_lecture(0x1000, true);
        noter_lecture(0x2000, false);
        assert!(prendre_abime(0x1000));
        assert!(!prendre_abime(0x1000), "oublié après le traitement");
        assert!(!prendre_abime(0x2000));
        noter_lecture(0x3000, true);
        noter_lecture(0x3000, false);
        assert!(!prendre_abime(0x3000), "une adresse réemployée repart propre");
        for i in 0..MAX_ABIMES + 5 {
            noter_lecture(0x10_0000 + i, true);
        }
        assert!(!prendre_abime(0x10_0000), "borné : les plus anciens sont oubliés");
        assert!(prendre_abime(0x10_0000 + MAX_ABIMES + 4));
    }
}
