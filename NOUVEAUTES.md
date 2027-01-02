# Nouveautés de TauDrive

Ce qui change pour l'opérateur, version par version (les plus récentes en
bas). Le détail de chaque changement, ses mesures et ses contrôles sont
dans la spécification de travail (`reference/specification.md`, non
publiée), à l'entrée EX indiquée.

Jusqu'à 1.0.267, le dernier chiffre était le numéro de la dernière entrée
EX. Depuis 1.268.0, comme VectorDrive, le chiffre du milieu monte de 1 à
chaque version publiée.

### v1.0.265 — un seul dossier de travail, une archive par version

- Le dépôt devient un seul dossier `TauDrive/` ; les dossiers des
  fournisseurs se rangent dans `fournisseurs/`, en lecture seule.
- Chaque version sort en archive zippée portable, vérifiée par l'autotest
  de l'exécutable (EX-265).

### v1.0.266 — démarrage rapide, combiner et décombiner

- Au lancement, seul l'onglet de devant s'ouvre ; les autres se chargent
  au premier clic. Avec quatre onglets dont un dessin de 220 000 points, la
  fenêtre paraît en 1 à 2 s au lieu de 8 à 10 (EX-266).
- Résumé du travail bien plus rapide quand plusieurs passes gravent les
  mêmes traits : 4,4 s → 0,3 s, mêmes valeurs.
- Combiner et Décombiner dans le menu *Forme* ; Alt+W centre la sélection
  dans le champ ; Ctrl+I importe un dessin.

### v1.0.267 — Q groupe, S dégroupe

- **Q** groupe la sélection, **S** la dégroupe — sur le plan de travail et
  la liste des formes seulement : dans un champ, la lettre s'écrit.
- **Ctrl+G** combine, **Ctrl+Maj+G** décombine, partout dans la fenêtre
  (EX-267).

### v1.268.0 — le numéro de version, comme VectorDrive

- Un seul numéro, `1.268.0`, affiché dans *? ▸ À propos*, inscrit dans les
  propriétés Windows de `TauDrive.exe` et `TauConvert.exe` (clic droit ▸
  *Propriétés* ▸ *Détails*, qui affichaient 1.0.0) et dans le nom des
  archives (EX-268).
- Le chiffre du milieu monte de 1 à chaque version publiée ; ce fichier
  dit ce que chacune apporte, et voyage dans l'archive.

### v1.269.0 — logiciel libre : MIT ou Apache-2.0

- TauDrive et TauConvert sont sous double licence **MIT ou Apache-2.0**,
  au choix, comme VectorDrive (EX-269).
- L'archive porte, à côté de l'exécutable, la licence (`LICENSE`…), la
  liste des composants tiers (`THIRD_PARTY_NOTICES.md`) et leurs licences
  (dossier `licences`) ; *? ▸ À propos* le rappelle.
- Les données relevées chez les fournisseurs (`extrait/`) restent hors
  licence.

### v1.270.0 — libre sans données d'atelier ; les plugins

- TauDrive est livré **sans aucune donnée d'atelier**, comme VectorDrive
  (EX-270) : ses préréglages sont cinq exemples neutres — repérage,
  marquage, deux passes, satinage, remplissage hachuré —, posés sur les
  couples constructeur de la source, outil 1. Ni process relevées sur une
  machine, ni process par matière, ni semence, ni magasin d'outils, ni
  dessins livrés, ni couples mesurés sur pièce.
- Les **couples constructeur** de la source JPT — les treize formes
  d'onde — restent.
- Ces données reviennent par le **plugin de l'atelier**, posé dans
  `plugins/` à côté de `TauDrive.exe`. L'édition de l'atelier
  (`TauDrive-NOM-x.y.z-portable.zip`) le porte et se comporte exactement
  comme la version précédente ; *? ▸ À propos* nomme les plugins chargés.
- Les documents se relisent comme avant ; le format ne change pas.

### v1.271.0 — aucune émission laser possible ; montage de l'atelier en plugin

- Le panneau *Source laser* lit l'état de la source et **coupe**
  l'émission ; il ne peut plus la déclencher, même par un appel direct :
  le client série refuse toute commande d'émission autre que l'arrêt
  (EX-271).
- Le **gabarit du montage en service** vient du plugin de l'atelier.
  Sans plugin, TauDrive propose un exemple à trois postes, référence
  `B000001`. L'édition de l'atelier se comporte exactement comme avant.
- Exemple de rayon de la bibliothèque : « Clients/Exemple ».
- Le module de trame de la carte CNC, dont l'application ne se sert pas,
  n'est plus embarqué.
- Le dépôt public a son propre README : ce que fait TauDrive, sécurité,
  indépendance vis-à-vis des fabricants, plugins.

### v1.272.0 — couples F-T corrigés, process, stratégie, bibliothèque

- **Couples fréquence-impulsion** : la fréquence de la table est une
  **coupure**, un plancher — au-dessous, la source baisse la puissance.
  TauDrive la lisait comme un maximum. Seize formes d'onde au lieu de
  treize, d'après le manuel du constructeur. Sous les champs d'une process,
  TauDrive dit ce que la source fera : pleine puissance, part perdue,
  fréquence hors d'atteinte, énergie par tir (EX-272). Aucune process n'est
  modifiée.
- **Mode expert** sans mot de passe : un clic. Il se coupe toujours en
  quittant TauDrive (EX-273).
- **Process** : le bouton *Exporter…* plantait, il marche ; *Importer…*
  garde deux process du même nom. Les modifications non enregistrées sont
  affichées, et TauDrive demande avant de les perdre — Enregistrer,
  Abandonner ou Annuler. Réenregistrer sous un nom existant propose de
  mettre à jour ou de créer. Valider un champ sans rien y taper n'arrondit
  plus sa valeur (EX-274).
- **Graver le contour**, oui ou non : le remplissage seul, sans le tour des
  formes (EX-275).
- **Stratégie de gravure**, menu *Paramètres* : forme par forme, comme
  avant, ou ligne par ligne sur toute la plaque. Les mêmes traits dans un
  autre ordre ; c'est souvent plus long, et TauDrive donne les deux durées
  (EX-276).
- **Ouvrir** un fichier le relit du disque, même s'il est déjà ouvert : un
  onglet modifié reste à côté. Enregistrer prévient si le fichier a changé
  entre-temps (EX-277).
- **Ajouter à la bibliothèque…** (Ctrl+Maj+B) range la sélection, avec ses
  process (EX-278).
- **Q** groupe et **S** dégroupe dans toute la fenêtre, et plus seulement
  sur le dessin (EX-279).
- Guide des paramètres au menu *?* ; un plugin peut y ajouter sa page.

Pour revenir à une version plus ancienne : elle ouvre ces documents, mais
grave le contour et l'ordre d'origine.

### v1.273.0 — le programme machine suit le dossier d'export

- **Changer de dossier d'export change aussi le programme de la machine.**
  Le CLJOB renvoyait toujours la machine vers `C:\TauDrive\…`, même quand
  les fichiers étaient écrits ailleurs. Il désigne maintenant le dossier
  choisi, vu depuis la machine : le dossier par défaut et ses
  sous-dossiers se déduisent seuls, ainsi qu'un partage `\\…\TauDrive`.
  Pour un autre dossier, TauDrive demande une fois sous quel chemin la
  machine le voit, et le retient. Vaut aussi pour une série et pour
  l'export en morceaux (EX-280).
- L'infobulle du dossier d'export dit où la machine lira ;
  *Paramètres ▸ Chemin vu par la machine…* le corrige.
- *Dossiers par défaut* : changer le dossier d'export sans changer le
  modèle de chemin demande confirmation.
