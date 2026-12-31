//! Règle des relectures de l'IA, commune à Windows (relecture.rs) et macOS (relecture_ia_mac.rs) : ce
//! qu'un planificateur de villes ou un gestionnaire de victoire en service garde pendant qu'on le
//! relit, les listes et les victoires qu'il reprend ensuite, les listes de l'arbre des technologies et
//! les liens des équipes d'une opération. Les fonctions du jeu sont passées par l'appelant ; les
//! champs dont la place dépend du GameCore sont dans `Disposition`, les autres sont les mêmes sur les
//! trois (Windows, macOS arm64 et x86_64). Voir l'en-tête de relecture.rs.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Places qui changent d'un GameCore à l'autre.
pub(crate) struct Disposition {
    /// IA d'un joueur : ce que passe chaque ajout de liste (i32), ses listes activées (vecteur d'entiers
    /// {début, capacité, nombre}, -1 pour une place libre).
    pub ia_argument: usize,
    pub ia_listes: usize,
    /// Opération : son joueur, ses définitions et ses équipes ({début, capacité, nombre}).
    pub op_joueur: usize,
    pub op_definitions: usize,
    pub op_equipes: usize,
}

/// Vecteurs du jeu : {début, capacité u32, nombre u32}, le nombre en `+0x10`.
pub(crate) const VEC_COUNT: usize = 0x10;
// Planificateur des villes : l'IA de son joueur ; nombre d'entrées de sa table des cases ({début,
// capacité, nombre} en `+0x10`).
pub(crate) const PLANNER_AI: usize = 0x00;
pub(crate) const PLANNER_PLOTS_COUNT: usize = 0x20;
// Gestionnaire de victoire : l'IA de son joueur ; sa liste ({début, capacité, nombre}) et son nombre ;
// victoires poursuivies (un octet par victoire, `+0x30`), tour de la dernière décision (`+0x90`, i32
// par numéro de victoire), poids (`+0xc0`, `+0xd8`, i32). Victoire : son numéro (`+0x14`), ses entrées
// (vecteur {début, fin} de pointeurs, `+0x70`), chacune avec ses deux cibles (`+0x50` pour les poids
// `+0xc0`, `+0x58` pour `+0xd8`, numéro en `+0x14`).
pub(crate) const VICTORY_AI: usize = 0x28;
pub(crate) const VICTORY_LIST_AT: usize = 0xa8;
pub(crate) const VICTORY_LIST_COUNT: usize = 0xb8;
pub(crate) const VICTORY_PURSUED: usize = 0x30;
pub(crate) const VICTORY_TURN: usize = 0x90;
pub(crate) const VICTORY_WEIGHTS: [(usize, usize); 2] = [(0x50, 0xc0), (0x58, 0xd8)];
pub(crate) const VICTORY_ID: usize = 0x14;
pub(crate) const VICTORY_ENTRIES: usize = 0x70;
pub(crate) const MAX_VICTORIES: usize = 64;
// Entrée de l'analyse de l'arbre, une par technologie : taille, technologie, joueur, unités et
// bâtiments débloqués (vecteurs {début, capacité, nombre}).
pub(crate) const TREE_ENTRY_SIZE: usize = 0x50;
pub(crate) const TREE_TECH: usize = 0x00;
pub(crate) const TREE_PLAYER: usize = 0x08;
pub(crate) const TREE_LISTS: [usize; 2] = [0x20, 0x38];
pub(crate) const LIST_SIZE: usize = 0x18;
// Opération de l'IA : tailles d'une définition et d'une équipe (son joueur, puis sa définition).
pub(crate) const OP_DEF_SIZE: usize = 0x30;
pub(crate) const OP_TEAM_SIZE: usize = 0x118;

/// L'objet en service que lit la lecture en cours (0 : aucun), et son IA.
static KEPT: AtomicUsize = AtomicUsize::new(0);
static KEPT_AI: AtomicUsize = AtomicUsize::new(0);
/// Sa remise à neuf a été sautée.
static RESET_SKIPPED: AtomicBool = AtomicBool::new(false);

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

unsafe fn wr<T>(at: usize, v: T) {
    std::ptr::write_unaligned(at as *mut T, v)
}

