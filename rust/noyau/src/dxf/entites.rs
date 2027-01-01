//! Les entités d'un DXF : lues, transformées, mises en tracé.

use super::fichier::{point, unicode, Bloc, Brute, Dessin, Jeton};
use super::maths::*;
use super::repere;
use crate::nombres::proche;
use std::f64::consts::TAU;

#[derive(Clone, Debug)]
pub enum Arete {
    Ligne(V3, V3),
    Arc { centre: V3, rayon: f64, debut: f64, fin: f64 },
    /// Dans le repère de la hachure ; paramètres en radians.
    Ellipse(Ellipse),
    Spline(Spline),
}

#[derive(Clone, Debug)]
pub enum Bord {
    Polyligne { points: Vec<(f64, f64, f64)>, ferme: bool },
    Aretes(Vec<Arete>),
}

#[derive(Clone, Debug)]
pub struct Texte {
    pub texte: String,
    pub style: String,
    pub insertion: V3,
    pub second: Option<V3>,
    pub hauteur: f64,
    pub largeur: f64,
    pub oblique: f64,
    pub rotation: f64,
    pub halign: i64,
    pub valign: i64,
    pub ext: V3,
    /// 2 : à l'envers, 4 : tête en bas.
    pub miroir: i64,
}

#[derive(Clone, Debug)]
pub struct TexteMultiple {
    pub texte: String,
    pub style: String,
    pub insertion: V3,
    pub hauteur: f64,
    pub ancrage: i64,
    pub interligne: f64,
    pub rotation: Option<f64>,
    pub direction: Option<V3>,
    pub ext: V3,
}

#[derive(Clone, Debug)]
pub enum Forme {
    Ligne(V3, V3),
    Arc { centre: V3, rayon: f64, debut: f64, fin: f64, ext: V3 },
    Ellipse(Ellipse),
    /// Polyligne plane, à renflements.
    Plane { points: Vec<(V3, f64)>, elevation: Option<f64>, ferme: bool, ext: V3 },
    Espace { points: Vec<V3>, ferme: bool },
    Spline(Spline),
    Quad { p: [V3; 4], ext: V3 },
    Hachure { bords: Vec<Bord>, elevation: f64, ext: V3 },
    Texte(Texte),
    TexteMultiple(TexteMultiple),
    /// Lue, mais sans tracé possible.
    Illisible,
    /// Un type qu'on compte sans le rendre.
    Autre,
}

#[derive(Clone, Debug)]
pub struct Entite {
    pub genre: String,
    pub calque: String,
    pub forme: Forme,
}

fn positif(v: Option<f64>, defaut: f64) -> f64 {
    v.filter(|v| *v > 0.0).unwrap_or(defaut)
}

