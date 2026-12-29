"""Lecture d'une capture de profil_linux.c : quelles fonctions occupent le thread principal de Civ6.

Usage :
    python3 -I rollover/profil_linux.py <capture> --logs <dossier Logs copié>
        [--exe <CivilizationVI_DX12.exe>] [--de S --a S | --lignes N1 N2 --journal Modding.log]
        [--profondeur N] [--min-ms M]

Sans fenêtre : résumé de la capture. Avec une fenêtre (secondes depuis le début de la capture, ou
numéros de lignes d'un journal copié après la capture) : arbre des appels, fonctions en temps
inclusif et propre, modules.

Un échantillon vaut une milliseconde de temps processeur hors noyau. Le temps noyau et l'attente ne
donnent pas d'échantillon : ils se lisent dans la ligne de bilan (relevés de /proc).

Les piles des modules PE sont déroulées avec leurs tables .pdata, lues dans les fichiers. Une trame
précédée de « ~ » (suivi de la part d'échantillons concernés) vient du repli : première adresse
plus haut dans la pile qui suit un call. Les fonctions portent leur adresse dans l'ImageBase du
fichier (celle de Ghidra) ; un nom d'export suivi de +0x… est seulement l'export qui précède.

La lecture d'une pile s'arrête à la taille demandée ou à la première page absente de la mémoire ;
au-delà, les appelants manquent et la pile est rangée sous « pile tronquée ».

Quand le thread est dans la partie unix de Wine, il est sur une autre pile : celle de Windows n'est
pas dans la capture. On n'en connaît que la fonction Windows qui a fait l'appel système.
"""
import argparse
import bisect
import collections
import mmap
import pathlib
import re
import struct
import sys

TRAMES_MAX = 128
# rang dans l'enregistrement (ordre des bits PERF_REG_X86_*) -> numéro de registre des UNWIND_INFO
ORDRE = {1: 3, 4: 6, 5: 7, 6: 5, 13: 12, 14: 13, 15: 14, 16: 15}  # les non volatils seulement
SP, IP = 7, 8
EXACT, REPLI = 0, 1

TRONQUEE = "[pile tronquée : appelants hors capture]"
UNIX = "[partie unix de Wine : pile Windows hors capture]"
INTERROMPUE = "[déroulement interrompu : appelants inconnus]"
TROP = f"[plus de {TRAMES_MAX} trames]"


def erreur(msg):
    sys.exit("Erreur : " + msg)


# --- fichiers PE ----------------------------------------------------------------------------

