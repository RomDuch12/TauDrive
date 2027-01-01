//! Lecture SVG. Portage de `svgread.py` : l'axe Y descend, l'unité est
//! dans `width`/`viewBox`, l'arc se donne par son point d'arrivée.

use crate::geom::{cubique, Point, Polyligne};
use crate::nombres::{mesure_seule, mesures, nombres, nombres_arc};
use crate::polices::{eleve, Polices};
use crate::trace::{applique, compose, Matrice, IDENTITE};
use crate::{Erreur, Resultat};
use roxmltree::Node;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::{PI, TAU};

const PX_MM: f64 = 25.4 / 96.0;

#[derive(Default)]
pub struct RapportSvg {
    pub echelle_mm: f64,
    pub textes: usize,
    pub images: usize,
    pub usages: usize,
    /// Éléments sans trait ni remplissage, laissés de côté.
    pub invisibles: usize,
    /// Tracés cachés par une découpe, et tracés qui en dépassent.
    pub rognes: usize,
    pub depassent: usize,
    pub substitutions: BTreeMap<String, usize>,
    pub avertissement: Option<String>,
}

fn unite_mm(u: &str) -> f64 {
    match u {
        "mm" => 1.0,
        "cm" => 10.0,
        "q" => 0.25,
        "in" => 25.4,
        "pt" => 25.4 / 72.0,
        "pc" => 25.4 / 6.0,
        // la police par défaut fait 16 pixels
        "em" | "rem" => 16.0 * PX_MM,
        "ex" => 8.0 * PX_MM,
        _ => PX_MM,
    }
}

fn longueur_mm(v: &str) -> f64 {
    let t = v.trim().to_lowercase();
    if t.is_empty() || t.ends_with('%') {
        return 0.0;
    }
    let u = &t[t.trim_end_matches(|c: char| c.is_ascii_lowercase()).len()..];
    nombres(&t).first().map_or(0.0, |n| n * unite_mm(u))
}

/// Nombre de cordes pour suivre un arc à la tolérance voulue.
pub fn pas_arc(rayon: f64, balayage: f64, tolerance: f64) -> usize {
    let (r, b) = (rayon.abs(), balayage.abs());
    if !(r > 0.0 && b > 0.0) || (r + b).is_infinite() {
        return 12;
    }
    let e = tolerance.max(1e-9);
    if e >= r {
        return 12;
    }
    let theta = 2.0 * (1.0 - e / r).clamp(-1.0, 1.0).acos();
    if theta <= 1e-9 {
        return 720;
    }
    ((b / theta) as usize + 1).clamp(12, 720)
}

