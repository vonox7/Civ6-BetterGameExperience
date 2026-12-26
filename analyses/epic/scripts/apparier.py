"""Apparie les fonctions de deux GameCore et dit lesquelles diffèrent pour de bon.

1. Ancres : fonctions dont les octets masqués (`desasm.py`) sont uniques dans chaque build et
   identiques.
2. Propagation : dans une paire identique, chaque référence relative à la même instruction désigne
   la fonction homologue (au même décalage) ; une fonction visée ainsi, de façon concordante, est
   appariée. Les autres cibles (données, et fonctions feuilles sans entrée `.pdata`) donnent la
   table des données (RVA ancienne → nouvelle).
   Les pointeurs absolus des données appariées (vtables) apparient aussi les fonctions visées.
3. Ordre : entre deux paires consécutives, les fonctions restantes sont appariées dans l'ordre si
   leur nombre est le même des deux côtés ; enfin, les corps identiques restés seuls en même
   nombre de chaque côté sont appariés dans l'ordre.
4. Verdict par paire :
   - `identique` : octets masqués égaux et toutes les références concordent (code : fonction
     homologue au même décalage ; données : même cible que les autres références à cette donnée,
     ou même décalage que les données voisines) ;
   - `cibles` : octets masqués égaux, mais une référence vise autre chose que l'homologue ;
   - `code` : octets masqués différents (vrai changement, ou bruit que `classer.py` explique).
   Avant le verdict, les paires fausses entre corps identiques (accesseurs générés sur un même
   modèle, appariés dans le mauvais ordre) sont échangées tant que cela réduit les références
   fausses. Une donnée concorde si elle a la cible des autres références, le décalage des données
   voisines, ou le même contenu (16 octets, pointeurs comparés par l'appariement).

Usage : python apparier.py <GameCore ancien (.58)> <GameCore nouveau (.54)> <sortie.pkl>
"""
import bisect
import collections
import pickle
import sys

import desasm


def containing(starts, funcs, rva):
    i = bisect.bisect_right(starts, rva) - 1
    if i < 0:
        return None
    s = starts[i]
    return (s, rva - s) if rva < funcs[s][0] else None


def apparier(A, B):
    sa, sb = sorted(A.funcs), sorted(B.funcs)
    ha, hb = collections.defaultdict(list), collections.defaultdict(list)
    for s in sa:
        ha[A.funcs[s][1]].append(s)
    for s in sb:
        hb[B.funcs[s][1]].append(s)
    pair = {}
    for h, l in ha.items():
        if len(l) == 1 and len(hb.get(h, ())) == 1:
            pair[l[0]] = hb[h][0]
    data = collections.defaultdict(collections.Counter)

    def propager():
        votes = collections.defaultdict(collections.Counter)
        data.clear()
        for a, b in pair.items():
            fa, fb = A.funcs[a], B.funcs[b]
            if fa[1] != fb[1] or len(fa[2]) != len(fb[2]):
                continue
            for (oa, ka, ta), (ob, kb, tb) in zip(fa[2], fb[2]):
                if oa != ob or ka != kb:
                    break
                ca, cb = containing(sa, A.funcs, ta), containing(sb, B.funcs, tb)
                if ca and cb:
                    if ca[1] == cb[1]:
                        votes[ca[0]][cb[0]] += 1
                elif ca is None and cb is None:
                    data[ta][tb] += 1
        taken = set(pair.values())
        new = 0
        for a, c in votes.items():
            if a in pair or len(c) != 1:
                continue
            (b,) = c
            if b not in taken:
                pair[a] = b
                taken.add(b)
                new += 1
        return new

    def pointeurs():
        """Pointeurs absolus (vtables…) : une donnée appariée porte, au même décalage, des pointeurs
        vers des fonctions homologues."""
        dmap, dkeys = table_donnees(data)
        if not dkeys:
            return 0
        votes = collections.defaultdict(collections.Counter)
        for r in A.relocs:
            if A.text(r):
                continue
            i = bisect.bisect_right(dkeys, r) - 1
            if i < 0:
                continue
            rb = r + dmap[dkeys[i]] - dkeys[i]
            if rb not in B.relocs:
                continue
            pa = int.from_bytes(A.mem[r:r + 8], "little") - A.base
            pb = int.from_bytes(B.mem[rb:rb + 8], "little") - B.base
            if pa in A.funcs and pb in B.funcs and A.funcs[pa][1] == B.funcs[pb][1]:
                votes[pa][pb] += 1
        taken = set(pair.values())
        new = 0
        for a, c in votes.items():
            if a in pair or len(c) != 1:
                continue
            (b,) = c
            if b not in taken:
                pair[a] = b
                taken.add(b)
                new += 1
        return new

    def doublons():
        """Corps identiques restés seuls de chaque côté en même nombre : appariés dans l'ordre."""
        taken = set(pair.values())
        new = 0
        for h, l in ha.items():
            la = [s for s in l if s not in pair]
            lb = [s for s in hb.get(h, ()) if s not in taken]
            if la and len(la) == len(lb):
                for x, y in zip(la, lb):
                    pair[x] = y
                    new += 1
        return new

    while propager() or pointeurs():
        pass
    # Ordre : trous de même longueur entre paires consécutives (dans l'ordre des deux builds).
    for _ in range(3):
        ordered = sorted(pair.items())
        taken = set(pair.values())
        for (a0, b0), (a1, b1) in zip(ordered, ordered[1:]):
            if b1 <= b0:
                continue
            ga = sa[bisect.bisect_right(sa, a0):bisect.bisect_left(sa, a1)]
            gb = [s for s in sb[bisect.bisect_right(sb, b0):bisect.bisect_left(sb, b1)] if s not in taken]
            if ga and len(ga) == len(gb):
                for x, y in zip(ga, gb):
                    if x not in pair:
                        pair[x] = y
                        taken.add(y)
        while propager() or pointeurs():
            pass
    doublons()
    while propager() or pointeurs():
        pass
    return pair, data


