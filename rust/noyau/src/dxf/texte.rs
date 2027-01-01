//! TEXT et MTEXT en contours, dans les unités du dessin.

use super::entites::{Texte, TexteMultiple};
use super::fichier::Dessin;
use super::maths::{v3, Ocs, M44, V3};
use crate::geom::Polyligne;
use crate::polices::Polices;
use crate::rapport::Rapport;
use crate::Resultat;

/// Le nom de police d'un style : le fichier s'il est TrueType, sinon le
/// nom du style.
fn police(d: &Dessin, style: &str) -> String {
    // un texte sans style prend le style « Standard » du dessin
    let style = if style.is_empty() { "Standard" } else { style };
    let fichier = d.styles.get(&style.to_lowercase()).map_or("", |s| s.as_str());
    let bas = fichier.to_lowercase();
    if [".ttf", ".ttc", ".otf"].iter().any(|s| bas.ends_with(s)) {
        let nom = fichier.rsplit(['/', '\\']).next().unwrap_or(fichier);
        return nom[..nom.len() - 4].to_string();
    }
    style.to_string()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Colonne {
    Gauche,
    Centre,
    Droite,
}

#[derive(Clone, Copy, PartialEq)]
enum Rang {
    Base,
    Haut,
    Milieu,
    Bas,
}

/// Comment s'écrit un morceau de texte.
#[derive(Clone, PartialEq, Debug)]
struct Lettrage {
    hauteur: f64,
    largeur: f64,
    penche: f64,
    /// Au-dessus de la ligne de base.
    hausse: f64,
    /// Nom et graisse ; rien, celle du style.
    police: Option<(String, String)>,
    /// Rien, selon l'ancrage.
    aligne: Option<Colonne>,
}

impl Lettrage {
    fn new(hauteur: f64) -> Lettrage {
        Lettrage { hauteur, largeur: 1.0, penche: 0.0, hausse: 0.0, police: None, aligne: None }
    }
}

type Morceau = (String, Lettrage);
type Ligne = Vec<Morceau>;

/// L'empilement `\S…;` lu en `i` : dessus, dessous, suite.
fn empile(c: &[char], mut i: usize) -> (String, Option<String>, usize) {
    let (mut haut, mut bas) = (String::new(), None::<String>);
    while i < c.len() && c[i] != ';' {
        let mut k = c[i];
        if k == '\\' && i + 1 < c.len() {
            i += 1;
            k = c[i];
        } else if bas.is_none() && matches!(k, '^' | '/' | '#') {
            bas = Some(String::new());
            i += 1;
            continue;
        }
        bas.as_mut().unwrap_or(&mut haut).push(k);
        i += 1;
    }
    (haut.trim().into(), bas.map(|b| b.trim().into()), i + 1)
}

/// Un nombre lu en `i`, s'il multiplie (`x`), et la suite.
fn nombre(c: &[char], mut i: usize) -> Option<(f64, bool, usize)> {
    while c.get(i).is_some_and(|k| k.is_whitespace()) {
        i += 1;
    }
    let debut = i;
    if matches!(c.get(i), Some('+' | '-')) {
        i += 1;
    }
    let chiffres = |mut j: usize| {
        while c.get(j).is_some_and(char::is_ascii_digit) {
            j += 1;
        }
        j
    };
    let entier = chiffres(i);
    let mut fin = entier;
    if c.get(entier) == Some(&'.') {
        fin = chiffres(entier + 1);
        if fin == entier + 1 && entier == i {
            return None;
        }
    }
    if fin == i {
        return None;
    }
    let v = c[debut..fin].iter().collect::<String>().parse().ok()?;
    let fois = matches!(c.get(fin), Some('x' | 'X'));
    Some((v, fois, fin + fois as usize))
}

fn range(lignes: &mut [Ligne], mot: &mut String, f: &Lettrage) {
    let Some(ligne) = lignes.last_mut().filter(|_| !mot.is_empty()) else { return };
    match ligne.last_mut() {
        // une couleur ne coupe rien
        Some(d) if d.1 == *f => d.0.push_str(mot),
        _ => ligne.push((mot.clone(), f.clone())),
    }
    mot.clear();
}

/// Les lignes d'un MTEXT, en morceaux. Une tolérance empilée se rend en
/// ligne, +0,06/-0,02 ; un seul terme est un exposant ou un indice ; un
/// code inconnu, ou sans sa valeur, est du texte.
fn decoupe(texte: &str, hauteur: f64) -> Vec<Ligne> {
    let c: Vec<char> = texte.replace('\r', "").replace('\n', "\\P").chars().collect();
    let mut forme = Lettrage::new(hauteur);
    let mut pile = Vec::new();
    let mut lignes = vec![Ligne::new()];
    let mut mot = String::new();
    let mut i = 0;
    while i < c.len() {
        let k = c[i];
        i += 1;
        let s = c.get(i).copied();
        match (k, s) {
            ('^', Some(s)) => {
                match s {
                    ' ' => mot.push('^'),
                    'I' => mot.push_str("    "),
                    'J' => {
                        range(&mut lignes, &mut mot, &forme);
                        lignes.push(Ligne::new());
                    }
                    '@'..='_' if s != '\\' => {}
                    _ => {
                        mot.push('^');
                        continue;
                    }
                }
                i += 1;
            }
            ('{', _) => {
                range(&mut lignes, &mut mot, &forme);
                pile.push(forme.clone());
            }
            ('}', _) => {
                range(&mut lignes, &mut mot, &forme);
                forme = pile.pop().unwrap_or(forme);
            }
            ('%', Some('%')) if matches!(c.get(i + 1), Some('c' | 'd' | 'p' | 'C' | 'D' | 'P')) => {
                mot.push(match c[i + 1].to_ascii_lowercase() {
                    'c' => 'Ø',
                    'd' => '°',
                    _ => '±',
                });
                i += 2;
            }
            ('\\', Some(s)) => {
                i += 1;
                let n = if "HWQTACc".contains(s) { nombre(&c, i) } else { None };
                let fin = if "pfF".contains(s) { c[i..].iter().position(|&x| x == ';') } else { None };
                match s {
                    '\\' | '{' | '}' => mot.push(s),
                    'P' | 'N' | 'X' => {
                        range(&mut lignes, &mut mot, &forme);
                        lignes.push(Ligne::new());
                    }
                    '~' => mot.push('\u{a0}'),
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' => {}
                    'S' => {
                        let (haut, bas, suite) = empile(&c, i);
                        i = suite;
                        let Some(bas) = bas else {
                            mot.push_str(&haut);
                            continue;
                        };
                        if !haut.is_empty() && !bas.is_empty() {
                            mot.push_str(&format!("{haut}/{bas}"));
                        } else if !(haut.is_empty() && bas.is_empty()) {
                            range(&mut lignes, &mut mot, &forme);
                            let part = if haut.is_empty() { -0.3 } else { 0.7 };
                            let f = Lettrage { hausse: forme.hauteur * part, ..forme.clone() };
                            lignes.last_mut().into_iter().for_each(|l| l.push((haut.clone() + &bas, f.clone())));
                        }
                    }
                    _ if n.is_some() => {
                        let Some((v, fois, suite)) = n else { continue };
                        range(&mut lignes, &mut mot, &forme);
                        i = suite + (c.get(suite) == Some(&';')) as usize;
                        match s {
                            'Q' => forme.penche = v.clamp(-85.0, 85.0),
                            'H' if v != 0.0 => forme.hauteur = if fois { forme.hauteur } else { 1.0 } * v.abs(),
                            'W' if v != 0.0 => forme.largeur = if fois { forme.largeur } else { 1.0 } * v.abs(),
                            _ => {}
                        }
                    }
                    _ if fin.is_some() => {
                        let Some(fin) = fin else { continue };
                        range(&mut lignes, &mut mot, &forme);
                        let valeur: String = c[i..i + fin].iter().collect();
                        i += fin + 1;
                        if s == 'p' {
                            let suite = valeur.find('q').and_then(|q| valeur[q + 1..].chars().next());
                            if let Some(q) = suite {
                                forme.aligne = match q {
                                    'l' => Some(Colonne::Gauche),
                                    'c' => Some(Colonne::Centre),
                                    'r' => Some(Colonne::Droite),
                                    _ => None,
                                };
                            }
                            continue;
                        }
                        let mut traits = valeur.split('|');
                        let nom = traits.next().unwrap_or("").trim().to_string();
                        // une police à traits d'AutoCAD garde celle du style
                        if !nom.to_lowercase().ends_with(".shx") {
                            let traits: Vec<&str> = traits.collect();
                            let gras = if traits.contains(&"b1") { " Bold" } else { "" };
                            let italique = if traits.contains(&"i1") { " Italic" } else { "" };
                            forme.police = (!nom.is_empty()).then(|| (nom, format!("{gras}{italique}")));
                        }
                    }
                    'H' | 'W' | 'Q' | 'T' | 'A' | 'C' | 'c' if c.get(i) == Some(&';') => i += 1,
                    _ => mot.extend(['\\', s]),
                }
            }
            ('\t', _) => mot.push_str("    "),
            (k, _) if k >= ' ' => mot.push(k),
            _ => {}
        }
    }
    range(&mut lignes, &mut mot, &forme);
    lignes
}

/// Une ligne trop longue, coupée à ses espaces comme le fait la CAO.
fn habille(ligne: Ligne, limite: f64, mesure: &mut dyn FnMut(&Morceau) -> Resultat<f64>) -> Resultat<Vec<Ligne>> {
    let mut somme = |l: &[Morceau]| l.iter().try_fold(0.0, |t, m| Ok::<f64, crate::Erreur>(t + mesure(m)?));
    if !(limite > 0.0) || somme(&ligne)? <= limite * 1.001 {
        return Ok(vec![ligne]);
    }
    let (mut lignes, mut courante, mut large) = (Vec::new(), Ligne::new(), 0.0);
    let (mut vide, mut mot) = (Ligne::new(), Ligne::new());
    let mut pose = |vide: &mut Ligne, mot: &mut Ligne, courante: &mut Ligne| -> Resultat<()> {
        let (lv, lm) = (somme(vide)?, somme(mot)?);
        if courante.iter().any(|m| !m.0.trim_matches(' ').is_empty()) && large + lv + lm > limite * 1.001 {
            lignes.push(std::mem::take(courante));
            vide.clear();
            large = 0.0;
        } else {
            courante.append(vide);
            large += lv;
        }
        courante.append(mot);
        large += lm;
        Ok(())
    };
    for (texte, f) in ligne {
        let mut reste = texte.as_str();
        while let Some(premier) = reste.chars().next() {
            let blanc = premier == ' ';
            let fin = reste.find(|k| (k == ' ') != blanc).unwrap_or(reste.len());
            let bout = (reste[..fin].to_string(), f.clone());
            reste = &reste[fin..];
            if !blanc {
                mot.push(bout);
                continue;
            }
            if !mot.is_empty() {
                pose(&mut vide, &mut mot, &mut courante)?;
            }
            vide.push(bout);
        }
    }
    if !mot.is_empty() {
        pose(&mut vide, &mut mot, &mut courante)?;
    }
    lignes.push(courante);
    Ok(lignes)
}

struct Pose {
    lignes: Vec<Ligne>,
    hauteur: f64,
    interligne: f64,
    /// Un pas fixe, quelle que soit la hauteur des lettres.
    fixe: bool,
    /// Largeur où couper les lignes ; 0, jamais.
    limite: f64,
    colonne: Colonne,
    rang: Rang,
    /// Milieu compté sur les capitales seules (TEXT).
    simple: bool,
    /// Les deux axes du texte et son origine, dans le plan du dessin.
    axes: (V3, V3),
    ou: V3,
}

/// `m` : la matrice du bloc étiré qui porte le texte, s'il y en a une.
fn pose(
    mut p: Pose,
    style: &str,
    m: Option<&M44>,
    mut tolerance: f64,
    polices: &mut Polices,
    r: &mut Rapport,
) -> Resultat<Vec<Polyligne>> {
    if let Some(m) = m {
        p.axes = (m.dir(p.axes.0), m.dir(p.axes.1));
        p.ou = m.pt(p.ou);
        tolerance /= m.etirement();
    }
    let mut specs: Vec<(Option<(String, String)>, String)> = Vec::new();
    for (_, f) in p.lignes.iter().flatten() {
        if specs.iter().any(|s| s.0 == f.police) {
            continue;
        }
        let (nom, graisse) = f.police.as_ref().map_or((style, ""), |(n, g)| (n, g));
        let (spec, exacte) = polices.variante(nom, graisse)?;
        if !exacte {
            Rapport::compte(&mut r.substitutions, nom);
        }
        specs.push((f.police.clone(), spec));
    }
    let spec = |f: &Lettrage| specs.iter().find(|s| s.0 == f.police).map_or("", |s| s.1.as_str());
    let mut mesure = |(t, f): &Morceau| Ok(polices.largeur(t, f.hauteur, spec(f), false)? * f.largeur);
    let mut lignes = Vec::new();
    for l in p.lignes {
        lignes.extend(habille(l, p.limite, &mut mesure)?);
    }
    let mut largeurs = Vec::new();
    for l in &lignes {
        largeurs.push(l.iter().map(&mut mesure).collect::<Resultat<Vec<f64>>>()?);
    }
    let sommes: Vec<f64> = largeurs.iter().map(|l| l.iter().sum()).collect();
    let mut bloc = sommes.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if lignes.iter().flatten().any(|m| m.1.aligne.is_some()) {
        bloc = bloc.max(p.limite); // un alignement demandé se compte dans la colonne
    }
    let hauts: Vec<f64> = lignes
        .iter()
        .map(|l| l.iter().map(|m| m.1.hauteur).reduce(f64::max).unwrap_or(p.hauteur))
        .collect();
    let mut bases = vec![0.0];
    for h in &hauts[1..] {
        bases.push(bases[bases.len() - 1] - p.interligne * if p.fixe { p.hauteur } else { *h });
    }
    let bas = bases[bases.len() - 1] - hauts[hauts.len() - 1] * 0.25;
    let dx = match p.colonne {
        Colonne::Gauche => 0.0,
        Colonne::Centre => -bloc / 2.0,
        Colonne::Droite => -bloc,
    };
    let dy = match p.rang {
        Rang::Base => 0.0,
        Rang::Haut => -hauts[0],
        Rang::Bas => -bas,
        Rang::Milieu if p.simple => -hauts[0] / 2.0,
        Rang::Milieu => -(hauts[0] + bas) / 2.0,
    };
    let (ax, ay) = p.axes;
    let mut out = Vec::new();
    for (i, l) in lignes.iter().enumerate() {
        let mut x0 = match l.first().and_then(|m| m.1.aligne).unwrap_or(p.colonne) {
            Colonne::Gauche => 0.0,
            Colonne::Centre => (bloc - sommes[i]) / 2.0,
            Colonne::Droite => bloc - sommes[i],
        };
        for ((texte, f), avance) in l.iter().zip(&largeurs[i]) {
            if !texte.trim().is_empty() {
                let cisaille = f.penche.to_radians().tan();
                for poly in polices.contours(texte, f.hauteur, spec(f), tolerance, false)? {
                    let place = |(x, y): (f64, f64)| {
                        let (x, y) = (x * f.largeur + y * cisaille + x0 + dx, y + bases[i] + f.hausse + dy);
                        (x * ax.x + y * ay.x + p.ou.x, x * ax.y + y * ay.y + p.ou.y)
                    };
                    out.push(poly.into_iter().map(place).collect());
                }
            }
            x0 += avance;
        }
    }
    Ok(out)
}

/// Codes d'un TEXT : `%%c` Ø, `%%d` °, `%%p` ±, `%%%` %, `%%216` le
/// caractère 216 ; `%%u`, `%%o` et `%%k` soulignent, surlignent ou barrent.
fn codes(texte: &str) -> String {
    let (mut out, mut reste) = (String::new(), texte);
    while let Some(i) = reste.find("%%") {
        out.push_str(&reste[..i]);
        let suite = &reste[i + 2..];
        let numero = suite
            .get(..3)
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| *n >= 32);
        let court = match suite.as_bytes().first().map(u8::to_ascii_lowercase) {
            Some(b'c') => Some("Ø"),
            Some(b'd') => Some("°"),
            Some(b'p') => Some("±"),
            Some(b'%') => Some("%"),
            Some(b'u' | b'o' | b'k') => Some(""),
            _ => None,
        };
        if let Some(n) = numero {
            out.push(char::from(n));
            reste = &suite[3..];
        } else if let Some(c) = court {
            out.push_str(c);
            reste = &suite[1..];
        } else {
            // `%%` sans suite connue : un pas de plus, et on relit
            out.push('%');
            reste = &reste[i + 1..];
        }
    }
    out + reste
}

