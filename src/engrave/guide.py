"""Guide des paramètres laser / Laser parameter guide.

Ce que le bouton **?** du gestionnaire de process ouvre : ce qu'il faut
savoir pour régler une process sur *cette* machine, et non sur une machine
en général.

Trois parties, dans l'ordre où l'on en a besoin :

1. **la physique** — ce que chaque réglage fait au métal ;
2. **ce que la source tient** — les seize formes d'onde, et l'audit des
   recommandations qui circulent ;
3. **remplissage et oscillation** — les deux transformations de
   trajectoire que TauDrive ajoute, et ce qu'elles coûtent ;
4. **formats de fichier** — ce qui s'importe, ce qui s'exporte, et ce
   qu'il faut installer pour le CorelDRAW ;
5. **raccourcis** — les touches, lues sur les actions de la fenêtre, et
   les gestes du plan de travail.

Un plugin peut y ajouter ses pages (`plugins.Api.add_guide`) : un atelier
y met ce qu'il a appris sur sa machine.

Le guide est produit **à partir des données du programme** : la table des
couples, l'audit des recommandations, les constantes d'oscillation. Il ne
peut donc pas dériver de ce que le programme fait réellement — un guide
qui décrirait une autre version serait pire qu'aucun guide.
"""
from __future__ import annotations

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (QApplication, QDialog, QDialogButtonBox,
                               QTabWidget, QTextBrowser, QVBoxLayout)

from . import advice, couples, wobble
from .widgets import fit_to_screen


def _escape(text: str) -> str:
    return (str(text).replace('&', '&amp;').replace('<', '&lt;')
            .replace('>', '&gt;'))


def style() -> str:
    """La feuille de style de l'aide, prise dans le thème courant.

    Une constante ne pouvait pas convenir : l'aide s'ouvre sous le thème
    de l'atelier, et un gris fixe y était mesuré à 3,06 de contraste sur
    les huit thèmes clairs — sous le seuil lisible de 4,5.
    """
    from . import theme
    return """
<style>
 body { line-height: 1.45; }
 h2 { margin-top: 18px; }
 table { border-collapse: collapse; margin: 8px 0; }
 td, th { padding: 3px 12px 3px 0; text-align: left; vertical-align: top; }
 th { border-bottom: 1px solid %(bord)s; }
 .refuse { color: %(alarm)s; }
 .reserve { color: %(warn)s; }
 .tenu { color: %(ok)s; }
 .note { color: %(dim)s; }
 code { font-family: Consolas, monospace; }
</style>
""" % {'bord': theme.hex_of('border'), 'alarm': theme.hex_of('alarm'),
       'warn': theme.hex_of('warn'), 'ok': theme.hex_of('ok'),
       'dim': theme.hex_of('text_dim')}


