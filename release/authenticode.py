"""Signature Authenticode d'un exe ou d'une DLL, lue sans outil Windows (voir release/README.md).

    python release/authenticode.py controle dist/manifest.json
        Le manifeste est signé par la CI, et chaque DLL à côté de lui est celle qu'il liste, telle quelle ou
        avec une signature Authenticode ajoutée, sans autre différence. À passer avant de refaire le manifeste :
        on ne re-signe pas des fichiers qui ne viennent pas du workflow.
    python release/authenticode.py empreinte fichier.exe
        SHA-256 hors signature : le même pour un fichier non signé et pour sa copie signée.

Ne valide pas la signature elle-même (chaîne de certificats, horodatage) : c'est `osslsigncode verify` ou
Windows qui le fait.
"""

import base64
import hashlib
import json
import struct
import sys
from pathlib import Path

PUBLIC_KEY = Path(__file__).resolve().parent / "public_key.txt"


class PasUnPe(Exception):
    pass


def _entete(data):
    """Positions du champ CheckSum et de l'entrée « Security », début et taille de la table des certificats."""
    if len(data) < 0x40 or data[:2] != b"MZ":
        raise PasUnPe("pas un exe PE")
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe:pe + 4] != b"PE\0\0":
        raise PasUnPe("pas un exe PE")
    opt = pe + 24
    repertoire = opt + (112 if struct.unpack_from("<H", data, opt)[0] == 0x20B else 96)
    securite = repertoire + 4 * 8
    debut, taille = struct.unpack_from("<II", data, securite)
    if taille and debut + taille != len(data):
        raise PasUnPe("la table des certificats n'est pas en fin de fichier")
    return opt + 64, securite, debut, taille


def signe(data):
    return _entete(data)[3] > 0


def empreinte(data):
    """SHA-256 du fichier sans CheckSum, entrée « Security » ni table des certificats, complété de zéros à
    8 octets : le même calcul que Get-EmpreinteHorsSignature (signer.ps1)."""
    checksum, securite, debut, taille = _entete(data)
    fin = debut if taille else len(data)
    h = hashlib.sha256()
    h.update(data[:checksum])
    h.update(data[checksum + 4:securite])
    h.update(data[securite + 8:fin])
    if not taille:
        h.update(b"\0" * (-fin % 8))
    return h.hexdigest()


def _checksum(data, position):
    """CheckSum d'un PE (CheckSumMappedFile), le champ lui-même compté pour zéro."""
    d = bytes(data[:position]) + b"\0" * 4 + bytes(data[position + 4:]) + b"\0" * (len(data) % 2)
    s = sum(struct.unpack(f"<{len(d) // 2}H", d))
    while s >> 16:
        s = (s & 0xFFFF) + (s >> 16)
    return s + len(data)


def est_copie_signee(data, taille, sha256):
    """Vrai si `data` est, signature retirée, le fichier de cette taille et de ce SHA-256. Signer change trois
    choses : le bourrage de fin, l'entrée « Security » et le CheckSum. Ce dernier valait 0 ou la vraie somme."""
    checksum, securite, debut, certificats = _entete(data)
    if not certificats or not 0 <= debut - taille < 8 or any(data[taille:debut]):
        return False
    nu = bytearray(data[:taille])
    nu[securite:securite + 8] = b"\0" * 8
    for valeur in (0, _checksum(nu, checksum)):
        struct.pack_into("<I", nu, checksum, valeur)
        if hashlib.sha256(nu).hexdigest() == sha256:
            return True
    return False


def signe_du_code(certificat):
    """Vrai pour un certificat de signature de code qui n'est pas celui d'une autorité."""
    from cryptography import x509
    from cryptography.x509.oid import ExtendedKeyUsageOID

    try:
        if certificat.extensions.get_extension_for_class(x509.BasicConstraints).value.ca:
            return False
    except x509.ExtensionNotFound:
        pass
    try:
        return ExtendedKeyUsageOID.CODE_SIGNING in certificat.extensions.get_extension_for_class(x509.ExtendedKeyUsage).value
    except x509.ExtensionNotFound:
        return False


def signataire(data):
    """Le certificat de signature de code porté par le fichier (ni autorité, ni horodatage), ou None."""
    from cryptography.hazmat.primitives.serialization import pkcs7

    _, _, debut, taille = _entete(data)
    if not taille:
        return None
    longueur = struct.unpack_from("<I", data, debut)[0]
    der = data[debut + 8:debut + longueur]
    # Sans les zéros de bourrage qui suivent : longueur DER sur n octets (toujours plus de 127 octets ici).
    n = der[1] & 0x7F
    der = der[:2 + n + int.from_bytes(der[2:2 + n], "big")]
    trouves = [c for c in pkcs7.load_der_pkcs7_certificates(der) if signe_du_code(c)]
    return trouves[0] if len(trouves) == 1 else None


def controle(manifeste, public_key=PUBLIC_KEY):
    """Liste des problèmes (vide si tout va bien)."""
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

    manifeste = Path(manifeste)
    octets = manifeste.read_bytes()
    cle = Ed25519PublicKey.from_public_bytes(base64.b64decode(Path(public_key).read_text().strip()))
    try:
        cle.verify(base64.b64decode(Path(f"{manifeste}.sig").read_text().strip()), octets)
    except InvalidSignature:
        return ["la signature du manifeste n'est pas valide"]
    problemes = []
    for f in json.loads(octets)["files"]:
        data = (manifeste.parent / f["name"]).read_bytes()
        if hashlib.sha256(data).hexdigest() == f["sha256"]:
            continue
        if not est_copie_signee(data, f["size"], f["sha256"]):
            problemes.append(f"{f['name']} n'est pas le fichier du manifeste, même signature retirée")
    return problemes


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("controle", "empreinte"):
        sys.exit(__doc__)
    if sys.argv[1] == "empreinte":
        print(empreinte(Path(sys.argv[2]).read_bytes()))
        return
    problemes = controle(sys.argv[2])
    if problemes:
        sys.exit("\n".join(problemes))
    print("Les DLL sont celles du manifeste, à leur signature Authenticode près.")


if __name__ == "__main__":
    main()
