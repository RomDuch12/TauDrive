"""Compare TauConvert en Rust à TauConvert en Python, dessin par dessin.

    python outils/comparer_rust.py DOSSIER... [--vers dxf] [--ext .svg,.pdf]
                                   [--max-mo 6] [--voir 20]

Chaque dessin est converti par les deux programmes, puis les fichiers
produits sont comparés :

* **identique** — octet pour octet, dates et identifiants mis à part ;
* **égal** — mêmes calques, mêmes polylignes, mêmes points à un
  dix-millième de millimètre près (dernières décimales du calcul) ;
* **différent** — le reste, détaillé ;
* **refus** — les deux programmes refusent le fichier.

Les dessins ne sont que lus. Les sorties vont dans un dossier de passage.
"""
import argparse
import concurrent.futures as cf
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import time

RACINE = pathlib.Path(__file__).resolve().parents[1]
EXE = pathlib.Path(os.environ.get('TAUCONVERT_RUST') or
                   RACINE / 'build/rust/release/TauConvert.exe')
MM = 1e-4


def neutre(brut: bytes) -> bytes:
    """Le fichier sans ce qui change à chaque écriture."""
    brut = re.sub(rb'(\$TD(?:CREATE|UPDATE)\r?\n 40\r?\n)[^\r\n]*', rb'\1', brut)
    brut = re.sub(rb'\{[0-9A-F-]{36}\}', b'{}', brut)
    brut = re.sub(rb'(1\.4\.3 @ )[^\r\n]*', rb'\1', brut)
    return re.sub(rb'\d{4}-\d\d-\d\d \d\d:\d\d', b'', brut)


def polylignes(brut: bytes):
    """(calque, fermée, points) de chaque LWPOLYLINE d'un DXF produit."""
    lignes = brut.decode('cp1252').split('\r\n')
    out, courant = [], None
    for c, v in zip(lignes[::2], lignes[1::2]):
        c = c.strip()
        if c == '0':
            courant = [None, None, [], []] if v == 'LWPOLYLINE' else None
            if courant:
                out.append(courant)
        elif courant is not None:
            if c == '8':
                courant[0] = v
            elif c == '70':
                courant[1] = v
            elif c == '10':
                courant[2].append(float(v))
            elif c == '20':
                courant[3].append(float(v))
    return out


def compare(a: bytes, b: bytes, dxf: bool):
    a, b = neutre(a), neutre(b)
    if a == b:
        return 'identique', ''
    if not dxf:
        na, nb = (re.findall(rb'-?\d+\.\d+', x) for x in (a, b))
        reste = [re.sub(rb'-?\d+\.\d+', b'#', x) for x in (a, b)]
        if reste[0] == reste[1] and len(na) == len(nb):
            e = max(abs(float(x) - float(y)) for x, y in zip(na, nb))
            if e <= 3 * MM:
                return 'égal', f'{e:.1e}'
        return 'différent', f'{len(a)} / {len(b)} octets'
    pa, pb = polylignes(a), polylignes(b)
    if len(pa) != len(pb):
        return 'différent', f'{len(pa)} / {len(pb)} polylignes'
    pire = 0.0
    for i, (x, y) in enumerate(zip(pa, pb)):
        if x[:2] != y[:2]:
            return 'différent', f'polyligne {i} : {x[:2]} / {y[:2]}'
        if len(x[2]) != len(y[2]):
            return 'différent', (f'polyligne {i} ({x[0]}) : {len(x[2])} / '
                                 f'{len(y[2])} points')
        y = tourne(x, y)
        for k in (2, 3):
            pire = max(pire, max(map(abs, map(float.__sub__, x[k], y[k])),
                                 default=0.0))
    return ('égal' if pire <= MM else 'différent'), f'écart {pire:.1e} mm'