/// L'IA du joueur d'un objet en service (`ai` : où il la tient ; `count` : le nombre d'entrées d'une
/// table que sa mise en place remplit) ; 0 pour un objet neuf.
pub(crate) unsafe fn in_service(obj: usize, ai: usize, count: usize) -> usize {
    let at: usize = rd(obj + ai);
    if at != 0 && rd::<u32>(obj + count) != 0 {
        at
    } else {
        0
    }
}

/// Retient pour la lecture qui commence l'objet en service et son IA (0 : aucun) : sa remise à neuf
/// sera sautée si elle se fait pour la même IA.
pub(crate) fn keep_during_read(obj: usize, ai: usize) {
    KEPT_AI.store(ai, Ordering::Relaxed);
    KEPT.store(if ai != 0 { obj } else { 0 }, Ordering::Relaxed);
    RESET_SKIPPED.store(false, Ordering::Relaxed);
}

/// La remise à neuf de `obj` pour `ai` est-elle à sauter ? Elle l'est alors.
pub(crate) fn skip_reset(obj: usize, ai: usize) -> bool {
    let skip = obj != 0 && obj == KEPT.load(Ordering::Relaxed) && ai == KEPT_AI.load(Ordering::Relaxed);
    if skip {
        RESET_SKIPPED.store(true, Ordering::Relaxed);
    }
    skip
}

/// Fin de la lecture : la remise à neuf a-t-elle été sautée ?
pub(crate) fn reset_skipped() -> bool {
    KEPT.store(0, Ordering::Relaxed);
    RESET_SKIPPED.swap(false, Ordering::Relaxed)
}

/// Les listes que l'IA `ai` a activées, dans leur ordre, et ce que passe chaque ajout ; aucune sans IA.
pub(crate) unsafe fn active_lists(ai: usize, d: &Disposition) -> (Vec<i32>, i32) {
    if ai == 0 {
        return (Vec::new(), 0);
    }
    let lists = ai + d.ia_listes;
    let (data, n): (usize, u32) = (rd(lists), rd(lists + VEC_COUNT));
    if data == 0 {
        return (Vec::new(), 0);
    }
    ((0..n as usize).map(|i| rd::<i32>(data + i * 4)).filter(|&l| l >= 0).collect(), rd(ai + d.ia_argument))
}

/// Ajoute à l'objet relu, dans leur ordre, les listes que l'IA `ai` de son joueur a activées, comme le
/// fait l'activation de chacune : pour chaque liste, chaque (table du jeu, table de l'objet) de
/// `tables`, par `add(rang de la table, table du jeu, table de l'objet, liste, argument)`. Le nombre de
/// listes ajoutées.
pub(crate) unsafe fn add_lists(ai: usize, d: &Disposition, tables: &[(usize, usize)], add: impl Fn(usize, usize, usize, i32, i32)) -> usize {
    let (lists, arg) = active_lists(ai, d);
    for &list in &lists {
        for (rank, &(table, own)) in tables.iter().enumerate() {
            add(rank, table, own, list, arg);
        }
    }
    lists.len()
}

/// Les victoires d'un vecteur {début, fin} du jeu, dans leur ordre ; aucune s'il est illisible.
pub(crate) unsafe fn victories_of(vec: usize) -> Vec<usize> {
    let (begin, end): (usize, usize) = (rd(vec), rd(vec + 8));
    if begin == 0 || end < begin || (end - begin) / 8 > MAX_VICTORIES {
        return Vec::new();
    }
    (0..(end - begin) / 8).map(|i| rd::<usize>(begin + 8 * i)).collect()
}

/// Les `n` octets des victoires que le gestionnaire poursuit.
pub(crate) unsafe fn pursued(manager: usize, n: usize) -> Vec<u8> {
    let flags: usize = rd(manager + VICTORY_PURSUED);
    (0..n).map(|i| if flags != 0 { rd::<u8>(flags + i) } else { 0 }).collect()
}

/// Les cases du gestionnaire que la mise en route ou l'arrêt d'une victoire écrit : son tour et les
/// poids de ses entrées.
pub(crate) unsafe fn victory_cells(manager: usize, victory: usize) -> Vec<usize> {
    let mut cells = Vec::new();
    let turns: usize = rd(manager + VICTORY_TURN);
    if turns != 0 {
        cells.push(turns + 4 * rd::<u32>(victory + VICTORY_ID) as usize);
    }
    let (begin, end): (usize, usize) = (rd(victory + VICTORY_ENTRIES), rd(victory + VICTORY_ENTRIES + 8));
    if begin == 0 || end < begin {
        return cells;
    }
    for at in (begin..end).step_by(8) {
        let entry: usize = rd(at);
        if entry == 0 {
            continue;
        }
        for (target, weights) in VICTORY_WEIGHTS {
            let (t, w): (usize, usize) = (rd(entry + target), rd(manager + weights));
            if t != 0 && w != 0 {
                cells.push(w + 4 * rd::<u32>(t + VICTORY_ID) as usize);
            }
        }
    }
    cells
}

