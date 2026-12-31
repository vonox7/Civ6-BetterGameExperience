//! Règle des relectures de la carte, commune à Windows (relecture.rs) et macOS (relecture_carte_mac.rs) :
//! la fiche et les propriétés d'une case relue, l'ordre des couches d'unités, le score d'ère que donnent
//! les moments historiques, les cases découvertes d'un joueur et le jugement de l'IA de ses villes. Les
//! fonctions du jeu sont passées par l'appelant ; les places qui dépendent du GameCore sont dans
//! `DispositionCarte`, les autres sont les mêmes sur les trois (Windows, macOS arm64 et x86_64). Voir
//! l'en-tête de relecture.rs.

/// Places qui changent d'un GameCore à l'autre.
pub(crate) struct DispositionCarte {
    /// Méthodes d'une case (vtable) : sa fiche (la commune si elle n'en a pas), la rendre.
    pub case_fiche: usize,
    pub case_rendre: usize,
    /// Méthode des propriétés (vtable) : les vider toutes.
    pub proprietes_vider: usize,
    /// Visibilité d'un joueur : largeur de la carte (i32), cases découvertes (`m_pbPlayerRevealed`,
    /// vecteur d'octets, un par case).
    pub visibilite_largeur: usize,
    pub visibilite_decouvertes: usize,
}

/// Variable d'AutoArchive : sa valeur.
pub(crate) const VAR_VALUE: usize = 0x10;
/// Vecteur d'octets {début, capacité, nombre} : nombre.
pub(crate) const BYTES_COUNT: usize = 0x10;
// Case : taille, numéro de sa fiche (u16, 0 sans fiche), ses propriétés (0 tant qu'elle n'en a jamais
// eu) ; propriétés : leur nombre.
pub(crate) const PLOT_SIZE: usize = 0x50;
pub(crate) const PLOT_RECORD: usize = 0x4e;
pub(crate) const PLOT_PROPERTIES: usize = 0x20;
pub(crate) const PROPERTIES_COUNT: usize = 0x50;
// Case : x, y (i16), fleuve (i8, positif s'il y en a un).
pub(crate) const PLOT_X: usize = 0x28;
pub(crate) const PLOT_Y: usize = 0x2a;
pub(crate) const PLOT_RIVER: usize = 0x37;
// Unités de la carte : vecteur {début, capacité u32, nombre u32} de paires {clé u32, couche}. Couche
// (0x20 octets) : largeur, hauteur (u32), ses cases (pointeurs, 0 sans unité) ; case : nombre d'unités.
pub(crate) const LAYERS: usize = 0x70;
pub(crate) const LAYERS_CAPACITY: usize = 0x78;
pub(crate) const LAYERS_COUNT: usize = 0x80;
pub(crate) const LAYER_PAIR: usize = 0x10;
pub(crate) const LAYER_SIZE: usize = 0x20;
pub(crate) const LAYER_CELLS: usize = 0x10;
pub(crate) const CELL_UNITS: usize = 0x60;
// Fiche : champs archivés (ville et propriétaire d'amélioration, quartier ; joueur ; merveille).
pub(crate) const RECORD_IDS: usize = 0x08;
pub(crate) const RECORD_DISTRICT: usize = 0x10;
pub(crate) const RECORD_PLAYER: usize = 0x1c;
pub(crate) const RECORD_WONDER: usize = 0x1e;
// Entrée d'une case de l'IA d'une ville : ressource, caractéristique (i32, -1 avant le premier
// jugement), drapeaux du jugement (`+0x50` à `+0x5b`, dont « déjà découverte » en `+0x59`), sa case
// (x, y, i32) et son joueur (i16).
pub(crate) const ENTRY_RESOURCE: usize = 0x00;
pub(crate) const ENTRY_FEATURE: usize = 0x04;
pub(crate) const ENTRY_FLAGS: usize = 0x50;
pub(crate) const ENTRY_FLAGS_LEN: usize = 12;
pub(crate) const ENTRY_SEEN: usize = 0x59;
pub(crate) const ENTRY_X: usize = 0x64;
pub(crate) const ENTRY_Y: usize = 0x68;
pub(crate) const ENTRY_PLAYER: usize = 0x70;
// Moment historique (0x60 octets) : joueur qui l'a fait, ère de la partie, score d'ère donné.
pub(crate) const MOMENT_SIZE: usize = 0x60;
pub(crate) const MOMENT_PLAYER: usize = 0x04;
pub(crate) const MOMENT_ERA: usize = 0x14;
pub(crate) const MOMENT_SCORE: usize = 0x1c;
pub(crate) const PLAYERS: usize = 64;

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