fn transformation(texte: &str) -> Matrice {
    let mut m = IDENTITE;
    let mut reste = texte;
    const NOMS: [&str; 6] = ["matrix", "translate", "scale", "rotate", "skewX", "skewY"];
    while let Some(ouvre) = reste.find('(') {
        let avant = reste[..ouvre].trim_end();
        let Some(ferme) = reste[ouvre..].find(')') else { break };
        let v = nombres(&reste[ouvre + 1..ouvre + ferme]);
        let nom = NOMS.iter().find(|n| avant.ends_with(**n)).copied().unwrap_or("");
        reste = &reste[ouvre + ferme + 1..];
        let g = |i: usize, defaut: f64| v.get(i).copied().unwrap_or(defaut);
        let t = match nom {
            "matrix" if v.len() >= 6 => [v[0], v[1], v[2], v[3], v[4], v[5]],
            "translate" => [1.0, 0.0, 0.0, 1.0, g(0, 0.0), g(1, 0.0)],
            "scale" => [g(0, 1.0), 0.0, 0.0, g(1, g(0, 1.0)), 0.0, 0.0],
            "rotate" => {
                let (s, c) = g(0, 0.0).to_radians().sin_cos();
                let t = [c, s, -s, c, 0.0, 0.0];
                if v.len() >= 3 {
                    compose(compose([1.0, 0.0, 0.0, 1.0, -v[1], -v[2]], t), [1.0, 0.0, 0.0, 1.0, v[1], v[2]])
                } else {
                    t
                }
            }
            "skewX" => [1.0, 0.0, g(0, 0.0).to_radians().tan(), 1.0, 0.0, 0.0],
            "skewY" => [1.0, g(0, 0.0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            _ => continue,
        };
        // elles s'écrivent de gauche à droite et s'appliquent à rebours
        m = compose(t, m);
    }
    m
}

// --- chemins ---------------------------------------------------------------

/// Les polylignes d'un attribut `d`, dans les unités du document.
pub fn chemin(d: &str, tolerance: f64) -> Vec<Polyligne> {
    const CMD: &str = "MmLlHhVvCcSsQqTtAaZz";
    let mut out = Vec::new();
    let mut courant: Polyligne = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    let mut debut = (0.0, 0.0);
    let mut prec_c: Option<Point> = None;
    let mut prec_q: Option<Point> = None;

    let mut reste = d;
    while let Some(i) = reste.find(|c| CMD.contains(c)) {
        let commande = reste.as_bytes()[i];
        let suite = &reste[i + 1..];
        let fin = suite.find(|c| CMD.contains(c)).unwrap_or(suite.len());
        let lit = if matches!(commande, b'A' | b'a') { nombres_arc } else { nombres };
        let args = lit(&suite[..fin]);
        reste = &suite[fin..];
        if matches!(commande, b'Z' | b'z') {
            if courant.len() >= 2 {
                if courant.first() != courant.last() {
                    courant.push(courant[0]);
                }
                out.push(std::mem::take(&mut courant));
            }
            courant.clear();
            (x, y) = debut;
            prec_c = None;
            prec_q = None;
            continue;
        }
        let relatif = commande.is_ascii_lowercase();
        let mut c = commande.to_ascii_uppercase();
        let mut k = 0;
        while k < args.len() {
            let a = &args[k..];
            let besoin = match c {
                b'M' | b'L' | b'T' => 2,
                b'H' | b'V' => 1,
                b'C' => 6,
                b'S' | b'Q' => 4,
                _ => 7,
            };
            if a.len() < besoin {
                break;
            }
            k += besoin;
            // `S` et `T` ne reflètent que la courbe qui les précède aussitôt
            if !matches!(c, b'C' | b'S') {
                prec_c = None;
            }
            if !matches!(c, b'Q' | b'T') {
                prec_q = None;
            }
            if c != b'M' && courant.is_empty() {
                courant.push((x, y)); // après un `Z` sans `M`
            }
            let p = |i: usize| if relatif { (x + a[i], y + a[i + 1]) } else { (a[i], a[i + 1]) };
            match c {
                b'M' => {
                    (x, y) = p(0);
                    if courant.len() >= 2 {
                        out.push(std::mem::take(&mut courant));
                    }
                    courant = vec![(x, y)];
                    debut = (x, y);
                    c = b'L'; // les paires suivantes d'un M sont des L
                }
                b'L' => {
                    (x, y) = p(0);
                    courant.push((x, y));
                }
                b'H' => {
                    x = if relatif { x + a[0] } else { a[0] };
                    courant.push((x, y));
                }
                b'V' => {
                    y = if relatif { y + a[0] } else { a[0] };
                    courant.push((x, y));
                }
                b'C' | b'S' => {
                    let (p1, p2, p3) = if c == b'C' {
                        (p(0), p(2), p(4))
                    } else {
                        (prec_c.map_or((x, y), |q| (2.0 * x - q.0, 2.0 * y - q.1)), p(0), p(2))
                    };
                    courant.extend(cubique((x, y), p1, p2, p3, tolerance));
                    prec_c = Some(p2);
                    prec_q = None;
                    (x, y) = p3;
                }
                b'Q' | b'T' => {
                    let (q, p3) = if c == b'Q' {
                        (p(0), p(2))
                    } else {
                        (prec_q.map_or((x, y), |q| (2.0 * x - q.0, 2.0 * y - q.1)), p(0))
                    };
                    let (p1, p2) = eleve((x, y), q, p3);
                    courant.extend(cubique((x, y), p1, p2, p3, tolerance));
                    prec_q = Some(q);
                    prec_c = None;
                    (x, y) = p3;
                }
                _ => {
                    let p3 = p(5);
                    let arc = arc((x, y), a[0], a[1], a[2], a[3] != 0.0, a[4] != 0.0, p3, tolerance);
                    courant.extend_from_slice(&arc[1..]);
                    prec_c = None;
                    prec_q = None;
                    (x, y) = p3;
                }
            }
        }
    }
    if courant.len() >= 2 {
        out.push(courant);
    }
    out
}

/// Un arc elliptique, discrétisé — annexe F.6 de la norme.
#[allow(clippy::too_many_arguments)]
fn arc(p1: Point, rx: f64, ry: f64, phi: f64, grand: bool, sens: bool, p2: Point, tolerance: f64) -> Polyligne {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-12 || ry < 1e-12 {
        return vec![p1, p2];
    }
    let (sin_p, cos_p) = phi.to_radians().sin_cos();
    let (dx, dy) = ((p1.0 - p2.0) / 2.0, (p1.1 - p2.1) / 2.0);
    let x1p = cos_p * dx + sin_p * dy;
    let y1p = -sin_p * dx + cos_p * dy;
    let lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lam > 1.0 {
        rx *= lam.sqrt();
        ry *= lam.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut f = if den != 0.0 { (num / den).max(0.0).sqrt() } else { 0.0 };
    if grand == sens {
        f = -f;
    }
    let (cxp, cyp) = (f * rx * y1p / ry, -f * ry * x1p / rx);
    let cx = cos_p * cxp - sin_p * cyp + (p1.0 + p2.0) / 2.0;
    let cy = sin_p * cxp + cos_p * cyp + (p1.1 + p2.1) / 2.0;
    let t1 = ((y1p - cyp) / ry).atan2((x1p - cxp) / rx);
    let t2 = ((-y1p - cyp) / ry).atan2((-x1p - cxp) / rx);
    let mut delta = t2 - t1;
    if !sens && delta > 0.0 {
        delta -= TAU;
    } else if sens && delta < 0.0 {
        delta += TAU;
    }
    let pas = pas_arc(rx.max(ry), delta, tolerance);
    (0..=pas)
        .map(|i| {
            let (s, c) = (t1 + delta * i as f64 / pas as f64).sin_cos();
            (cx + rx * c * cos_p - ry * s * sin_p, cy + rx * c * sin_p + ry * s * cos_p)
        })
        .collect()
}

// --- primitives ------------------------------------------------------------

/// Une cote, nue ou avec son unité (« 10mm »), en unités du document.
fn cote(v: Option<&str>, defaut: f64) -> f64 {
    let Some(v) = v else { return defaut };
    if let Some(n) = crate::nombres::flottant(v) {
        return n;
    }
    let t = v.trim().to_lowercase();
    let facteur = match t.get(t.len().saturating_sub(2)..) {
        Some("px") => 1.0,
        Some("pt") => 96.0 / 72.0,
        Some("pc") => 16.0,
        Some("mm") => 96.0 / 25.4,
        Some("cm") => 96.0 / 2.54,
        Some("in") => 96.0,
        _ => return defaut,
    };
    crate::nombres::flottant(&t[..t.len() - 2]).map_or(defaut, |n| n * facteur)
}

/// Largeur et hauteur de la fenêtre : ce que valent cent pour cent.
type Vue = (f64, f64);

/// Les cotes d'une forme, et l'axe où se comptent leurs pourcentages.
const GEOMETRIE: [(&str, u8); 13] = [
    ("x", 0),
    ("width", 0),
    ("cx", 0),
    ("rx", 0),
    ("x1", 0),
    ("x2", 0),
    ("y", 1),
    ("height", 1),
    ("cy", 1),
    ("ry", 1),
    ("y1", 1),
    ("y2", 1),
    ("r", 2),
];

fn part(vue: Vue, axe: u8) -> f64 {
    match axe {
        0 => vue.0,
        1 => vue.1,
        _ => vue.0.hypot(vue.1) / 2f64.sqrt(),
    }
}

/// Une longueur CSS en unités du document, ou rien si elle est illisible.
/// `taille` : le corps, pour `em` ; `part` : ce que valent cent pour cent.
fn mesure(v: &str, taille: f64, part: f64) -> Option<f64> {
    let t = v.trim().to_lowercase();
    let (n, unite) = mesure_seule(&t)?;
    en_unites(n, unite, taille, part)
}

fn en_unites(n: f64, unite: &str, taille: f64, part: f64) -> Option<f64> {
    Some(match unite {
        "%" => n * part / 100.0,
        "" | "px" => n,
        "em" => n * taille,
        "ex" => n * (taille / 2.0),
        "rem" | "pc" => n * 16.0,
        "pt" => n * (96.0 / 72.0),
        "mm" => n * (96.0 / 25.4),
        "cm" => n * (96.0 / 2.54),
        "in" => n * 96.0,
        _ => return None,
    })
}

/// Les déclarations d'un style, la dernière l'emporte.
fn declarations(style: &str) -> HashMap<String, String> {
    let paires = style.split(';').filter_map(|d| d.split_once(':'));
    paires.map(|(c, v)| (c.trim().to_lowercase(), v.replace("!important", "").trim().to_string())).collect()
}

/// Les attributs d'une forme, ses cotes en unités du document : elles
/// s'écrivent aussi en pourcentage, en `em`, ou dans la feuille de style,
/// qui l'emporte.
struct Cotes<'a, 'i> {
    e: Node<'a, 'i>,
    autres: HashMap<&'static str, String>,
}

impl<'a, 'i> Cotes<'a, 'i> {
    fn de(e: Node<'a, 'i>, style: &str, taille: f64, vue: Vue) -> Self {
        let mut autres: HashMap<&'static str, String> = HashMap::new();
        let connue = |c: &str| c == "d" || GEOMETRIE.iter().any(|g| g.0 == c && !c.ends_with(['1', '2']));
        if style.split(';').any(|d| d.split_once(':').is_some_and(|(c, _)| connue(c.trim()))) {
            let decl = declarations(style);
            for (nom, _) in GEOMETRIE.iter().filter(|g| !g.0.ends_with(['1', '2'])) {
                let Some(v) = decl.get(*nom).filter(|v| !v.is_empty()) else { continue };
                // en CSS, un nombre nu n'est pas une longueur
                if v.ends_with(|c: char| c == '%' || c.is_ascii_lowercase()) || nombres(v).first().is_some_and(|n| *n == 0.0) {
                    autres.insert(nom, v.clone());
                }
            }
            let trace = decl.get("d").and_then(|d| {
                let d = d.strip_prefix("path(")?.strip_suffix(')')?.trim();
                let q = d.chars().next().filter(|c| matches!(c, '"' | '\''))?;
                d[1..].strip_suffix(q)
            });
            if let Some(d) = trace {
                autres.insert("d", d.to_string());
            }
        }
        for (nom, axe) in GEOMETRIE {
            let v = autres.get(nom).map(String::as_str).or_else(|| e.attribute(nom)).unwrap_or("");
            if v.ends_with(['%', 'm', 'x', 'M', 'X']) {
                if let Some(n) = mesure(v, taille, part(vue, axe)) {
                    autres.insert(nom, crate::nombres::repr(n));
                }
            }
        }
        Cotes { e, autres }
    }

    fn attribute(&self, nom: &str) -> Option<&str> {
        self.autres.get(nom).map(String::as_str).or_else(|| self.e.attribute(nom))
    }

    /// La place d'un `use` ou d'un `svg` posé dans un autre.
    fn pose(&self, taille: f64, vue: Vue) -> Matrice {
        let c = |nom, part| self.attribute(nom).and_then(|v| mesure(v, taille, part)).unwrap_or(0.0);
        [1.0, 0.0, 0.0, 1.0, c("x", vue.0), c("y", vue.1)]
    }
}

/// La propriété CSS `transform`. `boite` : largeur et hauteur de référence
/// des pourcentages.
fn transformation_css(texte: &str, taille: f64, boite: Vue) -> Matrice {
    let mut m = IDENTITE;
    let mut reste = texte;
    while let Some(ouvre) = reste.find('(') {
        let avant = reste[..ouvre].trim_end();
        let nom = avant[avant.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len()..].to_ascii_lowercase();
        if nom.is_empty() {
            reste = &reste[ouvre + 1..];
            continue;
        }
        let Some(ferme) = reste[ouvre..].find(')') else { break };
        let args = reste[ouvre + 1..ouvre + ferme].replace(',', " ");
        reste = &reste[ouvre + ferme + 1..];
        let mots: Vec<&str> = args.split_whitespace().take(2).collect();
        let en_y = nom.ends_with('y');
        let premier = |a: &str, defaut: f64| nombres(a).first().copied().unwrap_or(defaut);
        let angle = |i: usize| {
            mots.get(i).map_or(0.0, |a| {
                let bas = a.to_lowercase();
                let k = [("deg", 1.0), ("grad", 0.9), ("rad", 180.0 / PI), ("turn", 360.0)];
                premier(a, 0.0) * k.iter().find(|u| bas.ends_with(u.0)).map_or(1.0, |u| u.1)
            })
        };
        let t = match nom.as_str() {
            "translate" | "translatex" | "translatey" | "translate3d" => {
                let d = |i: usize, part| mots.get(i).and_then(|a| mesure(a, taille, part)).unwrap_or(0.0);
                let (x, y) = if en_y { (0.0, d(0, boite.1)) } else { (d(0, boite.0), d(1, boite.1)) };
                [1.0, 0.0, 0.0, 1.0, x, y]
            }
            "rotate" | "rotatez" => {
                let (s, c) = angle(0).to_radians().sin_cos();
                [c, s, -s, c, 0.0, 0.0]
            }
            "skewx" => [1.0, 0.0, angle(0).to_radians().tan(), 1.0, 0.0, 0.0],
            "skewy" => [1.0, angle(0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            "skew" => [1.0, angle(1).to_radians().tan(), angle(0).to_radians().tan(), 1.0, 0.0, 0.0],
            "scale" | "scalex" | "scaley" | "scale3d" => {
                let k = |a: &&str| premier(a, 1.0) / if a.ends_with('%') { 100.0 } else { 1.0 };
                let (x, y) = (mots.first().map_or(1.0, k), mots.last().map_or(1.0, k));
                match nom.as_str() {
                    "scalex" => [x, 0.0, 0.0, 1.0, 0.0, 0.0],
                    "scaley" => [1.0, 0.0, 0.0, x, 0.0, 0.0],
                    _ => [x, 0.0, 0.0, y, 0.0, 0.0],
                }
            }
            "matrix" => match nombres(&args)[..] {
                [a, b, c, d, e, f, ..] => [a, b, c, d, e, f],
                _ => continue,
            },
            _ => continue,
        };
        m = compose(t, m);
    }
    m
}

/// `transform-origin`, en unités du document. `boite` : `[x, y, l, h]`.
fn origine(texte: &str, taille: f64, boite: [f64; 4]) -> Point {
    let bas = texte.to_lowercase().replace(',', " ");
    let mut mots: Vec<&str> = bas.split_whitespace().take(2).collect();
    if mots.is_empty() {
        return (0.0, 0.0);
    }
    if mots.len() == 1 {
        mots.push("center");
    }
    if matches!(mots[0], "top" | "bottom") || matches!(mots[1], "left" | "right") {
        mots.reverse();
    }
    let ici = |i: usize| {
        let cote = boite[2 + i];
        boite[i]
            + match mots[i] {
                "left" | "top" => 0.0,
                "center" => 0.5 * cote,
                "right" | "bottom" => cote,
                v => mesure(v, taille, cote).unwrap_or(0.0),
            }
    };
    (ici(0), ici(1))
}

/// La matrice d'un élément : son attribut `transform`, ou la propriété CSS
/// du même nom, qui l'emporte, autour de `transform-origin`. `contenu` rend
/// ses tracés, pour une origine comptée dans sa propre boîte.
fn matrice(
    e: Node,
    style: &str,
    taille: f64,
    vue: Vue,
    contenu: &mut dyn FnMut() -> Resultat<Vec<Polyligne>>,
) -> Resultat<Matrice> {
    let attribut = e.attribute("transform").unwrap_or("");
    let decl = if style.contains("transform") { declarations(style) } else { HashMap::new() };
    let choisi = |nom: &str| decl.get(nom).map(String::as_str).or_else(|| e.attribute(nom)).unwrap_or("").to_string();
    let css = decl.get("transform").map_or("", |s| s);
    if css.is_empty() && attribut.is_empty() {
        return Ok(IDENTITE);
    }
    let mut boite = [0.0, 0.0, vue.0, vue.1];
    if matches!(choisi("transform-box").as_str(), "fill-box" | "content-box" | "stroke-box") {
        if let Some(b) = crate::geom::bornes(&contenu()?) {
            boite = [b.0, b.1, b.2 - b.0, b.3 - b.1];
        }
    }
    let m = if css.is_empty() { transformation(attribut) } else { transformation_css(css, taille, (boite[2], boite[3])) };
    let ou = choisi("transform-origin");
    if ou.is_empty() && boite[0] == 0.0 && boite[1] == 0.0 {
        return Ok(m);
    }
    let (x, y) = if ou.is_empty() { (boite[0], boite[1]) } else { origine(&ou, taille, boite) };
    Ok(compose(compose([1.0, 0.0, 0.0, 1.0, -x, -y], m), [1.0, 0.0, 0.0, 1.0, x, y]))
}

/// La matrice qui loge une `viewBox` dans un cadre `l` × `h`, selon
/// `preserveAspectRatio` : centrée et entière, à défaut.
fn loge(l: f64, h: f64, b: &[f64], rapport: &str) -> Matrice {
    let mots: Vec<&str> = rapport.split_whitespace().collect();
    let cale = mots.first().copied().unwrap_or("xMidYMid");
    let (kx, ky) = (l / b[2], h / b[3]);
    if cale == "none" {
        return [kx, 0.0, 0.0, ky, -b[0] * kx, -b[1] * ky];
    }
    let k = if mots.contains(&"slice") { kx.max(ky) } else { kx.min(ky) };
    let ou = |min: &str, max: &str| if cale.contains(min) { 0.0 } else if cale.contains(max) { 1.0 } else { 0.5 };
    let (px, py) = (ou("xMin", "xMax"), ou("YMin", "YMax"));
    [k, 0.0, 0.0, k, (l - b[2] * k) * px - b[0] * k, (h - b[3] * k) * py - b[1] * k]
}

/// L'enfant qu'un `switch` montre : le premier dont les conditions sont
/// remplies. Un `foreignObject` — du HTML, chez draw.io — ne se lit pas :
/// c'est le suivant, prévu pour ce cas, qui sert.
fn choisi<'a, 'i>(switch: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    let convient = |e: &Node| {
        e.attribute("requiredExtensions").is_none_or(str::is_empty)
            && e.attribute("systemLanguage").is_none_or(|l| l.split(',').any(|m| m.trim().to_lowercase().starts_with("fr")))
    };
    let enfants = || {
        switch.children().filter(|e| e.is_element() && !ecarte(e.tag_name().name()) && e.tag_name().name() != "foreignObject")
    };
    enfants().find(convient).or_else(|| enfants().next())
}

fn primitive(tag: &str, e: &Cotes, tolerance: f64) -> Vec<Polyligne> {
    let ou = |nom: &str, defaut: f64| cote(e.attribute(nom), defaut);
    let n = |nom: &str| ou(nom, 0.0);
    match tag {
        "path" => chemin(e.attribute("d").unwrap_or(""), tolerance),
        "rect" => {
            let (x, y, w, h) = (n("x"), n("y"), n("width"), n("height"));
            if w <= 0.0 || h <= 0.0 {
                return Vec::new();
            }
            let (rx, ry) = (ou("rx", -1.0), ou("ry", -1.0));
            if rx < 0.0 && ry < 0.0 {
                return vec![vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)]];
            }
            let rx = (if rx >= 0.0 { rx } else { ry }).min(w / 2.0);
            let ry = (if ry >= 0.0 { ry } else { rx }).min(h / 2.0);
            vec![rect_arrondi(x, y, w, h, rx, ry, tolerance)]
        }
        "circle" | "ellipse" => {
            let (rx, ry) = if tag == "circle" { (n("r"), n("r")) } else { (ou("rx", -1.0), ou("ry", -1.0)) };
            // un rayon tu prend la valeur de l'autre
            let (rx, ry) = (if rx >= 0.0 { rx } else { ry }, if ry >= 0.0 { ry } else { rx });
            if rx <= 0.0 || ry <= 0.0 {
                return Vec::new();
            }
            let (cx, cy) = (n("cx"), n("cy"));
            let pas = pas_arc(rx.max(ry), TAU, tolerance);
            vec![(0..=pas)
                .map(|i| {
                    let (s, c) = (TAU * i as f64 / pas as f64).sin_cos();
                    (cx + rx * c, cy + ry * s)
                })
                .collect()]
        }
        "line" => vec![vec![(n("x1"), n("y1")), (n("x2"), n("y2"))]],
        "polyline" | "polygon" => {
            let v = nombres(e.attribute("points").unwrap_or(""));
            let mut pts: Polyligne = v.chunks_exact(2).map(|c| (c[0], c[1])).collect();
            if pts.len() < 2 {
                return Vec::new();
            }
            if tag == "polygon" && pts.first() != pts.last() {
                pts.push(pts[0]);
            }
            vec![pts]
        }
        _ => Vec::new(),
    }
}

fn rect_arrondi(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64, tolerance: f64) -> Polyligne {
    let mut pts = vec![(x + rx, y)];
    for (cx, cy, a1, a2) in [
        (x + w - rx, y + ry, -PI / 2.0, 0.0),
        (x + w - rx, y + h - ry, 0.0, PI / 2.0),
        (x + rx, y + h - ry, PI / 2.0, PI),
        (x + rx, y + ry, PI, 3.0 * PI / 2.0),
    ] {
        let pas = pas_arc(rx.max(ry), a2 - a1, tolerance);
        for i in 0..=pas {
            let (s, c) = (a1 + (a2 - a1) * i as f64 / pas as f64).sin_cos();
            pts.push((cx + rx * c, cy + ry * s));
        }
    }
    pts.push(pts[0]);
    pts
}

// --- le document -----------------------------------------------------------

/// Propriétés de présentation d'un élément, héritage compris.
#[derive(Clone, Default)]
struct Props {
    taille: f64,
    p: HashMap<&'static str, String>,
}

const HERITEES: [&str; 16] = [
    "font-family",
    "text-anchor",
    "visibility",
    "letter-spacing",
    "font-kerning",
    "word-spacing",
    "text-transform",
    "font-weight",
    "font-style",
    "fill",
    "stroke",
    "fill-opacity",
    "stroke-opacity",
    "white-space",
    "dominant-baseline",
    "efface",
];
/// Celles qu'un enfant ne reçoit pas.
const PROPRES: [&str; 6] = ["font-size", "display", "opacity", "font", "baseline-shift", "clip-path"];

/// Ce qui dépasse d'une découpe de moins que cette part ne compte pas.
const MARGE_DECOUPE: f64 = 0.01;

fn propriete(nom: &str) -> Option<&'static str> {
    HERITEES.iter().chain(&PROPRES).find(|c| **c == nom && nom != "efface").copied()
}

fn nul(opacite: Option<&String>) -> bool {
    opacite.and_then(|v| nombres(v).first().copied()).is_some_and(|n| n <= 0.0)
}

/// `italic bold 12px/1.2 Arial` : style, graisse, taille, famille.
fn raccourci(v: &str) -> Option<[String; 4]> {
    let bas = v.to_ascii_lowercase();
    let taille = |m: &str| {
        let n = m.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%');
        !n.is_empty()
            && n.chars().all(|c| c.is_ascii_digit() || c == '.')
            && ["px", "pt", "pc", "mm", "cm", "in", "em", "rem", "%"].contains(&&m[n.len()..])
    };
    let mut debut = 0;
    for mot in bas.split_ascii_whitespace() {
        let ou = debut + bas[debut..].find(mot)?;
        debut = ou + mot.len();
        let seul = mot.split('/').next().unwrap_or("");
        if !taille(seul) {
            continue;
        }
        let mut reste = v[ou + seul.len()..].trim_start();
        if let Some(r) = reste.strip_prefix('/') {
            reste = r.trim_start().split_once(char::is_whitespace)?.1;
        }
        let avant: Vec<&str> = bas[..ou].split_ascii_whitespace().collect();
        let choix = |f: &dyn Fn(&str) -> bool| avant.iter().find(|m| f(m)).map_or("normal", |m| m).to_string();
        return Some([
            choix(&|m| matches!(m, "italic" | "oblique")),
            choix(&|m| matches!(m, "bold" | "bolder") || m.bytes().all(|c| c.is_ascii_digit())),
            seul.to_string(),
            reste.trim().to_string(),
        ]);
    }
    None
}

impl Props {
    fn de(e: Node, parent: Option<&Props>, styles: &Styles) -> Props {
        let base = parent.map_or(16.0, |p| p.taille);
        let mut p: HashMap<&'static str, String> = parent
            .map(|q| q.p.iter().filter(|(k, _)| HERITEES.contains(k)).map(|(k, v)| (*k, v.clone())).collect())
            .unwrap_or_default();
        let mut pose = |cle: &'static str, v: &str| {
            let v = v.replace("!important", "").trim().to_string();
            if v.eq_ignore_ascii_case("inherit") && cle != "font-size" {
                return;
            }
            if cle != "font" {
                p.insert(cle, v);
            } else if let Some([style, graisse, taille, famille]) = raccourci(&v) {
                p.insert("font-style", style);
                p.insert("font-weight", graisse);
                p.insert("font-size", taille);
                p.insert("font-family", famille);
            }
        };
        if let Some(v) = e.attribute(("http://www.w3.org/XML/1998/namespace", "space")).filter(|v| !v.is_empty()) {
            pose("white-space", if v == "preserve" { "pre" } else { "normal" });
        }
        // `text-transform` n'existe qu'en CSS
        for a in e.attributes().filter(|a| a.namespace().is_none() && !matches!(a.name(), "font" | "text-transform")) {
            if let Some(cle) = propriete(a.name()) {
                pose(cle, a.value());
            }
        }
        for decl in styles.de(e).split(';') {
            if let Some((cle, v)) = decl.split_once(':') {
                if let Some(cle) = propriete(&cle.trim().to_lowercase()) {
                    pose(cle, v);
                }
            }
        }
        if nul(p.get("opacity")) {
            p.insert("efface", "1".into()); // et tout ce qu'il contient
        }
        // une taille relative se résout ici, et descend résolue
        let taille = taille_police(p.remove("font-size").as_deref().unwrap_or(""), base);
        Props { taille, p }
    }

    fn get(&self, cle: &str) -> &str {
        self.p.get(cle).map_or("", |s| s)
    }

    fn sans_affichage(&self) -> bool {
        self.get("display").trim().eq_ignore_ascii_case("none")
    }

    fn cache(&self) -> bool {
        self.sans_affichage() || matches!(self.get("visibility").trim().to_lowercase().as_str(), "hidden" | "collapse")
    }

    /// Vrai si rien ne se voit : ni remplissage, ni trait, ou opacité nulle.
    fn invisible(&self, tag: &str) -> bool {
        let rien = |nom: &str, opacite: &str, defaut: bool| match self.p.get(nom) {
            Some(v) if matches!(v.to_lowercase().as_str(), "none" | "transparent") => true,
            Some(_) => nul(self.p.get(opacite)),
            None => defaut,
        };
        let ligne = tag == "line";
        self.p.contains_key("efface")
            || ((ligne || rien("fill", "fill-opacity", false)) && rien("stroke", "stroke-opacity", !ligne))
    }

    fn garde_blancs(&self) -> bool {
        self.get("white-space").starts_with("pre")
    }
}

fn taille_police(v: &str, parent: f64) -> f64 {
    let t = v.trim().to_lowercase();
    if t.is_empty() || t == "inherit" {
        return parent;
    }
    let nommee = match t.as_str() {
        "xx-small" => 9.0,
        "x-small" => 10.0,
        "small" => 13.0,
        "medium" => 16.0,
        "large" => 18.0,
        "x-large" => 24.0,
        "xx-large" => 32.0,
        _ => 0.0,
    };
    if nommee > 0.0 {
        return nommee;
    }
    let Some(&n) = nombres(&t).first() else { return parent };
    if t.ends_with('%') {
        return parent * n / 100.0;
    }
    if t.ends_with("em") {
        return parent * n;
    }
    for (u, f) in [("px", 1.0), ("pt", 96.0 / 72.0), ("pc", 16.0), ("mm", 96.0 / 25.4), ("cm", 96.0 / 2.54), ("in", 96.0)] {
        if t.ends_with(u) {
            return n * f;
        }
    }
    n
}

/// Le texte d'un élément avant son premier enfant.
fn tete(e: Node) -> String {
    e.children().take_while(|c| !c.is_element()).filter_map(|c| if c.is_text() { c.text() } else { None }).collect()
}

/// Le texte qui suit un élément, jusqu'au suivant.
fn queue(e: Node) -> String {
    e.next_siblings()
        .skip(1)
        .take_while(|c| !c.is_element())
        .filter_map(|c| if c.is_text() { c.text() } else { None })
        .collect()
}

/// Un sélecteur simple : type, classes, identifiants.
struct Simple {
    tag: String,
    classes: Vec<String>,
    ids: Vec<String>,
}

enum Maillon {
    Simple(Simple),
    Enfant,
}

struct Regle {
    poids: (usize, usize, usize, usize),
    suite: Vec<Maillon>,
    corps: String,
}

/// Les feuilles de style, posées sur chaque élément. Portage de `_Styles`.
#[derive(Default)]
struct Styles {
    par_element: HashMap<roxmltree::NodeId, String>,
    /// Une règle de couleur n'a pas pu être lue : on ne sait plus ce qui se
    /// voit.
    incomplet: bool,
}

fn simple(mot: &str) -> Option<Simple> {
    let fin = mot.find(['.', '#']).unwrap_or(mot.len());
    let nom = |s: &str| s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    let tag = &mot[..fin];
    if !(tag == "*" || nom(tag)) {
        return None;
    }
    let mut s = Simple { tag: if tag.is_empty() { "*" } else { tag }.into(), classes: Vec::new(), ids: Vec::new() };
    let mut reste = &mot[fin..];
    while let Some(c) = reste.chars().next() {
        let f = reste[1..].find(['.', '#']).map_or(reste.len(), |n| n + 1);
        let n = &reste[1..f];
        if n.is_empty() || !nom(n) {
            return None;
        }
        if c == '.' { &mut s.classes } else { &mut s.ids }.push(n.into());
        reste = &reste[f..];
    }
    Some(s)
}

fn vise(e: Node, suite: &[Maillon]) -> bool {
    let Some((Maillon::Simple(s), reste)) = suite.split_last() else { return false };
    let classes: Vec<&str> = e.attribute("class").unwrap_or("").split_whitespace().collect();
    if !(s.tag == "*" || s.tag == e.tag_name().name())
        || !s.ids.iter().all(|i| e.attribute("id") == Some(i))
        || !s.classes.iter().all(|c| classes.contains(&c.as_str()))
    {
        return false;
    }
    let (direct, reste) = match reste.split_last() {
        None => return true,
        Some((Maillon::Enfant, avant)) => (true, avant),
        _ => (false, reste),
    };
    let mut parents = e.ancestors().skip(1).filter(Node::is_element).take(if direct { 1 } else { usize::MAX });
    !reste.is_empty() && parents.any(|p| vise(p, reste))
}

fn sans_commentaires(t: &str) -> String {
    let (mut out, mut reste) = (String::new(), t);
    while let Some(i) = reste.find("/*") {
        let Some(n) = reste[i + 2..].find("*/") else { break };
        out.push_str(&reste[..i]);
        out.push(' ');
        reste = &reste[i + n + 4..];
    }
    (out + reste).replace("<!--", " ").replace("-->", " ")
}

impl Styles {
    fn new(racine: Node) -> Styles {
        let mut s = Styles::default();
        let feuilles: Vec<String> = racine
            .descendants()
            .filter(|e| e.is_element() && e.tag_name().name() == "style")
            .map(|e| e.descendants().filter(Node::is_text).filter_map(|n| n.text()).collect())
            .collect();
        let texte = feuilles.join("\n");
        if texte.trim().is_empty() {
            return s;
        }
        let mut regles = Vec::new();
        s.lit(&sans_commentaires(&texte), &mut regles);
        let mut par_cle: HashMap<String, Vec<&Regle>> = HashMap::new();
        for r in &regles {
            if let Some(Maillon::Simple(s)) = r.suite.last() {
                let cle = match (s.ids.iter().min(), s.classes.iter().min()) {
                    (Some(i), _) => format!("#{i}"),
                    (_, Some(c)) => format!(".{c}"),
                    _ => s.tag.clone(),
                };
                par_cle.entry(cle).or_default().push(r);
            }
        }
        for e in racine.descendants().filter(Node::is_element) {
            let mut cles = vec!["*".to_string(), e.tag_name().name().into(), format!("#{}", e.attribute("id").unwrap_or(""))];
            let classes: HashSet<&str> = e.attribute("class").unwrap_or("").split_whitespace().collect();
            cles.extend(classes.into_iter().map(|c| format!(".{c}")));
            let mut siennes: Vec<&Regle> =
                cles.iter().filter_map(|c| par_cle.get(c)).flatten().filter(|r| vise(e, &r.suite)).copied().collect();
            if siennes.is_empty() {
                continue;
            }
            siennes.sort_by_key(|r| r.poids);
            let decl = || siennes.iter().flat_map(|r| r.corps.split(';'));
            let fort = |d: &&str| d.contains("!important");
            let tout: Vec<&str> = decl()
                .filter(|d| !fort(d))
                .chain(e.attribute("style").unwrap_or("").split(';'))
                .chain(decl().filter(fort))
                .collect();
            s.par_element.insert(e.id(), tout.join(";"));
        }
        s
    }

    fn de<'a>(&'a self, e: Node<'a, '_>) -> &'a str {
        self.par_element.get(&e.id()).map(String::as_str).or(e.attribute("style")).unwrap_or("")
    }

    fn lit(&mut self, texte: &str, regles: &mut Vec<Regle>) {
        let colore = |c: &str| c.contains("fill") || c.contains("stroke");
        let mut i = 0;
        while let Some(a) = texte[i..].find('{').map(|n| n + i) {
            let mut tete = &texte[i..a];
            if let Some((avant, apres)) = tete.rsplit_once(';') {
                self.incomplet |= avant.contains("@import"); // @import, @charset
                tete = apres;
            }
            let tete = tete.trim();
            let (mut niveau, mut b) = (1, texte.len());
            for (n, c) in texte[a + 1..].char_indices() {
                niveau += match c {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };
                if niveau == 0 {
                    b = a + 1 + n;
                    break;
                }
            }
            let corps = &texte[a + 1..b];
            i = (b + 1).min(texte.len());
            if tete.starts_with('@') {
                let mots: Vec<&str> = tete.split_whitespace().collect();
                if mots == ["@media", "screen"] || mots == ["@media", "all"] {
                    self.lit(corps, regles);
                } else if ["@media", "@supports", "@layer"].iter().any(|m| tete.starts_with(m)) {
                    self.incomplet |= colore(corps);
                }
                continue;
            }
            for selecteur in tete.split(',') {
                let suite: Option<Vec<Maillon>> = selecteur
                    .replace('>', " > ")
                    .split_whitespace()
                    .map(|m| if m == ">" { Some(Maillon::Enfant) } else { simple(m).map(Maillon::Simple) })
                    .collect();
                let Some(suite) = suite.filter(|s| matches!(s.last(), Some(Maillon::Simple(_)))) else {
                    self.incomplet |= colore(corps);
                    continue;
                };
                let mut poids = (0, 0, 0, regles.len());
                for m in &suite {
                    if let Maillon::Simple(s) = m {
                        poids.0 += s.ids.len();
                        poids.1 += s.classes.len();
                        poids.2 += usize::from(s.tag != "*");
                    }
                }
                regles.push(Regle { poids, suite, corps: corps.to_string() });
            }
        }
    }
}

