"""Import DXF / DXF import.

S'appuie sur **ezdxf** pour lire le fichier, puis aplatit toutes les
entités géométriques en polylignes millimétriques.

Choix de conception :

* **un tracé par calque.** Dans un DXF de production, les calques séparent
  presque toujours ce qui doit être marqué de ce qui doit être découpé.
  Importer calque par calque permet d'affecter une recette différente à
  chacun sans avoir à redécouper la géométrie à la main.
* **les blocs sont éclatés** (`virtual_entities`), y compris imbriqués :
  ce qui est visible dans le DXF est ce qui est gravé.
* **le texte est rendu en contours**, via `textvec` et la police
  déclarée par le style DXF — ou une substitution choisie par
  l'utilisateur si elle n'est pas sur ce poste (voir `fontmap`). La
  forme des lettres peut donc différer de ce que le concepteur voyait ;
  le contenu et la position, non.
"""
from __future__ import annotations

import math
import pathlib
import re
from typing import NamedTuple

# `ezdxf` n'est chargé qu'à la première lecture d'un DXF : son
# importation coûtait 1,2 s — numpy compris — à **chaque** démarrage de
# TauDrive, la moitié du chargement de l'application, pour un import de
# dessin qui n'arrive pas toujours.
from .geometry import Polyline, bounds
from .model import Path, Recipe, default_recipe
from .avale import avale

#: Facteur de conversion vers le millimètre, par code $INSUNITS.
INSUNITS_TO_MM = {
    0: 1.0,        # sans unité : on suppose des millimètres
    1: 25.4,       # pouces
    2: 304.8,      # pieds
    3: 1609344.0,  # miles
    4: 1.0,        # millimètres
    5: 10.0,       # centimètres
    6: 1000.0,     # mètres
    7: 1e6,        # kilomètres
    # 8 et 9 étaient pris pour des microns et des mils, à 0,0254 et
    # 0,001 : un dessin en mils arrivait 25 fois trop petit, un en
    # micropouces 1 000 fois trop grand. Codes d'AutoCAD, relus sur
    # `ezdxf.units`.
    8: 2.54e-5,    # micropouces
    9: 0.0254,     # mils, millièmes de pouce
    10: 914.4,     # yards
    11: 1e-7,      # ångströms
    12: 1e-6,      # nanomètres
    13: 1e-3,      # microns
    14: 100.0,     # décimètres
    15: 1e4,       # décamètres
    16: 1e5,       # hectomètres
    # au-delà — gigamètres, unités astronomiques, années-lumière,
    # parsecs —, aucun dessin à graver : des millimètres, comme sans unité
}

#: Un nombre d'un code de mise en forme, suivi de `x` s'il multiplie.
_RE_NOMBRE = re.compile(r'\s*([+-]?(?:\d+\.?\d*|\.\d+))(x?)', re.IGNORECASE)

#: Entités dont on sait extraire un tracé.
GEOMETRIC = ('LINE', 'LWPOLYLINE', 'POLYLINE', 'CIRCLE', 'ARC', 'ELLIPSE',
             'SPLINE', 'HELIX', 'SOLID', 'TRACE', 'HATCH')

#: Entités qui ne portent pas leur géométrie mais renvoient à un bloc.
#: Éclatées comme un INSERT — voir `_iter_entities`.
#:
#: L'ACAD_TABLE est le tableau d'un cartouche : il se développe en ses
#: filets et ses textes de cellule. L'OLE2FRAME n'y est **pas** — c'est
#: un objet incorporé (une image, un tableur), sans géométrie à en
#: tirer ; `ezdxf` ne lui offre d'ailleurs pas `virtual_entities`.
EXPLODED = ('INSERT', 'DIMENSION', 'LEADER', 'MULTILEADER', 'ACAD_TABLE')

#: Points de définition d'une cotation : ils marquent les origines de
#: mesure et ne se gravent **jamais**. AutoCAD ne les trace pas non plus
#: — ils vivent sur un calque `Defpoints` qui n'est pas imprimé. Les
#: compter comme « non géré » ferait un compte rendu bavard et faux.
SILENT = ('POINT', 'VIEWPORT', 'ATTDEF')

#: Entités volontairement ignorées, comptées pour le rapport.
#:
#: Il n'en reste qu'une. TEXT et MTEXT sont rendus en contours ; les
#: cotations, lignes de repère et blocs sont éclatés. L'ATTRIB reste
#: dehors parce qu'il double presque toujours le TEXT visible qui
#: l'accompagne — le graver marquerait la pièce deux fois.
IGNORED_TEXT = ('ATTRIB',)


#: Une section sans fin : rendre ce qui reste passerait pour le dessin.
TRONQUE = ("fichier DXF incomplet : il s'arrête avant la fin du dessin. "
           'À réexporter, ou à copier de nouveau.')


class DxfError(RuntimeError):
    """Fichier illisible ou sans géométrie exploitable."""


class Cancelled(RuntimeError):
    """L'opérateur a interrompu la lecture en cours.

    Distinct de `DxfError` : rien n'a échoué, on a simplement arrêté. Le
    dire par une exception plutôt que par un retour vide évite d'avoir à
    tester le résultat à chaque étage — et évite surtout d'annoncer
    « fichier illisible » à qui vient de presser *Annuler*.
    """


#: Libellés des unités, pour l'interface.
UNIT_CHOICES = (('millimètre', 1.0), ('centimètre', 10.0),
                ('mètre', 1000.0), ('pouce', 25.4))


