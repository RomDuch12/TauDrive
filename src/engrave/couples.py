"""Couples fréquence / impulsion / F-T pulse couples.

Sur une source **MOPA**, la durée d'impulsion et la fréquence ne sont pas
deux réglages libres : chaque forme d'onde a sa **fréquence de coupure**.
Au-dessus, la source donne toute sa puissance ; au-dessous, elle la
baisse pour tenir sa puissance de crête. Les régler séparément dans un
coupon d'essai produit donc des cases qui ne veulent rien dire — une
impulsion de 2 ns à 50 kHz ne reçoit que 4 % de la puissance demandée,
une de 250 ns à 1000 kHz est bridée par la source.

Ce qui se fait varier utilement, c'est le **couple** : *1300-2*, *375-9*,
*250-13* — la fréquence en kHz, puis la durée en ns. Un axe de coupon
peut donc porter un couple entier, et chaque case reçoit les deux
réglages d'un bloc.

**Deux tables.**

* La **table constructeur** : les seize formes d'onde de la source,
  chacune à sa fréquence de coupure — le point où un tir porte le plus
  d'énergie. Lecture seule, et seule disponible en mode normal.
* Les **couples d'atelier**, réservés au mode expert, avec un
  gestionnaire complet. C'est là qu'on range ce qu'on a mesuré sur pièce,
  **sous le nom du travail qu'il sert** — *Client A fin* — car c'est
  ainsi qu'on le cherche, bien avant de se souvenir que c'est du 200-60.
  Ce sont des données d'atelier : le plugin de l'atelier les apporte
  (`plugins.Api.add_couples`), le cœur libre n'en a aucun.

Un troisième jeu se **récolte** : les couples réellement portés par les
outils du magasin de la machine. Ceux-là ne sont pas supposés, ils
ont gravé.

`diagnose` dit ce que la source fera d'un couple quelconque — puissance
disponible, énergie par tir, bridage — et `export_waveforms` écrit la
table dans un fichier que d'autres logiciels peuvent lire.
"""
from __future__ import annotations

import dataclasses
import json
import pathlib
from dataclasses import dataclass

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (QDialog, QDialogButtonBox, QHBoxLayout,
                               QLabel, QLineEdit, QListWidget,
                               QListWidgetItem, QMessageBox, QPushButton,
                               QVBoxLayout)

from . import session
from .widgets import IntSpin
from . import theme

#: Clé de rangement des couples du poste.
STORE = 'couples/custom'

#: Bornes admises, reprises de `reference/limites-machine.md`.
F_MIN_KHZ, F_MAX_KHZ = 1, 4000
T_MIN_NS, T_MAX_NS = 1, 2000


@dataclass(frozen=True)
class Couple:
    """Une fréquence et la durée d'impulsion qui va avec."""
    frequency_khz: float
    pulse_width_ns: int
    #: D'où il vient : 'constructeur', 'atelier', 'poste' ou 'magasin'.
    origin: str = 'poste'
    #: Le travail qu'il sert, quand il en sert un — « Client A fin ».
    #: C'est sous ce nom-là qu'un opérateur le cherche, bien avant de se
    #: souvenir que c'est du 200-60.
    name: str = ''

    def key(self) -> str:
        """L'écriture d'atelier : « 1300-2 »."""
        return f'{self.frequency_khz:g}-{self.pulse_width_ns:g}'

    def label(self) -> str:
        titre = f'{self.key()}   ({self.frequency_khz:g} kHz · '
        titre += f'{self.pulse_width_ns:g} ns)'
        return f'{titre}   —   {self.name}' if self.name else titre

    def values(self) -> dict:
        """Ce qu'il pose dans une process."""
        return {'frequency_khz': float(self.frequency_khz),
                'pulse_width_ns': int(self.pulse_width_ns)}


@dataclass(frozen=True)
class Waveform:
    """Une forme d'onde de la source : une ligne de la table du fabricant."""
    pulse_width_ns: int
    #: Fréquence de coupure du modèle 20 W, en kHz.
    cutoff_20w_khz: float
    #: Fréquence de coupure du modèle 30 W — celui de la machine.
    cutoff_khz: float
    #: Fréquence maximale de cette forme d'onde, en kHz.
    top_khz: float

    def max_khz(self) -> float:
        """Fréquence maximale **utile**, bridage de protection compris."""
        if self.pulse_width_ns >= LONG_PULSE_NS:
            return min(self.top_khz, LONG_PULSE_MAX_KHZ)
        return self.top_khz

    def couple(self) -> Couple:
        return Couple(self.cutoff_khz, self.pulse_width_ns, 'constructeur')