/// Après une relecture : chaque victoire que le gestionnaire poursuit désormais, ou plus, est mise en
/// route (`toggle(victoire, true)`) ou arrêtée par le jeu, sans annonce, et les cases que ces appels
/// écrivent dans le gestionnaire reprennent les valeurs lues. Rend le nombre de victoires mises en
/// route et arrêtées.
pub(crate) unsafe fn follow_victories(manager: usize, victories: &[usize], before: &[u8], toggle: impl Fn(usize, bool)) -> (usize, usize) {
    let after = pursued(manager, victories.len());
    let (mut started, mut stopped) = (0, 0);
    for (i, &victory) in victories.iter().enumerate() {
        if victory == 0 || (before[i] != 0) == (after[i] != 0) {
            continue;
        }
        let kept: Vec<(usize, i32)> = victory_cells(manager, victory).into_iter().map(|c| (c, rd::<i32>(c))).collect();
        toggle(victory, after[i] != 0);
        if after[i] != 0 {
            started += 1;
        } else {
            stopped += 1;
        }
        for (cell, value) in kept {
            wr(cell, value);
        }
    }
    (started, stopped)
}

/// Ce qu'une entrée de l'arbre tient de la mise en place : son joueur et ses listes, dont elle cède la
/// mémoire.
pub(crate) struct Unlocks {
    tech: u32,
    player: usize,
    lists: [[u8; LIST_SIZE]; 2],
}

/// Prend aux entrées en place leur joueur et leurs listes : la lecture ne libère plus rien d'elles.
pub(crate) unsafe fn take_unlocks(vec: usize) -> Vec<Option<Unlocks>> {
    let (begin, n): (usize, u32) = (rd(vec), rd(vec + VEC_COUNT));
    if begin == 0 {
        return Vec::new();
    }
    (0..n as usize)
        .map(|i| {
            let e = begin + i * TREE_ENTRY_SIZE;
            let u = Unlocks { tech: rd(e + TREE_TECH), player: rd(e + TREE_PLAYER), lists: TREE_LISTS.map(|o| rd(e + o)) };
            for o in TREE_LISTS {
                wr(e + o, [0u8; LIST_SIZE]);
            }
            Some(u)
        })
        .collect()
}

/// Rend à chaque entrée relue, encore sans liste, celles de l'entrée en place de même technologie, puis
/// libère celles qui restent : (entrées servies, listes libérées).
pub(crate) unsafe fn give_unlocks(vec: usize, mut kept: Vec<Option<Unlocks>>, free: impl Fn(usize)) -> (usize, usize) {
    let (begin, n): (usize, u32) = (rd(vec), rd(vec + VEC_COUNT));
    let mut given = 0;
    for i in 0..if begin == 0 { 0 } else { n as usize } {
        let e = begin + i * TREE_ENTRY_SIZE;
        if TREE_LISTS.iter().any(|&o| rd::<usize>(e + o) != 0) {
            continue;
        }
        let tech: u32 = rd(e + TREE_TECH);
        // Même rang d'abord : chaque côté a une entrée par technologie, dans le même ordre.
        let same = |k: &Option<Unlocks>| k.as_ref().is_some_and(|k| k.tech == tech);
        let at = if kept.get(i).is_some_and(same) { Some(i) } else { kept.iter().position(same) };
        let Some(u) = at.and_then(|j| kept[j].take()) else { continue };
        for (o, list) in TREE_LISTS.iter().zip(u.lists) {
            wr(e + o, list);
        }
        if rd::<usize>(e + TREE_PLAYER) == 0 {
            wr(e + TREE_PLAYER, u.player);
        }
        given += 1;
    }
    let mut freed = 0;
    for u in kept.into_iter().flatten() {
        for list in u.lists {
            let data = usize::from_le_bytes(list[..8].try_into().unwrap());
            if data != 0 {
                free(data);
                freed += 1;
            }
        }
    }
    (given, freed)
}