def physics_html() -> str:
    """Ce que chaque réglage fait au métal."""
    return style() + """
<h2>Les quatre réglages, et ce qu'ils font</h2>

<p>Une source <b>MOPA</b> — celle de cette machine — permet de régler la
durée d'impulsion <b>indépendamment</b> de la fréquence. C'est ce qui la
sépare d'une source Q-switch, et c'est le réglage le plus puissant dont on
dispose pour commander la physique de l'impact.</p>

<table>
<tr><th>Réglage</th><th>Ce qu'il commande</th><th>Ce qu'on obtient</th></tr>
<tr><td><b>Durée d'impulsion</b> τ</td>
    <td>la façon dont l'énergie est délivrée</td>
    <td><b>courte</b> (2 à 13 ns) : forte puissance de crête, peu de
        chaleur transmise — marquage fin, sans bavure ni relief.<br>
        <b>longue</b> (200 à 500 ns) : l'énergie s'accumule — c'est ainsi
        qu'on creuse ou qu'on fait fondre.</td></tr>
<tr><td><b>Fréquence</b> f</td>
    <td>le nombre de tirs par seconde</td>
    <td>à puissance moyenne constante, monter la fréquence <b>divise
        l'énergie de chaque tir</b>. Haute fréquence = surface travaillée
        finement ; basse fréquence = chaque impact creuse.</td></tr>
<tr><td><b>Puissance</b> P</td>
    <td>l'énergie moyenne</td>
    <td>le réglage le plus évident, et le moins fin. On l'ajuste en
        dernier, une fois le couple f-τ choisi.</td></tr>
<tr><td><b>Vitesse</b> v</td>
    <td>l'espacement des impacts</td>
    <td>le faisceau avance de <code>v / f</code> entre deux tirs. C'est le
        <b>pas d'impulsion</b>, et c'est lui qui décide si la gravure est
        continue ou pointillée.</td></tr>
</table>

<h2>Le pas d'impulsion, ce qui lie vitesse et fréquence</h2>

<p>Le spot fait <b>0,03 mm</b> sur la majorité des outils de cette
machine. Si <code>v / f</code> dépasse ce diamètre, les impacts ne se
touchent plus et la gravure devient pointillée.</p>

<p>La règle utilisable :</p>

<p><code>v_max (mm/min) &asymp; 60 &times; f (Hz) &times; &Oslash;spot (mm)
/ k</code></p>

<p><code>k</code> est le recouvrement voulu : <b>2 pour un marquage
propre</b>, 1 à la limite du pointillé. TauDrive calcule ce recouvrement
pour chaque recommandation, et le signale quand il descend sous 2.</p>

<p class="note">C'est ce qu'on retrouve dans un magasin d'outils bien
réglé : à 200 m/min, il faut 120 kHz ou plus ; à 80 m/min, 80 kHz
suffisent — pas de 0,0167 mm, soit un recouvrement de 2×.</p>

<h2>L'énergie d'un tir, ce qui lie puissance et fréquence</h2>

<p>La source délivre une puissance moyenne ; chaque tir en reçoit sa
part : <code>énergie = puissance / f</code>. À 30 W, un tir porte
375 µJ à 80 kHz, et 67 µJ à 450 kHz.</p>

<p>Mais cette part a un maximum. Chaque forme d'onde a une <b>fréquence
de coupure</b> : au-dessus, la source donne toute la puissance demandée ;
au-dessous, elle la baisse pour tenir sa puissance de crête. Descendre
sous la coupure ne creuse donc pas plus — on perd de la puissance, sans
gagner d'énergie par tir. Voir l'onglet <b>La source</b>.</p>
"""


