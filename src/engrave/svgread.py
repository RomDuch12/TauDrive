"""Lecture SVG / SVG reading.

Le SVG est le format que **tout le monde peut produire** : Inkscape,
Illustrator, CorelDRAW, un navigateur, un script. C'est aussi le format
vers lequel on convertit quand on ne sait pas quoi faire d'autre. Un
atelier en reçoit donc autant que de DXF.

C'est du XML, et sa géométrie tient dans un vocabulaire court : sept
primitives de forme, onze commandes de chemin, six transformations. On le
lit donc nativement, comme le PDF et le PostScript, plutôt que d'ajouter
une bibliothèque pour un format aussi simple.

**Trois pièges, et ils comptent tous les trois.**

*L'axe Y descend.* En SVG, Y augmente vers le bas ; sur un plan de
travail, vers le haut. Un dessin lu sans retournement sort en miroir — et
un texte gravé en miroir ne se rattrape pas.

*L'unité n'est pas dans les coordonnées.* Elles sont en « unités
utilisateur », et c'est le couple `width`/`height` + `viewBox` qui dit
combien de millimètres cela fait. Un SVG de 100 mm de large dont la
`viewBox` fait 1000 unités a une unité valant un dixième de millimètre.
Sans `width` physique, l'unité est le **pixel CSS** — 1/96 de pouce.

*L'arc elliptique n'existe nulle part ailleurs.* La commande `A` se donne
par son point d'arrivée, ses rayons et deux drapeaux ; il faut la
reconvertir en son centre pour la parcourir. C'est la seule vraie
arithmétique de ce module.

**Ce qu'on ignore, et sans regret** : couleurs, remplissages, dégradés,
filtres, images matricielles. Une gravure suit un tracé, pas un aplat.

**Le texte, non.** Un `<text>` est rendu en contours par `textvec`, avec
la police que `font-family` déclare — ou une substitution si elle
n'est pas sur ce poste (voir `fontmap`). Ce qui ne peut vraiment pas
être rendu — un texte vide, une police sans le moindre glyphe — reste
compté et signalé : le taire ferait croire à un dessin complet.
"""
from __future__ import annotations

import bisect
import math
import re
import xml.etree.ElementTree as ET

from . import geometry as G

#: Espace de noms SVG. Un fichier écrit à la main peut ne pas le porter :
#: on compare donc sur le nom local, jamais sur le nom complet.
NS = '{http://www.w3.org/2000/svg}'

#: Millimètres par pixel CSS. Le SVG définit le pixel à 1/96 de pouce,
#: et c'est l'unité par défaut de toute coordonnée sans suffixe.
PX_TO_MM = 25.4 / 96.0

#: Facteurs des unités CSS admises dans `width` et `height`.
UNITS_MM = {
    'mm': 1.0, 'cm': 10.0, 'q': 0.25,
    'in': 25.4, 'pt': 25.4 / 72.0, 'pc': 25.4 / 6.0,
    'px': PX_TO_MM, '': PX_TO_MM,
    # la police par défaut fait 16 pixels
    'em': 16 * PX_TO_MM, 'rem': 16 * PX_TO_MM, 'ex': 8 * PX_TO_MM,
}

#: Segments minimum et maximum sur un tour complet.
#:
#: Le nombre réel se déduit de la **tolérance**, pas d\'un compte fixe :
#: un cercle de 2 mm et un de 200 mm n\'ont pas besoin du même nombre
#: de cordes pour tenir dans deux centièmes. Un compte fixe rate donc
#: toujours d\'un côté — trop grossier sur les grands rayons, mille
#: points inutiles sur les petits.
MIN_STEPS = 12
MAX_STEPS = 720


def arc_steps(radius: float, sweep: float, tolerance: float) -> int:
    """Nombre de cordes pour suivre un arc à la tolérance voulue.

    L\'écart d\'une corde à son arc vaut `r(1 − cos(θ/2))` ; on
    inverse pour trouver l\'angle admissible, puis on divise le
    balayage.
    """
    r = abs(radius)
    balayage = abs(sweep)
    # `not (… > 0)` écarte aussi NaN ; un arc infini — un nombre démesuré
    # dans un fichier abîmé — n'a pas de nombre de pas
    if not (r > 0 and balayage > 0) or math.isinf(r + balayage):
        return MIN_STEPS
    e = max(float(tolerance), 1e-9)
    if e >= r:
        return MIN_STEPS
    theta = 2.0 * math.acos(max(-1.0, min(1.0, 1.0 - e / r)))
    if theta <= 1e-9:
        return MAX_STEPS
    return max(MIN_STEPS, min(MAX_STEPS, int(balayage / theta) + 1))

_NUM = re.compile(r'[-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?')
_CMD = re.compile(r'([MmLlHhVvCcSsQqTtAaZz])')
_TRANSFORM = re.compile(r'(matrix|translate|scale|rotate|skewX|skewY)\s*'
                        r'\(([^)]*)\)')


class SvgError(RuntimeError):
    """Fichier illisible, ou sans géométrie exploitable."""


def _numbers(texte: str) -> list[float]:
    return [float(m.group()) for m in _NUM.finditer(texte or '')]


def _nombres_arc(texte: str) -> list[float]:
    """Les nombres d'une commande `A`, dont les deux drapeaux se lisent
    **sur un seul caractère** : « a2 2 0 00-2 2 » en porte sept. Lus comme
    des nombres, « 00 » n'en faisait qu'un, et la forme disparaissait.
    """
    out: list[float] = []
    i, n = 0, len(texte)
    while i < n:
        if len(out) % 7 in (3, 4):
            while i < n and (texte[i].isspace() or texte[i] == ','):
                i += 1
            if texte[i:i + 1] in ('0', '1'):
                out.append(float(texte[i]))
                i += 1
                continue
        m = _NUM.search(texte, i)
        if m is None:
            break
        out.append(float(m.group()))
        i = m.end()
    return out


def _length_mm(valeur: str, defaut: float = 0.0) -> float:
    """Une longueur CSS en millimètres. Les pourcentages ne se résolvent pas.

    Un `width="100%"` ne dit rien de la taille réelle : il renvoie à un
    contenant qui n'existe pas hors d'un navigateur. On rend alors 0, et
    l'appelant retombe sur le pixel.
    """
    texte = str(valeur or '').strip().lower()
    if not texte or texte.endswith('%'):
        return defaut
    nombres = _numbers(texte)
    if not nombres:
        return defaut
    unite = texte[len(str(texte).rstrip('abcdefghijklmnopqrstuvwxyz')):]
    return nombres[0] * UNITS_MM.get(unite, PX_TO_MM)


# --------------------------------------------------------------------------
# Transformations
# --------------------------------------------------------------------------

IDENTITY = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)


def mat_mul(m, n):
    """`m` **puis** `n` — l'ordre du SVG, où l'enfant s'applique d'abord."""
    a, b, c, d, e, f = m
    A, B, C, D, E, F = n
    return (a * A + b * C, a * B + b * D,
            c * A + d * C, c * B + d * D,
            e * A + f * C + E, e * B + f * D + F)


def mat_apply(m, x, y):
    a, b, c, d, e, f = m
    return (a * x + c * y + e, b * x + d * y + f)


def parse_transform(texte: str):
    """L'attribut `transform` d'un élément, en une matrice.

    Les transformations s'écrivent de gauche à droite et s'appliquent de
    **droite à gauche** : `translate(10,0) scale(2)` met à l'échelle,
    puis translate.
    """
    m = IDENTITY
    for nom, args in _TRANSFORM.findall(texte or ''):
        v = _numbers(args)
        if nom == 'matrix' and len(v) >= 6:
            t = tuple(v[:6])
        elif nom == 'translate':
            t = (1.0, 0.0, 0.0, 1.0, v[0] if v else 0.0,
                 v[1] if len(v) > 1 else 0.0)
        elif nom == 'scale':
            sx = v[0] if v else 1.0
            sy = v[1] if len(v) > 1 else sx
            t = (sx, 0.0, 0.0, sy, 0.0, 0.0)
        elif nom == 'rotate':
            a = math.radians(v[0] if v else 0.0)
            cos, sin = math.cos(a), math.sin(a)
            t = (cos, sin, -sin, cos, 0.0, 0.0)
            if len(v) >= 3:                      # rotation autour d'un point
                cx, cy = v[1], v[2]
                t = mat_mul(mat_mul((1, 0, 0, 1, -cx, -cy), t),
                            (1, 0, 0, 1, cx, cy))
        elif nom == 'skewX':
            t = (1.0, 0.0, math.tan(math.radians(v[0] if v else 0.0)),
                 1.0, 0.0, 0.0)
        elif nom == 'skewY':
            t = (1.0, math.tan(math.radians(v[0] if v else 0.0)),
                 0.0, 1.0, 0.0, 0.0)
        else:
            continue
        m = mat_mul(t, m)
    return m


# --------------------------------------------------------------------------
# Chemins
# --------------------------------------------------------------------------