/// Une famille générique de CSS, et ce qu'un navigateur met sous Windows.
fn generique(nom: &str) -> Option<&'static str> {
    Some(match nom.to_lowercase().as_str() {
        "sans-serif" => "Arial",
        "serif" => "Times New Roman",
        "monospace" | "ui-monospace" => "Consolas",
        "system-ui" | "ui-sans-serif" => "Segoe UI",
        _ => return None,
    })
}

/// Le tracé qu'un `textPath` suit, mesuré de bout en bout.
struct Voie {
    /// Distance au départ, origine, direction.
    segments: Vec<(f64, Point, Point)>,
    longueur: f64,
    depart: f64,
}

impl Voie {
    fn new(traces: &[Polyligne], e: Node, cible: Node, taille: f64) -> Option<Voie> {
        let (mut segments, mut longueur) = (Vec::new(), 0.0);
        for (a, b) in traces.iter().flat_map(|t| t.iter().zip(t.iter().skip(1))) {
            let n = (b.0 - a.0).hypot(b.1 - a.1);
            if n > 0.0 {
                segments.push((longueur, *a, ((b.0 - a.0) / n, (b.1 - a.1) / n)));
                longueur += n;
            }
        }
        if segments.is_empty() {
            return None;
        }
        // où commence le texte : une longueur, ou une part du tracé
        let brut = e.attribute("startOffset").unwrap_or("").trim();
        let premier = |v: &str| nombres(v).first().copied().unwrap_or(0.0);
        let n = premier(brut);
        let depart = if brut.ends_with('%') {
            longueur * n / 100.0
        } else if n == 0.0 {
            0.0
        } else {
            let voulue = premier(cible.attribute("pathLength").unwrap_or(""));
            taille_police(brut, taille) * if voulue > 0.0 { longueur / voulue } else { 1.0 }
        };
        Some(Voie { segments, longueur, depart })
    }