class ImportReport:
    """Ce qui a été lu, et ce qui ne l'a pas été."""

    def __init__(self) -> None:
        self.units_mm: float = 1.0
        self.declared_units_mm: float = 1.0
        self.units_overridden: bool = False
        self.layers: dict[str, int] = {}
        self.skipped_text: int = 0
        self.skipped_other: dict[str, int] = {}
        #: Entités **gérées** mais sans longueur — une polyligne d'un seul
        #: sommet, un arc de rayon nul. Elles étaient comptées « non
        #: gérées », ce qui laissait croire qu'un type entier manquait ;
        #: ce sont des points isolés, qui n'ont rien à graver.
        self.skipped_empty: dict[str, int] = {}
        #: Remarques sur la lecture — une cote suspecte, une convention
        #: d'origine qui ne se voit pas dans la géométrie.
        self.notes: list[str] = []
        #: Texte rendu avec une police de substitution plutôt que la
        #: police déclarée : {nom déclaré: nombre d'entités}.
        self.font_substitutions: dict[str, int] = {}
        self.polylines: int = 0
        self.extent: tuple[float, float, float, float] | None = None

    def size_mm(self) -> tuple[float, float]:
        if not self.extent:
            return (0.0, 0.0)
        x1, y1, x2, y2 = self.extent
        return (x2 - x1, y2 - y1)

    def fits(self, field_w: float, field_h: float) -> bool:
        w, h = self.size_mm()
        return w <= field_w and h <= field_h

    def unit_warning(self, field_w: float, field_h: float) -> str:
        """Message si la taille obtenue est manifestement invraisemblable.

        L'en-tête `$INSUNITS` d'un DXF est souvent faux : un fichier tracé
        en millimètres peut se déclarer en mètres. Plutôt que de deviner en
        silence, on signale l'incohérence et on laisse choisir.
        """
        w, h = self.size_mm()
        if self.fits(field_w, field_h):
            return ''
        ratio = max(w / field_w if field_w else 0, h / field_h if field_h else 0)
        message = (f'La géométrie mesure {w:.1f} × {h:.1f} mm, soit '
                   f'{ratio:.0f} fois le champ de marquage '
                   f'({field_w:g} × {field_h:g} mm).')
        for label, factor in UNIT_CHOICES:
            if factor >= self.units_mm:
                continue
            alt_w, alt_h = w * factor / self.units_mm, h * factor / self.units_mm
            if alt_w <= field_w and alt_h <= field_h:
                message += (f'\n\nEn lisant le fichier en {label}s, elle ferait '
                            f'{alt_w:.1f} × {alt_h:.1f} mm — ce qui tiendrait '
                            f'dans le champ.')
                break
        return message

    def summary(self) -> str:
        parts = [f'{self.polylines} polyligne(s)',
                 f'{len(self.layers)} calque(s)']
        if self.extent:
            x1, y1, x2, y2 = self.extent
            parts.append(f'{x2 - x1:.1f} × {y2 - y1:.1f} mm')
        if self.skipped_text:
            parts.append(f'{self.skipped_text} texte(s) ignoré(s)')
        if self.skipped_other:
            total = sum(self.skipped_other.values())
            kinds = ', '.join(sorted(self.skipped_other))
            parts.append(f'{total} entité(s) non gérée(s) : {kinds}')
        if self.skipped_empty:
            vides = sum(self.skipped_empty.values())
            parts.append(f'{vides} tracé(s) sans longueur écarté(s) — '
                         f'points isolés, rien à graver')
        if self.font_substitutions:
            total_sub = sum(self.font_substitutions.values())
            noms = ', '.join(sorted(self.font_substitutions))
            parts.append(f'{total_sub} texte(s) avec une police de '
                         f'substitution ({noms})')
        parts.extend(self.notes)
        return ' · '.join(parts)


def hidden_layers(doc) -> dict[str, str]:
    """Les calques que le logiciel de CAO ne dessine pas, et pourquoi.

    Trois cas, et ils ne disent pas la même chose :

    * **éteint** (`off`) — masqué à l'écran, volontairement ;
    * **gelé** (`frozen`) — masqué et exclu des calculs. C'est là que
      vivent les couches de travail d'AutoCAD, dont
      `*ADSK_ASSOC_ENTITY_BACKUPS`, qui **double** la géométrie
      associative ; la graver marquerait deux fois le même trait ;
    * **non tracé** (`plot = 0`) — visible à l'écran mais jamais
      imprimé. C'est le cas de `Defpoints`, où AutoCAD range les points
      de définition des cotations.

    Dans les trois cas, ce qui s'y trouve n'apparaît pas sur le plan que
    le concepteur a validé. Ce module promet que « ce qui est visible
    dans le DXF est ce qui est gravé » : sans ce relevé, la promesse
    était fausse.
    """
    caches: dict[str, str] = {}
    try:
        calques = list(doc.layers)
    except Exception:                                  # noqa: BLE001
        return caches
    for calque in calques:
        nom = getattr(calque.dxf, 'name', '')
        if not nom:
            continue
        try:
            if not calque.is_on():
                caches[nom] = 'éteint'
            elif calque.is_frozen():
                caches[nom] = 'gelé'
            elif int(calque.dxf.get('plot', 1)) == 0:
                caches[nom] = 'non tracé'
        except Exception as exc:                       # noqa: BLE001
            avale('calque : état illisible', exc)
            continue
    return caches


def _bride(controles, noeuds, poids, degre: int):
    """Une B-spline ramenée à son domaine : `(contrôles, nœuds, poids)`, ou
    `None` s'il n'y a rien à changer.

    La courbe n'existe qu'entre les nœuds `degre` et `n`. Une spline fermée
    a souvent des nœuds au-delà ; ezdxf la trace sur toute leur étendue, et
    deux queues s'ajoutaient au contour. Chaque bout est inséré comme nœud
    jusqu'à ce que la courbe y passe : elle ne change pas, et le surplus se
    coupe."""
    k = [float(v) for v in noeuds]
    n, p = len(controles), degre
    if p < 1 or n <= p or len(k) != n + p + 1 or (poids and len(poids) != n):
        return None
    if not all(map(math.isfinite, k)) or any(a > b for a, b in zip(k, k[1:])):
        return None
    jeu = 1e-9 * (k[-1] - k[0])
    debut, fin = k[p], k[n]
    if fin - debut <= jeu or (k[p] - k[0] <= jeu and k[-1] - k[n] <= jeu):
        return None
    k = [debut if abs(v - debut) <= jeu else fin if abs(v - fin) <= jeu else v
         for v in k]
    w = [float(v) for v in poids] if poids else [1.0] * n
    c = [(x[0] * v, x[1] * v, (x[2] if len(x) > 2 else 0.0) * v, v)
         for x, v in zip(controles, w)]
    for u in (debut, fin):
        while k.count(u) < p:
            s = max(i for i, v in enumerate(k) if v <= u)
            neufs = []
            for i in range(len(c) + 1):
                if i <= s - p:
                    neufs.append(c[i])
                elif i > s:
                    neufs.append(c[i - 1])
                else:
                    a = (u - k[i]) / (k[i + p] - k[i])
                    neufs.append(tuple(a * y + (1 - a) * x
                                       for x, y in zip(c[i - 1], c[min(
                                           i, len(c) - 1)])))
            c = neufs
            k.insert(s + 1, u)
    premier = max(i for i, v in enumerate(k) if v == debut) - p
    c = c[premier:k.index(fin)]
    if any(abs(q[3]) < 1e-12 for q in c):
        return None
    return ([(x / v, y / v, z / v) for x, y, z, v in c],
            [debut] * (p + 1) + [v for v in k if debut < v < fin]
            + [fin] * (p + 1),
            [q[3] for q in c] if poids else [])