def parse_path(d: str, tolerance: float = 0.02) -> list[G.Polyline]:
    """Les polylignes d'un attribut `d`, dans les unités du document.

    Chaque `M` ouvre une nouvelle polyligne ; `Z` la referme. Les courbes
    sont aplaties à la tolérance donnée, exprimée dans les mêmes unités
    que les coordonnées — c'est à l'appelant de la convertir s'il place
    le tracé ensuite.
    """
    out: list[G.Polyline] = []
    courant: G.Polyline = []
    x = y = 0.0
    debut = (0.0, 0.0)
    precedent_c: tuple[float, float] | None = None
    precedent_q: tuple[float, float] | None = None

    morceaux = [m for m in _CMD.split(d or '') if m and m.strip()]
    i = 0
    commande = ''
    while i < len(morceaux):
        if _CMD.fullmatch(morceaux[i]):
            commande = morceaux[i]
            i += 1
            if commande in 'Zz':
                if len(courant) >= 2:
                    if courant[0] != courant[-1]:
                        courant.append(courant[0])
                    out.append(courant)
                courant = []
                x, y = debut
                precedent_c = precedent_q = None
                continue
            if i >= len(morceaux):
                break
        lit = _nombres_arc if commande in 'Aa' else _numbers
        args = lit(morceaux[i]) if i < len(morceaux) else []
        i += 1
        if not args:
            continue

        relatif = commande.islower()
        c = commande.upper()
        k = 0
        while k < len(args):
            reste = len(args) - k
            # `S` et `T` ne reflètent que la courbe qui les précède
            # aussitôt ; après une droite, ils partent du point courant
            if c not in 'CS':
                precedent_c = None
            if c not in 'QT':
                precedent_q = None
            if c != 'M' and not courant:
                # après un `Z` sans `M`, le tracé repart du même point
                courant = [(x, y)]
            if c == 'M':
                if reste < 2:
                    break
                nx, ny = args[k], args[k + 1]
                k += 2
                x, y = (x + nx, y + ny) if relatif else (nx, ny)
                if len(courant) >= 2:
                    out.append(courant)
                courant = [(x, y)]
                debut = (x, y)
                # les paires suivantes d'un M sont des L, dit la norme
                c = 'L'
            elif c == 'L':
                if reste < 2:
                    break
                nx, ny = args[k], args[k + 1]
                k += 2
                x, y = (x + nx, y + ny) if relatif else (nx, ny)
                courant.append((x, y))
            elif c == 'H':
                nx = args[k]
                k += 1
                x = x + nx if relatif else nx
                courant.append((x, y))
            elif c == 'V':
                ny = args[k]
                k += 1
                y = y + ny if relatif else ny
                courant.append((x, y))
            elif c in ('C', 'S'):
                besoin = 6 if c == 'C' else 4
                if reste < besoin:
                    break
                if c == 'C':
                    p1 = _pt(args[k], args[k + 1], x, y, relatif)
                    p2 = _pt(args[k + 2], args[k + 3], x, y, relatif)
                    p3 = _pt(args[k + 4], args[k + 5], x, y, relatif)
                else:
                    # le premier contrôle est le reflet du précédent :
                    # c'est tout l'objet de `S`, garder la tangente
                    p1 = ((2 * x - precedent_c[0], 2 * y - precedent_c[1])
                          if precedent_c else (x, y))
                    p2 = _pt(args[k], args[k + 1], x, y, relatif)
                    p3 = _pt(args[k + 2], args[k + 3], x, y, relatif)
                k += besoin
                courant.extend(G.flatten_cubic((x, y), p1, p2, p3,
                                               tolerance))
                precedent_c, precedent_q = p2, None
                x, y = p3
            elif c in ('Q', 'T'):
                besoin = 4 if c == 'Q' else 2
                if reste < besoin:
                    break
                if c == 'Q':
                    q = _pt(args[k], args[k + 1], x, y, relatif)
                    p3 = _pt(args[k + 2], args[k + 3], x, y, relatif)
                else:
                    q = ((2 * x - precedent_q[0], 2 * y - precedent_q[1])
                         if precedent_q else (x, y))
                    p3 = _pt(args[k], args[k + 1], x, y, relatif)
                k += besoin
                # une quadratique s'élève exactement en cubique
                p1 = (x + 2 / 3 * (q[0] - x), y + 2 / 3 * (q[1] - y))
                p2 = (p3[0] + 2 / 3 * (q[0] - p3[0]),
                      p3[1] + 2 / 3 * (q[1] - p3[1]))
                courant.extend(G.flatten_cubic((x, y), p1, p2, p3,
                                               tolerance))
                precedent_q, precedent_c = q, None
                x, y = p3
            elif c == 'A':
                if reste < 7:
                    break
                rx, ry, phi = args[k], args[k + 1], args[k + 2]
                grand, sens = args[k + 3], args[k + 4]
                p3 = _pt(args[k + 5], args[k + 6], x, y, relatif)
                k += 7
                courant.extend(arc_points((x, y), rx, ry, phi,
                                          bool(grand), bool(sens), p3,
                                          tolerance)[1:])
                precedent_c = precedent_q = None
                x, y = p3
            else:
                k = len(args)

    if len(courant) >= 2:
        out.append(courant)
    return out


def _pt(a: float, b: float, x: float, y: float, relatif: bool):
    return (x + a, y + b) if relatif else (a, b)


def arc_points(depart, rx: float, ry: float, phi_deg: float,
               grand: bool, sens: bool, arrivee,
               tolerance: float = 0.02) -> G.Polyline:
    """Un arc elliptique SVG, discrétisé.

    Le SVG donne l'arc par son **point d'arrivée** ; pour le parcourir il
    faut son centre. La conversion est celle de l'annexe F.6 de la norme,
    et c'est la seule vraie arithmétique de ce module.

    Un rayon nul, ou trop petit pour joindre les deux points, dégénère en
    segment droit — ce que la norme demande, plutôt que de refuser.
    """
    x1, y1 = depart
    x2, y2 = arrivee
    rx, ry = abs(rx), abs(ry)
    if rx < 1e-12 or ry < 1e-12:
        return [depart, arrivee]

    phi = math.radians(phi_deg)
    cos_p, sin_p = math.cos(phi), math.sin(phi)
    dx2, dy2 = (x1 - x2) / 2.0, (y1 - y2) / 2.0
    x1p = cos_p * dx2 + sin_p * dy2
    y1p = -sin_p * dx2 + cos_p * dy2

    # rayons trop courts : la norme demande de les agrandir, pas d'abandonner
    lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry)
    if lam > 1:
        racine = math.sqrt(lam)
        rx, ry = rx * racine, ry * racine

    num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p
    den = rx * rx * y1p * y1p + ry * ry * x1p * x1p
    facteur = math.sqrt(max(0.0, num / den)) if den else 0.0
    if grand == sens:
        facteur = -facteur
    cxp = facteur * rx * y1p / ry
    cyp = -facteur * ry * x1p / rx
    cx = cos_p * cxp - sin_p * cyp + (x1 + x2) / 2.0
    cy = sin_p * cxp + cos_p * cyp + (y1 + y2) / 2.0

    theta1 = math.atan2((y1p - cyp) / ry, (x1p - cxp) / rx)
    theta2 = math.atan2((-y1p - cyp) / ry, (-x1p - cxp) / rx)
    delta = theta2 - theta1
    if not sens and delta > 0:
        delta -= 2 * math.pi
    elif sens and delta < 0:
        delta += 2 * math.pi

    pas = arc_steps(max(rx, ry), delta, tolerance)
    points = []
    for i in range(pas + 1):
        t = theta1 + delta * i / pas
        px = cx + rx * math.cos(t) * cos_p - ry * math.sin(t) * sin_p
        py = cy + rx * math.cos(t) * sin_p + ry * math.sin(t) * cos_p
        points.append((px, py))
    return points


# --------------------------------------------------------------------------
# Primitives de forme
# --------------------------------------------------------------------------

def _cote(valeur, defaut: float) -> float:
    """Une cote écrite avec son unité, « 10mm », en unités du document."""
    texte = str(valeur or '').strip().lower()
    facteur = _PX.get(texte[-2:])
    try:
        return float(texte[:-2]) * facteur if facteur else defaut
    except ValueError:
        return defaut


#: Une cote de liste, avec son unité.
_COTES = re.compile(_NUM.pattern + r'(?:%|[a-zA-Z]+)?')

#: Les cotes qu'une feuille de style peut donner — et de quel côté de la
#: fenêtre leurs pourcentages se comptent.
_GEOMETRIE = {'x': 0, 'width': 0, 'cx': 0, 'rx': 0, 'x1': 0, 'x2': 0,
              'y': 1, 'height': 1, 'cy': 1, 'ry': 1, 'y1': 1, 'y2': 1, 'r': 2}
_DU_STYLE = re.compile(r'(?:^|;)\s*(x|y|width|height|cx|cy|r|rx|ry|d)\s*:')