/// Ce que fait le chargement d'une partie à la fin de la lecture d'une opération : chaque équipe
/// reçoit le joueur de l'opération et la définition de même rang. Nombre d'équipes liées ; None si
/// l'opération n'a pas de joueur.
pub(crate) unsafe fn link_teams(op: usize, d: &Disposition) -> Option<usize> {
    let player: usize = rd(op + d.op_joueur);
    if player == 0 {
        return None;
    }
    let (defs, teams): (usize, usize) = (rd(op + d.op_definitions), rd(op + d.op_equipes));
    let n = rd::<u32>(op + d.op_equipes + VEC_COUNT).min(rd::<u32>(op + d.op_definitions + VEC_COUNT)) as usize;
    for i in 0..n {
        wr(teams + i * OP_TEAM_SIZE, player);
        wr(teams + i * OP_TEAM_SIZE + 8, defs + i * OP_DEF_SIZE);
    }
    Some(n)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Un planificateur ou un gestionnaire de victoire en service (une IA, une table non vide) garde ce
    /// que sa mise en place a rempli quand un delta le relit pour la même IA ; un objet neuf n'est pas
    /// en service, et la remise à neuf d'un autre objet ou pour une autre IA n'est pas sautée.
    #[test]
    fn objects_in_service_keep_their_tables() {
        let mut planner = [0u8; 0x70];
        let mut manager = [0u8; 0xc0];
        let (p, m) = (planner.as_mut_ptr() as usize, manager.as_mut_ptr() as usize);
        unsafe {
            assert_eq!(in_service(p, PLANNER_AI, PLANNER_PLOTS_COUNT), 0, "neuf");
            wr(p + PLANNER_AI, 0x5000usize);
            assert_eq!(in_service(p, PLANNER_AI, PLANNER_PLOTS_COUNT), 0, "table des cases vide");
            wr(p + PLANNER_PLOTS_COUNT, 12u32);
            assert_eq!(in_service(p, PLANNER_AI, PLANNER_PLOTS_COUNT), 0x5000);
            wr(m + VICTORY_AI, 0x6000usize);
            assert_eq!(in_service(m, VICTORY_AI, VICTORY_LIST_COUNT), 0, "liste vide");
            wr(m + VICTORY_LIST_COUNT, 30u32);
            assert_eq!(in_service(m, VICTORY_AI, VICTORY_LIST_COUNT), 0x6000);
        }
        // Lecture d'un objet neuf : rien n'est sauté.
        keep_during_read(p, 0);
        assert!(!skip_reset(p, 0));
        assert!(!reset_skipped());
        // Lecture du planificateur en service : sa seule remise à neuf, pour la même IA, est sautée.
        keep_during_read(p, 0x5000);
        assert!(!skip_reset(p, 0x7000), "autre IA");
        assert!(!skip_reset(m, 0x5000), "autre objet");
        assert!(skip_reset(p, 0x5000));
        assert!(reset_skipped());
        assert!(!skip_reset(p, 0x5000), "après la lecture");
        assert!(!reset_skipped());
    }

    /// Les victoires d'un vecteur du jeu, dans leur ordre ; aucune s'il est vide ou illisible.
    #[test]
    fn victories_of_a_game_vector() {
        let list = [0x10usize, 0, 0x30];
        let at = list.as_ptr() as usize;
        let of = |begin: usize, end: usize| unsafe { victories_of([begin, end].as_ptr() as usize) };
        assert_eq!(of(at, at + 24), [0x10, 0, 0x30]);
        assert_eq!(of(at, at), []);
        assert_eq!(of(0, 0), []);
        assert_eq!(of(at + 8, at), [], "fin avant le début");
        assert_eq!(of(at, at + 8 * (MAX_VICTORIES + 1)), [], "trop de victoires pour être lisible");
    }

    /// Une victoire que la relecture met en route ou arrête l'est par le jeu ; les cases que l'appel
    /// écrit dans le gestionnaire gardent les valeurs lues.
    #[test]
    fn victory_pursuits_follow_the_read() {
        let mut manager = [0u8; 0x100];
        let (mut flags, mut turns, mut w50, mut wd8) = ([0u8; 3], [100i32; 3], [10i32; 4], [20i32; 4]);
        let at = manager.as_mut_ptr() as usize;
        // Cibles des entrées (numéro en +0x14), entrées (+0x50, +0x58), victoires (numéro, entrées).
        let mut targets = [[0u8; 0x18]; 4];
        for (k, t) in targets.iter_mut().enumerate() {
            t[0x14] = k as u8;
        }
        let tp = |k: usize| targets[k].as_ptr() as usize;
        let mut entries = [[0u8; 0x60]; 2];
        let mut victories = [[0u8; 0x80]; 3];
        let calls = RefCell::new(Vec::new());
        unsafe {
            let e0 = entries[0].as_mut_ptr() as usize;
            wr(e0 + 0x50, tp(1));
            wr(e0 + 0x58, tp(2));
            let e1 = entries[1].as_mut_ptr() as usize;
            wr(e1 + 0x58, tp(3));
            let list = [e0, e1];
            for (k, v) in victories.iter_mut().enumerate() {
                let v = v.as_mut_ptr() as usize;
                wr::<u32>(v + VICTORY_ID, k as u32);
                if k > 0 {
                    wr(v + VICTORY_ENTRIES, [list.as_ptr() as usize, list.as_ptr() as usize + 8 * k]);
                }
            }
            wr(at + VICTORY_PURSUED, flags.as_mut_ptr() as usize);
            wr(at + VICTORY_TURN, turns.as_mut_ptr() as usize);
            wr(at + 0xc0, w50.as_mut_ptr() as usize);
            wr(at + 0xd8, wd8.as_mut_ptr() as usize);
            let all: Vec<usize> = victories.iter().map(|v| v.as_ptr() as usize).collect();
            assert_eq!(victory_cells(at, all[0]), [turns.as_ptr() as usize]);
            let (t, a, b) = (turns.as_ptr() as usize, w50.as_ptr() as usize, wd8.as_ptr() as usize);
            assert_eq!(victory_cells(at, all[2]), [t + 8, a + 4, b + 8, b + 12], "tour, 1 et 2 de la première entrée, 3 de la seconde");
            // Comme le jeu : la mise en route ajoute 5 aux poids de la victoire et note le tour ; l'arrêt les retire.
            let toggle = |victory: usize, on: bool| {
                calls.borrow_mut().push((victory, on));
                for cell in victory_cells(at, victory) {
                    wr(cell, rd::<i32>(cell) + if on { 5 } else { -5 });
                }
            };
            // Avant : victoires 0 et 1 poursuivies ; la relecture arrête la 1 et met en route la 2.
            flags = [1, 0, 1];
            assert_eq!(pursued(at, 3), [1, 0, 1]);
            let read = (turns, w50, wd8);
            assert_eq!(follow_victories(at, &all, &[1, 1, 0], toggle), (1, 1));
            assert_eq!((turns, w50, wd8), read, "le gestionnaire garde ce qui a été lu");
            assert_eq!(flags, [1, 0, 1]);
            assert_eq!(*calls.borrow(), [(all[1], false), (all[2], true)]);
            // Rien de changé, ou une victoire absente : aucun appel.
            assert_eq!(follow_victories(at, &all, &flags.clone(), toggle), (0, 0));
            assert_eq!(follow_victories(at, &[all[0], 0, all[2]], &[1, 1, 1], toggle), (0, 0));
            assert_eq!(calls.borrow().len(), 2);
        }
    }

    /// Les entrées relues reprennent le joueur et les listes de l'entrée de même technologie, au même
    /// rang ou ailleurs ; une liste sans entrée est libérée, une entrée qui a déjà les siennes les garde.
    #[test]
    fn research_tree_keeps_its_lists() {
        let entry = |tech: u32, player: usize, lists: [usize; 2]| {
            let mut e = [0u8; TREE_ENTRY_SIZE];
            e[TREE_TECH..TREE_TECH + 4].copy_from_slice(&tech.to_le_bytes());
            e[TREE_PLAYER..TREE_PLAYER + 8].copy_from_slice(&player.to_le_bytes());
            for (o, l) in TREE_LISTS.iter().zip(lists) {
                e[*o..*o + 8].copy_from_slice(&l.to_le_bytes());
                e[*o + 8..*o + 12].copy_from_slice(&(l as u32 & 0xff).to_le_bytes());
                e[*o + 0x10..*o + 0x14].copy_from_slice(&(l as u32 & 0xf).to_le_bytes());
            }
            e
        };
        let mut entries = vec![entry(7, 0x50, [0x1001, 0x1002]), entry(8, 0x50, [0x2001, 0]), entry(9, 0x50, [0x3001, 0x3002])];
        let freed = RefCell::new(Vec::new());
        let begin = entries.as_mut_ptr() as usize;
        let vec = [begin, 0, 3];
        let list = |i: usize, k: usize| unsafe { rd::<[u8; LIST_SIZE]>(begin + i * TREE_ENTRY_SIZE + TREE_LISTS[k]) };
        unsafe {
            let kept = take_unlocks(vec.as_ptr() as usize);
            assert_eq!(kept.len(), 3);
            assert!((0..3).all(|i| list(i, 0) == [0; LIST_SIZE] && list(i, 1) == [0; LIST_SIZE]), "rien à libérer pour la lecture");
            // Relues : 8 au premier rang, 7 au deuxième, 10 sans entrée en place, puis 9 qui a déjà ses listes.
            entries[0] = entry(8, 0, [0, 0]);
            entries[1] = entry(7, 0, [0, 0]);
            entries[2] = entry(10, 0, [0, 0]);
            entries.push(entry(9, 0, [0x4001, 0]));
            let begin = entries.as_mut_ptr() as usize;
            let vec = [begin, 0, 4];
            assert_eq!(give_unlocks(vec.as_ptr() as usize, kept, |list| freed.borrow_mut().push(list)), (2, 2));
            let at = |i: usize| begin + i * TREE_ENTRY_SIZE;
            assert_eq!(rd::<usize>(at(0) + TREE_LISTS[0]), 0x2001);
            assert_eq!(rd::<u32>(at(0) + TREE_LISTS[0] + 8), 0x01);
            assert_eq!(rd::<usize>(at(0) + TREE_PLAYER), 0x50);
            assert_eq!((rd::<usize>(at(1) + TREE_LISTS[0]), rd::<usize>(at(1) + TREE_LISTS[1])), (0x1001, 0x1002));
            assert_eq!((rd::<usize>(at(2) + TREE_LISTS[0]), rd::<usize>(at(2) + TREE_PLAYER)), (0, 0), "technologie sans entrée en place");
            assert_eq!(rd::<usize>(at(3) + TREE_LISTS[0]), 0x4001, "listes de la relue gardées");
        }
        assert_eq!(*freed.borrow(), [0x3001, 0x3002]);
    }

    /// Chaque équipe relue reçoit le joueur et la définition de même rang ; sans joueur, rien. L'opération
    /// est bâtie aux places `[joueur, définitions, équipes]` et lue par `d` : chaque GameCore donne les
    /// siennes.
    pub(crate) unsafe fn teams_are_linked(d: &Disposition, [player, definitions, own_teams]: [usize; 3]) {
        let defs = vec![[0u8; OP_DEF_SIZE]; 2];
        let mut teams = vec![[0xAAu8; OP_TEAM_SIZE]; 3];
        let mut op = vec![0u8; 0x180];
        let at = op.as_mut_ptr() as usize;
        let (defs_at, t) = (defs.as_ptr() as usize, teams.as_mut_ptr() as usize);
        wr(at + definitions, defs_at);
        wr(at + definitions + VEC_COUNT, 2u32);
        wr(at + own_teams, t);
        wr(at + own_teams + VEC_COUNT, 3u32);
        assert_eq!(link_teams(at, d), None, "opération sans joueur");
        assert_eq!(rd::<usize>(t), 0xAAAA_AAAA_AAAA_AAAA);
        wr(at + player, 0x1234usize);
        assert_eq!(link_teams(at, d), Some(2), "plus d'équipes que de définitions : comme le chargement");
        for i in 0..2 {
            assert_eq!(rd::<usize>(t + i * OP_TEAM_SIZE), 0x1234);
            assert_eq!(rd::<usize>(t + i * OP_TEAM_SIZE + 8), defs_at + i * OP_DEF_SIZE);
            assert_eq!(rd::<u8>(t + i * OP_TEAM_SIZE + 0x10), 0xAA, "données relues intactes");
        }
        assert_eq!(rd::<usize>(t + 2 * OP_TEAM_SIZE), 0xAAAA_AAAA_AAAA_AAAA);
    }
}