def _splines_bridees(entity):
    """L'entité, ou sa copie aux splines ramenées à leur domaine."""
    genre = entity.dxftype()
    if genre == 'SPLINE' and len(entity.control_points):
        neuf = _bride(entity.control_points, entity.knots, entity.weights,
                      entity.dxf.degree)
        if neuf is not None:
            entity = entity.copy()
            (entity.control_points, entity.knots, entity.weights) = neuf
    elif genre == 'HATCH':
        for c, chemin in enumerate(entity.paths):
            for a, arete in enumerate(getattr(chemin, 'edges', ())):
                if not hasattr(arete, 'knot_values'):
                    continue
                neuf = _bride(arete.control_points, arete.knot_values,
                              arete.weights, arete.degree)
                if neuf is not None:
                    entity = entity.copy()
                    arete = entity.paths[c].edges[a]
                    arete.control_points = [(x, y) for x, y, _z in neuf[0]]
                    arete.knot_values, arete.weights = neuf[1], neuf[2]
    return entity


def _flatten(entity, tolerance: float, m=None) -> list[Polyline] | None:
    """Polylignes d'une entité, dans ses coordonnées d'origine.

    `None` si ezdxf n'a pas su la lire — une SPLINE aux points de
    contrôle trop peu nombreux pour son degré. À ne pas confondre avec
    une liste vide : l'entité est lue, mais n'a aucune longueur. La
    première est un dessin perdu, que le bilan doit montrer ; la
    seconde, un point isolé sans conséquence.
    """
    from ezdxf import path as ezpath
    out: list[Polyline] = []
    try:
        p = ezpath.make_path(_splines_bridees(entity))
        if m is not None:
            p = p.transform(m)
        sommets = p.control_vertices()
        # une cote démesurée ou infinie — un fichier abîmé — se
        # discrétiserait en milliards de points, et la lecture ne
        # finirait pas : l'entité est tenue pour illisible, et le bilan
        # le montre
        if any(_demesure(v.x) or _demesure(v.y) for v in sommets):
            return None
        # une **courbe** au point NaN — cercle, arc, ellipse, spline — ne
        # se discrétise pas : ezdxf tourne sans fin sans rendre la main,
        # et ni la barre de progression ni Annuler n'y peuvent rien. Une
        # suite de segments passe : `assainir` la coupera au point NaN
        if p.has_curves and not all(math.isfinite(v.x) and math.isfinite(v.y)
                                    for v in sommets):
            return None
        for sub in p.sub_paths() or [p]:
            points = [(v.x, v.y) for v in sub.flattening(tolerance)]
            if len(points) >= 2:
                out.append(points)
    except (ValueError, TypeError, AttributeError):
        return None
    return out


def _dxf_font_name(doc, style_name: str) -> str:
    """Le nom de police porté par un style DXF, ou le style lui-même.

    Un style AutoCAD référence un fichier — `.shx` la plupart du temps,
    une police vectorielle propre à AutoCAD, ou `.ttf` quand le dessin
    vient d'un logiciel qui a laissé Windows fournir les polices. Un
    `.shx` n'est jamais installé sur ce poste : `fontmap` s'en remettra
    au nom du style, puis à la substitution. Un texte sans style prend le
    style *Standard* du dessin, comme le veut le format.
    """
    style_name = style_name or 'Standard'
    try:
        style = doc.styles.get(style_name)
    except Exception:
        style = None
    fichier = getattr(getattr(style, 'dxf', None), 'font', '') if style else ''
    if fichier and fichier.lower().endswith(('.ttf', '.ttc', '.otf')):
        return pathlib.Path(fichier).stem
    return style_name


#: caractère écrit par son code : `90\\U+00B0` pour « 90° »
_RE_UNICODE = re.compile(r'\\U\+([0-9A-Fa-f]{4})')


def _unicode(texte: str) -> str:
    """Remplace les `\\U+XXXX` par leur caractère. ezdxf ne le fait que
    pour les vieux formats ; dans un DXF récent, la cote d'un angle se
    gravait « 90\\U+00B0 ». Il l'écrit en minuscules, et ne le relit alors
    jamais."""
    def lettre(m):
        code = int(m.group(1), 16)
        return m.group(0) if 0xD800 <= code < 0xE000 else chr(code)
    return _RE_UNICODE.sub(lettre, texte)


#: Codes d'un TEXT : `%%c` Ø, `%%d` °, `%%p` ±, `%%%` %, `%%216` le
#: caractère 216 ; `%%u`, `%%o` et `%%k` soulignent, surlignent ou barrent.
_RE_CODES = re.compile(r'%%(\d{3}|[cdpuok%])', re.IGNORECASE)
_CODES = {'c': 'Ø', 'd': '°', 'p': '±', '%': '%', 'u': '', 'o': '', 'k': ''}


def _codes(texte: str) -> str:
    def lettre(m):
        code = m.group(1).lower()
        if code in _CODES:
            return _CODES[code]
        return chr(int(code)) if 32 <= int(code) < 256 else m.group(0)
    return _RE_CODES.sub(lettre, texte)


class _Lettrage(NamedTuple):
    """Comment s'écrit un morceau de MTEXT."""
    hauteur: float
    largeur: float = 1.0
    penche: float = 0.0
    hausse: float = 0.0                  # au-dessus de la ligne de base
    police: tuple | None = None          # (nom, graisse) ; `None`, le style
    aligne: str | None = None            # `None`, selon l'ancrage


def _empile(texte: str, i: int):
    """L'empilement `\\S…;` lu en `i` : `(dessus, dessous, suite)`."""
    termes, coupe = [''], False
    while i < len(texte) and texte[i] != ';':
        k = texte[i]
        if k == '\\' and i + 1 < len(texte):
            i += 1
            k = texte[i]
        elif k in '^/#' and not coupe:
            termes.append('')
            coupe = True
            i += 1
            continue
        termes[-1] += k
        i += 1
    return termes[0].strip(), termes[1].strip() if coupe else None, i + 1