    /// Le point et la direction à la distance `s`, ou rien hors du tracé.
    fn en(&self, s: f64) -> Option<(Point, Point)> {
        if !(0.0..=self.longueur).contains(&s) {
            return None;
        }
        let rang = self.segments.partition_point(|v| v.0 <= s).max(1) - 1;
        let (avant, o, d) = self.segments[rang];
        Some(((o.0 + d.0 * (s - avant), o.1 + d.1 * (s - avant)), d))
    }
}

/// Ce qu'il faut pour lire un texte : les feuilles de style, les éléments
/// nommés, la finesse des courbes.
struct Autour<'s, 'a, 'i> {
    styles: &'s Styles,
    reemplois: &'s mut Reemplois<'a, 'i>,
    tolerance: f64,
    vue: Vue,
}

/// Le texte d'un élément, caractère par caractère, avec les places données.
#[derive(Default)]
struct Ecrit {
    lettres: Vec<(char, usize)>,
    styles: Vec<Props>,
    voies: Vec<Voie>,
    /// Par style, le rang du tracé suivi.
    suivies: Vec<Option<usize>>,
    /// Par style, `baseline-shift` cumulé.
    hausses: Vec<f64>,
    /// Angle propre, par rang de caractère.
    tourne: HashMap<usize, f64>,
    /// `textLength` : début, fin, longueur voulue, lettres étirées.
    tendues: Vec<(usize, usize, f64, bool)>,
    /// `x`, `y`, `dx`, `dy`, par rang de caractère.
    places: [HashMap<usize, f64>; 4],
}

