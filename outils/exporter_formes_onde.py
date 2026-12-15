"""Écrit la table des formes d'onde de la source laser pour un autre logiciel.

    python outils/exporter_formes_onde.py DOSSIER

Pose deux fichiers dans DOSSIER, et n'en remplace aucun :

- `JPT_M7_30W_formes-onde.json` — les seize formes d'onde du manuel
  (durée d'impulsion, fréquence de coupure, maximum, énergie par tir) ;
- `JPT_M7_30W_formes-onde.md` — ce que disent ses champs, et le format
  des process échangées (`.process.json`).

La table est celle de `engrave.couples` ; le fichier se relit avec
n'importe quel lecteur JSON, en UTF-8.
"""
from __future__ import annotations

import os
import pathlib
import sys

os.environ.setdefault('QT_QPA_PLATFORM', 'offscreen')
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent
                       / 'src'))

from engrave import couples                        # noqa: E402

NOM = 'JPT_M7_30W_formes-onde'


def notice() -> str:
    """La notice, écrite depuis la table : elle ne peut pas la contredire."""
    lignes = '\n'.join(
        f'| {w.pulse_width_ns} | {w.cutoff_khz:g} | {w.cutoff_20w_khz:g} | '
        f'{w.max_khz():g} | {w.top_khz:g} | '
        f'{float(f"{couples.pulse_energy_uj(w.cutoff_khz, w.pulse_width_ns):.3g}"):g} | '
        f'{w.couple().key()} |'
        for w in couples.WAVEFORMS)
    return f'''# Formes d'onde de la source laser JPT M7 30 W

Fichier : `{NOM}.json` (UTF-8, format `{couples.WAVEFORMS_FORMAT}`, version 1).
Écrit par TauDrive (`outils/exporter_formes_onde.py`).

Source : {couples.MANUAL}.
Les énergies sont calculées (puissance ÷
fréquence de coupure, trois chiffres), elles ne sont pas dans le manuel. Les
durées 4, 6 et 150 ns viennent du manuel seul : elles n'ont pas été relevées
sur une machine.

## À savoir avant de s'en servir

- La fréquence de la table est une **coupure**, donc un plancher : au-dessus,
  la source donne toute la puissance réglée ; au-dessous, la puissance baisse
  comme F ÷ coupure. Ce n'est ni un maximum, ni une valeur imposée.
- À partir de {couples.LONG_PULSE_NS} ns, la source bride la fréquence à {couples.LONG_PULSE_MAX_KHZ:g} kHz.
  `max_khz` en tient compte, `max_manuel_khz` est la valeur brute du manuel.
- La source ne connaît que ces seize durées. Une autre (50, 120 ns) n'est pas
  une forme d'onde.
- Énergie d'un tir, en µJ : `puissance_w × P% ÷ 100 ÷ max(F, coupure_khz) × 1000`.

## La table

| impulsion_ns | coupure_khz (30 W) | coupure_20w_khz | max_khz | max_manuel_khz | energie_uj | couple |
|---|---|---|---|---|---|---|
{lignes}

Les valeurs sont dans la liste `formes_onde` du JSON, une entrée par durée ;
`champs` et `regles` redisent en clair ce que chaque valeur signifie.

## Les process échangées (`*.process.json`)

Le bouton *Exporter…* du gestionnaire de process de TauDrive écrit :

```json
{{
  "ecrit": "2026-12-15 10:30",
  "poste": "NOM-DU-POSTE",
  "programme": "TauDrive",
  "recipes": [
    {{
      "name": "Exemple",
      "power_percent": 100.0,
      "frequency_khz": 80.0,
      "pulse_width_ns": 100,
      "speed_mm_min": 60000.0,
      "passes": 1,
      "hatch_mm": 0.05,
      "tool_number": 1
    }}
  ]
}}
```

- La vitesse est en **mm/min**, la fréquence en kHz, l'impulsion en ns, les
  longueurs en mm, les angles en degrés.
- *Importer…* relit ce fichier, et aussi une liste nue de process, avec ou
  sans marque d'ordre des octets (BOM). Un champ absent prend sa valeur par
  défaut ; un champ inconnu est ignoré.
- Nouveau en 1.272.0 : `hatch_outline`. Il n'est écrit que lorsqu'il vaut
  `false` (remplissage **sans** le contour) ; absent, le contour est gravé.
'''


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__)
        return 2
    dossier = pathlib.Path(argv[0])
    if not dossier.is_dir():
        print(f'dossier introuvable : {dossier}')
        return 1
    cibles = [dossier / f'{NOM}.json', dossier / f'{NOM}.md']
    prises = [c.name for c in cibles if c.exists()]
    if prises:
        print('déjà là, rien n\'est remplacé : ' + ', '.join(prises))
        return 1
    couples.export_waveforms(cibles[0])
    cibles[1].write_text(notice(), encoding='utf-8')
    for c in cibles:
        print(f'écrit : {c}')
    return 0


if __name__ == '__main__':
    for flux in (sys.stdout, sys.stderr):
        flux.reconfigure(encoding='utf-8', errors='replace')
    raise SystemExit(main(sys.argv[1:]))