def _part(vue: tuple, axe: int) -> float:
    """Ce que valent cent pour cent : largeur, hauteur, ou diagonale."""
    return vue[axe] if axe < 2 else math.hypot(*vue) / math.sqrt(2)


def _mesure(valeur, taille: float, part: float) -> float | None:
    """Une longueur CSS en unités du document, ou `None` si illisible.

    `taille` : le corps de la police, pour `em` ; `part` : ce que valent
    cent pour cent."""
    texte = str(valeur or '').strip().lower()
    m = _COTES.fullmatch(texte)
    if m is None:
        return None
    chiffres = texte.rstrip('%abcdefghijklmnopqrstuvwxyz')
    n, unite = float(_NUM.match(texte).group()), texte[len(chiffres):]
    if unite == '%':
        return n * part / 100.0
    facteur = {'': 1.0, 'em': taille, 'ex': taille / 2, 'rem': 16.0,
               **_PX}.get(unite)
    return None if facteur is None else n * facteur


def _declarations(element) -> dict:
    """Les déclarations de l'attribut `style`, la dernière l'emporte."""
    out: dict = {}
    for d in (element.get('style') or '').split(';'):
        cle, deux, valeur = d.partition(':')
        if deux:
            out[cle.strip().lower()] = valeur.replace('!important',
                                                      '').strip()
    return out


def _cotes(element, taille: float, vue: tuple) -> dict:
    """Les attributs d'une forme, ses cotes en unités du document.

    Une cote s'écrit aussi en pourcentage de la fenêtre, en `em`, ou dans
    la feuille de style, qui l'emporte."""
    attrib = element.attrib
    if _DU_STYLE.search(attrib.get('style') or ''):
        style = _declarations(element)
        attrib = dict(attrib)
        for nom in _GEOMETRIE:
            v = style.get(nom)
            # en CSS, un nombre nu n'est pas une longueur
            if v and nom[-1] not in '12' and (
                    v[-1] in '%abcdefghijklmnopqrstuvwxyz'
                    or not (_numbers(v) or [1])[0]):
                attrib[nom] = v
        trace = re.fullmatch(r'path\(\s*(["\'])(.*)\1\s*\)',
                             style.get('d', ''), re.DOTALL)
        if trace:
            attrib['d'] = trace.group(2)
    out = None
    for nom, axe in _GEOMETRIE.items():
        v = attrib.get(nom)
        if v and v[-1] in '%mxMX':
            n = _mesure(v, taille, _part(vue, axe))
            if n is not None:
                out = dict(attrib) if out is None else out
                out[nom] = repr(n)
    return attrib if out is None else out


_FONCTION = re.compile(r'([a-zA-Z]+)\s*\(([^)]*)\)')
_ANGLES = {'deg': 1.0, 'grad': 0.9, 'rad': 180.0 / math.pi, 'turn': 360.0}


def _transformation_css(texte: str, taille: float, boite: tuple):
    """La propriété CSS `transform`, en une matrice. `boite` : largeur et
    hauteur de référence des pourcentages."""
    m = IDENTITY
    for nom, args in _FONCTION.findall(texte):
        mots = args.replace(',', ' ').split()
        nom = nom.lower()
        axe = 1 if nom.endswith('y') else 0
        if nom in ('translate', 'translatex', 'translatey', 'translate3d'):
            v = [_mesure(a, taille, boite[axe if i == 0 else 1]) or 0.0
                 for i, a in enumerate(mots[:2])] + [0.0, 0.0]
            t = (1.0, 0.0, 0.0, 1.0, *((0.0, v[0]) if axe else v[:2]))
        elif nom.startswith(('rotate', 'skew')):
            v = [(_numbers(a) or [0.0])[0] * next(
                (k for u, k in _ANGLES.items() if a.lower().endswith(u)
                 and not (u == 'rad' and a.lower().endswith('grad'))), 1.0)
                for a in mots[:2]] + [0.0, 0.0]
            if nom in ('rotate', 'rotatez'):
                a = math.radians(v[0])
                t = (math.cos(a), math.sin(a), -math.sin(a), math.cos(a),
                     0.0, 0.0)
            elif nom.startswith('skew'):
                a, b = (0.0, v[0]) if axe else (v[0], 0.0 if nom == 'skewx'
                                                else v[1])
                t = (1.0, math.tan(math.radians(b)),
                     math.tan(math.radians(a)), 1.0, 0.0, 0.0)
            else:
                continue
        elif nom in ('scale', 'scalex', 'scaley', 'scale3d'):
            v = [(_numbers(a) or [1.0])[0] / (100.0 if a.endswith('%')
                                              else 1.0) for a in mots[:2]]
            v = v or [1.0]
            t = ((1.0, 0.0, 0.0, v[0], 0.0, 0.0) if axe else
                 (v[0], 0.0, 0.0, 1.0 if nom == 'scalex' else v[-1],
                  0.0, 0.0))
        elif nom == 'matrix' and len(_numbers(args)) >= 6:
            t = tuple(_numbers(args)[:6])
        else:
            continue
        m = mat_mul(t, m)
    return m


def _origine(texte: str, taille: float, boite: tuple) -> tuple:
    """`transform-origin`, en unités du document. `boite` : `(x, y, l, h)`."""
    mots = texte.lower().replace(',', ' ').split()[:2]
    if not mots:
        return 0.0, 0.0
    if len(mots) == 1:
        mots.append('center')
    if mots[0] in ('top', 'bottom') or mots[1] in ('left', 'right'):
        mots.reverse()
    noms = {'left': 0.0, 'top': 0.0, 'center': 0.5, 'right': 1.0,
            'bottom': 1.0}
    return tuple(boite[i] + (noms[m] * boite[2 + i] if m in noms else
                             _mesure(m, taille, boite[2 + i]) or 0.0)
                 for i, m in enumerate(mots))


def _transformation(element, taille: float, vue: tuple, contenu=None):
    """La matrice d'un élément : son attribut `transform`, ou la propriété
    CSS du même nom, qui l'emporte, autour de `transform-origin`.

    `contenu()` rend les tracés de l'élément, pour une origine comptée
    dans sa propre boîte (`transform-box:fill-box`)."""
    attribut = element.get('transform', '')
    origine = element.get('transform-origin', '')
    style = element.get('style') or ''
    declare: dict = {}
    if 'transform' in style:
        declare = _declarations(element)
        origine = declare.get('transform-origin', origine)
    css = declare.get('transform', '')
    if not (css or attribut):
        return IDENTITY
    boite = (0.0, 0.0, *vue)
    genre = declare.get('transform-box', element.get('transform-box', ''))
    if genre in ('fill-box', 'content-box', 'stroke-box') and contenu:
        points = [p for c in contenu() for p in c]
        if points:
            xs, ys = [p[0] for p in points], [p[1] for p in points]
            boite = (min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys))
    m = (_transformation_css(css, taille, boite[2:]) if css
         else parse_transform(attribut))
    if origine or boite[:2] != (0.0, 0.0):
        x, y = (_origine(origine, taille, boite) if origine else boite[:2])
        m = mat_mul(mat_mul((1.0, 0.0, 0.0, 1.0, -x, -y), m),
                    (1.0, 0.0, 0.0, 1.0, x, y))
    return m


def _loge(l: float, h: float, boite, rapport: str) -> tuple:
    """La matrice qui loge une `viewBox` dans un cadre `l` × `h`, selon
    `preserveAspectRatio` : centrée et entière, à défaut."""
    mots = rapport.split()
    cale = mots[0] if mots else 'xMidYMid'
    kx, ky = l / boite[2], h / boite[3]
    if cale == 'none':
        return (kx, 0.0, 0.0, ky, -boite[0] * kx, -boite[1] * ky)
    k = (max if 'slice' in mots else min)(kx, ky)
    px = 0.0 if 'xMin' in cale else 1.0 if 'xMax' in cale else 0.5
    py = 0.0 if 'YMin' in cale else 1.0 if 'YMax' in cale else 0.5
    return (k, 0.0, 0.0, k, (l - boite[2] * k) * px - boite[0] * k,
            (h - boite[3] * k) * py - boite[1] * k)


