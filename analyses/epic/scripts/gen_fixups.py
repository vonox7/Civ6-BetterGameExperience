"""Régénère `FIXUPS_54` (ou `FIXUPS`) de `proxy/src/patch.rs` depuis les deux GameCore.

Pour chaque adresse de code de la table `MOVED_54` : une fenêtre de 0x400 octets au plus, sans
sortir de la fonction (`.pdata` ; pour une fonction feuille, jusqu'au premier `ret`/`jmp` suivi de
remplissage `int3`). La fenêtre est désassemblée depuis le début de la fonction ; dans chaque
instruction, les octets d'un champ relatif (`[rip+…]`, cible rel32 de `call`/`jmp`/`jcc`) qui
diffèrent donnent une entrée (adresse 2026-11-02, octet ancien, octet nouveau). Tout autre octet
différent est un vrai changement de code : il est signalé, et rien n'est écrit pour lui.

Les ancres « 0x20 avant » un site qui ouvre une fonction (octets d'une autre fonction) n'ont pas
de fenêtre : ce sont les entrées de la table absentes de `MOVED` (les adresses des modules) qui
précèdent de 0x20 octets au plus la suivante, elle-même précédée d'un octet de remplissage `int3`.

Usage : python gen_fixups.py <ancien> <nouveau> <MOVED_54|MOVED> [--ecrire] [patch.rs]
Écrit le tableau Rust sur la sortie standard, les écarts sur la sortie d'erreur. Avec `--ecrire`,
ajoute à la table de `patch.rs` (`FIXUPS_54` ou `FIXUPS`) les entrées qui lui manquent : les
entrées déjà là restent (une entrée contraire est une erreur).
"""
import bisect
import os
import re
import sys

from capstone import CS_GRP_CALL, CS_GRP_JUMP
from capstone import x86_const as X

import desasm
from apparier import containing
from verifier_sites import table, BASE


def fin_feuille(img, md, start, limite):
    """Fin d'une fonction feuille (sans `.pdata`) : après le premier `ret`, ou `jmp` sans retour,
    suivi d'un octet `int3`."""
    for i in md.disasm(bytes(img.mem[start:limite]), img.base + start):
        end = i.address - img.base + i.size
        if i.mnemonic in ("ret", "jmp") and img.mem[end] == 0xCC:
            return end
    return limite


def champs(insn):
    """Décalages, dans l'instruction, des octets d'un champ relatif."""
    if (insn.group(CS_GRP_JUMP) or insn.group(CS_GRP_CALL)) and insn.operands and insn.operands[0].type == X.X86_OP_IMM and insn.imm_size:
        return range(insn.imm_offset, insn.imm_offset + insn.imm_size)
    for op in insn.operands:
        if op.type == X.X86_OP_MEM and op.mem.base == X.X86_REG_RIP and insn.disp_size:
            return range(insn.disp_offset, insn.disp_offset + insn.disp_size)
    return range(0)


