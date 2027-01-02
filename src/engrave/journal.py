"""Journal des exports / Export journal.

Un même travail est rarement exporté une seule fois. On corrige une
puissance, on ajoute une passe, on relance — et trois plaques plus tard,
personne ne sait plus **laquelle a été gravée avec quoi**.

Le journal répond à cette question. À chaque export d'un travail déjà
exporté, il écrit dans le dossier de destination, à côté des dossiers
horodatés :

    <travail>-journal.txt

Une entrée par export : l'horodatage, le dossier produit, les recettes
employées avec leurs paramètres, et surtout **ce qui a changé depuis
l'export précédent**. C'est ce dernier point qui compte : relire deux
listes de vingt paramètres pour trouver la puissance qui a bougé, personne
ne le fait.

Le fichier est en texte simple, **ASCII**, comme tout ce qui va sur le
partage machine : il se lit depuis n'importe quel poste, sans TauDrive.
"""
from __future__ import annotations

import datetime as dt
import pathlib
import re
import time

from .iso import ascii_only, sanitize
from .model import SPEED_TO_DISPLAY, SPEED_UNIT, Document

#: Nom du fichier, dérivé du travail.
SUFFIX = '-journal.txt'

#: Paramètres suivis, avec leur libellé et leur mise en forme.
TRACKED: tuple[tuple[str, str, str], ...] = (
    ('tool_number', 'outil', 'T{}'),
    ('power_percent', 'puissance', '{:g} %'),
    ('frequency_khz', 'frequence', '{:g} kHz'),
    ('pulse_width_ns', 'impulsion', '{:g} ns'),
    ('speed_mm_min', 'vitesse', '{}'),
    ('passes', 'passes', '{:g}'),
    ('hatch_mm', 'hachure', '{:g} mm'),
    ('hatch_angle_deg', 'angle hachure', '{:g} deg'),
    ('hatch_outline', 'contour', '{}'),
    ('hatch_angle_step_deg', 'rotation/passe', '{:g} deg'),
    ('hatch_cross', 'hachure croisee', '{}'),
    ('hatch_inset_mm', 'retrait hachure', '{:g} mm'),
    ('fill_style', 'remplissage', '{}'),
    ('link_paths', 'traces enchaines', '{}'),
    ('wobble', 'oscillation', '{}'),
    ('wobble_amp_mm', 'amplitude', '{:g} mm'),
    ('wobble_pitch_mm', 'pas oscillation', '{:g} mm'),
    ('depth_mode', 'mode profondeur', '{}'),
    ('depth_step_mm', 'profondeur/passe', '{:g} mm'),
    ('depth_total_mm', 'profondeur totale', '{:g} mm'),
)


#: Réglages tus dans la liste quand ils ne font rien : la ligne d'une
#: process simple reste courte. Un changement, lui, est toujours écrit.
NEUTRES = {'hatch_angle_step_deg': 0, 'hatch_cross': False,
           'hatch_inset_mm': 0, 'fill_style': 'hatch', 'link_paths': False,
           'wobble': 'none', 'wobble_amp_mm': 0, 'wobble_pitch_mm': 0}

_MOTS = {'hatch': 'hachures', 'rings': 'anneaux', 'none': 'aucune',
         'circle': 'cercle', 'eight': 'huit'}


def path_for(base: str | pathlib.Path, job: str) -> pathlib.Path:
    """Fichier de journal d'un travail, dans le dossier d'export."""
    return pathlib.Path(base) / f'{sanitize(job)}{SUFFIX}'


def _format(field: str, value, gabarit: str) -> str:
    if field == 'speed_mm_min':
        try:
            return f'{float(value) * SPEED_TO_DISPLAY:g} {SPEED_UNIT}'
        except (TypeError, ValueError):
            return str(value)
    if field == 'hatch_outline':
        return 'grave' if value else 'non grave'
    if field in ('hatch_cross', 'link_paths'):
        return 'oui' if value else 'non'
    if field in ('fill_style', 'wobble'):
        return _MOTS.get(value, str(value))
    try:
        return gabarit.format(value)
    except (TypeError, ValueError):
        return str(value)


