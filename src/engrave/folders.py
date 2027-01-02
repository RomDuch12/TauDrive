"""Dossiers par défaut / Default folders.

Un atelier range ses fichiers toujours au même endroit. Redemander le
chemin à chaque ouverture, à chaque import ou à chaque export fait perdre
du temps et finit par produire une plaque exportée au mauvais endroit.

Ce dialogue fixe un emplacement par usage. Ce que ce réglage vaut dépend
de l'usage, et la nuance compte :

* pour les usages de **navigation** — ouvrir, enregistrer, importer,
  exporter — c'est un **point de départ**. Une fois qu'on est allé
  quelque part, le sélecteur y revient : c'est la seule chose qu'on
  attende de lui. Le réglage sert au premier usage, et chaque fois que le
  dernier emplacement ne répond plus ;
* pour les usages de **politique** — dossier d'export machine,
  bibliothèque, archives — le réglage **l'emporte** toujours. Ce
  sont des décisions d'atelier, et elles n'ont pas à suivre les allées et
  venues de quelqu'un qui a exporté un DXF sur son bureau.

Laissé vide, un usage part du dernier emplacement employé, puis du
dossier personnel.
"""
from __future__ import annotations

import pathlib

import html

from PySide6.QtWidgets import (QDialog, QDialogButtonBox, QFileDialog,
                               QFormLayout, QHBoxLayout, QLabel,
                               QMessageBox, QPushButton, QVBoxLayout, QWidget)

from . import drawings, session
from .widgets import Combo
from . import theme