- Un chemin collé entre guillemets (*Copier en tant que chemin d'accès*)
  est accepté ; un chemin incomplet comme `Gravures` est refusé — les
  fichiers partaient dans le dossier courant du programme (EX-281).

Le dossier d'export par défaut garde exactement le même chemin machine
qu'avant.

### v1.274.0 — TauConvert en Rust

- **TauConvert est réécrit en Rust.** Un seul fichier de 2,3 Mo remplace
  un dossier de 175 Mo, et une conversion est nettement plus rapide.
  Mêmes formats, même menu au clic droit, même fenêtre (EX-282).
- Conversions comparées à l'ancienne version sur 1795 dessins. Trois
  choses changent, en mieux :
  - un DXF qui ne déclare pas d'unité est lu en **millimètres** ; il
    l'était en mètres, donc mille fois trop grand ;
  - un texte DXF sans style prend la police du dessin ;
  - les espaces de certaines polices ne laissent plus de point parasite.
- Les fichiers `.cdr` passent toujours par Inkscape ou LibreOffice. Faute
  de fichier d'essai, cette entrée n'a pas été vérifiée sur un vrai dessin.

TauDrive lui-même ne change pas dans cette version.

### v1.275.0 — le moteur en Rust, première étape

- **Hachurage et écriture ISO en Rust.** Sur deux dessins de production,
  les trajets se calculent 3 à 15 fois plus vite et les ISO s'écrivent 2 à
  4 fois plus vite. **Les fichiers gravés sont identiques à l'octet**
  (EX-284).
- **Un DXF sans unité est lu en millimètres**, et non plus en mètres.
  **À vérifier** : si vous rattrapiez ces dessins par une échelle de
  0,001, ne le faites plus (EX-283).
- Un texte DXF au style « Standard » n'est plus écrit avec une police du
  poste dont le nom commence pareil (EX-283).
- La cote d'un angle écrite `90\U+00B0` dans un DXF se lit « 90° »
  (EX-283).

### v1.276.0 — le retrait du remplissage en Rust

- **Le retrait du remplissage et le décalage des contours sont bien plus
  rapides** : sur le dessin le plus lourd essayé, un hachurage enchaîné de
  trois passes avec retrait se prépare en moins de 4 secondes au lieu de
  78. **Les fichiers gravés sont identiques à l'octet** (EX-285).

### v1.277.0 — le survol animé

- **Les boutons et les listes répondent au pointeur** : un voile de la
  couleur du thème apparaît en fondu, et glisse d'une ligne à l'autre dans
  les listes. Le pointeur devient une main là où un clic agit. Les effets
  se coupent avec ceux de Windows (EX-286).
- Une ligne sélectionnée garde sa couleur quand on la survole : elle la
  perdait, et son texte blanc devenait illisible sur les thèmes clairs.
- TauConvert et le moteur se construisent avec la chaîne Rust commune aux
  autres projets ; les fichiers gravés ne changent pas (EX-287).

### v1.278.0 — retrait corrigé, imports justes, fenêtre plus vive

- **Un export en morceaux ne perd plus de bord.** Selon les cotes, le côté
  droit ou le bas du dessin pouvait manquer, sans avertissement. Les
  déplacements de la pièce tombent maintenant juste au dixième de
  millimètre, comme l'annoncent les consignes ; ils étaient arrondis.
  **À vérifier** : le découpage d'un travail déjà commencé peut se décaler
  d'un dixième ; terminez-le avec les fichiers déjà exportés (EX-298).
- **Le remplissage avec retrait ne déborde plus.** Quand le retrait était
  plus large que la moitié d'un trait fin (empattements, petits textes,
  dessins détaillés), des creux entiers se remplissaient à tort. Le même
  défaut pouvait graver une ligne droite en travers d'un contour décalé.
  **À vérifier** : une gravure avec retrait qui sortait mal changera. Celles
  qui sortaient bien ne changent pas (EX-296).
- **Certains PDF arrivaient à une mauvaise taille ou sur le côté.** L'échelle
  posée en tête de page était perdue : un plan A3 mesurait sept mètres. La
  rotation de la page est lue, et les cadres de découpe invisibles ne se
  gravent plus. Le texte que TauDrive ne sait pas lire est signalé.
  **À vérifier** : un PDF que vous remettiez à l'échelle ou tourniez à la main
  arrive maintenant juste ; ne le corrigez plus (EX-302).
- **Des fichiers Illustrator et PDF refusés s'ouvrent.** Leurs dessins rangés
  en groupes étaient pris pour des photos (« pas de tracé, mais
  3 images ») (EX-303).
- Dans un DXF, « %%c », « %%d » et « %%p » deviennent « Ø », « ° » et « ± »,
  et un texte tourné par une direction n'arrive plus couché (EX-304).
- **Des SVG se lisaient mal, sans avertissement.** Dans un fichier sur vingt
  environ, surtout les icônes et les dessins optimisés pour le web, un arc
  faisait disparaître la fin du tracé, ou une courbe se gonflait. Les clones
  et les symboles (`use`) sont maintenant importés, eux aussi.
  **À vérifier** : un SVG déjà importé garde ses tracés ; réimportez-le s'il
  était incomplet (EX-299, EX-300).
- Une icône SVG dont la taille est donnée en `em` sort à 4,2 mm, et non plus
  à 0,26 mm. Les courbes des SVG, PDF et EPS importés sont un peu plus fines
  (EX-301).
- Le remplissage en anneaux ne pose plus, de temps en temps, un minuscule
  triangle hors de la forme (EX-297).
- **Un process hors limites est refusé avant d'écrire.** Le coupon d'essai
  acceptait 110 % de puissance, ou une valeur négative, et l'envoyait dans
  l'ISO (EX-288).
- **Une série affiche la pièce en cours et se laisse arrêter**, à la
  vérification comme à l'export. Les pièces déjà écrites sont entières
  (EX-289).
- **Cliquer une forme et annuler sont nettement plus rapides**, et le guide
  s'ouvre sans attendre Inkscape (EX-290).
- **Changer de thème met tout à jour** : passé d'un thème sombre à un clair,
  les icônes de la liste des formes et de certains boutons devenaient
  presque invisibles (EX-293).
- Dans le panneau *Process laser*, l'outil et le nombre de passes se lisent
  à la largeur par défaut ; ils étaient hors de vue (EX-293).
- **Calculs plus rapides, fichiers gravés identiques** : traits épaissis
  (8,8 s → 0,7 s sur un tampon), ordre de gravure, remplissage par anneaux
  (EX-291, EX-292, EX-294).
- L'export DXF des trajectoires est environ quatorze fois plus rapide
  (EX-295).

### v1.279.0 — le texte des PDF, avec ses vraies lettres

- **Le texte d'un PDF se grave avec les polices du fichier.** Jusqu'ici, tout
  le document prenait une seule police du poste, et les textes de Word, Excel
  ou de beaucoup de logiciels de CAO manquaient, avec un simple avertissement.
  Lettres, graisses, italiques, accents et largeurs sont maintenant ceux du
  dessin d'origine, dans TauDrive comme dans TauConvert.
  **À vérifier** : un PDF déjà importé garde ses tracés ; réimportez-le si son
  texte manquait ou n'avait pas la bonne police (EX-305).
- Un dessin qui demande « Century Gothic » ou « Arial Bold » reçoit cette
  police si elle est installée, et non plus Century ou Arial. Cela vaut aussi
  pour les DXF et les SVG (EX-305).
- Le texte invisible d'un document numérisé, posé pour la recherche, n'est
  plus gravé par-dessus l'image (EX-305).

### v1.280.0 — DXF : blocs répétés, étirés et en miroir à leur place

- **Un bloc DXF répété se grave en entier.** Un bloc posé en lignes et en
  colonnes n'apportait que sa première copie, sans avertissement (EX-307).
- **Dans un bloc étiré, textes, cotes et blocs tournés sont à leur place.**
  Ils pouvaient être décalés de quelques millimètres, parfois de plusieurs
  centimètres (EX-308).