def _mtext_lignes(texte: str, hauteur: float) -> list:
    """Les lignes d'un MTEXT : des listes de `(morceau, lettrage)`.

    Une tolérance empilée, `\\S+0,06^-0,02;`, se rend en ligne,
    `+0,06/-0,02` : c'est la forme conventionnelle d'un dessin technique,
    et elle se lit. Un seul terme est un exposant ou un indice. Un code
    inconnu, ou sans sa valeur, est du texte : `C:\\Temp` reste entier."""
    texte = texte.replace('\r', '').replace('\n', '\\P')
    forme, pile = _Lettrage(hauteur), []
    lignes: list = [[]]
    mot: list[str] = []

    def range_(f):
        if mot:
            ligne, neuf = lignes[-1], ''.join(mot)
            mot.clear()
            if not neuf:
                return
            if ligne and ligne[-1][1] == f:     # une couleur ne coupe rien
                neuf = ligne.pop()[0] + neuf
            ligne.append((neuf, f))

    i, n = 0, len(texte)
    while i < n:
        k = texte[i]
        i += 1
        s = texte[i] if i < n else ''
        if k == '^' and s:
            if s == ' ':
                mot.append('^')
            elif s == 'I':
                mot.append('    ')
            elif s == 'J':
                range_(forme)
                lignes.append([])
            elif not '@' <= s <= '_' or s == '\\':
                mot.append('^')
                continue
            i += 1
        elif k == '{':
            range_(forme)
            pile.append(forme)
        elif k == '}':
            range_(forme)
            if pile:
                forme = pile.pop()
        elif k == '%' and s == '%' and texte[i + 1:i + 2].lower() in (
                'c', 'd', 'p'):
            mot.append(_CODES[texte[i + 1].lower()])
            i += 2
        elif k != '\\' or not s:
            mot.append('    ' if k == '\t' else k if k >= ' ' else '')
        else:
            i += 1
            nombre = _RE_NOMBRE.match(texte, i) if s in 'HWQTACc' else None
            fin = texte.find(';', i) if s in 'pfF' else -1
            if s in '\\{}':
                mot.append(s)
            elif s in 'PNX':
                range_(forme)
                lignes.append([])
            elif s == '~':
                mot.append('\u00a0')
            elif s in 'LlOoKk':
                pass
            elif s == 'S':
                haut, bas, i = _empile(texte, i)
                if haut and bas:
                    mot.append(f'{haut}/{bas}')
                elif bas is None:
                    mot.append(haut)
                elif haut or bas:
                    range_(forme)
                    lignes[-1].append((haut or bas, forme._replace(
                        hausse=forme.hauteur * (0.7 if haut else -0.3))))
            elif nombre:
                range_(forme)
                i = nombre.end()
                i += texte[i:i + 1] == ';'
                v = float(nombre.group(1))
                if s == 'Q':
                    forme = forme._replace(penche=max(-85.0, min(85.0, v)))
                elif s in 'HW' and v:
                    champ = 'hauteur' if s == 'H' else 'largeur'
                    avant = getattr(forme, champ) if nombre.group(2) else 1.0
                    forme = forme._replace(**{champ: avant * abs(v)})
            elif fin >= 0:
                range_(forme)
                valeur, i = texte[i:fin], fin + 1
                if s == 'p':
                    q = re.search('q(.)', valeur)
                    if q:
                        forme = forme._replace(aligne={
                            'l': 'left', 'c': 'center', 'r': 'right'}.get(
                                q.group(1)))
                else:
                    nom, *traits = valeur.split('|')
                    # une police à traits d'AutoCAD garde celle du style
                    if not nom.lower().endswith('.shx'):
                        graisse = (' Bold' * ('b1' in traits)
                                   + ' Italic' * ('i1' in traits))
                        forme = forme._replace(police=(
                            nom.strip(), graisse) if nom.strip() else None)
            elif nombre is None and s in 'HWQTACc' and texte[i:i + 1] == ';':
                i += 1                              # une valeur vide
            else:
                mot.append('\\' + s)
    range_(forme)
    return lignes


def _mtext_plain(entity) -> str:
    """Le texte d'un MTEXT, sans sa mise en forme."""
    return '\n'.join(''.join(m for m, _ in ligne) for ligne in _mtext_lignes(
        _unicode(getattr(entity, 'text', '') or ''), 1.0))


def _habille(ligne: list, limite: float, mesure) -> list:
    """Une ligne trop longue, coupée à ses espaces comme le fait la CAO."""
    if not limite > 0 or sum(map(mesure, ligne)) <= limite * 1.001:
        return [ligne]
    lignes, courante, large = [], [], 0.0
    vide, mot = [], []

    def pose():
        nonlocal courante, large
        lv, lm = sum(map(mesure, vide)), sum(map(mesure, mot))
        if any(m.strip(' ') for m, _ in courante) and (
                large + lv + lm > limite * 1.001):
            lignes.append(courante)
            courante, large = [], 0.0
        else:
            courante += vide
            large += lv
        courante += mot
        large += lm
        vide.clear()
        mot.clear()

    for morceau, forme in ligne:
        for bout in re.findall(' +|[^ ]+', morceau):
            if bout[0] != ' ':
                mot.append((bout, forme))
                continue
            if mot:
                pose()
            vide.append((bout, forme))
    if mot:
        pose()
    lignes.append(courante)
    return lignes


def _largeur_penche(entity) -> tuple[float, float]:
    """Facteur de largeur et inclinaison d'un TEXT. Un texte condensé
    (largeur 0,8 est courant en cotation) sortait 25 % trop large, et un
    texte penché, droit. Ils se lisent **sur l'entité**, 1 et 0 quand elle
    ne les porte pas : c'est la règle du format. Le style n'en donne que la
    valeur proposée à la création, que le logiciel de dessin recopie."""
    largeur = float(entity.dxf.get('width', 1.0) or 1.0)
    return (largeur if largeur > 0 else 1.0,
            float(entity.dxf.get('oblique', 0.0) or 0.0))