def snapshot(document: Document, *, optimize: bool = False,
             group_by_recipe: bool = False) -> dict:
    """État des paramètres d'un travail, comparable d'un export à l'autre.

    Les recettes sont indexées **par nom** : c'est ce que l'opérateur lit,
    et deux recettes de même nom aux paramètres différents n'ont pas de
    sens — le gestionnaire les refuse déjà.
    """
    recettes: dict[str, dict] = {}
    for shape in document.shapes:
        if not shape.visible:
            continue
        r = shape.recipe
        recettes.setdefault(r.name, {champ: getattr(r, champ, None)
                                     for champ, _, _ in TRACKED})
    return {
        'formes': len(document.shapes),
        'masquees': sum(1 for s in document.shapes if not s.visible),
        'optimiser': bool(optimize),
        'grouper': bool(group_by_recipe),
        # absente quand c'est la stratégie d'origine : le premier export
        # d'un travail d'avant n'annonce pas un changement qui n'en est pas
        **({'strategie': 'ligne par ligne'}
           if document.strategy == 'rows' else {}),
        'recipes': recettes,
        # absente quand rien ne grave de numéro
        **({'serie': serie} if (serie := numeros(document)) else {}),
    }


# --- numéros de série -----------------------------------------------------

_LIGNE_SERIE = re.compile(
    r'^  numeros  : (-?\d+) -> -?\d+, pas (-?\d+), (\d+) piece')
_LIGNE_DATE = re.compile(r'^Export n\d+   (\d{4}-\d\d-\d\d \d\d:\d\d)')


def numeros(document: Document) -> tuple[int, int, int] | None:
    """(premier, pas, pièces) si un numéro de série est gravé, sinon None."""
    from .model import Text
    from .variables import FIELD
    for s in document.shapes:
        texte = getattr(s, 'text' if isinstance(s, Text) else 'data', '')
        if (s.visible and isinstance(texte, str)
                and any(m.group(1) == 'n' for m in FIELD.finditer(texte))):
            return (int(document.serial_start), int(document.serial_step),
                    max(1, int(document.copies)))
    return None


def _suite(premier: int, pas: int, pieces: int) -> set[int]:
    return {premier + i * pas for i in range(pieces)}


def deja_sortis(base: str | pathlib.Path, document: Document
                ) -> tuple[list[int], str, int] | None:
    """Les numéros de ce travail déjà exportés dans `base`.

    Rend (numéros communs, date du dernier export qui en porte, premier
    numéro libre ensuite), ou None. Le journal fait foi : il survit à la
    fermeture de TauDrive, et se partage entre postes.

    Lève `OSError` s'il existe et ne se lit pas : « rien n'est sorti » et
    « on n'en sait rien » ne sont pas la même réponse.
    """
    serie = numeros(document)
    if serie is None:
        return None
    try:
        texte = _patiemment(lambda: path_for(base, document.name).read_text(
            encoding='ascii', errors='replace'))
    except (FileNotFoundError, NotADirectoryError):
        return None
    voulus, communs, tous = _suite(*serie), set(), set()
    quand = date = ''
    for ligne in texte.splitlines():
        if m := _LIGNE_DATE.match(ligne):
            date = m.group(1)
        elif m := _LIGNE_SERIE.match(ligne):
            # borné : un journal retouché à la main ne doit rien figer
            sortis = _suite(int(m.group(1)), int(m.group(2)),
                            min(int(m.group(3)), 9999))
            tous |= sortis
            if voulus & sortis:
                communs |= voulus & sortis
                quand = date
    if not communs:
        return None
    pas = serie[1]
    libre = min(tous) + pas if pas < 0 else max(tous) + (pas or 1)
    return sorted(communs), quand, libre