- Un texte DXF en miroir, ou pris dans un bloc en miroir, se grave en miroir,
  du bon côté (EX-307). La cote d'un bloc en miroir aussi (EX-308).
- Une spline fermée n'a plus deux bouts de courbe en trop (EX-309).
- **EPS** : les découpes composées ne se gravent plus, et un tracé à la fois
  découpe et dessin n'est plus perdu (EX-306).
- Un fichier « ._ » laissé par macOS à côté du vrai dessin est reconnu et
  nommé comme tel (EX-306).
  **À vérifier** : un dessin déjà importé garde ses tracés ; réimportez un DXF
  ou un EPS s'il contenait l'un de ces cas.

### v1.281.0 — les textes DXF avec leur mise en forme

- **Un texte DXF multiligne se grave avec sa mise en forme** : taille,
  largeur, inclinaison, police, gras, italique, alignement et exposants
  écrits dans le texte. Un titre plus grand sortait à la taille du reste
  (EX-310).
- **Une ligne trop longue passe à la suivante**, dans la largeur de colonne
  du dessin ; elle débordait (EX-310).
- **Du texte ne se perd plus** : après une espace insécable, la suite pouvait
  disparaître ; une tolérance « +0,06^+0,02 » se lisait « +0,06i0,02 » ; un
  « # » pouvait devenir une barre oblique (EX-310).
- **TauConvert refuse un DXF incomplet**, coupé pendant une copie par
  exemple. Il en convertissait le début sans rien dire. TauDrive le refusait
  déjà ; le message est plus clair.
  **À vérifier** : un dessin déjà importé garde ses tracés. À la réimportation
  d'un DXF qui contient de longs textes, regardez où les lignes se coupent,
  surtout si sa police est absente du poste.

### v1.282.0 — les SVG comme un navigateur les affiche

- **Les feuilles de style d'un SVG sont lues** (classes d'Illustrator et des
  sites) : tailles, polices, éléments cachés. Un élément caché de cette façon
  était gravé (EX-311).
- **Ce qui ne se voit pas ne se grave plus** : le cadre invisible des icônes
  du web, le plan de travail d'Illustrator. Le compte rendu d'import dit
  combien d'éléments sont laissés de côté (EX-311).
- **Textes SVG** : gras et italique, interlettrage, lettres placées une à
  une, alignement vertical, blancs de début de ligne (EX-311).
- Le premier dessin avec du texte s'ouvre plus vite : la liste des polices
  se lit en 1,3 s au lieu de 3,7 s. TauConvert gagne autant à chaque fichier
  qui contient du texte.
  **À vérifier** : un dessin déjà importé garde ses tracés. Si vous comptiez
  sur un tracé SVG sans couleur pour graver, donnez-lui un trait avant de le
  réimporter.

### v1.283.0 — un remplissage qui reste dans le dessin

- **Un contour qui se recoupe se remplit comme à l'écran** : avec un retrait
  ou en anneaux, une zone laissée vide par le dessin pouvait être gravée
  (EX-312).
- **Les traits très fins ne débordent plus** : avec un retrait plus grand que
  la moitié du trait, quelques rangées tombaient dans le creux d'un « % »
  (EX-312).
- Un contour très croisé, rosace ou guilloche, se remplit beaucoup plus vite.
  **À vérifier** : un dessin dont un contour se recoupe, rempli avec retrait
  ou en anneaux, peut graver moins de surface qu'avant. Regardez l'aperçu
  avant de relancer une série.

### v1.284.0 — épaissir reste dans la largeur demandée

- **Plus de chevron trop loin** : au creux d'un angle, un « g » ou une
  écriture épaissis gravaient un petit « V » au-delà de la largeur demandée,
  jusqu'à 0,9 mm trop loin (EX-313).
- **Épaissir dedans ou dehors** marche aussi sur des contours qui se croisent
  ou se recoupent : des bandes entières manquaient (EX-313).
  **À vérifier** : un dessin épaissi peut sortir un peu différent d'avant à
  ces endroits. Regardez l'aperçu avant de relancer une série.

### v1.285.0 — un contour à épine se décale sans disparaître

- **Décalage du contour** : quand un contour revient sur ses pas, comme un
  trait dessiné à l'aller et au retour, la forme pouvait perdre une grande
  part de sa surface, ou disparaître. Elle se décale maintenant en entier
  (EX-314).
  **À vérifier** : si une forme décalée vous semblait incomplète, rouvrez
  l'aperçu ; elle doit être entière.

### v1.286.0 — le texte SVG le long d'une courbe

- **Le texte posé sur un tracé est lu** : le tour d'un tampon, l'arrondi d'un
  logo. Il manquait dans le dessin importé. Chaque lettre tourne avec la
  courbe, au même endroit que dans un navigateur (EX-315).
- TauConvert le lit aussi.
  **À vérifier** : un dessin déjà importé garde ses tracés ; réimportez-le
  pour retrouver ce texte.

### v1.287.0 — le texte SVG à sa vraie largeur

- **Les lettres d'un SVG importé se rapprochent comme à l'écran** (« AV »,
  « To ») : un texte sortait jusqu'à 9 % trop large et débordait de son cadre.
  TauConvert suit (EX-316).
- Un fichier dont la feuille de style contient un sélecteur fautif s'ouvre.
- Le texte écrit dans TauDrive ne change pas.
  **À vérifier** : un texte SVG réimporté est un peu plus étroit qu'avant ;
  comparez-le à votre logiciel de dessin sur une pièce connue.

### v1.288.0 — les SVG se lisent comme dans un navigateur

- **Une forme tournée, déplacée ou agrandie par une feuille de style** se pose
  au bon endroit : la propriété CSS `transform` était ignorée (EX-317).
- Une forme aux cotes en pourcentage ou en `em` ne disparaît plus ; un texte
  placé en millimètres ne se colle plus au bord.
- Sont suivis aussi : la longueur imposée d'un texte, l'espace entre les mots,
  les exposants, les majuscules forcées, les lettres tournées.
- Un dessin de draw.io montre son texte de remplacement, et un `switch` ne
  grave plus tous ses choix l'un sur l'autre.
- TauConvert suit.
  **À vérifier** : un SVG dont la page n'a pas les proportions de son dessin
  change d'échelle — il tient entier dans la page, comme à l'écran. Contrôlez
  la cote affichée à l'import.

### v1.289.0 — ce qu'une découpe SVG cache ne se grave plus

- Un dessin découpé (`clip-path`) gardait dans le fichier des tracés
  invisibles, qui se gravaient. Ceux qui sont **entièrement** hors de la
  découpe ne sont plus importés, et le rapport d'import les compte (EX-318).
- TauConvert suit.
  **À vérifier** : un tracé qui dépasse en partie d'une découpe est importé en
  entier. Le rapport d'import le signale ; coupez-le à la main au besoin.

### v1.290.0 — un aller-retour s'épaissit à la bonne largeur

- **Épaissir un tracé qui revient sur ses pas** — courant dans les icônes et
  les logos — envoyait des passages en éventail, loin de la largeur demandée.
  Ils restent maintenant dans la largeur (EX-319).
- Les autres tracés sortent exactement comme avant.
  **À vérifier** : un travail déjà enregistré qui épaissit un tel tracé se
  grave autrement, sans l'éventail. Comparez l'aperçu avant de relancer.

### v1.291.0 — des pointes épaissies à la bonne largeur

- **Un trait épaissi garde sa largeur jusqu'au bout de ses pointes.** Aux
  angles de moins de 41° environ, les passages s'inclinaient : la bande
  débordait, ou laissait un vide près de la pointe (EX-320).
