"""Compare le moteur Rust au calcul Python, au bit près.

    python outils/comparer_moteur.py [FICHIER ou DOSSIER …] [--secondes 60]

Trois épreuves :

1. des contours tirés au hasard, par fonction de `geometry` ;
2. les textes de toutes les polices du poste (règle non nulle) ;
3. les dessins donnés — `.taudrive`, DXF, SVG, PDF… — gravés avec
   plusieurs process : les fichiers ISO doivent être identiques à l'octet.

Rend 1 à la première différence. `cargo build --release` d'abord.
"""
from __future__ import annotations

import argparse
import dataclasses
import pathlib
import random
import struct
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'src'))

from engrave import (dxfimport, geometry as G, iso, moteur,   # noqa: E402
                     ordering, serialize, textvec, toolpath)
from engrave.model import Document, Recipe                    # noqa: E402

RUST = moteur._DLL
TEMPS = {'Rust': 0.0, 'Python': 0.0}


def avec(dll, f, *args):
    """`f(*args)` avec ce moteur, et sans rien de gardé de l'autre."""
    moteur._DLL = dll
    toolpath.clear_cache()
    textvec._GLYPHES.clear()
    textvec._GLYPHES_POINTS[0] = 0
    t = time.perf_counter()
    try:
        return f(*args)
    finally:
        TEMPS['Python' if dll is None else 'Rust'] += time.perf_counter() - t
        moteur._DLL = RUST


def bits(polys) -> list:
    """Au bit près : `==` ne distingue pas 0 de -0."""
    return [struct.pack(f'{2 * len(p)}d', *(v for q in p for v in q))
            for p in polys]


def contours_au_hasard(r: random.Random) -> list:
    cote = r.choice((1.0, 10.0, 100.0))
    grille = r.choice((None, 0.05, 0.1, 1.0))

    def v():
        x = r.uniform(-cote, cote)
        return x if grille is None else round(x / grille) * grille
    sortie = []
    for _ in range(r.randint(1, 6)):
        genre = r.random()
        if genre < 0.4:
            c = [(v(), v()) for _ in range(r.randint(1, 12))]
        elif genre < 0.7:
            c = G.rect_contour(abs(v()) + 0.1, abs(v()) + 0.1, v(), v())
        else:
            c = G.circle_contour(abs(v()) + 0.1, v(), v())
        if r.random() < 0.5:
            c = c + [c[0]]
        sortie.append(c)
    return sortie