def shape_polylines(tag: str, attrib: dict,
                    tolerance: float) -> list[G.Polyline]:
    """Les polylignes d'une primitive SVG, dans les unités du document."""
    def n(nom, defaut=0.0):
        valeur = attrib.get(nom, defaut)
        try:
            return float(valeur)
        except (TypeError, ValueError):
            return _cote(valeur, defaut)

    if tag == 'path':
        return parse_path(attrib.get('d', ''), tolerance)
    if tag == 'rect':
        x, y, w, h = n('x'), n('y'), n('width'), n('height')
        if w <= 0 or h <= 0:
            return []
        rx, ry = n('rx', -1), n('ry', -1)
        if rx < 0 and ry < 0:
            return [[(x, y), (x + w, y), (x + w, y + h), (x, y + h),
                     (x, y)]]
        rx = min(rx if rx >= 0 else ry, w / 2)
        ry = min(ry if ry >= 0 else rx, h / 2)
        return [_round_rect(x, y, w, h, rx, ry, tolerance)]
    if tag in ('circle', 'ellipse'):
        cx, cy = n('cx'), n('cy')
        if tag == 'circle':
            rx = ry = n('r')
        else:
            # un rayon tu prend la valeur de l'autre
            rx, ry = n('rx', -1), n('ry', -1)
            rx, ry = (rx if rx >= 0 else ry), (ry if ry >= 0 else rx)
        if rx <= 0 or ry <= 0:
            return []
        pas = arc_steps(max(rx, ry), 2 * math.pi, tolerance)
        return [[(cx + rx * math.cos(2 * math.pi * i / pas),
                  cy + ry * math.sin(2 * math.pi * i / pas))
                 for i in range(pas + 1)]]
    if tag == 'line':
        return [[(n('x1'), n('y1')), (n('x2'), n('y2'))]]
    if tag in ('polyline', 'polygon'):
        v = _numbers(attrib.get('points', ''))
        pts = [(v[i], v[i + 1]) for i in range(0, len(v) - 1, 2)]
        if len(pts) < 2:
            return []
        if tag == 'polygon' and pts[0] != pts[-1]:
            pts.append(pts[0])
        return [pts]
    return []


def _round_rect(x, y, w, h, rx, ry, tolerance) -> G.Polyline:
    """Rectangle à coins arrondis, coins parcourus en quarts d'ellipse."""
    pts: G.Polyline = []
    coins = (
        (x + w - rx, y, x + w, y + ry, x + w - rx, y + ry, -math.pi / 2, 0),
        (x + w, y + h - ry, x + w - rx, y + h, x + w - rx, y + h - ry,
         0, math.pi / 2),
        (x + rx, y + h, x, y + h - ry, x + rx, y + h - ry,
         math.pi / 2, math.pi),
        (x, y + ry, x + rx, y, x + rx, y + ry, math.pi, 3 * math.pi / 2),
    )
    pts.append((x + rx, y))
    for _, _, _, _, cx, cy, a1, a2 in coins:
        pas = arc_steps(max(rx, ry), abs(a2 - a1), tolerance)
        for i in range(pas + 1):
            t = a1 + (a2 - a1) * i / pas
            pts.append((cx + rx * math.cos(t), cy + ry * math.sin(t)))
    pts.append(pts[0])
    return pts


# --------------------------------------------------------------------------
# Le document
# --------------------------------------------------------------------------

#: Éléments qu'on traverse sans rien produire.
_GROUPS = ('g', 'svg', 'a', 'switch')

#: Éléments dont le contenu ne se grave pas — et qu'on ne descend pas.
_SKIP = ('defs', 'clipPath', 'mask', 'marker', 'pattern', 'symbol',
         'metadata', 'title', 'desc', 'style', 'filter')


def read(raw: bytes, tolerance_mm: float = 0.02, *, ask=None
         ) -> tuple[list[G.Polyline], dict]:
    """Les tracés d'un SVG, **en millimètres**, avec son compte rendu.

    Le compte rendu porte l'échelle retenue et ce qui a été laissé de
    côté : une image ou une référence `use` non résolue disparaîtrait
    sinon en silence, et l'on croirait le dessin incomplet sans savoir
    pourquoi.

    Le texte, lui, **n'est plus laissé de côté** : il est rendu en
    contours par `textvec`, avec la police déclarée par `font-family` —
    ou une substitution si elle n'est pas sur ce poste (voir `fontmap`).
    `ask(nom, candidats)` en est le point d'entrée interactif ; sans lui,
    la substitution retombe silencieusement sur un alias connu ou la
    police par défaut. Ce qui reste compté dans `rapport['textes']` est
    du texte véritablement vide, ou dont la police n'a pas pu produire un
    seul contour.
    """
    try:
        racine = ET.fromstring(raw)
    except (ET.ParseError, LookupError, ValueError) as exc:
        # `LookupError` : le fichier annonce un encodage inconnu
        raise SvgError(f'XML illisible : {exc}') from None
    if _tag(racine) != 'svg':
        raise SvgError('ce fichier n\'est pas un SVG.')

    echelle, note = _document_scale(racine)
    rapport = {'echelle_mm': echelle, 'note': note,
               'textes': 0, 'images': 0, 'usages': 0, 'masques': 0,
               'invisibles': 0, 'rognes': 0, 'depassent': 0,
               'police_substituee': {},
               'avertissement': _vieux_pixels(racine, echelle)}

    from . import fontmap
    ask_une_fois = fontmap.cached_ask(ask) if ask is not None else None

    # Repère : les unités utilisateur deviennent des millimètres, et l'axe
    # Y se retourne — il descend en SVG, il monte sur un plan de travail.
    base = (echelle, 0.0, 0.0, -echelle, 0.0, 0.0)
    boite = _numbers(racine.get('viewBox', ''))
    if len(boite) >= 4:
        base = mat_mul((1.0, 0.0, 0.0, 1.0, -boite[0], -boite[1]), base)

    polys: list[G.Polyline] = []
    reemplois = _Reemplois(racine)
    reemplois.trie = not _Styles(racine).incomplet
    _walk(racine, base, tolerance_mm / max(echelle, 1e-9), polys, rapport,
          ask_une_fois, _props(racine), reemplois)
    if not polys:
        # rien ne se voit : mieux vaut tout montrer que refuser le fichier
        polys = reemplois.invisibles
        rapport.update(invisibles=0, rognes=0, depassent=0)
    return ([p for p in polys if len(p) >= 2], rapport)


def _tag(element) -> str:
    tag = element.tag
    return tag.split('}')[-1] if isinstance(tag, str) else ''


#: Propriétés qu'un enfant reçoit de ses parents s'il ne les donne pas.
_HERITEES = ('font-size', 'font-family', 'text-anchor', 'visibility',
             'letter-spacing', 'font-weight', 'font-style', 'fill',
             'stroke', 'fill-opacity', 'stroke-opacity', 'white-space',
             'dominant-baseline', 'font-kerning', 'word-spacing',
             'text-transform', 'efface')

#: Propriétés de présentation lues sur un élément.
_PRESENTATION = _HERITEES[:-1] + ('display', 'opacity', 'font',
                                  'baseline-shift', 'clip-path')

#: `xml:space`, l'ancêtre de `white-space`.
_XML_SPACE = '{http://www.w3.org/XML/1998/namespace}space'

#: `font: italic bold 12px/1.2 Arial`, tout en un.
_RE_FONT = re.compile(r'^(.*?)([\d.]+(?:px|pt|pc|mm|cm|in|em|rem|%))'
                      r'(?:\s*/\s*\S+)?\s+(.+)$', re.IGNORECASE | re.DOTALL)

#: Unités absolues d'une taille de police, en pixels CSS — l'unité
#: utilisateur d'un SVG.
_PX = {'px': 1.0, 'pt': 96.0 / 72.0, 'pc': 16.0, 'mm': 96.0 / 25.4,
       'cm': 96.0 / 2.54, 'in': 96.0}

#: Tailles nommées CSS, en pixels.
_TAILLES_NOMMEES = {'xx-small': 9.0, 'x-small': 10.0, 'small': 13.0,
                    'medium': 16.0, 'large': 18.0, 'x-large': 24.0,
                    'xx-large': 32.0}


def _props(element, parent: dict | None = None) -> dict:
    """Propriétés de présentation d'un élément, **héritage compris**.

    Priorité CSS : ce qui vient du parent, puis l'attribut de
    présentation, puis la déclaration `style`. Inkscape et Illustrator
    écrivent tout dans `style="font-size:12px;font-family:Arial"` — que le
    lecteur ignorait : un texte d'Inkscape sortait au corps 16, en Arial,
    quel que soit le dessin.
    """
    props = {k: v for k, v in (parent or {}).items() if k in _HERITEES}
    # la taille héritée est déjà absolue : c'est la base d'une taille
    # relative posée ici
    base = _font_size(props.get('font-size'), 16.0)
    props.pop('font-size', None)

    def pose(cle: str, valeur: str) -> None:
        valeur = valeur.replace('!important', '').strip()
        if valeur.lower() == 'inherit' and cle != 'font-size':
            return
        if cle != 'font':
            props[cle] = valeur
            return
        tout = _RE_FONT.match(valeur)
        if tout:
            props['font-size'] = tout.group(2)
            props['font-family'] = tout.group(3)
            mots = tout.group(1).lower().split()
            props['font-style'] = next(
                (m for m in mots if m in ('italic', 'oblique')), 'normal')
            props['font-weight'] = next(
                (m for m in mots if m in ('bold', 'bolder') or m.isdigit()),
                'normal')

    if element.get(_XML_SPACE):
        props['white-space'] = ('pre' if element.get(_XML_SPACE) == 'preserve'
                                else 'normal')
    for cle in _PRESENTATION:
        valeur = element.get(cle)
        # `text-transform` n'existe qu'en CSS
        if valeur is not None and cle not in ('font', 'text-transform'):
            pose(cle, valeur)
    for declaration in (element.get('style') or '').split(';'):
        if ':' in declaration:
            cle, valeur = declaration.split(':', 1)
            cle = cle.strip().lower()
            if cle in _PRESENTATION:
                pose(cle, valeur)
    if _nul(props.get('opacity', '')):
        props['efface'] = '1'             # et tout ce qu'il contient
    # Une taille relative (« 1.25em », « 50% ») se résout **ici**, sur
    # celle du parent, et descend résolue. Héritée telle quelle, elle se
    # résolvait une seconde fois chez l'enfant — un `tspan` sortait 25 %
    # trop grand — ou contre 16 au lieu de la taille du groupe.
    props['font-size'] = repr(_font_size(props.get('font-size'), base))
    return props