- La pointe s'avance aussi loin qu'avant ; très aiguë, elle finit d'équerre.
  **À vérifier** : un travail enregistré qui épaissit des angles aigus se grave
  un peu autrement. Comparez l'aperçu avant de relancer une série.

### v1.292.0 — les caractères DXF écrits en code, majuscules ou minuscules

- Un caractère spécial écrit `\U+00e9` dans un DXF, en minuscules, se gravait
  en toutes lettres ; il se lit maintenant comme `\U+00E9`. Les noms de calque
  aussi (EX-321).
- TauConvert suit.
  **À vérifier** : rien de particulier ; les autres DXF se lisent comme avant.

### v1.293.0 — une passe à 0,001 mm de profondeur

- Avec plusieurs passes, celle qui tombait à 0,001 mm de fond tout juste
  s'écrivait dans l'ISO à la cote qui veut dire « laser levé ». Elle s'écrit
  maintenant 0,0011 mm. Les autres profondeurs ne changent pas (EX-322).
  **À vérifier** : si une process descend de 0,001 mm par passe (ou d'un pas
  qui tombe sur 0,001), refaire un essai sur chute : la passe concernée
  n'était peut-être pas gravée jusqu'ici.

### v1.294.0 — un petit dessin qui sort du champ se grave en entier

- *Exporter en morceaux* : un dessin plus petit que le champ, mais placé trop
  près du bord, perdait ce qui dépassait, alors que le dialogue annonçait
  « tout tient ». Le morceau est maintenant centré sur le dessin, et les
  consignes disent où placer la pièce (EX-323).
  **À vérifier** : dans ce cas, lire `CONSIGNES.txt` avant de lancer : la
  pièce n'est plus centrée sur l'origine du dessin.

### v1.295.0 — « hors champ » tient compte de l'oscillation

- Un dessin oscillé au ras du champ pouvait en sortir, de l'amplitude de
  l'oscillation, sans avertissement ; l'export en morceaux perdait ce bord.
  Les deux comptent maintenant l'oscillation (EX-324).
  **À vérifier** : un travail oscillé posé au ras du champ peut désormais être
  signalé. L'alerte est prudente : elle peut venir quelques dixièmes de
  millimètre avant le bord. Le reculer un peu suffit.

### v1.296.0 — « hors champ » regarde toutes les pièces d'une série

- Un texte à champ variable (`{n}`, `{i}/{total}`, `{job}`…) se mesurait
  toujours avec le numéro 1. Un numéro plus long pouvait sortir du champ sans
  avertissement, et l'export en morceaux perdait ce bord. Chaque pièce est
  maintenant mesurée avant l'export (EX-325).
- La barre d'état ne relit que les pièces où un numéro s'allonge : au ras du
  champ, c'est la vérification avant export qui fait foi.
  **À vérifier** : une série déjà gravée, avec un numéro long près du bord,
  peut maintenant être signalée « hors champ ».

### v1.297.0 — un coupon dont les étiquettes disent vrai

- Essai de *hachure* avec « Remplir les cases » décoché : toutes les cases
  sortaient en simple contour. Chacune porte maintenant sa hachure (EX-326).
- Essai de *profondeur* à une seule passe : la profondeur n'y a aucun effet, et
  toutes les cases sortaient pareilles. Le dialogue le dit, et demande au moins
  deux passes.
  **À vérifier** : un ancien coupon de profondeur fait à une seule passe ne
  prouve rien ; à refaire avec deux passes ou plus.

### v1.298.0 — étirer une sélection étire aussi les textes verticaux

- Élargir une sélection sans garder les proportions agrandissait en hauteur
  les formes tournées de 90 ou 270°. Elles s'élargissent maintenant comme le
  reste (EX-327). Une forme seule, ou tournée en biais, ne change pas.
  **À vérifier** : rien à reprendre dans les fichiers existants ; seul le geste
  change.

### v1.299.0 — séparer un dessin encadré à marge nulle

- Un dessin en négatif dont le cadre a une marge de 0 pouvait, une fois séparé,
  se remplir au lieu de rester en relief, là où il touche le cadre. Il reste
  maintenant en négatif (EX-328).
  **À vérifier** : un fichier déjà enregistré avec un tel dessin séparé se
  gravera autrement qu'avant, en négatif. Regardez l'aperçu avant de relancer.

### v1.300.0 — une vérification avant export plus rapide

- Trois cents plaques se vérifient en 3,0 s au lieu de 4,7. Les essais qui ne
  pouvaient donner aucun conseil ne sont plus calculés (EX-329).
  **À vérifier** : rien ; les conseils et les durées affichées sont les mêmes.

### v1.301.0 — un trait épaissi ne sort plus du champ sans alerte

- L'alerte « hors champ » et l'export en morceaux tiennent compte de
  l'épaisseur du trait. Avant, un trait épaissi au ras du champ en sortait sans
  alerte, et l'export en morceaux pouvait perdre le bord du dessin (EX-330).
  **À vérifier** : un travail à trait épaissi posé au ras du champ peut
  maintenant déclencher l'alerte ; elle est juste.

### v1.302.0 — une archive de réglages abîmée ne s'importe plus à moitié

- Importer une archive de réglages abîmée pouvait remplacer les process, puis
  s'arrêter sur un message incompréhensible. L'archive est maintenant lue en
  entier d'abord : si une partie est illisible, elle est nommée, et rien n'a
  changé sur le poste (EX-331).
  **À vérifier** : rien ; une archive saine s'importe comme avant.

### v1.303.0 — la date automatique tient dans sa largeur, le couteau rend l'onglet

- Une date automatique à largeur imposée, ou dans une boîte, ne déborde plus
  un autre jour. Sa taille était réglée sur la date du jour de la pose ; elle
  l'est maintenant sur la plus large des vingt ans à venir (EX-332).
  **À vérifier** : les dates déjà posées gardent leur taille. Pour profiter du
  nouveau réglage, supprimez la date et posez-la de nouveau.
- Couteau : le raccord « onglet » ne faisait rien, la fenêtre gardait la bande
  d'avant. Il fonctionne, et la surface annoncée est juste même avec plusieurs
  tracés (EX-333).
  **À vérifier** : avec plusieurs tracés en chanfrein, l'angle où un contour
  fermé commence est maintenant traité comme les autres.

### v1.304.0 — le couteau répond tout de suite, même avec une lame large

- Une lame large sur un dessin chargé figeait la fenêtre Couteau : 23 secondes
  pour 19 mm sur une plaque codée, à chaque changement de largeur. C'est
  maintenant immédiat (EX-334).
  **À vérifier** : rien ; le contour obtenu a la même forme.

### v1.305.0 — une épaisseur de trait sans effet se dit

- Une épaisseur de trait plus fine que deux pas n'élargit rien : le trait se
  gravait simple, sans un mot. La vérification avant export prévient, et la
  fenêtre Traitement annonce l'épaisseur réellement gravée (EX-335).
- Le bouton « Épaisseur = 2 × offset » accorde maintenant le pas à l'offset, et
  le modèle « Relief compensé 0,015 » élargit enfin son trait.
  **À vérifier** : les documents existants se gravent à l'identique. Un nouveau
  traitement avec ce modèle grave un trait plus large, à valider sur chute. Un
  modèle déjà rangé sur le poste garde son ancien pas.

### v1.306.0 — régler un lot n'efface plus ce qui diffère

- Dans les propriétés d'un lot, une flèche du clavier sur un champ « — »
  imposait une valeur absurde à toutes les formes (20,95 mm de retrait pour le
  décalage). Le champ ne bouge plus tant qu'on n'y tape rien (EX-336).
- Régler la puissance de formes qui ne différaient que par la hachure ou
  l'oscillation effaçait ces différences. Seule la forme cliquée est réglée
  maintenant, et le bandeau le dit (EX-336).