impl Ecrit {
    fn texte(&mut self, brut: &str, style: usize) {
        let garde = self.styles[style].garde_blancs();
        for c in brut.chars() {
            let blanc = matches!(c, ' ' | '\t' | '\r' | '\n');
            if blanc && !garde && self.lettres.last().is_none_or(|l| l.0 == ' ') {
                continue; // les blancs se résument
            }
            let c = if blanc { ' ' } else { c };
            match self.styles[style].get("text-transform").trim().to_lowercase().as_str() {
                "uppercase" => self.lettres.extend(c.to_uppercase().map(|c| (c, style))),
                "lowercase" => self.lettres.extend(c.to_lowercase().map(|c| (c, style))),
                "capitalize" if !self.lettres.last().is_some_and(|l| l.0.is_alphanumeric() || matches!(l.0, '\'' | '’')) => {
                    self.lettres.extend(c.to_uppercase().map(|c| (c, style)));
                }
                _ => self.lettres.push((c, style)),
            }
        }
    }

    fn voie<'a, 'i>(&mut self, e: Node<'a, 'i>, parent: &Props, a: &mut Autour<'_, 'a, 'i>) -> Option<usize> {
        let (cible, _) = a.reemplois.cible(e)?;
        // aplati fin : c'est lui qui donne l'angle de chaque lettre
        let (corps, style) = (Props::de(e, Some(parent), a.styles).taille, a.styles.de(cible));
        let cotes = Cotes::de(cible, style, corps, a.vue);
        let traces = primitive(cible.tag_name().name(), &cotes, a.tolerance / 10.0);
        let pose = matrice(cible, style, corps, a.vue, &mut || Ok(traces.clone())).ok()?;
        let traces: Vec<Polyligne> =
            traces.into_iter().map(|t| t.into_iter().map(|q| applique(pose, q)).collect()).collect();
        self.voies.push(Voie::new(&traces, e, cible, corps)?);
        Some(self.voies.len() - 1)
    }

    fn descend<'a, 'i>(
        &mut self,
        e: Node<'a, 'i>,
        parent: Option<&Props>,
        voie: Option<usize>,
        mut hausse: f64,
        a: &mut Autour<'_, 'a, 'i>,
        r: &mut RapportSvg,
    ) {
        let p = Props::de(e, parent, a.styles);
        if p.cache() {
            return;
        }
        let corps = p.taille;
        hausse += match p.get("baseline-shift").trim().to_lowercase().as_str() {
            "super" => corps * 0.56,
            "sub" => -(corps * 0.56),
            v => mesure(v, corps, corps).unwrap_or(0.0),
        };
        self.styles.push(p.clone());
        self.suivies.push(voie);
        self.hausses.push(hausse);
        let (style, debut) = (self.styles.len() - 1, self.lettres.len());
        self.texte(&tete(e), style);
        for t in e.children().filter(Node::is_element) {
            match t.tag_name().name() {
                "tspan" | "a" => self.descend(t, Some(&p), voie, hausse, a, r),
                "textPath" => match self.voie(t, &p, a) {
                    None => r.textes += 1, // tracé introuvable : dit
                    suivie => self.descend(t, Some(&p), suivie, hausse, a, r),
                },
                _ => {}
            }
            self.texte(&queue(t), style);
        }
        for (place, nom) in self.places.iter_mut().zip(["x", "y", "dx", "dy"]) {
            let part = part(a.vue, u8::from(nom.ends_with('y')));
            for (i, (v, unite)) in mesures(e.attribute(nom).unwrap_or("")).into_iter().enumerate() {
                if debut + i < self.lettres.len() {
                    let v = en_unites(v, &unite.to_ascii_lowercase(), corps, part).unwrap_or(0.0);
                    place.entry(debut + i).or_insert(v);
                }
            }
        }
        let angles = nombres(e.attribute("rotate").unwrap_or(""));
        if angles.iter().any(|a| *a != 0.0) {
            // le dernier angle vaut pour toutes les lettres qui restent
            for i in debut..self.lettres.len() {
                self.tourne.entry(i).or_insert(angles[(i - debut).min(angles.len() - 1)]);
            }
        }
        let voulue = mesure(e.attribute("textLength").unwrap_or(""), corps, a.vue.0).filter(|v| *v > 0.0);
        if let Some(v) = voulue.filter(|_| voie.is_none() && self.lettres.len() > debut) {
            let etire = e.attribute("lengthAdjust") == Some("spacingAndGlyphs");
            self.tendues.push((debut, self.lettres.len(), v, etire));
        }
    }
}

struct Bloc {
    ancre: String,
    debut: f64,
    fin: f64,
    suites: Vec<Suite>,
}

/// La police, la hauteur de capitale, l'entre-lettres, la base d'un style,
/// s'il est crénée, l'entre-mots.
type Style = (String, f64, f64, f64, bool, f64);

struct Suite {
    /// Le tracé suivi : `x` est alors une distance, `y` un écart.
    voie: Option<usize>,
    /// Rang de son premier caractère.
    rang: usize,
    avance: f64,
    /// Étirement des lettres.
    large: f64,
    texte: String,
    x: f64,
    y: f64,
    capitale: f64,
    police: String,
    serre: bool,
}

/// Les éléments qu'un `use` peut appeler, et ceux en cours. `reste` borne
/// leur nombre : dix `use` de dix `use`, dix fois de suite, font dix
/// milliards de copies.
struct Reemplois<'a, 'i> {
    par_id: HashMap<&'a str, Node<'a, 'i>>,
    en_cours: Vec<&'a str>,
    reste: usize,
    vue: Vue,
    /// Boîtes d'éléments en cours de calcul, l'une dans l'autre.
    boites: usize,
    /// Boîte de chaque découpe (`clipPath`), dans son repère.
    decoupes: HashMap<(String, u64, u64), Option<crate::geom::Boite>>,
    /// Vrai quand l'élément qui vient est déjà en train d'être découpé.
    decoupe: bool,
}

impl<'a, 'i> Reemplois<'a, 'i> {
    fn de(racine: Node<'a, 'i>) -> Self {
        let mut par_id = HashMap::new();
        for e in racine.descendants().filter(Node::is_element) {
            if let Some(id) = e.attribute("id").filter(|i| !i.is_empty()) {
                par_id.entry(id).or_insert(e);
            }
        }
        let b = nombres(racine.attribute("viewBox").unwrap_or(""));
        let px = |nom: &str| longueur_mm(racine.attribute(nom).unwrap_or("")) / PX_MM;
        let vue = if b.len() >= 4 { (b[2], b[3]) } else { (px("width"), px("height")) };
        Reemplois { par_id, en_cours: Vec::new(), reste: 100_000, vue, boites: 0, decoupes: HashMap::new(), decoupe: false }
    }

    fn cible(&mut self, e: Node<'a, 'i>) -> Option<(Node<'a, 'i>, &'a str)> {
        let lien = e.attribute("href").filter(|h| !h.is_empty()).or_else(|| {
            e.attributes().find(|a| a.name() == "href" && a.namespace().is_some()).map(|a| a.value())
        })?;
        let (nom, trouve) = self.par_id.get_key_value(lien.trim().strip_prefix('#')?)?;
        let tag = trouve.tag_name().name();
        if self.en_cours.contains(nom) || self.reste == 0 || self.en_cours.len() >= 32 || (ecarte(tag) && tag != "symbol") {
            return None;
        }
        self.reste -= 1;
        Some((*trouve, nom))
    }
}

/// Loge la `viewBox` d'un symbole dans son `use`, et dit la fenêtre que voit
/// son contenu.
fn cadre(pose: &Cotes, symbole: &Cotes, taille: f64, vue: Vue) -> (Matrice, Vue) {
    let lit = |nom: &str, part: f64| {
        let v = pose.attribute(nom).filter(|v| !v.is_empty()).or_else(|| symbole.attribute(nom));
        v.and_then(|v| mesure(v, taille, part)).unwrap_or(part)
    };
    let (l, h) = (lit("width", vue.0), lit("height", vue.1));
    let b = nombres(symbole.attribute("viewBox").unwrap_or(""));
    if b.len() < 4 || b[2] <= 0.0 || b[3] <= 0.0 {
        return (IDENTITE, (l, h));
    }
    let m = if l <= 0.0 || h <= 0.0 {
        IDENTITE
    } else {
        loge(l, h, &b, symbole.attribute("preserveAspectRatio").unwrap_or(""))
    };
    (m, (b[2], b[3]))
}

/// Éléments dont le contenu ne se grave pas, et qu'on ne descend pas.
fn ecarte(tag: &str) -> bool {
    matches!(
        tag,
        "defs" | "clipPath" | "mask" | "marker" | "pattern" | "symbol" | "metadata" | "title" | "desc" | "style" | "filter"
    )
}

struct Lecteur<'p> {
    polices: &'p mut Polices,
    rapport: RapportSvg,
    out: Vec<Polyligne>,
    tolerance: f64,
    styles: Styles,
    /// Tracés sans trait ni remplissage.
    invisibles: Vec<Polyligne>,
}