pub fn simple(
    d: &Dessin,
    x: &Texte,
    m: Option<&M44>,
    tol: f64,
    polices: &mut Polices,
    r: &mut Rapport,
) -> Resultat<Vec<Polyligne>> {
    let texte = codes(&x.texte);
    if texte.trim().is_empty() || !(x.hauteur > 0.0) {
        return Ok(Vec::new());
    }
    let colonne = match x.halign {
        2 => Colonne::Droite,
        1 | 4 => Colonne::Centre,
        _ => Colonne::Gauche,
    };
    let rang = match (x.halign, x.valign) {
        (4, _) | (_, 2) => Rang::Milieu,
        (_, 1) => Rang::Bas,
        (_, 3) => Rang::Haut,
        _ => Rang::Base,
    };
    // hors gauche / ligne de base, c'est le second point qui compte
    let second = x.second.filter(|_| (x.halign != 0 || x.valign != 0) && x.halign != 3 && x.halign != 5);
    let ou = second.unwrap_or(x.insertion);
    // un texte en miroir (2 à l'envers, 4 tête en bas), ou posé sur un plan
    // retourné : celui d'un bloc en miroir
    let o = Ocs::new(x.ext);
    let ax = V3::angle(x.rotation.to_radians());
    let ay = v3(-ax.y, ax.x, 0.0);
    let axes = (
        o.monde(if x.miroir & 2 != 0 { -ax } else { ax }),
        o.monde(if x.miroir & 4 != 0 { -ay } else { ay }),
    );
    let p = Pose {
        lignes: vec![vec![(
            texte,
            Lettrage {
                largeur: if x.largeur > 0.0 { x.largeur } else { 1.0 },
                penche: x.oblique,
                ..Lettrage::new(x.hauteur)
            },
        )]],
        hauteur: x.hauteur,
        interligne: 1.667,
        fixe: false,
        limite: 0.0,
        colonne,
        rang,
        simple: true,
        axes,
        ou: o.monde(ou),
    };
    pose(p, &police(d, &x.style), m, tol, polices, r)
}