def differences(avant: dict, apres: dict) -> list[str]:
    """Ce qui a changé entre deux états, en clair."""
    if not avant:
        return []
    out: list[str] = []
    for cle, libelle in (('formes', 'formes'), ('masquees', 'masquees'),
                         ('optimiser', 'optimiser le parcours'),
                         ('grouper', 'grouper par process')):
        if avant.get(cle) != apres.get(cle):
            out.append(f'{libelle} : {avant.get(cle)} -> {apres.get(cle)}')
    if avant.get('strategie') != apres.get('strategie'):
        out.append('strategie : '
                   f'{avant.get("strategie") or "forme par forme"} -> '
                   f'{apres.get("strategie") or "forme par forme"}')

    anciennes = avant.get('recipes', avant.get('process', {}))
    nouvelles = apres.get('recipes', apres.get('process', {}))
    for nom in sorted(set(nouvelles) - set(anciennes)):
        out.append(f'process ajoutee : {nom}')
    for nom in sorted(set(anciennes) - set(nouvelles)):
        out.append(f'process retiree : {nom}')
    for nom in sorted(set(anciennes) & set(nouvelles)):
        a, b = anciennes[nom], nouvelles[nom]
        for champ, libelle, gabarit in TRACKED:
            # un champ que l'ancien état ne suivait pas est inconnu, et
            # non changé
            if champ in a and a[champ] != b.get(champ):
                out.append(f'{nom} - {libelle} : '
                           f'{_format(champ, a.get(champ), gabarit)} -> '
                           f'{_format(champ, b.get(champ), gabarit)}')
    return out


def render(etat: dict, ecarts: list[str], *, rang: int, dossier: str,
           fichiers: int, when: dt.datetime | None = None) -> str:
    """Une entrée de journal, prête à être ajoutée."""
    moment = (when or dt.datetime.now()).strftime('%Y-%m-%d %H:%M:%S')
    lignes = [
        '=' * 72,
        f'Export n{rang}   {moment}',
        f'  dossier  : {dossier}',
        f'  fichiers : {fichiers}',
        f'  formes   : {etat["formes"]}'
        + (f' dont {etat["masquees"]} masquee(s)' if etat['masquees'] else ''),
        f'  parcours : ' + ('optimise' if etat['optimiser'] else 'ordre de creation')
        + (', groupe par process' if etat['grouper'] else ''),
        '  process :',
    ]
    if etat.get('serie'):
        premier, pas, pieces = etat['serie']
        lignes.insert(-1, f'  numeros  : {premier} -> '
                          f'{premier + (pieces - 1) * pas}, pas {pas}, '
                          f'{pieces} piece(s)')
    for nom, valeurs in sorted(etat.get('recipes', {}).items()):
        detail = ', '.join(
            f'{libelle} {_format(champ, valeurs.get(champ), gabarit)}'
            for champ, libelle, gabarit in TRACKED
            if valeurs.get(champ) is not None
            and (champ not in NEUTRES or valeurs[champ] != NEUTRES[champ]))
        lignes.append(f'    - {nom} : {detail}')
    if ecarts:
        lignes.append('  MODIFICATIONS depuis l\'export precedent :')
        lignes.extend(f'    * {e}' for e in ecarts)
    elif rang > 1:
        lignes.append('  aucun parametre modifie depuis l\'export precedent')
    return ascii_only('\n'.join(lignes)) + '\n'


def _patiemment(geste):
    """Refait un geste qu'un autre poste, ou un antivirus, tient fermé un
    instant."""
    for _ in range(4):
        try:
            return geste()
        except PermissionError:
            time.sleep(0.05)
    return geste()


def append(base: str | pathlib.Path, job: str,
           entry: str) -> pathlib.Path | None:
    """Ajoute une entrée au journal du travail. Ne lève jamais ; rend None
    si elle n'a pas pu être écrite.

    Un journal qui ferait échouer un export serait pire que pas de
    journal : les fichiers sont déjà écrits quand on en arrive ici. Mais
    c'est lui qui retient les numéros sortis : l'appelant doit le dire.
    """
    cible = path_for(base, job)

    def ouvrir():
        return cible.open('a', encoding='ascii', errors='replace')
    try:
        with _patiemment(ouvrir) as f:
            f.write(entry)
    except OSError as exc:
        from .avale import avale
        avale('journal des exports non écrit', exc)
        return None
    return cible