#: Modèle de la source, et ce que son manuel en dit.
SOURCE = 'JPT YDFLP-E-30-M7-S-R'
MANUAL = ('JPT, YDFLP-E-20/30-M7 User Manual V1.4, '
          'table 4 « Cut-off Frequency Value »')
#: Puissance moyenne de la source, en watts.
SOURCE_W = 30.0
#: Énergie maximale d'un tir, en millijoules.
PULSE_MAX_MJ = 0.8
#: À partir de cette durée d'impulsion, la source bride la fréquence
#: « pour la sécurité et la durée de vie » — note de la table 4.
LONG_PULSE_NS = 80
LONG_PULSE_MAX_KHZ = 400.0

#: **Les seize formes d'onde** de la source JPT MOPA 30 W (série M7).
#:
#: La fréquence de la table est une **coupure, non un plafond** : le
#: manuel garantit la puissance attendue au-dessus, et dit qu'au-dessous
#: la puissance baisse d'autant pour tenir la puissance de crête. Chaque
#: couple de la table est donc le point où cette forme d'onde porte **le
#: plus d'énergie par tir** ; monter en fréquence divise cette énergie,
#: descendre fait perdre de la puissance sans rien gagner par tir.
#:
#: Treize de ces lignes avaient été relevées sur la machine, dont la
#: source rend la table en RS-232 : elles sont, valeur pour valeur, la
#: colonne 30 W du manuel — c'est ce qui a identifié le modèle. Les
#: trois autres (4, 6 et 150 ns) viennent du manuel seul.
#:
#: Jusqu'à la 1.271, cette table était lue à l'envers, comme une
#: fréquence à ne pas dépasser.
WAVEFORMS: tuple[Waveform, ...] = (
    Waveform(2, 850, 1300, 4000),
    Waveform(4, 500, 750, 4000),
    Waveform(6, 320, 480, 4000),
    Waveform(9, 250, 375, 4000),
    Waveform(13, 170, 250, 3000),
    Waveform(20, 115, 170, 3000),
    Waveform(30, 90, 135, 3000),
    Waveform(45, 75, 110, 2000),
    Waveform(60, 65, 100, 2000),
    Waveform(80, 60, 90, 2000),
    Waveform(100, 55, 80, 1000),
    Waveform(150, 30, 45, 1000),
    Waveform(200, 25, 37, 1000),
    Waveform(250, 25, 37, 900),
    Waveform(350, 25, 37, 600),
    Waveform(500, 25, 37, 500),
)

#: Les mêmes, en couples : chaque forme d'onde à sa coupure.
FACTORY: tuple[Couple, ...] = tuple(w.couple() for w in WAVEFORMS)


def waveform(pulse_ns: float) -> Waveform:
    """La forme d'onde la plus proche de cette durée d'impulsion."""
    return min(WAVEFORMS, key=lambda w: abs(w.pulse_width_ns - pulse_ns))


def power_share(f_khz: float, pulse_ns: float) -> float:
    """Part de la puissance demandée que la source donnera, de 0 à 1.

    Toute, à la coupure et au-dessus ; au-dessous, l'énergie par tir
    reste celle de la coupure et la puissance suit la fréquence.
    """
    if f_khz <= 0:
        return 0.0
    return min(1.0, f_khz / waveform(pulse_ns).cutoff_khz)


def pulse_energy_uj(f_khz: float, pulse_ns: float,
                    power_percent: float = 100.0) -> float:
    """Énergie d'un tir, en microjoules — ordre de grandeur.

    Puissance moyenne sur fréquence, la fréquence comptée au moins à la
    coupure : en dessous, baisser f ne donne pas plus d'énergie par tir.
    """
    f = max(f_khz, waveform(pulse_ns).cutoff_khz)
    return SOURCE_W * power_percent / 100.0 / f * 1000.0


