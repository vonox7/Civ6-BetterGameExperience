"""Test de la signature depuis Linux, sans coffre ni réseau : faux `osslsigncode` et faux `gh` sur le PATH.

    python release/test_signature.py
"""

import base64
import hashlib
import json
import os
import struct
import subprocess
import sys
import tempfile
import zipfile
from datetime import datetime, timedelta, timezone
from pathlib import Path

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import pkcs7
from cryptography.x509.oid import ExtendedKeyUsageOID, NameOID

import authenticode

ICI = Path(__file__).resolve().parent


def pe(corps):
    d = bytearray(0x200)
    d[:2] = b"MZ"
    struct.pack_into("<I", d, 0x3C, 0x80)
    d[0x80:0x84] = b"PE\0\0"
    struct.pack_into("<H", d, 0x80 + 24, 0x20B)
    d += corps
    struct.pack_into("<I", d, 0x80 + 24 + 64, authenticode._checksum(d, 0x80 + 24 + 64))
    return bytes(d)


FAUX_SIGNEUR = '''#!{python}
import struct, sys
a = sys.argv
def arg(n): return a[a.index(n) + 1]
d = open(arg("-in"), "rb").read()
if a[1] == "verify":
    sys.exit(0 if struct.unpack_from("<I", d, 0x80 + 24 + 112 + 36)[0] else 1)
sig = open({sig!r}, "rb").read()
d = bytearray(d + b"\\0" * (-len(d) % 8))
t = struct.pack("<IHH", len(sig) + 8, 0x200, 2) + sig
t += b"\\0" * (-len(t) % 8)
struct.pack_into("<II", d, 0x80 + 24 + 112 + 32, len(d), len(t))
struct.pack_into("<I", d, 0x80 + 24 + 64, 12345)
open(arg("-out"), "xb").write(d + t)
'''


def main():
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        cle = ec.generate_private_key(ec.SECP256R1())
        nom = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "essai")])
        debut = datetime.now(timezone.utc)
        cert = (x509.CertificateBuilder().subject_name(nom).issuer_name(nom).public_key(cle.public_key()).serial_number(1)
                .not_valid_before(debut).not_valid_after(debut + timedelta(days=1))
                .add_extension(x509.ExtendedKeyUsage([ExtendedKeyUsageOID.CODE_SIGNING]), False).sign(cle, hashes.SHA256()))
        (t / "sig").write_bytes(pkcs7.serialize_certificates([cert], serialization.Encoding.DER))
        (t / "cert.der").write_bytes(cert.public_bytes(serialization.Encoding.DER))
        (t / "ca.pem").write_bytes(cert.public_bytes(serialization.Encoding.PEM))
        bin_ = t / "bin"
        bin_.mkdir()
        (bin_ / "osslsigncode").write_text(FAUX_SIGNEUR.format(python=sys.executable, sig=str(t / "sig")))
        (bin_ / "gh").write_text('#!/bin/sh\necho \'{"nameWithOwner": "essai/essai"}\'\n')
        for f in bin_.iterdir():
            f.chmod(0o755)

        dist = t / "dist"
        dist.mkdir()
        # Tailles de tous les restes modulo 8 : le bourrage de la signature doit être retiré.
        dlls = {"BGD_GameCore_XP2.dll": pe(b"a" * 1001), "winmm.dll": pe(b"b" * 1024)}
        for n, d in dlls.items():
            (dist / n).write_bytes(d)
        exe = "BetterGameExperience_V9.9.9.exe"
        (dist / exe).write_bytes(pe(b"c" * 77))
        with zipfile.ZipFile(dist / "BetterGameExperience_V9.9.9_Windows.zip", "w") as z:
            z.write(dist / exe, exe)
        ed = Ed25519PrivateKey.generate()
        publique = t / "public.txt"
        publique.write_text(base64.b64encode(ed.public_key().public_bytes_raw()).decode())
        manifeste = dist / "manifest.json"
        manifeste.write_text(json.dumps({"files": [
            {"name": n, "size": len(d), "sha256": hashlib.sha256(d).hexdigest()} for n, d in dlls.items()]}))
        (dist / "manifest.json.sig").write_text(base64.b64encode(ed.sign(manifeste.read_bytes())).decode())

        # signer_linux.py avec la clé publique d'essai.
        lanceur = ("import sys; from pathlib import Path; sys.path.insert(0, sys.argv.pop(1)); import authenticode, coffre, signer_linux; "
                   "f = authenticode.controle; cle = Path(sys.argv.pop(1)); "
                   "authenticode.controle = lambda m: f(m, cle); der = Path(sys.argv.pop(1)).read_bytes(); "
                   "coffre.certificats = lambda module: [(der, b'id')]; signer_linux.main()")

        def lancer():
            return subprocess.run([sys.executable, "-c", lanceur, str(ICI), str(publique), str(t / "cert.der"), "--dossier", str(dist), "--module",
                                   str(t / "sig"), "--fournisseur", str(t / "sig"), "--autorite", str(t / "ca.pem"), "--racines", str(t / "ca.pem")],
                                  env={**os.environ, "PATH": f"{bin_}:{os.environ['PATH']}"}, text=True, capture_output=True)

        r = lancer()
        assert r.returncode == 0, r.stdout + r.stderr
        for n, d in dlls.items():
            s = (dist / n).read_bytes()
            assert authenticode.signe(s) and authenticode.empreinte(s) == authenticode.empreinte(d), n
            assert authenticode.signataire(s) == cert, n
        with zipfile.ZipFile(dist / "BetterGameExperience_V9.9.9_Windows.zip") as z:
            assert z.namelist() == [exe] and z.read(exe) == (dist / exe).read_bytes()
        # Le manifeste d'avant la signature reconnaît encore les DLL : c'est ce que contrôle manifeste.yml.
        assert authenticode.controle(manifeste, publique) == []

        signees = {f.name: f.read_bytes() for f in dist.iterdir() if f.suffix != ".zip"}
        r = lancer()
        assert r.returncode == 0 and r.stdout.count("Déjà signé") == 3, r.stdout + r.stderr
        assert all((dist / n).read_bytes() == d for n, d in signees.items()), "relancé, le script ne re-signe rien"

        # Une DLL changée, signature intacte : refusée, rien n'est touché.
        d = bytearray(signees["winmm.dll"])
        d[0x300] ^= 1
        (dist / "winmm.dll").write_bytes(d)
        assert len(authenticode.controle(manifeste, publique)) == 1
        r = lancer()
        assert r.returncode != 0 and "rien n'est signé" in r.stderr, r.stdout + r.stderr

        # Un manifeste changé : sa signature ne vaut plus rien.
        (dist / "winmm.dll").write_bytes(signees["winmm.dll"])
        manifeste.write_text(manifeste.read_text() + " ")
        assert authenticode.controle(manifeste, publique) != []
    print("Signature depuis Linux : tests réussis.")


if __name__ == "__main__":
    main()