def source_html() -> str:
    """Les formes d'onde, et l'audit des recommandations."""
    lignes = [style(),
              f'<h2>Les {len(couples.WAVEFORMS)} formes d\'onde de la '
              f'source</h2>',
              '<p>Chaque durée d\'impulsion a sa <b>fréquence de '
              'coupure</b>. C\'est un <b>plancher, non un plafond</b> : à la '
              'coupure et au-dessus, la source donne toute la puissance '
              'demandée ; au-dessous, elle la baisse en proportion. À la '
              'coupure, un tir porte le plus d\'énergie : c\'est là qu\'on '
              'creuse. Plus haut, les tirs sont plus nombreux et plus '
              'légers : c\'est là qu\'on marque fin.</p>',
              '<table><tr><th>&tau; (ns)</th><th>coupure (kHz)</th>'
              '<th>f max (kHz)</th><th>énergie par tir</th>'
              '<th>usage typique</th></tr>']
    usages = {
        2: 'marquage couleur, nettoyage de fond',
        4: 'marquage couleur, polissage',
        6: 'noir sur alu anodisé, couleur',
        9: 'noir sur alu anodisé, marquage fin',
        13: 'marquage fin',
        20: 'marquage courant, aplats légers',
        30: 'marquage fin sur acier et inox',
        45: 'relief fin, marquage contrasté',
        60: 'textes fins, codes',
        80: 'satinage, blanchiment',
        100: 'gravure franche, blanc sur alu',
        150: 'gravure de l\'aluminium',
        200: 'gravure profonde',
        250: 'gravure profonde',
        350: 'gravure profonde',
        500: 'gravure profonde',
    }
    for w in couples.WAVEFORMS:
        energie = couples.pulse_energy_uj(w.cutoff_khz, w.pulse_width_ns)
        lignes.append(
            f'<tr><td><b>{w.pulse_width_ns:g}</b></td>'
            f'<td><b>{w.cutoff_khz:g}</b></td><td>{w.max_khz():g}</td>'
            f'<td>{float(f"{energie:.2g}"):g} µJ</td>'
            f'<td class="note">{usages.get(w.pulse_width_ns, "")}</td></tr>')
    lignes.append('</table>')
    lignes.append(
        f'<p class="note">Source : {_escape(couples.MANUAL)}, modèle '
        f'30 W. À partir de {couples.LONG_PULSE_NS} ns, la source bride la '
        f'fréquence à {couples.LONG_PULSE_MAX_KHZ:g} kHz pour se protéger. '
        f'L\'énergie par tir est calculée à pleine puissance.</p>')

    ecarts = couples.magazine_issues()
    if ecarts:
        lignes.append(
            '<h2>Les outils du magasin à regarder de près</h2>'
            '<p>Ceux-là ne donnent pas ce que leurs valeurs annoncent. Ils '
            'ont pu graver, et donner satisfaction — mais autrement que '
            'prévu, et baisser leur fréquence ou monter leur puissance n\'y '
            'fera pas ce qu\'on attend.</p>'
            '<table><tr><th>Outil</th><th>Couple</th>'
            '<th>Ce que fait la source</th></tr>')
        for outil, couple, niveau, phrase in ecarts:
            classe = 'refuse' if niveau == 'alarm' else 'reserve'
            lignes.append(
                f'<tr><td>{_escape(outil)}</td>'
                f'<td><code>{couple.key()}</code></td>'
                f'<td class="{classe}">{_escape(phrase)}</td></tr>')
        lignes.append('</table>')

    atelier = couples.workshop()
    if atelier:
        lignes.append('<h2>Les couples d\'atelier</h2>')
        lignes.append('<p>Mesurés sur pièce, gardés parce qu\'ils '
                      'marchent, et nommés d\'après le travail qu\'ils '
                      'servent.</p><table>')
        for c in atelier:
            lignes.append(f'<tr><td><b>{c.key()}</b></td>'
                          f'<td>{_escape(c.name)}</td></tr>')
        lignes.append('</table>')

    lignes.append('<h2>Recommandations, et ce qu\'elles valent ici</h2>')
    lignes.append(
        '<p>Des jeux de paramètres circulent : forums, notices, assistants '
        'conversationnels. Ils sont souvent <b>justes en physique et faux '
        'sur la machine</b> — parce qu\'ils viennent d\'une autre source, '
        'd\'une autre lentille, ou d\'aucune machine en particulier.</p>'
        '<p>Chacune est confrontée à ce que la machine sait faire. Les '
        'refusées sont <b>montrées, pas cachées</b> : savoir qu\'un réglage '
        'est hors d\'atteinte vaut mieux que de le chercher.</p>')

    verdicts = advice.audited()
    tenues = sum(1 for v in verdicts if v.level == advice.TENU)
    lignes.append(
        f'<p><b>{tenues} sur {len(verdicts)}</b> tiennent telles quelles.</p>')
    lignes.append(
        '<table><tr><th>Matière — rendu</th><th>Couple</th>'
        '<th>Vitesse</th><th>Pas · recouvrement</th><th>Verdict</th></tr>')
    for v in verdicts:
        a = v.advice
        classe = {advice.TENU: 'tenu', advice.RESERVE: 'reserve'}.get(
            v.level, 'refuse')
        corrige = advice.corrected(a)
        verdict = v.level
        if corrige is not None:
            verdict += f' &rarr; <b>{corrige.couple()}</b>'
        lignes.append(
            f'<tr><td>{_escape(a.label())}</td>'
            f'<td><code>{a.couple()}</code></td>'
            f'<td>{a.speed_m_min():.0f} m/min</td>'
            f'<td>{a.pitch_mm():.4f} mm · {a.overlap():.1f}&times;</td>'
            f'<td class="{classe}">{verdict}</td></tr>')
        if a.why:
            lignes.append(f'<tr><td colspan="5" class="note">'
                          f'{_escape(a.why)}</td></tr>')
        for note in v.notes:
            lignes.append(f'<tr><td colspan="5" class="{classe}">· '
                          f'{_escape(note)}</td></tr>')
    lignes.append('</table>')
    lignes.append(
        '<p class="note">Une recommandation est un <b>point de départ à '
        'valider sur chute</b>, jamais un réglage de production. C\'est le '
        'rôle du coupon d\'essai — et l\'axe « couple F-T » y fait varier '
        'les formes d\'onde une par une.</p>')
    return '\n'.join(lignes)