impl Entite {
    pub fn lire(e: &Brute) -> Entite {
        let ext = e.extrusion();
        let p = |c: i32| e.p(c).unwrap_or_default();
        let f = |c: i32, d: f64| e.f(c).unwrap_or(d);
        let forme = match e.genre {
            "LINE" => Forme::Ligne(p(10), p(11)),
            "CIRCLE" => Forme::Arc { centre: p(10), rayon: f(40, 1.0), debut: 0.0, fin: 360.0, ext },
            "ARC" => Forme::Arc { centre: p(10), rayon: f(40, 1.0), debut: f(50, 0.0), fin: f(51, 360.0), ext },
            "ELLIPSE" => Forme::Ellipse(Ellipse {
                centre: p(10),
                grand: e.p(11).unwrap_or(X),
                extrusion: ext,
                ratio: f(40, 1.0),
                debut: f(41, 0.0),
                fin: f(42, TAU),
            }),
            "LWPOLYLINE" => {
                let mut points: Vec<(V3, f64)> = Vec::new();
                for (i, j) in e.jetons.iter().enumerate() {
                    match j.c {
                        10 => points.push((point(&e.jetons, i).z(0.0), 0.0)),
                        42 => {
                            if let Some(d) = points.last_mut() {
                                d.1 = j.f();
                            }
                        }
                        _ => {}
                    }
                }
                Forme::Plane { points, elevation: Some(f(38, 0.0)), ferme: e.i(70).unwrap_or(0) & 1 != 0, ext }
            }
            "POLYLINE" => {
                let drapeaux = e.i(70).unwrap_or(0);
                let ferme = drapeaux & 1 != 0;
                let ou = |s: &Brute| s.p(10).unwrap_or_default();
                if drapeaux & (16 | 64) != 0 {
                    Forme::Illisible
                } else if drapeaux & 8 != 0 {
                    Forme::Espace { points: e.sommets.iter().map(ou).collect(), ferme }
                } else {
                    let points = e.sommets.iter().map(|s| (ou(s), s.f(42).unwrap_or(0.0))).collect();
                    Forme::Plane { points, elevation: e.p(10).map(|p| p.z), ferme, ext }
                }
            }
            "SPLINE" | "HELIX" => Forme::Spline(spline(e)),
            "SOLID" | "TRACE" => {
                let c = p(12);
                Forme::Quad { p: [p(10), p(11), c, e.p(13).unwrap_or(c)], ext }
            }
            "HATCH" => hachure(e, ext),
            "TEXT" => Forme::Texte(Texte {
                texte: unicode(e.s(1).unwrap_or("")),
                style: e.s(7).map_or("Standard".into(), unicode),
                insertion: p(10),
                second: e.p(11),
                hauteur: e.f(40).map_or(0.0, |h| positif(Some(h), 2.5)),
                largeur: positif(e.f(41), 1.0),
                oblique: f(51, 0.0),
                rotation: f(50, 0.0),
                halign: e.i(72).filter(|v| (0..6).contains(v)).unwrap_or(0),
                miroir: e.i(71).unwrap_or(0),
                valign: e.i(73).filter(|v| (0..4).contains(v)).unwrap_or(0),
                ext,
            }),
            "MTEXT" => {
                let brut: String = e.jetons.iter().filter(|j| j.c == 3).map(|j| j.v).chain(e.s(1)).collect();
                Forme::TexteMultiple(TexteMultiple {
                    texte: unicode(&brut),
                    style: e.s(7).map_or("Standard".into(), unicode),
                    insertion: p(10),
                    hauteur: e.f(40).map_or(0.0, |h| positif(Some(h), 2.5)),
                    ancrage: e.i(71).filter(|v| (1..10).contains(v)).unwrap_or(1),
                    interligne: f(44, 1.0).clamp(0.25, 4.0),
                    rotation: e.f(50),
                    direction: e.p(11).filter(|d| d.norme() > 1e-12),
                    ext,
                })
            }
            _ => Forme::Autre,
        };
        Entite { genre: e.genre.to_string(), calque: e.calque(), forme }
    }

