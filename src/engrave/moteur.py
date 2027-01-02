"""Le moteur Rust, appelé par `geometry` et `iso`.

`tau_moteur.dll` refait en Rust les calculs lourds : hachurage, chaînage,
règle non nulle, écriture ISO. Elle rend **exactement** ce que rend le
Python, au bit près — `outils/comparer_moteur.py` le vérifie. Voir
`reference/rust.md`.

Chaque fonction d'ici rend `None` quand le moteur manque ou refuse le cas
(une coordonnée qui n'est pas un nombre, un remplissage démesuré) :
l'appelant fait alors le calcul lui-même, en Python.

`TAUDRIVE_MOTEUR=python` écarte le moteur Rust.
"""
from __future__ import annotations

import ctypes
import math
import os
import pathlib
import sys
from array import array
from itertools import chain

#: version des signatures : celle d'`INTERFACE` dans `rust/moteur`
INTERFACE = 5

FAIT, INCHANGE = 0, 1

NOM = 'tau_moteur.dll'

#: Nombre de points dès lequel charger numpy se rembourse — voir `_plat`.
NUMPY_DES = 500_000


class _Entree(ctypes.Structure):
    _fields_ = [('points', ctypes.c_void_p), ('longueurs', ctypes.c_void_p),
                ('nombre', ctypes.c_size_t)]


class _Rendu(ctypes.Structure):
    _fields_ = [('points', ctypes.c_void_p), ('n_valeurs', ctypes.c_size_t),
                ('longueurs', ctypes.c_void_p), ('nombre', ctypes.c_size_t),
                ('texte', ctypes.c_void_p), ('n_octets', ctypes.c_size_t)]


def _emplacements() -> list[pathlib.Path]:
    """À côté de ce module dans l'application empaquetée ; là où Cargo la
    dépose dans le dépôt."""
    ici = pathlib.Path(__file__).resolve()
    lieux = [ici.with_name(NOM)]
    if len(ici.parents) > 2:
        lieux.append(ici.parents[2] / 'build' / 'rust' / 'release' / NOM)
    return lieux


def _charge():
    """La bibliothèque, et pourquoi elle manque le cas échéant."""
    if os.environ.get('TAUDRIVE_MOTEUR', '').strip().lower() == 'python':
        return None, 'écarté par TAUDRIVE_MOTEUR'
    chemin = next((c for c in _emplacements() if c.is_file()), None)
    if chemin is None:
        return None, f'{NOM} absente'
    try:
        dll = ctypes.CDLL(str(chemin))
        dll.tau_interface.restype = ctypes.c_uint32
        if dll.tau_interface() != INTERFACE:
            return None, f'{NOM} : une autre version'
        entree, rendu = ctypes.POINTER(_Entree), ctypes.POINTER(_Rendu)
        for nom, args in (
                ('tau_hachures', (entree, ctypes.c_double, ctypes.c_void_p,
                                  ctypes.c_int32, rendu)),
                ('tau_chaine', (entree, ctypes.c_double, rendu)),
                ('tau_non_nul', (entree, rendu)),
                ('tau_decale', (entree, ctypes.c_double, ctypes.c_void_p,
                                ctypes.c_size_t, rendu)),
                ('tau_normalise', (entree, ctypes.c_size_t,
                                   ctypes.c_double, rendu)),
                ('tau_ordre', (entree, ctypes.c_char_p, ctypes.c_double,
                               ctypes.c_double, ctypes.c_uint64, rendu)),
                ('tau_mesures', (entree, ctypes.c_double, rendu)),
                ('tau_iso', (entree, ctypes.c_char_p, ctypes.c_size_t,
                             rendu))):
            f = getattr(dll, nom)
            f.argtypes, f.restype = args, ctypes.c_int32
        dll.tau_libere.argtypes, dll.tau_libere.restype = (rendu,), None
    except (OSError, AttributeError) as exc:
        from . import avale
        avale.avale('moteur Rust', exc)
        return None, f'{NOM} illisible'
    return dll, ''


_DLL, _MANQUE = _charge()


def etat() -> str:
    """Le moteur en service, en clair."""
    return 'Rust' if _DLL is not None else f'Python ({_MANQUE})'


def disponible() -> bool:
    return _DLL is not None


def _plat(polylines) -> tuple | None:
    """Les polylignes à plat : coordonnées alternées, et longueurs.

    Cette mise à plat coûtait plus que bien des calculs qu'elle sert ;
    `numpy.fromiter`, qui connaît la taille d'avance, la fait deux fois plus
    vite qu'un `array`. Mais charger numpy prend un dixième de seconde, et
    le démarrage s'en passe : il faut qu'il soit déjà là, ou que ça vaille
    la peine.
    """
    longueurs = array('Q', map(len, polylines))
    suite = chain.from_iterable(chain.from_iterable(polylines))
    if 'numpy' not in sys.modules and sum(longueurs) < NUMPY_DES:
        points = array('d', suite)
        return ((points, longueurs) if len(points) == 2 * sum(longueurs)
                else None)
    import numpy as np
    try:
        points = np.fromiter(suite, np.float64, count=2 * sum(longueurs))
    except ValueError:
        return None                     # des points à une seule coordonnée
    # il en reste : des points à plus de deux coordonnées
    return None if next(suite, None) is not None else (points, longueurs)


def _appelle(nom: str, plat, *args) -> tuple[int, _Rendu]:
    points, longueurs = plat
    adresse = (points.buffer_info()[0] if isinstance(points, array)
               else points.ctypes.data)
    entree = _Entree(adresse, longueurs.buffer_info()[0],
                     len(longueurs))
    rendu = _Rendu()
    code = getattr(_DLL, nom)(ctypes.byref(entree), *args,
                              ctypes.byref(rendu))
    return code, rendu