pub fn multiple(
    d: &Dessin,
    x: &TexteMultiple,
    m: Option<&M44>,
    tol: f64,
    polices: &mut Polices,
    r: &mut Rapport,
) -> Resultat<Vec<Polyligne>> {
    if !(x.hauteur > 0.0) {
        return Ok(Vec::new());
    }
    let lignes = decoupe(&x.texte, x.hauteur);
    if lignes.iter().flatten().all(|m| m.0.trim().is_empty()) {
        return Ok(Vec::new());
    }
    let colonne = match x.ancrage % 3 {
        1 => Colonne::Gauche,
        0 => Colonne::Droite,
        _ => Colonne::Centre,
    };
    let rang = match x.ancrage {
        ..=3 => Rang::Haut,
        7.. => Rang::Bas,
        _ => Rang::Milieu,
    };
    // le point et la direction d'un MTEXT sont déjà ceux du dessin, l'angle
    // seul est celui du plan
    let o = Ocs::new(x.ext);
    let direction = x.direction.filter(|v| v.x.hypot(v.y) > 1e-12);
    let axes = if o.transforme {
        let tourne = x.rotation.map(|a| o.monde(V3::angle(a.to_radians())));
        let ax = x.direction.map(|d| d.unite(1.0)).or(tourne).unwrap_or(v3(1.0, 0.0, 0.0));
        (ax, o.uz.cross(ax))
    } else {
        // la direction, quand elle est donnée, l'emporte sur l'angle
        let a = direction.map_or(x.rotation.unwrap_or(0.0).to_radians(), |v| v.y.atan2(v.x));
        (V3::angle(a), v3(-a.sin(), a.cos(), 0.0))
    };
    let p = Pose {
        lignes,
        hauteur: x.hauteur,
        interligne: 1.667 * x.interligne,
        fixe: x.pas_fixe,
        limite: x.largeur,
        colonne,
        rang,
        simple: false,
        axes,
        ou: x.insertion,
    };
    pose(p, &police(d, &x.style), m, tol, polices, r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nu(t: &str) -> Vec<String> {
        decoupe(t, 2.0).iter().map(|l| l.iter().map(|m| m.0.as_str()).collect()).collect()
    }

    #[test]
    fn codes_d_un_texte() {
        assert_eq!(codes("%%C10 %%p0,1 90%%d %%uA%%u 5%%% %%216 %%x %%999"), "Ø10 ±0,1 90° A 5% Ø %%x %%999");
    }

    #[test]
    fn codes_retires() {
        assert_eq!(nu(r"{\fArial|b0;%%c10}\PH7"), ["Ø10", "H7"]);
        assert_eq!(nu(r"10\S+0,06#+0,02;"), ["10+0,06/+0,02"]);
        assert_eq!(nu(r"a\H2x;b \\ 5%"), [r"ab \ 5%"]);
    }

    #[test]
    fn mtext_sans_perte() {
        assert_eq!(nu(r"20\S+0,06^+0,02;"), ["20+0,06/+0,02"]);
        assert_eq!(nu(r"a\~b; c"), ["a\u{a0}b; c"]);
        assert_eq!(nu(r"{\H0.7x;\S1#2;} #3\PC:\Temp"), ["1/2 #3", r"C:\Temp"]);
    }

    #[test]
    fn mtext_lettrage() {
        let l = decoupe(r"a{\H0.5x;\fArial|b1;b\C1;c}d\pqc;", 2.0);
        assert_eq!(l[0].len(), 3);
        assert_eq!(l[0][1].0, "bc");
        assert_eq!((l[0][1].1.hauteur, l[0][2].1.hauteur), (1.0, 2.0));
        assert_eq!(l[0][1].1.police, Some(("Arial".into(), " Bold".into())));
    }

    #[test]
    fn mtext_habille() {
        let l = decoupe("un deux trois", 2.0).remove(0);
        let mut mesure = |m: &Morceau| Ok(m.0.chars().count() as f64);
        let r = habille(l, 8.0, &mut mesure).unwrap();
        let r: Vec<String> = r.iter().map(|l| l.iter().map(|m| m.0.as_str()).collect()).collect();
        assert_eq!(r, ["un deux", "trois"]);
    }
}
