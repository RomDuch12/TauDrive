"""Réparer un job déplacé : son CLJOB désigne l'ancien dossier.

Un CLJOB donne à ClTerm le chemin complet de chaque `.ISO`. Le dossier
déplacé, renommé ou recopié, ce chemin ne mène plus nulle part — ou, pire,
mène encore à l'ancienne version. Les `.ISO`, eux, ne portent aucun
chemin : il n'y a que les balises `<NOME>` du CLJOB à réécrire, et c'est
tout ce qu'on touche, octet pour octet.

Chaque `.ISO` est cherché par son nom à côté du CLJOB, puis dans ses
sous-dossiers. S'il en manque un seul, le job n'est pas réparé : un
programme à moitié juste graverait la moitié du travail.
"""
from __future__ import annotations

import dataclasses
import os
import pathlib
import re

from . import iso

#: Au-delà, on s'est trompé de dossier (un disque entier).
JOBS_MAX = 2000

_NOME = re.compile(rb'(<NOME>)(.*?)(</NOME>)', re.S)
_ENTITES = (('&lt;', '<'), ('&gt;', '>'), ('&quot;', '"'), ('&apos;', "'"),
            ('&amp;', '&'))

JUSTE, CORRIGER, ABSENT, AMBIGU, ACCENT, ILLISIBLE = (
    'juste', 'corriger', 'absent', 'ambigu', 'accent', 'illisible')


@dataclasses.dataclass
class Job:
    """Un CLJOB lu, et où sont vraiment ses `.ISO`."""
    chemin: pathlib.Path
    #: Le dossier choisi ; `chemin` est dedans.
    base: pathlib.Path
    octets: bytes = b''
    #: (chemin écrit dans le CLJOB, chemins trouvés depuis son dossier)
    fichiers: list = dataclasses.field(default_factory=list)
    erreur: str = ''

    def dossier_machine(self, racine: str) -> str:
        reste = self.chemin.parent.relative_to(self.base).parts
        return '\\'.join((racine.replace('/', '\\').rstrip('\\'),) + reste)

    def nouveaux(self, racine: str) -> list[str]:
        d = self.dossier_machine(racine)
        return ['\\'.join((d,) + t[0]) if len(t) == 1 else ''
                for _, t in self.fichiers]

    def etat(self, racine: str) -> str:
        if self.erreur:
            return ILLISIBLE
        if any(not t for _, t in self.fichiers):
            return ABSENT
        if any(len(t) > 1 for _, t in self.fichiers):
            return AMBIGU
        neufs = self.nouveaux(racine)
        if all(a.replace('/', '\\').casefold() == n.casefold()
               for (a, _), n in zip(self.fichiers, neufs)):
            return JUSTE
        # un accent serait translittéré à l'export : ici, le dossier
        # existe, et le chemin translittéré ne le désignerait pas
        return CORRIGER if all(n.isascii() for n in neufs) else ACCENT

    def phrase(self, racine: str) -> str:
        """Ce qu'il en est, en une ligne."""
        etat, n = self.etat(racine), len(self.fichiers)
        if etat == ILLISIBLE:
            return self.erreur
        noms = [_nom(a) for a, t in self.fichiers if len(t) != 1]
        suite = ', '.join(noms[:3]) + (' …' if len(noms) > 3 else '')
        return {
            JUSTE: 'déjà juste',
            CORRIGER: f'à réparer — {n} fichier(s) .ISO',
            ABSENT: f'{len(noms)} .ISO introuvable(s) dans ce dossier : '
                    + suite,
            AMBIGU: f'plusieurs fichiers du même nom : {suite}',
            ACCENT: 'accent ou signe particulier dans le chemin : '
                    'renommez le dossier, la machine ne le lirait pas',
        }[etat]


def _nom(chemin: str) -> str:
    return re.split(r'[\\/]', chemin)[-1]


def _decode(brut: bytes) -> str:
    try:
        texte = brut.decode('utf-8')
    except UnicodeDecodeError:
        texte = brut.decode('cp1252', 'replace')
    for entite, signe in _ENTITES:
        texte = texte.replace(entite, signe)
    return texte.strip()


def chercher(cible) -> list[pathlib.Path]:
    """Les CLJOB d'un dossier et de ses sous-dossiers, ou celui qu'on
    donne."""
    cible = pathlib.Path(cible)
    if cible.is_file():
        return [cible]
    trouves: list[pathlib.Path] = []
    for dossier, sous, noms in os.walk(cible):
        sous.sort(key=str.casefold)
        trouves += [pathlib.Path(dossier) / n
                    for n in sorted(noms, key=str.casefold)
                    if n.casefold().endswith('.cljob')]
        if len(trouves) >= JOBS_MAX:
            return trouves[:JOBS_MAX]
    return trouves