impl Lecteur<'_> {
    /// La première police installée de la liste `font-family`.
    fn police(&mut self, p: &Props) -> Resultat<String> {
        let poids = p.get("font-weight").trim().to_lowercase();
        let penche = p.get("font-style").trim().to_lowercase();
        let gras = matches!(poids.as_str(), "bold" | "bolder") || poids.parse::<u32>().is_ok_and(|n| n >= 600);
        let italique = penche.starts_with("italic") || penche.starts_with("oblique");
        let graisse = format!("{}{}", if gras { " Bold" } else { "" }, if italique { " Italic" } else { "" });
        let mut noms: Vec<&str> = p
            .get("font-family")
            .split(',')
            .map(|n| n.trim().trim_matches(|c| c == '\'' || c == '"').trim())
            .filter(|n| !n.is_empty())
            .collect();
        if noms.is_empty() {
            noms.push("sans-serif");
        }
        let mut secours = None;
        for nom in &noms {
            let commune = generique(nom);
            let (police, exacte) = self.polices.variante(commune.unwrap_or(nom), &graisse)?;
            if commune.is_some() {
                secours = Some(police);
                break;
            }
            if exacte {
                return Ok(police);
            }
        }
        let (police, _) = self.polices.variante(noms[0], &graisse)?;
        if generique(noms[0]).is_none() {
            *self.rapport.substitutions.entry(noms[0].to_string()).or_insert(0) += 1;
        }
        Ok(secours.unwrap_or(police))
    }

    fn style(&mut self, p: &Props) -> Resultat<Style> {
        let police = self.police(p)?;
        let ecart = p.get("letter-spacing");
        let ecart = if nombres(ecart).is_empty() { 0.0 } else { taille_police(ecart, p.taille) };
        // ligne de base demandée : de combien descendre, en cadratins
        let base = match p.get("dominant-baseline") {
            "middle" => 0.26,
            "central" => 0.35,
            "hanging" => 0.73,
            "text-before-edge" | "text-top" => 0.9,
            _ => 0.0,
        };
        // `font-size` est un cadratin ; le contour attend une capitale
        let capitale = p.taille * self.polices.rapport_cadratin(&police)?;
        let serre = !p.get("font-kerning").trim().eq_ignore_ascii_case("none");
        let mots = mesure(p.get("word-spacing"), p.taille, p.taille).unwrap_or(0.0);
        Ok((police, capitale, ecart, p.taille * base, serre, mots))
    }

    fn texte<'a, 'i>(
        &mut self,
        e: Node<'a, 'i>,
        parent: Option<&Props>,
        r: &mut Reemplois<'a, 'i>,
        vue: Vue,
    ) -> Resultat<Vec<Polyligne>> {
        let mut t = Ecrit::default();
        let mut autour = Autour { styles: &self.styles, reemplois: r, tolerance: self.tolerance, vue };
        t.descend(e, parent, None, 0.0, &mut autour, &mut self.rapport);
        if t.lettres.last().is_some_and(|l| l.0 == ' ' && !t.styles[l.1].garde_blancs()) {
            t.lettres.pop();
        }
        if t.lettres.iter().all(|l| l.0.is_whitespace()) {
            return Ok(Vec::new());
        }
        let mut faits: HashMap<usize, Style> = HashMap::new();
        let mut blocs: Vec<Bloc> = Vec::new();
        let (mut cx, mut cy) = (0.0, 0.0);
        let mut suivie = None;
        let mut i = 0;
        while i < t.lettres.len() {
            let n = t.lettres[i].1;
            if let std::collections::hash_map::Entry::Vacant(v) = faits.entry(n) {
                v.insert(self.style(&t.styles[n])?);
            }
            let (police, capitale, ecart, base, serre, mots) = &faits[&n];
            let [mut x, mut y, dx, dy] = [0, 1, 2, 3].map(|k: usize| t.places[k].get(&i).copied());
            let (voie, quitte) = (t.suivies[n], suivie);
            suivie = voie;
            if let Some(v) = voie {
                // `x` compte depuis le départ ; `y` n'a pas de sens
                let depart = t.voies[v].depart;
                if voie != quitte {
                    (cx, cy) = (depart, 0.0);
                }
                y = None;
                x = x.map(|x| x + depart);
            } else if let Some(v) = quitte.map(|q: usize| &t.voies[q]) {
                if let Some((fin, _)) = v.en(v.longueur) {
                    (cx, cy) = fin;
                }
            }
            (cx, cy) = (x.unwrap_or(cx), y.unwrap_or(cy));
            if blocs.is_empty() || voie != quitte || x.is_some() || y.is_some() {
                let ancre = t.styles[n].get("text-anchor").trim().to_string();
                blocs.push(Bloc { ancre, debut: cx, fin: cx, suites: Vec::new() });
            }
            (cx, cy) = (cx + dx.unwrap_or(0.0), cy + dy.unwrap_or(0.0));
            let mut j = i + 1;
            while j < t.lettres.len()
                && t.lettres[j].1 == n
                && *ecart == 0.0
                && voie.is_none()
                && *mots == 0.0
                && t.tendues.is_empty()
                && t.tourne.is_empty()
                && !t.places.iter().any(|p| p.contains_key(&j))
            {
                j += 1;
            }
            let mot: String = t.lettres[i..j].iter().map(|l| l.0).collect();
            let mut avance = self.polices.largeur(&mot, *capitale, police, *serre)?;
            // la paire se lit aussi d'un `tspan` au suivant
            if let Some(&(c, m)) = t.lettres.get(j).filter(|l| *serre && t.suivies[l.1] == voie) {
                let apres = match faits.get(&m) {
                    Some(s) => s.clone(),
                    None => self.style(&t.styles[m])?,
                };
                if (&apres.0, apres.1) == (police, *capitale) && !t.places[..2].iter().any(|p| p.contains_key(&j)) {
                    avance += self.polices.crenage(t.lettres[j - 1].0, c, *capitale, police)?;
                }
            }
            avance += mots * mot.matches(' ').count() as f64;
            if let Some(b) = blocs.last_mut() {
                b.suites.push(Suite {
                    voie,
                    rang: i,
                    avance,
                    large: 1.0,
                    texte: mot,
                    x: cx,
                    y: cy + (base - t.hausses[n]),
                    capitale: *capitale,
                    police: police.clone(),
                    serre: *serre,
                });
                cx += avance + ecart;
                b.fin = cx;
            }
            i = j;
        }
        for &(debut, fin, voulue, etire) in &t.tendues {
            for b in &mut blocs {
                let Some(p) = b.suites.iter().position(|s| (debut..fin).contains(&s.rang)) else { continue };
                let q = p + fin - debut;
                if q > b.suites.len() || b.suites[q - 1].rang != fin - 1 {
                    continue; // coupée par une position
                }
                let a = b.suites[p].x;
                let ecart = faits[&t.lettres[fin - 1].1].2;
                let la = &b.suites[q - 1];
                let reste = voulue - (la.x + la.avance - a + ecart);
                let k = if voulue - reste > 0.0 { voulue / (voulue - reste) } else { 1.0 };
                let n = q - p;
                let pas = if n > 1 { reste / (n - 1) as f64 } else { 0.0 };
                for (i, s) in b.suites[p..q].iter_mut().enumerate() {
                    if etire {
                        (s.x, s.avance, s.large) = (a + (s.x - a) * k, s.avance * k, s.large * k);
                    } else {
                        s.x += pas * i as f64;
                    }
                }
                // ce qui suit recule d'autant — d'un pas de plus si l'on
                // espace, la norme ayant compté chaque lettre
                let suite = if etire { reste } else { pas * n as f64 };
                b.fin += if q < b.suites.len() || etire { suite } else { pas * (n - 1) as f64 };
                b.suites[q..].iter_mut().for_each(|s| s.x += suite);
            }
        }
        let mut out = Vec::new();
        for b in blocs {
            let decale = match b.ancre.as_str() {
                "middle" => (b.debut - b.fin) / 2.0,
                "end" => b.debut - b.fin,
                _ => 0.0,
            };
            for s in b.suites.iter().filter(|s| !s.texte.trim().is_empty()) {
                let (si, co) = t.tourne.get(&s.rang).copied().unwrap_or(0.0).to_radians().sin_cos();
                // chaque lettre se pose par son milieu, et tourne avec le
                // tracé ; celle dont le milieu tombe à côté ne se voit pas
                let milieu = s.avance / 2.0;
                let pose = match s.voie {
                    None => ((s.x + decale + milieu, 0.0), (1.0, 0.0)),
                    Some(v) => match t.voies[v].en(s.x + decale + milieu) {
                        Some(pose) => pose,
                        None => continue,
                    },
                };
                for poly in self.polices.contours(&s.texte, s.capitale, &s.police, self.tolerance, s.serre)? {
                    // un glyphe monte, un SVG descend
                    let ((ox, oy), (c, d)) = pose;
                    out.push(match s.voie {
                        None if si != 0.0 || co != 1.0 || s.large != 1.0 => poly
                            .into_iter()
                            .map(|(px, py)| (px * s.large, py))
                            .map(|(u, v)| (s.x + decale + u * co + v * si, s.y + u * si - v * co))
                            .collect(),
                        None => poly.into_iter().map(|(px, py)| (px + s.x + decale, s.y - py)).collect(),
                        Some(_) => poly
                            .into_iter()
                            .map(|(px, py)| (px - milieu, s.y - py))
                            .map(|(u, v)| (ox + u * c - v * d, oy + u * d + v * c))
                            .collect(),
                    });
                }
            }
        }
        Ok(out)
    }

    fn parcourt<'a, 'i>(
        &mut self,
        e: Node<'a, 'i>,
        m: Matrice,
        props: Option<&Props>,
        r: &mut Reemplois<'a, 'i>,
        vue: Vue,
    ) -> Resultat<()> {
        if e.tag_name().name() != "switch" {
            return self.suite(e.children(), m, props, r, vue);
        }
        // une boîte : sans elle, le type s'appellerait lui-même
        let un: Box<dyn Iterator<Item = Node<'a, 'i>>> = Box::new(choisi(e).into_iter());
        self.suite(un, m, props, r, vue)
    }

    /// Les tracés d'un groupe dans son propre repère, pour en connaître la
    /// boîte ; le reste de la lecture n'en garde rien.
    fn contenu<'a, 'i>(&mut self, e: Node<'a, 'i>, m: Matrice, p: &Props, r: &mut Reemplois<'a, 'i>, vue: Vue) -> Resultat<Vec<Polyligne>> {
        if r.boites >= 3 {
            return Ok(Vec::new()); // boîtes dans des boîtes
        }
        r.boites += 1;
        let avant = (
            std::mem::take(&mut self.out),
            std::mem::take(&mut self.invisibles),
            std::mem::take(&mut self.rapport),
        );
        let fini = self.parcourt(e, m, Some(p), r, vue);
        let mut dedans = std::mem::take(&mut self.out);
        dedans.append(&mut self.invisibles);
        (self.out, self.invisibles, self.rapport) = avant;
        r.boites -= 1;
        fini.map(|()| dedans)
    }

    /// La boîte d'un `clip-path: url(#…)`, ou rien si elle n'est pas sûre.
    fn boite_decoupe<'a, 'i>(&mut self, valeur: &str, r: &mut Reemplois<'a, 'i>, vue: Vue) -> Resultat<Option<crate::geom::Boite>> {
        let nom = || {
            let (dedans, _) = valeur.trim().strip_prefix("url(")?.split_once(')')?;
            dedans.trim().trim_matches(['"', '\'']).strip_prefix('#').map(str::trim)
        };
        let Some((nom, cible)) = nom().and_then(|n| Some((n, *r.par_id.get(n)?))) else { return Ok(None) };
        if cible.tag_name().name() != "clipPath" || cible.attribute("clipPathUnits") == Some("objectBoundingBox") {
            return Ok(None);
        }
        let cle = (nom.to_string(), vue.0.to_bits(), vue.1.to_bits());
        if let Some(b) = r.decoupes.get(&cle) {
            return Ok(*b);
        }
        r.decoupes.insert(cle.clone(), None); // une découpe d'elle-même
        let p = Props::de(cible, None, &self.styles);
        let style = self.styles.de(cible).to_string();
        let m = matrice(cible, &style, p.taille, vue, &mut || Ok(Vec::new()))?;
        let dedans = self.contenu(cible, m, &p, r, vue)?;
        let boite = crate::geom::bornes(&dedans);
        r.decoupes.insert(cle, boite);
        Ok(boite)
    }

    /// Écarte de `out[n..]` les tracés hors de la découpe. Seule sa boîte
    /// compte : ce qui est écarté ne se voit sûrement pas. Ce qui dépasse en
    /// partie reste entier, et se signale.
    fn rogne(&mut self, b: crate::geom::Boite, m: Matrice, n: usize) {
        let coins = [(b.0, b.1), (b.0, b.3), (b.2, b.1), (b.2, b.3)].map(|q| applique(m, q)).to_vec();
        let Some((x0, y0, x1, y1)) = crate::geom::bornes(&[coins]) else { return };
        let marge = MARGE_DECOUPE * (x1 - x0).max(y1 - y0);
        let (x0, y0, x1, y1) = (x0 - marge, y0 - marge, x1 + marge, y1 + marge);
        for poly in self.out.split_off(n) {
            let un = [poly];
            let bornes = crate::geom::bornes(&un);
            let [poly] = un;
            let Some((a, b, c, d)) = bornes else { continue };
            if c < x0 || a > x1 || d < y0 || b > y1 {
                self.invisibles.push(poly);
                self.rapport.rognes += 1;
                continue;
            }
            self.rapport.depassent += usize::from(a < x0 || b < y0 || c > x1 || d > y1);
            self.out.push(poly);
        }
    }

    fn suite<'a, 'i>(
        &mut self,
        elements: impl Iterator<Item = Node<'a, 'i>>,
        m: Matrice,
        props: Option<&Props>,
        r: &mut Reemplois<'a, 'i>,
        vue: Vue,
    ) -> Resultat<()> {
        for enfant in elements.filter(Node::is_element) {
            let tag = enfant.tag_name().name();
            if ecarte(tag) {
                continue;
            }
            let p = Props::de(enfant, props, &self.styles);
            // `display:none` masque l'élément et tout ce qu'il contient :
            // c'est ainsi qu'Inkscape cache un calque
            if p.sans_affichage() {
                continue;
            }
            let groupe = matches!(tag, "g" | "svg" | "a" | "switch");
            let style = self.styles.de(enfant).to_string();
            let cotes = Cotes::de(enfant, &style, p.taille, vue);
            let tolerance = self.tolerance;
            let sienne = matrice(enfant, &style, p.taille, vue, &mut || {
                if groupe { self.contenu(enfant, IDENTITE, &p, r, vue) } else { Ok(primitive(tag, &cotes, tolerance)) }
            })?;
            let mut locale = compose(sienne, m);
            let libre = !std::mem::take(&mut r.decoupe);
            if libre && !self.styles.incomplet && tag != "svg" && !p.get("clip-path").is_empty() {
                if let Some(b) = self.boite_decoupe(p.get("clip-path"), r, vue)? {
                    let n = self.out.len();
                    r.decoupe = true;
                    let un: Box<dyn Iterator<Item = Node<'a, 'i>>> = Box::new(std::iter::once(enfant));
                    self.suite(un, m, props, r, vue)?;
                    self.rogne(b, locale, n);
                    continue;
                }
            }
            if groupe {
                let mut sa_vue = vue;
                if tag == "svg" {
                    // un dessin posé dans un autre a sa place et sa `viewBox`
                    let (cadre, v) = cadre(&cotes, &cotes, p.taille, vue);
                    sa_vue = v;
                    locale = compose(compose(cadre, cotes.pose(p.taille, vue)), locale);
                }
                self.parcourt(enfant, locale, Some(&p), r, sa_vue)?;
                continue;
            }
            let contours = match tag {
                "text" => {
                    let c = self.texte(enfant, props, r, vue)?;
                    self.rapport.textes += usize::from(c.is_empty());
                    c
                }
                _ if p.cache() => continue,
                "tspan" => {
                    self.rapport.textes += 1;
                    continue;
                }
                "image" => {
                    self.rapport.images += 1;
                    continue;
                }
                "use" => {
                    let Some((cible, nom)) = r.cible(enfant) else {
                        self.rapport.usages += 1;
                        continue;
                    };
                    let mut ici = compose(cotes.pose(p.taille, vue), locale);
                    r.en_cours.push(nom);
                    if cible.tag_name().name() == "symbol" {
                        let sien = Cotes::de(cible, self.styles.de(cible), p.taille, vue);
                        let (cadre, sa_vue) = cadre(&cotes, &sien, p.taille, vue);
                        ici = compose(cadre, ici);
                        self.parcourt(cible, ici, Some(&Props::de(cible, Some(&p), &self.styles)), r, sa_vue)?;
                    } else {
                        // une boîte : sans elle, le type s'appellerait lui-même
                        let un: Box<dyn Iterator<Item = Node<'a, 'i>>> = Box::new(std::iter::once(cible));
                        self.suite(un, ici, Some(&p), r, vue)?;
                    }
                    r.en_cours.pop();
                    continue;
                }
                _ => primitive(tag, &cotes, self.tolerance),
            };
            let cache = !self.styles.incomplet && p.invisible(tag) && !contours.is_empty();
            self.rapport.invisibles += usize::from(cache);
            let sortie = if cache { &mut self.invisibles } else { &mut self.out };
            sortie
                .extend(contours.into_iter().map(|c| c.into_iter().map(|q| applique(locale, q)).collect::<Polyligne>()));
        }
        Ok(())
    }
}