def diagnose(f_khz: float, pulse_ns: float,
             power_percent: float = 100.0) -> tuple[str, str]:
    """Ce que la source fera de ce couple : `(niveau, phrase)`.

    `niveau` : 'ok' ; 'warn' si la source ne donnera pas ce qui est
    affiché — fréquence sous la coupure, ou durée qui n'est pas une de
    ses formes d'onde ; 'alarm' si la fréquence dépasse ce qu'elle tient.
    """
    w = waveform(pulse_ns)
    tau = f'{w.pulse_width_ns:g} ns'
    if w.pulse_width_ns != pulse_ns:
        tau += f' (la plus proche de {pulse_ns:g} ns)'
    if pulse_ns > WAVEFORMS[-1].pulse_width_ns:
        return 'alarm', ('La source ne va que jusqu\'à '
                         f'{WAVEFORMS[-1].pulse_width_ns} ns.')
    if f_khz > w.max_khz():
        raison = (' (bridage des impulsions de 80 ns et plus)'
                  if w.max_khz() < w.top_khz else '')
        return 'alarm', (f'À {tau}, la source s\'arrête à '
                         f'{w.max_khz():g} kHz{raison}.')
    energie = pulse_energy_uj(f_khz, pulse_ns, power_percent)
    tir = f'≈ {_round_uj(energie)} µJ par tir'
    part = power_share(f_khz, pulse_ns)
    if part < 0.995:
        return 'warn', (
            f'Sous la coupure de {w.cutoff_khz:g} kHz à {tau} : la source '
            f'ne donnera que {part * 100:.0f} % de la puissance réglée. '
            f'{tir[0].upper()}{tir[1:]}.')
    if w.pulse_width_ns != pulse_ns:
        return 'warn', (
            f'{pulse_ns:g} ns n\'est pas une forme d\'onde de la source ; '
            f'la plus proche est {w.pulse_width_ns:g} ns. '
            f'{tir[0].upper()}{tir[1:]}.')
    return 'ok', f'Toute la puissance · {tir}.'


def _round_uj(energie: float) -> str:
    """Deux chiffres significatifs : c'est un ordre de grandeur."""
    return f'{float(f"{energie:.2g}"):g}'.replace('.', ',')


#: Format du fichier d'échange de la table — voir `export_waveforms`.
WAVEFORMS_FORMAT = 'taudrive-formes-onde'


def waveforms_dict() -> dict:
    """La table, telle qu'elle s'écrit pour un autre logiciel."""
    return {
        'format': WAVEFORMS_FORMAT,
        'version': 1,
        'source': {
            'fabricant': 'JPT', 'modele': 'YDFLP-E-30-M7-S-R',
            'type': 'MOPA à fibre, 1064 nm',
            'puissance_w': SOURCE_W, 'energie_max_mj': PULSE_MAX_MJ,
            'impulsion_ns': [WAVEFORMS[0].pulse_width_ns,
                             WAVEFORMS[-1].pulse_width_ns],
            'frequence_khz': [1, 4000],
        },
        'reference': MANUAL,
        'champs': {
            'impulsion_ns': 'durée d\'impulsion T ; la source n\'en connaît '
                            'pas d\'autre',
            'coupure_khz': 'fréquence F de coupure, modèle 30 W : toute la '
                           'puissance au-dessus ; au-dessous, la puissance '
                           'baisse comme F / coupure',
            'coupure_20w_khz': 'la même, modèle 20 W (YDFLP-E-20-M7-S-R)',
            'max_khz': 'fréquence maximale utile, bridage compris',
            'max_manuel_khz': 'fréquence maximale de la table du manuel',
            'energie_uj': 'énergie d\'un tir à la coupure, pleine puissance '
                          '(calculée : puissance / coupure)',
            'couple': 'écriture d\'atelier « F-T », à la coupure',
        },
        'regles': [
            'Choisir d\'abord T, puis F au-dessus de coupure_khz et '
            'au-dessous de max_khz.',
            f'À partir de {LONG_PULSE_NS} ns, la source bride F à '
            f'{LONG_PULSE_MAX_KHZ:g} kHz.',
            'Énergie d\'un tir (µJ) = puissance_w × P% / 100 / '
            'max(F, coupure_khz) × 1000.',
        ],
        'formes_onde': [
            {'impulsion_ns': w.pulse_width_ns,
             'coupure_khz': w.cutoff_khz,
             'coupure_20w_khz': w.cutoff_20w_khz,
             'max_khz': w.max_khz(),
             'max_manuel_khz': w.top_khz,
             'energie_uj': float(
                 f'{pulse_energy_uj(w.cutoff_khz, w.pulse_width_ns):.3g}'),
             'couple': w.couple().key()}
            for w in WAVEFORMS],
    }