unsafe fn wr<T>(at: usize, v: T) {
    std::ptr::write_unaligned(at as *mut T, v)
}

unsafe fn vcall(obj: usize, slot: usize) -> usize {
    let vt: usize = rd(obj);
    let f: unsafe extern "C-unwind" fn(usize) -> usize = std::mem::transmute(rd::<usize>(vt + slot));
    f(obj)
}

/// Vecteur de cases {début, fin, capacité} : (début, nombre).
pub(crate) unsafe fn plots_of(vec: usize) -> (usize, usize) {
    let (begin, end): (usize, usize) = (rd(vec), rd(vec + 8));
    (begin, if begin == 0 { 0 } else { (end - begin) / PLOT_SIZE })
}

/// Numéros des fiches des cases, vide si aucune n'en a (carte neuve).
pub(crate) unsafe fn records_before(vec: usize) -> Vec<u16> {
    let (begin, n) = plots_of(vec);
    let v: Vec<u16> = (0..n).map(|i| rd(begin + i * PLOT_SIZE + PLOT_RECORD)).collect();
    if v.iter().all(|&r| r == 0) {
        Vec::new()
    } else {
        v
    }
}

/// Ce qu'a donné `keep_records` : fiches gardées, masques recalculés, fiches rendues sans remplacement.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Records {
    pub kept: usize,
    pub masks: usize,
    pub released: usize,
}

/// Après la relecture des cases : chaque case reprend la fiche qu'elle avait, avec les données
/// relues dans la neuve, qui est rendue. `domains` recalcule le masque d'une case.
pub(crate) unsafe fn keep_records(vec: usize, before: &[u16], d: &DispositionCarte, domains: impl Fn(usize)) -> Records {
    let mut r = Records::default();
    let (begin, n) = plots_of(vec);
    if n != before.len() {
        return r;
    }
    for (i, &old) in before.iter().enumerate() {
        let plot = begin + i * PLOT_SIZE;
        let new: u16 = rd(plot + PLOT_RECORD);
        match (old, new) {
            (0, 0) => {}
            (0, _) => {
                domains(plot);
                r.masks += 1;
            }
            (_, 0) => {
                // Une ancienne fiche qui n'existe plus donne la fiche commune : rien à rendre.
                let shared = vcall(plot, d.case_fiche);
                wr(plot + PLOT_RECORD, old);
                if vcall(plot, d.case_fiche) == shared {
                    wr(plot + PLOT_RECORD, 0u16);
                } else {
                    vcall(plot, d.case_rendre);
                    r.released += 1;
                }
            }
            _ => {
                let fresh = vcall(plot, d.case_fiche);
                let ids: [u32; 3] = rd(fresh + RECORD_IDS);
                let (player, wonder): (u8, u16) = (rd(fresh + RECORD_PLAYER), rd(fresh + RECORD_WONDER));
                // Sans fiche, une case donne la fiche commune : une ancienne fiche qui n'existe plus
                // la donne aussi, et la neuve reste alors.
                wr(plot + PLOT_RECORD, 0u16);
                let shared = vcall(plot, d.case_fiche);
                wr(plot + PLOT_RECORD, old);
                let record = vcall(plot, d.case_fiche);
                wr(plot + PLOT_RECORD, new);
                if record == shared || record == fresh {
                    domains(plot);
                    r.masks += 1;
                    continue;
                }
                let same = rd::<u32>(record + RECORD_DISTRICT) == ids[2]
                    && rd::<u8>(record + RECORD_PLAYER) == player
                    && rd::<u16>(record + RECORD_WONDER) == wonder;
                wr(record + RECORD_IDS, ids);
                wr(record + RECORD_PLAYER, player);
                wr(record + RECORD_WONDER, wonder);
                vcall(plot, d.case_rendre);
                wr(plot + PLOT_RECORD, old);
                r.kept += 1;
                if !same {
                    domains(plot);
                    r.masks += 1;
                }
            }
        }
    }
    r
}