class PE:
    """Un module PE x64 lu dans son fichier : sections, .pdata, exports."""

    def __init__(self, path):
        self.path = path
        d = self.d = pathlib.Path(path).read_bytes()
        if d[:2] != b"MZ":
            raise ValueError("pas un PE")
        pe = struct.unpack_from("<I", d, 60)[0]
        if d[pe:pe + 4] != b"PE\0\0":
            raise ValueError("pas un PE")
        machine, nsec, self.horodatage = struct.unpack_from("<HHI", d, pe + 4)
        taille_opt = struct.unpack_from("<H", d, pe + 20)[0]
        opt = pe + 24
        if machine != 0x8664 or struct.unpack_from("<H", d, opt)[0] != 0x20B:
            raise ValueError("pas un PE x64")
        self.base = struct.unpack_from("<Q", d, opt + 24)[0]
        self.taille, self.taille_entetes = struct.unpack_from("<II", d, opt + 56)
        nrep = min(struct.unpack_from("<I", d, opt + 108)[0], 16)
        rep = [struct.unpack_from("<II", d, opt + 112 + 8 * i) for i in range(nrep)]
        rep += [(0, 0)] * (16 - nrep)
        self.sections = []  # (rva, taille des données, décalage dans le fichier, exécutable)
        for i in range(nsec):
            vs, va, rs, ro = struct.unpack_from("<IIII", d, opt + taille_opt + 40 * i + 8)
            car = struct.unpack_from("<I", d, opt + taille_opt + 40 * i + 36)[0]
            self.sections.append((va, min(vs or rs, rs), ro, bool(car & 0x20000000)))
        self.funcs = self._pdata(*rep[3])
        self.debuts = [f[0] for f in self.funcs]
        self.export_rva, self.export_nom = self._exports(*rep[0])
        self._racines, self._codes, self._recettes, self._calls = {}, {}, {}, {}

    def off(self, rva, n=1):
        """Décalage dans le fichier de n octets à cette rva, ou None."""
        for va, taille, ro, _ in self.sections:
            if va <= rva and rva + n <= va + taille:
                o = ro + rva - va
                return o if o + n <= len(self.d) else None
        return rva if 0 <= rva and rva + n <= min(self.taille_entetes, len(self.d)) else None

    def executable(self, rva):
        return any(x and va <= rva < va + t for va, t, _, x in self.sections)

    def _pdata(self, rva, taille):
        o = self.off(rva, taille) if taille else None
        if o is None:
            return []
        return sorted(f for f in struct.iter_unpack("<III", self.d[o:o + taille // 12 * 12])
                      if f[1] > f[0])

    def _exports(self, rva, taille):
        o = self.off(rva, 40) if taille else None
        if o is None:
            return [], []
        nf, nn, af, an, ao = struct.unpack_from("<IIIII", self.d, o + 20)
        of, on, oo = self.off(af, 4 * nf), self.off(an, 4 * nn), self.off(ao, 2 * nn)
        if None in (of, on, oo):
            return [], []
        out = {}
        for i in range(nn):
            rang = struct.unpack_from("<H", self.d, oo + 2 * i)[0]
            p = self.off(struct.unpack_from("<I", self.d, on + 4 * i)[0])
            if rang >= nf or p is None:
                continue
            f = struct.unpack_from("<I", self.d, of + 4 * rang)[0]
            if self.executable(f):
                out.setdefault(f, self.d[p:self.d.find(b"\0", p)].decode("ascii", "replace"))
        rvas = sorted(out)
        return rvas, [out[r] for r in rvas]

    def func(self, rva):
        i = bisect.bisect_right(self.debuts, rva) - 1
        if i >= 0 and rva < self.funcs[i][1]:
            return self.funcs[i]
        return None

    def info(self, u):
        """UNWIND_INFO : (prologue, registre de trame, son décalage, codes, fonction chaînée).
        Chaque code : (décalage, opération, info, opérande). Lève ValueError s'il est illisible."""
        if u in self._codes:
            return self._codes[u]
        o = self.off(u, 4)
        if o is None:
            raise ValueError("UNWIND_INFO hors du fichier")
        v, prol, n, trame = self.d[o:o + 4]
        version, drapeaux = v & 7, v >> 3
        if version not in (1, 2):
            raise ValueError(f"version {version}")
        if self.off(u, 4 + 2 * n) is None:
            raise ValueError("codes hors du fichier")
        mots = struct.unpack_from(f"<{n}H", self.d, o + 4)
        codes, i = [], 0
        while i < n:
            dec, op, inf = mots[i] & 0xFF, mots[i] >> 8 & 15, mots[i] >> 12
            if op in (0, 2, 3, 10):                  # PUSH_NONVOL, ALLOC_SMALL, SET_FPREG, MACHFRAME
                k = 1
            elif op == 1 and inf <= 1:               # ALLOC_LARGE
                k = 2 + inf
            elif op in (4, 8) or op == 6:            # SAVE_NONVOL, SAVE_XMM128, EPILOG (v2)
                k = 2
            elif op in (5, 9):                       # SAVE_NONVOL_FAR, SAVE_XMM128_FAR
                k = 3
            else:
                raise ValueError(f"opération {op} inconnue")
            if i + k > n:
                raise ValueError("codes coupés")
            arg = 0
            if op == 1:
                arg = mots[i + 1] * 8 if inf == 0 else mots[i + 1] | mots[i + 2] << 16
            elif op == 2:
                arg = inf * 8 + 8
            codes.append((dec, op, inf, arg))
            i += k
        parent = None
        if drapeaux & 4:
            p = self.off(u + 4 + 2 * (n + (n & 1)), 12)
            if p is None:
                raise ValueError("chaînage hors du fichier")
            parent = struct.unpack_from("<III", self.d, p)
        r = self._codes[u] = (prol, trame & 15, (trame >> 4) * 16, codes, parent)
        return r

    def chaine(self, f):
        """La fonction et ses parents chaînés : [(rva de début, info), …]."""
        out = []
        while f and len(out) < 32:
            u = f[2]
            if u & 1:  # entrée qui renvoie à une autre entrée de .pdata
                o = self.off(u & ~1, 12)
                if o is None:
                    raise ValueError("renvoi hors du fichier")
                f = struct.unpack_from("<III", self.d, o)
                continue
            inf = self.info(u)
            out.append((f[0], inf))
            f = inf[4]
        return out

    def racine(self, rva):
        """Début de la fonction qui contient rva, fragments chaînés réunis."""
        f = self.func(rva)
        if not f:
            return None
        r = self._racines.get(f[0])
        if r is None:
            try:
                r = self.chaine(f)[-1][0]
            except ValueError:
                r = f[0]
            self._racines[f[0]] = r
        return r

    def apres_call(self, rva):
        """L'instruction qui finit juste avant rva est-elle un call ?"""
        r = self._calls.get(rva)
        if r is None:
            r = self._calls[rva] = self._apres_call(rva)
        return r

    def _apres_call(self, rva):
        if not self.executable(rva - 1):
            return False
        o = self.off(rva - 5, 5)
        if o is not None and self.d[o] == 0xE8:
            if self.executable(rva + struct.unpack_from("<i", self.d, o + 1)[0]):
                return True
        for k in range(2, 8):
            o = self.off(rva - k, k)
            if o is None or self.d[o] != 0xFF:
                continue
            m = self.d[o + 1]
            if m >> 3 & 7 != 2:
                continue
            mod, rm, n = m >> 6, m & 7, 2
            if mod != 3:
                if rm == 4:
                    if k < 3:
                        continue
                    n = 3
                    if mod == 0 and self.d[o + 2] & 7 == 5:
                        n += 4
                elif mod == 0 and rm == 5:
                    n += 4
                n += (0, 1, 4)[mod]
            if n == k:
                return True
        return False

    def apres_call_remplace(self, rva):
        """Un call [rip+x] du fichier (6 octets), que le mod remplace en mémoire par call rel32 et
        nop : le retour tombe un octet plus tôt."""
        o = self.off(rva - 5, 2)
        return o is not None and self.d[o:o + 2] == b"\xff\x15"

    def apres_syscall(self, rva):
        o = self.off(rva - 2, 2)
        return o is not None and self.d[o:o + 2] == b"\x0f\x05"

    def _epilogue(self, rva, racine):
        """Octets à dépiler si rva est dans un épilogue simple ([add rsp] pop* puis ret, ou saut
        vers une autre fonction), avec les registres dépilés ; None sinon."""
        o = self.off(rva)
        if o is None:
            return None
        d = self.d[o:o + 48]
        i, k, regs = 0, 0, []
        if d[:3] == b"\x48\x83\xc4" and len(d) > 3:
            i, k = 4, struct.unpack_from("<b", d, 3)[0]
        elif d[:3] == b"\x48\x81\xc4" and len(d) > 6:
            i, k = 7, struct.unpack_from("<i", d, 3)[0]
        if k < 0:
            return None
        while i < len(d):
            if 0x58 <= d[i] <= 0x5F and d[i] != 0x5C:
                regs.append(d[i] - 0x58)
                i += 1
            elif d[i] == 0x41 and i + 1 < len(d) and 0x58 <= d[i + 1] <= 0x5F:
                regs.append(d[i + 1] - 0x50)
                i += 2
            else:
                break
            k += 8
        reste = d[i:i + 7]
        if reste[:1] in (b"\xc3", b"\xc2") or reste[:2] == b"\xf3\xc3":
            return k, regs
        if reste[:1] == b"\xe9" and len(reste) >= 5:
            vers = rva + i + 5 + struct.unpack_from("<i", reste, 1)[0]
            r = self.racine(vers)
            if r != racine and vers == r:
                return k, regs
        return None

    def recette(self, rva, premiere):
        """Comment remonter d'une trame arrêtée en rva. `premiere` : trame interrompue par
        l'échantillon (épilogue possible) ; sinon rva est une adresse de retour.
        (registre de trame ou None, k, k minimal depuis rsp, registres perdus, trame machine) :
        l'adresse de retour est en rsp + k, ou en registre + k."""
        cle = (rva, premiere)
        r = self._recettes.get(cle)
        if r is None:
            r = self._recettes[cle] = self._recette(rva, premiere)
        return r

    def _recette(self, rva, premiere):
        feuille = (None, 0, 0, (), False)
        # l'adresse de retour d'un call final est déjà hors de la fonction
        f = self.func(rva if premiere else rva - 1)
        if not f:
            return feuille
        try:
            chaine = self.chaine(f)
        except ValueError:
            return feuille
        fait = rva - f[0]
        if premiere and fait >= chaine[0][1][0]:
            e = self._epilogue(rva, chaine[-1][0])
            if e:
                return None, e[0], e[0], tuple(e[1]), False
        reg, k, kmin, perdus, machine = None, 0, 0, [], False
        for rang, (_, (prol, trame, dtrame, codes, _p)) in enumerate(chaine):
            # le filtre du prologue ne vaut que pour le fragment où l'on est
            limite = fait if rang == 0 and fait < prol else 256
            for dec, op, inf, arg in codes:
                if dec > limite:
                    continue
                if op == 0:
                    k, kmin = k + 8, kmin + 8
                    perdus.append(inf)
                elif op in (1, 2):
                    k, kmin = k + arg, kmin + arg
                elif op == 3:
                    reg, k = trame, -dtrame
                elif op in (4, 5):
                    perdus.append(inf)
                elif op == 10:
                    k, kmin, machine = k + 8 * inf, kmin + 8 * inf, True
        return reg, k, kmin, tuple(perdus), machine


# --- capture --------------------------------------------------------------------------------

class Capture:
    def __init__(self, path):
        try:
            self.f = open(path, "rb")
            self.d = mmap.mmap(self.f.fileno(), 0, access=mmap.ACCESS_READ)
        except (OSError, ValueError) as e:
            erreur(f"{path} : {e}")
        d = self.d
        if len(d) < 32 or d[:8] != b"PROFLNX1":
            erreur(f"{path} n'est pas une capture de profil_linux")
        self.pid, periode, self.pile, _, masque = struct.unpack_from("<IIIIQ", d, 8)
        if masque != 0xFF01FF:
            erreur("masque de registres inattendu")
        self.ms = periode / 1e6
        self.ech = []       # (temps, position du contenu, rang des projections)
        self.maps = []      # texte de chaque relevé
        self.threads = []   # (temps, {tid: (état, utime, stime, nom)})
        self.journaux = collections.defaultdict(list)  # nom -> [(temps, taille)]
        self.pertes, self.t0, self.fin, self.tics, self.reel = [], None, None, 100, 0
        self.coupee = True
        o, n = 32, len(d)
        while o + 5 <= n:
            typ, l = struct.unpack_from("<cI", d, o)
            o += 5
            if o + l > n:
                break
            if typ == b"E":
                self.ech.append((struct.unpack_from("<Q", d, o)[0], o, len(self.maps) - 1))
            elif typ == b"M":
                self.maps.append(d[o + 8:o + l].decode("utf-8", "replace"))
            elif typ == b"T":
                self._threads(o)
            elif typ == b"J":
                t, taille = struct.unpack_from("<Qq", d, o)
                self.journaux[d[o + 16:o + l].decode()].append((t, taille))
            elif typ == b"P":
                self.pertes.append(struct.unpack_from("<QQ", d, o))
            elif typ == b"H":
                self.t0, _, self.reel, self.tics = struct.unpack_from("<QQQI", d, o)
            elif typ == b"F":
                self.fin, self.coupee = struct.unpack_from("<Q", d, o)[0], False
            else:
                erreur(f"enregistrement inconnu {typ!r} à l'octet {o - 5}")
            o += l
        if self.t0 is None or not self.maps:
            erreur("capture vide")
        if self.fin is None:
            self.fin = max([self.t0] + [t for t, *_ in self.ech[-1:] + self.threads[-1:]])
        self.temps_ech = [e[0] for e in self.ech]
        self.temps_threads = [t for t, _ in self.threads]

    def _threads(self, o):
        t, n = struct.unpack_from("<QI", self.d, o)
        o += 12
        r = {}
        for _ in range(n):
            tid, etat, ut, st, l = struct.unpack_from("<IcQQB", self.d, o)
            o += 22
            r[tid] = (etat.decode("latin1"), ut, st, self.d[o:o + l].decode("utf-8", "replace"))
            o += l
        self.threads.append((t, r))

    def echantillon(self, i):
        """(octets de pile lus, 17 registres, décalages, {décalage: valeur})"""
        o = self.ech[i][1]
        lus = struct.unpack_from("<I", self.d, o + 12)[0]
        regs = struct.unpack_from("<17Q", self.d, o + 16)
        n = struct.unpack_from("<I", self.d, o + 152)[0]
        paires = dict(struct.iter_unpack("<IQ", self.d[o + 156:o + 156 + 12 * n]))
        return lus, regs, paires

    def releves(self, a, b):
        """Relevés de threads de part et d'autre de la fenêtre."""
        i = max(bisect.bisect_right(self.temps_threads, a) - 1, 0)
        j = min(bisect.bisect_left(self.temps_threads, b), len(self.threads) - 1)
        return self.threads[i:j + 1]


# --- modules projetés -----------------------------------------------------------------------

class Module:
    """Un module à une adresse. pe vaut None pour un ELF ou un fichier illisible."""

    def __init__(self, nom, path, base, fin, pe, windows):
        self.nom, self.path, self.base, self.fin = nom, path, base, fin
        self.pe, self.windows = pe, windows


class Modules:
    """Modules de chaque relevé de projections, avec les fichiers PE déjà lus."""

    def __init__(self, cap, exe):
        self.cap, self.exe, self.pes, self.lus, self.connus = cap, exe, {}, {}, {}
        self.avis, self.exe_utilise = [], False
        self.pe_exe = None
        if exe:
            try:
                self.pe_exe = PE(exe)
            except (OSError, ValueError, struct.error) as e:
                erreur(f"--exe {exe} : {e}")

    def pe(self, path):
        if path in self.pes:
            return self.pes[path]
        r = None
        if re.search(r"\.(exe|dll|drv|ocx|cpl|acm|ax|sys)$", path, re.I):
            for p in (path, path.removeprefix("/run/host")):
                try:
                    r = PE(p)
                    break
                except (OSError, ValueError, struct.error, IndexError):
                    pass
        nom = path.rsplit("/", 1)[-1].lower()
        if self.pe_exe and nom == pathlib.Path(self.exe).name.lower():
            if r and r.horodatage != self.pe_exe.horodatage:
                self.avis.append(f"--exe n'est pas la version de {path} sur le disque "
                                 "(horodatage PE différent) : adresses fausses si le jeu lancé "
                                 "était cette dernière.")
            r, self.exe_utilise = self.pe_exe, True
        self.pes[path] = r
        return r

    def relever(self, rang):
        """(modules triés par base, plages exécutables, plages) du relevé `rang`."""
        if rang in self.lus:
            return self.lus[rang]
        plages = []  # (début, fin, exécutable, décalage, chemin)
        for l in self.cap.maps[rang].splitlines():
            c = l.split(None, 5)
            if len(c) < 5:
                continue
            a, b = c[0].split("-")
            chemin = c[5].removesuffix(" (deleted)") if len(c) > 5 else ""
            plages.append((int(a, 16), int(b, 16), "x" in c[1], int(c[2], 16), chemin))
        execs = [p for p in plages if p[2]]
        debuts = [p[0] for p in execs]
        mods = {}
        elf = {}
        for a, b, _, dec, chemin in plages:
            if not chemin.startswith("/"):
                continue
            pe = self.pe(chemin)
            if pe:
                base = a if dec == 0 else None
                if dec:
                    for va, taille, ro, _x in pe.sections:
                        if ro & ~0xFFF <= dec < ro + taille:
                            base = a - (va + dec - ro)
                            break
                if base is None or base & 0xFFF or (chemin, base) in mods:
                    continue
                # une image chargée a sa première section de code projetée exécutable, depuis le
                # fichier ou en mémoire anonyme ; un fichier lu comme des données, non
                texte = base + next((va for va, _, _, x in pe.sections if x), 0)
                i = bisect.bisect_right(debuts, texte) - 1
                if i >= 0 and texte < execs[i][1] and execs[i][4] in ("", chemin):
                    mods[chemin, base] = Module(self.nom(chemin), chemin, base, base + pe.taille,
                                                pe, True)
            else:
                e = elf.get(chemin)
                elf[chemin] = (min(a, e[0]), max(b, e[1])) if e else (a, b)
        if self.pe_exe and not any(m.pe is self.pe_exe for m in mods.values()):
            # exe sans aucune projection de fichier : son adresse par défaut, s'il y a du code
            pe, i = self.pe_exe, bisect.bisect_left(debuts, self.pe_exe.base)
            if i < len(execs) and execs[i][1] <= pe.base + pe.taille and not execs[i][4]:
                mods[self.exe, pe.base] = Module(self.nom(self.exe), self.exe, pe.base,
                                                 pe.base + pe.taille, pe, True)
                self.exe_utilise = True
        liste = []
        for m in sorted(mods.values(), key=lambda m: m.base):
            if liste and m.base < liste[-1].fin:
                continue
            # garder le même objet d'un relevé à l'autre
            liste.append(self.connus.setdefault((m.path, m.base), m))
        # le reste : ELF, fichiers illisibles (nommés seulement), plages anonymes
        self.lus[rang] = r = (liste, [m.base for m in liste], execs, debuts, plages, elf)
        return r

    def nom(self, chemin):
        """Nom de fichier, précisé du dossier si deux modules ont le même (winmm du mod et de
        Wine)."""
        self.homonymes = getattr(self, "homonymes", {})
        court = chemin.rsplit("/", 1)[-1]
        connus = self.homonymes.setdefault(court.lower(), [])
        if chemin not in connus:
            connus.append(chemin)
        if connus[0] == chemin:
            return court
        return f"{court}({chemin.rsplit('/', 2)[-2]})"


# --- déroulement ----------------------------------------------------------------------------

class Derouleur:
    """Une pile = liste de (clé de fonction, EXACT ou REPLI) de la feuille à la racine, plus une
    étiquette de racine. Clé : (Module, rva de début) ou (nom, None)."""

    def __init__(self, cap, modules):
        self.cap, self.modules = cap, modules
        self.stats = collections.Counter()
        self.piles_windows = {}  # fin de la projection de pile -> [rsp min, rsp max]
        self.rang, self.adresses, self.noms = None, {}, {}
        self._reperer_piles()

    def _charger(self, rang):
        if rang == self.rang:
            return
        (self.mods, self.bases, self.execs, self.debuts, self.plages,
         self.elf) = self.modules.relever(rang)
        self.debuts_plages = [p[0] for p in self.plages]
        self.rang, self.adresses = rang, {}

    def situer(self, v):
        """(Module PE, rva) ou (nom, None) ; None si ce n'est pas du code."""
        r = self.adresses.get(v, 0)
        if r != 0:
            return r
        i = bisect.bisect_right(self.bases, v) - 1
        if i >= 0 and v < self.mods[i].fin:
            r = self.mods[i], v - self.mods[i].base
        else:
            i = bisect.bisect_right(self.debuts, v) - 1
            r = None
            if i >= 0 and v < self.execs[i][1]:
                chemin = self.execs[i][4]
                r = (chemin.rsplit("/", 1)[-1] or "[code anonyme]"), None
        self.adresses[v] = r
        return r

    def _projection(self, v):
        i = bisect.bisect_right(self.debuts_plages, v) - 1
        return self.plages[i][1] if i >= 0 and v < self.plages[i][1] else None

    def _reperer_piles(self):
        """Étendue des rsp vus dans du code Windows : dit si un échantillon pris dans du code unix
        est encore sur la pile Windows (la pile unix de Wine peut lui être contiguë)."""
        d = self.cap.d
        for _, o, rang in self.cap.ech:
            self._charger(rang)
            sp, ip = struct.unpack_from("<QQ", d, o + 16 + 8 * SP)
            l = self.situer(ip)
            if l and l[1] is not None:
                p = self._projection(sp)
                e = self.piles_windows.setdefault(p, [sp, sp])
                e[0], e[1] = min(e[0], sp), max(e[1], sp)

    def cle(self, lieu, retour):
        m, rva = lieu
        if rva is None:
            return lieu
        r = m.pe.racine(rva - 1 if retour else rva)
        return m, rva if r is None else r

    def derouler(self, i):
        t, _, rang = self.cap.ech[i]
        self._charger(rang)
        lus, regs, paires = self.cap.echantillon(i)
        sp0, ip = regs[SP], regs[IP]
        st = self.stats
        lieu = self.situer(ip)
        if lieu is None:
            return [(("[adresse inconnue]", None), EXACT)], INTERROMPUE
        trames = [(self.cle(lieu, False), EXACT)]
        # la pile continue-t-elle au-delà de ce qui a été lu ? (taille demandée atteinte, ou page
        # absente de la mémoire : le noyau s'arrête à la première)
        fin = self._projection(sp0)
        coupee = lus >= self.cap.pile or fin is not None and sp0 + lus + 8 <= fin
        decalages = sorted(paires)

        def chercher(depuis, syscall=False):
            """Première paire à partir de `depuis` qui suit un call dans un module PE."""
            for d in decalages[bisect.bisect_left(decalages, depuis):]:
                l = self.situer(paires[d])
                if l and l[1] is not None and (
                        l[0].pe.apres_call(l[1]) or syscall and l[0].pe.apres_syscall(l[1])):
                    return d, l
            return None

        if lieu[1] is None and not self.mods:
            return trames, ""
        if lieu[1] is None and lieu[0] != "[code anonyme]":
            e = self.piles_windows.get(self._projection(sp0))
            if not e or not e[0] <= sp0 <= e[1]:
                # pile unix : elle ne garde que l'adresse de l'appel système Windows
                st["unix"] += 1
                r = chercher(0, True)
                if r:
                    trames.append((self.cle(r[1], True), REPLI))
                return trames, UNIX

        connus = {n: regs[r] for r, n in ORDRE.items()}
        sp, premiere = 0, True  # sp : décalage depuis le rsp de l'échantillon
        sp_connu = True         # faux après une trame machine : sp n'est alors qu'un minimum
        while len(trames) < TRAMES_MAX:
            r, depuis, machine = None, sp, False
            if lieu[1] is not None and sp_connu:
                reg, k, kmin, perdus, machine = lieu[0].pe.recette(lieu[1], premiere)
                case = None
                if reg is None:
                    case = sp + k
                elif connus.get(reg) is not None:
                    case = connus[reg] - sp0 + k
                    if case < sp + kmin or case & 7 or case > 1 << 24:
                        case = None
                for p in perdus:
                    connus[p] = None
                depuis = sp + kmin if case is None else case
                if case is not None:
                    if case + 8 > lus:
                        return trames, TRONQUEE if coupee else INTERROMPUE
                    l = self.situer(paires[case]) if case in paires else None
                    if l and (machine or l[1] is None or l[0].pe.apres_call(l[1])
                              or l[0].pe.apres_call_remplace(l[1])):
                        r = case, l
                        st["exact"] += 1
                    elif l:
                        st["sans call"] += 1
                if r is None and self.nommer(trames[-1][0]).endswith(FIN_DE_PILE):
                    return trames, ""
            mode = EXACT
            if r is None:
                r = chercher(depuis)
                if r is None:
                    return trames, TRONQUEE if coupee else INTERROMPUE
                mode, connus = REPLI, {}
                st["repli"] += 1
            sp_connu = not (machine and mode == EXACT)
            if sp_connu:
                sp = r[0] + 8
            else:  # rip, cs, eflags, rsp, ss : le rsp de l'appelant n'est pas dans les paires
                sp, connus = r[0] + 40, {}
            lieu, premiere = r[1], False
            if lieu[1] is None and lieu[0] != "[code anonyme]":
                return trames, INTERROMPUE  # retour vers du code unix : rien à dérouler
            trames.append((self.cle(lieu, True), mode))
        return trames, TROP

    def nommer(self, cle):
        n = self.noms.get(cle)
        if n is None:
            m, rva = cle
            if rva is None:
                n = m
            else:
                n = f"{m.nom}!0x{m.pe.base + rva:x}"
                i = bisect.bisect_right(m.pe.export_rva, rva) - 1
                if i >= 0 and not m.nom.lower().endswith(".exe"):
                    ecart = rva - m.pe.export_rva[i]
                    n += f" {m.pe.export_nom[i]}" + (f"+0x{ecart:x}" if ecart else "")
            self.noms[cle] = n
        return n


FIN_DE_PILE = (" RtlUserThreadStart",)


# --- fenêtre --------------------------------------------------------------------------------

def dater_lignes(cap, logs, journal, n1, n2):
    """Dates (ns) des lignes n1 et n2 du journal copié."""
    if not logs:
        erreur("--lignes demande --logs")
    if not 1 <= n1 <= n2:
        erreur("--lignes : il faut 1 <= N1 <= N2")
    try:
        texte = (pathlib.Path(logs) / journal).read_bytes()
    except OSError as e:
        erreur(str(e))
    fins = [m.end() for m in re.finditer(rb"\n", texte)]  # octet de fin de chaque ligne
    if not texte.endswith(b"\n"):
        fins.append(len(texte))
    if n2 > len(fins):
        erreur(f"{journal} n'a que {len(fins)} lignes")
    releves = cap.journaux.get(journal)
    if not releves:
        erreur(f"{journal} n'est pas suivi dans cette capture "
               f"(suivis : {', '.join(sorted(cap.journaux)) or 'aucun'})")
    # les tailles d'avant le dernier rétrécissement sont celles du journal du lancement précédent
    debut = 0
    for i in range(1, len(releves)):
        if releves[i][1] < releves[i - 1][1]:
            debut = i
    utiles = releves[debut:]
    if utiles[-1][1] != len(texte):
        print(f"Attention : {journal} copié fait {len(texte)} octets, {utiles[-1][1]} à la fin de "
              "la capture ; vérifier que c'est bien le journal de ce lancement.")
    dates, rangs = [], []
    for n in (n1, n2):
        i = next((i for i, (_, taille) in enumerate(utiles) if taille >= fins[n - 1]), None)
        if i is None:
            erreur(f"la ligne {n} de {journal} n'était pas écrite à la fin de la capture")
        if debut + i == 0:
            erreur(f"la ligne {n} de {journal} était écrite avant le début de la capture")
        dates.append(utiles[i][0])
        rangs.append(i)
        texte_ligne = texte[fins[n - 2] if n > 1 else 0:fins[n - 1]].decode("utf-8", "replace")
        print(f"Ligne {n} de {journal} : {(utiles[i][0] - cap.t0) / 1e9:.3f} s  "
              f"{texte_ligne.strip()[:100]}")
    if rangs[0] == rangs[1]:
        erreur(f"les lignes {n1} et {n2} de {journal} ont été écrites entre deux relevés de taille "
               "(20 ms) ou d'un seul bloc : fenêtre impossible à mesurer, prendre des lignes plus "
               "éloignées.")
    return dates


# --- sorties --------------------------------------------------------------------------------

def bilan(cap, a, b, nb):
    """Temps écoulé, CPU et états du thread principal entre a et b."""
    print(f"Durée {(b - a) / 1e6:.0f} ms, {nb} échantillons = {nb * cap.ms:.0f} ms de processeur "
          "hors noyau sur le thread principal.")
    perdus = sum(n for t, n in cap.pertes if a <= t <= b)
    if perdus:
        print(f"Attention : {perdus} échantillons perdus.")
    rel = cap.releves(a, b)
    princ = [(t, r[cap.pid]) for t, r in rel if cap.pid in r]
    if len(princ) > 1:
        (t1, d), (t2, f) = princ[0], princ[-1]
        k = 1000 / cap.tics
        print(f"Relevés de /proc de {(t1 - cap.t0) / 1e9:.1f} à {(t2 - cap.t0) / 1e9:.1f} s : "
              f"{(f[1] - d[1]) * k:.0f} ms hors noyau, {(f[2] - d[2]) * k:.0f} ms dans le noyau, "
              f"{max((t2 - t1) / 1e6 - (f[1] - d[1] + f[2] - d[2]) * k, 0):.0f} ms sans tourner.")
    etats = collections.Counter(e[0] for t, e in princ if a <= t <= b)
    if etats:
        noms = {"R": "actif", "S": "en attente", "D": "attente disque"}
        n = sum(etats.values())
        print("États vus à 100 ms : " + ", ".join(
            f"{noms.get(e, e)} {100 * c / n:.0f} %" for e, c in etats.most_common()) + ".")


def threads_actifs(cap, a, b):
    cumul, noms, avant = collections.Counter(), {}, {}
    rel = cap.releves(a, b)
    for i, (_, r) in enumerate(rel):
        for tid, (_, ut, st, nom) in r.items():
            # un thread apparu en cours de route compte depuis zéro
            u0, s0 = avant.get(tid, (ut, st) if i == 0 else (0, 0))
            if ut + st < u0 + s0:  # numéro réutilisé par un autre thread
                u0 = s0 = 0
            cumul[tid] += ut + st - u0 - s0
            avant[tid], noms[tid] = (ut, st), nom
    print("\nThreads les plus actifs (ms de processeur, noyau compris)")
    for tid, c in cumul.most_common(15):
        if c:
            print(f"{c * 1000 / cap.tics:9.0f}  {tid:>8}  {noms[tid]}"
                  + ("  (principal)" if tid == cap.pid else ""))


def resume(cap, modules):
    a, b = cap.t0, cap.fin
    print(f"Capture du processus {cap.pid}" + (" (interrompue, sans fin)" if cap.coupee else ""))
    bilan(cap, a, b, len(cap.ech))
    par_s = collections.Counter(int((t - a) // 10**9) for t in cap.temps_ech)
    etats = collections.defaultdict(collections.Counter)
    noyau, avant = collections.Counter(), None
    for t, r in cap.threads:
        if cap.pid in r:
            e = r[cap.pid]
            s = int((t - a) // 10**9)
            etats[s][e[0]] += 1
            if avant is not None:
                noyau[s] += e[2] - avant
            avant = e[2]
    print("\nThread principal par seconde (ms) : hors noyau, noyau, états vus à 100 ms")
    for s in range(int((b - a) // 10**9) + 1):
        e = " ".join(f"{k}{v}" for k, v in sorted(etats[s].items()))
        u = par_s[s] * cap.ms
        print(f"{s:6d} s {u:6.0f} {noyau[s] * 1000 / cap.tics:6.0f}  {e:<12} "
              + "#" * round(min(u, 1000) / 25))
    threads_actifs(cap, a, b)
    print("\nModules Windows chargés à la fin (base, fonctions de .pdata, fichier)")
    mods, _, _, _, _, elf = modules.relever(len(cap.maps) - 1)
    for m in mods:
        print(f"  {m.base:#14x}  {len(m.pe.funcs):6d}  {m.nom:<32} {m.path}")
    if not mods:
        print("  aucun")
    execs = {p[4] for p in modules.relever(len(cap.maps) - 1)[2]}
    print("\nAutres fichiers avec du code")
    for c, (d, _) in sorted(elf.items(), key=lambda x: x[1]):
        if c in execs:
            print(f"  {d:#14x}  {c}")


class Noeud:
    __slots__ = ("n", "repli", "enfants")

    def __init__(self):
        self.n, self.repli, self.enfants = 0, 0, {}


def marque(nom, n, repli):
    if not repli:
        return nom
    return f"~{nom}" if repli == n else f"~{100 * repli / n:.0f}%~{nom}"


def profil(cap, modules, a, b, profondeur, min_ms):
    i, j = bisect.bisect_left(cap.temps_ech, a), bisect.bisect_right(cap.temps_ech, b)
    print(f"Fenêtre {(a - cap.t0) / 1e9:.3f} à {(b - cap.t0) / 1e9:.3f} s")
    bilan(cap, a, b, j - i)
    threads_actifs(cap, a, b)
    if i == j:
        print("\nAucun échantillon dans la fenêtre : les relevés de /proc ci-dessus disent si le "
              "thread principal attendait ou était dans le noyau.")
        return
    der = Derouleur(cap, modules)
    racine, inclusif, repli_incl = Noeud(), collections.Counter(), collections.Counter()
    propre, par_module = collections.Counter(), collections.Counter()
    fins = collections.Counter()
    for e in range(i, j):
        trames, etiquette = der.derouler(e)
        feuille = trames[0][0]
        propre[feuille] += 1
        par_module[feuille[0] if feuille[1] is None else feuille[0].nom] += 1
        fins[etiquette] += 1
        vus = {}
        for cle, mode in trames:
            vus[cle] = min(vus.get(cle, REPLI), mode)
        for cle, mode in vus.items():
            inclusif[cle] += 1
            repli_incl[cle] += mode
        nd = racine
        nd.n += 1
        chemin = reversed(trames)
        if etiquette:
            nd = nd.enfants.setdefault((etiquette, None), Noeud())
            nd.n += 1
        for cle, mode in chemin:
            nd = nd.enfants.setdefault(cle, Noeud())
            nd.n += 1
            nd.repli += mode

    total = j - i
    st = der.stats
    pas = st["exact"] + st["repli"]
    print(f"\nDéroulement : {st['exact']} trames exactes, {st['repli']} par repli"
          + (f" ({100 * st['repli'] / pas:.1f} %)" if pas else "")
          + (f", dont {st['sans call']} où l'adresse attendue ne suivait pas un call"
             if st["sans call"] else "") + ".")
    for et, n in fins.most_common():
        print(f"  {n:7d} piles  {et or '[complète]'}")

    def ligne(nd, retrait, niveau):
        for cle, x in sorted(nd.enfants.items(), key=lambda kv: -kv[1].n):
            if x.n * cap.ms < min_ms or niveau >= profondeur:
                break
            noms, y, niv = [marque(der.nommer(cle), x.n, x.repli)], x, niveau + 1
            while len(y.enfants) == 1 and niv < profondeur:
                (c, z), = y.enfants.items()
                if z.n != y.n:
                    break
                noms.append(marque(der.nommer(c), z.n, z.repli))
                y, niv = z, niv + 1
            print(f"{x.n * cap.ms:8.0f} {100 * x.n / total:5.1f}%  {'  ' * retrait}"
                  + " > ".join(noms))
            ligne(y, retrait + 1, niv)

    print(f"\nArbre des appels (ms, inclusif ; au moins {min_ms:g} ms, {profondeur} niveaux ; "
          "« a > b » : appel unique)")
    limite = sys.getrecursionlimit()
    sys.setrecursionlimit(max(limite, 2000))
    ligne(racine, 0, 0)

    print("\n40 fonctions en temps inclusif (ms, %)")
    for cle, n in inclusif.most_common(40):
        print(f"{n * cap.ms:8.0f} {100 * n / total:5.1f}%  "
              f"{marque(der.nommer(cle), n, repli_incl[cle])}")
    print("\n40 fonctions en temps propre (ms, %)")
    for cle, n in propre.most_common(40):
        print(f"{n * cap.ms:8.0f} {100 * n / total:5.1f}%  {der.nommer(cle)}")
    print("\nTemps propre par module (ms, %)")
    for m, n in par_module.most_common():
        print(f"{n * cap.ms:8.0f} {100 * n / total:5.1f}%  {m}")


def main():
    p = argparse.ArgumentParser(description="Lit une capture de profil_linux.")
    p.add_argument("capture")
    p.add_argument("--logs", help="dossier Logs copié après la capture")
    p.add_argument("--exe", help="fichier à lire pour l'exe du jeu, à la place de celui de la "
                                 "capture (même nom de fichier)")
    p.add_argument("--de", type=float, metavar="S", help="début, en s depuis celui de la capture")
    p.add_argument("--a", type=float, metavar="S", help="fin")
    p.add_argument("--lignes", type=int, nargs=2, metavar=("N1", "N2"))
    p.add_argument("--journal", default="Modding.log")
    p.add_argument("--profondeur", type=int, default=60)
    p.add_argument("--min-ms", type=float, default=20)
    o = p.parse_args()
    if o.lignes and (o.de is not None or o.a is not None):
        p.error("--lignes et --de/--a s'excluent")
    cap = Capture(o.capture)
    modules = Modules(cap, o.exe)
    if o.lignes:
        a, b = dater_lignes(cap, o.logs, o.journal, *o.lignes)
        profil(cap, modules, a, b, o.profondeur, o.min_ms)
    elif o.de is not None or o.a is not None:
        a = cap.t0 + int((o.de or 0) * 1e9)
        b = cap.fin if o.a is None else cap.t0 + int(o.a * 1e9)
        if b <= a:
            p.error("fenêtre vide")
        profil(cap, modules, a, b, o.profondeur, o.min_ms)
    else:
        resume(cap, modules)
    if o.exe and modules.lus and not modules.exe_utilise:
        modules.avis.append("--exe n'a servi à rien : aucun module de ce nom dans la capture.")
    for avis in modules.avis:
        print("Attention : " + avis)


if __name__ == "__main__":
    try:
        main()
    except BrokenPipeError:
        sys.stderr.close()