def export_waveforms(path) -> pathlib.Path:
    """Écrit la table des formes d'onde en JSON. Rend le chemin."""
    cible = pathlib.Path(path)
    cible.parent.mkdir(parents=True, exist_ok=True)
    cible.write_text(json.dumps(waveforms_dict(), indent=2,
                                ensure_ascii=False) + '\n',
                     encoding='utf-8')
    return cible


#: Couples mesurés à l'atelier, nommés d'après le travail qu'ils servent.
#:
#: Ils ne sont pas dans la table constructeur : ce sont des points de
#: fonctionnement trouvés sur pièce, et gardés parce qu'ils marchent. Deux
#: travaux peuvent partager le même couple — *Client A fin* et *Client B*
#: gravant tous deux en 200-60 — auquel cas c'est **un** couple qui porte
#: les deux noms : un coupon n'a rien à gagner à graver deux fois la même
#: case.
#:
#: Réservés au mode expert, comme les couples du poste : ce sont des
#: valeurs d'atelier, pas des limites de la source. **Aucun au cœur
#: libre** : le plugin de l'atelier les apporte — voir `workshop_raw`.
WORKSHOP: tuple[Couple, ...] = ()


def workshop_raw() -> list[Couple]:
    """Les couples d'atelier tels que déclarés : le cœur, puis les plugins."""
    from .plugins import REGISTRY
    return list(WORKSHOP) + list(REGISTRY.couples)


def workshop() -> list[Couple]:
    """Les couples d'atelier, un par valeur, noms réunis."""
    return _merge(workshop_raw())


def _merge(couples) -> list[Couple]:
    """Réunit les doublons de valeur en gardant tous leurs noms."""
    vus: dict[str, Couple] = {}
    for couple in couples:
        connu = vus.get(couple.key())
        if connu is None:
            vus[couple.key()] = couple
        elif couple.name and couple.name not in connu.name:
            vus[couple.key()] = dataclasses.replace(
                connu, name=f'{connu.name} · {couple.name}'
                if connu.name else couple.name)
    return sorted(vus.values(), key=lambda c: c.pulse_width_ns)


def factory() -> list[Couple]:
    """La table constructeur, triée de la plus courte impulsion à la plus
    longue."""
    return sorted(FACTORY, key=lambda c: c.pulse_width_ns)


def custom() -> list[Couple]:
    """Les couples du poste, tels qu'ils ont été rangés."""
    brut = session.settings().value(STORE) or []
    if not isinstance(brut, list):
        return []
    out = []
    for entree in brut:
        try:
            out.append(Couple(float(entree['f']), int(entree['t']), 'poste',
                              str(entree.get('n', '') or '')))
        except (TypeError, ValueError, KeyError):
            continue
    return sorted(out, key=lambda c: c.pulse_width_ns)


def save_custom(couples: list[Couple]) -> None:
    session.settings().setValue(
        STORE, [{'f': c.frequency_khz, 't': c.pulse_width_ns, 'n': c.name}
                for c in couples])


def from_magazine() -> list[Couple]:
    """Les couples réellement portés par les outils de la machine.

    Ceux-là ne sont pas supposés : ils sont dans `dbpunte.mag`, et ils ont
    gravé. Le magasin est lu, jamais écrit.
    """
    from . import toolstore
    vus: set[tuple[float, int]] = set()
    for outil in toolstore.tools():
        if outil.separator() or not outil.frequency_hz or not outil.pulse_width_ns:
            continue
        vus.add((round(outil.frequency_hz / 1000.0, 3),
                 int(outil.pulse_width_ns)))
    return sorted((Couple(f, t, 'magasin') for f, t in vus),
                  key=lambda c: (c.pulse_width_ns, c.frequency_khz))


