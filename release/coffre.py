"""Lit le certificat de signature de code d'un module PKCS#11 (SimplySign Desktop), pour signer_linux.py.

osslsigncode 2.17 et le fournisseur de libp11 0.4.21 trouvent la clé de ce module, mais pas son certificat :
« Unable to enumerate certificates », puis un plantage (essayé le 2026-12-30). Il est donc lu ici et donné
dans un fichier. Lecture seule : ni connexion, ni code, ni signature.
"""

import ctypes as C

UL = C.c_ulong
CKF_SERIAL_SESSION, CKO_CERTIFICATE = 4, 1
CKA_CLASS, CKA_VALUE, CKA_ID = 0, 0x11, 0x102
# Rang des fonctions dans CK_FUNCTION_LIST (PKCS#11 2.x), après sa version.
FONCTIONS = {"Initialize": 0, "Finalize": 1, "GetSlotList": 4, "OpenSession": 12, "CloseSession": 13,
             "GetAttributeValue": 24, "FindObjectsInit": 26, "FindObjects": 27, "FindObjectsFinal": 28}


class Erreur(Exception):
    pass


class _Attribut(C.Structure):
    _fields_ = [("type", UL), ("valeur", C.c_void_p), ("taille", UL)]


class _Liste(C.Structure):
    _fields_ = [("version", C.c_ubyte * 2), ("fonctions", C.c_void_p * 68)]


def certificats(module):
    """[(certificat DER, identifiant de la clé)] de tous les emplacements du module."""
    lib = C.CDLL(module)
    lib.C_GetFunctionList.restype = UL
    liste = C.POINTER(_Liste)()
    if lib.C_GetFunctionList(C.byref(liste)):
        raise Erreur("module PKCS#11 illisible")

    def appel(nom, *args):
        r = C.cast(liste.contents.fonctions[FONCTIONS[nom]], C.CFUNCTYPE(UL, *[type(a) for a in args]))(*args)
        if r:
            raise Erreur(f"C_{nom} : erreur {r:#x}")

    def ptr(objet):
        return C.cast(C.pointer(objet), C.c_void_p)

    def attribut(session, objet, type_):
        a = _Attribut(type_, None, 0)
        appel("GetAttributeValue", session, objet, ptr(a), UL(1))
        tampon = C.create_string_buffer(a.taille)
        a.valeur = C.cast(tampon, C.c_void_p)
        appel("GetAttributeValue", session, objet, ptr(a), UL(1))
        return tampon.raw[:a.taille]

    trouves = []
    appel("Initialize", C.c_void_p())
    try:
        nombre = UL(0)
        appel("GetSlotList", C.c_ubyte(1), C.c_void_p(), ptr(nombre))
        emplacements = (UL * max(nombre.value, 1))()
        appel("GetSlotList", C.c_ubyte(1), ptr(emplacements), ptr(nombre))
        for emplacement in emplacements[:nombre.value]:
            session = UL(0)
            appel("OpenSession", UL(emplacement), UL(CKF_SERIAL_SESSION), C.c_void_p(), C.c_void_p(), ptr(session))
            classe = UL(CKO_CERTIFICATE)
            filtre = _Attribut(CKA_CLASS, ptr(classe), C.sizeof(classe))
            appel("FindObjectsInit", session, ptr(filtre), UL(1))
            objets, nombre_objets = (UL * 64)(), UL(0)
            appel("FindObjects", session, ptr(objets), UL(64), ptr(nombre_objets))
            appel("FindObjectsFinal", session)
            for objet in objets[:nombre_objets.value]:
                trouves.append((attribut(session, UL(objet), CKA_VALUE), attribut(session, UL(objet), CKA_ID)))
            appel("CloseSession", session)
    finally:
        appel("Finalize", C.c_void_p())
    return trouves