fn echelle(racine: Node) -> f64 {
    let boite = nombres(racine.attribute("viewBox").unwrap_or(""));
    let l = longueur_mm(racine.attribute("width").unwrap_or(""));
    let h = longueur_mm(racine.attribute("height").unwrap_or(""));
    if boite.len() < 4 {
        return PX_MM;
    }
    let k = |mm: f64, n: f64| (mm > 0.0 && n > 0.0).then_some(mm / n);
    let (kl, kh) = match (k(l, boite[2]), k(h, boite[3])) {
        (Some(l), Some(h)) => (l, h),
        (un, autre) => return un.or(autre).unwrap_or(PX_MM),
    };
    // des proportions qui ne suivent pas la `viewBox` : le dessin tient
    // entier dans la page, comme à l'écran ; déformé, il suit la largeur
    let cale: Vec<&str> = racine.attribute("preserveAspectRatio").unwrap_or("").split_whitespace().collect();
    if cale.contains(&"none") {
        kl
    } else if (kl - kh).abs() < 1e-3 * kl {
        // d'accord à l'arrondi près : la cote qui porte une unité
        let brut = racine.attribute("width").unwrap_or("").trim().to_lowercase();
        let nue = brut.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ').is_empty();
        if brut.ends_with("px") || nue { kh } else { kl }
    } else if cale.contains(&"slice") {
        kl.max(kh)
    } else {
        kl.min(kh)
    }
}

/// Inkscape comptait 90 pixels par pouce jusqu'à la version 0.92.
fn vieux_pixels(racine: Node, echelle: f64) -> Option<String> {
    if (echelle - PX_MM).abs() > 1e-12 {
        return None;
    }
    let version = racine
        .attributes()
        .find(|a| a.name() == "version" && a.namespace().is_some_and(|n| n.contains("inkscape")))?
        .value();
    let mut m = version.split('.');
    let v: (u32, u32) = (m.next()?.trim().parse().ok()?, m.next()?.trim().parse().ok()?);
    (v < (0, 92)).then(|| {
        format!(
            "Tracé avec Inkscape {version}, qui comptait 90 pixels par pouce au lieu de 96. Sans unité \
             déclarée, ce dessin sort 6,25 % trop petit ; le rétablir demande donc de le grossir de 6,67 %. \
             Le plus sûr est de le réenregistrer depuis un Inkscape récent, qui inscrira des unités explicites."
        )
    })
}

/// Le texte d'un XML, selon sa marque d'ordre ou l'encodage qu'il déclare.
fn decode(brut: &[u8]) -> String {
    use encoding_rs::{Encoding, UTF_8};
    let tete = String::from_utf8_lossy(&brut[..brut.len().min(200)]).into_owned();
    let declare = tete.split("encoding=").nth(1).and_then(|s| {
        let q = s.chars().next()?;
        s[1..].split(q).next()
    });
    let codec = declare.and_then(|n| Encoding::for_label(n.as_bytes())).unwrap_or(UTF_8);
    codec.decode(brut).0.into_owned()
}