def strategy_html() -> str:
    """Remplissage et oscillation : ce qu'ils font, ce qu'ils coûtent."""
    lignes = [style(), '<h2>Le remplissage</h2>',
              '<p>Quatre réglages, qui ne changent rien au laser et tout '
              'au résultat.</p>',
              '<table><tr><th>Réglage</th><th>Effet</th></tr>',
              '<tr><td><b>Pas de hachure</b></td>'
              '<td>l\'écart entre deux lignes de remplissage. Plus fin que '
              'le spot (0,03 mm), les lignes se recouvrent et la surface '
              'est pleine ; plus large, elle est striée.</td></tr>',
              '<tr><td><b>Angle</b></td>'
              '<td>l\'orientation des lignes. Sur une pièce longue, '
              'hachurer en travers évite les longs allers-retours.</td></tr>',
              '<tr><td><b>Rotation par passe</b></td>'
              '<td>l\'angle ajouté à chaque passe. À 0, toutes les passes '
              'suivent le même sens : les creux du premier passage guident '
              'le second, et le fond sort strié. À 45 ou 90°, les '
              'trajectoires se croisent et le fond est plat. <b>C\'est la '
              'manière classique de creuser proprement</b>, et elle ne '
              'coûte qu\'un calcul.</td></tr>',
              '<tr><td><b>Croisé</b></td>'
              '<td>une seconde nappe à +90° dans la <b>même</b> passe. À '
              'distinguer de la rotation par passe : ici les deux '
              'directions sont gravées au même Z. Deux fois le trajet, '
              'mais une surface homogène en un seul passage — ce qu\'on '
              'veut sur un marquage noir, où la profondeur n\'entre pas en '
              'jeu.</td></tr>',
              '<tr><td><b>Retrait</b></td>'
              '<td>le remplissage s\'arrête sur la frontière, mais le '
              'faisceau a une largeur et déborde d\'un demi-spot. Rentrer '
              'de <b>0,015 mm</b> met le bord de la zone gravée exactement '
              'sur le contour.</td></tr>',
              '</table>',
              '<h2>L\'oscillation du faisceau</h2>',
              '<p>Superposer une oscillation au déplacement élargit le '
              'trait <b>en un seul passage</b> : un spot de 0,03 mm trace '
              'une bande de 0,2 mm, avec une densité homogène d\'un bord à '
              'l\'autre.</p>',
              '<p>La machine ne l\'offre pas : TauDrive la fait dans la '
              'géométrie, avant l\'export. C\'est une transformation de '
              'trajectoire, au même titre que le hachurage.</p>',
              '<table><tr><th>Forme</th><th>Ce qu\'elle donne</th>'
              '<th>Longueur × (a = 0,1 · pas = 0,4)</th></tr>']
    for cle, nom, note in wobble.SHAPES:
        if cle == 'none':
            continue
        facteur = wobble.length_factor(0.1, 0.4, cle)
        lignes.append(f'<tr><td><b>{nom}</b></td><td>{_escape(note)}</td>'
                      f'<td>&times;{facteur:.1f}</td></tr>')
    lignes.append('</table>')

    lignes.append('<h2>Ce que l\'oscillation coûte — et sa vraie limite</h2>')
    lignes.append(
        '<p>Le piège n\'est pas la longueur gravée, qu\'on voit tout de '
        'suite. C\'est la <b>cadence demandée au scanner</b> : une '
        'oscillation par pas parcouru, soit <code>v / pas</code>.</p>')
    lignes.append('<table><tr><th>Vitesse</th>'
                  '<th>pas 0,1 mm</th><th>pas 0,4 mm</th>'
                  '<th>pas 1,0 mm</th></tr>')
    for v_m in (3, 6, 12, 24, 80):
        cellules = []
        for pas in (0.1, 0.4, 1.0):
            hz = wobble.scanner_hz(v_m * 1000, pas)
            classe = ('refuse' if hz > wobble.SCANNER_MAX_HZ
                      else 'reserve' if hz > wobble.SCANNER_SAFE_HZ
                      else 'tenu')
            cellules.append(f'<td class="{classe}">{hz:.0f} Hz</td>')
        lignes.append(f'<tr><td><b>{v_m} m/min</b></td>'
                      + ''.join(cellules) + '</tr>')
    lignes.append('</table>')
    lignes.append(
        f'<p>Un galvo de marquage tient <b>{wobble.SCANNER_SAFE_HZ:.0f} Hz</b> '
        f'sans faiblir, <b>{wobble.SCANNER_MAX_HZ:.0f} Hz</b> à la limite. '
        f'Au-delà, la commande part mais le miroir ne suit pas : '
        f'l\'oscillation s\'arrondit, puis s\'efface, et la bande n\'est '
        f'pas plus large qu\'un trait simple — sans que rien ne '
        f'l\'annonce sur l\'écran.</p>')
    lignes.append(
        '<p><b>C\'est la conséquence pratique à retenir : sur cette '
        'machine, osciller impose de ralentir.</b> Une bande de 0,2 mm au '
        'pas de 0,4 mm ne tient que jusqu\'à 12 m/min. TauDrive calcule '
        'cette limite sous les champs, et la vérification avant export '
        'refuse un travail qui la dépasse.</p>')
    lignes.append(
        '<p class="note">La phase de l\'oscillation suit la <b>longueur '
        'parcourue</b>, pas le paramètre du segment. C\'est le piège de la '
        'formule qu\'on trouve partout : avec θ = t × f et t de 0 à 1 le '
        'long du segment, un DXF dont les segments vont de 0,1 mm à 20 mm '
        'reçoit une oscillation deux cents fois plus serrée sur l\'un que '
        'sur l\'autre.</p>')
    return '\n'.join(lignes)