def _polylignes(rendu: _Rendu) -> list:
    try:
        points, longueurs = array('d'), array('Q')
        if rendu.n_valeurs:
            points.frombytes(ctypes.string_at(rendu.points,
                                              rendu.n_valeurs * 8))
        if rendu.nombre:
            longueurs.frombytes(ctypes.string_at(rendu.longueurs,
                                                 rendu.nombre * 8))
    finally:
        _DLL.tau_libere(ctypes.byref(rendu))
    it = iter(points)
    couples = list(zip(it, it))
    sortie, debut = [], 0
    for n in longueurs:
        sortie.append(couples[debut:debut + n])
        debut += n
    return sortie


def hachures(contours, step: float, angle_deg: float, liees: bool):
    """`geometry.hatch`, ou `hatch_linked` si `liees`."""
    if _DLL is None or not math.isfinite(step):
        return None
    plat = _plat(contours)
    if plat is None:
        return None
    angles = None
    if angle_deg:
        # calculés ici : la bibliothèque mathématique de Rust n'arrondit
        # pas toujours le dernier bit comme celle de Python
        a, b = math.radians(-angle_deg), math.radians(angle_deg)
        angles = array('d', (math.cos(a), math.sin(a),
                             math.cos(b), math.sin(b)))
    code, rendu = _appelle('tau_hachures', plat, step,
                           angles.buffer_info()[0] if angles else None,
                           int(liees))
    return _polylignes(rendu) if code == FAIT else None


def chaine(polylines, tol: float):
    """`geometry.chain_open`."""
    if _DLL is None:
        return None
    plat = _plat(polylines)
    if plat is None:
        return None
    code, rendu = _appelle('tau_chaine', plat, tol)
    return _polylignes(rendu) if code == FAIT else None


def non_nul(contours):
    """`geometry.nonzero_contours` : `contours` lui-même s'il convient."""
    if _DLL is None:
        return None
    plat = _plat(contours)
    if plat is None:
        return None
    code, rendu = _appelle('tau_non_nul', plat)
    if code == INCHANGE:
        return contours
    return _polylignes(rendu) if code == FAIT else None


def decale(contours, distance: float, retournes):
    """`toolpath.offset_contours`."""
    if (_DLL is None or not math.isfinite(distance)
            # le même objet deux fois : le Python les distingue de deux
            # contours égaux, ce que les coordonnées ne disent pas
            or len({id(c) for c in contours}) != len(contours)):
        return None
    plat = _plat(contours)
    if plat is None:
        return None
    rangs = array('Q', sorted(retournes))
    code, rendu = _appelle('tau_decale', plat, distance,
                           rangs.buffer_info()[0], len(rangs))
    return _polylignes(rendu) if code == FAIT else None


def normalise(base, ajoutes, espacement: float):
    """`toolpath.normalise`."""
    if _DLL is None or not math.isfinite(espacement):
        return None
    plat = _plat([*base, *ajoutes])
    if plat is None:
        return None
    code, rendu = _appelle('tau_normalise', plat, len(base), espacement)
    if code == INCHANGE:
        return list(ajoutes)
    return _polylignes(rendu) if code == FAIT else None


def ordre(traces, fermes, depart, budget: int):
    """`ordering.ordre_optimal`, sur des tracés d'au moins deux points :
    le rang de chacun, et s'il se parcourt à l'envers."""
    if (_DLL is None or not traces
            or not all(map(math.isfinite, depart))):
        return None
    plat = _plat([(p[0], p[-1]) for p in traces])
    if plat is None:
        return None
    code, rendu = _appelle('tau_ordre', plat, bytes(fermes), depart[0],
                           depart[1], budget)
    if code != FAIT:
        return None
    try:
        codes = array('Q')
        codes.frombytes(ctypes.string_at(rendu.longueurs, rendu.nombre * 8))
    finally:
        _DLL.tau_libere(ctypes.byref(rendu))
    return [(c >> 1, bool(c & 1)) for c in codes]


def mesures(polylines, cos_virage: float):
    """`toolpath._mesure` de chaque polyligne : longueur, virages serrés."""
    if _DLL is None:
        return None
    plat = _plat(polylines)
    if plat is None:
        return None
    code, rendu = _appelle('tau_mesures', plat, cos_virage)
    if code != FAIT:
        return None
    try:
        longueurs, virages = array('d'), array('Q')
        longueurs.frombytes(ctypes.string_at(rendu.points,
                                             rendu.n_valeurs * 8))
        virages.frombytes(ctypes.string_at(rendu.longueurs,
                                           rendu.nombre * 8))
    finally:
        _DLL.tau_libere(ctypes.byref(rendu))
    return list(zip(longueurs, virages))


def iso(polylines, pose: str, leve: str, vitesse: str):
    """Le corps d'un fichier ISO et l'emprise des points, ou `None`."""
    if _DLL is None:
        return None
    plat = _plat(polylines)
    if plat is None or not len(plat[0]):
        return None
    mots = '\n'.join((pose, leve, vitesse)).encode('ascii')
    code, rendu = _appelle('tau_iso', plat, mots, len(mots))
    if code != FAIT:
        return None
    try:
        texte = ctypes.string_at(rendu.texte, rendu.n_octets).decode('ascii')
    finally:
        _DLL.tau_libere(ctypes.byref(rendu))
    xs, ys = plat[0][::2], plat[0][1::2]
    if isinstance(xs, array):
        return texte, (min(xs), min(ys), max(xs), max(ys))
    return texte, (float(xs.min()), float(ys.min()),
                   float(xs.max()), float(ys.max()))