class FolderSettings(QDialog):
    """Un champ par usage, avec son bouton de sélection."""

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self.setWindowTitle('Dossiers par défaut')
        self.setMinimumWidth(620)

        layout = QVBoxLayout(self)
        intro = QLabel(
            'Pour ouvrir, enregistrer, importer et exporter, ces dossiers '
            'sont un <b>point de départ</b> :<br>le sélecteur revient '
            'ensuite là où l\'on est allé.<br>'
            'Pour l\'export machine, la bibliothèque et les archives, '
            'le réglage l\'emporte toujours.')
        intro.setWordWrap(True)
        intro.setStyleSheet(theme.css())
        layout.addWidget(intro)

        form = QFormLayout()
        self.fields: dict[str, Combo] = {}
        for kind, label, tip in session.FOLDER_KINDS:
            # liste modifiable garnie des chemins récents : sur un poste
            # d'atelier, le bon dossier a presque toujours déjà servi
            edit = Combo()
            edit.setEditable(True)
            edit.addItem('')
            for folder in session.recent_folders(kind):
                edit.addItem(folder)
            edit.setCurrentText(session.default_folder(kind))
            # la bibliothèque et l'archive ne suivent pas le sélecteur :
            # sans réglage, elles ont leur propre dossier
            propre = {'bibliotheque': drawings.default_user_dir,
                      'archive': session.archive_dir}.get(kind)
            edit.lineEdit().setPlaceholderText(
                '(aucun — dernier emplacement employé)' if propre is None
                or session.default_folder(kind) else f'(aucun — {propre()})')
            edit.setToolTip(tip)
            button = QPushButton('…')
            button.setFixedWidth(30)
            button.clicked.connect(
                lambda _=False, k=kind: self._browse(k))
            row = QHBoxLayout()
            row.setContentsMargins(0, 0, 0, 0)
            row.addWidget(edit, 1)
            row.addWidget(button)
            holder = QWidget()
            holder.setLayout(row)
            form.addRow(label, holder)
            self.fields[kind] = edit
        layout.addLayout(form)

        # --- chemin vu par la machine ---
        machine = QFormLayout()
        self.w_template = Combo()
        self.w_template.setEditable(True)
        for candidate in (session.MACHINE_TEMPLATE,
                          r'C:\inciwin\cl_iso\{job}',
                          r'C:\TauDrive\{year}\{date} {job}'):
            self.w_template.addItem(candidate)
        self.w_template.setCurrentText(session.machine_template())
        self.w_template.setToolTip(
            'Chemin sous lequel le poste machine voit le dossier d\'export.\n'
            'C\'est ce chemin qui figure dans le CLJOB — le seul valable à '
            'l\'exécution.')
        machine.addRow('Chemin vu par la machine', self.w_template)
        fields = ' · '.join(f'{key} {label}'
                            for key, label in session.TEMPLATE_FIELDS)
        hint = QLabel(
            fields + '<br>Le dernier segment nomme le dossier du travail ; '
            'le reste est la façon dont la machine voit le <b>dossier '
            'd\'export par défaut</b>. Exporter ailleurs : le chemin suit '
            '(sous-dossier, partage du même nom, poste machine), ou se '
            'demande une fois — Paramètres ▸ Chemin vu par la machine.')
        hint.setWordWrap(True)
        hint.setStyleSheet(theme.css('text_dim', 11))
        machine.addRow('', hint)
        self.w_preview = QLabel('')
        self.w_preview.setWordWrap(True)
        self.w_preview.setStyleSheet(theme.css('text_dim', 11))
        machine.addRow('', self.w_preview)
        layout.addLayout(machine)
        self.w_template.currentTextChanged.connect(self._preview)
        self.fields['export'].currentTextChanged.connect(self._preview)
        self._export_avant = session.default_folder('export')
        self._modele_avant = session.machine_template()
        self._preview()

        self.w_note = QLabel('')
        self.w_note.setWordWrap(True)
        layout.addWidget(self.w_note)

        buttons = QDialogButtonBox(QDialogButtonBox.Save
                                   | QDialogButtonBox.Cancel)
        buttons.accepted.connect(self._save)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)

    def _preview(self) -> None:
        """Montre le chemin obtenu : un modèle ne se relit pas de tête."""
        from . import iso
        from .model import Document
        rendered = iso.render_template(self.w_template.currentText(),
                                       Document(name='plaque essai'))
        texte = f'Donnerait : <b>{html.escape(rendered)}</b>'
        export = session.clean_folder(self.fields['export'].currentText()) \
            if 'export' in self.fields else ''
        parent = iso.parent_path(rendered)
        if export and parent:
            texte += ('<br>Le dossier d\'export par défaut <b>'
                      f'{html.escape(export)}</b> est donc vu par la machine '
                      f'comme <b>{html.escape(parent)}</b>.')
        self.w_preview.setText(texte)

    def _browse(self, kind: str) -> None:
        current = self.fields[kind].currentText().strip()
        folder = QFileDialog.getExistingDirectory(
            self, 'Choisir un dossier',
            current or session.start_folder(kind))
        if folder:
            self.fields[kind].setCurrentText(folder)

    def _save(self) -> None:
        """Prévient si un chemin n'est pas joignable, sans l'interdire.

        Un dossier par défaut mort ne se voit qu'au moment d'exporter —
        c'est-à-dire au pire moment — d'où l'avertissement. Mais un
        **partage réseau** peut être légitimement hors ligne quand on
        règle l'application : refuser sa saisie obligerait à revenir plus
        tard, ce qui est exactement ce qu'on cherche à éviter. On demande
        donc confirmation au lieu de bloquer.
        """
        # `writable` et non `reachable` : un dossier d'export ou d'archive
        # qui n'existe pas encore sera créé au premier usage. Le signaler
        # comme injoignable posait une question sans objet — voir EX-195.
        saisis = {kind: session.clean_folder(self.fields[kind].currentText())
                  for kind, _, _ in session.FOLDER_KINDS}
        # un chemin relatif se lirait depuis le dossier courant du
        # programme : refusé, il n'a de sens sur aucun poste
        incomplets = [f'{label} — {saisis[kind]}'
                      for kind, label, _ in session.FOLDER_KINDS
                      if saisis[kind]
                      and not session.absolute_folder(saisis[kind])]
        if incomplets:
            QMessageBox.warning(
                self, 'Dossiers par défaut',
                'Chemins incomplets :\n\n' + '\n'.join(incomplets)
                + '\n\nUn chemin commence par une lettre de lecteur '
                  '(D:\\…) ou par \\\\poste\\partage.')
            return
        missing = [f'{label} — {saisis[kind]}'
                   for kind, label, _ in session.FOLDER_KINDS
                   if saisis[kind] and not session.writable(saisis[kind])]
        if missing:
            answer = QMessageBox.question(
                self, 'Dossiers par défaut',
                'Ces dossiers ne sont pas joignables depuis ce poste :\n\n'
                + '\n'.join(missing)
                + '\n\nC\'est normal pour un partage réseau hors ligne, ou '
                  'monté ailleurs.\nEnregistrer quand même ?',
                QMessageBox.Yes | QMessageBox.No, QMessageBox.Yes)
            if answer != QMessageBox.Yes:
                self.w_note.setText(
                    'Corrigez le chemin, ou videz le champ pour revenir au '
                    'dernier emplacement employé.')
                self.w_note.setStyleSheet(theme.css('warn'))
                return
        if not self._confirme_vue_machine(saisis['export']):
            return
        for kind, _, _ in session.FOLDER_KINDS:
            session.set_default_folder(kind, self.fields[kind].currentText())
        session.set_machine_template(self.w_template.currentText())
        self.accept()

    def _confirme_vue_machine(self, export: str) -> bool:
        """Le dossier d'export par défaut change, le modèle non : le CLJOB
        désignerait le nouveau dossier par l'ancien chemin machine.

        Le modèle décrit le dossier **par défaut** (EX-280). Changer l'un
        sans l'autre envoyait la machine lire au mauvais endroit, sans que
        rien ne le dise. On demande donc, sauf si le nouveau dossier se
        déduit sans le modèle — chemin retenu, dossier de la machine,
        partage du même nom. L'ancien dossier garde ce qu'il valait.
        """
        from . import iso
        from .model import Document
        avant = self._export_avant
        if not export or export.casefold() == avant.casefold() \
                or self.w_template.currentText().strip() != \
                self._modele_avant.strip():
            return True
        parent = iso.parent_path(iso.render_template(
            self.w_template.currentText(), Document(name='travail')))
        if not parent:
            return True
        retenus = session.machine_views()
        if not iso.machine_root(export, retenus=retenus, modele=parent)[0]:
            reponse = QMessageBox.question(
                self, 'Chemin vu par la machine',
                f'Le dossier d\'export par défaut devient :\n{export}\n\n'
                'Le programme de la machine (CLJOB) désignera ses fichiers '
                f'sous :\n{parent}\\…\n\n'
                'Est-ce bien sous ce chemin que la machine voit ce dossier ?'
                '\n\nNon : corrigez le « Chemin vu par la machine » '
                'ci-dessous.',
                QMessageBox.Yes | QMessageBox.No, QMessageBox.No)
            if reponse != QMessageBox.Yes:
                self.w_template.setFocus()
                self.w_template.lineEdit().selectAll()
                self.w_note.setText('Le modèle décrit le dossier d\'export '
                                    'par défaut, vu depuis la machine.')
                self.w_note.setStyleSheet(theme.css('warn'))
                return False
        if avant:
            # l'ancien dossier par défaut gardera le chemin qu'il valait
            ancien, source = iso.machine_root(
                avant, retenus=retenus, reference=avant, modele=parent)
            if source == 'défaut':
                session.set_machine_view(avant, ancien)
        return True


