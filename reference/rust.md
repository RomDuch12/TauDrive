# Le noyau Rust

TauDrive passe en Rust par étapes. TauConvert est entièrement en Rust
depuis la v1.274.0. TauDrive reste en Python, et son moteur suit module par
module — chaque étape comparée aux fichiers ISO du Python avant d'être
livrée. La fenêtre viendra en dernier.

| Étape | Version | |
|---|---|---|
| TauConvert | 1.274.0 | conversion, menu, fenêtre |
| Moteur 1 | 1.275.0 | hachures, hachures enchaînées, chaînage des fragments, règle non nulle, corps des ISO |
| Moteur 2 | 1.276.0 | retrait et décalage des contours (`offset_contours`) |
| Moteur 3 | 1.278.0 | élargissement des traits, ordre de gravure |
| Moteur 4 | 1.344.0 | longueur et virages serrés, pour la durée (`toolpath._mesure`) |
| Moteur 5 | à venir | oscillation |

## Ce qu'il y a dans `rust/`

| Dossier | |
|---|---|
| `noyau/` | bibliothèque : lecture (DXF, SVG, PDF, AI, EPS, PS), géométrie, polices, écriture (DXF, AI, SVG, EPS, PDF). Ni fenêtre, ni machine, ni laser |
| `moteur/` | `tau_moteur.dll`, que TauDrive appelle par `src/engrave/moteur.py` ; l'écriture ISO y est |
| `tauconvert/` | l'exécutable : ligne de commande, clic droit, fenêtre, autotest |

Chaque module du noyau porte un module Python ; son en-tête dit lequel.

## Construire

```bash
cd rust
cargo test --release
cargo build --release          # build/rust/release/TauConvert.exe
```

Rust 1.101, chaîne `x86_64-pc-windows-msvc`, fixée par
`rust/rust-toolchain.toml` quel que soit le réglage du poste. Elle demande
les outils de construction C++ de Visual Studio. C'est la seule chaîne du
poste, commune aux autres projets Rust ; jusqu'à la v1.276.0, celui-ci
employait la GNU.

* L'exécution C est mise dans le programme (`crt-static`) : rien à
  installer sur le poste de l'atelier.
* `tauconvert/build.rs` écrit lui-même l'icône, la version et le manifeste
  dans un objet que l'éditeur de liens prend tel quel.

Le numéro de version est lu dans `src/engrave/__init__.py`, comme partout.

## Le moteur de TauDrive

`engrave/moteur.py` charge la DLL et lui passe les polylignes à plat.
`geometry.py` et `iso.py` l'essaient d'abord ; si elle manque, ou si elle
refuse un cas (coordonnée illisible, remplissage démesuré, erreur interne),
le Python fait le calcul lui-même. `TAUDRIVE_MOTEUR=python` l'écarte.

Le résultat est le même **au bit près**. Trois précautions y tiennent :

* les sinus et cosinus sont calculés par Python et transmis : le sinus de
  Rust diffère du sien au dernier bit dans 3 % des cas ;
* `geom::hypot` refait l'algorithme de `math.hypot` ;
* l'ISO s'écrit avec l'arrondi exact de `%.6f`.

L'en-tête ISO, l'outil et la source laser restent écrits par le Python. Le
moteur ne connaît ni la machine, ni le laser.

```bash
python outils/comparer_moteur.py DOSSIER --ext .dxf
```

Le banc tire des contours au hasard, écrit une ligne avec chaque police du
poste, puis grave chaque dessin avec les deux moteurs. Pour la
v1.276.0 : 1 323 tirages, 364 polices, et 1 541 gravures de 309 dessins DXF,
SVG, AI et EPS, toutes identiques.

Pour la v1.278.0, l'élargissement des traits a été comparé sur 762 tirages et
1 561 gravures, l'ordre de gravure sur 806 tirages et 1 869 gravures de 267
dessins : aucune différence. Les plus gros dessins sont laissés de côté, faute
de temps côté Python.

L'ordre de gravure se compte en évaluations, jamais en secondes : c'est ce qui
permet de le comparer. Une racine carrée rapide écarte les candidats
lointains ; près du seuil, c'est `geom::hypot` qui tranche.

Le décalage des contours cherche ses voisins dans un arbre de boîtes, là où
le Python range des cases et appelle shapely. La question posée et le calcul
de distance sont les mêmes, donc la réponse aussi.

## Le modèle DXF

`noyau/src/modele.dxf` est le DXF R2000 vide d'ezdxf, avec des repères aux
endroits qui changent. `python outils/modele_dxf.py` le refait. C'est ce qui
rend les fichiers identiques à ceux de TauDrive.

## Comparer au Python

```bash
python outils/comparer_rust.py DOSSIER --vers dxf
```

Le banc convertit chaque dessin avec les deux programmes. *Identique* veut
dire octet pour octet, dates et identifiants mis à part ; *égal*, mêmes
polylignes et mêmes points à 0,0001 mm près.

Relevé pour la v1.274.0, vers DXF :

| Entrée | Dessins | Identiques | Égaux | Refusés par les deux | Différents |
|---|---|---|---|---|---|
| DXF | 121 | 18 | 97 | 1 | 5 |
| SVG | 1453 | 1074 | 364 | 15 | 0 |
| PDF | 209 | 192 | 6 | 9 | 2 |
| AI, EPS | 12 | 10 | 0 | 2 | 0 |

Vers AI, SVG, EPS et PDF, sur un échantillon de 64 dessins : 62 identiques,
2 refusés par les deux. Aucun fichier `.cdr` n'était disponible : cette
entrée n'a pas été comparée.

### Les écarts qui restent

Les sept fichiers différents viennent de quatre défauts du Python, que le
Rust n'a pas repris. Les trois premiers sont corrigés dans TauDrive depuis
la v1.275.0 (EX-283) :

1. **DXF sans unité** (3 fichiers). Le Python les lisait en **mètres** : la
   bibliothèque ezdxf répond 6 quand `$INSUNITS` manque. Le dessin sortait
   mille fois trop grand.
2. **Caractère écrit par son code** (1 fichier). La cote `90\U+00B0`
   sortait telle quelle, au lieu de « 90° ».
3. **Texte DXF sans style** (le même fichier). Le Python cherchait une police
   nommée « Standard », et en trouvait parfois une. C'est le style
   *Standard* du dessin qui vaut.
4. **Espaces** (3 fichiers). Dans certaines polices, l'espace porte un
   contour réduit à un point : le Python en fait un tracé de longueur
   nulle. Le Rust l'écarte.

Il reste une différence, sans conséquence sur la gravure : la note d'un
**repère multiple** (MULTILEADER). TauDrive relit l'image que le logiciel de
dessin en a gardée, TauConvert sa définition ; sur le seul dessin concerné,
le texte de l'annotation est décalé de 0,28 mm.

Dans quelques polices, une lettre commence son contour un point plus loin.
Le dessin est le même.

### Défauts communs, repris tels quels

Les corriger change ce qui est gravé : ils attendent une décision.

* une police se choisit au début du nom : « Century Gothic » prend
  Century, « Arial Bold » prend Arial.
