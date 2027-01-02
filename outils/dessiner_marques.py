"""Dessine la flèche des listes et la coche des cases, en PNG simple et double.

Une feuille de style Qt ne trace pas de triangle avec des bordures : la
flèche sortait en petit rectangle, et une case cochée en carré plein.

    python outils/dessiner_marques.py
"""
import pathlib

from PIL import Image, ImageDraw

OU = pathlib.Path(__file__).resolve().parents[1] / 'ressources'
GRAIN = 16

#: nom -> (largeur, hauteur, couleur, épaisseur, points), en pixels à 100 %
MARQUES = {
    'fleche_bas': (10, 6, (138, 148, 166), 1.6, [(1.2, 1.2), (5, 4.8), (8.8, 1.2)]),
    'coche_claire': (14, 14, (255, 255, 255), 2.0,
                     [(3, 7.2), (5.9, 10.2), (11, 4.2)]),
    'coche_foncee': (14, 14, (16, 22, 30), 2.0,
                     [(3, 7.2), (5.9, 10.2), (11, 4.2)]),
}

for nom, (l, h, couleur, trait, points) in MARQUES.items():
    for facteur, suffixe in ((1, ''), (2, '@2x')):
        g = GRAIN * facteur
        grand = Image.new('L', (l * g, h * g), 0)
        d = ImageDraw.Draw(grand)
        p = [(x * g, y * g) for x, y in points]
        d.line(p, fill=255, width=round(trait * g), joint='curve')
        r = trait * g / 2
        for x, y in p:
            d.ellipse((x - r, y - r, x + r, y + r), fill=255)
        masque = grand.resize((l * facteur, h * facteur), Image.LANCZOS)
        image = Image.new('RGBA', masque.size, couleur + (0,))
        image.putalpha(masque)
        image.save(OU / f'{nom}{suffixe}.png')