/// Vide les propriétés des cases qui en ont : la lecture ne vide que celles que l'hôte a écrites.
/// Rend les indices des cases vidées.
pub(crate) unsafe fn clear_properties(vec: usize, d: &DispositionCarte) -> Vec<usize> {
    let (begin, n) = plots_of(vec);
    let mut cleared = Vec::new();
    for i in 0..n {
        let props: usize = rd(begin + i * PLOT_SIZE + PLOT_PROPERTIES);
        if props != 0 && rd::<u32>(props + PROPERTIES_COUNT) != 0 {
            let clear: unsafe extern "C-unwind" fn(usize, usize) -> usize = std::mem::transmute(rd::<usize>(rd::<usize>(props) + d.proprietes_vider));
            clear(props, 0);
            cleared.push(i);
        }
    }
    cleared
}

/// Parmi les cases vidées, celles qui le sont restées après la relecture (l'hôte n'en a pas).
pub(crate) unsafe fn properties_left_empty(vec: usize, cleared: &[usize]) -> usize {
    let (begin, n) = plots_of(vec);
    cleared
        .iter()
        .filter(|&&i| {
            let props: usize = if i < n { rd(begin + i * PLOT_SIZE + PLOT_PROPERTIES) } else { 0 };
            i < n && (props == 0 || rd::<u32>(props + PROPERTIES_COUNT) == 0)
        })
        .count()
}

/// Score d'ère que les moments de l'ère `era` donnent à chaque joueur (vecteur {début, fin}).
pub(crate) unsafe fn moment_scores(moments: usize, era: i32) -> [i32; PLAYERS] {
    let mut scores = [0; PLAYERS];
    let (begin, end): (usize, usize) = (rd(moments), rd(moments + 8));
    if begin == 0 || end <= begin {
        return scores;
    }
    for i in 0..(end - begin) / MOMENT_SIZE {
        let m = begin + i * MOMENT_SIZE;
        let player: i32 = rd(m + MOMENT_PLAYER);
        if (0..PLAYERS as i32).contains(&player) && rd::<i32>(m + MOMENT_ERA) == era {
            scores[player as usize] += rd::<i32>(m + MOMENT_SCORE);
        }
    }
    scores
}

/// Couches de la carte (clé, couche), mises de côté : le vecteur est laissé vide pour la relecture.
pub(crate) unsafe fn take_layers(value: usize) -> Vec<(u32, usize)> {
    let (data, n): (usize, u32) = (rd(value + LAYERS), rd(value + LAYERS_COUNT));
    let v: Vec<(u32, usize)> =
        (0..n as usize).map(|i| (rd(data + i * LAYER_PAIR), rd(data + i * LAYER_PAIR + 8))).collect();
    wr(value + LAYERS_COUNT, 0u32);
    v
}

/// Une couche sans aucune unité.
pub(crate) unsafe fn layer_empty(layer: usize) -> bool {
    let n = rd::<u32>(layer) as usize * rd::<u32>(layer + 4) as usize;
    let cells: usize = rd(layer + LAYER_CELLS);
    cells == 0
        || (0..n).all(|i| {
            let cell: usize = rd(cells + i * 8);
            cell == 0 || rd::<u32>(cell + CELL_UNITS) == 0
        })
}

/// Ce qu'a donné `give_layers` : couches reprises, dans un autre ordre qu'avant, libérées, gardées en plus.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Layers {
    pub kept: usize,
    pub moved: bool,
    pub dropped: usize,
    pub extra: usize,
}