    /// L'entité transformée ; vide si elle ne peut pas l'être.
    pub fn transforme(&self, m: &M44) -> Vec<Entite> {
        let avec = |genre: &str, forme: Forme| Entite { genre: genre.into(), calque: self.calque.clone(), forme };
        let g = self.genre.as_str();
        match &self.forme {
            Forme::Ligne(a, b) => vec![avec(g, Forme::Ligne(m.pt(*a), m.pt(*b)))],
            Forme::Arc { centre, rayon, debut, fin, ext } => {
                let t = Passage::new(*ext, m);
                if !t.uniforme {
                    if rayon.abs() <= 1e-12 {
                        return Vec::new();
                    }
                    let e = Ellipse::arc(*centre, *rayon, *ext, *debut, *fin).transforme(m);
                    return e.map(|e| avec("ELLIPSE", Forme::Ellipse(e))).into_iter().collect();
                }
                let (mut d, mut f) = (*debut, *fin);
                if g == "ARC" && !proche(balayage(d, f, 360.0), 360.0, 1e-9, 0.0) {
                    let (s, e) = t.arc(d.to_radians(), f.to_radians());
                    (d, f) = (s.to_degrees(), e.to_degrees());
                }
                vec![avec(
                    g,
                    Forme::Arc {
                        centre: t.pt(*centre),
                        rayon: t.longueur(v3(*rayon, 0.0, 0.0)),
                        debut: d,
                        fin: f,
                        ext: t.apres.uz,
                    },
                )]
            }
            Forme::Ellipse(e) => e.transforme(m).map(|e| avec(g, Forme::Ellipse(e))).into_iter().collect(),
            Forme::Plane { points, elevation, ferme, ext } => {
                let t = Passage::new(*ext, m);
                let z = |p: V3| elevation.map_or(p, |e| p.z(e));
                if !t.uniforme && points.iter().any(|p| p.1 != 0.0) {
                    return self.eclate(points, elevation, *ferme, *ext).iter().flat_map(|e| e.transforme(m)).collect();
                }
                let points: Vec<_> = points.iter().map(|&(p, b)| (t.pt(z(p)), b)).collect();
                let elevation = points.first().map(|p| p.0.z).or(*elevation);
                vec![avec(g, Forme::Plane { points, elevation, ferme: *ferme, ext: t.apres.uz })]
            }
            Forme::Espace { points, ferme } => {
                vec![avec(g, Forme::Espace { points: points.iter().map(|p| m.pt(*p)).collect(), ferme: *ferme })]
            }
            Forme::Spline(s) => vec![avec(
                g,
                Forme::Spline(Spline {
                    controles: s.controles.iter().map(|p| m.pt(*p)).collect(),
                    passages: s.passages.iter().map(|p| m.pt(*p)).collect(),
                    tangentes: s.tangentes.map(|(a, b)| (m.dir(a), m.dir(b))),
                    ..s.clone()
                }),
            )],
            Forme::Quad { p, ext } => {
                let t = Passage::new(*ext, m);
                vec![avec(g, Forme::Quad { p: p.map(|p| t.pt(p)), ext: t.apres.uz })]
            }
            Forme::Hachure { bords, elevation, ext } => {
                let t = Passage::new(*ext, m);
                let bords = bords.iter().map(|b| bord_transforme(b, &t, *elevation)).collect();
                let elevation = t.pt(v3(0.0, 0.0, *elevation)).z;
                vec![avec(g, Forme::Hachure { bords, elevation, ext: t.apres.uz })]
            }
            Forme::Texte(x) => vec![avec(g, Forme::Texte(texte_transforme(x, m)))],
            Forme::TexteMultiple(x) => vec![avec(g, Forme::TexteMultiple(multiple_transforme(x, m)))],
            Forme::Illisible | Forme::Autre => vec![self.clone()],
        }
    }

    /// Une polyligne à renflements en segments et arcs.
    fn eclate(&self, points: &[(V3, f64)], elevation: &Option<f64>, ferme: bool, ext: V3) -> Vec<Entite> {
        let z = elevation.unwrap_or_else(|| points.first().map_or(0.0, |p| p.0.z));
        let ocs = Ocs::new(ext);
        let n = points.len();
        let derniers = if ferme { n } else { n.saturating_sub(1) };
        (0..derniers)
            .map(|i| {
                let ((a, b), c) = (points[i], points[(i + 1) % n].0);
                let (genre, forme) = if b == 0.0 || a.z(0.0).egal(c.z(0.0)) {
                    ("LINE", Forme::Ligne(ocs.monde(a.z(z)), ocs.monde(c.z(z))))
                } else {
                    let (a, c) = (a.z(0.0), c.z(0.0));
                    let r = a.distance(c) * (1.0 + b * b) / 4.0 / b;
                    let centre =
                        a + V3::angle((c - a).direction() + (std::f64::consts::FRAC_PI_2 - b.atan() * 2.0)) * r;
                    let (d, f) = if b < 0.0 { (c, a) } else { (a, c) };
                    let deg = |p: V3| (p - centre).direction().to_degrees();
                    ("ARC", Forme::Arc { centre: centre.z(z), rayon: r.abs(), debut: deg(d), fin: deg(f), ext })
                };
                Entite { genre: genre.into(), calque: self.calque.clone(), forme }
            })
            .collect()
    }