def magazine_issues() -> list[tuple[str, Couple, str, str]]:
    """Les outils du magasin dont le couple ne donne pas ce qu'il affiche :
    `(outil, couple, niveau, phrase)`, les plus graves d'abord."""
    from . import toolstore
    out = []
    for outil in toolstore.tools():
        if outil.separator() or not outil.frequency_hz or not outil.pulse_width_ns:
            continue
        couple = Couple(round(outil.frequency_hz / 1000.0, 3),
                        int(outil.pulse_width_ns), 'magasin')
        niveau, phrase = diagnose(couple.frequency_khz, couple.pulse_width_ns,
                                  outil.power_percent)
        if niveau != 'ok':
            out.append((f'T{outil.number} {outil.name}', couple, niveau,
                        phrase))
    return sorted(out, key=lambda e: e[2] != 'alarm')


def available(expert: bool = False) -> list[Couple]:
    """Couples proposés : la table seule en mode normal, tout en expert.

    Le mode normal ne montre que la table constructeur — c'est la règle
    posée pour les réglages qu'un opérateur ne doit pas pouvoir inventer,
    la même que pour la fréquence et l'impulsion prises séparément.
    """
    if not expert:
        return factory()
    connus = list(factory())
    vus = {c.key() for c in connus}
    for couple in _merge(workshop_raw() + custom()):
        if couple.key() not in vus:
            vus.add(couple.key())
            connus.append(couple)
    return connus


def parse(texte: str) -> Couple | None:
    """Lit « 1300-2 », « 1300/2 » ou « 1300 2 ». Rend None si c'est illisible."""
    morceaux = str(texte or '').replace('/', '-').replace(' ', '-').split('-')
    morceaux = [m for m in morceaux if m]
    if len(morceaux) != 2:
        return None
    try:
        return Couple(float(morceaux[0].replace(',', '.')),
                      int(float(morceaux[1].replace(',', '.'))))
    except ValueError:
        return None


