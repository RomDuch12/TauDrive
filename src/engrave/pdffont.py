"""Les polices d'un PDF : des codes d'une chaîne aux contours des lettres.

Un PDF n'écrit pas des lettres, mais des **codes** de sa propre police, et
il incorpore presque toujours cette police. Les vraies formes sont donc dans
le fichier : on grave celles-là, sans passer par une police du poste.

Trois familles se lisent : TrueType (`FontFile2`), CFF et OpenType
(`FontFile3`), chacune en police simple (un octet par lettre) ou composite
(deux octets). Une police absente du fichier, ou un Type 1 ancien, rend
`incorporee` à faux : l'appelant prend alors une police du poste, avec le
nom, le texte et les largeurs donnés ici. Voir `vecimport.PathBuilder`.
"""
from __future__ import annotations

import functools
import io
import re

from .geometry import Polyline, nonzero_contours

#: Bits du descripteur de police.
_SYMBOLIQUE = 4


def _suit(objet, cle: str):
    """Une entrée d'un dictionnaire PDF, référence suivie, ou `None`."""
    try:
        valeur = objet[cle]
        return valeur.get_object() if valeur is not None else None
    except Exception:                                   # noqa: BLE001
        return None


def _nombre(objet, cle: str, defaut: float = 0.0) -> float:
    try:
        return float(_suit(objet, cle))
    except (TypeError, ValueError):
        return defaut


@functools.lru_cache(maxsize=4096)
def unicode_du_nom(nom: str) -> int:
    """Le caractère d'un nom de glyphe (`eacute`, `uni00E9`), ou 0."""
    from fontTools import agl
    lu = agl.toUnicode(nom)
    return ord(lu) if len(lu) == 1 else 0


def _codage(nom: str) -> list[int]:
    """Les 256 caractères d'un codage nommé ; 0 où il n'y en a pas."""
    if nom == '/MacRomanEncoding':
        table = 'mac_roman'
    elif nom == '/WinAnsiEncoding':
        table = 'cp1252'
    else:
        from fontTools.encodings.StandardEncoding import StandardEncoding
        return [0 if n == '.notdef' else unicode_du_nom(n)
                for n in StandardEncoding]
    out = []
    for code in range(256):
        try:
            out.append(ord(bytes([code]).decode(table)) if code >= 32 else 0)
        except UnicodeDecodeError:
            out.append(0)
    return out


