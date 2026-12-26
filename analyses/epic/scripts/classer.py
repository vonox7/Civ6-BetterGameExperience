"""Classe les paires non identiques d'`apparier.py` : bruit ou vrai changement.

Pour chaque paire `code` ou `cibles`, les deux corps sont désassemblés et comparés instruction par
instruction (difflib), opérandes relatifs remplacés par leur cible appariée quand elle est connue.
Les différences restantes sont rangées :

- `immediats` : même suite d'instructions, seuls des immédiats ou des déplacements diffèrent
  (constantes de build, tailles d'objets) : à lire ;
- `instructions` : instructions ajoutées, retirées ou remplacées : vrai changement de code ;
- `cibles` : même code, mais un appel ou une donnée visée n'est pas l'homologue.

Usage : python classer.py <ancien> <nouveau> <paires.pkl> [fonctions à détailler, RVA hex…]
Écrit le tableau sur la sortie standard (une ligne par paire, puis le détail demandé).
"""
import bisect
import difflib
import pickle
import re
import sys

import capstone

import desasm
from apparier import containing

HEX = re.compile(r"0x[0-9a-f]+")


def insns(img, start):
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    md.detail = True
    end = img.funcs[start][0]
    # Tables de sauts rangées dans la fonction : pas désassemblées (comme dans desasm.py).
    end = start + img.funcs[start][5]
    return list(md.disasm(bytes(img.mem[start:end]), img.base + start))


def texte(img, i, nommer):
    """Mnémonique et opérandes, cibles relatives remplacées par `nommer(rva)`."""
    op = i.op_str
    if i.group(capstone.CS_GRP_JUMP) or i.group(capstone.CS_GRP_CALL):
        if i.operands and i.operands[0].type == capstone.x86_const.X86_OP_IMM:
            return f"{i.mnemonic} {nommer(i.operands[0].imm - img.base)}"
    op = re.sub(r"(\[\w+ \+ \w+\*\d) \+ 0x[0-9a-f]{5,}\]", r"\1 + TABLE]", op)
    m = re.search(r"\[rip ([+-]) (0x[0-9a-f]+)\]", op)
    if m:
        d = int(m.group(2), 16) * (1 if m.group(1) == "+" else -1)
        op = op.replace(m.group(0), f"[{nommer(i.address + i.size + d - img.base)}]")
    return f"{i.mnemonic} {op}"


def comparer(A, B, a, b, pair, inv, data):
    sa, sb = sorted(A.funcs), sorted(B.funcs)
    # Données : une cible du nouveau build est ramenée dans l'ancien par la table des données.
    dinv = sorted((c.most_common(1)[0][0], ta) for ta, c in data.items())
    dkeys = [x[0] for x in dinv]

    def ancienne(rva):
        i = bisect.bisect_right(dkeys, rva) - 1
        return rva if i < 0 else rva - dinv[i][0] + dinv[i][1]

    def nom_a(rva):
        c = containing(sa, A.funcs, rva)
        if c and c[0] == a:
            return f"L+{c[1]:x}"
        if c and c[0] in pair:
            return f"F{c[0]:x}+{c[1]:x}"
        return f"D{rva:x}"

    def nom_b(rva):
        c = containing(sb, B.funcs, rva)
        if c and c[0] == b:
            return f"L+{c[1]:x}"
        if c and c[0] in inv:
            return f"F{inv[c[0]]:x}+{c[1]:x}"
        return f"D{ancienne(rva):x}"

    ia, ib = insns(A, a), insns(B, b)
    ta = [texte(A, i, nom_a) for i in ia]
    tb = [texte(B, i, nom_b) for i in ib]
    sm = difflib.SequenceMatcher(None, ta, tb, autojunk=False)
    ops = [o for o in sm.get_opcodes() if o[0] != "equal"]
    return ia, ib, ta, tb, ops


def genre(ta, tb, ops):
    if not ops:
        return "aucune"
    struct_eq = all(o[0] == "replace" and o[2] - o[1] == o[4] - o[3] for o in ops)
    if struct_eq:
        only_data = True
        only_imm = True
        for o in ops:
            for x, y in zip(ta[o[1]:o[2]], tb[o[3]:o[4]]):
                if x.split()[0] != y.split()[0]:
                    only_imm = only_data = False
                if HEX.sub("#", re.sub(r"D\??[0-9a-f]+", "D", x)) != HEX.sub("#", re.sub(r"D\??[0-9a-f]+", "D", y)):
                    only_imm = False
                if re.sub(r"D\??[0-9a-f]+", "D", x) != re.sub(r"D\??[0-9a-f]+", "D", y):
                    only_data = False
        if only_data:
            return "donnees"
        if only_imm:
            return "immediats"
    return "instructions"


if __name__ == "__main__":
    A, B = desasm.load(sys.argv[1]), desasm.load(sys.argv[2])
    d = pickle.load(open(sys.argv[3], "rb"))
    pair = d["pair"]
    inv = {b: a for a, b in pair.items()}
    detail = {int(x, 16) for x in sys.argv[4:]}
    for a, v in sorted(d["verdicts"].items()):
        if v == "identique":
            continue
        b = pair[a]
        ia, ib, ta, tb, ops = comparer(A, B, a, b, pair, inv, d["data"])
        g = genre(ta, tb, ops)
        n = sum(max(o[2] - o[1], o[4] - o[3]) for o in ops)
        print(f"{0x180000000 + a:x} -> {0x180000000 + b:x}  {v if isinstance(v, str) else v[0]:9} {g:12} {len(ia):5}/{len(ib):5} instr, {n} diff")
        if a in detail or (detail and 0 in detail):
            for o in ops:
                for x in ta[o[1]:o[2]]:
                    print(f"      - {x}")
                for y in tb[o[3]:o[4]]:
                    print(f"      + {y}")
    for s in sorted(set(A.funcs) - set(pair)):
        print(f"{0x180000000 + s:x} (ancien) sans homologue, {A.funcs[s][3]} instr")