- Le journal des exports suit aussi le croisement et la rotation des hachures,
  le retrait, le remplissage, l'enchaînement et l'oscillation (EX-337).
  **À vérifier** : un coupon dont les cases ne diffèrent que par l'angle de
  hachure ou l'oscillation, s'il a été réglé d'un bloc avant cette version.

### v1.307.0 — retoucher un champ n'en change plus un autre

- Dans les propriétés d'une forme, régler un champ ramenait les autres à leurs
  bornes : un texte de 0,3 mm passait à 0,5 mm quand on changeait sa position,
  une pièce à 700 mm du centre revenait à 500 (EX-338).
  **À vérifier** : les très petits textes, sous 0,5 mm, retouchés dans ce
  panneau avant cette version ; leur taille a pu passer à 0,5 mm.

### v1.308.0 — une bibliothèque illisible n'est plus écrasée

- Un fichier de process ou de préréglages de code abîmé était remplacé par les
  valeurs d'usine sans un mot, et perdu au premier enregistrement. TauDrive le
  dit maintenant au démarrage, et en garde une copie à côté avant d'écrire
  (EX-339).
- Ces fichiers se lisent aussi après un passage par le Bloc-notes, quel que soit
  son encodage ; de même l'import d'un fichier de montages (EX-339).
  **À vérifier** : rien à refaire ; si le message paraît au démarrage, réparer
  ou remplacer le fichier qu'il nomme.

### v1.309.0 — réparer un job déplacé

- *Fichier ▸ Réparer un job déplacé…* : un dossier de job déplacé, renommé ou
  recopié redevient lisible par la machine. Son CLJOB désigne de nouveau les
  .ISO là où ils sont ; un dossier entier se répare d'un coup, séries et
  morceaux compris (EX-340).
- L'original est gardé à côté (« .avant »), et rien n'est écrit s'il manque un
  .ISO (EX-340).
  **À vérifier** : au premier usage, le chemin « Vu par la machine » proposé,
  et que la machine ouvre bien le job réparé.

### v1.310.0 — une forme encadrée atteint la cote tapée