    /// Le tracé, ou rien si l'entité est illisible.
    pub fn trace(&self) -> Option<Trace> {
        let mut t = Trace::default();
        match &self.forme {
            Forme::Ligne(a, b) => {
                t.depart = *a;
                t.ligne(*b);
            }
            Forme::Arc { centre, rayon, debut, fin, ext } => {
                if rayon.abs() > 1e-12 {
                    Ellipse::arc(*centre, *rayon, *ext, *debut, *fin).trace(&mut t);
                }
            }
            Forme::Ellipse(e) => {
                if e.grand.egal(NUL) {
                    return None;
                }
                e.trace(&mut t);
            }
            Forme::Plane { points, elevation, ferme, ext } => {
                let z = elevation.unwrap_or_else(|| points.first().map_or(0.0, |p| p.0.z));
                let pts: Vec<_> = points.iter().map(|(p, b)| (p.x, p.y, *b)).collect();
                t = polyligne(&pts, *ferme, &Ocs::new(*ext), z);
            }
            Forme::Espace { points, ferme } => t = par_sommets(points, *ferme),
            Forme::Spline(s) => {
                if !s.trace(&mut t) {
                    return None;
                }
            }
            Forme::Quad { p, ext } => {
                let o = Ocs::new(*ext);
                let mut v = vec![p[0], p[1], p[2]];
                if p[3] != p[2] {
                    v = vec![p[0], p[1], p[3], p[2]];
                }
                t = par_sommets(&v.into_iter().map(|p| o.monde(p)).collect::<Vec<_>>(), true);
            }
            Forme::Hachure { bords, elevation, ext } => {
                let o = Ocs::new(*ext);
                for b in bords {
                    t.joint(match b {
                        Bord::Polyligne { points, ferme } => polyligne(points, *ferme, &o, *elevation),
                        Bord::Aretes(a) => boucle(a, &o, *elevation),
                    });
                }
            }
            _ => return None,
        }
        Some(t)
    }
}

fn par_sommets(p: &[V3], ferme: bool) -> Trace {
    if p.len() < 2 {
        return Trace::default();
    }
    let mut t = Trace::new(p[0]);
    for q in &p[1..] {
        if !t.fin().egal(*q) {
            t.ligne(*q);
        }
    }
    if ferme && !t.pas.is_empty() {
        t.ferme();
    }
    t
}

fn spline(e: &Brute) -> Spline {
    let tous = |c: i32| -> Vec<f64> { e.jetons.iter().filter(|j| j.c == c).map(Jeton::f).collect() };
    let points = |c: i32| -> Vec<V3> {
        (0..e.jetons.len()).filter(|&i| e.jetons[i].c == c).map(|i| point(&e.jetons, i)).collect()
    };
    let tol = e.f(42).unwrap_or(1e-10);
    let chiffres = if tol > 0.0 { -(tol.log10() as i32) } else { 0 };
    let arrondi = |v: f64| {
        if chiffres > 0 {
            format!("{v:.*}", chiffres as usize).parse().unwrap_or(v)
        } else {
            v
        }
    };
    Spline {
        degre: e.i(71).unwrap_or(3).clamp(0, 30) as usize,
        noeuds: tous(40).into_iter().map(arrondi).collect(),
        poids: tous(41),
        controles: points(10),
        passages: points(11),
        tangentes: e.p(12).zip(e.p(13)),
    }
}

// --- hachures --------------------------------------------------------------

fn hachure(e: &Brute, ext: V3) -> Forme {
    let elevation = e.p(10).map_or(0.0, |p| p.z);
    let Some(debut) = e.jetons.iter().position(|j| j.c == 91) else { return Forme::Illisible };
    let suite = &e.jetons[debut + 1..];
    const CODES: [i32; 26] = [
        10, 20, 30, 11, 21, 31, 12, 22, 32, 13, 23, 33, 40, 42, 50, 51, 72, 73, 74, 92, 93, 94, 95, 96, 97, 330,
    ];
    let fin = suite.iter().position(|j| !CODES.contains(&j.c)).unwrap_or(suite.len());
    let suite = &suite[..fin];
    let coupures = |s: &[Jeton], c: i32| -> Vec<usize> {
        let mut v: Vec<usize> = (0..s.len()).filter(|&i| s[i].c == c).collect();
        v.push(s.len());
        v
    };
    let mut bords = Vec::new();
    for w in coupures(suite, 92).windows(2) {
        let b = &suite[w[0]..w[1]];
        if b[0].i() & 2 != 0 {
            let (mut points, mut ferme) = (Vec::new(), false);
            for (i, j) in b.iter().enumerate() {
                match j.c {
                    10 => {
                        let p = point(b, i);
                        points.push((p.x, p.y, 0.0));
                    }
                    42 => {
                        if let Some(p) = points.last_mut() {
                            p.2 = j.f();
                        }
                    }
                    73 => ferme = j.i() != 0,
                    _ => {}
                }
            }
            bords.push(Bord::Polyligne { points, ferme });
        } else {
            let aretes = coupures(b, 72).windows(2).filter_map(|w| arete(&b[w[0]..w[1]])).collect();
            bords.push(Bord::Aretes(aretes));
        }
    }
    Forme::Hachure { bords, elevation, ext }
}