class CoupleManager(QDialog):
    """Gestionnaire des couples du poste. **Mode expert seulement.**

    La table constructeur y figure en lecture seule, pour qu'on voie ce
    qu'on complète ; seuls les couples du poste s'ajoutent, se modifient
    et s'effacent.
    """

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self.setWindowTitle('Couples fréquence / impulsion')
        self.setMinimumSize(520, 460)
        self._couples = custom()

        dehors = QVBoxLayout(self)
        dehors.addWidget(QLabel(
            'Sur une source MOPA, la durée d\'impulsion et la fréquence '
            'vont par paires.<br>La table constructeur donne la fréquence '
            'où chaque durée porte le plus d\'énergie : restez '
            '<b>à cette fréquence ou au-dessus</b>.'))

        self.w_list = QListWidget()
        self.w_list.currentItemChanged.connect(lambda *_: self._selected())
        dehors.addWidget(self.w_list, 1)

        saisie = QHBoxLayout()
        saisie.addWidget(QLabel('Fréquence'))
        self.w_f = IntSpin(100, F_MIN_KHZ, F_MAX_KHZ, 10, 'kHz')
        saisie.addWidget(self.w_f)
        saisie.addWidget(QLabel('Impulsion'))
        self.w_t = IntSpin(20, T_MIN_NS, T_MAX_NS, 1, 'ns')
        saisie.addWidget(self.w_t)
        self.w_name = QLineEdit()
        self.w_name.setPlaceholderText('travail servi — « Client A fin »')
        self.w_name.setToolTip(
            'Facultatif, mais c\'est sous ce nom qu\'on retrouve un '
            'couple :\non se souvient du travail bien avant de se '
            'souvenir du 200-60.')
        self.w_name.returnPressed.connect(self._add)
        saisie.addWidget(self.w_name, 1)
        self.w_add = QPushButton('Ajouter')
        self.w_add.clicked.connect(self._add)
        saisie.addWidget(self.w_add)
        dehors.addLayout(saisie)

        self.w_note = QLabel('')
        self.w_note.setWordWrap(True)
        self.w_note.setStyleSheet(theme.css('text_dim', 11))
        dehors.addWidget(self.w_note)

        boutons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok |
                                   QDialogButtonBox.StandardButton.Cancel)
        boutons.button(QDialogButtonBox.StandardButton.Ok).setText(
            'Enregistrer')
        boutons.accepted.connect(self._store)
        boutons.rejected.connect(self.reject)
        self.w_drop = QPushButton('Supprimer')
        self.w_drop.clicked.connect(self._drop)
        boutons.addButton(self.w_drop, QDialogButtonBox.ActionRole)
        self.w_harvest = QPushButton('Reprendre ceux du magasin')
        self.w_harvest.setToolTip(
            'Ajoute les couples réellement portés par les outils de la '
            'machine.\nIls ne sont pas supposés : ils ont gravé.')
        self.w_harvest.clicked.connect(self._harvest)
        boutons.addButton(self.w_harvest, QDialogButtonBox.ActionRole)
        dehors.addWidget(boutons)

        self._refresh()

    # -- affichage ---------------------------------------------------------

    def _refresh(self) -> None:
        garde = self._current().key() if self._current() else ''
        self.w_list.clear()
        # Les deux tables livrées d'abord, en lecture seule, pour qu'on
        # voie ce qu'on complète et qu'on ne redouble pas un couple connu.
        for couple in factory():
            item = QListWidgetItem(f'{couple.label()}   — constructeur')
            item.setData(Qt.UserRole, couple)
            item.setForeground(Qt.gray)
            self.w_list.addItem(item)
        for couple in workshop():
            item = QListWidgetItem(f'{couple.label()}   — atelier')
            item.setData(Qt.UserRole, couple)
            item.setForeground(Qt.gray)
            self.w_list.addItem(item)
        for couple in self._couples:
            item = QListWidgetItem(f'{couple.label()}   — poste')
            item.setData(Qt.UserRole, couple)
            self.w_list.addItem(item)
            if couple.key() == garde:
                self.w_list.setCurrentItem(item)
        self._selected()

    def _current(self) -> Couple | None:
        item = self.w_list.currentItem()
        return item.data(Qt.UserRole) if item else None

    def _selected(self) -> None:
        couple = self._current()
        propre = bool(couple and couple.origin == 'poste')
        self.w_drop.setEnabled(propre)
        if couple is None:
            self.w_note.setText(f'{len(self._couples)} couple(s) du poste.')
            return
        _niveau, phrase = diagnose(couple.frequency_khz,
                                   couple.pulse_width_ns)
        venue = {'constructeur': 'table de la source, en lecture seule',
                 'atelier': 'mesuré sur pièce, livré avec TauDrive',
                 'magasin': 'porté par un outil de la machine'}.get(
                     couple.origin, 'couple du poste')
        self.w_note.setText(f'{couple.key()} · {venue} · {phrase}')

    # -- gestes ------------------------------------------------------------

    def _add(self) -> None:
        couple = Couple(float(self.w_f.value()), int(self.w_t.value()),
                        'poste', self.w_name.text().strip())
        connus = self._couples + factory() + workshop()
        if any(c.key() == couple.key() for c in connus):
            QMessageBox.information(self, 'Couples',
                                    f'{couple.key()} figure déjà dans la '
                                    f'liste.')
            return
        self.w_name.clear()
        self._couples.append(couple)
        self._couples.sort(key=lambda c: c.pulse_width_ns)
        self._refresh()

    def _drop(self) -> None:
        couple = self._current()
        if couple is None or couple.origin != 'poste':
            return
        self._couples = [c for c in self._couples if c.key() != couple.key()]
        self._refresh()

    def _harvest(self) -> None:
        connus = ({c.key() for c in self._couples}
                  | {c.key() for c in factory()}
                  | {c.key() for c in workshop()})
        ajoutes = 0
        for couple in from_magazine():
            if couple.key() not in connus:
                connus.add(couple.key())
                self._couples.append(Couple(couple.frequency_khz,
                                            couple.pulse_width_ns, 'poste',
                                            'repris du magasin'))
                ajoutes += 1
        self._couples.sort(key=lambda c: c.pulse_width_ns)
        self._refresh()
        self.w_note.setText(f'{ajoutes} couple(s) repris du magasin.')

    def _store(self) -> None:
        save_custom(self._couples)
        self.accept()
