"""Vérifie une table d'adresses de `proxy/src/patch.rs` par l'appariement des fonctions.

Pour chaque adresse (build du 2026-11-02 = 1.0.12.58) : la fonction qui la contient, son
homologue dans l'autre build et le même décalage donnent l'adresse attendue ; une donnée prend la
cible des références appariées (ou le décalage des données voisines). L'adresse attendue est
comparée à celle de la table, et le verdict de la fonction (`apparier.py`, `classer.py`) est
rappelé : seule une fonction `identique` garantit que le correctif lit le même code (décalages de
champs, appels, sauts).

Une ancre « 0x20 avant » un site qui ouvre une fonction déplacée à part sort `FAUX` : elle prend
par construction le décalage du site qui la suit, pas celui de la fonction qui la contient.

Usage : python verifier_sites.py <ancien> <nouveau> <paires.pkl> <MOVED_54|MOVED> [patch.rs]
"""
import bisect
import os
import pickle
import re
import sys

import desasm
from apparier import containing

BASE = 0x180000000


def table(src, name):
    i = src.index("const " + name + ":")
    block = src[i:src.index("];", i)]
    num = lambda t: int(t.replace("_", ""), 16)
    return [(num(a), num(b)) for a, b in re.findall(r"\((0x1_80[0-9a-f_]+), (0x1_80[0-9a-f_]+)\)", block)]


def attendue(A, B, pair, data, rva):
    sa = sorted(A.funcs)
    c = containing(sa, A.funcs, rva)
    if c and c[0] in pair:
        return pair[c[0]] + c[1], c[0]
    dmap = {ta: cnt.most_common(1)[0][0] for ta, cnt in data.items()}
    if rva in dmap:
        return dmap[rva], None
    keys = sorted(dmap)
    i = bisect.bisect_right(keys, rva) - 1
    # Entre deux fonctions (octets de contexte avant un site) : décalage de la fonction suivante.
    j = bisect.bisect_right(sa, rva)
    if A.text(rva) and j < len(sa) and sa[j] - rva <= 0x40 and sa[j] in pair:
        return pair[sa[j]] - (sa[j] - rva), sa[j]
    return (rva + dmap[keys[i]] - keys[i]) if i >= 0 else None, None


if __name__ == "__main__":
    A, B = desasm.load(sys.argv[1]), desasm.load(sys.argv[2])
    d = pickle.load(open(sys.argv[3], "rb"))
    patch = sys.argv[5] if len(sys.argv) > 5 else os.path.join(os.path.dirname(__file__), "..", "..", "..", "proxy", "src", "patch.rs")
    rows = table(open(patch, encoding="utf-8").read(), sys.argv[4])
    faux = 0
    for a, b in rows:
        e, f = attendue(A, B, d["pair"], d["data"], a - BASE)
        v = d["verdicts"].get(f, "-") if f is not None else ("feuille ou entre deux fonctions" if A.text(a - BASE) else "donnée")
        v = v if isinstance(v, str) else v[0]
        ok = e is not None and e + BASE == b
        faux += not ok
        flag = "ok " if ok else "FAUX"
        fonction = f"fonction {f + BASE:#x} " if f is not None else ""
        print(f"{flag} {a:#x} -> {b:#x}  attendue {(e or 0) + BASE:#x}  {fonction}{v}")
    print(f"{len(rows)} adresses, {faux} fausses")
