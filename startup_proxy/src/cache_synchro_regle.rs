//! Règles du cache des hachages de l'hôte au contrôle de synchro, communes à Windows
//! (cache_synchro.rs, qui dit le pourquoi) et à macOS (macos_cache_synchro.rs) : modes, cache par
//! génération, bilan d'une génération.

use std::collections::HashMap;

/// (débuts de contrôle, inscriptions et désinscriptions d'archives, marques des messages de GameCore).
pub type Generation = (u64, u64, u64);

// ---------------------------------------------------------------------------------------------
// Cache

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Off,
    On,
    Verify,
}

/// `cache_synchro=on|verify|off`, la dernière ligne l'emporte ; `on` par défaut.
pub fn mode(cfg: &str) -> Mode {
    match cfg.lines().filter_map(|l| l.trim().strip_prefix("cache_synchro=")).last().map(str::trim) {
        Some("off") => Mode::Off,
        Some("verify") => Mode::Verify,
        _ => Mode::On,
    }
}

#[derive(Clone, Copy)]
struct Entry {
    archive: usize,
    hash: u32,
}

#[derive(Default, Debug, PartialEq)]
pub struct Stats {
    pub reused: u64,
    pub computed: u64,
    /// `verify` : valeurs gardées qui auraient servi, et celles qui différaient du recalcul.
    pub checked: u64,
    pub differed: u64,
}

#[derive(Default)]
pub struct Cache {
    generation: Generation,
    entries: HashMap<u64, Entry>,
    pub stats: Stats,
}

/// Ce qui a clos une génération, pour le journal.
pub fn closed_by(old: Generation, new: Generation) -> String {
    let mut why = Vec::new();
    if new.0 != old.0 {
        why.push("new sync check".to_string());
    }
    if new.1 != old.1 {
        why.push(format!("{} archive (un)registration(s)", new.1.wrapping_sub(old.1)));
    }
    if new.2 != old.2 {
        why.push(format!("{} GameCore message mark(s)", new.2.wrapping_sub(old.2)));
    }
    why.join(", ")
}

impl Cache {
    /// Passe à la génération `now` : vide le cache, et rend le bilan de la précédente si elle a
    /// servi.
    pub fn roll(&mut self, now: Generation) -> Option<(Stats, String)> {
        if self.generation == now {
            return None;
        }
        let old = std::mem::replace(&mut self.generation, now);
        self.entries.clear();
        let stats = std::mem::take(&mut self.stats);
        (stats.reused + stats.computed + stats.checked > 0).then(|| (stats, closed_by(old, now)))
    }

    /// La valeur gardée pour cette archive, si elle vaut le hachage annoncé par le client.
    pub fn get(&self, key: u64, archive: usize, client: u32) -> Option<u32> {
        self.entries.get(&key).filter(|e| e.archive == archive && e.hash == client).map(|e| e.hash)
    }

    /// Range un hachage calculé pendant la génération `during`, si elle est toujours en cours.
    pub fn put(&mut self, during: Generation, key: u64, archive: usize, hash: u32) {
        if self.generation == during {
            self.entries.insert(key, Entry { archive, hash });
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings() {
        assert_eq!(mode("cache_synchro=on"), Mode::On);
        assert_eq!(mode("cache_synchro=nonsense"), Mode::On);
        assert_eq!(mode(""), Mode::On, "on par défaut");
        assert_eq!(mode("cache_synchro=off\r\n"), Mode::Off);
        assert_eq!(mode("cache_synchro=verify"), Mode::Verify);
        assert_eq!(mode("cache_synchro=off\ncache_synchro=on"), Mode::On, "la dernière ligne l'emporte");
    }

    #[test]
    fn kept_only_for_the_same_generation_archive_and_client_hash() {
        let mut c = Cache::default();
        let g = (1, 0, 0);
        assert!(c.roll(g).is_none(), "rien n'a servi");
        c.put(g, 7, 0x1000, 0xabc);
        assert_eq!(c.get(7, 0x1000, 0xabc), Some(0xabc));
        assert_eq!(c.get(7, 0x1000, 0xabd), None, "autre hachage annoncé : recalculé");
        assert_eq!(c.get(7, 0x2000, 0xabc), None, "autre archive sous la même clé");
        c.put((1, 0, 1), 8, 0x1000, 0x1);
        assert_eq!(c.get(8, 0x1000, 0x1), None, "calculé pendant une autre génération : pas gardé");
        c.stats.reused = 1;
        let (s, why) = c.roll((1, 0, 2)).unwrap();
        assert_eq!(s.reused, 1);
        assert_eq!(why, "2 GameCore message mark(s)");
        assert_eq!(c.get(7, 0x1000, 0xabc), None, "génération nouvelle : vidé");
    }

    #[test]
    fn what_closed_a_generation() {
        assert_eq!(closed_by((1, 5, 9), (2, 7, 9)), "new sync check, 2 archive (un)registration(s)");
    }

}
