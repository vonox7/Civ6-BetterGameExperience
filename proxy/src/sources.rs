//! Fixes at the source of a sync difference: a machine that loads the game (a rejoin) must end up
//! with what the machines in play have, instead of the host sending the difference again. The rules
//! and names shared by the GameCore proxy and the startup proxy, without an address of the game.
//!
//! **POL, and only among equals.** Each fix changes what a loaded game holds, so all machines must
//! run the same ones. `pol::actifs()` guards that: it is on only when all humans announce the same
//! version, and a machine with one of these fixes announces `<version>+s<bits>` (`suffixe`). A
//! machine without them (Windows, where they are not ported, or with one switched off) announces
//! something else, so the POL fixes, these included, are off for the whole match.
//!
//! **Windows.** Not ported. Known there (partie_chargee.rs, relecture.rs): post-load pass
//! `18063def0`, improvement setter `18035de10` and getter `18035b4a0`, reset of an analyzer
//! `180411781`. Missing: route setter and getter, the function that makes or removes a route, the
//! event of a removed improvement.

/// (setting, bit): each on unless `<setting>=off`, the last line counts.
pub const ANALYSEURS: (&str, u32) = ("analyseurs_charges", 1);

const TOUS: &[(&str, u32)] = &[ANALYSEURS];

fn demande(cfg: &str, nom: &str) -> bool {
    cfg.lines().filter_map(|l| l.trim().strip_prefix(nom)?.strip_prefix('=')).last().map(str::trim) != Some("off")
}

/// The fixes the settings ask for.
pub fn demandes(cfg: &str) -> u32 {
    TOUS.iter().filter(|(nom, _)| demande(cfg, nom)).map(|(_, bit)| bit).sum()
}

/// What follows the version in the lobby; nothing without a fix, like a machine that has none.
#[allow(dead_code)]
pub fn suffixe(bits: u32) -> String {
    if bits == 0 { String::new() } else { format!("+s{bits}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglages_et_suffixe() {
        let tous = demandes("");
        assert_eq!(tous, TOUS.iter().map(|t| t.1).sum::<u32>());
        assert_eq!(TOUS.iter().fold(0, |b, t| b | t.1), tous, "a bit each");
        for (nom, bit) in TOUS {
            assert_eq!(demandes(&format!("{nom}=on\n {nom}=off \n")), tous & !bit);
            assert_eq!(demandes(&format!("{nom}=off\n{nom}=on\n")), tous);
        }
        assert_eq!(suffixe(0), "");
        assert_eq!(suffixe(3), "+s3");
    }
}