fn param(ratio: f64, degres: f64) -> f64 {
    let (s, c) = degres.to_radians().sin_cos();
    (s / ratio).atan2(c).rem_euclid(TAU)
}

fn arete(j: &[Jeton]) -> Option<Arete> {
    let e = Brute { genre: "", jetons: j[1..].to_vec(), sommets: Vec::new() };
    let p = |c: i32| e.p(c).unwrap_or_default().z(0.0);
    let f = |c: i32, d: f64| e.f(c).unwrap_or(d);
    let direct = e.i(73).unwrap_or(1) != 0;
    // dans le sens horaire, les angles sont comptés à rebours
    let (mut debut, mut fin) = (f(50, 0.0), f(51, 0.0));
    if !direct {
        (debut, fin) = (360.0 - fin, 360.0 - debut);
    }
    Some(match j[0].i() {
        1 => Arete::Ligne(p(10), p(11)),
        2 => Arete::Arc { centre: p(10), rayon: f(40, 1.0), debut, fin },
        3 => {
            let ratio = f(40, 1.0);
            Arete::Ellipse(Ellipse {
                centre: p(10),
                grand: e.p(11).unwrap_or(X).z(0.0),
                extrusion: Z,
                ratio,
                debut: param(ratio, debut),
                fin: param(ratio, fin),
            })
        }
        4 => {
            let tous = |c: i32| -> Vec<f64> { e.jetons.iter().filter(|j| j.c == c).map(Jeton::f).collect() };
            let points = |c: i32| -> Vec<V3> {
                (0..e.jetons.len()).filter(|&i| e.jetons[i].c == c).map(|i| point(&e.jetons, i).z(0.0)).collect()
            };
            Arete::Spline(Spline {
                degre: e.i(94).unwrap_or(3).clamp(0, 30) as usize,
                noeuds: tous(40),
                poids: tous(42),
                controles: points(10),
                passages: points(11),
                tangentes: e.p(12).zip(e.p(13)),
            })
        }
        _ => return None,
    })
}

fn bord_transforme(b: &Bord, t: &Passage, z: f64) -> Bord {
    let pt = |p: V3| t.pt(p.z(z)).z(0.0);
    let arete = |a: &Arete| {
        Some(match a {
            Arete::Ligne(a, b) => Arete::Ligne(pt(*a), pt(*b)),
            Arete::Arc { centre, rayon, debut, fin } if t.uniforme => {
                let d = t.degres(*debut);
                let plein = proche(balayage(*debut, *fin, 360.0), 360.0, 1e-9, 0.0);
                let f = if plein { d + 360.0 } else { t.degres(*fin) };
                Arete::Arc { centre: pt(*centre), rayon: t.longueur(v3(*rayon, 0.0, 0.0)), debut: d, fin: f }
            }
            Arete::Arc { centre, rayon, debut, fin } => {
                Arete::Ellipse(ellipse_locale(&Ellipse::arc(*centre, *rayon, Z, *debut, *fin), t, z)?)
            }
            Arete::Ellipse(e) => Arete::Ellipse(ellipse_locale(e, t, z)?),
            Arete::Spline(s) => Arete::Spline(Spline {
                controles: s.controles.iter().map(|p| pt(*p)).collect(),
                passages: s.passages.iter().map(|p| pt(*p)).collect(),
                tangentes: s.tangentes.map(|(a, b)| (t.dir(a), t.dir(b))),
                ..s.clone()
            }),
        })
    };
    match b {
        Bord::Polyligne { points, ferme } if !t.uniforme && points.iter().any(|p| p.2 != 0.0) => {
            // renflements sous une échelle inégale : en arêtes
            let e = Entite { genre: String::new(), calque: String::new(), forme: Forme::Autre };
            let pts: Vec<_> = points.iter().map(|p| (v3(p.0, p.1, 0.0), p.2)).collect();
            let aretes = e.eclate(&pts, &Some(0.0), *ferme, Z).into_iter().filter_map(|e| match e.forme {
                Forme::Ligne(a, b) => arete(&Arete::Ligne(a, b)),
                Forme::Arc { centre, rayon, debut, fin, .. } => arete(&Arete::Arc { centre, rayon, debut, fin }),
                _ => None,
            });
            Bord::Aretes(aretes.collect())
        }
        Bord::Polyligne { points, ferme } => {
            let f = |p: &(f64, f64, f64)| {
                let q = pt(v3(p.0, p.1, 0.0));
                (q.x, q.y, p.2)
            };
            Bord::Polyligne { points: points.iter().map(f).collect(), ferme: *ferme }
        }
        Bord::Aretes(a) => Bord::Aretes(a.iter().filter_map(arete).collect()),
    }
}

