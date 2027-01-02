"""Survol animé des boutons et des listes / Animated hover feedback.

Une feuille de style Qt ne sait pas animer : `:hover` allume et éteint d'un
coup. Ici un **voile** translucide, posé sur ce que le pointeur survole,
apparaît et s'efface en fondu ; dans une liste il **glisse** d'une ligne à
l'autre. Le pointeur devient une main là où un clic agit.

Le voile laisse passer la souris et ne change ni la taille ni le contenu de
ce qu'il couvre. Si Windows a ses animations coupées, il s'affiche sans
fondu ni glissement.
"""
from __future__ import annotations

import ctypes
import sys

from PySide6.QtCore import (QAbstractAnimation, QEasingCurve, QEvent, QObject,
                            QRect, QRectF, Qt, QTimer, QVariantAnimation)
from PySide6.QtGui import QColor, QCursor, QPainter, QPen
from PySide6.QtWidgets import (QAbstractItemView, QComboBox, QHeaderView,
                               QListView, QPushButton, QToolButton, QWidget)
from shiboken6 import isValid

from . import helpbar

APPARAIT_MS = 120
EFFACE_MS = 180
GLISSE_MS = 110
#: Opacité du fond et du liseré, sur 255. Le fond passe **sur** le texte :
#: plus fort, il en mangerait le contraste (contrôlé sur tous les thèmes).
FOND = 34
LISERE = 210

_BOUTONS = (QPushButton, QToolButton, QComboBox)
_TYPES = frozenset((QEvent.Enter, QEvent.Leave, QEvent.HoverMove, QEvent.Hide,
                    QEvent.EnabledChange, QEvent.Resize))
#: Avec ceux de l'aide : tout autre événement repart aussitôt.
_UTILES = _TYPES | helpbar.TYPES

# … et de quoi appliquer une saisie en cours — voir
# `widgets.AppliqueSaisie`.
_UTILES |= {QEvent.Shortcut, QEvent.MouseButtonPress, QEvent.Wheel}


def animations_actives() -> bool:
    """Le réglage de Windows « Effets d'animation »."""
    if sys.platform != 'win32':
        return True
    actif = ctypes.c_int(1)
    # SPI_GETCLIENTAREAANIMATION
    if not ctypes.windll.user32.SystemParametersInfoW(
            0x1042, 0, ctypes.byref(actif), 0):
        return True
    return bool(actif.value)


class Voile(QWidget):
    """Ce qui se pose sur un bouton, ou sur la ligne survolée d'une liste."""

    def __init__(self, parent: QWidget, liste: bool) -> None:
        super().__init__(parent)
        self.liste = liste
        self.anime = animations_actives()
        self.force = 0.0
        self.but = QRect()
        self.setAttribute(Qt.WA_TransparentForMouseEvents)
        self.setAttribute(Qt.WA_NoSystemBackground)
        self.setFocusPolicy(Qt.NoFocus)
        self._fondu = QVariantAnimation(self)
        self._fondu.valueChanged.connect(self._force)
        self._fondu.finished.connect(self._fini)
        self._glisse = QVariantAnimation(self)
        self._glisse.setDuration(GLISSE_MS)
        self._glisse.setEasingCurve(QEasingCurve.OutCubic)
        self._glisse.valueChanged.connect(self.setGeometry)

    def montre(self, rect: QRect, glisse: bool = True) -> None:
        """Va sur `rect`, en glissant s'il était déjà visible."""
        if rect != self.but or self.geometry() != rect:
            self._glisse.stop()
            if glisse and self.anime and self.force > 0.05 and self.isVisible():
                self._glisse.setStartValue(self.geometry())
                self._glisse.setEndValue(rect)
                self._glisse.start()
            else:
                self.setGeometry(rect)
            self.but = QRect(rect)
        self.raise_()
        self.show()
        self._vers(1.0, APPARAIT_MS)

    def efface(self) -> None:
        self._vers(0.0, EFFACE_MS)

    def _vers(self, but: float, duree: int) -> None:
        en_cours = self._fondu.state() == QAbstractAnimation.Running
        if (self._fondu.endValue() if en_cours else self.force) == but:
            return
        self._fondu.stop()
        if not self.anime:
            self._force(but)
            self._fini()
            return
        self._fondu.setDuration(duree)
        self._fondu.setStartValue(float(self.force))
        self._fondu.setEndValue(but)
        self._fondu.start()

    def _force(self, valeur) -> None:
        self.force = float(valeur)
        self.update()

    def _fini(self) -> None:
        if self.force <= 0.0:
            self.hide()

    def paintEvent(self, _event) -> None:
        from . import theme
        accent = QColor(theme.current().accent)
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        fond = QColor(accent)
        fond.setAlpha(round(FOND * self.force))
        trait = QColor(accent)
        trait.setAlpha(round(LISERE * self.force))
        if self.liste:
            p.fillRect(self.rect(), fond)
            p.fillRect(QRect(0, 0, 3, self.height()), trait)
        else:
            p.setBrush(fond)
            p.setPen(QPen(trait, 1))
            p.drawRoundedRect(QRectF(self.rect()).adjusted(.5, .5, -.5, -.5),
                              4, 4)
        p.end()


