"""Les bibliothèques du poste : lire sans se tromper, écrire sans perdre.

`recettes.json` et `codes.json` portent des années de mise au point. Un
fichier qui ne se lisait pas — tronqué, verrouillé un instant par un
antivirus, réenregistré par le Bloc-notes avec sa marque d'ordre des
octets — faisait repartir le poste sur les valeurs d'usine **sans un
mot**, et le premier enregistrement les écrivait par-dessus.

Ici, une lecture manquée est retenue et se dit (`etat`), et rien n'est
écrit par-dessus un fichier qu'on n'a pas su lire sans en avoir d'abord
fait une copie à côté.
"""
from __future__ import annotations

import json
import os
import pathlib
import shutil
import time

#: Un antivirus, une synchronisation tiennent un fichier une fraction de
#: seconde : on réessaie avant de le dire illisible.
ESSAIS = 4
PAUSE_S = 0.05

#: Fichiers dont la dernière lecture a échoué, et pourquoi.
_echecs: dict[pathlib.Path, str] = {}


class Illisible(ValueError):
    """Le fichier existe, mais on n'en tire pas une liste."""


def _texte(path: pathlib.Path) -> str:
    for essai in range(ESSAIS):
        try:
            brut = path.read_bytes()
            break
        except OSError:
            if essai == ESSAIS - 1:
                raise
            time.sleep(PAUSE_S)
    try:
        return brut.decode('utf-8-sig')
    except UnicodeDecodeError:
        return brut.decode('cp1252')        # « ANSI » du Bloc-notes


def lire(path: pathlib.Path, cle: str) -> list[dict] | None:
    """Les entrées du fichier — None s'il n'existe pas.

    Lève `Illisible`, et s'en souvient, s'il existe sans se lire.
    """
    if not path.exists():
        _echecs.pop(path, None)
        return None
    try:
        data = json.loads(_texte(path))
        brut = data.get(cle) if isinstance(data, dict) else data
        if not isinstance(brut, list):
            raise ValueError(f'aucune liste « {cle} »')
    except (OSError, ValueError, RecursionError) as exc:
        if path not in _echecs:
            from .avale import avale
            avale(f'{path.name} illisible', exc)
        _echecs[path] = str(exc)
        raise Illisible(f'{path.name} : {exc}') from exc
    _echecs.pop(path, None)
    return [e for e in brut if isinstance(e, dict)]


def remplacer(path, texte: str, encodage: str = 'utf-8',
              erreurs: str = 'strict') -> None:
    """`remplacer_octets` pour du texte, fins de ligne du système."""
    remplacer_octets(path, texte.replace('\n', os.linesep)
                     .encode(encodage, erreurs))


def remplacer_octets(path, octets: bytes) -> None:
    """Écrit un fichier sans jamais laisser l'ancien à moitié écrasé.

    Écrire par-dessus vide d'abord le fichier : disque plein, partage qui
    tombe, et il ne reste ni l'ancien ni le nouveau. Le contenu est donc
    écrit à côté, en entier, puis prend la place. Lève `OSError` ;
    l'ancien est alors intact.
    """
    path = pathlib.Path(path)
    if path.is_symlink():
        path = path.resolve()
    brouillon = path.with_name(path.name + '.tmp')
    try:
        with open(brouillon, 'wb') as fichier:
            fichier.write(octets)
            fichier.flush()
            os.fsync(fichier.fileno())
    except OSError:
        _retire(brouillon)
        raise
    try:
        os.replace(brouillon, path)
    except OSError:
        # ouvert ailleurs, ou un partage qui laisse écrire sans laisser
        # renommer : on écrit dedans, le brouillon servant de secours
        # tant que ce n'est pas fini
        try:
            path.write_bytes(octets)
        except PermissionError:
            _retire(brouillon)          # refusé d'emblée : rien n'a bougé
            raise
    _retire(brouillon)