def table_donnees(data):
    """RVA ancienne → nouvelle, par vote ; et décalage des voisines pour les cibles isolées."""
    m = {ta: c.most_common(1)[0][0] for ta, c in data.items()}
    keys = sorted(m)
    return m, keys


def _verifieur(A, B, pair, data):
    """Références fausses d'une paire (a, b) : liste de (décalage, cible ancienne, cible nouvelle)."""
    sa, sb = sorted(A.funcs), sorted(B.funcs)
    dmap, dkeys = table_donnees(data)

    def meme_contenu(ta, tb):
        # Donnée : mêmes 16 octets, les pointeurs relogés comparés par l'appariement.
        for k in range(16):
            if ta + k in A.relocs and tb + k in B.relocs:
                pa = int.from_bytes(A.mem[ta + k:ta + k + 8], "little") - A.base
                pb = int.from_bytes(B.mem[tb + k:tb + k + 8], "little") - B.base
                if pair.get(pa, pa if pa not in A.funcs else None) != pb and not (pa not in A.funcs and pb not in B.funcs):
                    return False
                return meme_contenu(ta + k + 8, tb + k + 8) if k + 8 < 16 else True
            if A.mem[ta + k] != B.mem[tb + k]:
                return False
        return True

    def donnee_ok(ta, tb):
        if dmap.get(ta) == tb:
            return True
        i = bisect.bisect_right(dkeys, ta) - 1
        deltas = {dmap[dkeys[j]] - dkeys[j] for j in (i, i + 1) if 0 <= j < len(dkeys)}
        return (tb - ta) in deltas and ta not in dmap or meme_contenu(ta, tb)

    def fautes(a, b):
        fa, fb = A.funcs[a], B.funcs[b]
        bad = []
        for (oa, ka, ta), (ob, kb, tb) in zip(fa[2], fb[2]):
            ca, cb = containing(sa, A.funcs, ta), containing(sb, B.funcs, tb)
            if ca and cb:
                # Saut à l'intérieur de la fonction : même décalage suffit.
                if (ca[0] == a and cb[0] == b) or pair.get(ca[0]) == cb[0]:
                    if ca[1] == cb[1]:
                        continue
                bad.append((oa, ta, tb))
            elif (ca is None) != (cb is None) or not donnee_ok(ta, tb):
                bad.append((oa, ta, tb))
        return bad

    return fautes


def reparer(A, B, pair, data):
    """Paires fausses entre corps identiques (fonctions générées sur un même modèle, appariées dans
    le mauvais ordre) : échange les homologues tant que cela réduit les références fausses."""
    hb = collections.defaultdict(list)
    for s in B.funcs:
        hb[B.funcs[s][1]].append(s)
    for _ in range(5):
        fautes = _verifieur(A, B, pair, data)
        inv = {b: a for a, b in pair.items()}
        change = 0
        for a in list(pair):
            b = pair[a]
            if A.funcs[a][1] != B.funcs[b][1] or not fautes(a, b):
                continue
            avant = len(fautes(a, b))
            for c in hb[A.funcs[a][1]]:
                if c == b:
                    continue
                o = inv.get(c)
                autre = len(fautes(o, c)) if o is not None else 0
                pair[a] = c
                if o is not None:
                    pair[o] = b
                apres = len(fautes(a, c)) + (len(fautes(o, b)) if o is not None else 0)
                if apres < avant + autre:
                    inv[c], inv[b] = a, o
                    if o is None:
                        del inv[b]
                    change += 1
                    break
                pair[a] = b
                if o is not None:
                    pair[o] = c
            else:
                continue
        if not change:
            break


def verdicts(A, B, pair, data):
    fautes = _verifieur(A, B, pair, data)
    out = {}
    for a, b in pair.items():
        if A.funcs[a][1] != B.funcs[b][1]:
            out[a] = "code"
            continue
        bad = fautes(a, b)
        out[a] = ("cibles", bad) if bad else "identique"
    return out


if __name__ == "__main__":
    A, B = desasm.load(sys.argv[1]), desasm.load(sys.argv[2])
    pair, data = apparier(A, B)
    reparer(A, B, pair, dict(data))
    v = verdicts(A, B, pair, dict(data))
    c = collections.Counter(x if isinstance(x, str) else x[0] for x in v.values())
    print(f"{len(A.funcs)} / {len(B.funcs)} fonctions, {len(pair)} appariées ; {dict(c)}")
    print(f"non appariées : {len(A.funcs) - len(pair)} (ancien), {len(B.funcs) - len(set(pair.values()))} (nouveau)")
    with open(sys.argv[3], "wb") as f:
        pickle.dump({"pair": pair, "data": dict(data), "verdicts": v}, f)