def formats_html() -> str:
    """Ce qui s\'importe, ce qui s\'exporte, et ce qu\'il faut
    installer."""
    from . import vecimport, vecexport
    etat = vecimport.converter_status()

    lignes = [style(), '<h2>Ce que TauDrive lit</h2>',
              '<table><tr><th>Format</th><th>Ce que c\'est '
              'réellement</th><th>Lecture</th></tr>',
              '<tr><td><code>.dxf</code></td><td>DXF</td>'
              '<td class="tenu">native, un calque par calque</td></tr>',
              '<tr><td><code>.pdf</code></td><td>PDF</td>'
              '<td class="tenu">native</td></tr>',
              '<tr><td><code>.ai</code> v9 et au-delà</td>'
              '<td><b>un PDF</b>, avec un flux privé Adobe en plus</td>'
              '<td class="tenu">native</td></tr>',
              '<tr><td><code>.ai</code> v8 et avant</td>'
              '<td><b>un EPS</b> PostScript</td>'
              '<td class="tenu">native</td></tr>',
              '<tr><td><code>.eps</code> <code>.ps</code></td>'
              '<td>PostScript encapsulé</td>'
              '<td class="tenu">native</td></tr>',
              '<tr><td><code>.cdr</code></td><td>CorelDRAW</td>'
              '<td class="reserve">par convertisseur externe</td></tr>',
              '</table>',
              '<p class="note">Le format est reconnu <b>au contenu, pas au '
              'suffixe</b> : un <code>.ai</code> est un PDF ou un EPS selon '
              'la version qui l\'a écrit.</p>',

              '<h2>Ce que TauDrive écrit</h2>',
              '<p><i>Fichier ▸ Exporter le dessin</i> — pour un bureau '
              'd\'études, un client, un graphiste. L\'export '
              'machine, lui, reste sur le bouton <b>Exporter</b>.</p>',
              '<table><tr><th>Format</th><th>Qui l\'ouvre</th></tr>']
    for cle, libelle, _ in vecexport.FORMATS:
        qui = {'dxf': 'AutoCAD, SolidWorks, LibreCAD, CorelDRAW, Inkscape…',
               'eps': 'Illustrator, CorelDRAW, Inkscape, toute imprimante '
                      'PostScript',
               'ai': 'Illustrator — le fichier produit est un EPS, que '
                     'toutes ses versions savent ouvrir'}.get(cle, '')
        lignes.append(f'<tr><td><code>.{cle}</code> — {libelle}</td>'
                      f'<td>{qui}</td></tr>')
    lignes.append('</table>')
    lignes.append(
        '<p>Deux contenus au choix : le <b>dessin</b> — les contours tels '
        'qu\'on les a posés — ou les <b>trajectoires</b>, tout ce qui '
        'part à la machine, hachurage et oscillation compris. Le second est '
        'souvent cent fois plus lourd.</p>')

    lignes.append('<h2>Le CorelDRAW, et ce qu\'il faut installer</h2>')
    lignes.append(
        '<p>Le <code>.cdr</code> est propriétaire, non documenté, et change '
        'à chaque version majeure depuis 1989. Aucun lecteur libre n\'en '
        'couvre toutes les versions, et TauDrive n\'en embarque pas.</p>'
        '<p><b>La voie la plus sûre reste d\'exporter depuis '
        'CorelDRAW</b> en PDF, EPS, AI ou DXF : TauDrive lit les quatre '
        'nativement, sans perte, et le dessin passe par le moteur de Corel '
        'lui-même.</p>'
        '<p>À défaut, TauDrive emploie un convertisseur installé sur le '
        'poste :</p>')
    lignes.append(
        '<table><tr><th>Convertisseur</th><th>Version minimale</th>'
        '<th>Pourquoi cette borne</th><th>Où l\'obtenir</th></tr>'
        '<tr><td><b>Inkscape</b></td><td>1.0</td>'
        '<td>c\'est la version qui a introduit '
        '<code>--export-type</code>. La lecture du CDR elle-même remonte à '
        '0.91, par <code>libcdr</code> — TauDrive sait encore appeler '
        'l\'ancienne forme <code>--export-pdf</code>.</td>'
        '<td>inkscape.org/release</td></tr>'
        '<tr><td><b>LibreOffice</b></td><td>6.0</td>'
        '<td><code>--headless --convert-to</code> est stable bien avant, et '
        '<code>libcdr</code> lit le CDR depuis LibreOffice 4.0 : 6.0 est '
        'simplement le plus ancien millésime encore raisonnable à installer '
        'aujourd\'hui.</td>'
        '<td>libreoffice.org/download</td></tr></table>')
    lignes.append(
        '<p class="note">Les deux emploient le même lecteur, '
        '<code>libcdr</code>. Inkscape est préféré : le chemin est plus '
        'court et le PDF plus fidèle.</p>')

    lignes.append('<h2>Sur ce poste</h2>')
    if not etat.get('trouve'):
        lignes.append(
            '<p class="reserve"><b>Aucun convertisseur installé.</b> Les '
            'fichiers <code>.cdr</code> seront refusés — avec le message '
            'qui dit quoi faire. Tous les autres formats se lisent.</p>')
    else:
        version = etat.get('version') or 'version inconnue'
        classe = 'refuse' if etat.get('trop_vieux') else 'tenu'
        verdict = ('trop ancien pour cette commande'
                   if etat.get('trop_vieux') else 'convient')
        lignes.append(
            f'<table><tr><td><b>{etat["genre"]}</b></td>'
            f'<td>{version}</td>'
            f'<td class="{classe}">{verdict}</td></tr>'
            f'<tr><td colspan="3" class="note">'
            f'{_escape(etat["chemin"])}</td></tr></table>')
    return chr(10).join(lignes)