def _text_polylines(entity, kind: str, tolerance: float, doc,
                    ask, report, m=None) -> list[Polyline]:
    """Contours d'un TEXT ou MTEXT, dans les unités du dessin.

    `m` : la matrice du bloc étiré qui le porte, s'il y en a une.

    Rendu par `textvec`, avec la police déclarée par le style — ou une
    substitution si elle n'est pas sur ce poste (voir `fontmap`). La
    position suit l'ancrage DXF (alignement horizontal pour TEXT, les
    neuf points d'ancrage pour MTEXT). Un MTEXT suit ses codes de taille,
    largeur, inclinaison, police et alignement, et se coupe à sa largeur
    de colonne.
    """
    from . import fontmap, textvec
    import math

    if kind == 'TEXT':
        texte = _codes(_unicode(entity.dxf.get('text', '')))
        if not texte.strip():
            return []
        hauteur = entity.dxf.get('height', 0.0) or 0.0
        if hauteur <= 0:
            return []
        style_name = entity.dxf.get('style', 'Standard')
        rotation = entity.dxf.get('rotation', 0.0) or 0.0
        insert = entity.dxf.get('insert', (0.0, 0.0))
        lignes = [[(texte, _Lettrage(
            hauteur, *_largeur_penche(entity)))]]
        halign = int(entity.dxf.get('halign', 0) or 0)
        valign = int(entity.dxf.get('valign', 0) or 0)
        col = 'right' if halign == 2 else ('center' if halign in (1, 4) else 'left')
        # Le point d'insertion d'un TEXT ordinaire est **sur sa ligne de
        # base**. Le lecteur y calait le haut des lettres : tout texte
        # tombait d'une hauteur trop bas, sous la cote qu'il annonce.
        # `valign` : 0 ligne de base, 1 bas, 2 milieu, 3 haut ; « Middle »
        # (`halign` 4) centre aussi en hauteur.
        row = {1: 'bottom', 2: 'middle', 3: 'top'}.get(valign, 'baseline')
        if halign == 4:
            row = 'middle'
        # Dès que l'alignement n'est pas gauche / ligne de base, c'est le
        # second point, `align_point`, qui sert de référence — sauf pour
        # « Aligned » et « Fit », qui se rangent entre les deux points.
        if ((halign or valign) and halign not in (3, 5)
                and entity.dxf.hasattr('align_point')):
            insert = entity.dxf.align_point
        interligne, colonne = 1.667, 0.0
    else:                                              # MTEXT
        hauteur = entity.dxf.get('char_height', 0.0) or 0.0
        if hauteur <= 0:
            return []
        lignes = _mtext_lignes(_unicode(entity.text or ''), hauteur)
        if not any(m.strip() for ligne in lignes for m, _ in ligne):
            return []
        style_name = entity.dxf.get('style', 'Standard')
        rotation = entity.dxf.get('rotation', 0.0) or 0.0
        # la direction, quand elle est donnée, l'emporte sur l'angle
        if entity.dxf.hasattr('text_direction'):
            axe = entity.dxf.text_direction
            if math.hypot(axe[0], axe[1]) > 1e-12:
                rotation = math.degrees(math.atan2(axe[1], axe[0]))
        insert = entity.dxf.get('insert', (0.0, 0.0))
        point = int(entity.dxf.get('attachment_point', 1) or 1)
        col = 'left' if point in (1, 4, 7) else ('right' if point in (3, 6, 9) else 'center')
        row = 'top' if point <= 3 else ('bottom' if point >= 7 else 'middle')
        facteur = entity.dxf.get('line_spacing_factor', 1.0) or 1.0
        interligne = 1.667 * facteur
        colonne = float(entity.dxf.get('width', 0.0) or 0.0)

    nom_style = _dxf_font_name(doc, style_name)
    polices: dict = {}

    def police(f) -> str:
        if f.police not in polices:
            nom, graisse = f.police or (nom_style, '')
            polices[f.police], exact = fontmap.resolve(nom, ask=ask,
                                                       graisse=graisse)
            if not exact:
                report.font_substitutions[nom] = (
                    report.font_substitutions.get(nom, 0) + 1)
        return polices[f.police]

    def mesure(morceau) -> float:
        m_, f = morceau
        return textvec.advance_width(m_, f.hauteur, police(f)) * f.largeur

    if m is not None:                       # la flèche grandit avec le bloc
        tolerance /= max(1e-9, *(m.transform_direction(v).magnitude
                                 for v in ((1, 0, 0), (0, 1, 0))))

    # chaque ligne, posée dans son propre repère puis calée sur le bloc
    lignes = [l for ligne in lignes for l in _habille(ligne, colonne, mesure)]
    largeurs = [sum(map(mesure, ligne)) for ligne in lignes]
    largeur_bloc = max(largeurs)
    if any(f.aligne for ligne in lignes for _, f in ligne):
        # un alignement demandé se compte dans la colonne
        largeur_bloc = max(largeur_bloc, colonne)
    hauts = [max((f.hauteur for _, f in ligne), default=hauteur)
             for ligne in lignes]
    fixe = kind == 'MTEXT' and entity.dxf.get('line_spacing_style', 1) == 2
    contours: list[Polyline] = []
    dy = 0.0
    for index, (ligne, largeur) in enumerate(zip(lignes, largeurs)):
        if index:
            dy -= interligne * (hauteur if fixe else hauts[index])
        cote = (ligne[0][1].aligne if ligne else None) or col
        dx = {'left': 0.0, 'center': (largeur_bloc - largeur) / 2,
              'right': largeur_bloc - largeur}[cote]
        for morceau in ligne:
            texte, f = morceau
            if texte.strip():
                cisaille = math.tan(math.radians(f.penche))
                contours.extend(
                    [(x * f.largeur + y * cisaille + dx, y + dy + f.hausse)
                     for x, y in poly]
                    for poly in textvec.outline(texte, f.hauteur, police(f),
                                                tolerance_mm=tolerance))
            dx += mesure(morceau)
    if not contours:
        return []

    # décalage du bloc entier pour que le point d'ancrage tombe sur
    # l'origine, avant rotation et translation vers `insert`
    if col == 'center':
        shift_x = -largeur_bloc / 2
    elif col == 'right':
        shift_x = -largeur_bloc
    else:
        shift_x = 0.0
    haut = hauts[0]                         # approx. hauteur de capitale
    bas = dy - hauts[-1] * 0.25
    if row == 'baseline':
        shift_y = 0.0
    elif row == 'top':
        shift_y = -haut
    elif row == 'bottom':
        shift_y = -bas
    elif kind == 'TEXT':
        shift_y = -haut / 2                 # milieu des capitales
    else:
        shift_y = -(haut + bas) / 2

    # Deux axes et une origine, dans le plan du dessin. Un texte vu dans un
    # miroir (`text_generation_flag` : 2 à l'envers, 4 tête en bas) ou posé
    # sur un plan retourné — c'est ce que devient celui d'un bloc en miroir —
    # sortait à l'endroit, et du mauvais côté.
    from ezdxf.math import OCS, Vec3
    ocs = OCS(entity.dxf.get('extrusion', (0.0, 0.0, 1.0)))
    rad = math.radians(rotation)
    axe_x = Vec3(math.cos(rad), math.sin(rad))
    axe_y = Vec3(-axe_x.y, axe_x.x)
    origine = Vec3(insert)
    if kind == 'TEXT':
        miroir = int(entity.dxf.get('text_generation_flag', 0) or 0)
        axe_x = ocs.to_wcs(-axe_x if miroir & 2 else axe_x)
        axe_y = ocs.to_wcs(-axe_y if miroir & 4 else axe_y)
        origine = ocs.to_wcs(origine)
    elif ocs.transform:
        # le point et la direction d'un MTEXT sont déjà ceux du dessin,
        # l'angle seul est celui du plan
        axe_x = (Vec3(entity.dxf.text_direction).normalize()
                 if entity.dxf.hasattr('text_direction')
                 else ocs.to_wcs(axe_x) if entity.dxf.hasattr('rotation')
                 else Vec3(1, 0))
        axe_y = ocs.uz.cross(axe_x)
    if m is not None:
        axe_x, axe_y = (m.transform_direction(v) for v in (axe_x, axe_y))
        origine = m.transform(origine)
    placed: list[Polyline] = []
    for poly in contours:
        nouveau = []
        for x, y in poly:
            x, y = x + shift_x, y + shift_y
            nouveau.append((x * axe_x.x + y * axe_y.x + origine.x,
                            x * axe_x.y + y * axe_y.y + origine.y))
        placed.append(nouveau)
    return placed