def _nul(opacite: str) -> bool:
    nombres = _numbers(opacite)
    return bool(nombres) and nombres[0] <= 0


def _invisible(tag: str, props: dict) -> bool:
    """Vrai si rien ne se voit : ni remplissage, ni trait, ou opacité nulle.

    Les icônes du web portent un cadre `<path d="M0 0h24v24H0z"
    fill="none"/>`, Illustrator le rectangle du plan de travail : gravés,
    ils entouraient le dessin d'un trait que personne ne voit. Une `<line>`
    sans couleur est gardée : rien n'y dit qu'on la veut cachée."""
    if props.get('efface'):
        return True

    def rien(nom: str, defaut: bool) -> bool:
        valeur = props.get(nom)
        return (defaut if valeur is None
                else valeur.lower() in ('none', 'transparent')
                or _nul(props.get(nom + '-opacity', '')))
    return (tag == 'line' or rien('fill', False)) and rien('stroke',
                                                          tag != 'line')


class _Styles:
    """Les feuilles de style d'un SVG, posées sur chaque élément.

    Illustrator et les sites écrivent `class="st0"` et rangent couleurs,
    tailles et `display:none` dans `<style>`. Chaque règle qui vise un
    élément est recopiée en tête de son attribut `style`, dans l'ordre CSS :
    le reste du lecteur n'a pas à le savoir. Sélecteurs lus : type, `*`,
    classe, identifiant, et leur descendance. `incomplet` : une règle de
    couleur n'a pas pu être lue, et l'on ne sait plus ce qui se voit."""

    _SIMPLE = re.compile(r'(\*|[\w-]+)?((?:[.#][\w-]+)*)$')

    def __init__(self, racine) -> None:
        self.par_cle: dict = {}
        self.nombre = 0
        self.incomplet = False
        texte = '\n'.join(''.join(e.itertext()) for e in racine.iter()
                          if _tag(e) == 'style')
        if not texte.strip():
            return
        texte = re.sub(r'/\*.*?\*/|<!--|-->', ' ', texte, flags=re.DOTALL)
        self._lit(texte)
        parents = {c: p for p in racine.iter() for c in p}
        for e in racine.iter():
            self._pose(e, parents)

    def _lit(self, texte: str) -> None:
        i = 0
        while True:
            a = texte.find('{', i)
            if a < 0:
                break
            tete = texte[i:a]
            if ';' in tete:                      # @import, @charset
                self.incomplet |= '@import' in tete
                tete = tete.rsplit(';', 1)[1]
            tete, niveau, b = tete.strip(), 1, a + 1
            while b < len(texte) and niveau:
                niveau += {'{': 1, '}': -1}.get(texte[b], 0)
                b += 1
            corps, i = texte[a + 1:b - 1 if not niveau else b], b
            if tete.startswith('@'):
                if tete.split() in (['@media', 'screen'], ['@media', 'all']):
                    self._lit(corps)
                elif tete.startswith(('@media', '@supports', '@layer')):
                    self.incomplet |= 'fill' in corps or 'stroke' in corps
                continue
            for selecteur in tete.split(','):
                self._range(selecteur, corps)

    def _range(self, selecteur: str, corps: str) -> None:
        suite = []
        for mot in selecteur.replace('>', ' > ').split():
            m = self._SIMPLE.match(mot)
            if mot == '>':
                suite.append('>')
            elif m:
                noms = re.findall(r'[.#][\w-]+', m.group(2))
                suite.append((m.group(1) or '*',
                              frozenset(n[1:] for n in noms if n[0] == '.'),
                              frozenset(n[1:] for n in noms if n[0] == '#')))
            else:
                suite = []
                break
        if not suite or suite[-1] == '>':
            self.incomplet |= 'fill' in corps or 'stroke' in corps
            return
        simples = [s for s in suite if s != '>']
        poids = (sum(len(s[2]) for s in simples),
                 sum(len(s[1]) for s in simples),
                 sum(s[0] != '*' for s in simples), self.nombre)
        self.nombre += 1
        tag, classes, ids = suite[-1]
        cle = ('#' + min(ids) if ids else '.' + min(classes) if classes
               else tag)
        self.par_cle.setdefault(cle, []).append((poids, suite, corps))

    def _vise(self, e, suite: list, parents: dict) -> bool:
        if suite[-1] == '>':                     # « a > > b » ne vise rien
            return False
        tag, classes, ids = suite[-1]
        if (tag not in ('*', _tag(e)) or not ids <= {e.get('id')}
                or not classes <= set((e.get('class') or '').split())):
            return False
        reste = suite[:-1]
        if not reste:
            return True
        direct = reste[-1] == '>'
        reste = reste[:-1] if direct else reste
        parent = parents.get(e)
        while reste and parent is not None:
            if self._vise(parent, reste, parents):
                return True
            parent = None if direct else parents.get(parent)
        return False

    def _pose(self, e, parents: dict) -> None:
        cles = ['*', _tag(e), '#' + (e.get('id') or '')]
        cles += {'.' + c for c in (e.get('class') or '').split()}
        regles = sorted((r for c in cles for r in self.par_cle.get(c, ())
                         if self._vise(e, r[1], parents)),
                        key=lambda r: r[0])
        if not regles:
            return
        decl = [d for r in regles for d in r[2].split(';')]
        propre = (e.get('style') or '').split(';')
        fort = [d for d in decl if '!important' in d]
        e.set('style', ';'.join(
            [d for d in decl if '!important' not in d] + propre + fort))


def _hidden(props: dict) -> bool:
    """Vrai si l'élément ne s'affiche pas — et ne doit donc pas se graver.

    Un calque masqué d'Inkscape porte `style="display:none"`. Le lecteur
    l'importait comme le reste, et le dessin partait à la machine avec ce
    que son auteur avait caché.
    """
    return (props.get('display', '').strip().lower() == 'none'
            or props.get('visibility', '').strip().lower()
            in ('hidden', 'collapse'))


def _font_size(valeur: str, parent: float = 16.0) -> float:
    """Une taille de police CSS, en unités utilisateur (pixels)."""
    texte = str(valeur or '').strip().lower()
    if not texte or texte == 'inherit':
        return parent
    if texte in _TAILLES_NOMMEES:
        return _TAILLES_NOMMEES[texte]
    nombres = _numbers(texte)
    if not nombres:
        return parent
    n = nombres[0]
    if texte.endswith('%'):
        return parent * n / 100.0
    if texte.endswith('em'):
        return parent * n
    for unite, facteur in _PX.items():
        if texte.endswith(unite):
            return n * facteur
    return n


#: Familles génériques de CSS, et ce qu'un navigateur met sous Windows.
_GENERIQUES = {'sans-serif': 'Arial', 'serif': 'Times New Roman',
               'monospace': 'Consolas', 'system-ui': 'Segoe UI',
               'ui-sans-serif': 'Segoe UI', 'ui-monospace': 'Consolas'}

#: Ligne de base demandée : de combien descendre, en cadratins.
_BASES = {'middle': 0.26, 'central': 0.35, 'hanging': 0.73,
          'text-before-edge': 0.9, 'text-top': 0.9}


def _police_css(props: dict, ask, rapport: dict) -> str:
    """La première police installée de la liste `font-family`.

    Une police nommée puis absente se demande, comme ailleurs ; sans
    réponse, la famille générique de la liste la remplace, et le bilan le
    dit."""
    from . import fontmap
    poids = props.get('font-weight', '').strip().lower()
    penche = props.get('font-style', '').strip().lower()
    graisse = (' Bold' * (poids in ('bold', 'bolder')
                          or (poids.isdigit() and int(poids) >= 600))
               + ' Italic' * penche.startswith(('italic', 'oblique')))
    noms = [n.strip().strip('\'"').strip()
            for n in props.get('font-family', '').split(',')]
    noms = [n for n in noms if n] or ['sans-serif']
    secours = None
    for nom in noms:
        generique = _GENERIQUES.get(nom.lower())
        police, exact = fontmap.resolve(generique or nom, graisse=graisse)
        if exact and generique is None:
            return police
        if generique:
            secours = police
            break
    if noms[0].lower() in _GENERIQUES:
        return secours
    police, exact = fontmap.resolve(noms[0], ask=ask, graisse=graisse)
    if exact:
        return police
    rapport['police_substituee'][noms[0]] = (
        rapport['police_substituee'].get(noms[0], 0) + 1)
    return secours or police