#: Les gestes qu'aucune action ne porte : ils vivent dans le plan de
#: travail (`app.Canvas`, `app.ShapeItem`).
GESTES = (
    ('Molette', 'agrandit ou réduit la vue, jamais une cote'),
    ('Glisser sur le vide', 'sélectionne les formes encadrées'),
    ('Maintenir, puis glisser une forme',
     'la déplace — le court délai évite de la bouger en cliquant'),
    ('Alt en glissant', 'suspend le magnétisme'),
    ('Double-clic sur un texte ou un code', 'le retaper'),
    ('Double-clic sur un onglet', 'le renommer'),
    ('Déposer un fichier sur la fenêtre',
     'ouvre un document, importe un dessin'),
    ('Flèches', 'déplacent la sélection du pas choisi'),
    ('Maj + flèche', 'dix fois le pas'),
    ('Ctrl + flèche', 'va au champ du pas ; Entrée revient au dessin'),
)

_TOUCHES = {'Shift': 'Maj', 'Del': 'Suppr', 'Up': '↑', 'Down': '↓'}


def touches_lisibles(raccourci: str) -> str:
    """« Ctrl+Shift+E » comme le clavier français l'écrit."""
    return '+'.join(_TOUCHES.get(t, t) for t in raccourci.split('+'))