def traces_au_hasard(r, contours, fragments) -> list:
    """De quoi ordonner : des contours et leurs morceaux, un peuplement
    serré avec un égaré au loin, une grille où tout est à égale distance,
    des rayons d'un même centre."""
    genre = r.randrange(4)
    if genre == 0:
        return contours + fragments
    n = r.choice((3, 30, 300, 900))
    if genre == 1:
        t = [[(r.uniform(0, 5), r.uniform(0, 5)), (r.uniform(0, 5), 1.0)]
             for _ in range(n)]
        return t + [[(5000.0, 0.0), (5001.0, 0.0)]]
    if genre == 2:
        t = [[(i % 30, i // 30), (i % 30 + 1, i // 30)] for i in range(n)]
        r.shuffle(t)
        return t
    return [[(1.0, 1.0), (r.randint(-9, 9), r.randint(-9, 9))]
            for _ in range(n)]


def hasard(fin: float, graine: int) -> int:
    r, essais = random.Random(graine), 0
    while time.perf_counter() < fin:
        c = contours_au_hasard(r)
        pas = r.choice((0.05, 0.1, 0.37, 1.0))
        pas = max(pas, max(abs(v) for p in c for q in p for v in q) / 400)
        angle = r.choice((0.0, 45.0, 90.0, 30.0, r.uniform(-360, 360)))
        fragments = [c0[i:i + 3] for c0 in c for i in range(0, len(c0), 2)]
        r.shuffle(fragments)
        for nom, f, args in (
                ('hatch', G.hatch, (c, pas, angle)),
                ('hatch_linked', G.hatch_linked, (c, pas, angle)),
                ('nonzero_contours', G.nonzero_contours, (c,)),
                ('chain_open', G.chain_open, (fragments,)),
                ('offset_contours', toolpath.offset_contours,
                 (c, r.choice((-1, 1)) * r.choice((0.01, 0.07, 0.3, 2.0)),
                  frozenset(i for i in range(len(c))
                            if r.random() < 0.2))),
                ('thicken', toolpath.thicken,
                 (c, pas * r.choice((1, 2, 4, 7)), pas,
                  r.choice(('both', 'both', 'inside', 'outside')))),
                ('ordre', ordering.ordre_optimal,
                 (traces_au_hasard(r, c, fragments),
                  r.choice(((0.0, 0.0), (-300.0, 7.0), (1.0, 1.0))),
                  r.choice((0.0, 0.001, 0.02, 0.1)))),
                ('mesures', toolpath._mesures, (c + fragments,)),
                ('normalise', toolpath.normalise,
                 (c[:1], c[1:] + fragments, pas * r.choice((0.3, 1, 5))))):
            if nom in ('ordre', 'mesures'):
                a, b = avec(RUST, f, *args), avec(None, f, *args)
            else:
                a, b = bits(avec(RUST, f, *args)), bits(avec(None, f, *args))
            if a != b:
                print(f'DIFFÉRENT : {nom}{args!r}'[:2000])
                raise SystemExit(1)
        essais += 1
    return essais


def polices() -> tuple[int, int]:
    faites = differentes = 0
    for famille, chemin in textvec.available_fonts():
        def rendu(chemin=chemin):
            return textvec.outline('Ébauche & 0123 gjßŒ', 10.0, chemin)
        try:
            a = avec(None, rendu)
        except Exception as exc:                        # noqa: BLE001
            print(f'police illisible : {famille} — {type(exc).__name__}')
            continue
        faites += 1
        if bits(avec(RUST, rendu)) != bits(a):
            differentes += 1
            print('DIFFÉRENTE :', famille)
    return faites, differentes


BASE = Recipe('Essai', 100.0, 80.0, 100, 50000.0, tool_number=7)
PROCESS = {
    'contour': BASE,
    'hachures': dataclasses.replace(BASE, hatch_mm=0.05),
    'croisées à 30°': dataclasses.replace(BASE, hatch_mm=0.08,
                                          hatch_angle_deg=30.0,
                                          hatch_cross=True),
    'enchaînées': dataclasses.replace(BASE, hatch_mm=0.05, link_paths=True),
    'enchaînées, 3 passes, retrait': dataclasses.replace(
        BASE, hatch_mm=0.1, link_paths=True, passes=3,
        hatch_angle_step_deg=37.0, hatch_inset_mm=0.02),
}
#: process → épaisseur de trait, pas, côté
TRAITS = {'trait de 0,3': (0.3, 0.05, 'both'),
          'trait de 0,2 dedans': (0.2, 0.05, 'inside')}
PROCESS |= dict.fromkeys(TRAITS, BASE)


class TropLourd(Exception):
    pass


def dessin(chemin: pathlib.Path, plafond: int) -> tuple[int, int]:
    """Les ISO d'un dessin par les deux moteurs : (comparés, différents)."""
    if chemin.suffix == '.taudrive':
        documents = [('tel quel', serialize.loads(
            chemin.read_text(encoding='utf-8')))]
    else:
        formes, _ = dxfimport.any_to_shapes(str(chemin), recipe=BASE)
        if sum(len(p) for f in formes
               for p in getattr(f, 'polylines', ())) > plafond:
            raise TropLourd
        b = G.bounds([p for f in formes
                      for p in getattr(f, 'polylines', ())])
        # un plan de maison hachuré au vingtième n'apprend rien de plus
        geant = b is not None and max(b[2] - b[0], b[3] - b[1]) > 1000.0
        documents = []
        for nom, process in PROCESS.items():
            if geant and (process.hatch_mm or nom in TRAITS):
                continue
            d = Document(name='essai')
            for f in formes:
                trait = {}
                if nom in TRAITS:
                    trait = dict(zip(('line_width_mm', 'line_step_mm',
                                      'line_side'), TRAITS[nom]))
                d.add(dataclasses.replace(f, recipe=process, **trait))
            documents.append((nom, d))
    differents = 0
    for nom, d in documents:
        def grave(d=d, optimise=nom in ('contour', 'hachures')):
            return [iso.render_iso(p)
                    for p in toolpath.build_passes(d, optimize=optimise)]
        if avec(RUST, grave) != avec(None, grave):
            differents += 1
            print(f'DIFFÉRENT : {chemin.name} — {nom}')
    return len(documents), differents


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('chemins', nargs='*', type=pathlib.Path)
    ap.add_argument('--secondes', type=float, default=20.0,
                    help='durée de l\'épreuve au hasard')
    ap.add_argument('--graine', type=int, default=20261229,
                    help='d\'une autre graine, d\'autres tirages')
    ap.add_argument('--sans-polices', action='store_true')
    ap.add_argument('--part', default='0/1',
                    help='i/n : un dessin sur n, à partir du i-ème')
    ap.add_argument('--max-ko', type=int, default=3000)
    ap.add_argument('--ext', default='.taudrive,.dxf,.svg,.pdf,.eps,.ai')
    ap.add_argument('--max-points', type=int, default=150_000,
                    help='un dessin plus lourd est laissé, et compté')
    ap.add_argument('--sans-retrait', action='store_true',
                    help='passe le process à retrait, de loin le plus lent')
    ap.add_argument('--noms', action='store_true',
                    help='écrit chaque dessin avant de le traiter')
    ap.add_argument('--limite', type=float, default=60.0,
                    help='durée de l\'épreuve des dessins, pris dans un '
                         'ordre mélangé mais toujours le même')
    a = ap.parse_args()
    if a.sans_retrait:
        for nom in [n for n, p in PROCESS.items() if p.hatch_inset_mm]:
            del PROCESS[nom]
    if RUST is None:
        raise SystemExit(f'moteur : {moteur.etat()}')
    mal = 0
    if a.secondes > 0:
        print(hasard(time.perf_counter() + a.secondes, a.graine),
              'tirages : identiques au bit')
        if not a.sans_polices:
            n, d = polices()
            print(f'{n} polices, {d} différente(s)')
            mal += d
    fichiers = []
    for c in a.chemins:
        fichiers += sorted(f for f in c.rglob('*') if f.suffix.lower()
                           in a.ext.split(',')) if c.is_dir() else [c]
    random.Random(1).shuffle(fichiers)
    fin = time.perf_counter() + a.limite
    laisses = 0
    i, n = map(int, a.part.split('/'))
    vus, lus, iso_n, refus, longs = set(), 0, 0, 0, []
    for f in fichiers:
        if f.stat().st_size > a.max_ko * 1024:
            continue
        cle = (f.name, f.stat().st_size)
        if cle in vus:
            continue
        vus.add(cle)
        if len(vus) % n != i:
            continue
        if time.perf_counter() > fin:
            laisses += 1
            continue
        t = time.perf_counter()
        if a.noms:
            print(f.name, flush=True)
        try:
            k, d = dessin(f, a.max_points)
        except TropLourd:
            laisses += 1
            continue
        except Exception as exc:                        # noqa: BLE001
            refus += 1
            if type(exc).__name__ not in ('DxfError', 'VectorError',
                                          'ValueError'):
                print(f'refus : {f.name} — {type(exc).__name__} {exc}'[:160])
            continue
        lus += 1
        iso_n += k
        mal += d
        longs.append((time.perf_counter() - t, f.name))
    if fichiers:
        print(f'{lus} dessins, {iso_n} gravures comparées, {refus} illisibles, '
              f'{laisses} laissés (temps ou taille)')
        for duree, nom in sorted(longs, reverse=True)[:2]:
            print(f'  le plus long : {duree:.0f} s, {nom}')
    print(' · '.join(f'{k} {v:.1f} s' for k, v in TEMPS.items()),
          '— DIFFÉRENCES' if mal else '— aucune différence')
    return 1 if mal else 0


if __name__ == '__main__':
    raise SystemExit(main())
