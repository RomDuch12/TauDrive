"""Écrit la table des noms de glyphes de TauConvert.

    python outils/noms_glyphes.py

`rust/noyau/src/noms_glyphes.txt` vient de la table d'Adobe que porte
fontTools : TauDrive et TauConvert lisent ainsi les mêmes noms.
"""
import pathlib

from fontTools import agl

ENTETE = """\
# Noms de glyphes et leur caractère ; `!` : le nom préféré du caractère.
# Adobe Glyph List, (c) 2002-2019 Adobe (http://www.adobe.com/), licence
# BSD-3-Clause : https://github.com/adobe-type-tools/agl-aglfn
# Écrit par outils/noms_glyphes.py.
"""

lignes = []
for nom, valeur in sorted(agl.LEGACY_AGL2UV.items()):
    valeurs = [valeur] if isinstance(valeur, int) else list(valeur)
    if len(valeurs) == 1:
        prefere = '!' if agl.UV2AGL.get(valeurs[0]) == nom else ''
        lignes.append(f'{nom} {valeurs[0]:X}{prefere}')
cible = (pathlib.Path(__file__).resolve().parents[1]
         / 'rust/noyau/src/noms_glyphes.txt')
cible.write_text(ENTETE + '\n'.join(lignes) + '\n', encoding='utf-8',
                 newline='\n')
print(f'{len(lignes)} noms dans {cible}')
