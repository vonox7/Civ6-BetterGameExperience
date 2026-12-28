//! `accord_essai`: an open trade window teaches an AI nothing. The rule, without an address of the
//! game.
//!
//! While a player puts a deal together with an AI, the AI rates it on that player's machine only
//! (actions 3 to 7 of a deal; proposing, accepting and refusing go to every machine). To rate, it adds
//! every city of the partner it does not know yet to its list of cities (`AI::Targets
//! .m_knowledgeBase`) and renews the ones it knows. So the AI knows a city on one machine that it does
//! not know on the others, and its archive differs until the end of the match.
//!
//! The same happens when the trade screen opens and asks for all that could be traded.
//!
//! The list is noted when the first city is added during such a rating, and put back once the rating
//! is over. The rating itself, and so the answer the player sees, stays as it is.

/// Size of an entry, and in it: 7 lists of (address, room, number), each with the size of its items.
const ENTREE: usize = 0xe0;
const LISTES: [(usize, usize); 7] = [(0x30, 4), (0x48, 0x20), (0x60, 4), (0x78, 1), (0x90, 1), (0xa8, 4), (0xc0, 4)];
const PLACE: usize = 8;
const NOMBRE: usize = 16;

unsafe fn rd<T: Copy>(at: usize) -> T {
    std::ptr::read_unaligned(at as *const T)
}

struct Entree {
    /// The bytes of the entry; addresses and rooms of the lists are not put back.
    octets: [u8; ENTREE],
    listes: [Vec<u8>; 7],
}

/// The list of an AI as it was: a vector (address, room, number) of entries.
pub struct Releve {
    vecteur: usize,
    entrees: Vec<Entree>,
}

impl Releve {
    pub unsafe fn nouveau(vecteur: usize) -> Self {
        let (debut, nombre): (usize, u32) = (rd(vecteur), rd(vecteur + NOMBRE));
        let entree = |i: usize| {
            let e = debut + i * ENTREE;
            let listes = LISTES.map(|(l, taille)| {
                let (a, n): (usize, u32) = (rd(e + l), rd(e + l + NOMBRE));
                if a == 0 { Vec::new() } else { std::slice::from_raw_parts(a as *const u8, n as usize * taille).to_vec() }
            });
            Entree { octets: rd(e), listes }
        };
        Releve { vecteur, entrees: (0..nombre as usize).map(entree).collect() }
    }

    pub fn est(&self, vecteur: usize) -> bool {
        self.vecteur == vecteur
    }

    /// Puts the list back; `detruire` frees what an entry holds. The number of entries taken out,
    /// None if the list shrank meanwhile (then it stays as it is).
    pub unsafe fn remettre(self, detruire: impl Fn(usize)) -> Option<usize> {
        let (debut, nombre): (usize, u32) = (rd(self.vecteur), rd(self.vecteur + NOMBRE));
        let ajoutees = (nombre as usize).checked_sub(self.entrees.len())?;
        for (i, avant) in self.entrees.iter().enumerate() {
            let e = debut + i * ENTREE;
            // Same entry (owner, kind, number) and still room for what it held: nothing removes any.
            let tient = rd::<[u8; 8]>(e) == avant.octets[..8]
                && LISTES.iter().zip(&avant.listes).all(|((l, taille), o)| rd::<u32>(e + l + PLACE) as usize * taille >= o.len());
            if !tient {
                continue;
            }
            let mut octets = avant.octets;
            for ((l, _), o) in LISTES.iter().zip(&avant.listes) {
                let a: usize = rd(e + l);
                if !o.is_empty() {
                    std::ptr::copy_nonoverlapping(o.as_ptr(), a as *mut u8, o.len());
                }
                octets[*l..l + PLACE + 4].copy_from_slice(&rd::<[u8; PLACE + 4]>(e + l));
            }
            std::ptr::write_unaligned(e as *mut [u8; ENTREE], octets);
        }
        for i in self.entrees.len()..nombre as usize {
            detruire(debut + i * ENTREE);
        }
        std::ptr::write_unaligned((self.vecteur + NOMBRE) as *mut u32, self.entrees.len() as u32);
        Some(ajoutees)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn ecrire<T>(m: &mut [u8], at: usize, v: T) {
        unsafe { std::ptr::write_unaligned(m.as_mut_ptr().add(at) as *mut T, v) }
    }

    #[test]
    fn la_liste_revient() {
        let mut nombres = vec![1u32, 2, 3, 4];
        let mut plus_grand = vec![7u32; 8];
        let mut entrees = vec![0u8; 3 * ENTREE];
        ecrire(&mut entrees, 0, [5u16, 2]);
        ecrire(&mut entrees, 4, 65536u32);
        ecrire(&mut entrees, 0x18, 81i32);
        ecrire(&mut entrees, 0xa8, nombres.as_mut_ptr() as usize);
        ecrire(&mut entrees, 0xa8 + PLACE, 4u32);
        ecrire(&mut entrees, 0xa8 + NOMBRE, 2u32);
        ecrire(&mut entrees, 0xd8, 9u32);
        let mut vecteur = [entrees.as_mut_ptr() as usize, 3, 1];
        let v = vecteur.as_mut_ptr() as usize;
        let r = unsafe { Releve::nouveau(v) };
        assert!(r.est(v) && !r.est(v + 8));
        // The rating: the known city is renewed, its list moves and grows, a city is added.
        ecrire(&mut entrees, 0x18, 82i32);
        ecrire(&mut entrees, 0xd8, 1u32);
        ecrire(&mut entrees, 0xa8, plus_grand.as_mut_ptr() as usize);
        ecrire(&mut entrees, 0xa8 + PLACE, 8u32);
        ecrire(&mut entrees, 0xa8 + NOMBRE, 5u32);
        ecrire(&mut entrees, ENTREE, [0u16, 2]);
        vecteur[2] = 2;
        let detruites = RefCell::new(Vec::new());
        assert_eq!(unsafe { r.remettre(|e| detruites.borrow_mut().push(e)) }, Some(1));
        let e = entrees.as_ptr() as usize;
        assert_eq!((vecteur[2] as u32, detruites.into_inner()), (1, vec![e + ENTREE]));
        unsafe {
            assert_eq!((rd::<i32>(e + 0x18), rd::<u32>(e + 0xd8)), (81, 9));
            assert_eq!((rd::<usize>(e + 0xa8), rd::<u32>(e + 0xb0), rd::<u32>(e + 0xb8)), (plus_grand.as_ptr() as usize, 8, 2), "the list keeps its new place");
        }
        assert_eq!(plus_grand[..2], [1, 2]);
        assert_eq!(nombres[0], 1);
    }

    #[test]
    fn liste_raccourcie() {
        let mut entrees = vec![0u8; 2 * ENTREE];
        let mut vecteur = [entrees.as_mut_ptr() as usize, 2, 2];
        let r = unsafe { Releve::nouveau(vecteur.as_mut_ptr() as usize) };
        vecteur[2] = 1;
        assert_eq!(unsafe { r.remettre(|_| panic!()) }, None);
        assert_eq!(vecteur[2], 1);
    }
}
