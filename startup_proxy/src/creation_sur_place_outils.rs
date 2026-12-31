//! Les pièces de GameCore dont se servent les créations et les retraits de `creation_sur_place`, communes à
//! Windows et à macOS : leurs adresses sont trouvées par `creation_sur_place_pieces.rs` ou
//! `macos_creation_sur_place_pieces.rs`. Les adresses citées sont celles de Windows (1.0.12.72).

use super::archives::{noeuds, texte};
use super::*;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(super) struct Fabrique {
    pub(super) creer: usize,
    pub(super) detruire: usize,
}

pub(super) struct Outils {
    pub(super) fabrique: HashMap<Genre, Fabrique>,
    pub(super) joueur: usize,
    pub(super) lire: usize,
    /// Donne sa clé à une archive (la création d'un modificateur l'appelle) ; sert aussi au tronçon, que
    /// la fabrique laisse sans clé.
    pub(super) donner_cle: usize,
    pub(super) unite: Unites,
    pub(super) ville: Villes,
    pub(super) ia_ville: IaVilles,
    pub(super) arbre: Arbres,
    pub(super) operation_place: usize,
    /// Retire une unité de la liste de sa formation.
    pub(super) quitter_formation: usize,
    /// Relie à une formation les unités de sa liste (`1801a43a0`, dernière étape de sa création ; sa clé
    /// et son joueur, reposés, ne changent pas).
    pub(super) lier_formation: usize,
    pub(super) contrat: Contrats,
    pub(super) poignees: Poignees,
    pub(super) quartier: Quartiers,
    pub(super) batiment: Batiments,
    pub(super) modificateur: Modificateurs,
    pub(super) troncon: Troncons,
}

pub(super) struct Unites {
    pub(super) place: usize,
    pub(super) typer: usize,
    /// Ce que `typer` appelle : la base des types, et les données d'un type.
    pub(super) base: usize,
    pub(super) donnees: usize,
    pub(super) inscrire: usize,
    pub(super) afficher: usize,
    /// Événement d'une unité, sans autre valeur.
    pub(super) evenement: usize,
    /// Rend sa place au conteneur, sans la mort de l'unité ni ses événements.
    pub(super) liberer: usize,
}

pub(super) struct Villes {
    pub(super) place: usize,
    pub(super) inscrire: usize,
    pub(super) table: usize,
    pub(super) afficher: usize,
}

pub(super) struct IaVilles {
    pub(super) place: usize,
    pub(super) preparer: usize,
    pub(super) charger: usize,
    pub(super) inscrire: usize,
    pub(super) contrats: usize,
}

pub(super) struct Arbres {
    pub(super) place: usize,
    pub(super) liens: usize,
    pub(super) abonner: usize,
    pub(super) entree: usize,
    pub(super) contrats: usize,
}

/// De quoi relier les poignées de contrats des IA, comme le chargement d'une partie.
pub(super) struct Poignees {
    /// Relie une poignée qui n'a pas de contrat (`1803fd8b0`).
    pub(super) relier: usize,
    /// (champ du joueur, décalage de la variable) des IA du joueur.
    pub(super) ia_joueur: Vec<(usize, usize)>,
    /// La partie (variable globale) et le décalage de la variable des IA religieuses.
    pub(super) religieuses: Option<(usize, usize)>,
}

pub(super) struct Contrats {
    pub(super) partie: usize,
    pub(super) variable: usize,
    pub(super) neuf: usize,
    pub(super) ajouter: usize,
}

pub(super) struct Quartiers {
    pub(super) place: usize,
    pub(super) afficher: usize,
    pub(super) carte: usize,
    pub(super) evenement: usize,
    /// Which units can stand on a plot (`PLOT_DOMAINS`), 0 when not recognised.
    pub(super) domaines: usize,
}

/// De quoi montrer un bâtiment sur la carte et l'en retirer (`BUILDING_SHOW`).
pub(super) struct Batiments {
    /// Événement d'un lieu : deux valeurs.
    pub(super) ajout: usize,
    /// Événement d'un lieu : une valeur.
    pub(super) lieu: usize,
    /// Ce que voit le joueur local.
    pub(super) vue: usize,
}

pub(super) struct Modificateurs {
    pub(super) partie: usize,
    pub(super) systeme: usize,
}

/// Où la création d'un tronçon trouve son réseau : le numéro de la partie en cours, la liste des
/// instances de partie ; et si le compteur des numéros est bien où on l'attend.
pub(super) struct Troncons {
    pub(super) partie: usize,
    pub(super) instances: usize,
    pub(super) compteur_vu: bool,
}

/// Ce que la fabrique a pour ce type.
pub(super) unsafe fn dans_la_fabrique(fabrique: usize, nom: &str) -> Option<Fabrique> {
    noeuds(fabrique + FACTORY_TABLE, FACTORY_NEXT)
        .into_iter()
        .find(|&n| texte(rd::<usize>(n + FACTORY_NAME), rd::<usize>(n + FACTORY_NAME_END)).as_deref() == Some(nom))
        .map(|n| Fabrique { creer: rd::<usize>(n + FACTORY_CREATE), detruire: rd::<usize>(n + FACTORY_DESTROY) })
}