class MachinePathDialog(QDialog):
    """Sous quel chemin **la machine** voit un dossier d'export.

    Le CLJOB désigne les `.ISO` par ce chemin-là : ClTerm, sur le poste
    machine, les ouvre où il le dit. Demandé une fois par dossier, quand
    TauDrive ne peut pas le déduire — voir `iso.machine_root` —, et retenu
    pour ce dossier et ses sous-dossiers.

    `edition` : ouvert depuis le menu, pour corriger. Vide, le chemin
    retenu est oublié et TauDrive le déduit de nouveau.
    """

    def __init__(self, parent, dossier: str, propositions: list[str], *,
                 edition: bool = False, job: str = '') -> None:
        super().__init__(parent)
        from . import iso
        self._iso = iso
        self._edition = edition
        self._job = job
        self.setWindowTitle('Chemin vu par la machine')
        self.setMinimumWidth(560)
        dehors = QVBoxLayout(self)
        texte = QLabel(
            'Le programme de la machine (CLJOB) lui dit où lire les '
            'fichiers <b>.ISO</b>.<br>Sous quel chemin <b>la machine</b> '
            'voit-elle ce dossier d\'export ?'
            f'<br><br><b>{html.escape(dossier)}</b>')
        texte.setWordWrap(True)
        dehors.addWidget(texte)
        # liste modifiable : les propositions, le plus probable d'abord
        self.w_chemin = Combo()
        self.w_chemin.setEditable(True)
        for chemin in propositions:
            self.w_chemin.addItem(chemin)
        self.w_chemin.setCurrentText(propositions[0] if propositions else '')
        self.w_chemin.lineEdit().setPlaceholderText(
            r'C:\TauDrive — ou \\poste\partage' if not edition else
            'vide : déduit du modèle, ou demandé au prochain export')
        dehors.addWidget(self.w_chemin)
        self.w_note = QLabel('')
        self.w_note.setWordWrap(True)
        self.w_note.setStyleSheet(theme.css('text_dim', 11))
        dehors.addWidget(self.w_note)
        conseil = QLabel(
            'Exemple : le poste client écrit sur <i>\\\\poste-machine\\'
            'TauDrive</i>, la machine lit <i>C:\\TauDrive</i>. Retenu pour '
            'ce dossier et ses sous-dossiers ; se corrige dans '
            'Paramètres ▸ Chemin vu par la machine.')
        conseil.setWordWrap(True)
        conseil.setStyleSheet(theme.css('text_dim', 11))
        dehors.addWidget(conseil)
        self.boutons = QDialogButtonBox(QDialogButtonBox.Ok
                                        | QDialogButtonBox.Cancel)
        self.boutons.button(QDialogButtonBox.Ok).setText(
            'Enregistrer' if edition else 'Exporter')
        self.boutons.accepted.connect(self.accept)
        self.boutons.rejected.connect(self.reject)
        dehors.addWidget(self.boutons)
        self.w_chemin.currentTextChanged.connect(self._dire)
        self.w_chemin.lineEdit().selectAll()
        self._dire()

    def chemin(self) -> str:
        # sans barre finale : `C:\\` donne `C:`, et le CLJOB `C:\\travail` ;
        # sans les guillemets d'un chemin collé depuis l'explorateur
        return session.clean_folder(self.w_chemin.currentText()).replace(
            '/', '\\').rstrip('\\')

    def _dire(self, *_) -> None:
        chemin = self.chemin()
        signes = self._iso.signes_illisibles(chemin)
        bon = self._iso.machine_path_valid(chemin) and not signes
        self.boutons.button(QDialogButtonBox.Ok).setEnabled(
            bon or (self._edition and not chemin))
        if not chemin:
            self.w_note.setText(
                'Le chemin retenu sera oublié.' if self._edition else
                'Un chemin complet : C:\\… ou \\\\poste\\partage\\…')
        elif signes:
            self.w_note.setText(
                f'Sans accent ni signe particulier ({" ".join(signes)}) : le '
                'programme de la machine ne les porte pas.')
        elif not bon:
            self.w_note.setText(
                'Un chemin complet, vu depuis la machine : C:\\… ou '
                '\\\\poste\\partage\\…')
        else:
            exemple = f'{chemin}\\{self._job}' if self._job else chemin
            self.w_note.setText(
                f'Le CLJOB désignera : <b>{html.escape(exemple)}'
                '\\…_Z0001.ISO</b>')