/// Les tracés d'un SVG, en millimètres.
pub fn lire(brut: &[u8], tolerance_mm: f64, polices: &mut Polices) -> Resultat<(Vec<Polyligne>, RapportSvg)> {
    let texte = decode(brut);
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(&texte, options).map_err(|e| Erreur(format!("XML illisible : {e}")))?;
    let racine = doc.root_element();
    if racine.tag_name().name() != "svg" {
        return Err(Erreur::new("ce fichier n'est pas un SVG."));
    }
    let ech = echelle(racine);
    let mut base = [ech, 0.0, 0.0, -ech, 0.0, 0.0];
    let boite = nombres(racine.attribute("viewBox").unwrap_or(""));
    if boite.len() >= 4 {
        base = compose([1.0, 0.0, 0.0, 1.0, -boite[0], -boite[1]], base);
    }
    let mut l = Lecteur {
        polices,
        rapport: RapportSvg { echelle_mm: ech, avertissement: vieux_pixels(racine, ech), ..Default::default() },
        out: Vec::new(),
        tolerance: tolerance_mm / ech.max(1e-9),
        styles: Styles::new(racine),
        invisibles: Vec::new(),
    };
    let p = Props::de(racine, None, &l.styles);
    let mut r = Reemplois::de(racine);
    let vue = r.vue;
    l.parcourt(racine, base, Some(&p), &mut r, vue)?;
    if l.out.is_empty() {
        // rien ne se voit : mieux vaut tout montrer que refuser le fichier
        l.out = std::mem::take(&mut l.invisibles);
        (l.rapport.invisibles, l.rapport.rognes, l.rapport.depassent) = (0, 0, 0);
    }
    l.out.retain(|p| p.len() >= 2);
    Ok((l.out, l.rapport))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cote_physique() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60"><g transform="translate(5) scale(2)"><rect x="1" y="1" width="10" height="4"/></g></svg>"#;
        let (p, _) = lire(svg, 0.02, &mut Polices::new()).unwrap();
        let b = crate::geom::bornes(&p).unwrap();
        assert!((b.2 - b.0 - 20.0).abs() < 1e-12 && (b.3 - b.1 - 8.0).abs() < 1e-12);
        assert!((b.0 - 7.0).abs() < 1e-12 && (b.3 + 2.0).abs() < 1e-12);
    }

    #[test]
    fn chemins_compacts() {
        let colle = chemin("M20 19a2 2 0 002-2V5a2 2 0 00-2-2", 0.02);
        assert_eq!(colle, chemin("M20 19 a 2 2 0 0 0 2 -2 V 5 a 2 2 0 0 0 -2 -2", 0.02));
        assert_eq!(*colle[0].last().unwrap(), (20.0, 3.0));
        // après une droite, `s` repart du point courant
        assert_eq!(chemin("M0 0c0 5 5 5 5 0h9s3 4 6 0", 0.02), chemin("M0 0c0 5 5 5 5 0h9c0 0 3 4 6 0", 0.02));
        assert_eq!(chemin("M1 1h4v4zl-3-3", 0.02)[1], vec![(1.0, 1.0), (-2.0, -2.0)]);
    }

    #[test]
    fn reemplois_poses() {
        let lit = |corps: &str| {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">{corps}</svg>"#);
            lire(svg.as_bytes(), 0.02, &mut Polices::new()).unwrap()
        };
        let defs = r##"<defs><symbol id="s" viewBox="0 0 10 10"><rect width="10" height="10"/></symbol><rect id="r" width="9" height="9"/><use id="u" href="#r" x="5"/></defs>"##;
        let (p, _) = lit(&format!(r##"{defs}<use href="#s" x="10" width="40" height="20"/>"##));
        assert_eq!(crate::geom::bornes(&p).unwrap(), (20.0, -20.0, 40.0, 0.0));
        let (p, _) = lit(&format!(r##"{defs}<use href="#u" x="1" transform="scale(2)"/>"##));
        assert_eq!(crate::geom::bornes(&p).unwrap(), (12.0, -18.0, 30.0, 0.0));
        let (p, _) = lit(r#"<svg x="10" y="5" width="40" height="20" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>"#);
        assert_eq!(crate::geom::bornes(&p).unwrap(), (20.0, -25.0, 40.0, -5.0));
        // qui s'appelle lui-même, ou n'existe pas : compté, jamais suivi
        let (p, r) = lit(r##"<g id="g"><use href="#g"/></g><use href="#rien"/>"##);
        assert!(p.is_empty() && r.usages == 2);
    }

    #[test]
    fn calque_masque_ecarte() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><g style="display:none"><rect width="9" height="9"/></g><line x2="3"/></svg>"#;
        assert_eq!(lire(svg, 0.02, &mut Polices::new()).unwrap().0.len(), 1);
    }

    fn lit(corps: &str) -> (Vec<Polyligne>, RapportSvg) {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">{corps}</svg>"#);
        lire(svg.as_bytes(), 0.02, &mut Polices::new()).unwrap()
    }

    #[test]
    fn feuille_de_style() {
        let style = "<style>/* x */ .n{display:none} g > .r{fill:none} #v{visibility:hidden} rect{fill:red}</style>";
        let (p, r) = lit(&format!(
            r#"{style}<g><rect class="n" width="9" height="9"/><rect class="r" width="8" height="8"/></g><rect id="v" width="7" height="7"/><rect class="r" width="6" height="6"/>"#
        ));
        assert_eq!((p.len(), r.invisibles), (1, 1));
    }

    #[test]
    fn invisible_ecarte() {
        let icone = r#"<path d="M0 0h24v24H0z" fill="none"/>"#;
        let (p, r) = lit(&format!(r#"{icone}<path d="M5 5h9v9z"/><line x2="4"/>"#));
        assert_eq!((p.len(), r.invisibles), (2, 1));
        // rien d'autre : montré plutôt que refusé
        let (p, r) = lit(icone);
        assert_eq!((p.len(), r.invisibles), (1, 0));
        // une règle illisible : on ne sait plus ce qui se voit
        let (p, _) = lit(&format!("<style>path[d]{{stroke:red}}</style>{icone}<line x2=\"4\"/>"));
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn cotes_et_transformations_css() {
        let boite = |corps: &str| {
            let b = crate::geom::bornes(&lit(corps).0).unwrap();
            [b.0, -b.3, b.2, -b.1].map(|v| (v / PX_MM * 1e6).round() / 1e6)
        };
        let r = |a: &str| boite(&format!(r#"<rect x="20" y="20" width="60" height="30" {a}/>"#));
        assert_eq!(boite(r#"<rect x="10%" y="1em" width="20%" height="1cm"/>"#)[..3], [10.0, 16.0, 30.0]);
        assert_eq!(r(r#"style="width:10px;transform:translate(10%,5px)""#), [30.0, 25.0, 40.0, 55.0]);
        // un quart de tour autour de son propre centre
        let demi = "transform:rotate(90deg);transform-box:fill-box;transform-origin:center";
        assert_eq!(r(&format!(r#"style="{demi}""#)), [35.0, 5.0, 65.0, 65.0]);
        assert_eq!(boite(&format!(r#"<g style="{demi}"><rect x="20" y="20" width="60" height="30"/></g>"#)), [35.0, 5.0, 65.0, 65.0]);
        let svg = |p: &str| {
            boite(&format!(
                r#"<svg x="50" width="100" height="50" viewBox="0 0 10 10" preserveAspectRatio="{p}"><rect width="10" height="10"/></svg>"#
            ))
        };
        assert_eq!(svg("none"), [50.0, 0.0, 150.0, 50.0]);
        assert_eq!(svg("xMaxYMin"), [100.0, 0.0, 150.0, 50.0]);
        let (p, _) = lit(r#"<switch><foreignObject/><rect width="9" height="9"/><rect width="8" height="8"/></switch>"#);
        assert_eq!(p.len(), 1);
    }

    #[test]
    fn longueur_de_texte_imposee() {
        let large = |a: &str| {
            let b = crate::geom::bornes(&lit(&format!(r#"<text font-family="Arial" font-size="20" {a}>HIH</text>"#)).0).unwrap();
            (b.2 - b.0) / PX_MM
        };
        // les blancs de part et d'autre du H : 3,2, étirés avec les lettres
        let (pose, etire) = (large(r#"textLength="200""#), large(r#"textLength="200" lengthAdjust="spacingAndGlyphs""#));
        assert!((pose - 196.8).abs() < 0.3 && (etire - 181.4).abs() < 0.3, "{pose} {etire}");
    }

    #[test]
    fn decoupes() {
        let d = |clip: &str, a: &str| {
            let (p, r) = lit(&format!(
                r#"<clipPath id="c" {clip}><rect width="50" height="50"/></clipPath><g clip-path="url(#c)" {a}><rect width="9" height="9"/><rect x="40" width="30" height="9"/><rect x="80" width="9" height="9"/></g>"#
            ));
            (p.len(), r.rognes, r.depassent)
        };
        assert_eq!(d("", ""), (2, 1, 1));
        assert_eq!(d("", r#"transform="scale(3) rotate(20)""#).0, 2);
        assert_eq!(d(r#"transform="scale(2)""#, ""), (3, 0, 0));
        assert_eq!(d(r#"clipPathUnits="objectBoundingBox""#, ""), (3, 0, 0));
        assert_eq!(d("", r#"style="clip-path:none""#), (3, 0, 0));
        // tout est caché : mieux vaut tout montrer que refuser le fichier
        assert_eq!(d(r#"transform="translate(900)""#, ""), (3, 0, 0));
        // une découpe qui se découpe elle-même
        let (p, _) = lit(r##"<clipPath id="c"><g clip-path="url(#c)"><rect width="9" height="9"/></g></clipPath><rect width="5" height="5" clip-path="url(#c)"/>"##);
        assert_eq!(p.len(), 1);
    }

    #[test]
    fn crenage() {
        let large = |style: &str, texte: &str| {
            let t = format!(r#"<text font-family="Arial" font-size="40" style="{style}">{texte}</text>"#);
            let (p, _) = lit(&t);
            p.iter().flatten().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max)
        };
        let (serre, large_) = (large("", "AVAV"), large("font-kerning:none", "AVAV"));
        assert!(serre < large_ - 1.5, "{serre} {large_}");
        // la paire se lit aussi d'un `tspan` au suivant
        assert!((large("", "A<tspan>V</tspan>AV") - serre).abs() < 1e-9);
    }

    #[test]
    fn texte_sur_un_trace() {
        // tête en bas, de droite à gauche ; ce qui dépasse ne se voit pas
        let t = r##"<path id="p" d="M50 20H30" fill="none"/><text font-size="8"><textPath href="#p">HHHHHHHHH</textPath></text>"##;
        let (p, r) = lit(t);
        assert!(p.len() < 5 && p.iter().flatten().all(|q| q.1 < -19.9 * 0.26 && q.0 < 51.0 * 0.27), "{p:?}");
        assert_eq!(r.textes, 0);
        let (_, r) = lit(r##"<rect width="9" height="9"/><text>a<textPath href="#rien">b</textPath></text>"##);
        assert_eq!(r.textes, 1);
    }

    #[test]
    fn police_raccourcie() {
        assert_eq!(raccourci("italic bold 12px/1.2 Georgia, serif").unwrap(), ["italic", "bold", "12px", "Georgia, serif"]);
        assert!(raccourci("inherit").is_none());
    }
}