def tourne(x, y):
    """`y` commencé au même point que `x`, si c'est un contour fermé : une
    lettre dont le premier point est hors courbe n'a pas de départ
    convenu."""
    n = len(x[2])
    if not x[1] or n != len(y[2]) or n < 3:
        return y
    k = min(range(n), key=lambda i: (abs(y[2][i] - x[2][0])
                                     + abs(y[3][i] - x[3][0])))
    return [y[0], y[1], y[2][k:] + y[2][:k], y[3][k:] + y[3][:k]]


def python(source: str, genre: str, dossier: str):
    sys.path.insert(0, str(RACINE / 'src'))
    from engrave import convert
    t = time.perf_counter()
    try:
        return str(convert.convert(source, genre, dossier=dossier)), \
            time.perf_counter() - t
    except (AttributeError, TypeError, NameError):
        raise                         # une faute du banc, pas du dessin
    except Exception as exc:                          # noqa: BLE001
        return exc, time.perf_counter() - t


def un(source: str, genre: str):
    with tempfile.TemporaryDirectory(prefix='comparer_rust_') as d:
        dp, dr = pathlib.Path(d, 'p'), pathlib.Path(d, 'r')
        dp.mkdir()
        dr.mkdir()
        py, tp = python(source, genre, str(dp))
        t = time.perf_counter()
        r = subprocess.run([str(EXE), '--convert', source, '--to', genre,
                            '--dossier', str(dr), '--silencieux'],
                           capture_output=True, timeout=300)
        tr = time.perf_counter() - t
        rust = next(dr.iterdir(), None)
        dit = r.stderr.decode('utf-8', 'replace').strip()
        if r.returncode not in (0, 1):
            return source, 'PANNE', dit or f'code {r.returncode}', tp, tr
        if isinstance(py, Exception):
            if rust is None:
                return source, 'refus', str(py).split('\n')[0][:90], tp, tr
            return source, 'rust seul', f'{type(py).__name__} {py}'[:160], tp, tr
        if rust is None:
            return source, 'python seul', dit[:200], tp, tr
        verdict, detail = compare(pathlib.Path(py).read_bytes(),
                                  rust.read_bytes(), genre == 'dxf')
        return source, verdict, detail, tp, tr


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument('dossiers', nargs='+')
    p.add_argument('--vers', default='dxf')
    p.add_argument('--ext', default='.dxf,.svg,.pdf,.ai,.eps,.ps,.cdr')
    p.add_argument('--max-mo', type=float, default=6)
    p.add_argument('--voir', type=int, default=20)
    p.add_argument('--pas', type=int, default=1, help='un dessin sur N')
    p.add_argument('--taches', type=int, default=6)
    a = p.parse_args()
    exts, vus, fichiers = tuple(a.ext.split(',')), set(), []
    for d in a.dossiers:
        for f in ([d] if os.path.isfile(d) else
                  (os.path.join(r, n) for r, ds, ns in os.walk(d)
                   for n in ns)):
            if f.lower().endswith(exts):
                s = os.path.getsize(f)
                cle = (os.path.basename(f).lower(), s)
                if s <= a.max_mo * 1e6 and cle not in vus:
                    vus.add(cle)
                    fichiers.append(f)
    fichiers = fichiers[::a.pas]
    bilan, tp, tr = {}, 0.0, 0.0
    with cf.ProcessPoolExecutor(max(1, a.taches)) as pool:
        for r in pool.map(un, fichiers, [a.vers] * len(fichiers)):
            bilan.setdefault(r[1], []).append(r)
            tp += r[3]
            tr += r[4]
    print(f'{len(fichiers)} dessins vers {a.vers} · Python {tp:.1f} s, '
          f'Rust {tr:.1f} s (lancement compris)')
    for v, rs in sorted(bilan.items(), key=lambda x: -len(x[1])):
        print(f'  {v:12} {len(rs)}')
    for v, rs in bilan.items():
        if v not in ('identique', 'égal', 'refus'):
            for r in rs[:a.voir]:
                print(f'[{v}] {r[0]}\n      {r[2]}')
    return 0 if set(bilan) <= {'identique', 'égal', 'refus'} else 1


if __name__ == '__main__':
    raise SystemExit(main())