def lire(chemin, base=None) -> Job:
    """Lit un CLJOB et cherche ses `.ISO`. Ne lève pas : `Job.erreur`."""
    chemin = pathlib.Path(chemin)
    job = Job(chemin, pathlib.Path(base) if base else chemin.parent)
    try:
        job.octets = chemin.read_bytes()
        ecrits = [_decode(m[2]) for m in _NOME.finditer(job.octets)]
        if b'<LISTA_LAVORI>' not in job.octets or not any(ecrits):
            job.erreur = 'ce fichier ne désigne aucun .ISO'
            return job
        ici = {e.name.casefold(): (e.name,) for e in os.scandir(chemin.parent)
               if e.is_file()}
        dessous: dict | None = None
        for ecrit in ecrits:
            cle = _nom(ecrit).casefold()
            if cle in ici:
                job.fichiers.append((ecrit, [ici[cle]]))
                continue
            if dessous is None:
                dessous = {}
                for d, _, noms in os.walk(chemin.parent):
                    parts = pathlib.Path(d).relative_to(chemin.parent).parts
                    for n in noms:
                        dessous.setdefault(n.casefold(), []).append(
                            parts + (n,))
            job.fichiers.append((ecrit, dessous.get(cle, []) if cle else []))
    except OSError as exc:
        job.erreur = f'illisible ({exc.strerror or exc})'
    return job


def reparer(job: Job, racine: str) -> pathlib.Path:
    """Réécrit les chemins du CLJOB. Rend la copie de l'original.

    Lève `ValueError` si le job n'est pas réparable, ou s'il a changé
    depuis qu'on l'a lu ; `OSError` si l'écriture échoue — l'original est
    alors intact.
    """
    if job.etat(racine) != CORRIGER:
        raise ValueError(job.phrase(racine))
    if job.chemin.read_bytes() != job.octets:
        raise ValueError('le fichier a changé entre-temps : relancez')
    neufs = iter(job.nouveaux(racine))
    octets = _NOME.sub(
        lambda m: m[1] + iso.escape(next(neufs)).encode('ascii') + m[3],
        job.octets)
    # pas en `.CLJOB` : la machine n'a pas à le proposer
    copie, k = job.chemin.with_name(job.chemin.name + '.avant'), 2
    while copie.exists():
        copie = job.chemin.with_name(f'{job.chemin.name}.avant-{k}')
        k += 1
    copie.write_bytes(job.octets)
    tmp = job.chemin.with_name(job.chemin.name + '.tmp')
    try:
        tmp.write_bytes(octets)
        os.replace(tmp, job.chemin)
    except OSError:
        tmp.unlink(missing_ok=True)
        copie.unlink(missing_ok=True)
        raise
    job.octets = octets
    job.fichiers = [(n, t) for n, (_, t)
                    in zip(job.nouveaux(racine), job.fichiers)]
    return copie


# --------------------------------------------------------------------------