/// Après la relecture des couches, dans l'ordre de l'hôte : chacune reprend la place de celle du
/// client de même clé, qui reçoit son contenu, et la neuve est libérée. Une couche que l'hôte n'a pas
/// est libérée si elle est vide, gardée à la fin sinon.
pub(crate) unsafe fn give_layers(value: usize, old: &[(u32, usize)], drop: impl Fn(usize), grow: impl Fn(usize, u32)) -> Layers {
    let mut r = Layers::default();
    let (data, n): (usize, u32) = (rd(value + LAYERS), rd(value + LAYERS_COUNT));
    let mut read = Vec::new();
    let mut places = Vec::new();
    for i in 0..n as usize {
        let at = data + i * LAYER_PAIR;
        let (key, fresh): (u32, usize) = (rd(at), rd(at + 8));
        read.push(key);
        if let Some(j) = old.iter().position(|&(k, _)| k == key) {
            let kept = old[j].1;
            let (a, b): ([u8; LAYER_SIZE], [u8; LAYER_SIZE]) = (rd(kept), rd(fresh));
            wr(kept, b);
            wr(fresh, a);
            drop(fresh);
            wr(at + 8, kept);
            places.push(j);
            r.kept += 1;
        }
    }
    r.moved = places.windows(2).any(|w| w[0] > w[1]);
    for &(key, layer) in old.iter().filter(|(k, _)| !read.contains(k)) {
        if layer_empty(layer) {
            drop(layer);
            r.dropped += 1;
            continue;
        }
        let count: u32 = rd(value + LAYERS_COUNT);
        if count >= rd::<u32>(value + LAYERS_CAPACITY) {
            grow(value + LAYERS, count + 1);
        }
        let at = rd::<usize>(value + LAYERS) + count as usize * LAYER_PAIR;
        wr(at, key);
        wr(at + 8, layer);
        wr(value + LAYERS_COUNT, count + 1);
        r.extra += 1;
    }
    r
}

/// La variable est-elle les cases découvertes de cette visibilité ?
pub(crate) fn is_revealed_of(var: usize, visibility: usize, d: &DispositionCarte) -> bool {
    visibility != 0 && var + VAR_VALUE == visibility + d.visibilite_decouvertes
}

/// Octet de la case (x, y) dans les cases découvertes d'une visibilité (ligne par ligne, de la
/// largeur de la carte). None hors de la carte.
pub(crate) unsafe fn revealed_in(visibility: usize, x: i32, y: i32, d: &DispositionCarte) -> Option<bool> {
    let width = rd::<i32>(visibility + d.visibilite_largeur);
    let revealed = visibility + d.visibilite_decouvertes;
    let (data, n): (usize, u32) = (rd(revealed), rd(revealed + BYTES_COUNT));
    if data == 0 || x < 0 || y < 0 || x >= width {
        return None;
    }
    let i = y as usize * width as usize + x as usize;
    (i < n as usize).then(|| rd::<u8>(data + i) != 0)
}

/// Rend à une entrée ce qu'elle avait avant son premier jugement : ce que le jugement
/// pose, sauf sa case, qu'il recopie seulement (ses notes sont dans l'archive, que le delta répare).
pub(crate) unsafe fn forget_plot(entry: usize) {
    wr(entry + ENTRY_RESOURCE, -1i32);
    wr(entry + ENTRY_FEATURE, -1i32);
    std::ptr::write_bytes((entry + ENTRY_FLAGS) as *mut u8, 0, ENTRY_FLAGS_LEN);
}

/// Octets d'un vecteur {début, capacité, nombre}.
pub(crate) unsafe fn bytes_of(vec: usize) -> Vec<u8> {
    let (data, n): (usize, u32) = (rd(vec), rd(vec + BYTES_COUNT));
    if data == 0 {
        return Vec::new();
    }
    std::slice::from_raw_parts(data as *const u8, n as usize).to_vec()
}