fn ellipse_locale(e: &Ellipse, t: &Passage, z: f64) -> Option<Ellipse> {
    let monde = Ellipse {
        centre: t.avant.monde(e.centre.z(z)),
        grand: t.avant.monde(e.grand),
        extrusion: t.avant.uz,
        ..*e
    };
    let r = monde.transforme(t.m)?;
    Some(Ellipse { centre: t.apres.local(r.centre).z(0.0), grand: t.apres.local(r.grand).z(0.0), extrusion: Z, ..r })
}

/// Enchaîne les arêtes d'un bord en boucles fermées.
fn boucle(aretes: &[Arete], o: &Ocs, z: f64) -> Trace {
    let m = |p: V3| o.monde(p.z(z));
    let mut tout = Trace::default();
    let mut boucle: Option<Trace> = None;
    for a in aretes {
        let mut s = Trace::default();
        match a {
            Arete::Ligne(a, b) => {
                s.depart = m(*a);
                s.ligne(m(*b));
            }
            Arete::Arc { centre, rayon, debut, fin } => {
                if rayon.abs() <= 1e-12 {
                    continue;
                }
                Ellipse::arc(centre.z(z), *rayon, o.uz, *debut, *fin).trace(&mut s);
            }
            Arete::Ellipse(e) => {
                if e.grand.egal(NUL) {
                    continue;
                }
                Ellipse { centre: m(e.centre), grand: o.monde(e.grand), extrusion: o.uz, ..*e }.trace(&mut s);
            }
            Arete::Spline(e) => {
                let e = Spline {
                    controles: e.controles.iter().map(|p| m(*p)).collect(),
                    passages: e.passages.iter().map(|p| m(*p)).collect(),
                    tangentes: e.tangentes.map(|(a, b)| (o.monde(a), o.monde(b))),
                    ..e.clone()
                };
                if !e.trace(&mut s) {
                    continue;
                }
            }
        }
        boucle = Some(match boucle {
            None => s,
            Some(mut b) => {
                if b.fin().egal(s.depart) {
                    b.suite(s);
                    b
                } else if b.fin().egal(s.fin()) {
                    b.suite(s.retourne());
                    b
                } else if b.depart.egal(s.fin()) {
                    s.suite(b);
                    s
                } else if b.depart.egal(s.depart) {
                    let mut r = b.retourne();
                    r.suite(s);
                    r
                } else if b.est_ferme() {
                    tout.joint(b);
                    s
                } else {
                    b.suite(s); // l'écart se comble d'un segment
                    b
                }
            }
        });
    }
    if let Some(mut b) = boucle {
        b.ferme();
        tout.joint(b);
    }
    tout
}

// --- textes ----------------------------------------------------------------

