//! `analyse_villes` (analyse_villes.rs) sous macOS : pas encore porté. Son bit (`POL_BIT_ANALYSE_VILLES`) reste hors de
//! `POL_BITS` (version.rs) : le Mac ne l'annonce pas, et l'hôte coupe ce correctif pour tous.
//! Un portage remplace ce fichier et met le bit sur sa ligne de version.rs.

pub unsafe fn installer(_base: usize) -> Result<String, String> {
    Err("pas encore porté".into())
}