class _Voie:
    """Le tracé qu'un `textPath` suit, mesuré de bout en bout."""

    def __init__(self, traces: list[G.Polyline], element, cible,
                 taille: float) -> None:
        self.segments: list[tuple] = []
        self.longueur = 0.0
        for trace in traces:
            for (x0, y0), (x1, y1) in zip(trace, trace[1:]):
                n = math.hypot(x1 - x0, y1 - y0)
                if n > 0:
                    self.segments.append((self.longueur, n, x0, y0,
                                          (x1 - x0) / n, (y1 - y0) / n))
                    self.longueur += n
        # où commence le texte : une longueur, ou une part du tracé
        brut = element.get('startOffset', '')
        depart = (_numbers(brut) or [0.0])[0]
        if brut.strip().endswith('%'):
            self.depart = self.longueur * depart / 100.0
        else:
            voulue = (_numbers(cible.get('pathLength', '')) or [0.0])[0]
            self.depart = (_font_size(brut, taille) if depart else 0.0) * (
                self.longueur / voulue if voulue > 0 else 1.0)

    def en(self, s: float):
        """`(x, y, cos, sin)` à la distance `s`, ou None hors du tracé."""
        if not self.segments or not 0.0 <= s <= self.longueur:
            return None
        rang = bisect.bisect_right(self.segments, s, key=lambda v: v[0]) - 1
        avant, _n, x, y, c, d = self.segments[max(0, rang)]
        return x + c * (s - avant), y + d * (s - avant), c, d


def _text_polylines(enfant, tolerance: float, ask, rapport: dict,
                    props: dict | None = None,
                    reemplois: _Reemplois | None = None,
                    vue: tuple = (0.0, 0.0)) -> list[G.Polyline]:
    """Contours d'un `<text>`, dans le repère local de l'élément.

    Le texte se lit caractère par caractère, comme le veut la norme : `x`,
    `y`, `dx` et `dy` sont des listes, une valeur par caractère, et un
    `tspan` l'emporte sur son parent. Un `x` ou un `y` donné ouvre un
    nouveau bloc, que `text-anchor` cale à part ; sans position, la suite
    continue derrière. Les caractères voisins de même style sont tracés
    ensemble.

    **Les glyphes sont retournés** : un contour de police monte, un SVG
    descend, et le repère entier est retourné à la fin. Ajoutés tels
    quels, les glyphes sortaient la tête en bas, pendus sous leur ligne
    de base.
    """
    from . import textvec

    lettres: list[tuple[str, int]] = []          # (caractère, style)
    styles: list[dict] = []
    places: dict = {'x': {}, 'y': {}, 'dx': {}, 'dy': {}}
    tourne: dict[int, float] = {}                # angle propre, par caractère
    tendues: list[tuple] = []                    # (début, fin, longueur, étiré)
    hausses: list[float] = []                    # `baseline-shift`, par style
    voies: list[_Voie | None] = []               # le tracé suivi, par style

    def texte(brut: str, style: int) -> None:
        garde = styles[style].get('white-space', '').startswith('pre')
        for c in brut or '':
            if c in ' \t\r\n':
                if not garde and (not lettres or lettres[-1][0] == ' '):
                    continue                     # les blancs se résument
                c = ' '
            for d in casse(c, style):
                lettres.append((d, style))

    def casse(c: str, style: int) -> str:
        voulue = styles[style].get('text-transform', '').strip().lower()
        if voulue == 'uppercase' or (
                voulue == 'capitalize'
                and not (lettres and (lettres[-1][0].isalnum()
                                      or lettres[-1][0] in '\'’'))):
            return c.upper()
        return c.lower() if voulue == 'lowercase' else c

    def voie_de(element, parent: dict) -> _Voie | None:
        cible = (reemplois.cible(element)[0] if reemplois is not None
                 else None)
        if cible is None:
            return None
        # aplati fin : c'est lui qui donne l'angle de chaque lettre
        corps = _font_size(_props(element, parent).get('font-size'))
        traces = shape_polylines(_tag(cible), _cotes(cible, corps, vue),
                                 tolerance / 10)
        pose = _transformation(cible, corps, vue, lambda: traces)
        voie = _Voie([[mat_apply(pose, x, y) for x, y in t] for t in traces],
                     element, cible, corps)
        return voie if voie.segments else None

    def descend(element, parent: dict | None,
                voie: _Voie | None = None, hausse: float = 0.0) -> None:
        p = _props(element, parent)
        if _hidden(p):
            return
        corps = _font_size(p.get('font-size'))
        decale = p.get('baseline-shift', '').strip().lower()
        hausse += (corps * 0.56 * (1 if decale == 'super' else -1)
                   if decale in ('super', 'sub') else
                   _mesure(decale, corps, corps) or 0.0)
        styles.append(p)
        voies.append(voie)
        hausses.append(hausse)
        style, debut = len(styles) - 1, len(lettres)
        texte(element.text, style)
        for e in element:
            if _tag(e) in ('tspan', 'a'):
                descend(e, p, voie, hausse)
            elif _tag(e) == 'textPath':
                suivie = voie_de(e, p)
                if suivie is None:
                    rapport['textes'] += 1       # tracé introuvable : dit
                else:
                    descend(e, p, suivie, hausse)
            texte(e.tail, style)
        for nom, valeurs in places.items():
            part = _part(vue, nom[-1] == 'y')
            for i, v in enumerate(_COTES.findall(element.get(nom, ''))):
                if debut + i < len(lettres):
                    valeurs.setdefault(debut + i,
                                       _mesure(v, corps, part) or 0.0)
        angles = _numbers(element.get('rotate', ''))
        if any(angles):
            # le dernier angle vaut pour toutes les lettres qui restent
            for i in range(debut, len(lettres)):
                tourne.setdefault(i, angles[min(i - debut, len(angles) - 1)])
        voulue = _mesure(element.get('textLength'), corps, _part(vue, 0))
        if voulue and voulue > 0 and len(lettres) > debut and voie is None:
            tendues.append((debut, len(lettres), voulue, element.get(
                'lengthAdjust') == 'spacingAndGlyphs'))

    descend(enfant, props)
    if lettres and lettres[-1][0] == ' ' and not styles[
            lettres[-1][1]].get('white-space', '').startswith('pre'):
        lettres.pop()
    if not any(c.strip() for c, _ in lettres):
        return []

    faits: dict = {}

    def style_de(n: int) -> tuple:
        """`(police, hauteur de capitale, entre-lettres, base, crénée,
        entre-mots)`."""
        if n not in faits:
            p = styles[n]
            taille = _font_size(p.get('font-size'), 16.0)
            police = _police_css(p, ask, rapport)
            ecart = p.get('letter-spacing', '')
            ecart = _font_size(ecart, taille) if _numbers(ecart) else 0.0
            # `font-size` est un cadratin ; `outline` attend une hauteur de
            # capitale. Sans la conversion, le texte sortait 40 % trop grand.
            faits[n] = (police, taille * textvec.em_ratio(police), ecart,
                        taille * _BASES.get(p.get('dominant-baseline', ''),
                                            0.0) - hausses[n],
                        p.get('font-kerning', '').strip().lower() != 'none',
                        _mesure(p.get('word-spacing'), taille, taille) or 0.0)
        return faits[n]

    # blocs : [ancre, début, fin, [[rang, texte, x, y, capitale, police, voie,
    # avance, crénée, étirement]]] ; le long d'un tracé, x est une distance et
    # y un écart
    blocs: list[list] = []
    cx = cy = 0.0
    suivie = None
    # une longueur imposée se répartit lettre par lettre
    seules = bool(tendues)
    i = 0
    while i < len(lettres):
        n = lettres[i][1]
        police, capitale, ecart, base, serre, mots = style_de(n)
        pose = [places[k].get(i) for k in ('x', 'y', 'dx', 'dy')]
        voie, quitte = voies[n], suivie
        suivie = voie
        if voie is not None:
            # `x` compte depuis le départ ; `y` n'a pas de sens
            if voie is not quitte:
                cx, cy = voie.depart, 0.0
            pose[1] = None
            if pose[0] is not None:
                pose[0] += voie.depart
        elif quitte is not None:
            cx, cy = quitte.en(quitte.longueur)[:2]
        cx, cy = (c if v is None else v for c, v in zip((cx, cy), pose))
        if (not blocs or voie is not quitte or pose[0] is not None
                or pose[1] is not None):
            blocs.append([styles[n].get('text-anchor', 'start').strip(),
                          cx, cx, []])
        cx, cy = cx + (pose[2] or 0.0), cy + (pose[3] or 0.0)
        j = i + 1
        while (j < len(lettres) and lettres[j][1] == n and not ecart
               and voie is None and not mots and not seules
               and not tourne
               and not any(j in v for v in places.values())):
            j += 1
        mot = ''.join(c for c, _ in lettres[i:j])
        avance = textvec.advance_width(mot, capitale, police, kern=serre)
        if (serre and j < len(lettres) and voies[lettres[j][1]] is voie
                and j not in places['x'] and j not in places['y']
                and style_de(lettres[j][1])[:2] == (police, capitale)):
            # la paire se lit aussi d'un `tspan` au suivant
            avance += textvec.kerning(mot[-1], lettres[j][0], capitale,
                                      police)
        avance += mots * mot.count(' ')
        blocs[-1][3].append([i, mot, cx, cy + base, capitale, police, voie,
                             avance, serre, 1.0])
        cx += avance + ecart
        blocs[-1][2] = cx
        i = j

    for debut, fin, voulue, etire in tendues:
        for bloc in blocs:
            la = [s for s in bloc[3] if debut <= s[0] < fin]
            if len(la) != fin - debut:
                continue                         # coupée par une position
            a = la[0][2]
            reste = voulue - (la[-1][2] + la[-1][7] - a
                              + style_de(lettres[fin - 1][1])[2])
            k = voulue / (voulue - reste) if voulue - reste > 0 else 1.0
            pas = reste / (len(la) - 1) if len(la) > 1 else 0.0
            for i, s in enumerate(la):
                if etire:
                    s[2], s[7], s[9] = a + (s[2] - a) * k, s[7] * k, s[9] * k
                else:
                    s[2] += pas * i
            # ce qui suit recule d'autant — d'un pas de plus si l'on espace,
            # la norme ayant compté chaque lettre
            suite = reste if etire else pas * len(la)
            for s in bloc[3]:
                s[2] += suite * (s[0] >= fin)
            bloc[2] += (reste if etire else pas * (len(la) - 1)) if (
                la[-1] is bloc[3][-1]) else suite

    out: list[G.Polyline] = []
    for ancre, debut, fin, suites in blocs:
        decale = {'middle': (debut - fin) / 2, 'end': debut - fin}.get(
            ancre, 0.0)
        for (rang, mot, x, y, capitale, police, voie, avance, serre,
             large) in suites:
            if not mot.strip():
                continue
            pose = None
            angle = math.radians(tourne.get(rang, 0.0))
            co, si = math.cos(angle), math.sin(angle)
            if voie is not None:
                # chaque lettre se pose par son milieu, et tourne avec le
                # tracé ; celle dont le milieu tombe à côté ne se voit pas
                pose = voie.en(x + decale + avance / 2)
                if pose is None:
                    continue
            for poly in textvec.outline(mot, capitale, police,
                                        tolerance_mm=tolerance,
                                        kern=serre):
                if pose is not None:
                    ox, oy, c, s = pose
                    out.append([(ox + (px - avance / 2) * c - (y - py) * s,
                                 oy + (px - avance / 2) * s + (y - py) * c)
                                for px, py in poly])
                    continue
                if angle or large != 1.0:
                    out.append([(x + decale + px * large * co + py * si,
                                 y + px * large * si - py * co)
                                for px, py in poly])
                    continue
                out.append([(px + x + decale, y - py) for px, py in poly])
    return out