fn texte_transforme(x: &Texte, m: &M44) -> Texte {
    let t = Passage::new(x.ext, m);
    let deg = |a: f64| V3::angle(a.to_radians());
    let rotation = t.degres(x.rotation);
    let ex = t.longueur(deg(x.rotation));
    let mut ey = t.longueur(deg(x.rotation + 90.0));
    let mut oblique = x.oblique;
    if !t.uniforme {
        oblique = rotation + 90.0 - t.dir(deg(x.rotation + 90.0 - x.oblique)).direction().to_degrees();
        ey *= oblique.to_radians().cos();
    }
    Texte {
        insertion: t.pt(x.insertion),
        second: Some(t.pt(x.second.unwrap_or(x.insertion))),
        hauteur: x.hauteur * ey,
        largeur: x.largeur * ex / ey,
        oblique,
        rotation,
        ext: t.apres.uz,
        ..x.clone()
    }
}

fn direction(x: &TexteMultiple) -> V3 {
    x.direction
        .or(x.rotation.map(|r| Ocs::new(x.ext).monde(V3::angle(r.to_radians()))))
        .unwrap_or(X)
}

fn multiple_transforme(x: &TexteMultiple, m: &M44) -> TexteMultiple {
    let d = direction(x);
    let nd = m.dir(d);
    let h = m.dir(x.ext.cross(d).unite(x.hauteur));
    // sinus de l'angle entre la ligne et la hauteur
    let sinus = nd.unite(1.0).cross(h.unite(1.0)).norme();
    TexteMultiple {
        insertion: m.pt(x.insertion),
        hauteur: h.norme() * sinus,
        // une rotation est toujours remplacée par une direction
        direction: if x.rotation.is_some() || x.direction.is_some() { Some(nd) } else { Some(m.dir(X)) },
        rotation: None,
        ext: extrusion(x.ext, m).0,
        ..x.clone()
    }
}

// --- parcours --------------------------------------------------------------

/// Au-delà, un bloc qui s'appelle lui-même.
const PROFONDEUR: usize = 8;
/// Entités rendues au plus : un dessin piégé s'arrête là.
const ENTITES_MAX: usize = 5_000_000;

/// Copies d'un bloc répété, au plus : au-delà, un fichier abîmé.
const COPIES_MAX: i64 = 100_000;

/// Les décalages d'un bloc posé en lignes et colonnes, le MINSERT
/// d'AutoCAD. Ils suivent la rotation du bloc, pas son échelle.
fn copies(e: &Brute) -> impl Iterator<Item = V3> {
    let (dx, dy) = (e.f(44).unwrap_or(0.0), e.f(45).unwrap_or(0.0));
    let nombre = |c: i32, pas: f64| if pas != 0.0 { e.i(c).unwrap_or(1).max(1) } else { 1 };
    let (colonnes, lignes) = (nombre(70, dx), nombre(71, dy));
    (0..colonnes.saturating_mul(lignes).min(COPIES_MAX)).map(move |n| v3((n % colonnes) as f64 * dx, (n / colonnes) as f64 * dy, 0.0))
}

fn matrice(e: &Brute, base: V3, pas: V3) -> M44 {
    let o = Ocs::new(e.extrusion());
    let ech = |c: i32| e.f(c).filter(|v| *v != 0.0).unwrap_or(1.0);
    let mut m = M44 { ux: o.ux * ech(41), uy: o.uy * ech(42), uz: o.uz * ech(43), t: NUL };
    let a = e.f(50).unwrap_or(0.0).to_radians();
    if a != 0.0 {
        m = m.puis(&M44::rotation(o.uz, a));
    }
    let (s, c) = a.sin_cos();
    let pas = v3(pas.x * c - pas.y * s, pas.x * s + pas.y * c, 0.0);
    m.t = o.monde(e.p(10).unwrap_or_default() + pas) - m.dir(base);
    m
}

pub struct Parcours<'d, 'a, F: FnMut(Entite, Option<&M44>)> {
    pub d: &'d Dessin<'a>,
    /// Reçoit l'entité et, sous une échelle inégale, la matrice à appliquer
    /// à son tracé : un texte étiré s'incline, ce qu'il ne sait pas dire.
    pub rend: F,
    pub rendues: usize,
}

