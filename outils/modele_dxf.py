"""Refait `rust/noyau/src/modele.dxf` : le DXF R2000 vide d'ezdxf, avec des
repères aux endroits qui changent d'un dessin à l'autre.

    python outils/modele_dxf.py

Un DXF demande des centaines de lignes de tables avant le premier trait.
Plutôt que d'en inventer, l'écrivain Rust reprend celles d'ezdxf (licence
MIT) : ses fichiers sont ceux de TauDrive, à la date et aux identifiants
près. Contrôlé par `outils/comparer_rust.py`.
"""
import io
import pathlib
import re

import ezdxf

SORTIE = pathlib.Path(__file__).resolve().parents[1] / 'rust/noyau/src/modele.dxf'
NOM = 'REPERE_CALQUE'


def main() -> None:
    doc = ezdxf.new('R2000', setup=True)
    doc.header['$INSUNITS'] = 4
    libre = int(str(doc.entitydb.handles), 16)
    doc.layers.add(NOM)
    doc.modelspace().add_lwpolyline([(0, 0), (1, 1)], dxfattribs={'layer': NOM})
    flux = io.StringIO()
    doc.write(flux)
    texte = flux.getvalue().replace('\r\n', '\n')

    # le calque et la polyligne d'essai laissent la place aux vrais
    texte, n = re.subn(r'  0\nLAYER\n  5\n[0-9A-F]+\n(?:(?!  0\n).*\n.*\n)*?  2\n'
                       + NOM + r'\n(?:(?!  0\n).*\n.*\n)*', '@CALQUES@\n', texte)
    assert n == 1, n
    texte, n = re.subn(r'  0\nLWPOLYLINE\n(?:(?!  0\n).*\n.*\n)*?  8\n'
                       + NOM + r'\n(?:(?!  0\n).*\n.*\n)*', '@TRACES@\n',
                       texte)
    assert n == 1, n

    # les identifiants attribués à l'écriture suivent ceux des tracés
    def apres(m):
        h = int(m[2], 16)
        return m[1] + (f'@H{h - libre - 2}@' if h >= libre + 2 else m[2]) + '\n'
    texte = re.sub(r'(\n(?:  5|105|3[2-9]\d|4[89]\d|1005)\n)([0-9A-F]+)\n', apres, texte)

    def valeur(motif, repere, combien):
        nonlocal texte
        texte, n = re.subn(motif, lambda m: m[1] + repere + '\n', texte)
        assert n == combien, (repere, n)
    valeur(r'(\$TD(?:CREATE|UPDATE)\n 40\n).*\n', '@JOUR@',
           len(re.findall(r'\$TD(?:CREATE|UPDATE)\n', texte)))
    valeur(r'(\n  2\n)\{[0-9A-F-]{36}\}\n', '@GUID@',
           len(re.findall(r'\n  2\n\{[0-9A-F-]{36}\}\n', texte)))
    valeur(r'(\n  1\n' + re.escape(ezdxf.__version__) + r' @ )\S+\n', '@DATE@', 2)
    SORTIE.write_bytes(texte.encode('ascii'))
    print(sorted(set(re.findall(r'@\w+@', texte))), len(texte), 'octets',
          'premier identifiant libre', f'{libre:X}')


if __name__ == '__main__':
    main()