def main():
    A, B = desasm.load(sys.argv[1]), desasm.load(sys.argv[2])
    ecrire = "--ecrire" in sys.argv
    args = [x for x in sys.argv if x != "--ecrire"]
    patch = args[4] if len(args) > 4 else os.path.join(os.path.dirname(__file__), "..", "..", "..", "proxy", "src", "patch.rs")
    with open(patch, encoding="utf-8", newline="") as f:
        src = f.read()
    nl = "\r\n" if "\r\n" in src else "\n"
    rows = table(src, sys.argv[3])
    # Les adresses des modules (`MOVED`) ; les autres entrées de `MOVED_54` sont des ancres.
    sites = {x for x, _ in table(src, "MOVED")}
    md = desasm._md()
    sa = sorted(A.funcs)
    fixups = {}
    for k, (a, n) in enumerate(rows):
        ra, rn = a - BASE, n - BASE
        if not A.text(ra):
            continue
        c = containing(sa, A.funcs, ra)
        suivant = rows[k + 1][0] - BASE if k + 1 < len(rows) else None
        if a not in sites and suivant is not None and 0 < suivant - ra <= 0x20 and A.mem[suivant - 1] == 0xCC:
            continue  # ancre avant une fonction : octets d'une autre fonction
        if c:
            debut, fin = c[0], A.funcs[c[0]][0]
            fin = min(fin, c[0] + A.funcs[c[0]][5])  # pas les tables de sauts
        else:
            debut = ra
            fin = fin_feuille(A, md, ra, sa[bisect.bisect_right(sa, ra)])
        bout = fin  # fin du désassemblage : une instruction peut déborder de la fenêtre
        fin = min(fin, ra + 0x400)
        decal = rn - ra
        for insn in md.disasm(bytes(A.mem[debut:bout]), A.base + debut):
            p = insn.address - A.base
            if p + insn.size <= ra:
                continue
            rel = champs(insn)
            for j in range(insn.size):
                q = p + j
                if q < ra or q >= fin:
                    continue
                x, y = A.mem[q], B.mem[q + decal]
                if x == y:
                    continue
                if j in rel:
                    fixups[q] = (x, y)
                else:
                    print(f"{a:#x} : octet {q + BASE:#x} différent hors champ relatif ({x:#04x}/{y:#04x}) dans {insn.mnemonic} {insn.op_str}", file=sys.stderr)
    def texte(q, x, y):
        h = f"{q + BASE:x}"
        return f"(0x{h[0]}_{h[1:5]}_{h[5:]}, {x:#04x}, {y:#04x})"

    def par_quatre(entrees):
        return ["    " + ", ".join(texte(q, *v) for q, v in entrees[k:k + 4]) + "," for k in range(0, len(entrees), 4)]

    if not ecrire:
        items = sorted(fixups.items())
        print(f"const X: [(u64, u8, u8); {len(items)}] = [")
        print("\n".join(par_quatre(items)))
        print("];")
        return
    # Ajout dans patch.rs, sans retoucher les lignes existantes : une ligne est coupée là où une
    # entrée nouvelle s'insère, les entrées nouvelles vont sur leurs propres lignes.
    nom = "FIXUPS_54" if args[3] == "MOVED_54" else "FIXUPS"
    i = src.index("const " + nom + ":")
    debut = src.index(nl, i) + len(nl)
    j = src.index("];", i)
    motif = r"\((0x1_80[0-9a-f_]+), (0x[0-9a-f]{2}), (0x[0-9a-f]{2})\)"
    lignes = [[(int(a.replace("_", ""), 16) - BASE, (int(x, 16), int(y, 16))) for a, x, y in re.findall(motif, l)]
              for l in src[debut:j].split(nl) if l.strip()]
    avant = {q: v for l in lignes for q, v in l}
    contraires = [hex(q + BASE) for q in fixups if q in avant and avant[q] != fixups[q]]
    if contraires:
        sys.exit(f"{nom} : entrées contraires {contraires}")
    nouvelles = sorted((q, v) for q, v in fixups.items() if q not in avant)
    sortie, k = [], 0
    for l in lignes:
        reste = l
        while reste:
            # Entrées nouvelles avant le premier élément restant de la ligne.
            n0 = k
            while k < len(nouvelles) and nouvelles[k][0] < reste[0][0]:
                k += 1
            if k > n0:
                sortie.extend(par_quatre(nouvelles[n0:k]))
            # Partie de la ligne avant la prochaine entrée nouvelle.
            coupe = len(reste) if k >= len(nouvelles) else next((m for m, e in enumerate(reste) if e[0] > nouvelles[k][0]), len(reste))
            coupe = max(coupe, 1)
            if coupe == len(reste) and reste is l:
                sortie.append("    " + ", ".join(texte(q, *v) for q, v in reste) + ",")
            else:
                sortie.extend(par_quatre(reste[:coupe]) if len(reste[:coupe]) > 4 else ["    " + ", ".join(texte(q, *v) for q, v in reste[:coupe]) + ","])
            reste = reste[coupe:]
    sortie.extend(par_quatre(nouvelles[k:]))
    total = len(avant) + len(nouvelles)
    entete = re.sub(r"; \d+\] = \[", f"; {total}] = [", src[i:debut])
    src = src[:i] + entete + nl.join(sortie) + nl + src[j:]
    open(patch, "w", encoding="utf-8", newline="").write(src)
    print(f"{nom} : {len(nouvelles)} entrées ajoutées, {total} en tout", file=sys.stderr)


if __name__ == "__main__":
    main()
