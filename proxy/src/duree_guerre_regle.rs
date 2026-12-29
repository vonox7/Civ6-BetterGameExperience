//! Durée minimale d'une guerre, option de partie « Minimum War Duration (BGE) »
//! (`BGD_DUREE_GUERRE`) : ce qui est commun à Windows (duree_guerre.rs), à macOS (duree_guerre_mac.rs) et
//! au proxy de démarrage, qui reçoit la valeur de l'interface.

use std::sync::atomic::{AtomicI32, Ordering};

/// GlobalParameters du jeu : `DIPLOMACY_WAR_MIN_TURNS` (i32), au même décalage sur toutes les versions.
#[allow(dead_code)] // proxy de GameCore seulement
pub const CHAMP: usize = 0x2a0;

/// Valeurs admises de `DIPLOMACY_WAR_MIN_TURNS`, avant la mise à l'échelle par la vitesse de partie.
/// Les mêmes que `choix` de startup_proxy/src/option_partie.lua, sans son 0 (« ne rien changer »). En
/// vitesse en ligne : 5, 8, 10, 12, 15 et 20 tours.
pub const VALEURS: [i32; 6] = [5, 10, 15, 19, 23, 30];

/// La valeur si elle est admise, sinon 0 (ne rien changer).
pub fn admise(valeur: i32) -> i32 {
    if VALEURS.contains(&valeur) { valeur } else { 0 }
}

/// Valeur passée par l'interface, un entier en texte (HavokScript peut l'écrire `10.0`). Texte vide,
/// invalide ou valeur hors de la liste : 0.
#[allow(dead_code)] // proxy de démarrage seulement
pub fn lire(texte: &str) -> i32 {
    match texte.trim().parse::<f64>() {
        // Conversion bornée : NaN donne 0, une valeur trop grande la borne, tous deux hors de la liste.
        Ok(v) if v.fract() == 0.0 => admise(v as i32),
        _ => 0,
    }
}

/// Ce qu'il faut écrire dans le champ du jeu, qui vaut `champ` : `Some` seulement si le correctif
/// s'applique (`actif` : correctifs POL actifs, partie en réseau en direct), que l'option donne une
/// valeur admise et que le champ ne l'a pas déjà.
#[allow(dead_code)] // proxy de GameCore seulement
pub fn a_ecrire(actif: bool, option: i32, champ: i32) -> Option<i32> {
    let v = admise(option);
    (actif && v != 0 && v != champ).then_some(v)
}

/// Met la valeur de l'option dans les GlobalParameters de la partie (`parametres`, 0 hors partie), s'il y
/// a lieu. Rend (avant, après) quand le champ a changé : une fois par partie, le jeu refaisant l'objet à
/// chacune. Accès atomiques : l'interface et la simulation peuvent passer ici en même temps.
///
/// # Safety
/// `parametres` est nul ou l'adresse d'un objet GlobalParameters vivant.
#[allow(dead_code)] // proxy de GameCore seulement
pub unsafe fn appliquer(parametres: usize, actif: bool, option: i32) -> Option<(i32, i32)> {
    if parametres == 0 {
        return None;
    }
    let champ = &*((parametres + CHAMP) as *const AtomicI32);
    let v = a_ecrire(actif, option, champ.load(Ordering::Relaxed))?;
    let avant = champ.swap(v, Ordering::Relaxed);
    (avant != v).then_some((avant, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un objet du jeu simulé : seul le champ change, une fois, et seulement s'il le faut.
    #[test]
    fn champ_du_jeu() {
        let mut objet = [0x5a5a_5a5ai32; 0x100];
        objet[CHAMP / 4] = 19;
        let temoin = objet;
        let p = objet.as_mut_ptr() as usize;
        unsafe {
            assert_eq!(appliquer(0, true, 10), None, "hors partie : rien");
            assert_eq!(appliquer(p, false, 10), None, "correctifs POL coupés");
            assert_eq!(appliquer(p, true, 0), None, "option par défaut");
            assert_eq!(appliquer(p, true, 12), None, "valeur hors du menu");
            assert_eq!(std::ptr::read_volatile(&objet), temoin, "rien n'a été touché");
            assert_eq!(appliquer(p, true, 10), Some((19, 10)));
            assert_eq!(appliquer(p, true, 10), None, "déjà fait : ni écriture ni ligne de journal");
        }
        let lu = unsafe { std::ptr::read_volatile(&objet) };
        for (i, (a, b)) in lu.iter().zip(temoin).enumerate() {
            assert_eq!(*a, if i == CHAMP / 4 { 10 } else { b }, "mot {i}");
        }
    }

    #[test]
    fn liste_blanche() {
        for v in VALEURS {
            assert_eq!(admise(v), v);
        }
        for v in [0, 1, -10, 8, 12, 20, 9, 11, 31, 100, i32::MIN, i32::MAX] {
            assert_eq!(admise(v), 0, "{v}");
        }
    }

    #[test]
    fn texte_de_l_interface() {
        for (t, v) in [("10", 10), ("10.0", 10), (" 19 ", 19), ("5", 5), ("30", 30), ("0", 0), ("0.0", 0)] {
            assert_eq!(lire(t), v, "{t:?}");
        }
        for t in ["", "nil", "true", "10.5", "-10", "12", "1e99", "inf", "NaN", "10 tours"] {
            assert_eq!(lire(t), 0, "{t:?}");
        }
    }

    #[test]
    fn decision() {
        assert_eq!(a_ecrire(true, 10, 19), Some(10), "BBG, option à 8 tours");
        assert_eq!(a_ecrire(true, 19, 10), Some(19), "jeu de base, option à 12 tours");
        assert_eq!(a_ecrire(true, 10, 10), None, "déjà la bonne valeur");
        assert_eq!(a_ecrire(true, 0, 19), None, "option par défaut : la valeur du mod reste");
        assert_eq!(a_ecrire(false, 10, 19), None, "correctifs POL coupés, ou hors réseau en direct");
        for v in [-1, 7, 12, 1000] {
            assert_eq!(a_ecrire(true, v, 19), None, "valeur hors de la liste : {v}");
        }
    }

    /// Le menu de l'option (option_partie.lua) propose exactement ces valeurs, dans cet ordre, après
    /// son 0.
    #[test]
    fn memes_valeurs_que_le_menu() {
        let lua = include_str!("../../startup_proxy/src/option_partie.lua");
        let ligne = lua.lines().find(|l| l.contains("domaine = \"BgdDureeGuerre\"")).expect("option absente");
        let choix = &ligne[ligne.find("choix = {").expect("choix absents") + 9..];
        let valeurs: Vec<i32> = choix
            .split('{')
            .skip(1)
            .map(|c| c.trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap())
            .collect();
        assert_eq!(valeurs[0], 0);
        assert_eq!(valeurs[1..], VALEURS);
    }
}