class PolicePdf:
    """Une police d'un PDF, prête à rendre ses lettres."""

    def __init__(self, objet) -> None:
        self.composite = _suit(objet, '/Subtype') == '/Type0'
        self.nom = nettoie_nom(str(_suit(objet, '/BaseFont') or ''))
        self.verticale = False
        self._glyphes: dict = {}
        self._contours: dict = {}
        source = objet
        if self.composite:
            codage = _suit(objet, '/Encoding')
            self.verticale = codage == '/Identity-V'
            enfants = _suit(objet, '/DescendantFonts') or [None]
            source = enfants[0].get_object() if enfants[0] is not None else {}
            self._identite = codage == '/Identity-H'
            self._largeurs = _largeurs_cid(_suit(source, '/W'))
            self._defaut = _nombre(source, '/DW', 1000.0)
        else:
            premier = int(_nombre(objet, '/FirstChar'))
            self._largeurs = {}
            for i, v in enumerate(_suit(objet, '/Widths') or []):
                try:
                    self._largeurs[premier + i] = float(v.get_object())
                except (TypeError, ValueError):
                    continue
            self._defaut = _nombre(_suit(source, '/FontDescriptor'),
                                   '/MissingWidth')
        descripteur = _suit(source, '/FontDescriptor')
        self._symbole = bool(int(_nombre(descripteur, '/Flags'))
                             & _SYMBOLIQUE)
        if not self.composite:
            self._lit_codage(_suit(objet, '/Encoding'))
        self._police = None
        try:
            self._ouvre(descripteur, source)
        except Exception:                               # noqa: BLE001
            # abîmée, ou d'un genre qu'on ne lit pas : une police du poste
            self._police = None

    # -- lecture ------------------------------------------------------------

    def _lit_codage(self, codage) -> None:
        base = codage if isinstance(codage, str) \
            else _suit(codage, '/BaseEncoding')
        #: vrai si le fichier dit lui-même quel caractère porte un code
        self._code = codage is not None
        self._base = base is not None
        self._unicodes = _codage(str(base or ''))
        #: noms de glyphes donnés un à un
        self._noms: dict[int, str] = {}
        code = 0
        if isinstance(codage, str):
            return
        for element in _suit(codage, '/Differences') or []:
            element = element.get_object()
            if isinstance(element, str):
                if 0 <= code < 256:
                    self._noms[code] = element[1:]
                    self._unicodes[code] = unicode_du_nom(element[1:])
                code += 1
            else:
                code = int(element)

    def _ouvre(self, descripteur, source) -> None:
        from fontTools.ttLib import TTFont
        flux = _suit(descripteur, '/FontFile2')
        if flux is None:
            flux = _suit(descripteur, '/FontFile3')
        if flux is None:
            return
        donnees = flux.get_data()
        self._cff = None
        if donnees[:4] in (b'\0\1\0\0', b'true', b'OTTO', b'ttcf'):
            police = TTFont(io.BytesIO(donnees), lazy=True, fontNumber=0)
            if 'CFF ' in police:
                self._cff = police['CFF '].cff
        else:
            from fontTools.cffLib import CFFFontSet
            self._cff = CFFFontSet()
            self._cff.decompile(io.BytesIO(donnees), None)
            police = None
        if self._cff is not None:
            self._haut = self._cff[self._cff.fontNames[0]]
            self._lettres = self._haut.CharStrings
            self._ordre = self._haut.charset
            matrice = getattr(self._haut, 'FontMatrix', None) or [0.001]
            self._unite = float(matrice[0]) or 0.001
            self._cid = hasattr(self._haut, 'ROS')
        else:
            _complete_caracteres(police)
            _complete_largeurs(police)
            self._lettres = police.getGlyphSet()
            self._ordre = police.getGlyphOrder()
            self._unite = 1.0 / police['head'].unitsPerEm
            self._cid = False
            self._tables = {}
            if not self.composite and 'cmap' in police:
                for t in police['cmap'].tables:
                    self._tables.setdefault((t.platformID, t.platEncID),
                                            t.cmap)
        if self.composite:
            table = _suit(source, '/CIDToGIDMap')
            self._table = (table.get_data() if hasattr(table, 'get_data')
                           else b'')
            if not self._identite:
                return
        self._police = police or self._cff

    # -- service ------------------------------------------------------------

    @property
    def incorporee(self) -> bool:
        """Vrai si les lettres du fichier se lisent."""
        return self._police is not None

    @property
    def lisible(self) -> bool:
        """Vrai si l'on sait au moins quel texte est écrit."""
        return self.incorporee or not self.composite

    def codes(self, octets: bytes) -> list[int]:
        if not self.composite:
            return list(octets)
        return [octets[i] << 8 | octets[i + 1]
                for i in range(0, len(octets) - 1, 2)]

    def largeur(self, code: int) -> float:
        """L'avance d'un code, en cadratins."""
        return self._largeurs.get(code, self._defaut) / 1000.0

    @property
    def largeurs_connues(self) -> bool:
        return bool(self._largeurs)

    def texte(self, octets: bytes) -> str:
        """Le texte d'une police simple, pour une police du poste ; un code
        dont le fichier ne dit pas la lettre donne une espace."""
        return ''.join(chr(self._unicodes[c] or 32) for c in octets)

    def connus(self, octets: bytes) -> bool:
        """Vrai si chaque code a sa lettre."""
        return all(self._unicodes[c] for c in octets if c >= 32) and any(
            self._unicodes[c] for c in octets)

    def _glyphe(self, code: int):
        """Le nom du glyphe d'un code dans la police, ou `None`."""
        if code not in self._glyphes:
            self._glyphes[code] = self._cherche(code)
        return self._glyphes[code]

    def _au_rang(self, rang: int):
        return self._ordre[rang] if 0 < rang < len(self._ordre) else None

    def _cherche(self, code: int):
        if self.composite:
            if self._cid:
                nom = f'cid{code:05d}'
                return nom if code and nom in self._lettres else None
            if self._table:
                i = 2 * code
                code = int.from_bytes(self._table[i:i + 2], 'big')
            return self._au_rang(code)
        nom = self._noms.get(code)
        caractere = self._unicodes[code]
        if self._cff is not None:
            if nom is None and self._base:
                nom = _nom_du_caractere(caractere)
            if nom is None:
                # le codage que porte la police elle-même
                codage = self._haut.Encoding
                if codage == 'StandardEncoding':
                    nom = _nom_du_caractere(_codage('')[code])
                elif isinstance(codage, list):
                    nom = codage[code]
            return (nom if nom and nom != '.notdef' and nom in self._lettres
                    else None)

        def par_nom():
            for cle in ((3, 1), (3, 10), (0, 3), (0, 4), (0, 1), (0, 0)):
                trouve = caractere and self._tables.get(cle, {}).get(caractere)
                if trouve and trouve != '.notdef':
                    return trouve
            mac = self._tables.get((1, 0))
            if mac and caractere:
                try:
                    trouve = mac.get(chr(caractere).encode('mac_roman')[0])
                except UnicodeEncodeError:
                    trouve = None
                if trouve and trouve != '.notdef':
                    return trouve
            return nom if nom and nom in self._lettres else None

        def par_code():
            for cle, base in (((3, 0), 0xF000), ((3, 0), 0), ((1, 0), 0),
                              ((3, 1), 0xF000), ((3, 1), 0)):
                trouve = self._tables.get(cle, {}).get(base + code)
                if trouve and trouve != '.notdef':
                    return trouve
            return None

        # une police symbolique suit d'abord ses propres codes
        if self._symbole or not self._code:
            trouve = par_code() or par_nom()
        else:
            trouve = par_nom() or par_code()
        if trouve is None and not self._tables:
            return self._au_rang(code)
        return trouve

    def contours(self, code: int, tolerance: float) -> tuple[Polyline, ...]:
        """Les contours d'un code, en cadratins, à `tolerance` cadratins."""
        cle = (code, tolerance)
        if cle not in self._contours:
            self._contours[cle] = self._trace(code, tolerance)
        return self._contours[cle]

    def _trace(self, code: int, tolerance: float) -> tuple[Polyline, ...]:
        from .textvec import _ContourPen
        nom = self._glyphe(code)
        if nom is None:
            return ()
        stylo = _ContourPen(self._lettres, tolerance / self._unite)
        try:
            self._lettres[nom].draw(stylo)
        except Exception:                               # noqa: BLE001
            return ()
        stylo._flush()
        k = self._unite
        return tuple([(x * k, y * k) for x, y in c]
                     for c in nonzero_contours(stylo.contours))