def dialogue(parent, vue, depart: str = ''):
    """`vue(dossier)` rend `(chemins proposés, sûr)` : comment la machine
    voit ce dossier, le plus probable d'abord."""
    from PySide6.QtCore import Qt
    from PySide6.QtWidgets import (QDialog, QDialogButtonBox, QFileDialog,
                                   QFormLayout, QHBoxLayout, QHeaderView,
                                   QLabel, QPushButton, QTableWidget,
                                   QTableWidgetItem, QVBoxLayout)
    from . import session, theme
    from .widgets import Combo

    class RepareDialog(QDialog):
        def __init__(self) -> None:
            super().__init__(parent)
            self.jobs: list[Job] = []
            self.setWindowTitle('Réparer un job déplacé')
            self.setMinimumSize(720, 420)
            dehors = QVBoxLayout(self)
            mot = QLabel(
                'Le programme de la machine (CLJOB) désigne ses fichiers '
                '.ISO par leur chemin complet : déplacé ou renommé, le '
                'dossier n\'est plus trouvé. Choisissez le job là où il est '
                'maintenant ; TauDrive lui fait désigner ce dossier. Les '
                '.ISO ne sont pas modifiés.')
            mot.setWordWrap(True)
            dehors.addWidget(mot)
            rang = QHBoxLayout()
            for texte, geste in (('Un job…', self._un_job),
                                 ('Un dossier…', self._un_dossier)):
                b = QPushButton(texte)
                b.setAutoDefault(False)
                b.clicked.connect(geste)
                rang.addWidget(b)
            self.w_cible = QLabel('Aucun job choisi.')
            self.w_cible.setTextFormat(Qt.PlainText)
            self.w_cible.setWordWrap(True)
            rang.addWidget(self.w_cible, 1)
            dehors.addLayout(rang)
            fiche = QFormLayout()
            self.w_machine = Combo()
            self.w_machine.setEditable(True)
            self.w_machine.setToolTip(
                'Le chemin sous lequel la machine voit ce dossier. Le poste '
                'client écrit sur \\\\poste\\TauDrive, la machine lit '
                'C:\\TauDrive.')
            self.w_machine.currentTextChanged.connect(self._montre)
            fiche.addRow('Vu par la machine', self.w_machine)
            dehors.addLayout(fiche)
            self.w_note = QLabel('')
            self.w_note.setWordWrap(True)
            dehors.addWidget(self.w_note)
            self.w_table = QTableWidget(0, 3)
            self.w_table.setHorizontalHeaderLabels(
                ['Job', 'État', 'Désigne aujourd\'hui'])
            self.w_table.setEditTriggers(QTableWidget.NoEditTriggers)
            self.w_table.verticalHeader().hide()
            tete = self.w_table.horizontalHeader()
            tete.setSectionResizeMode(0, QHeaderView.ResizeToContents)
            tete.setSectionResizeMode(1, QHeaderView.ResizeToContents)
            tete.setStretchLastSection(True)
            dehors.addWidget(self.w_table, 1)
            boutons = QDialogButtonBox(QDialogButtonBox.Close)
            self.b_reparer = boutons.addButton(
                'Réparer', QDialogButtonBox.ActionRole)
            self.b_reparer.clicked.connect(self._repare)
            boutons.rejected.connect(self.reject)
            dehors.addWidget(boutons)
            self._sur, self._propose = False, ''
            self._montre()

        def _un_job(self) -> None:
            chemin, _ = QFileDialog.getOpenFileName(
                self, 'Job à réparer', depart,
                'Job de la machine (*.CLJOB);;Tous (*)')
            if chemin:
                self.choisir(chemin)

        def _un_dossier(self) -> None:
            chemin = QFileDialog.getExistingDirectory(
                self, 'Dossier des jobs à réparer', depart)
            if chemin:
                self.choisir(chemin)

        def choisir(self, cible) -> None:
            cible = pathlib.Path(cible)
            base = cible.parent if cible.is_file() else cible
            trouves = chercher(cible)
            self.jobs = [lire(c, base) for c in trouves]
            self.w_cible.setText(
                str(cible) if trouves else f'{cible} — aucun CLJOB ici')
            if len(trouves) >= JOBS_MAX:
                self.w_cible.setText(
                    f'{cible} — les {JOBS_MAX} premiers jobs seulement')
            chemins, self._sur = vue(str(base))
            self.w_machine.blockSignals(True)
            self.w_machine.clear()
            self.w_machine.addItems(chemins)
            self.w_machine.setCurrentText(chemins[0] if chemins else '')
            self.w_machine.blockSignals(False)
            self._propose = chemins[0] if chemins else ''
            self._montre()

        def racine(self) -> str:
            return session.clean_folder(
                self.w_machine.currentText()).replace('/', '\\').rstrip('\\')

        def _montre(self, *_) -> None:
            racine = self.racine()
            bon = iso.machine_path_valid(racine)
            self.w_table.setRowCount(len(self.jobs))
            n = 0
            for i, job in enumerate(self.jobs):
                etat = job.etat(racine)
                n += etat == CORRIGER
                ecrit = job.fichiers[0][0] if job.fichiers else ''
                for j, texte in enumerate((
                        str(job.chemin.relative_to(job.base)),
                        job.phrase(racine), ecrit)):
                    item = QTableWidgetItem(texte)
                    item.setToolTip(texte)
                    self.w_table.setItem(i, j, item)
            self.b_reparer.setEnabled(bool(bon and n))
            self.b_reparer.setText(f'Réparer ({n})' if n > 1 else 'Réparer')
            if not self.jobs:
                note = ''
            elif not bon:
                note = ('Un chemin complet, vu depuis la machine : C:\\… ou '
                        '\\\\poste\\partage\\…')
            elif not self._sur and racine == self._propose:
                note = ('À vérifier : TauDrive ne sait pas sous quel chemin '
                        'la machine voit ce dossier.')
            else:
                note = ''
            self.w_note.setText(note)
            self.w_note.setStyleSheet(f'color:{theme.current().warn};')

        def _repare(self) -> None:
            racine, faits, rates = self.racine(), 0, []
            for job in self.jobs:
                if job.etat(racine) != CORRIGER:
                    continue
                try:
                    reparer(job, racine)
                    faits += 1
                except (OSError, ValueError) as exc:
                    rates.append(f'{job.chemin.name} : {exc}')
            self._montre()
            self.w_note.setText(
                f'{faits} job(s) réparé(s) ; l\'original est gardé à côté, '
                'en « .avant ».' if not rates else
                f'{faits} job(s) réparé(s), {len(rates)} en échec — '
                + ' ; '.join(rates[:3]))
            self.w_note.setStyleSheet(
                f'color:{theme.current().alarm if rates else theme.current().ok};')

    return RepareDialog()