class _WatchedStream:
    """Un flux texte qui compte ce qu'il a lu et se laisse interrompre.

    `ezdxf.readfile` est un appel d'un seul tenant : sur un dessin de cinq
    mégaoctets il occupe trois secondes pendant lesquelles rien ne bouge et
    *Annuler* reste sans effet. Or `ezdxf.read` accepte un flux, et n'en
    demande guère plus qu'un `readline`.

    Ce flux-là compte donc les caractères rendus et le dit, tous les
    256 ko. Le rapport peut lever `Cancelled` : la lecture s'arrête alors
    au beau milieu de l'analyse, ce qui est bien le but.
    """

    #: Un rapport tous les 256 ko : assez fin pour que la barre avance,
    #: assez rare pour ne rien coûter sur des millions de lignes.
    PAS = 256 * 1024

    def __init__(self, fp, taille: int, rapport) -> None:
        self._fp = fp
        self._taille = max(1, taille)
        self._rapport = rapport
        self._lus = 0
        self._prochain = self.PAS

    def readline(self, *args):
        ligne = self._fp.readline(*args)
        self._lus += len(ligne)
        if self._lus >= self._prochain:
            self._prochain = self._lus + self.PAS
            self._rapport(min(1.0, self._lus / self._taille))
        return ligne

    def __iter__(self):
        return self

    def __next__(self):
        ligne = self.readline()
        if not ligne:
            raise StopIteration
        return ligne

    def __getattr__(self, nom):
        return getattr(self._fp, nom)


def _open_document(path, rapport):
    """Ouvre un DXF en rendant des comptes, et en pouvant s'interrompre.

    Retombe sur `ezdxf.readfile` — muet mais sûr — pour un DXF binaire, ou
    si cette version d'ezdxf ne présente pas les fonctions employées ici.
    Le compte rendu est un agrément ; la lecture, non.
    """
    import ezdxf
    chemin = str(path)
    try:
        from ezdxf.filemanagement import dxf_file_info
        from ezdxf.lldxf.validator import is_binary_dxf_file, is_dxf_file
    except ImportError:                     # pragma: no cover - vieux ezdxf
        return ezdxf.readfile(chemin)
    if is_binary_dxf_file(chemin) or not is_dxf_file(chemin):
        return ezdxf.readfile(chemin)
    info = dxf_file_info(chemin)
    taille = pathlib.Path(chemin).stat().st_size
    with open(chemin, mode='rt', encoding=info.encoding,
              errors='surrogateescape') as fp:
        doc = ezdxf.read(_WatchedStream(fp, taille, rapport))
    doc.filename = chemin
    return doc


def _declare_unite(path) -> bool:
    """Vrai si le fichier porte lui-même `$INSUNITS`.

    ezdxf ne permet pas de le savoir : il complète un en-tête sans unité
    par sa propre valeur, 6 — des mètres —, et le dessin arrivait mille
    fois trop grand. L'en-tête est au début du fichier : on s'arrête à sa
    fin, ou à la section suivante."""
    fins = (b'TABLES', b'BLOCKS', b'ENTITIES')
    with open(path, 'rb') as fp:
        if fp.read(18) == b'AutoCAD Binary DXF':
            tete = fp.read(1 << 20)
            coupes = [i for i in (tete.find(b'\0' + m + b'\0') for m in fins)
                      if i >= 0]
            return b'$INSUNITS\0' in tete[:min(coupes, default=len(tete))]
        fp.seek(0)
        for ligne in fp:
            mot = ligne.strip().upper()
            if mot == b'$INSUNITS':
                return True
            if mot in fins:
                return False
    return False


#: Copies d'un bloc répété, au plus : au-delà, un fichier abîmé.
COPIES_MAX = 100_000


def _copies(insert):
    """Un bloc posé en lignes et colonnes — le MINSERT d'AutoCAD — est **un
    seul** INSERT : `virtual_entities` n'en rend que la première copie, et
    les autres manquaient. Les pas suivent la rotation du bloc, pas son
    échelle."""
    from ezdxf.math import Vec3
    dxf = insert.dxf
    lignes = max(1, dxf.row_count) if dxf.row_spacing else 1
    colonnes = max(1, dxf.column_count) if dxf.column_spacing else 1
    if lignes * colonnes == 1:
        yield insert
        return
    for n in range(min(lignes * colonnes, COPIES_MAX)):
        ligne, colonne = divmod(n, colonnes)
        pas = Vec3(colonne * dxf.column_spacing, ligne * dxf.row_spacing)
        copie = insert.copy()
        copie.dxf.insert = dxf.insert + pas.rotate_deg(dxf.rotation)
        yield copie


def _deforme(insert) -> bool:
    """Vrai si le contenu d'un INSERT se place point par point.

    Étirer un texte, une cote ou un bloc tourné l'incline, ce que ces
    entités ne savent pas dire ; ezdxf en rend une quand même, aux
    mauvaises cotes. Et d'un bloc répété, il ne met pas l'espacement à
    l'échelle, et d'un MTEXT il arrondit les tailles écrites dans le texte.
    Dans ces cas, chaque tracé est fait dans son bloc,
    puis ses points passent par la matrice."""
    dxf = insert.dxf
    if not math.isclose(abs(dxf.xscale), abs(dxf.yscale), rel_tol=1e-9):
        return True
    return any((e.dxftype() == 'INSERT'
                and (e.dxf.row_count > 1 or e.dxf.column_count > 1))
               or (e.dxftype() == 'MTEXT' and '\\H' in (e.text or ''))
               for e in insert.block() or ())


def _contenu(entity):
    """Ce que dessine un bloc ou une cote.

    La cote d'un bloc éclaté porte une copie de ses traits, déjà à leur
    place ; ezdxf les repasse alors dans le plan de la cote. Dans un bloc en
    miroir, elle se retrouvait de l'autre côté du dessin."""
    en_place = getattr(entity, 'virtual_block_content', None)
    return list(en_place) if en_place else entity.virtual_entities()


def _iter_entities(container, depth: int = 0, m=None):
    """Parcourt les entités en éclatant les blocs, jusqu'à 8 niveaux.

    Rend des couples `(entité, matrice)` : la matrice, rarement présente,
    reste à appliquer au tracé — voir `_deforme`.

    Une **cotation est un bloc**, elle aussi. Un DIMENSION ne porte pas
    sa géométrie : il renvoie à un bloc anonyme (`*D7`) qui contient le
    dessin réel — lignes d'attache, ligne de cote, flèches, et le texte
    de la mesure. Il en va de même d'un LEADER et d'un MULTILEADER.

    Les éclater ici plutôt que les traiter à part sert deux choses : le
    texte de cote passe par le rendu de texte comme n'importe quel MTEXT,
    et `<>` y est déjà remplacé par la mesure, `%%C` par le Ø. Les écrire
    à la main aurait demandé de refaire ce calcul, et de le refaire faux.
    """
    for entity in container:
        kind = entity.dxftype()
        if kind in EXPLODED and depth < 8:
            try:
                for copie in _copies(entity) if kind == 'INSERT' else (entity,):
                    if kind == 'INSERT' and (m is not None
                                             or _deforme(copie)):
                        n = copie.matrix44()
                        yield from _iter_entities(
                            copie.block() or (), depth + 1,
                            n if m is None else n @ m)
                    else:
                        yield from _iter_entities(_contenu(copie),
                                                  depth + 1, m)
            except Exception:
                pass                       # bloc non résoluble : ignoré
            continue
        yield entity, m