class _Complete:
    """Un lecteur de police dont la table de caractères, coupée court, est
    complétée de zéros."""

    def __init__(self, lecteur) -> None:
        self._lecteur = lecteur

    def __getattr__(self, nom):
        return getattr(self._lecteur, nom)

    def __contains__(self, etiquette) -> bool:
        return etiquette in self._lecteur

    def __getitem__(self, etiquette) -> bytes:
        brut = self._lecteur[etiquette]
        return brut + bytes(1024) if etiquette == 'cmap' else brut


def _complete_caracteres(police) -> None:
    """Rend lisible une table de caractères coupée court. fontTools tire
    d'elle les noms des glyphes, et la police entière ne s'ouvrait pas."""
    if 'cmap' not in police:
        return
    try:
        police['cmap']
    except Exception:                                   # noqa: BLE001
        police.reader = _Complete(police.reader)


def _complete_largeurs(police) -> None:
    """Rend lisible une table `hmtx` plus courte que promis.

    Des exporteurs n'y gardent que les lettres employées. Les largeurs du
    PDF font foi, et les lettres se posent là où elles sont dessinées.
    """
    from fontTools.ttLib import newTable
    brut = police.reader['hmtx']
    ordre = police.getGlyphOrder()
    longues = min(police['hhea'].numberOfHMetrics, len(ordre))
    if len(brut) >= 4 * longues + 2 * (len(ordre) - longues):
        return
    table = newTable('hmtx')
    table.metrics = {}
    for nom in ordre:
        table.metrics[nom] = (0, getattr(police['glyf'][nom], 'xMin', 0))
    police['hmtx'] = table


