"""Désassemble toutes les fonctions d'un GameCore (table `.pdata`) et les normalise.

Pour chaque entrée de `.pdata` : les octets de la fonction où les champs relatifs sont mis à zéro
(déplacement `[rip+…]`, cible de `call`/`jmp`/`jcc` rel32 ou rel8, déplacement mémoire qui est une
RVA d'image, comme les tables de sauts `[rdx+rax*4+RVA]`), et la liste des références qu'ils
portaient : (décalage de l'instruction, genre, RVA visée).

Le résultat est mis en cache (pickle) dans `%TEMP%/bge_desasm` (ou `BGE_DESASM_CACHE`), par empreinte
du fichier.

Usage : python desasm.py <GameCore_XP2_FinalRelease.dll>   (affiche un résumé)
"""
import hashlib
import os
import pickle
import struct
import sys
import tempfile

import capstone
from capstone import x86_const as X
import pefile

CACHE = os.environ.get("BGE_DESASM_CACHE", os.path.join(tempfile.gettempdir(), "bge_desasm"))


class Image:
    def __init__(self, path):
        raw = open(path, "rb").read()
        self.sha = hashlib.sha256(raw).hexdigest()[:16]
        pe = pefile.PE(data=raw, fast_load=True)
        self.base = pe.OPTIONAL_HEADER.ImageBase
        self.size = pe.OPTIONAL_HEADER.SizeOfImage
        self.link = pe.FILE_HEADER.TimeDateStamp
        self.mem = bytearray(pe.get_memory_mapped_image())
        iat = pe.OPTIONAL_HEADER.DATA_DIRECTORY[12]
        self.iat = (iat.VirtualAddress, iat.VirtualAddress + iat.Size)
        self.sections = {s.Name.rstrip(b"\0").decode(): (s.VirtualAddress, s.Misc_VirtualSize) for s in pe.sections}
        va, sz = self.sections[".pdata"]
        self.pdata = []
        for i in range(0, sz - 11, 12):
            b, e, u = struct.unpack_from("<III", self.mem, va + i)
            if b == 0:
                break
            self.pdata.append((b, e, u))
        # Pointeurs absolus relogés (.reloc, type DIR64) : leurs 8 octets sont masqués aussi.
        self.relocs = set()
        va, sz = self.sections[".reloc"]
        off = 0
        while off < sz:
            page, block = struct.unpack_from("<II", self.mem, va + off)
            if block == 0:
                break
            for j in range(8, block, 2):
                (w,) = struct.unpack_from("<H", self.mem, va + off + j)
                if w >> 12 == 10:
                    self.relocs.add(page + (w & 0xFFF))
            off += block

    def text(self, rva):
        t, s = self.sections[".text"]
        return t <= rva < t + s


def _md():
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    md.detail = True
    return md


BRANCH_GROUPS = (capstone.CS_GRP_JUMP, capstone.CS_GRP_CALL)


def _passe(img, md, begin, code, out, refs):
    n = 0
    pos = 0
    for insn in md.disasm(code, img.base + begin):
        n += 1
        o = insn.address - img.base - begin
        pos = o + insn.size
        # Cibles de branchement relatives.
        if any(insn.group(g) for g in BRANCH_GROUPS) and insn.operands and insn.operands[0].type == X.X86_OP_IMM:
            if insn.imm_size:
                for k in range(insn.imm_offset, insn.imm_offset + insn.imm_size):
                    out[o + k] = 0
                refs.append((o, "b", insn.operands[0].imm - img.base))
                continue
        for op in insn.operands:
            if op.type == X.X86_OP_MEM:
                m = op.mem
                if m.base == X.X86_REG_RIP and insn.disp_size:
                    for k in range(insn.disp_offset, insn.disp_offset + insn.disp_size):
                        out[o + k] = 0
                    refs.append((o, "r", insn.address + insn.size + m.disp - img.base))
                elif m.base != X.X86_REG_RIP and m.index != X.X86_REG_INVALID and insn.disp_size == 4 and 0x1000 <= m.disp < img.size:
                    # [base+index*s+RVA] : table de l'image (sauts, octets de cas).
                    for k in range(insn.disp_offset, insn.disp_offset + 4):
                        out[o + k] = 0
                    refs.append((o, "t", m.disp))
    return n, pos


def normalise(img, md, begin, end, ailleurs=()):
    """(octets masqués, références, nombre d'instructions, octets non décodés).

    Les tables de sauts que MSVC range dans la fonction, après son code (visées par
    `[base+index*4+RVA]`), ne sont pas désassemblées : leurs octets sont masqués, et chaque entrée
    qui désigne la fonction devient une référence `j`. `ailleurs` : tables visées par d'autres
    fonctions (morceaux séparés d'une même fonction) ; une table au début masque tout le morceau.

    Rend aussi la longueur désassemblée."""
    code = bytes(img.mem[begin:end])
    out = bytearray(code)
    refs = []
    n, pos = _passe(img, md, begin, code, out, refs)
    tables = [t for o, k, t in refs if k == "t" and begin < t < end] + [t for t in ailleurs if begin <= t < end]
    limit = len(code)
    if tables:
        limit = min(tables) - begin
        out = bytearray(code)
        refs = []
        n, pos = _passe(img, md, begin, code[:limit], out, refs)
        for k in range(limit, len(code)):
            out[k] = 0
        for k in range(limit, len(code) - 3, 4):
            (e,) = struct.unpack_from("<I", code, k)
            if begin <= e < end:
                refs.append((k, "j", e))
        pos = limit
    # Pointeurs absolus relogés dans le corps (rare dans le code).
    for r in range(begin, end):
        if r in img.relocs:
            for k in range(r - begin, min(r - begin + 8, len(out))):
                out[k] = 0
            (p,) = struct.unpack_from("<Q", img.mem, r)
            refs.append((r - begin, "a", p - img.base))
    return bytes(out), refs, n, len(code) - pos, limit


def load(path):
    img = Image(path)
    os.makedirs(CACHE, exist_ok=True)
    cache = os.path.join(CACHE, f"{img.sha}.pkl")
    if os.path.exists(cache):
        with open(cache, "rb") as f:
            img.funcs = pickle.load(f)
        return img
    md = _md()
    funcs = {}
    for b, e, u in img.pdata:
        funcs[b] = (e,) + normalise(img, md, b, e)
    # Tables de sauts visées depuis un autre morceau que celui qui les contient.
    tables = sorted({t for f in funcs.values() for o, k, t in f[2] if k == "t" and img.text(t)})
    starts = sorted(funcs)
    import bisect
    for t in tables:
        i = bisect.bisect_right(starts, t) - 1
        if i >= 0 and t < funcs[starts[i]][0]:
            b = starts[i]
            if b + funcs[b][5] > t:
                funcs[b] = (funcs[b][0],) + normalise(img, md, b, funcs[b][0], [x for x in tables if b <= x < funcs[b][0]])
    with open(cache, "wb") as f:
        pickle.dump(funcs, f)
    img.funcs = funcs
    return img


if __name__ == "__main__":
    img = load(sys.argv[1])
    bad = sum(1 for f in img.funcs.values() if f[4])
    print(f"{sys.argv[1]} : liens {img.link:#x}, {len(img.funcs)} entrées .pdata, {bad} mal décodées jusqu'au bout")
