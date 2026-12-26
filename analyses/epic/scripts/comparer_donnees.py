"""Compare le contenu des données que lit le code apparié (constantes, chaînes, pointeurs).

La table des imports est laissée de côté (RVA des noms sur le disque).

Un code identique peut lire une constante changée (`.rdata`) : pour chaque référence `[rip+…]`
d'une paire de fonctions identiques (`apparier.py`), la donnée visée est comparée dans les deux
builds, sur la taille que lit l'instruction (`movss` : 4 octets, `movdqa` : 16…). Pour un `lea`
(adresse prise, taille inconnue) : chaîne jusqu'au zéro si elle est imprimable, sinon 8 octets.
Un pointeur relogé (vtable, table de fonctions) est comparé par l'appariement des fonctions, ou,
pour une fonction feuille sans `.pdata`, par ses premières instructions masquées.

Usage : python comparer_donnees.py <ancien> <nouveau> <paires.pkl>
"""
import bisect
import collections
import pickle
import sys

import capstone
from capstone import x86_const as X

import desasm
from apparier import containing


def chaine(img, rva):
    out = bytearray()
    while rva < img.size and img.mem[rva] and len(out) < 256:
        out.append(img.mem[rva])
        rva += 1
    return bytes(out)


def main():
    A, B = desasm.load(sys.argv[1]), desasm.load(sys.argv[2])
    d = pickle.load(open(sys.argv[3], "rb"))
    pair = d["pair"]
    dmap = {ta: c.most_common(1)[0][0] for ta, c in d["data"].items()}
    sa = sorted(A.funcs)
    md = desasm._md()

    def debut_masque(img, rva):
        out, refs = bytearray(img.mem[rva:rva + 16]), []
        desasm._passe(img, md, rva, bytes(img.mem[rva:rva + 16]), out, refs)
        return bytes(out[:12])

    def pointeur_ok(pa, pb):
        if pair.get(pa) == pb or dmap.get(pa) == pb:
            return True
        if A.text(pa) and B.text(pb):
            return debut_masque(A, pa) == debut_masque(B, pb)
        if not (0 <= pa < A.size and 0 <= pb < B.size):
            return pa == pb
        # Pointeur vers une donnée : même chaîne, ou mêmes 8 octets (sans suivre plus loin).
        ca, cb = chaine(A, pa), chaine(B, pb)
        if ca and all(32 <= c < 127 for c in ca):
            return ca == cb
        return pa + 8 > A.size or (A.mem[pa:pa + 8] == B.mem[pb:pb + 8]) or (pa in A.relocs and pb in B.relocs)

    vus = {}
    for a, b in pair.items():
        fa, fb = A.funcs[a], B.funcs[b]
        if fa[1] != fb[1]:
            continue
        for (oa, ka, ta), (ob, kb, tb) in zip(fa[2], fb[2]):
            # Table des imports : RVA des noms sur le disque, adresses une fois chargé.
            if A.iat[0] <= ta < A.iat[1]:
                continue
            if ka != "r" or A.text(ta) or containing(sa, A.funcs, ta) or not (0 < ta < A.size and 0 < tb < B.size):
                continue
            if (ta, tb) in vus:
                continue
            i = next(md.disasm(bytes(A.mem[a + oa:a + oa + 15]), A.base + a + oa), None)
            taille = 0
            if i is not None and i.mnemonic != "lea":
                taille = max((op.size for op in i.operands if op.type == X.X86_OP_MEM), default=8)
            vus[(ta, tb)] = (a + oa, taille)
    def memes(ta, tb, n):
        """n octets égaux, les pointeurs relogés comparés par l'appariement."""
        k = 0
        while k < n:
            if ta + k in A.relocs and tb + k in B.relocs:
                pa = int.from_bytes(A.mem[ta + k:ta + k + 8], "little") - A.base
                pb = int.from_bytes(B.mem[tb + k:tb + k + 8], "little") - B.base
                if not pointeur_ok(pa, pb):
                    return False
                k += 8
                continue
            if (ta + k in A.relocs) != (tb + k in B.relocs) or A.mem[ta + k] != B.mem[tb + k]:
                return False
            k += 1
        return True

    ecarts = []
    for (ta, tb), (site, taille) in sorted(vus.items()):
        if taille:
            ok = memes(ta, tb, taille)
        else:
            sa_, sb_ = chaine(A, ta), chaine(B, tb)
            if not sa_ and not sb_ and ta not in A.relocs:
                ok = True  # chaîne vide (ou zéros : rien à comparer de plus sans la taille)
            elif sa_ and all(32 <= c < 127 for c in sa_):
                ok = sa_ == sb_
            else:
                ok = memes(ta, tb, 8)
        if not ok:
            ecarts.append((ta, tb, site, taille))
    print(f"{len(vus)} données lues comparées, {len(ecarts)} différentes")
    for ta, tb, site, taille in ecarts:
        n = taille or 16
        print(f"  {ta + A.base:#x} -> {tb + B.base:#x} (lue en {site + A.base:#x}, {taille or 'lea'}) "
              f"{bytes(A.mem[ta:ta + n]).hex()} / {bytes(B.mem[tb:tb + n]).hex()}  {chaine(A, ta)[:40]!r} / {chaine(B, tb)[:40]!r}")


if __name__ == "__main__":
    main()
