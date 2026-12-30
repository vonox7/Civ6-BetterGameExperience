#!/usr/bin/env python3
"""Signe une release en brouillon depuis Linux : l'équivalent de signer.ps1 (release/README.md, « Depuis Linux »).

    python release/signer_linux.py v0.18.0
    python release/signer_linux.py --dossier /chemin/vers/copie     (essai local : ne touche pas à GitHub)

SimplySign Desktop doit être ouvert et connecté : le script ne demande ni mot de passe ni code. Différence avec
signer.ps1 : la clé ed25519 du manifeste n'est pas lue ici. Une fois les fichiers signés renvoyés dans le
brouillon, le workflow manifeste.yml refait et signe le manifeste sur GitHub, où la clé est un secret.
Relancer le script sur un brouillon à moitié fait reprend où il en était. Ne publie jamais rien.
"""

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile
from datetime import datetime, timezone
from pathlib import Path

import authenticode
import coffre

RELEASE = Path(__file__).resolve().parent
DLLS = ("BGD_GameCore_XP2.dll", "winmm.dll")
SUFFIXE = " (à signer)"
WORKFLOW = "manifeste.yml"
MODULE = "/usr/lib/libSimplySignPKCS.so"
FOURNISSEUR = "/usr/lib/ossl-modules/pkcs11prov.so"  # paquet libp11
AUTORITE = "/usr/lib/procertum-simplysign-desktop/CACerts/ccsca2021.der"
RACINES = "/etc/ssl/certs/ca-certificates.crt"


def arret(message):
    sys.exit(f"Arrêt : {message}")


def lancer(*commande, sortie=False):
    r = subprocess.run([str(c) for c in commande], text=True, stdout=subprocess.PIPE if sortie else None)
    if r.returncode:
        arret(f"échec de « {' '.join(str(c) for c in commande[:4])} … »")
    return r.stdout


def gh_json(*commande):
    return json.loads(lancer("gh", *commande, sortie=True))


