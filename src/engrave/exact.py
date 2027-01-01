"""Le décalage exact d'un dessin, et le contrôle de celui qu'on a calculé.

`toolpath.offset_contours` décale chaque contour sommet par sommet, puis
coupe les boucles et recoud. C'est rapide et juste tant que la matière
survit partout. Mais un retrait qui **coupe un trait fin** — l'empattement
d'un « A » en Times, à 0,1 mm — sépare le contour en morceaux dont les bouts
ne se font plus face : recousus chacun sur lui-même, ils se referment par
une corde en travers de la lettre. Le hachurage remplissait alors le creux
du « A », et un contour décalé gravait la corde elle-même.

GEOS (`shapely`) décale la **surface**, pas les contours : il ne s'y trompe
pas. Il sert de juge, et ne remplace le résultat que lorsqu'il est faux :
tout ce qui sortait juste reste le même, au bit près.

Juger coûte plus cher que décaler. Un tri rapide passe donc devant : un
segment décalé est à la distance voulue de la source, une corde ne l'est pas.
Un petit dessin s'en passe.
"""
from __future__ import annotations

import math

from . import geometry as G

#: Demi-largeur, en multiples du décalage, à partir de laquelle un écart de
#: surface est une faute. Les raccords d'angle des deux méthodes diffèrent
#: d'un peu moins ; un creux rempli à tort, de bien plus.
TOLERANCE = 0.3

#: Un contour dont les bouts sont à moins que cela est tenu pour fermé, en mm.
FERME = 1e-3

#: En deçà de ce nombre de points, tout est jugé, sans tri : quelques
#: millisecondes. Le tri laisse passer un trou qui frôle le bord.
_PETIT = 3000

#: Grille des comparaisons de surface, en mm. Sans elle, GEOS 3.14 rend la
#: différence de deux triangles confondus à 1e-15 près… égale au triangle.
_GRILLE = 1e-6

#: Demi-largeur de remplissage tolérée hors du dessin, en mm.
_DEHORS = 0.001


def corrige(source: list[G.Polyline], distance: float,
            obtenu: list[G.Polyline], retournes: frozenset, onglet: float,
            remplissage: bool = False) -> list[G.Polyline]:
    """`obtenu` s'il est juste, le décalage exact de `source` sinon.

    `remplissage` : le résultat ne sert qu'à être rempli. Un contour ouvert
    y vaut le même refermé, comme pour le hachurage ; gravé, il doit rester
    ouvert, et le dessin n'est alors pas jugé.

    Rend aussi `obtenu` sans le juger si `shapely` manque, ou si le groupe
    ne retourne qu'une partie du dessin.
    """
    if retournes and len(retournes) != len(source):
        return obtenu
    # ni surface, ni décalage : un trait passe tel quel
    traits = [c for c in source if len(c) < 4]
    fermes = [c for c in source if len(c) >= 4]
    if not fermes or (not remplissage and any(
            _ecart(c) > FERME for c in fermes)):
        return obtenu
    try:
        import shapely
        from shapely.geometry import MultiPolygon
        from .rings import _parts, _sans_eclats
    except ImportError:
        return obtenu
    try:
        # un contour coupé, ou fondu, en change le nombre
        if (sum(map(len, source)) > _PETIT and len(obtenu) == len(source)
                and not _corde(fermes, distance, obtenu)):
            return obtenu
        zone = _surface(fermes)
        if zone is None:
            return obtenu
        # Des contours en double, ou qui se recouvrent, s'annulent dans la
        # surface : le hachurage le veut, mais gravés ils disparaîtraient.
        # Seul un contour qui revient sur ses pas a le droit de ne pas suivre
        # sa surface : il y laisse une épine.
        epines = None
        if not remplissage and not _suit(zone, fermes, FERME):
            lignes = [shapely.LineString(c) for c in fermes]
            simples = shapely.is_simple(lignes)
            if not _longe(zone, [c for c, s in zip(fermes, simples) if s],
                          fermes):
                return obtenu
            epines = shapely.union_all(
                [e for e, s in zip(lignes, simples) if not s])
        # tout le dessin est un creux du groupe : ses pleins sont des vides
        pousse = -distance if retournes else distance
        exact = shapely.buffer(zone, pousse, join_style='mitre',
                               mitre_limit=onglet)
        if pousse < 0:
            exact = _sans_eclats(exact, zone, -pousse, distance * distance)
        elif epines is not None:
            # sans surface, l'épine se grossit quand même, en bande
            exact = exact.union(shapely.buffer(
                epines, pousse, join_style='mitre', cap_style='square',
                mitre_limit=onglet))
        exact = MultiPolygon(_parts(exact))
        if _suit(exact, obtenu, TOLERANCE * abs(distance)):
            return obtenu
        ecart = _surface(obtenu)
        # Un trait plus fin que deux fois le retrait se retourne en une lame
        # mince, sous la tolérance — mais posée hors du dessin, dans le creux
        # d'un « % » : là, rien n'est toléré.
        if (remplissage and pousse < 0 and ecart is not None
                and not shapely.buffer(
                    ecart.difference(zone, grid_size=_GRILLE),
                    -_DEHORS).is_empty):
            return _contours(traits, exact)
        ecart = exact if ecart is None else ecart.symmetric_difference(
            exact, grid_size=_GRILLE)
        if (shapely.buffer(ecart, -abs(distance) * TOLERANCE,
                           join_style='mitre').is_empty
                and (remplissage or not _frole(fermes, distance, obtenu))):
            return obtenu
    except shapely.errors.ShapelyError:
        return obtenu
    return _contours(traits, exact)