def _ligne(vue: QAbstractItemView, pos) -> QRect:
    """Ce qu'un clic en `pos` prendrait : la ligne, ou la case. Vide si
    rien n'y répond."""
    index = vue.indexAt(pos)
    if not index.isValid() or not index.flags() & Qt.ItemIsEnabled:
        return QRect()
    r = vue.visualRect(index)
    en_icones = isinstance(vue, QListView) and vue.viewMode() == QListView.IconMode
    if not en_icones and vue.selectionBehavior() != QAbstractItemView.SelectItems \
            or isinstance(vue, QListView) and not en_icones:
        r = QRect(0, r.y(), vue.viewport().width(), r.height())
    return r.intersected(vue.viewport().rect())


class Survol(QObject):
    """Filtre posé sur l'application : un seul élément survolé à la fois."""

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self._cible: QWidget | None = None
        self._voile: Voile | None = None
        self._vue: QAbstractItemView | None = None
        self._main = False
        self._liens: list = []
        #: Les routeurs d'aide servis au passage — voir `helpbar.install`.
        self.routeurs: list = []

    def eventFilter(self, obj, event) -> bool:
        genre = event.type()
        if genre not in _UTILES:
            return False
        for routeur in self.routeurs:
            if routeur.traite(obj, event, genre):
                return True
        if genre not in _TYPES:
            return False
        if genre == QEvent.Enter:
            self._entre(obj)
        elif obj is self._cible:
            if genre in (QEvent.Leave, QEvent.Hide):
                self._quitte()
            elif genre == QEvent.HoverMove:
                if self._vue is not None:
                    self._suit(event.position().toPoint())
            elif genre == QEvent.EnabledChange and not obj.isEnabled():
                self._quitte()
            elif genre == QEvent.Resize:
                self._replace()
        return False

    # -- interne -----------------------------------------------------------

    def _entre(self, obj) -> None:
        if obj is self._cible or not isinstance(obj, QWidget):
            return
        vue = None
        if not isinstance(obj, _BOUTONS):
            parent = obj.parentWidget()
            if (not isinstance(parent, QAbstractItemView)
                    or isinstance(parent, QHeaderView)
                    or parent.viewport() is not obj
                    # la liste d'un menu déroulant : sa sélection suit déjà
                    # le pointeur
                    or obj.window().inherits('QComboBoxPrivateContainer')):
                return
            vue = parent
        self._quitte()
        if not obj.isEnabled():
            return
        voile = next((v for v in obj.children() if isinstance(v, Voile)), None)
        self._cible, self._vue = obj, vue
        self._voile = voile or Voile(obj, vue is not None)
        if vue is None:
            self._curseur(True)
            self._voile.montre(obj.rect(), glisse=False)
            return
        obj.setAttribute(Qt.WA_Hover)
        signaux = [vue.verticalScrollBar().valueChanged,
                   vue.horizontalScrollBar().valueChanged]
        modele = vue.model()
        if modele is not None:
            signaux += [modele.modelReset, modele.layoutChanged,
                        modele.rowsInserted, modele.rowsRemoved]
        self._liens = [s.connect(self._plus_tard) for s in signaux]
        self._suit(obj.mapFromGlobal(QCursor.pos()))

    def _quitte(self) -> None:
        for lien in self._liens:
            QObject.disconnect(lien)
        self._liens = []
        cible, voile = self._cible, self._voile
        if cible is not None and isValid(cible):
            self._curseur(False)
            if voile is not None and isValid(voile):
                voile.efface()
        self._cible = self._voile = self._vue = None
        self._main = False

    def _curseur(self, main: bool) -> None:
        """La main, sans toucher au curseur qu'un élément s'est donné."""
        if main == self._main:
            return
        if main:
            if self._cible.testAttribute(Qt.WA_SetCursor):
                return
            self._cible.setCursor(Qt.PointingHandCursor)
        else:
            self._cible.unsetCursor()
        self._main = main

    def _suit(self, pos, glisse: bool = True) -> None:
        r = _ligne(self._vue, pos)
        self._curseur(not r.isEmpty())
        if r.isEmpty():
            self._voile.efface()
        else:
            self._voile.montre(r, glisse)

    def _plus_tard(self, *_args) -> None:
        # la liste n'a pas fini de se déplacer quand elle l'annonce
        QTimer.singleShot(0, self, self._replace)

    def _replace(self) -> None:
        if self._cible is None or not isValid(self._cible):
            return
        if self._vue is None:
            self._voile.montre(self._cible.rect(), glisse=False)
        else:
            self._suit(self._cible.mapFromGlobal(QCursor.pos()), glisse=False)


def installe(app) -> Survol:
    """Pose le survol sur l'application, une seule fois."""
    pose = app.findChild(Survol)
    if pose is None:
        pose = Survol(app)
        app.installEventFilter(pose)
    return pose
