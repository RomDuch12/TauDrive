//! Lecture SVG. Portage de `svgread.py` : l'axe Y descend, l'unité est
//! dans `width`/`viewBox`, l'arc se donne par son point d'arrivée.

use crate::geom::{cubique, Point, Polyligne};
use crate::nombres::{nombres, nombres_arc};
use crate::polices::{eleve, Polices};
use crate::trace::{applique, compose, Matrice, IDENTITE};
use crate::{Erreur, Resultat};
use roxmltree::Node;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, TAU};

const PX_MM: f64 = 25.4 / 96.0;

#[derive(Default)]
pub struct RapportSvg {
    pub echelle_mm: f64,
    pub textes: usize,
    pub images: usize,
    pub usages: usize,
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

fn primitive(tag: &str, e: Node, tolerance: f64) -> Vec<Polyligne> {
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
            let (rx, ry) = if tag == "circle" { (n("r"), n("r")) } else { (n("rx"), n("ry")) };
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

const HERITEES: [&str; 4] = ["font-family", "text-anchor", "visibility", "letter-spacing"];
const PRESENTATION: [&str; 6] = ["font-size", "font-family", "text-anchor", "visibility", "letter-spacing", "display"];

impl Props {
    fn de(e: Node, parent: Option<&Props>) -> Props {
        let base = parent.map_or(16.0, |p| p.taille);
        let mut p: HashMap<&'static str, String> = parent
            .map(|q| q.p.iter().filter(|(k, _)| HERITEES.contains(k)).map(|(k, v)| (*k, v.clone())).collect())
            .unwrap_or_default();
        for cle in PRESENTATION {
            if let Some(v) = e.attribute(cle) {
                p.insert(cle, v.trim().to_string());
            }
        }
        for decl in e.attribute("style").unwrap_or("").split(';') {
            if let Some((cle, v)) = decl.split_once(':') {
                let cle = cle.trim().to_lowercase();
                if let Some(c) = PRESENTATION.iter().find(|c| **c == cle) {
                    p.insert(c, v.trim().to_string());
                }
            }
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

    fn ancre(&self) -> String {
        self.p.get("text-anchor").cloned().unwrap_or_else(|| "start".into())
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

struct Suite {
    texte: String,
    x: f64,
    y: f64,
    capitale: f64,
    police: String,
}

/// Les éléments qu'un `use` peut appeler, et ceux en cours. `reste` borne
/// leur nombre : dix `use` de dix `use`, dix fois de suite, font dix
/// milliards de copies.
struct Reemplois<'a, 'i> {
    par_id: HashMap<&'a str, Node<'a, 'i>>,
    en_cours: Vec<&'a str>,
    reste: usize,
    vue: (f64, f64),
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
        let vue = if b.len() >= 4 { (b[2], b[3]) } else { (0.0, 0.0) };
        Reemplois { par_id, en_cours: Vec::new(), reste: 100_000, vue }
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

    /// Loge la `viewBox` d'un symbole dans son `use`, centrée, sans la
    /// déformer.
    fn cadre(&self, e: Node, symbole: Node) -> Matrice {
        let b = nombres(symbole.attribute("viewBox").unwrap_or(""));
        if b.len() < 4 || b[2] <= 0.0 || b[3] <= 0.0 {
            return IDENTITE;
        }
        let lit = |nom: &str, vue: f64| {
            let non_vide = |n: Node| n.attribute(nom).filter(|v| !v.is_empty()).map(str::to_string);
            cote(non_vide(e).or_else(|| non_vide(symbole)).as_deref(), vue)
        };
        let (l, h) = (lit("width", self.vue.0), lit("height", self.vue.1));
        if l <= 0.0 || h <= 0.0 {
            return IDENTITE;
        }
        let k = (l / b[2]).min(h / b[3]);
        [k, 0.0, 0.0, k, (l - b[2] * k) / 2.0 - b[0] * k, (h - b[3] * k) / 2.0 - b[1] * k]
    }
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
}

impl Lecteur<'_> {
    fn ajoute(&mut self, blocs: &mut [(Vec<Suite>, String)], curseur: &mut Point, texte: &str, p: &Props, taille: f64) -> Resultat<()> {
        if texte.is_empty() {
            return Ok(());
        }
        // les blancs se résument à une espace, sans disparaître
        let mut nu = texte.split_whitespace().collect::<Vec<_>>().join(" ");
        if nu.is_empty() {
            nu.push(' ');
        } else {
            if texte.starts_with(char::is_whitespace) {
                nu.insert(0, ' ');
            }
            if texte.ends_with(char::is_whitespace) {
                nu.push(' ');
            }
        }
        let famille = Some(p.get("font-family")).filter(|f| !f.is_empty()).unwrap_or("sans-serif");
        let nom = famille.split(',').next().unwrap_or("").trim().trim_matches(|c| c == '\'' || c == '"');
        let nom = if nom.is_empty() { "Arial" } else { nom };
        let (police, exacte) = self.polices.resoudre(nom)?;
        if !exacte {
            *self.rapport.substitutions.entry(nom.to_string()).or_insert(0) += 1;
        }
        // `font-size` est un cadratin ; le contour attend une capitale
        let capitale = taille * self.polices.rapport_cadratin(&police)?;
        let avance = self.polices.largeur(&nu, capitale, &police)?;
        if let Some(b) = blocs.last_mut() {
            b.0.push(Suite { texte: nu, x: curseur.0, y: curseur.1, capitale, police });
        }
        curseur.0 += avance;
        Ok(())
    }

    fn texte(&mut self, e: Node, parent: Option<&Props>) -> Resultat<Vec<Polyligne>> {
        let props = Props::de(e, parent);
        if props.cache() {
            return Ok(Vec::new());
        }
        let premier = |n: Node, cle: &str| nombres(n.attribute(cle).unwrap_or("")).first().copied();
        let mut curseur = (premier(e, "x").unwrap_or(0.0), premier(e, "y").unwrap_or(0.0));
        let mut blocs: Vec<(Vec<Suite>, String)> = vec![(Vec::new(), props.ancre())];
        self.ajoute(&mut blocs, &mut curseur, &tete(e), &props, props.taille)?;
        for t in e.children().filter(Node::is_element) {
            if t.tag_name().name() == "tspan" {
                let tp = Props::de(t, Some(&props));
                let (tx, ty) = (premier(t, "x"), premier(t, "y"));
                if tx.is_some() || ty.is_some() {
                    curseur = (tx.unwrap_or(curseur.0), ty.unwrap_or(curseur.1));
                    if blocs.last().is_some_and(|b| b.0.is_empty()) {
                        blocs.pop();
                    }
                    blocs.push((Vec::new(), tp.ancre()));
                }
                curseur.0 += premier(t, "dx").unwrap_or(0.0);
                curseur.1 += premier(t, "dy").unwrap_or(0.0);
                if !tp.cache() {
                    let tout: String = t.descendants().filter(Node::is_text).filter_map(|n| n.text()).collect();
                    self.ajoute(&mut blocs, &mut curseur, &tout, &tp, tp.taille)?;
                }
            }
            self.ajoute(&mut blocs, &mut curseur, &queue(t), &props, props.taille)?;
        }
        let mut out = Vec::new();
        for (mut suites, ancre) in blocs {
            suites.retain(|s| !s.texte.trim().is_empty());
            let Some(debut) = suites.first().map(|s| s.x) else { continue };
            let mut fin = f64::NEG_INFINITY;
            for s in &suites {
                fin = fin.max(s.x + self.polices.largeur(&s.texte, s.capitale, &s.police)?);
            }
            let decale = match ancre.trim() {
                "middle" => -(fin - debut) / 2.0,
                "end" => -(fin - debut),
                _ => 0.0,
            };
            for s in &suites {
                for poly in self.polices.contours(&s.texte, s.capitale, &s.police, self.tolerance)? {
                    // un glyphe monte, un SVG descend
                    out.push(poly.into_iter().map(|(px, py)| (px + s.x + decale, s.y - py)).collect());
                }
            }
        }
        Ok(out)
    }

    fn parcourt<'a, 'i>(&mut self, e: Node<'a, 'i>, m: Matrice, props: Option<&Props>, r: &mut Reemplois<'a, 'i>) -> Resultat<()> {
        self.suite(e.children(), m, props, r)
    }

    fn suite<'a, 'i>(
        &mut self,
        elements: impl Iterator<Item = Node<'a, 'i>>,
        m: Matrice,
        props: Option<&Props>,
        r: &mut Reemplois<'a, 'i>,
    ) -> Resultat<()> {
        for enfant in elements.filter(Node::is_element) {
            let tag = enfant.tag_name().name();
            if ecarte(tag) {
                continue;
            }
            let p = Props::de(enfant, props);
            // `display:none` masque l'élément et tout ce qu'il contient :
            // c'est ainsi qu'Inkscape cache un calque
            if p.sans_affichage() {
                continue;
            }
            let mut locale = compose(transformation(enfant.attribute("transform").unwrap_or("")), m);
            if matches!(tag, "g" | "svg" | "a" | "switch") {
                if tag == "svg" {
                    // un dessin posé dans un autre a sa place et sa `viewBox`
                    let (x, y) = (cote(enfant.attribute("x"), 0.0), cote(enfant.attribute("y"), 0.0));
                    locale = compose(compose(r.cadre(enfant, enfant), [1.0, 0.0, 0.0, 1.0, x, y]), locale);
                }
                self.parcourt(enfant, locale, Some(&p), r)?;
                continue;
            }
            let contours = match tag {
                "text" => {
                    let c = self.texte(enfant, props)?;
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
                    let (x, y) = (cote(enfant.attribute("x"), 0.0), cote(enfant.attribute("y"), 0.0));
                    let mut ici = compose([1.0, 0.0, 0.0, 1.0, x, y], locale);
                    r.en_cours.push(nom);
                    if cible.tag_name().name() == "symbol" {
                        ici = compose(r.cadre(enfant, cible), ici);
                        self.parcourt(cible, ici, Some(&Props::de(cible, Some(&p))), r)?;
                    } else {
                        // une boîte : sans elle, le type s'appellerait lui-même
                        let un: Box<dyn Iterator<Item = Node<'a, 'i>>> = Box::new(std::iter::once(cible));
                        self.suite(un, ici, Some(&p), r)?;
                    }
                    r.en_cours.pop();
                    continue;
                }
                _ => primitive(tag, enfant, self.tolerance),
            };
            self.out
                .extend(contours.into_iter().map(|c| c.into_iter().map(|q| applique(locale, q)).collect::<Polyligne>()));
        }
        Ok(())
    }
}

fn echelle(racine: Node) -> f64 {
    let boite = nombres(racine.attribute("viewBox").unwrap_or(""));
    let l = longueur_mm(racine.attribute("width").unwrap_or(""));
    let h = longueur_mm(racine.attribute("height").unwrap_or(""));
    if boite.len() >= 4 && boite[2] > 0.0 {
        let brut = racine.attribute("width").unwrap_or("").trim().to_lowercase();
        let nue = brut.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ').is_empty();
        if l > 0.0 && !brut.ends_with("px") && !nue {
            return l / boite[2];
        }
        if h > 0.0 && boite[3] > 0.0 {
            return h / boite[3];
        }
    }
    PX_MM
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
    };
    l.parcourt(racine, base, None, &mut Reemplois::de(racine))?;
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
}