def _contours(traits: list[G.Polyline], exact) -> list[G.Polyline]:
    """Les bords d'une surface, après les traits passés tels quels."""
    from .rings import _parts
    sortie = [list(c) for c in traits]
    for p in _parts(exact):
        for anneau in (p.exterior, *p.interiors):
            sortie.append([(float(x), float(y)) for x, y in anneau.coords])
    return sortie


def _ecart(c: G.Polyline) -> float:
    """La distance entre les deux bouts d'un contour."""
    return math.hypot(c[0][0] - c[-1][0], c[0][1] - c[-1][1])


def _corde(source: list[G.Polyline], distance: float,
           obtenu: list[G.Polyline]) -> bool:
    """Vrai si un long segment d'`obtenu` n'est pas à la distance voulue.

    Seuls comptent les segments plus longs que quatre fois le décalage : une
    corde plus courte ne referme qu'un angle.
    """
    import numpy as np
    d = abs(distance)
    a, b = _segments(obtenu)
    longs = np.hypot(*(b - a).T) > 4 * d
    milieux, arbre = (a[longs] + b[longs]) / 2, _arbre(*_segments(source))
    # aucun trait de la source à moins de 0,9 d, un au moins à 2 d
    return (bool(_pres(arbre, milieux, 0.9 * d).any())
            or not _pres(arbre, milieux, 2 * d).all())


def _frole(source: list[G.Polyline], distance: float,
           obtenu: list[G.Polyline]) -> bool:
    """Vrai si un tracé d'`obtenu` passe à moins de 0,6 décalage de la source.

    Une corde qui revient sur elle-même n'enferme aucune surface : rien à
    remplir, mais un trait à graver.
    """
    import numpy as np
    d = abs(distance)
    a, b = _segments(obtenu)
    n = np.ceil(np.hypot(*(b - a).T) / d).astype(int).clip(1, 1000)
    rang = np.repeat(np.arange(len(n)), n)
    k = np.arange(len(rang)) - np.repeat(np.cumsum(n) - n, n)
    points = a[rang] + (b - a)[rang] * ((k + 0.5) / n[rang])[:, None]
    return bool(_pres(_arbre(*_segments(source)), points, 0.6 * d).any())


def _suit(exact, obtenu: list[G.Polyline], jeu: float) -> bool:
    """Vrai si les deux bords se suivent partout à moins de `jeu`."""
    from .rings import _parts
    bord = [list(anneau.coords) for p in _parts(exact)
            for anneau in (p.exterior, *p.interiors)]
    a, b = _segments(obtenu)
    c, d = _segments(bord)
    if not len(a) or not len(c):
        return len(a) == len(c)
    return bool(_pres(_arbre(c, d), (a + b) / 2, jeu).all()
                and _pres(_arbre(a, b), (c + d) / 2, jeu).all())


def _longe(zone, simples: list[G.Polyline],
           fermes: list[G.Polyline]) -> bool:
    """Vrai si un contour au moins se recoupe, et si tous les `simples`
    longent le bord de la surface, qui n'est pas vide."""
    from .rings import _parts
    bord = [list(anneau.coords) for p in _parts(zone)
            for anneau in (p.exterior, *p.interiors)]
    if len(simples) == len(fermes) or not bord:
        return False
    a, b = _segments(simples)
    return bool(_pres(_arbre(*_segments(bord)), (a + b) / 2, FERME).all())


def _arbre(a, b):
    """Les segments `a`–`b` rangés pour y chercher un voisin."""
    import numpy as np
    import shapely
    return shapely.STRtree(shapely.linestrings(np.stack((a, b), axis=1)))


def _pres(arbre, points, distance: float):
    """Pour chaque point, vrai si un segment de l'arbre est à `distance`."""
    import numpy as np
    import shapely
    trouves = np.zeros(len(points), dtype=bool)
    if len(points):
        trouves[arbre.query(shapely.points(points), predicate='dwithin',
                            distance=distance)[0]] = True
    return trouves


def _segments(contours: list[G.Polyline]):
    """Les bouts de tous les segments, en deux tableaux."""
    import numpy as np
    contours = [c for c in contours if len(c) >= 2]
    if not contours:
        return np.empty((0, 2)), np.empty((0, 2))
    points = np.array([p for c in contours for p in c], dtype=float)
    fins = np.cumsum([len(c) for c in contours]) - 1
    garde = np.ones(len(points), dtype=bool)
    garde[fins] = False
    rang = np.nonzero(garde)[0]
    return points[rang], points[rang + 1]


def _surface(contours: list[G.Polyline]):
    """La surface que ces contours délimitent, à la règle pair-impair."""
    from shapely.geometry import MultiPolygon
    from .rings import _pair_impair, _parts, _plein
    # un contour ouvert vaut le même refermé, comme pour le hachurage
    zone = _pair_impair([p for c in contours if len(c) >= 4
                         for p in _parts(_plein(
                             c if c[0] == c[-1] else [*c, c[0]]))
                         if p.area > 1e-12])
    return None if zone is None else MultiPolygon(_parts(zone))