impl<'d, 'a, F: FnMut(Entite, Option<&M44>)> Parcours<'d, 'a, F> {
    fn sort(&mut self, e: Entite, m: Option<&M44>) {
        self.rendues += 1;
        match m {
            Some(m) if m.deforme() => (self.rend)(e, Some(m)),
            Some(m) => e.transforme(m).into_iter().for_each(|e| (self.rend)(e, None)),
            None => (self.rend)(e, None),
        }
    }

    pub fn insere(&mut self, b: &'d Bloc<'a>, m: &M44, profondeur: usize) {
        self.tout(&b.entites, Some(m), profondeur);
    }

    pub fn tout(&mut self, es: &'d [Brute<'a>], m: Option<&M44>, profondeur: usize) {
        for e in es {
            if self.rendues > ENTITES_MAX {
                return;
            }
            let suite = |n: &M44| m.map_or(*n, |m| n.puis(m));
            if profondeur >= PROFONDEUR {
                self.sort(Entite::lire(e), m);
                continue;
            }
            match e.genre {
                "INSERT" => {
                    let nom = unicode(e.s(2).unwrap_or(""));
                    if let Some(b) = self.d.bloc(&nom) {
                        for pas in copies(e) {
                            self.insere(b, &suite(&matrice(e, b.base, pas)), profondeur + 1);
                        }
                    }
                }
                "ACAD_TABLE" => {
                    if let Some(b) = self.d.bloc(&unicode(e.s(2).unwrap_or(""))) {
                        let n = suite(&M44::translation(e.p(10).unwrap_or_default()));
                        self.insere(b, &n, profondeur + 1);
                    }
                }
                "DIMENSION" => self.cote(e, m, profondeur + 1),
                "LEADER" => {
                    repere::repere(self.d, e, m).into_iter().for_each(|e| self.sort(e, None));
                }
                "MULTILEADER" | "MLEADER" => {
                    let (simples, blocs) = repere::multiple(self.d, e);
                    simples.into_iter().for_each(|e| self.sort(e, m));
                    for (nom, n) in blocs {
                        if let Some(b) = self.d.bloc(&nom) {
                            let n = M44 { t: n.t - n.dir(b.base), ..n };
                            self.insere(b, &suite(&n), profondeur + 1);
                        }
                    }
                }
                _ => self.sort(Entite::lire(e), m),
            }
        }
    }

    /// Une cote est un bloc : lignes, flèches et texte déjà dessinés.
    fn cote(&mut self, e: &Brute<'a>, m: Option<&M44>, profondeur: usize) {
        let Some(b) = self.d.bloc(&unicode(e.s(2).unwrap_or(""))) else { return };
        let o = Ocs::new(e.extrusion());
        let insertion = o.monde(e.p(12).unwrap_or_default());
        let n = M44::translation(insertion);
        let total = m.map_or(n, |m| n.puis(m));
        let total = (m.is_some() || insertion != NUL).then_some(total);
        if !o.transforme {
            return self.tout(&b.entites, total.as_ref(), profondeur);
        }
        // hors du plan, le bloc est dessiné dans le repère de la cote
        let z = e.p(11).map_or(0.0, |p| p.z);
        for e in &b.entites {
            if let Some(e) = dans_repere(Entite::lire(e), &o, z) {
                self.sort(e, total.as_ref());
            }
        }
    }
}

fn dans_repere(mut e: Entite, o: &Ocs, z: f64) -> Option<Entite> {
    match &mut e.forme {
        Forme::Ligne(a, b) => {
            *a = o.monde(a.z(z));
            *b = o.monde(b.z(z));
        }
        Forme::TexteMultiple(x) => {
            x.direction = Some(o.monde(direction(x)));
            x.rotation = None;
            x.ext = o.uz;
            x.insertion = o.monde(x.insertion.z(z));
        }
        Forme::Texte(x) => {
            x.ext = o.uz;
            x.insertion.z = z;
        }
        Forme::Arc { centre, ext, .. } => {
            *ext = o.uz;
            centre.z = z;
        }
        Forme::Quad { p, ext } => {
            *ext = o.uz;
            p.iter_mut().for_each(|p| p.z = z);
        }
        Forme::Plane { ext, .. } | Forme::Hachure { ext, .. } => *ext = o.uz,
        _ => {}
    }
    Some(e)
}