def read(path: str | pathlib.Path, *, tolerance_mm: float = 0.02,
         units_mm: float | None = None, progress=None, ask=None
         ) -> tuple[dict[str, list[Polyline]], ImportReport]:
    """Lit un DXF. Retourne ({calque: polylignes}, rapport).

    Les coordonnées sont converties en millimètres selon `$INSUNITS` — un
    fichier qui n'en déclare pas est en millimètres —, sauf
    si `units_mm` impose un facteur — l'en-tête des DXF étant fréquemment
    faux, cette échappatoire est nécessaire.

    `progress(fraction, texte)` est appelé au fil de la lecture ; s'il rend
    `False`, `Cancelled` est levée. Un dessin de dix mégaoctets demande
    plusieurs secondes : sans reddition de comptes, l'application paraît
    plantée, et sans sortie, elle l'est.

    `ask(nom, candidats)` — voir `fontmap.resolve` — est appelé si un
    TEXT ou MTEXT déclare une police absente du poste. Sans `ask`, la
    substitution retombe silencieusement sur un alias connu ou la police
    par défaut.

    Les deux moitiés du travail — l'analyse du fichier puis
    l'aplatissement des entités — pèsent à peu près autant, et toutes deux
    rendent des comptes : la première à travers le flux surveillé, la
    seconde entité par entité.
    """
    def avance(part: float, texte: str) -> None:
        if progress is not None and progress(part, texte) is False:
            raise Cancelled(texte)

    import ezdxf
    avance(0.0, 'ouverture du fichier…')
    try:
        doc = _open_document(
            path, lambda part: avance(0.4 * part, 'lecture du fichier…'))
    except (OSError, ezdxf.DXFError) as exc:
        if 'ENDSEC' in str(exc):
            raise DxfError(TRONQUE) from exc
        raise DxfError(f'lecture impossible : {exc}') from exc
    except Cancelled:
        raise
    except Exception as exc:                           # noqa: BLE001
        # un fichier tronqué fait trébucher ezdxf lui-même — un
        # `StopIteration` au milieu de l'en-tête : c'est un refus, dit
        raise DxfError(f'fichier illisible, sans doute abîmé '
                       f'({type(exc).__name__})') from exc
    avance(0.4, 'analyse des entités…')

    report = ImportReport()
    # sans unité déclarée : des millimètres (EX-283)
    code = doc.header.get('$INSUNITS', 4) if _declare_unite(path) else 4
    report.declared_units_mm = INSUNITS_TO_MM.get(code, 1.0)
    if units_mm is None:
        report.units_mm = report.declared_units_mm
    else:
        report.units_mm = units_mm
        report.units_overridden = (units_mm != report.declared_units_mm)
    scale = report.units_mm

    # la tolérance d'aplatissement est exprimée en mm : on la ramène
    # aux unités du fichier avant de la passer à ezdxf
    tolerance = max(tolerance_mm / scale, 1e-6)

    from . import fontmap
    ask_une_fois = fontmap.cached_ask(ask) if ask is not None else None

    # ce que la CAO ne dessine pas : relevé une fois, consulté à chaque
    # entité — voir `hidden_layers`
    caches = hidden_layers(doc)
    sautes: dict[str, int] = {}

    layers: dict[str, list[Polyline]] = {}
    # Dénominateur pris sur l'espace objet, sans éclater les blocs :
    # les compter d'abord coûterait le prix de l'import une seconde fois.
    # Un dessin fait d'INSERT dépassera donc les 100 % — la fraction est
    # bornée, la barre continue d'avancer, et personne n'y perd.
    attendu = max(1, len(doc.modelspace()))
    for rang, (entity, m) in enumerate(_iter_entities(doc.modelspace())):
        if rang % 64 == 0:
            avance(0.4 + 0.55 * min(1.0, rang / attendu),
                   f'{rang} entités lues')
        kind = entity.dxftype()
        # un calque que la CAO ne dessine pas ne se grave pas non plus :
        # le contrôle vient avant tout le reste, texte compris
        calque_ent = getattr(entity.dxf, 'layer', '0') or '0'
        if calque_ent in caches:
            sautes[calque_ent] = sautes.get(calque_ent, 0) + 1
            continue
        if kind in ('TEXT', 'MTEXT'):
            polylines = _text_polylines(entity, kind, tolerance, doc,
                                        ask_une_fois, report, m)
            if not polylines:
                report.skipped_text += 1
                continue
            layer = _unicode(calque_ent)
            scaled = [[(x * scale, y * scale) for x, y in poly]
                      for poly in polylines]
            layers.setdefault(layer, []).extend(scaled)
            continue
        if kind in SILENT:
            continue
        if kind in IGNORED_TEXT:
            report.skipped_text += 1
            continue
        if kind not in GEOMETRIC:
            report.skipped_other[kind] = report.skipped_other.get(kind, 0) + 1
            continue
        polylines = _flatten(entity, tolerance, m)
        if polylines is None:
            # illisible : un dessin perdu, montré comme tel
            report.skipped_other[kind] = report.skipped_other.get(kind, 0) + 1
            continue
        if not polylines:
            report.skipped_empty[kind] = report.skipped_empty.get(kind, 0) + 1
            continue
        layer = _unicode(calque_ent)
        scaled = [[(x * scale, y * scale) for x, y in poly]
                  for poly in polylines]
        layers.setdefault(layer, []).extend(scaled)

    # avant les comptes du bilan, pour qu'ils soient justes ; et avant le
    # refus d'un fichier vide, qu'un fichier tout entier abîmé devient
    lus = bool(layers)
    layers = assainir_calques(layers, report)
    if not layers:
        raise DxfError(ILLISIBLE if lus else
                       'aucune géométrie exploitable dans ce fichier')

    for nom, combien in sorted(sautes.items()):
        report.notes.append(f'calque « {_unicode(nom)} » {caches[nom]} : '
                            f'{combien} entité(s) non importée(s)')
    avance(0.95, 'mesure de l\'emprise…')
    report.layers = {name: len(polys) for name, polys in layers.items()}
    report.polylines = sum(report.layers.values())
    report.extent = bounds([p for polys in layers.values() for p in polys])
    avance(1.0, 'terminé')
    return layers, report