/// Ce qu'une relecture a changé dans les cases découvertes d'un joueur : le nombre de cases perdues,
/// et les indices de celles que l'hôte a trouvées.
pub(crate) fn revealed_changes(before: &[u8], after: &[u8]) -> (usize, Vec<u32>) {
    let lost = before.iter().zip(after).filter(|(b, a)| **b != 0 && **a == 0).count();
    let found = before.iter().zip(after).enumerate().filter(|(_, (b, a))| **b == 0 && **a != 0).map(|(i, _)| i as u32).collect();
    (lost, found)
}

/// Fait nommer le fleuve et le lieu de chaque case (indices) : `plot_at` donne la case d'un indice (0
/// hors de la carte), `river` nomme les fleuves de cet indice, `place` le lieu en (x, y). Après chaque
/// case, le générateur synchronisé (`random` : graine u32, puis nombre de tirages u32) reprend son état.
/// Nombre de tirages, donc de noms donnés.
pub(crate) unsafe fn give_names(plots: &[u32], random: usize, plot_at: impl Fn(u32) -> usize, river: impl Fn(u32), place: impl Fn(u32, [i32; 2])) -> u32 {
    let mut given = 0u32;
    for &i in plots {
        let plot = plot_at(i);
        if plot == 0 {
            continue;
        }
        let saved: u64 = rd(random);
        if rd::<i8>(plot + PLOT_RIVER) > 0 {
            river(i);
        }
        place(i, [rd::<i16>(plot + PLOT_X) as i32, rd::<i16>(plot + PLOT_Y) as i32]);
        let now: u64 = rd(random);
        if now != saved {
            given += ((now >> 32) as u32).wrapping_sub((saved >> 32) as u32);
            wr(random, saved);
        }
    }
    given
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Les cases perdues sont comptées, les cases trouvées rendues par leur indice.
    #[test]
    fn revealed_plots_lost_and_found() {
        assert_eq!(revealed_changes(&[1, 1, 0, 0, 1], &[1, 0, 1, 0, 0]), (2, vec![2]));
        assert_eq!(revealed_changes(&[1, 0], &[1, 0]), (0, vec![]));
    }

    /// Chaque case trouvée fait nommer son fleuve et son lieu, une case hors de la carte rien ; les
    /// tirages sont comptés et le générateur reprend son état.
    #[test]
    fn names_leave_the_random_state() {
        let mut plots = [[0u8; PLOT_SIZE]; 3];
        for (i, p) in plots.iter_mut().enumerate() {
            p[PLOT_X..PLOT_X + 2].copy_from_slice(&(i as i16).to_le_bytes());
            p[PLOT_Y..PLOT_Y + 2].copy_from_slice(&7i16.to_le_bytes());
        }
        plots[1][PLOT_RIVER] = 1;
        plots[2][PLOT_RIVER] = 0xff;
        // Graine, nombre de tirages (u32).
        let state = RefCell::new([5u32, 0xffff_ffff]);
        let random = state.as_ptr() as usize;
        let draw = || unsafe {
            let s = random as *mut u32;
            s.write(s.read().wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039));
            s.add(1).write(s.add(1).read().wrapping_add(1));
        };
        let (rivers, places) = (RefCell::new(vec![]), RefCell::new(vec![]));
        let given = unsafe {
            give_names(
                &[0, 1, 9, 2],
                random,
                |i| plots.get(i as usize).map_or(0, |p| p.as_ptr() as usize),
                |i| {
                    rivers.borrow_mut().push(i);
                    draw();
                },
                |i, at| {
                    places.borrow_mut().push((i, at));
                    if i == 0 {
                        draw();
                    }
                },
            )
        };
        assert_eq!(given, 2);
        assert_eq!(*rivers.borrow(), [1]);
        assert_eq!(*places.borrow(), [(0, [0, 7]), (1, [1, 7]), (2, [2, 7])]);
        assert_eq!(*state.borrow(), [5, 0xffff_ffff]);
    }
}