def _retire(path: pathlib.Path) -> None:
    try:
        path.unlink(missing_ok=True)
    except OSError:
        pass


def ecrire(path: pathlib.Path, cle: str, entrees: list[dict]) -> None:
    """Écrit la liste, d'un bloc. Lève `OSError` si elle n'a pu l'être.

    Un fichier qu'on n'a pas su lire est d'abord copié à côté : ce qu'on
    écrit ne le contient pas.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    if path in _echecs and path.exists():
        shutil.copy2(path, _libre(path))
    remplacer(path, json.dumps({cle: entrees}, indent=2, ensure_ascii=False))
    _echecs.pop(path, None)


def reunir(connues: list, miennes: list, rangees: list, nom,
           renommee) -> tuple[list, list[str]]:
    """Réunit ce que cette fenêtre a changé et ce qu'une autre a rangé.

    `connues` : la bibliothèque telle que cette fenêtre l'a lue ;
    `miennes` : ce qu'elle veut écrire ; `rangees` : le fichier maintenant.
    Écrire `miennes` telles quelles effaçait, sans un mot, le travail
    enregistré entre-temps par une autre fenêtre de TauDrive.

    Une entrée que je n'ai pas touchée suit le fichier. Touchée des deux
    côtés, **les deux restent** : la mienne sous son nom, l'autre sous un
    nom libre que donne `renommee(entrée, noms pris)`. Une entrée retirée
    d'un côté et modifiée de l'autre reste.

    Rend la liste, et ce qui vient de l'autre fenêtre, en clair.
    """
    avant, moi, eux = ({nom(e): e for e in liste}
                       for liste in (connues, miennes, rangees))
    if (len(avant), len(moi), len(eux)) != (len(connues), len(miennes),
                                            len(rangees)):
        return list(miennes), []        # deux fois le même nom : rien à lier
    liste, dits = [], []
    pris = set(moi) | set(eux)
    for e in miennes:
        n = nom(e)
        base, autre = avant.get(n), eux.get(n)
        if e == autre or autre == base:
            liste.append(e)
        elif autre is None:
            if e == base:
                dits.append(f'« {n} » retirée')
            else:
                liste.append(e)
        elif e == base:
            liste.append(autre)
            dits.append(f'« {n} » modifiée')
        else:
            double = renommee(autre, pris)
            pris.add(nom(double))
            liste += [e, double]
            dits.append(f'« {n} » modifiée des deux côtés : l\'autre est '
                        f'gardée sous « {nom(double)} »')
    for e in rangees:
        n = nom(e)
        if n not in moi and e != avant.get(n):
            liste.append(e)
            dits.append(f'« {n} » ' + ('modifiée' if n in avant
                                       else 'ajoutée'))
    return liste, dits


def dire_reunion(parent, titre: str, dits: list[str]) -> None:
    """Dit ce qui vient d'une autre fenêtre — voir `reunir`."""
    if not dits:
        return
    from PySide6.QtWidgets import QMessageBox
    suite = (f'\n… et {len(dits) - 12} autre(s)' if len(dits) > 12 else '')
    QMessageBox.information(
        parent, titre,
        'Enregistré. Une autre fenêtre de TauDrive avait rangé des '
        'changements entre-temps ; ils sont gardés :\n\n'
        + '\n'.join(dits[:12]) + suite)


def _libre(path: pathlib.Path) -> pathlib.Path:
    """`recettes.illisible.json`, ou le premier numéro libre après lui."""
    cible, k = path.with_name(f'{path.stem}.illisible.json'), 2
    while cible.exists():
        cible = path.with_name(f'{path.stem}.illisible-{k}.json')
        k += 1
    return cible


def etat() -> str:
    """Les fichiers qu'on n'a pas su lire — vide s'il n'y en a pas."""
    return '\n\n'.join(
        f'« {p.name} » ne se lit pas ({raison}).\n{p}'
        for p, raison in _echecs.items() if p.exists())