def to_shapes(path: str | pathlib.Path, *, recipe: Recipe | None = None,
              tolerance_mm: float = 0.02, center: bool = True,
              units_mm: float | None = None, progress=None, ask=None
              ) -> tuple[list[Path], ImportReport]:
    """Lit un DXF et en fait des formes `Path`, une par calque.

    `center=True` recentre l'ensemble sur l'origine du plan de travail, en
    conservant les positions relatives des calques entre eux.
    """
    layers, report = read(path, tolerance_mm=tolerance_mm,
                          units_mm=units_mm, progress=progress, ask=ask)
    recipe = recipe or default_recipe()
    source = pathlib.Path(path).name

    dx = dy = 0.0
    if center and report.extent:
        x1, y1, x2, y2 = report.extent
        dx, dy = -(x1 + x2) / 2, -(y1 + y2) / 2

    shapes: list[Path] = []
    for layer, polylines in sorted(layers.items()):
        shapes.append(Path(
            polylines=[[(x + dx, y + dy) for x, y in poly]
                       for poly in polylines],
            recipe=recipe, source=source, layer=layer))
    return shapes, report


#: Au-delà, une coordonnée n'est plus une cote : mille kilomètres. Les
#: plans de géomètre, très loin de leur origine, restent bien en deçà.
COTE_ABSURDE_MM = 1e9

#: Refus d'un fichier dont `assainir` n'a rien laissé. Sans lui, l'import
#: rendait une forme sans tracé, et le dialogue tombait en la mesurant.
ILLISIBLE = ('aucun point lisible : toutes les cotes de ce fichier sont '
            'non numériques, infinies ou démesurées. Il est sans doute '
            'abîmé — le réexporter depuis le logiciel qui l\'a produit')


def _cote(x, y) -> bool:
    return (math.isfinite(x) and math.isfinite(y)
            and abs(x) <= COTE_ABSURDE_MM and abs(y) <= COTE_ABSURDE_MM)


def _demesure(v: float) -> bool:
    """Infinie, ou au-delà de `COTE_ABSURDE_MM` ; NaN ne l'est pas."""
    return abs(v) > COTE_ABSURDE_MM


def assainir(polylines: list, report: ImportReport) -> list:
    """Écarte les points qui ne sont pas des cotes — NaN, infini, ou au-delà
    de `COTE_ABSURDE_MM` — en coupant le tracé là où ils étaient.

    Un fichier abîmé — un PostScript tronqué, un SVG au nombre illisible —
    rendait de tels points, qui passaient jusqu'au hachurage : il tombait
    à la première rangée, et l'emprise faite de NaN décentrait tout le
    dessin. L'écart est noté dans le compte rendu, l'emprise recalculée.
    Un fichier sain repart **tel quel**, sans rien recopier.
    """
    if all(_cote(x, y) for poly in polylines for x, y in poly):
        return polylines
    sortie, ecartes = [], 0
    for poly in polylines:
        morceau = []
        for x, y in poly:
            if _cote(x, y):
                morceau.append((x, y))
                continue
            ecartes += 1
            if len(morceau) >= 2:
                sortie.append(morceau)
            morceau = []
        if len(morceau) >= 2:
            sortie.append(morceau)
    report.notes.append(
        f'{ecartes} point(s) illisible(s) écarté(s) — valeur non '
        f'numérique, infinie ou démesurée : le fichier est sans doute '
        f'abîmé')
    report.extent = bounds(sortie) if sortie else None
    return sortie


def assainir_calques(layers: dict, report: ImportReport) -> dict:
    """`assainir`, calque par calque ; l'emprise est celle de l'ensemble."""
    if all(_cote(x, y) for polys in layers.values()
           for poly in polys for x, y in poly):
        return layers
    notes = len(report.notes)
    sains = {nom: assainir(polys, report) for nom, polys in layers.items()}
    # une note pour tout le fichier, pas une par calque
    ecartes = sum(int(n.split(' ', 1)[0]) for n in report.notes[notes:])
    del report.notes[notes:]
    report.notes.append(
        f'{ecartes} point(s) illisible(s) écarté(s) — valeur non '
        f'numérique, infinie ou démesurée : le fichier est sans doute '
        f'abîmé')
    sains = {nom: polys for nom, polys in sains.items() if polys}
    tous = [poly for polys in sains.values() for poly in polys]
    report.extent = bounds(tous) if tous else None
    return sains


# --- import de tout format vectoriel ---------------------------------------
#
# Le DXF n'est plus le seul format lu. PDF, AI, EPS et CDR passent par
# `vecimport`, dont la signature est la même : l'interface n'a donc pas à
# savoir lequel elle manipule.

#: Tous les formats vectoriels acceptés à l'import.
ALL_SUFFIXES = ('.dxf', '.pdf', '.ai', '.eps', '.ps', '.svg', '.cdr')

#: Filtre de sélecteur de fichiers, commun à tous les points d'entrée.
FILE_FILTER = (
    'Dessins vectoriels (*.dxf *.pdf *.ai *.eps *.ps *.svg *.cdr);;'
    'Dessins DXF (*.dxf);;'
    'Illustrator et PDF (*.ai *.pdf);;'
    'PostScript (*.eps *.ps);;'
    'SVG (*.svg);;'
    'CorelDRAW (*.cdr);;'
    'Tous (*)')


def is_dxf(path) -> bool:
    return pathlib.Path(path).suffix.lower() == '.dxf'


def any_to_shapes(path, *, recipe=None, tolerance_mm: float = 0.02,
                  center: bool = True, units_mm: float | None = None,
                  progress=None, ask=None):
    """Lit n'importe quel format vectoriel accepté.

    Rend `(formes, compte rendu)`, exactement comme `to_shapes`. Les
    erreurs sortent toutes en `DxfError` : l'appelant n'a qu'un type à
    connaître.

    `ask` — voir `fontmap.resolve` — sert au texte rencontré dans le
    fichier dont la police n'est pas sur ce poste.

    `progress` traverse jusqu'au lecteur : le PostScript et le PDF
    consultent le signal tous les `vecimport.POLL_EVERY` jetons, le DXF
    toutes les 64 entités. Un abandon sort en `Cancelled`, jamais en
    `DxfError` — renoncer n'est pas échouer.
    """
    if is_dxf(path):
        return to_shapes(path, recipe=recipe, tolerance_mm=tolerance_mm,
                         center=center, units_mm=units_mm, progress=progress,
                         ask=ask)
    if progress is not None and progress(0.0, 'lecture du fichier…') is False:
        raise Cancelled('lecture du fichier')
    from . import vecimport
    try:
        sortie = vecimport.to_shapes(path, recipe=recipe,
                                     tolerance_mm=tolerance_mm,
                                     center=center, units_mm=units_mm,
                                     ask=ask, progress=progress)
    except vecimport.Cancelled:
        # renoncer n'est pas échouer : le dire avec le type que
        # l'appelant attend, sinon « lecture interrompue » s'affiche en
        # rouge comme un fichier illisible
        raise Cancelled('lecture du fichier') from None
    except vecimport.VectorError as exc:
        raise DxfError(str(exc)) from None
    if progress is not None:
        progress(1.0, 'terminé')
    return sortie