def raccourcis(widget) -> list[tuple[str, list[tuple[str, str]]]]:
    """Les raccourcis de la fenêtre de `widget` : `(où, [(touches, rôle)])`.

    Lus sur les actions elles-mêmes, plugins compris.
    """
    from PySide6.QtGui import QAction, QKeySequence
    from PySide6.QtWidgets import QMainWindow
    while widget is not None and not isinstance(widget, QMainWindow):
        widget = widget.parentWidget()
    if widget is None:
        return []
    groupes: dict[str, list[tuple[str, str]]] = {}
    vues = set()

    def ajoute(ou: str, action) -> None:
        touches = [s.toString(QKeySequence.SequenceFormat.PortableText)
                   for s in action.shortcuts()]
        touches = [touches_lisibles(t) for t in touches if t]
        if touches and action not in vues:
            vues.add(action)
            groupes.setdefault(ou, []).append(
                (' ou '.join(touches),
                 action.text().replace('&', '').rstrip('…')))

    def menu(ou: str, actions) -> None:
        for action in actions:
            if action.menu() is not None:
                menu(ou, action.menu().actions())
            else:
                ajoute(ou, action)

    for entree in widget.menuBar().actions():
        if entree.menu() is not None:
            menu('Menu ' + entree.text().replace('&', ''),
                 entree.menu().actions())
    for action in widget.findChildren(QAction):
        ajoute('Barre d\'outils et plan de travail', action)
    return list(groupes.items())


def raccourcis_html(widget) -> str:
    lignes = [style(), '<h1>Raccourcis</h1>',
              '<h2>À la souris et aux flèches, sur le plan de travail</h2>',
              '<table>']
    lignes += [f'<tr><td><b>{_escape(g)}</b></td><td>{_escape(r)}</td></tr>'
               for g, r in GESTES]
    lignes.append('</table>')
    for ou, touches in raccourcis(widget):
        lignes += [f'<h2>{_escape(ou)}</h2>', '<table>']
        lignes += [f'<tr><td><b>{_escape(t)}</b></td>'
                   f'<td>{_escape(r)}</td></tr>' for t, r in touches]
        lignes.append('</table>')
    lignes.append('<p class="note">Une lettre seule reste une lettre dans '
                  'un champ de texte : Q et S n\'agissent pas pendant la '
                  'saisie.</p>')
    return chr(10).join(lignes)


def plugin_pages() -> list[tuple[str, str]]:
    """Les pages des plugins, `(titre, html)`, style du thème compris.

    Une page en erreur ne prive pas du guide : elle dit son erreur.
    """
    from .plugins import REGISTRY
    pages = []
    for titre, contenu in REGISTRY.guides:
        try:
            corps = contenu() if callable(contenu) else contenu
        except Exception as exc:                       # noqa: BLE001
            corps = f'<p class="refuse">Page illisible : {_escape(exc)}</p>'
        pages.append((titre, style() + str(corps)))
    return pages


class Guide(QDialog):
    """Le guide des paramètres, ouvert par le bouton **?**.

    `page` — le titre de la page montrée d'abord : le menu Aide ouvre
    ainsi directement celle d'un plugin.
    """

    def __init__(self, parent=None, page: str = '') -> None:
        super().__init__(parent)
        self.setWindowTitle('Guide des paramètres laser')
        self.setMinimumSize(760, 560)

        dehors = QVBoxLayout(self)
        self.w_tabs = QTabWidget()
        self._formats: QTextBrowser | None = None
        for titre, contenu in [('Physique', physics_html()),
                               ('La source', source_html()),
                               ('Remplissage et oscillation',
                                strategy_html()),
                               ('Formats de fichier', None),
                               ('Raccourcis', raccourcis_html(parent)),
                               *plugin_pages()]:
            vue = QTextBrowser()
            vue.setOpenExternalLinks(False)
            if contenu is None:
                self._formats = vue
            else:
                vue.setHtml(contenu)
            self.w_tabs.addTab(vue, titre)
            if titre == page:
                self.w_tabs.setCurrentWidget(vue)
        self.w_tabs.currentChanged.connect(self._page_montree)
        self._page_montree()
        dehors.addWidget(self.w_tabs, 1)

        boutons = QDialogButtonBox(QDialogButtonBox.StandardButton.Close)
        boutons.button(QDialogButtonBox.StandardButton.Close).setText(
            'Fermer')
        boutons.rejected.connect(self.reject)
        boutons.accepted.connect(self.accept)
        dehors.addWidget(boutons)
        fit_to_screen(self)

    def _page_montree(self, _rang: int = 0) -> None:
        """La page des formats demande sa version au convertisseur, qui met
        de une à neuf secondes à répondre la première fois : elle ne se
        remplit que lorsqu'on l'ouvre."""
        if self._formats is None or (self.w_tabs.currentWidget()
                                     is not self._formats):
            return
        vue, self._formats = self._formats, None
        QApplication.setOverrideCursor(Qt.WaitCursor)
        try:
            vue.setHtml(formats_html())
        finally:
            QApplication.restoreOverrideCursor()