class _Reemplois:
    """Les éléments qu'un `use` peut appeler, et ceux en cours.

    Un clone d'Inkscape, un symbole, un texte sorti de `pdf2svg` ou de
    Cairo : le tracé est écrit une fois, et posé par des `use`. `reste`
    borne leur nombre : dix `use` de dix `use`, dix fois de suite, font dix
    milliards de copies dans un fichier d'un kilooctet.
    """

    def __init__(self, racine) -> None:
        self.par_id: dict = {}
        for e in racine.iter():
            if e.get('id'):
                self.par_id.setdefault(e.get('id'), e)
        self.en_cours: list[str] = []
        self.reste = 100_000
        #: faux si l'on ne sait pas ce qui se voit : tout est gardé
        self.trie = True
        self.invisibles: list = []
        #: boîtes d'éléments en cours de calcul, l'une dans l'autre
        self.boites = 0
        #: boîte de chaque découpe (`clipPath`), dans son repère
        self.decoupes: dict = {}
        #: vrai quand l'élément qui vient est déjà en train d'être découpé
        self.decoupe = False
        #: la fenêtre : ce que valent cent pour cent
        boite = _numbers(racine.get('viewBox', ''))
        self.vue = (tuple(boite[2:4]) if len(boite) >= 4 else tuple(
            _length_mm(racine.get(n, '')) / PX_TO_MM
            for n in ('width', 'height')))

    def cible(self, element):
        """L'élément appelé et son nom, ou `(None, '')`."""
        lien = element.get('href') or next(
            (v for k, v in element.attrib.items() if k.endswith('}href')), '')
        nom = lien.strip()[1:] if lien.strip().startswith('#') else ''
        trouve = self.par_id.get(nom)
        if (trouve is None or nom in self.en_cours or self.reste <= 0
                or len(self.en_cours) >= 32
                or (_tag(trouve) in _SKIP and _tag(trouve) != 'symbol')):
            return None, ''
        self.reste -= 1
        return trouve, nom

    @staticmethod
    def cadre(element, symbole, taille: float, vue: tuple) -> tuple:
        """La matrice qui loge la `viewBox` d'un symbole dans son `use`, et
        la fenêtre que voit son contenu."""
        cotes, qui = [], _cotes(element, taille, vue)
        sien = _cotes(symbole, taille, vue)
        for i, nom in enumerate(('width', 'height')):
            n = _mesure(qui.get(nom) or sien.get(nom), taille, vue[i])
            cotes.append(vue[i] if n is None else n)
        boite = _numbers(symbole.get('viewBox', ''))
        if len(boite) < 4 or boite[2] <= 0 or boite[3] <= 0:
            return IDENTITY, tuple(cotes)
        if cotes[0] <= 0 or cotes[1] <= 0:
            return IDENTITY, tuple(boite[2:4])
        return (_loge(*cotes, boite, symbole.get('preserveAspectRatio', '')),
                tuple(boite[2:4]))


def _pose_de(element, taille: float, vue: tuple) -> tuple:
    """La place d'un `use` ou d'un `svg` posé dans un autre."""
    cotes = _cotes(element, taille, vue)
    return (1.0, 0.0, 0.0, 1.0,
            _mesure(cotes.get('x'), taille, vue[0]) or 0.0,
            _mesure(cotes.get('y'), taille, vue[1]) or 0.0)


def _choisi(switch) -> list:
    """L'enfant qu'un `switch` montre : le premier dont les conditions sont
    remplies. Un `foreignObject` — du HTML, chez draw.io — ne se lit pas :
    c'est le suivant, prévu pour ce cas, qui sert."""
    enfants = [e for e in switch
               if _tag(e) and _tag(e) not in _SKIP + ('foreignObject',)]
    for e in enfants:
        langues = e.get('systemLanguage')
        if not e.get('requiredExtensions') and (
                langues is None or any(
                    m.strip().lower().startswith('fr')
                    for m in langues.split(','))):
            return [e]
    return enfants[:1]


#: Ce qui dépasse d'une découpe de moins que cette part ne compte pas.
_MARGE_DECOUPE = 0.01


def _boite_decoupe(valeur: str, tolerance: float, rapport: dict,
                   reemplois: _Reemplois, vue: tuple) -> tuple | None:
    """La boîte d'un `clip-path: url(#…)`, ou rien si elle n'est pas sûre."""
    lien = re.match(r'url\(\s*["\']?#([^"\')]*)["\']?\s*\)', valeur.strip())
    cible = reemplois.par_id.get(lien[1].strip()) if lien else None
    if (cible is None or _tag(cible) != 'clipPath'
            or cible.get('clipPathUnits') == 'objectBoundingBox'):
        return None
    cle = (lien[1].strip(), vue)
    if cle not in reemplois.decoupes:
        reemplois.decoupes[cle] = None           # une découpe d'elle-même
        if reemplois.boites >= 3:
            return None
        props, dedans = _props(cible), []
        reemplois.boites += 1
        n = len(reemplois.invisibles)
        _walk(cible, _transformation(
            cible, _font_size(props.get('font-size')), vue, lambda: []),
            tolerance, dedans, dict(rapport, police_substituee={}), None,
            props, reemplois, vue)
        reemplois.boites -= 1
        dedans += reemplois.invisibles[n:]
        del reemplois.invisibles[n:]
        reemplois.decoupes[cle] = G.bounds(dedans) if dedans else None
    return reemplois.decoupes[cle]