- Redimensionner (F2, ou le panneau d'un lot) sans respecter les proportions
  manquait la cote d'une forme encadrée avec une marge, jusqu'à 14 mm. Le cadre
  tombe maintenant sur la cote tapée, et sa marge reste égale des quatre côtés
  (EX-341).
- La fenêtre prévient qu'un cadre rond ne peut pas s'étirer (EX-341).
  **À vérifier** : rien à refaire ; les dessins déjà enregistrés ne changent pas.

### v1.311.0 — un dossier d'export accentué est refusé

- Exporté dans un dossier accentué (« Série »), un job désignait « Serie », que
  la machine ne trouvait pas. TauDrive s'arrête maintenant avant d'écrire, et dit
  quoi faire (EX-342).
  **À vérifier** : les jobs déjà exportés dans un dossier accentué ; renommer le
  dossier sans accent, puis *Fichier ▸ Réparer un job déplacé…*.

### v1.312.0 — des coupons lisibles sur de petites cases

- Sur de petites cases, les étiquettes d'un coupon d'essai se gravaient l'une sur
  l'autre. Elles se réduisent ensemble à la place disponible ; la fenêtre donne
  leur taille, et prévient si elles deviennent illisibles (EX-343).
  **À vérifier** : rien à refaire ; un coupon dont les étiquettes tenaient déjà
  ne change pas.

### v1.313.0 — un enregistrement interrompu ne détruit plus le dessin

- Disque plein ou partage qui tombe pendant *Enregistrer* : il ne restait qu'un
  morceau du fichier, l'ancien dessin était perdu. L'ancien reste maintenant
  intact tant que le nouveau n'est pas écrit en entier. Même protection pour les
  montages (EX-344).
  **À vérifier** : rien à refaire.

### v1.314.0 — réexporter sans laisser de programme périmé

- Avec le nommage qui écrase le dossier, un export coupé en route laissait
  l'ancien programme devant des fichiers à moitié neufs. Il est retiré d'abord,
  et ne revient qu'une fois tout écrit (EX-345).
- Une série plus courte que la précédente, ou arrêtée, laisse d'anciens jobs dans
  le dossier : TauDrive les nomme, sans les effacer (EX-345).
  **À vérifier** : dans un dossier déjà réexporté par-dessus, les jobs d'une
  série antérieure plus longue.

### v1.315.0 — deux TauDrive ouverts ensemble ne s'effacent plus

- Deux fenêtres TauDrive partageaient la même séance : la dernière fermée
  effaçait les dessins jamais enregistrés de l'autre. Chacune garde les siens, et
  ils sont tous repris au lancement suivant (EX-346).
- Une seconde fenêtre s'ouvre vide, au lieu de rouvrir les onglets de la
  première (EX-346).
- *Exporter en morceaux*, sur une très longue série, montre une barre qu'on peut
  arrêter au lieu de figer la fenêtre (EX-347).
  **À vérifier** : fermer les anciennes versions avant d'ouvrir celle-ci ; elles
  ne connaissent pas ce partage.

### v1.316.0 — un numéro de série déjà exporté est signalé

- Le journal du dossier d'export note les numéros de série de chaque export
  (EX-348).
- La vérification avant export signale les numéros déjà sortis, avec la date, et
  propose le premier numéro libre. Rien n'est bloqué : regraver après une
  correction reste possible (EX-348).
  **À vérifier** : les exports faits avant cette version ne sont pas connus ; au
  premier export d'une série en cours, contrôler soi-même « Premier n° ».

### v1.317.0 — une série coupée en route garde ses numéros

- Une série arrêtée, ou coupée par une panne, laisse des pièces entières qui
  peuvent être gravées : le journal note maintenant leurs numéros, et l'export
  suivant les signale (EX-349).
- *Exporter en morceaux* pose la question quand un numéro de série est déjà
  sorti (EX-349).
  **À vérifier** : après une série coupée, reprendre au « Premier n° » proposé.

### v1.318.0 — un export coupé ne détruit plus le fichier qu'il remplace

- Exporter un dessin (DXF, EPS, AI, SVG, PDF), une archive de réglages, des
  process, des codes ou des montages par-dessus un fichier existant : si le
  disque est plein ou le partage perdu, l'ancien fichier reste intact (EX-350).
  **À vérifier** : rien de particulier ; les fichiers produits sont les mêmes.

### v1.319.0 — « Refaire » ne se vide plus après un renommage

- Renommer un travail comptait comme un coup : *Annuler* pouvait répondre
  « Annulé » sans rien changer, puis « Refaire » se vider tout seul. Le nom ne
  compte plus (EX-351).
  **À vérifier** : rien de particulier ; le nom du travail reste, comme avant,
  quand on annule.

### v1.320.0 — un outil qui ne correspond pas au magasin est signalé

- *Process…* ▸ *Magasin d'outils* ▸ *Fichier de la machine…* : désigner le
  `dbpunte.mag` de la machine, ou une copie récente. Il est lu, jamais modifié ;
  *Relire* le relit (EX-352).
- La vérification avant export compare chaque process à l'outil qu'elle appelle :
  outil vide, ou impulsion, fréquence, puissance, vitesse différentes (EX-352).
  **À vérifier** : désigner le magasin actuel de la machine, puis exporter un
  travail habituel et lire les écarts annoncés.

### v1.321.0 — une plaque copiée garde son texte d'accord avec son code

- *Coller*, *Dupliquer l'onglet* et *Traitement* laissaient le texte de la plaque
  copiée attaché au code d'origine : changer le numéro de l'une changeait le texte
  de l'autre. Chaque copie suit maintenant son propre code (EX-353).
- *Coller* garde l'ordre de gravure de l'original (EX-353).
- Une plaque prise dans la bibliothèque grave ce qu'elle gravait : un texte rempli
  sur un fond rempli s'y creusait (EX-354).
  **À vérifier** : les plaques codées collées avec une version précédente, dans
  les dessins déjà enregistrés — leur texte peut encore suivre l'autre code.

### v1.322.0 — réparer les plaques copiées avec une ancienne version

- *Forme ▸ Rattacher les textes aux codes* : dans un dessin où des plaques codées
  ont été collées avant la v1.321.0, chaque texte suit de nouveau le code de sa
  propre plaque. Dans le doute, rien ne bouge ; le geste s'annule (EX-355).
- La vérification avant export, qui signalait déjà ces plaques, indique ce geste
  (EX-355).
  **À vérifier** : rouvrir un dessin où des plaques ont été collées, lancer le
  geste, puis relire chaque texte avec son code.

### v1.323.0 — le coupon d'essai grave vraiment le process choisi

- **Profondeur** : avec un process à plusieurs passes réglé par pas, toutes les
  passes du coupon sortaient en surface. Elles descendent maintenant comme celles du
  process. Un coupon gravé avant cette version avec un tel process ne dit donc rien
  de sa profondeur (EX-356).
- Vitesse et nombre de passes ne sont plus plafonnés à 200 m/min et 50 passes
  (EX-356).
- Un coupon rouvert retrouve ses paramètres fixes, y compris ceux réglés en mode
  expert (EX-356).
- Les étiquettes n'oscillent plus : elles restent lisibles quand le process élargit
  le trait (EX-356).
  **À vérifier** : refaire un coupon avec un process à plusieurs passes, puis
  comparer sa profondeur à celle d'une pièce gravée avec ce process.

### v1.324.0 — un onglet fermé ne se perd pas

- Plusieurs onglets **du même nom** fermés coup sur coup se retrouvent tous dans les
  *Onglets fermés* : chacun écrasait le précédent (EX-357).
- Si un onglet non enregistré ne peut pas être rangé (disque plein, dossier
  injoignable), TauDrive demande avant de le fermer (EX-357).
- Un onglet rouvert, ou repris au démarrage, n'écrase plus en silence un fichier
  modifié entre-temps : l'enregistrement demande (EX-357).
  **À vérifier** : fermer vite plusieurs onglets « gravure », puis les retrouver dans
  *Onglets fermés*.

### v1.325.0 — quitter ne perd rien en silence

- TauDrive se ferme sans rien demander, parce que la séance garde aussi les travaux
  jamais enregistrés. Quand elle ne peut pas être écrite (disque plein, dossier
  injoignable), il nomme maintenant ces travaux et demande avant de fermer, au lieu
  de les perdre (EX-358).
  **À vérifier** : rien de particulier ; en temps normal, TauDrive se ferme comme
  avant.

### v1.326.0 — séparer un dessin ne change plus son épaisseur de trait

- *Décombiner* et *Séparer les tracés* : dans un dessin au trait épaissi vers
  l'intérieur ou vers l'extérieur, les trous (le creux d'un « o ») passaient du
  mauvais côté une fois séparés. Ils gardent maintenant leur épaisseur où elle
  était (EX-359).
  **À vérifier** : dans un dessin déjà séparé avec une ancienne version, regarder le
  côté de l'épaisseur des trous ; il n'est pas corrigé tout seul.

### v1.327.0 — retrouver un onglet fermé

- *Fichier ▸ Onglets fermés…* (**Ctrl+Maj+W**) rouvre un onglet fermé, même jamais
  enregistré. Les onglets étaient bien gardés, mais aucun menu n'ouvrait leur liste.
  Ceux fermés avec les versions précédentes y sont aussi (EX-360).
- *Forme ▸ Remplir la sélection* (**Ctrl+H**) et *Contour seul* (**Ctrl+F**) :
  ces deux raccourcis étaient annoncés, mais ne faisaient rien (EX-360).
  **À vérifier** : ouvrir *Onglets fermés…* et chercher une plaque par son texte
  gravé.

### v1.328.0 — répéter en cercle sans disloquer la plaque

- *Forme ▸ Répéter en cercle…*, case « Les copies tournent avec le cercle »
  **décochée** : le texte posé sous un code passait à côté, puis au-dessus, d'une case
  à l'autre. Chaque copie garde maintenant la disposition de l'original (EX-361).
  Les copies qui tournent avec le cercle ne changent pas.
  **À vérifier** : un cercle de plaques droites fait avec une ancienne version n'est
  pas corrigé tout seul ; il faut le refaire.

### v1.329.0 — une sauvegarde des réglages incomplète le dit

- *Exporter les réglages* : un dessin illisible manquait à l'archive sans un mot.
  Une fenêtre nomme maintenant ce qui n'a pas pu y entrer (EX-362).
- *Importer des réglages* : ce qui n'a pas pu s'écrire (process, montages,
  préréglages de code, dessins) est nommé, avec la cause, et n'est plus compté
  comme repris. Le reste entre quand même (EX-362).
  **À vérifier** : refaire une sauvegarde avec les dessins, et voir si la fenêtre
  signale un élément en moins.

### v1.330.0 — numéros de série : un journal en panne se dit

- Le journal du dossier d'export retient les numéros de série déjà sortis. S'il ne
  peut pas s'écrire (dossier en lecture seule, fichier ouvert ailleurs), une fenêtre
  donne maintenant les numéros à noter. Avant, rien ne le disait, et les mêmes numéros
  pouvaient ressortir sans avertissement (EX-363).
- S'il ne se lit pas, le contrôle avant export dit qu'il ne peut pas se prononcer
  (EX-363).
  **À vérifier** : rien de particulier ; ces messages n'apparaissent qu'en cas de
  panne.

### v1.331.0 — une copie de secours en panne se voit

- TauDrive garde tout seul le travail en cours. Si cette copie échoue (disque plein,
  dossier refusé), la barre d'état affiche « Copie de secours en panne » ; l'infobulle
  donne le dossier à vérifier. Avant, on ne l'apprenait qu'en quittant, ou après une
  coupure (EX-364).
- Un nouvel essai a lieu toutes les 30 secondes, et le message s'efface dès que la
  copie réussit (EX-364).
  **À vérifier** : si ce message apparaît, enregistrer le travail (Ctrl+S) avant de
  chercher la cause.

### v1.332.0 — bibliothèque : retirer un rayon vide

- Un rayon créé par erreur dans la bibliothèque de dessins se retire : le choisir,
  puis *Supprimer*. Seul un rayon vide peut l'être ; aucun dessin n'est effacé
  (EX-365).
- Choisir un rayon affichait « Bibliothèque vide ». Le panneau dit maintenant combien
  de dessins il contient (EX-365).
  **À vérifier** : rien de particulier.

### v1.333.0 — onglets fermés : plus de gel sur un partage débranché

- Si l'archive des onglets fermés est sur le réseau et que le partage ne répond pas,
  ouvrir la liste ou fermer un onglet figeait TauDrive une vingtaine de secondes.
  L'attente est maintenant de 3 secondes au plus, et la liste indique « archive hors
  ligne » (EX-366).
- *Vider la liste* demande confirmation : un seul clic suffisait à tout oublier
  (EX-366).
  **À vérifier** : rien de particulier si l'archive est sur le disque du poste.

### v1.334.0 — la mémoire ne grossit plus avec les fenêtres ouvertes

- Chaque fenêtre ouverte depuis un menu (export, dossiers, répétition…) restait en
  mémoire jusqu'à la fermeture de TauDrive : environ 90 Mo après 280 fenêtres. Elles
  sont maintenant libérées peu après leur fermeture (EX-367).
  **À vérifier** : rien de particulier. Si une fenêtre se comportait mal juste après
  sa fermeture, le signaler.

### v1.335.0 — raccourcis clavier : deux réparés, tous listés dans l'aide

- **Ctrl+M** (gestionnaire de process) et **Ctrl+Maj+B** (*Ajouter à la bibliothèque…*)
  ne faisaient plus rien : deux commandes réclamaient la même touche. Elles répondent
  à nouveau (EX-368).
- *Montage à DataMatrix* prend **Ctrl+Maj+D** à la place de Ctrl+Maj+B (EX-368).
- *? ▸ Raccourcis clavier et souris…* liste toutes les touches et les gestes du plan de
  travail (EX-368).
  **À vérifier** : Ctrl+Maj+D pose bien le montage habituel.

### v1.336.0 — Suppr dans les process n'efface plus le dessin

- Avec les process, les montages ou la bibliothèque ouverts, **Suppr** effaçait la
  forme sélectionnée sur le plan, caché à ce moment-là, sans rien dire. Coller,
  Dupliquer, Centrer et les autres commandes du dessin agissaient de même. Elles sont
  grisées tant que le plan n'est pas visible (EX-369).
  **À vérifier** : rien de particulier. Refermer le panneau rend toutes les commandes.

### v1.337.0 — un document ouvert se voit tout de suite

- *Nouveau*, *Ouvrir…*, *Documents récents* et *Onglets fermés…* ouvraient leur onglet
  derrière les process, les montages ou la bibliothèque, sans rien montrer. Ils
  referment maintenant le panneau, qui demande d'abord s'il y a des modifications à
  garder (EX-370).
- Importer un dessin depuis les process referme aussi le magasin d'outils, qui restait
  affiché à côté du dessin (EX-370).
  **À vérifier** : rien de particulier. Changer d'onglet ne referme pas le panneau.

### v1.338.0 — Annuler garde la forme sélectionnée

- Après Ctrl+Z ou Ctrl+Y, plus rien n'était sélectionné et les réglages se vidaient :
  il fallait rechercher la forme pour continuer. La forme que l'on vient de retrouver
  ou de modifier est maintenant sélectionnée, avec tout son groupe (EX-371).
  **À vérifier** : après un Ctrl+Z, Suppr et les flèches agissent sur cette forme.

### v1.339.0 — une valeur tapée compte, même sans Entrée

- **Important.** Taper une cote puis enregistrer ou exporter aussitôt, sans valider par
  Entrée, gardait **l'ancienne cote**, alors que le champ montrait la nouvelle. La
  valeur tapée est maintenant appliquée avant tout raccourci, tout clic ailleurs et la
  fermeture de la fenêtre (EX-372).
- Fermer les process juste après avoir tapé une valeur la perdait sans rien demander :
  TauDrive propose maintenant de l'enregistrer (EX-372).
  **À vérifier** : si une pièce a été gravée à une cote différente de celle qui avait
  été tapée, ce défaut peut en être la cause. Rouvrir le fichier et contrôler la cote.

### v1.340.0 — déposer un fichier sur la fenêtre, « Ouvrir avec TauDrive »

- Un fichier glissé depuis l'explorateur sur la fenêtre s'ouvre : un `.taudrive` dans un
  onglet, un dessin (DXF, PDF, AI, EPS, PS, SVG, CDR) par le dialogue d'import habituel.
  Le fichier d'origine reste à sa place (EX-373).
- « Ouvrir avec TauDrive » dans l'explorateur lançait le programme sans le fichier : il
  l'ouvre maintenant (EX-373).
- Régler X sur plusieurs formes ne touche plus du tout à Y, et inversement (EX-374).
  **À vérifier** : glisser un DXF de l'atelier sur la fenêtre, et ouvrir un `.taudrive`
  par un clic droit, *Ouvrir avec*.

### v1.341.0 — trajectoires gardées en mémoire : contrôlées champ par champ

- TauDrive garde les trajectoires déjà calculées pour aller vite. Chaque réglage a été
  vérifié : le changer refait bien le calcul. Un seul repère interne manquait, sans
  effet sur aucune gravure ; il est ajouté (EX-375).
- *Dupliquer* et *Supprimer* disent « rien de sélectionné » au lieu de se taire (EX-375).
  **À vérifier** : rien de particulier.

### v1.342.0 — un process corrigé se signale dans les dessins qui l'emploient

- Corriger un process dans le gestionnaire ne change pas les dessins qui l'emploient
  déjà : chacun garde ses réglages. Rien ne le disait, et l'ancien réglage partait à la
  gravure. La vérification avant export l'indique maintenant, par exemple « puissance
  40 % au lieu de 80 % » (EX-376).
- *Forme ▸ Reprendre les process de la bibliothèque* remet les formes sélectionnées, ou
  toutes s'il n'y a pas de sélection, aux réglages actuels. Ctrl+Z l'annule (EX-376).
  **À vérifier** : exporter un ancien dessin et lire si la remarque apparaît. Elle
  n'empêche pas d'exporter.

### v1.343.0 — changer la quantité ne touche plus au numéro de série

- Panneau *Travail* : ses quatre champs se réécrivaient ensemble. Sur un travail ouvert
  avec un premier numéro au-delà de 99 999 999, ou un pas au-delà de 9999, changer la
  quantité ou le nom changeait aussi le numéro gravé. Chaque champ n'applique plus que
  lui-même (EX-377).
- *Premier n°* accepte maintenant jusqu'à 2 000 000 000 (EX-377).
- Un texte aplati à l'extrême sur un seul axe revenait à sa pleine largeur à la
  réouverture du fichier. Il se relit tel quel (EX-378).
  **À vérifier** : saisir un premier numéro à neuf ou dix chiffres, changer la quantité,
  et lire l'aperçu « n° … → … » sous les champs.

### v1.344.0 — vérification et écriture des gros travaux plus rapides

- La vérification avant export d'un travail oscillé prend environ 30 % de temps en
  moins : la longueur et les virages sont mesurés par le moteur Rust (EX-379).
- Le corps des fichiers ISO d'un gros travail s'écrit deux fois plus vite (0,6 s à 0,3 s
  pour deux millions de points). Les fichiers sont identiques (EX-379).
  **À vérifier** : exporter un travail avec oscillation ; la durée annoncée ne doit pas
  avoir changé.

### v1.345.0 — deux fenêtres ne s'effacent plus leurs process

- Avec deux TauDrive ouverts, enregistrer un process dans l'un effaçait, sans le dire,
  ceux que l'autre avait enregistrés entre-temps. Les changements des deux sont
  maintenant gardés, et un message dit ce qui vient de l'autre fenêtre (EX-380).
- Un process modifié dans les deux fenêtres reste en double : le vôtre sous son nom,
  l'autre sous un nom libre, « Laiton 2 » par exemple (EX-380).
- Même règle pour les préréglages de code (EX-380).
  **À vérifier** : ouvrir deux TauDrive, enregistrer un process différent dans chacun,
  et retrouver les deux dans le gestionnaire.

### v1.346.0 — un code à barres en négatif est signalé

- Un Code 39, Code 128 ou EAN-13 encadré et hachuré sort en négatif : le fond est gravé,
  les barres non. La plupart des lecteurs ne le lisent pas. La vérification avant export
  le dit maintenant, sans empêcher d'exporter (EX-381).
- Rien ne change pour les DataMatrix et les QR, qui se lisent en négatif (EX-381).
  **À vérifier** : si vous gravez des codes à barres en négatif, essayer votre lecteur
  sur une pièce. Sur une matière que le laser éclaircit, le négatif est le bon choix.

### v1.347.0 — un dessin supprimé de la bibliothèque va à la corbeille

- *Supprimer*, dans la bibliothèque de dessins, effaçait le fichier pour de bon. Il va
  maintenant à la corbeille de Windows. Sur un partage réseau ou une clé, sans
  corbeille, une seconde question demande avant d'effacer définitivement (EX-382).
- Renommer un dessin à peine choisi échouait, parce que l'aperçu le lisait encore
  (EX-382).
- Après *Renommer* ou *Déplacer*, le dessin reste choisi dans la liste. Taper « plan.dxf »
  ne donne plus « plan.dxf.dxf » (EX-382).
  **À vérifier** : supprimer un dessin d'essai de la bibliothèque, puis le retrouver dans
  la corbeille. Si la bibliothèque est sur un partage, la seconde question doit venir.

### v1.348.0 — la fenêtre tient sur un petit écran

- La fenêtre de dessin ne descendait pas sous 1 300 points de large environ : elle
  débordait d'un écran de 1366 grossi à 125 %. Les panneaux fermés ne comptent plus dans
  sa taille minimale (EX-384). Ouverts, la bibliothèque et les montages restent larges.
- Les essais automatiques de TauDrive écrivaient dans la bibliothèque de dessins du poste
  où on les lançait. Ils n'y touchent plus (EX-383).
  **À vérifier** : sur un petit écran, réduire la fenêtre de dessin. Tous les boutons
  utiles doivent rester accessibles.

### v1.349.0 — bibliothèque et montages sur un petit écran

- La bibliothèque de dessins et le gestionnaire de montages tiennent maintenant, eux
  aussi, sur un écran de 1366 grossi à 125 %. Les huit boutons de la bibliothèque sont sur
  deux rangées (EX-385).
- Quelques infobulles et messages montraient des astérisques de mise en forme : retirés.
  **À vérifier** : les boutons de la bibliothèque ont changé de place, sans changer de
  rôle.

### v1.350.0 — reprendre une archive ne double plus les dessins

- Importer deux fois la même archive de réglages ajoutait chaque dessin une seconde fois
  (« plan-02 »). Un dessin identique n'entre plus, et le message dit combien étaient déjà
  là (EX-386).
- Après 999 exports du même nom, chaque nouvel export écrasait le même dossier « -999 ».
  La numérotation continue maintenant sans limite (EX-386).
- Même correction dans la bibliothèque de dessins, où le millième dessin du même nom
  écrasait le premier (EX-386).
  **À vérifier** : rien de particulier.

### v1.351.0 — l'export en morceaux se suit et s'arrête

- Pendant *Exporter en morceaux*, la barre avance morceau par morceau. Avec une seule
  pièce, elle restait à zéro et *Annuler* n'avait aucun effet (EX-387).
- Arrêté au milieu d'une pièce, l'export retire ce que cette pièce avait écrit. Les pièces
  déjà entières restent (EX-387).
  **À vérifier** : rien de particulier.

### v1.352.0 — le panneau de process n'est plus recouvert

- En mode simple, une barre d'onglets « Formes / Lot et série » restait posée au milieu du
  panneau *Process laser*, par-dessus les réglages. Elle a disparu (EX-389).
- Dans la vérification avant export, chaque remarque n'a plus qu'une seule puce (EX-389).
- L'autotest efface ses dossiers d'essai. Il en laissait une dizaine dans le dossier
  temporaire à chaque passage (EX-388).
  **À vérifier** : au lancement, le panneau *Process laser* se lit en entier. En mode
  expert, l'onglet *Lot et série* est toujours là, sous la liste des formes.

### v1.353.0 — une interface plus nette

- Dans la liste des formes, l'œil, la copie et la corbeille étaient coupés en bas. Ils se
  voient en entier (EX-390).
- Les listes déroulantes ont une vraie flèche, et les cases cochées une vraie coche, au
  lieu d'un petit rectangle et d'un carré plein (EX-390).
- La fenêtre du menu contextuel de Windows avait perdu ses apostrophes (EX-390).
- *Dossiers par défaut* montre le vrai dossier de la bibliothèque et de l'archive quand
  aucun n'est réglé (EX-390).
  **À vérifier** : l'aspect général, dans le thème que vous utilisez.

### v1.354.0 — la sélection multiple répond tout de suite

- Après un collage, une duplication ou un import de plusieurs formes, le panneau
  *Process laser* règle aussitôt l'ensemble. Il affichait « Aucune forme sélectionnée »
  tant qu'on n'avait pas cliqué l'une d'elles (EX-391).
- Choisir beaucoup de formes hachurées ne fige plus la fenêtre : sur 200 textes, chaque
  Ctrl+clic coûtait une demi-seconde. La longueur et la durée du lot s'affichent un
  instant après (EX-392).
  **À vérifier** : dupliquer plusieurs formes, puis changer leur process sans recliquer.

### v1.355.0 — les grandes plaques ne figent plus

- Dupliquer 360 formes prend moins d'une seconde, au lieu de 17. Annuler, refaire et
  changer d'onglet sont aussi plus rapides (EX-393).
- Déplacer beaucoup de formes à la fois, aux flèches ou à la souris, est immédiat (EX-393).
- Une forme cliquée sur le plan est surlignée dans la liste des formes, qui défile
  jusqu'à elle (EX-394).
- Ctrl+clic sur la seule ligne choisie la désélectionne aussi sur le plan (EX-394).
- En thème clair, le nom d'une ligne surlignée se lit enfin : blanc sur bleu (EX-394).
  **À vérifier** : cliquer des formes sur le plan et suivre leur ligne dans la liste.

### v1.356.0 — annuler sans attendre

- Annuler, refaire et dupliquer réemploient les calculs déjà faits. Sur un dessin séparé
  en 400 morceaux, annuler prend 1,4 s au lieu de 3,9 (EX-396).
- *Combiner* prévient quand l'épaisseur de trait ou le cadre de la première forme
  remplace ceux des autres. Il ne le disait que pour la process (EX-395).
  **À vérifier** : décombiner un dessin importé, le combiner de nouveau, puis annuler.

### v1.357.0 — épaissir sans se faire piéger

- Une épaisseur de trait tapée trop grande — 50 au lieu de 0,5 — sur un dessin importé
  figeait la fenêtre pendant des minutes. TauDrive annonce maintenant l'attente et demande
  avant de calculer. Refuser rend au champ sa valeur (EX-397).
- Épaissir un gros dessin va environ une fois et demie plus vite, et grave exactement la
  même chose (EX-397).
  **À vérifier** : taper une grande épaisseur sur un dessin importé, puis annuler.

### v1.358.0 — gravé cinq fois au même endroit : c'est dit

- Une grande forme hachurée qui a aussi une épaisseur de trait peut se graver plusieurs fois
  au même endroit : au pas de 0,02 mm et à 0,1 mm d'épaisseur, un carré de 20 mm se grave une
  fois, un carré de 30 mm cinq fois. Le contrôle avant export le signale maintenant, avec le
  nombre de fois. La gravure, elle, n'a pas changé (EX-398).
- Resserrer le pas de hachurage, ou changer la process, d'un dessin au trait épaissi demande
  confirmation quand le calcul sera long (EX-398).
  **À vérifier** : *Vérifier avant l'export* sur une grande forme pleine au trait épaissi.

### v1.359.0 — les contours numérisés

- Épaissir un contour numérisé, un peu bruité, était très lent : huit mille points passent de
  dix à deux secondes, et la gravure est exactement la même (EX-399).
- Un contour très bruité pouvait déclencher une erreur à l'épaississement ou au remplissage en
  anneaux. Il se calcule maintenant normalement (EX-399).
  **À vérifier** : épaissir un dessin vectorisé depuis un scan.

### v1.360.0 — ce qui est trop fin ne disparaît plus sans un mot

- Un décalage de contour peut effacer les parties les plus fines d'un dessin, ou refermer ses
  jours les plus étroits. Le contrôle avant export les compte maintenant (EX-400).
- Il compte aussi les parties que le retrait de hachurage laisse vides, et celles où aucune
  rangée ne passe quand le contour n'est pas gravé (EX-400).
- La gravure, elle, n'a pas changé.
  **À vérifier** : *Vérifier avant l'export* sur un logo à traits fins, avec un décalage négatif.