def verifier(fichier, args):
    """Signature valide et horodatée, jusqu'à une autorité connue du système."""
    r = subprocess.run(["osslsigncode", "verify", "-CAfile", args.racines, "-TSA-CAfile", args.racines, "-in", str(fichier)],
                       text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode == 0, r.stdout


def signer(fichier, args, dossier, depot):
    if authenticode.signe(fichier.read_bytes()):
        valide, detail = verifier(fichier, args)
        if not valide:
            arret(f"{fichier.name} porte déjà une signature, mais elle n'est pas valide :\n{detail}")
        print(f"Déjà signé : {fichier.name}")
        return
    avant = authenticode.empreinte(fichier.read_bytes())
    signe = dossier / f"{fichier.name}.signe"
    commande = ["osslsigncode", "sign", "-provider", args.fournisseur, "-pkcs11module", args.module, "-certs", str(dossier / "certificat.pem"), "-key", args.cle,
                "-ac", str(dossier / "autorite.pem"), "-h", "sha256", "-ts", args.horodatage,
                "-n", "BetterGameExperience", "-i", f"https://github.com/{depot}", "-in", str(fichier), "-out", str(signe)]
    # Le serveur d'horodatage refuse parfois une requête : quelques essais avant d'abandonner.
    for essai in range(1, 5):
        signe.unlink(missing_ok=True)  # osslsigncode n'écrase pas sa sortie
        if subprocess.run(commande).returncode == 0:
            break
        if essai == 4:
            arret(f"{fichier.name} n'a pas pu être signé. SimplySign Desktop est-il connecté ?")
        print(f"Nouvel essai dans {5 * essai} s...")
        time.sleep(5 * essai)
    valide, detail = verifier(signe, args)
    if not valide:
        arret(f"signature invalide après coup : {fichier.name}\n{detail}")
    if authenticode.empreinte(signe.read_bytes()) != avant:
        arret(f"{fichier.name} a changé au-delà de sa signature")
    shutil.copyfile(signe, fichier)
    print(f"Signé : {fichier.name}")


def choisir_certificat(args):
    """Le certificat (PEM) et l'URI de sa clé : le seul certificat de signature de code valide du coffre."""
    from cryptography import x509
    from cryptography.hazmat.primitives.serialization import Encoding
    try:
        contenu = [(x509.load_der_x509_certificate(der), cle) for der, cle in coffre.certificats(args.module)]
    except coffre.Erreur as e:
        arret(f"coffre illisible ({e}). SimplySign Desktop est-il connecté ?")
    if args.certificat:
        voulu = x509.load_pem_x509_certificate(args.certificat.read_bytes())
        contenu = [(c, cle) for c, cle in contenu if c == voulu]
    else:
        contenu = [(c, cle) for c, cle in contenu if authenticode.signe_du_code(c)]
    if len(contenu) != 1:
        arret(f"{len(contenu)} certificat de signature de code dans le coffre, il en faut un. SimplySign Desktop est-il connecté ? "
              "S'il y en a plusieurs, choisir avec --certificat")
    certificat, cle = contenu[0]
    if certificat.not_valid_after_utc <= datetime.now(timezone.utc):
        arret(f"le certificat a expiré le {certificat.not_valid_after_utc:%Y-%m-%d}")
    return certificat.public_bytes(Encoding.PEM), args.cle or "pkcs11:id=" + "".join(f"%{o:02x}" for o in cle) + ";type=private"


def installeur_precedent(installeur, tag, args, dossier):
    """Hash stable (updater/README.md) : un installeur identique, hors signature, à celui de la dernière release
    publiée reprend sa copie signée octet pour octet, avec sa réputation auprès des antivirus."""
    publiees = gh_json("release", "list", "--repo", args.depot, "--exclude-drafts", "--limit", "10", "--json", "tagName")
    precedent = next((r["tagName"] for r in publiees if r["tagName"] != tag), None)
    if precedent is None:
        return None
    ancien = dossier / "precedent"
    ancien.mkdir()
    lancer("gh", "release", "download", precedent, "--repo", args.depot, "--dir", ancien, "--pattern", "BetterGameExperience_V*.exe")
    exe = next(ancien.glob("*.exe"))
    if not verifier(exe, args)[0]:
        print(f"L'installeur de {precedent} n'a pas de signature valide : installeur signé à neuf.")
    elif authenticode.empreinte(exe.read_bytes()) != authenticode.empreinte(installeur.read_bytes()):
        print(f"Installeur changé depuis {precedent} : signé à neuf.")
    else:
        shutil.copyfile(exe, installeur)
        print(f"Installeur identique à celui de {precedent} : sa copie signée est reprise (même hash).")
    return authenticode.signataire(exe.read_bytes())


def signer_dossier(dist, args, dossier, tag=None):
    """Signe les DLL et l'installeur de `dist`, refait le zip. Renvoie les fichiers à renvoyer."""
    dlls = [dist / n for n in DLLS]
    zips = list(dist.glob("BetterGameExperience_V*_Windows.zip"))
    if len(zips) != 1:
        arret(f"il faut exactement un BetterGameExperience_V*_Windows.zip dans {dist}")
    archive = zips[0]
    seul = dist / archive.name.replace("_Windows.zip", ".exe")
    for f in [*dlls, seul, dist / "manifest.json", dist / "manifest.json.sig"]:
        if not f.is_file():
            arret(f"fichier absent : {f}")
    problemes = authenticode.controle(dist / "manifest.json")
    if problemes:
        arret("rien n'est signé : " + " ; ".join(problemes))
    with zipfile.ZipFile(archive) as z:
        if z.namelist() != [seul.name]:
            arret(f"{archive.name} doit contenir {seul.name} et rien d'autre")
        dans_zip = z.read(seul.name)
    if authenticode.empreinte(dans_zip) != authenticode.empreinte(seul.read_bytes()):
        arret(f"{seul.name} diffère de celui du zip : rien n'est signé")

    ancien = installeur_precedent(seul, tag, args, dossier) if tag else None
    for f in [*dlls, seul]:
        signer(f, args, dossier, args.depot)
    certificats = {authenticode.signataire(f.read_bytes()) for f in [*dlls, seul]}
    if None in certificats:
        arret("certificat de signature illisible dans un des fichiers")
    for c in certificats:
        print(f"Certificat : {c.subject.rfc4514_string()} (expire le {c.not_valid_after_utc:%Y-%m-%d})")
    if ancien is not None and certificats != {ancien}:
        print("Attention : ce n'est pas le certificat de la release précédente. Normal après un renouvellement seulement.")

    neuf = dossier / archive.name
    with zipfile.ZipFile(neuf, "w", zipfile.ZIP_DEFLATED) as z:
        z.write(seul, seul.name)
    shutil.copyfile(neuf, archive)
    return [*dlls, seul, archive]


def refaire_manifeste(tag, args):
    """Lance manifeste.yml et attend sa fin."""
    def executions():
        return {r["databaseId"] for r in gh_json("run", "list", "--repo", args.depot, "--workflow", WORKFLOW, "--limit", "20",
                                                 "--json", "databaseId")}
    avant = executions()
    lancer("gh", "workflow", "run", WORKFLOW, "--repo", args.depot, "-f", f"tag={tag}")
    for _ in range(30):
        time.sleep(2)
        nouvelles = executions() - avant
        if nouvelles:
            lancer("gh", "run", "watch", max(nouvelles), "--repo", args.depot, "--exit-status")
            return
    arret(f"le workflow {WORKFLOW} n'a pas démarré ; relancer ce script reprendra là")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("tag", nargs="?")
    p.add_argument("--dossier", type=Path, help="signe un dossier local, sans GitHub ; son manifeste n'est pas refait")
    p.add_argument("--module", default=MODULE, help="module PKCS#11 de SimplySign Desktop")
    p.add_argument("--fournisseur", default=FOURNISSEUR, help="fournisseur OpenSSL PKCS#11 (libp11)")
    p.add_argument("--certificat", type=Path, help="certificat de signature (PEM), si le coffre en a plusieurs ; sinon il y est lu")
    p.add_argument("--cle", help="URI PKCS#11 de la clé ; par défaut, celle du certificat")
    p.add_argument("--autorite", default=AUTORITE, help="certificat de l'autorité intermédiaire (DER ou PEM)")
    p.add_argument("--racines", default=RACINES, help="autorités racines du système (PEM)")
    p.add_argument("--horodatage", default="http://time.certum.pl")
    args = p.parse_args()
    if bool(args.tag) == bool(args.dossier):
        p.error("donner un tag, ou --dossier")

    # Tout ce qui manque, avant de toucher à quoi que ce soit.
    manque = [c for c in ("osslsigncode", "gh") if not shutil.which(c)]
    manque += [f for f in (args.module, args.fournisseur, args.autorite, args.racines) if not Path(f).is_file()]
    if manque:
        arret("manquant : " + ", ".join(manque) + " (release/README.md, « Depuis Linux »)")
    from cryptography import x509
    from cryptography.hazmat.primitives.serialization import Encoding
    octets = Path(args.autorite).read_bytes()
    autorite = x509.load_pem_x509_certificate(octets) if octets.startswith(b"-----") else x509.load_der_x509_certificate(octets)
    args.depot = json.loads(subprocess.run(["gh", "repo", "view", "--json", "nameWithOwner"], cwd=RELEASE, check=True,
                                           stdout=subprocess.PIPE).stdout)["nameWithOwner"]

    with tempfile.TemporaryDirectory(prefix="bge_signature_") as t:
        dossier = Path(t)
        (dossier / "autorite.pem").write_bytes(autorite.public_bytes(Encoding.PEM))
        certificat, args.cle = choisir_certificat(args)
        (dossier / "certificat.pem").write_bytes(certificat)
        if args.dossier:
            signer_dossier(args.dossier.resolve(), args, dossier)
            print(f"Dossier signé : {args.dossier}. Son manifeste est à refaire.")
            return
        infos = gh_json("release", "view", args.tag, "--repo", args.depot, "--json", "isDraft,name")
        # Une release publiée est déjà chez les joueurs : changer ses fichiers changerait leurs SHA-256.
        if not infos["isDraft"]:
            arret(f"{args.tag} est déjà publiée : on ne signe qu'un brouillon")
        dist = dossier / "dist"
        lancer("gh", "release", "download", args.tag, "--repo", args.depot, "--dir", dist)
        lancer("gh", "release", "upload", args.tag, "--repo", args.depot, "--clobber", *signer_dossier(dist, args, dossier, args.tag))
        refaire_manifeste(args.tag, args)

        # Ce que les joueurs recevront : relu depuis le brouillon, pas depuis nos copies.
        relu = dossier / "relu"
        lancer("gh", "release", "download", args.tag, "--repo", args.depot, "--dir", relu)
        lancer(sys.executable, RELEASE / "manifest.py", "verify", relu / "manifest.json")
        for nom in DLLS:
            if not verifier(relu / nom, args)[0]:
                arret(f"{nom} n'est pas signé dans le brouillon")
        if infos["name"].endswith(SUFFIXE):
            lancer("gh", "release", "edit", args.tag, "--repo", args.depot, "--title", infos["name"].removesuffix(SUFFIXE))
    print(f"Brouillon {args.tag} signé. Il reste à le relire et le publier sur GitHub.")


if __name__ == "__main__":
    main()