def _rogne(boite: tuple, matrice, out: list, n: int, rapport: dict,
           reemplois: _Reemplois) -> None:
    """Écarte de `out[n:]` les tracés hors de la découpe.

    Seule la boîte de la découpe compte : ce qui est écarté ne se voit
    sûrement pas. Ce qui dépasse en partie reste entier, et se signale.
    """
    coins = [mat_apply(matrice, x, y)
             for x in boite[::2] for y in boite[1::2]]
    x0, y0, x1, y1 = G.bounds([coins])
    marge = _MARGE_DECOUPE * max(x1 - x0, y1 - y0)
    x0, y0, x1, y1 = x0 - marge, y0 - marge, x1 + marge, y1 + marge
    gardes = []
    for poly in filter(None, out[n:]):
        a, b, c, d = G.bounds([poly])
        if c < x0 or a > x1 or d < y0 or b > y1:
            reemplois.invisibles.append(poly)
            rapport['rognes'] += 1
            continue
        rapport['depassent'] += a < x0 or b < y0 or c > x1 or d > y1
        gardes.append(poly)
    out[n:] = gardes


def _walk(element, matrice, tolerance: float, out: list, rapport: dict,
          ask=None, props: dict | None = None,
          reemplois: _Reemplois | None = None,
          vue: tuple | None = None) -> None:
    if vue is None:
        vue = reemplois.vue if reemplois is not None else (0.0, 0.0)
    for enfant in element:
        tag = _tag(enfant)
        if tag in _SKIP:
            continue
        mes_props = _props(enfant, props)
        # `display:none` masque l'élément **et tout ce qu'il contient** —
        # c'est ainsi qu'Inkscape cache un calque
        if mes_props.get('display', '').strip().lower() == 'none':
            rapport['masques'] = rapport.get('masques', 0) + 1
            continue
        corps = _font_size(mes_props.get('font-size'))

        def contenu(enfant=enfant, tag=tag, corps=corps, props=mes_props):
            if tag not in _GROUPS:
                return shape_polylines(tag, _cotes(enfant, corps, vue),
                                       tolerance)
            dedans: list = []
            if reemplois is None or reemplois.boites >= 3:
                return dedans                    # boîtes dans des boîtes
            reemplois.boites += 1
            n = len(reemplois.invisibles)
            _walk(_choisi(enfant) if tag == 'switch' else enfant, IDENTITY,
                  tolerance, dedans, dict(rapport, police_substituee={}),
                  None, props, reemplois, vue)
            reemplois.boites -= 1
            dedans += reemplois.invisibles[n:]
            del reemplois.invisibles[n:]
            return dedans

        locale = mat_mul(_transformation(enfant, corps, vue, contenu),
                         matrice)
        if reemplois is not None:
            libre, reemplois.decoupe = not reemplois.decoupe, False
            if (libre and reemplois.trie and tag != 'svg'
                    and mes_props.get('clip-path')):
                boite = _boite_decoupe(mes_props['clip-path'], tolerance,
                                       rapport, reemplois, vue)
                if boite is not None:
                    n, reemplois.decoupe = len(out), True
                    _walk((enfant,), matrice, tolerance, out, rapport, ask,
                          props, reemplois, vue)
                    _rogne(boite, locale, out, n, rapport, reemplois)
                    continue
        if tag in _GROUPS:
            if tag == 'svg' and reemplois is not None:
                # un dessin posé dans un autre a sa place et sa `viewBox`
                cadre, sa_vue = reemplois.cadre(enfant, enfant, corps, vue)
                locale = mat_mul(mat_mul(cadre, _pose_de(enfant, corps, vue)),
                                 locale)
            _walk(_choisi(enfant) if tag == 'switch' else enfant, locale,
                  tolerance, out, rapport, ask, mes_props, reemplois,
                  sa_vue if tag == 'svg' and reemplois is not None else vue)
            continue
        sortie = out
        if (reemplois is not None and reemplois.trie and tag != 'use'
                and _invisible(tag, mes_props)):
            sortie = reemplois.invisibles
        if _hidden(mes_props) and tag != 'text':
            rapport['masques'] = rapport.get('masques', 0) + 1
            continue
        if tag == 'text':
            contours = _text_polylines(enfant, tolerance, ask, rapport,
                                       props, reemplois, vue)
            if not contours:
                rapport['textes'] += 1
            else:
                rapport['invisibles'] += sortie is not out
                for poly in contours:
                    sortie.append([mat_apply(locale, px, py) for px, py in poly])
            continue
        if tag == 'tspan':
            rapport['textes'] += 1
            continue
        if tag == 'image':
            rapport['images'] += 1
            continue
        if tag == 'use':
            cible, nom = (reemplois.cible(enfant) if reemplois is not None
                          else (None, ''))
            if cible is None:
                # introuvable, dans un autre fichier, ou qui s'appelle
                # lui-même : signalé plutôt que tu
                rapport['usages'] += 1
                continue
            locale = mat_mul(_pose_de(enfant, corps, vue), locale)
            sa_vue = vue
            if _tag(cible) == 'symbol':
                cadre, sa_vue = reemplois.cadre(enfant, cible, corps, vue)
                locale = mat_mul(cadre, locale)
                mes_props = _props(cible, mes_props)
                suite = cible
            else:
                suite = (cible,)
            reemplois.en_cours.append(nom)
            _walk(suite, locale, tolerance, out, rapport, ask, mes_props,
                  reemplois, sa_vue)
            reemplois.en_cours.pop()
            continue
        formes = shape_polylines(tag, _cotes(enfant, corps, vue), tolerance)
        rapport['invisibles'] += bool(formes) and sortie is not out
        for poly in formes:
            sortie.append([mat_apply(locale, x, y) for x, y in poly])


#: Inkscape a compté 90 pixels par pouce jusqu'à la version 0.92.
ANCIEN_PPP = 90.0

#: Rapport entre l'ancienne définition et celle d'aujourd'hui.
FACTEUR_90 = 96.0 / ANCIEN_PPP


def _vieux_pixels(racine, echelle: float) -> str:
    """Avertit si le fichier a été tracé à 90 pixels par pouce.

    Inkscape a changé de définition en 0.92 (2017) : 90 pixels par pouce
    avant, 96 après. Un dessin plus ancien, dont les tailles sont en
    pixels nus, sort **6,25 % trop petit** — un carré de 100 mm en fait
    93,75. C'est assez peu pour passer inaperçu à l'écran, et bien assez
    pour mettre une pièce au rebut.

    On ne corrige pas d'office : on ne devine pas à la place de
    quelqu'un. On le dit, et le dialogue d'import laisse choisir
    l'échelle.
    """
    if abs(echelle - PX_TO_MM) > 1e-12:
        return ''                     # une unité physique était déclarée
    version = ''
    for cle, valeur in racine.attrib.items():
        if str(cle).split('}')[-1] == 'version' and 'inkscape' in str(cle):
            version = str(valeur)
            break
    if not version:
        return ''
    morceaux = version.split('.')
    try:
        majeur, mineur = int(morceaux[0]), int(morceaux[1])
    except (IndexError, ValueError):
        return ''
    if (majeur, mineur) >= (0, 92):
        return ''
    grossir = f'{(FACTEUR_90 - 1) * 100:.2f}'.replace('.', ',')
    return (f'Tracé avec Inkscape {version}, qui comptait '
            f'{ANCIEN_PPP:g} pixels par pouce au lieu de 96. Sans unité '
            f'déclarée, ce dessin sort 6,25 % trop petit ; le rétablir '
            f'demande donc de le grossir de {grossir} %. Le plus sûr est '
            f'de le réenregistrer depuis un Inkscape récent, qui inscrira '
            f'des unités explicites.')


def _document_scale(racine) -> tuple[float, str]:
    """Combien de millimètres vaut une unité utilisateur.

    1. `width` ou `height` **et** `viewBox` — leur rapport donne
       l'échelle exacte, et c'est ce qu'écrivent Inkscape et Illustrator ;
       une cote nue est en pixels CSS, 1/96 de pouce ;
    2. sinon, l'unité est le pixel CSS, faute de mieux.
    """
    boite = _numbers(racine.get('viewBox', ''))
    largeur_mm = _length_mm(racine.get('width', ''))
    hauteur_mm = _length_mm(racine.get('height', ''))

    choix = [(mm / n, f'{mm:g} mm pour {n:g} unités')
             for mm, n in zip((largeur_mm, hauteur_mm), boite[2:4])
             if mm > 0 and n > 0]
    if choix:
        # des proportions qui ne suivent pas la `viewBox` : le dessin tient
        # entier dans la page, comme à l'écran ; déformé, il suit la largeur
        cale = racine.get('preserveAspectRatio', '').split()
        if len(choix) < 2 or 'none' in cale:
            return choix[0]
        if abs(choix[0][0] - choix[1][0]) < 1e-3 * choix[0][0]:
            # d'accord à l'arrondi près : la cote qui porte une unité
            brut = str(racine.get('width', '')).strip().lower()
            return choix[brut.endswith('px')
                         or brut.rstrip('0123456789. ') == '']
        return (max if 'slice' in cale else min)(choix)
    return (PX_TO_MM, 'unités en pixels CSS (1/96 de pouce)')