#: Familles que le PDF nomme à sa façon, dont les quatorze polices qu'il
#: suppose connues.
_FAMILLES = {'times': 'Times New Roman', 'timesnewroman': 'Times New Roman',
             'helvetica': 'Arial', 'arial': 'Arial',
             'courier': 'Courier New', 'couriernew': 'Courier New'}


def nettoie_nom(nom: str) -> str:
    """Le nom d'un PDF tel que Windows l'écrit : `/ABCDEF+Arial-BoldMT` →
    `Arial Bold`, `/CenturyGothic,Italic` → `Century Gothic Italic`."""
    nom = nom.lstrip('/')
    if len(nom) > 7 and nom[6] == '+' and nom[:6].isupper():
        nom = nom[7:]
    famille, _, style = nom.replace(',', '-').partition('-')
    for fin in ('PSMT', 'PS', 'MT'):
        famille = famille.removesuffix(fin)
    famille = _FAMILLES.get(famille.replace(' ', '').lower()) or re.sub(
        r'(?<=[a-z])(?=[A-Z])', ' ', famille)
    style = style.removesuffix('MT')
    # « Semibold » est une graisse à part, pas un gras
    gras = '(?i)(?<!semi)(?<!demi)bold'
    traits = (['Bold'] if re.search(gras, style) else []) + (
        ['Italic'] if re.search('(?i)italic|oblique', style) else [])
    reste = re.sub(gras + '|italic|oblique|roman|regular|normal', '', style)
    return ' '.join([famille, *reste.replace('-', ' ').split(), *traits])


@functools.lru_cache(maxsize=1)
def _noms_des_caracteres() -> dict[int, str]:
    """Caractère → nom de glyphe, celui des polices d'Adobe."""
    from fontTools import agl
    return dict(agl.UV2AGL)


def _nom_du_caractere(caractere: int) -> str | None:
    return _noms_des_caracteres().get(caractere) if caractere else None


def _largeurs_cid(tableau) -> dict[int, float]:
    """`[1 [500 600] 10 20 700]` : par liste, ou par plage."""
    out: dict[int, float] = {}
    valeurs = [v.get_object() for v in tableau or []]
    i = 0
    #: des plages qui se recouvrent sans fin : un fichier abîmé
    reste = 1_000_000
    try:
        while i + 1 < len(valeurs) and reste > 0:
            premier = int(valeurs[i])
            if isinstance(valeurs[i + 1], list):
                for k, v in enumerate(valeurs[i + 1]):
                    out[premier + k] = float(v.get_object())
                i += 2
                continue
            dernier = min(int(valeurs[i + 1]), 0xFFFF)
            reste -= max(0, dernier - premier)
            for cid in range(premier, dernier + 1):
                out[cid] = float(valeurs[i + 2])
            i += 3
    except (IndexError, TypeError, ValueError):
        pass
    return out
