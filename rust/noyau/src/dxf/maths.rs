//! Vecteurs, repères et courbes d'un DXF. Portage des parties d'ezdxf
//! (licence MIT) dont dépend la géométrie : les points rendus sont les
//! mêmes, dans le même ordre.

use crate::nombres::proche;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const NUL: V3 = v3(0.0, 0.0, 0.0);
pub const X: V3 = v3(1.0, 0.0, 0.0);
pub const Y: V3 = v3(0.0, 1.0, 0.0);
pub const Z: V3 = v3(0.0, 0.0, 1.0);

pub const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f64> for V3 {
    type Output = V3;
    fn mul(self, k: f64) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        self * -1.0
    }
}

impl V3 {
    pub fn angle(a: f64) -> V3 {
        v3(a.cos(), a.sin(), 0.0)
    }
    pub fn z(self, z: f64) -> V3 {
        v3(self.x, self.y, z)
    }
    pub fn dot(self, o: V3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn norme(self) -> f64 {
        self.dot(self).sqrt()
    }
    /// De longueur `l` ; le vecteur nul donne NaN, que l'import écarte.
    pub fn unite(self, l: f64) -> V3 {
        self * (l / self.norme())
    }
    pub fn direction(self) -> f64 {
        self.y.atan2(self.x)
    }
    pub fn pres(self, o: V3, rel: f64, abs: f64) -> bool {
        proche(self.x, o.x, rel, abs) && proche(self.y, o.y, rel, abs) && proche(self.z, o.z, rel, abs)
    }
    pub fn egal(self, o: V3) -> bool {
        self.pres(o, 1e-9, 1e-12)
    }
    pub fn vers(self, o: V3, t: f64) -> V3 {
        self + (o - self) * t
    }
    pub fn distance(self, o: V3) -> f64 {
        (self - o).norme()
    }
}

/// Transformation affine : p → x·ux + y·uy + z·uz + t.
#[derive(Clone, Copy, Debug)]
pub struct M44 {
    pub ux: V3,
    pub uy: V3,
    pub uz: V3,
    pub t: V3,
}

impl M44 {
    pub fn translation(t: V3) -> M44 {
        M44 { ux: X, uy: Y, uz: Z, t }
    }
    pub fn dir(&self, p: V3) -> V3 {
        self.ux * p.x + self.uy * p.y + self.uz * p.z
    }
    pub fn pt(&self, p: V3) -> V3 {
        self.dir(p) + self.t
    }
    /// Vrai si un cercle du plan n'en reste pas un.
    pub fn deforme(&self) -> bool {
        let (a, b) = (self.ux.distance(NUL), self.uy.distance(NUL));
        !proche(a, b, 1e-9, 0.0) || self.ux.dot(self.uy).abs() > 1e-9 * a * b
    }
    /// Le plus grand étirement d'un axe du plan.
    pub fn etirement(&self) -> f64 {
        self.ux.distance(NUL).max(self.uy.distance(NUL)).max(1e-9)
    }
    /// `self` puis `n`.
    pub fn puis(&self, n: &M44) -> M44 {
        M44 { ux: n.dir(self.ux), uy: n.dir(self.uy), uz: n.dir(self.uz), t: n.pt(self.t) }
    }
    /// Rotation autour d'un axe unitaire.
    pub fn rotation(axe: V3, a: f64) -> M44 {
        let (s, c) = a.sin_cos();
        let tourne = |p: V3| p * c + axe.cross(p) * s + axe * (axe.dot(p) * (1.0 - c));
        M44 { ux: tourne(X), uy: tourne(Y), uz: tourne(Z), t: NUL }
    }
}

/// Le repère d'une entité, déduit de sa direction d'extrusion.
#[derive(Clone, Copy, Debug)]
pub struct Ocs {
    pub transforme: bool,
    pub ux: V3,
    pub uy: V3,
    pub uz: V3,
}

impl Ocs {
    pub fn new(extrusion: V3) -> Ocs {
        let az = extrusion.unite(1.0);
        if az.egal(Z) || !az.x.is_finite() {
            return Ocs { transforme: false, ux: X, uy: Y, uz: Z };
        }
        let petit = az.x.abs() < 1.0 / 64.0 && az.y.abs() < 1.0 / 64.0;
        let ax = (if petit { Y } else { Z }).cross(az).unite(1.0);
        Ocs { transforme: true, ux: ax, uy: az.cross(ax).unite(1.0), uz: az }
    }
    pub fn monde(&self, p: V3) -> V3 {
        if self.transforme {
            self.ux * p.x + self.uy * p.y + self.uz * p.z
        } else {
            p
        }
    }
    pub fn local(&self, p: V3) -> V3 {
        if self.transforme {
            v3(p.dot(self.ux), p.dot(self.uy), p.dot(self.uz))
        } else {
            p
        }
    }
}

/// Passage d'une entité de son repère à celui d'arrivée, par une matrice.
pub struct Passage<'m> {
    pub m: &'m M44,
    pub avant: Ocs,
    pub apres: Ocs,
    pub uniforme: bool,
}

pub fn extrusion(e: V3, m: &M44) -> (V3, bool) {
    let o = Ocs::new(e);
    let (x, y) = (m.dir(o.ux), m.dir(o.uy));
    (x.cross(y).unite(1.0), proche(x.dot(x), y.dot(y), 1e-9, 1e-9))
}

impl<'m> Passage<'m> {
    pub fn new(e: V3, m: &'m M44) -> Self {
        let (n, uniforme) = extrusion(e, m);
        Passage { m, avant: Ocs::new(e), apres: Ocs::new(n), uniforme }
    }
    pub fn pt(&self, p: V3) -> V3 {
        self.apres.local(self.m.pt(self.avant.monde(p)))
    }
    pub fn dir(&self, p: V3) -> V3 {
        self.apres.local(self.m.dir(self.avant.monde(p)))
    }
    pub fn longueur(&self, p: V3) -> f64 {
        self.m.dir(self.avant.monde(p)).norme()
    }
    pub fn angle(&self, a: f64) -> f64 {
        self.dir(V3::angle(a)).direction()
    }
    pub fn degres(&self, a: f64) -> f64 {
        self.angle(a.to_radians()).to_degrees()
    }
    /// Angles d'un arc : ils s'échangent dans un miroir.
    pub fn arc(&self, s: f64, e: f64) -> (f64, f64) {
        let mut avant = balayage(s, e, TAU);
        let (ns, ne) = (self.angle(s), self.angle(e));
        let apres = if proche(avant, PI, 1e-9, 0.0) {
            avant = 1.0;
            balayage(ns, self.angle(s + avant), TAU)
        } else if proche(avant, TAU, 1e-9, 0.0) {
            return (ns, ns + TAU);
        } else {
            balayage(ns, ne, TAU)
        };
        if proche(avant, apres, 1e-8, 0.0) {
            (ns, ne)
        } else {
            (ne, ns)
        }
    }
}

/// Balayage d'un arc, `tour` valant 2π ou 360.
pub fn balayage(s: f64, e: f64, tour: f64) -> f64 {
    let tol = if tour > 100.0 { 1e-13 } else { 1e-15 };
    if proche(s, e, 1e-9, tol) {
        return 0.0;
    }
    let s = s.rem_euclid(tour);
    if proche(s, e.rem_euclid(tour), 1e-9, tol) {
        return tour;
    }
    let mut e = if proche(e, tour, 1e-9, tol) { e } else { e.rem_euclid(tour) };
    if e < s {
        e += tour;
    }
    e - s
}

// --- tracé -----------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub enum Pas {
    Va(V3),
    Ligne(V3),
    Courbe(V3, V3, V3),
}

impl Pas {
    fn fin(&self) -> V3 {
        match *self {
            Pas::Va(p) | Pas::Ligne(p) | Pas::Courbe(_, _, p) => p,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub depart: V3,
    pub pas: Vec<Pas>,
}

pub type Bezier = [V3; 4];

impl Trace {
    pub fn new(depart: V3) -> Trace {
        Trace { depart, pas: Vec::new() }
    }
    pub fn fin(&self) -> V3 {
        self.pas.last().map_or(self.depart, Pas::fin)
    }
    pub fn ligne(&mut self, p: V3) {
        self.pas.push(Pas::Ligne(p));
    }
    pub fn est_ferme(&self) -> bool {
        !self.pas.is_empty() && self.depart.egal(self.fin())
    }
    pub fn ferme(&mut self) {
        if !self.est_ferme() {
            self.ligne(self.depart);
        }
    }
    pub fn va(&mut self, p: V3) {
        if self.pas.is_empty() {
            self.depart = p;
            return;
        }
        if matches!(self.pas.last(), Some(Pas::Va(_))) {
            self.pas.pop();
        }
        self.pas.push(Pas::Va(p));
    }
    /// Accroche un autre tracé au bout de celui-ci.
    pub fn suite(&mut self, o: Trace) {
        if o.pas.is_empty() {
            return;
        }
        if self.pas.is_empty() {
            self.depart = o.depart;
        } else if !self.fin().egal(o.depart) {
            self.ligne(o.depart);
        }
        self.pas.extend(o.pas);
    }
    /// Ajoute un autre tracé, séparé.
    pub fn joint(&mut self, o: Trace) {
        if !o.pas.is_empty() {
            self.va(o.depart);
            self.pas.extend(o.pas);
        }
    }
    pub fn retourne(&self) -> Trace {
        let mut t = Trace::new(self.fin());
        for i in (0..self.pas.len()).rev() {
            let avant = if i == 0 { self.depart } else { self.pas[i - 1].fin() };
            t.pas.push(match self.pas[i] {
                Pas::Va(_) => Pas::Va(avant),
                Pas::Ligne(_) => Pas::Ligne(avant),
                Pas::Courbe(a, b, _) => Pas::Courbe(b, a, avant),
            });
        }
        t
    }
    pub fn sommets(&self) -> impl Iterator<Item = V3> + '_ {
        let tete = (!self.pas.is_empty()).then_some(self.depart);
        tete.into_iter().chain(self.pas.iter().flat_map(|p| match *p {
            Pas::Va(p) | Pas::Ligne(p) => [Some(p), None, None],
            Pas::Courbe(a, b, c) => [Some(a), Some(b), Some(c)],
        })
        .flatten())
    }
    pub fn a_courbe(&self) -> bool {
        self.pas.iter().any(|p| matches!(p, Pas::Courbe(..)))
    }
    pub fn applique(&mut self, f: impl Fn(V3) -> V3) {
        self.depart = f(self.depart);
        for p in &mut self.pas {
            *p = match *p {
                Pas::Va(a) => Pas::Va(f(a)),
                Pas::Ligne(a) => Pas::Ligne(f(a)),
                Pas::Courbe(a, b, c) => Pas::Courbe(f(a), f(b), f(c)),
            };
        }
    }
    /// Ajoute des Bézier, à l'envers si elles finissent où l'on est.
    pub fn beziers(&mut self, mut courbes: Vec<Bezier>) {
        let Some(der) = courbes.last() else { return };
        if self.fin().egal(der[3]) {
            courbes.reverse();
            for c in &mut courbes {
                c.reverse();
            }
        }
        for [s, a, b, e] in courbes {
            if !s.egal(self.fin()) {
                self.ligne(s);
            }
            if s.pres(a, 1e-15, 0.0) && e.pres(b, 1e-15, 0.0) {
                self.ligne(e);
            } else {
                self.pas.push(Pas::Courbe(a, b, e));
            }
        }
    }

    /// Les polylignes du tracé, à la tolérance voulue.
    pub fn aplatit(&self, tolerance: f64) -> Vec<Vec<(f64, f64)>> {
        let mut out = Vec::new();
        let mut c = vec![self.depart];
        for p in &self.pas {
            match *p {
                Pas::Va(q) => {
                    out.push(std::mem::replace(&mut c, vec![q]));
                }
                Pas::Ligne(q) => c.push(q),
                Pas::Courbe(a, b, e) => aplatit_bezier([c[c.len() - 1], a, b, e], tolerance, &mut c),
            }
        }
        out.push(c);
        out.retain(|c| c.len() >= 2);
        out.into_iter().map(|c| c.into_iter().map(|p| (p.x, p.y)).collect()).collect()
    }
}

fn aplatit_bezier(b: Bezier, tolerance: f64, out: &mut Vec<V3>) {
    let (o, p1, p2, p3) = (b[0], b[1] - b[0], b[2] - b[0], b[3] - b[0]);
    let point = |t: f64| {
        let u = 1.0 - t;
        p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t) + o
    };
    let mut debut = b[0];
    let mut t0 = 0.0;
    let mut pile: Vec<(f64, V3)> = Vec::new();
    for i in 1..=4 {
        let mut t1 = f64::from(i) * 0.25;
        let mut fin = if i == 4 { b[3] } else { point(t1) };
        loop {
            let tm = (t0 + t1) * 0.5;
            let milieu = point(tm);
            // la profondeur bornée tient les courbes démesurées
            if debut.vers(fin, 0.5).distance(milieu) < tolerance || t1 - t0 < 1e-7 {
                out.push(fin);
                t0 = t1;
                debut = fin;
                match pile.pop() {
                    Some((t, p)) => (t1, fin) = (t, p),
                    None => break,
                }
            } else {
                pile.push((t1, fin));
                t1 = tm;
                fin = milieu;
            }
        }
    }
}

// --- ellipses --------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Ellipse {
    pub centre: V3,
    pub grand: V3,
    pub extrusion: V3,
    pub ratio: f64,
    pub debut: f64,
    pub fin: f64,
}

fn petit_axe(grand: V3, extrusion: V3, ratio: f64) -> V3 {
    extrusion.cross(grand).unite(grand.norme() * ratio)
}

impl Ellipse {
    /// Un arc de cercle ; centre dans le repère de l'entité, angles en
    /// degrés.
    pub fn arc(centre: V3, rayon: f64, extrusion: V3, debut: f64, fin: f64) -> Ellipse {
        let o = Ocs::new(extrusion);
        Ellipse {
            centre: o.monde(centre),
            grand: o.monde(v3(rayon.abs(), 0.0, 0.0)),
            extrusion,
            ratio: 1.0,
            debut: debut.to_radians(),
            fin: fin.to_radians(),
        }
    }

    fn point(&self, t: f64) -> V3 {
        let petit = petit_axe(self.grand, self.extrusion, self.ratio).unite(1.0);
        let r = self.grand.norme();
        self.centre + self.grand.unite(1.0) * (t.cos() * r) + petit * (t.sin() * r * self.ratio)
    }

    fn beziers(&self) -> Vec<Bezier> {
        let span = balayage(self.debut, self.fin, TAU);
        if !(span.abs() >= 1e-9) {
            return Vec::new();
        }
        let petit = petit_axe(self.grand, self.extrusion, self.ratio);
        let place = |p: V3| self.centre + self.grand * p.x + petit * p.y;
        let debut = self.debut.rem_euclid(TAU);
        let delta = (debut + span) - debut;
        let n = (delta / PI * 2.0).ceil().max(1.0);
        let pas = delta / n;
        let k = 4.0 / 3.0 * (pas / 4.0).tan();
        let mut a = debut;
        let mut e = V3::angle(a);
        (0..n as usize)
            .map(|_| {
                let s = e;
                a += pas;
                e = V3::angle(a);
                let c1 = s + v3(-s.y * k, s.x * k, 0.0);
                let c2 = e + v3(e.y * k, -e.x * k, 0.0);
                [place(s), place(c1), place(c2), place(e)]
            })
            .collect()
    }

    pub fn trace(&self, t: &mut Trace) {
        let b = self.beziers();
        if b.is_empty() {
            return;
        }
        if t.pas.is_empty() {
            t.depart = self.point(self.debut);
        }
        t.beziers(b);
    }

    pub fn transforme(&self, m: &M44) -> Option<Ellipse> {
        let centre = m.pt(self.centre);
        let (mut debut, mut fin) = (self.debut, self.fin);
        let ancien = petit_axe(self.grand, self.extrusion, self.ratio);
        let (mut grand, mut petit) = (m.dir(self.grand), m.dir(ancien));
        let mut ratio = petit.norme() / grand.norme();
        let ext;
        if grand.unite(1.0).dot(petit.unite(1.0)).abs() > 1e-6 {
            (grand, petit, ratio) = rytz(grand, petit)?;
            ext = grand.cross(petit).unite(1.0);
            if !proche(debut, fin, 1e-9, 1e-9) {
                let (xa, ya) = (grand.unite(1.0), petit.unite(1.0));
                let span = (fin - debut).rem_euclid(TAU);
                let param = |p: V3| (ya.dot(p - centre) / ratio).atan2(xa.dot(p - centre)).rem_euclid(TAU);
                let milieu = |a: f64, b: f64| (a + if b < a { b + TAU } else { b }) / 2.0;
                let repere = m.pt(self.point(milieu(debut, fin)));
                debut = param(m.pt(self.point(self.debut)));
                fin = param(m.pt(self.point(self.fin)));
                let echange = if proche(span, PI, 1e-9, 1e-9) {
                    let e = Ellipse { centre, grand, extrusion: ext, ratio, debut, fin };
                    !repere.pres(e.point(milieu(debut, fin)), 1e-9, 1e-9)
                } else {
                    !proche(span, (fin - debut).rem_euclid(TAU), 1e-9, 1e-9)
                };
                if echange {
                    std::mem::swap(&mut debut, &mut fin);
                }
            }
        } else {
            ext = grand.cross(petit).unite(1.0);
        }
        if ratio > 1.0 {
            grand = petit_axe(grand, ext, ratio);
            ratio = 1.0 / ratio;
            if !(proche(debut, 0.0, 1e-9, 0.0) && proche(fin, TAU, 1e-9, 0.0)) {
                debut -= FRAC_PI_2;
                fin -= FRAC_PI_2;
            }
        }
        debut = debut.rem_euclid(TAU);
        fin = fin.rem_euclid(TAU);
        if proche(debut, fin, 1e-9, 0.0) {
            (debut, fin) = (0.0, TAU);
        }
        Some(Ellipse { centre, grand, extrusion: ext, ratio, debut, fin })
    }
}

/// Construction de Rytz : les axes d'une ellipse, de deux diamètres
/// conjugués.
fn rytz(d1: V3, d2: V3) -> Option<(V3, V3, f64)> {
    let p1 = if proche(d1.z, 0.0, 1e-9, 1e-9) && proche(d2.z, 0.0, 1e-9, 1e-9) {
        v3(d2.y, -d2.x, d2.z)
    } else {
        d1.cross(d2).cross(d2).unite(d2.norme())
    };
    let d = p1.vers(d1, 0.5);
    let r = (d1 - p1).unite(d.norme());
    let (a, b) = (d - r, d + r);
    if a.egal(NUL) || b.egal(NUL) {
        return None;
    }
    let (grand, petit) = ((a - d1).norme(), (b - d1).norme());
    if grand == 0.0 || petit == 0.0 {
        return None;
    }
    Some((b.unite(grand), a.unite(petit), petit / grand))
}

// --- renflements -----------------------------------------------------------

/// Une polyligne 2D à renflements, dans son repère.
pub fn polyligne(points: &[(f64, f64, f64)], ferme: bool, ocs: &Ocs, elevation: f64) -> Trace {
    let mut it = points.iter();
    let Some(&(x, y, b)) = it.next() else { return Trace::default() };
    let net = |b: f64| if b.abs() < 1e-6 { 0.0 } else { b };
    let mut t = Trace::new(v3(x, y, 0.0));
    let (mut avant, mut renfle) = (t.depart, net(b));
    for &(x, y, b) in it {
        let p = v3(x, y, 0.0);
        if renfle != 0.0 {
            arc_renfle(&mut t, avant, p, renfle);
        } else {
            t.ligne(p);
        }
        avant = p;
        renfle = net(b);
    }
    if ferme && !t.depart.pres(t.fin(), 1e-10, 0.0) {
        if renfle != 0.0 {
            let (a, b) = (t.fin(), t.depart);
            arc_renfle(&mut t, a, b, renfle);
        } else {
            t.ligne(t.depart);
        }
    }
    if ocs.transforme || elevation != 0.0 {
        t.applique(|p| ocs.monde(p.z(elevation)));
    }
    t
}

fn arc_renfle(t: &mut Trace, p1: V3, p2: V3, b: f64) {
    if p1.pres(p2, 1e-10, 0.0) {
        return;
    }
    let r = p1.distance(p2) * (1.0 + b * b) / 4.0 / b;
    let c = p1 + V3::angle((p2 - p1).direction() + (FRAC_PI_2 - b.atan() * 2.0)) * r;
    let (de, a) = if b < 0.0 { (p2, p1) } else { (p1, p2) };
    let debut = (de - c).direction().rem_euclid(TAU);
    let mut fin = (a - c).direction().rem_euclid(TAU);
    if debut > fin {
        fin += TAU;
    }
    let mut courbes = Ellipse::arc(c, r, Z, debut.to_degrees(), fin.to_degrees()).beziers();
    if courbes.first().is_some_and(|k| k[0].pres(p2, 1e-10, 0.0)) {
        courbes.reverse();
        for k in &mut courbes {
            k.reverse();
        }
    }
    t.beziers(courbes);
}

// --- B-splines -------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Spline {
    pub degre: usize,
    pub noeuds: Vec<f64>,
    pub poids: Vec<f64>,
    pub controles: Vec<V3>,
    pub passages: Vec<V3>,
    pub tangentes: Option<(V3, V3)>,
}

struct Base {
    noeuds: Vec<f64>,
    poids: Vec<f64>,
    ordre: usize,
    controles: Vec<V3>,
}

impl Base {
    fn new(controles: Vec<V3>, ordre: usize, noeuds: Vec<f64>, poids: Vec<f64>) -> Option<Base> {
        let n = controles.len();
        if ordre < 2 || ordre > n || (!poids.is_empty() && poids.len() != n) {
            return None;
        }
        let noeuds = if noeuds.is_empty() {
            let k = n - ordre;
            let max = (k + 1) as f64;
            let milieu = (0..k).map(|v| (1.0 + v as f64) / max);
            std::iter::repeat_n(0.0, ordre).chain(milieu).chain(std::iter::repeat_n(1.0, ordre)).collect()
        } else {
            noeuds
        };
        if noeuds.len() != n + ordre || noeuds.iter().any(|k| !k.is_finite()) {
            return None;
        }
        let (min, max) = (noeuds[0], noeuds[noeuds.len() - 1] - noeuds[0]);
        let noeuds = if min != 0.0 { noeuds.iter().map(|v| (v - min) / max).collect() } else { noeuds };
        Some(Base { noeuds, poids, ordre, controles })
    }

    fn travee(&self, u: f64) -> usize {
        let n = self.controles.len();
        if u >= self.noeuds[n] {
            return n - 1;
        }
        let p = self.ordre - 1;
        let de = if self.noeuds[p] == 0.0 { p } else { 0 };
        let k = de + self.noeuds[de..n].iter().take_while(|&&k| k <= u).count();
        k.saturating_sub(1)
    }

    fn fonctions(&self, travee: usize, u: f64) -> Vec<f64> {
        let o = self.ordre;
        let (mut n, mut g, mut d) = (vec![0.0; o], vec![0.0; o], vec![0.0; o]);
        n[0] = 1.0;
        for j in 1..o {
            g[j] = u - self.noeuds[(travee + 1).saturating_sub(j)];
            d[j] = self.noeuds[travee + j] - u;
            let mut garde = 0.0;
            for r in 0..j {
                let t = n[r] / (d[r + 1] + g[j - r]);
                n[r] = garde + d[r + 1] * t;
                garde = g[j - r] * t;
            }
            n[j] = garde;
        }
        if !self.poids.is_empty() && travee + 1 >= o {
            let w = &self.poids[travee + 1 - o..=travee];
            let s: f64 = n.iter().zip(w).map(|(a, b)| a * b).sum();
            if s != 0.0 {
                n = n.iter().zip(w).map(|(a, b)| a * b / s).collect();
            }
        }
        n
    }

    fn point(&self, u: f64) -> V3 {
        let max = self.noeuds[self.noeuds.len() - 1];
        let u = if proche(u, max, 1e-9, 0.0) { max } else { u };
        let t = self.travee(u);
        let p = self.ordre - 1;
        self.fonctions(t, u)
            .iter()
            .enumerate()
            .filter_map(|(i, f)| self.controles.get((t + i).checked_sub(p)?).map(|c| *c * *f))
            .fold(NUL, Add::add)
    }

    fn bridee(&self) -> bool {
        let k = &self.noeuds;
        let egaux = |s: &[f64]| s.iter().all(|v| *v == s[0]);
        egaux(&k[..self.ordre]) && egaux(&k[k.len() - self.ordre..])
    }

    /// Découpe exacte d'une cubique bridée en Bézier.
    fn decoupe(&self) -> Vec<Bezier> {
        const P: usize = 3;
        let (k, c) = (&self.noeuds, &self.controles);
        let m = c.len() - 1 + P + 1;
        let (mut a, mut b) = (P, P + 1);
        let mut bez = [c[0], c[1], c[2], c[3]];
        let mut out = Vec::new();
        while b < m {
            let mut suite = [NUL; 4];
            let i = b;
            while b < m && proche(k[b + 1], k[b], 1e-9, 0.0) {
                b += 1;
            }
            let mult = b - i + 1;
            if mult < P {
                let mut alphas = [0.0; P];
                for j in (mult + 1..=P).rev() {
                    alphas[j - mult - 1] = (k[b] - k[a]) / (k[a + j] - k[a]);
                }
                let r = P - mult;
                for j in 1..=r {
                    let s = mult + j;
                    for n in (s..=P).rev() {
                        let al = alphas[n - s];
                        bez[n] = bez[n] * al + bez[n - 1] * (1.0 - al);
                    }
                    if b < m {
                        suite[r - j] = bez[P];
                    }
                }
            }
            out.push(bez);
            if b < m {
                for i in P.saturating_sub(mult)..=P {
                    suite[i] = c[b - P + i];
                }
                a = b;
                b += 1;
                bez = suite;
            }
        }
        out
    }

    fn approche(&self) -> Vec<Bezier> {
        let max = self.noeuds[self.noeuds.len() - 1];
        let mut p = cordes(&self.controles);
        if max != 1.0 {
            p.iter_mut().for_each(|v| *v *= max);
        }
        for _ in 0..3 {
            let mut q: Vec<f64> = p.windows(2).flat_map(|w| [w[0], (w[0] + w[1]) / 2.0]).collect();
            q.extend(p.last());
            p = q;
        }
        interpole(&p.into_iter().map(|u| self.point(u)).collect::<Vec<_>>())
    }
}

/// Paramètres normalisés à la corde, de 0 à 1.
fn cordes(p: &[V3]) -> Vec<f64> {
    let d: Vec<f64> = p.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f64 = d.iter().sum();
    if !(total > 1e-12) {
        return Vec::new();
    }
    let mut s = 0.0;
    let mut out = vec![0.0];
    for v in &d[..d.len() - 1] {
        s += v;
        out.push(s / total);
    }
    out.push(1.0);
    out
}

/// Bézier cubiques passant par des points, dérivées continues.
fn interpole(p: &[V3]) -> Vec<Bezier> {
    if p.len() < 3 {
        return Vec::new();
    }
    let n = p.len() - 1;
    let (mut a, mut b) = (vec![1.0; n], vec![4.0; n]);
    b[0] = 2.0;
    b[n - 1] = 7.0;
    a[n - 1] = 2.0;
    let mut r: Vec<V3> = (0..n).map(|i| (p[i] * 2.0 + p[i + 1]) * 2.0).collect();
    r[0] = p[0] + p[1] * 2.0;
    r[n - 1] = p[n - 1] * 8.0 + p[n];
    // système tridiagonal, surdiagonale à 1
    for i in 1..n {
        let k = a[i] / b[i - 1];
        b[i] -= k;
        r[i] = r[i] - r[i - 1] * k;
    }
    let mut c1 = vec![NUL; n];
    c1[n - 1] = r[n - 1] * (1.0 / b[n - 1]);
    for i in (0..n - 1).rev() {
        c1[i] = (r[i] - c1[i + 1]) * (1.0 / b[i]);
    }
    (0..n)
        .map(|i| {
            let c2 = if i + 1 < n { p[i + 1] * 2.0 - c1[i + 1] } else { (c1[i] + p[n]) * 0.5 };
            [p[i], c1[i], c2, p[i + 1]]
        })
        .collect()
}

/// Résout A·x = b, pivot partiel ; les zéros sous le pivot sont sautés.
fn resout(mut a: Vec<Vec<f64>>, mut b: Vec<V3>) -> Option<Vec<V3>> {
    let n = b.len();
    for i in 0..n {
        let piv = (i..n).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs()))?;
        if !(a[piv][i].abs() > 0.0) {
            return None;
        }
        a.swap(i, piv);
        b.swap(i, piv);
        let (haut, bas) = a.split_at_mut(i + 1);
        for (j, ligne) in bas.iter_mut().enumerate() {
            let k = ligne[i] / haut[i][i];
            if k != 0.0 {
                for c in i..n {
                    ligne[c] -= k * haut[i][c];
                }
                b[i + 1 + j] = b[i + 1 + j] - b[i] * k;
            }
        }
    }
    for i in (0..n).rev() {
        for j in i + 1..n {
            if a[i][j] != 0.0 {
                b[i] = b[i] - b[j] * a[i][j];
            }
        }
        b[i] = b[i] * (1.0 / a[i][i]);
    }
    Some(b)
}

/// La spline d'AutoCAD passant par des points.
fn par_points(points: &[V3], tangentes: Option<(V3, V3)>) -> Option<Base> {
    let t = cordes(points);
    if t.len() < 2 || t.len() > 4000 {
        return None;
    }
    let n = points.len() - 1;
    let mut k = vec![0.0; 4];
    k.extend(&t[1..n]);
    k.extend([1.0; 4]);
    let base = Base { noeuds: k.clone(), poids: Vec::new(), ordre: 4, controles: vec![NUL; n + 3] };
    let mut lignes: Vec<Vec<f64>> = t
        .iter()
        .map(|&u| {
            let s = base.travee(u);
            let mut l = vec![0.0; n + 3];
            l[s - 3..=s].copy_from_slice(&base.fonctions(s, u));
            l
        })
        .collect();
    let mut b = points.to_vec();
    let m = k.len() - 1;
    let (mut l1, mut l2) = (vec![0.0; n + 3], vec![0.0; n + 3]);
    let (mut b1, mut b2) = (NUL, NUL);
    if let Some((d, f)) = tangentes {
        let total: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        l1[..2].copy_from_slice(&[-1.0, 1.0]);
        l2[n + 1..].copy_from_slice(&[-1.0, 1.0]);
        b1 = d.unite(total) * (k[4] / 3.0);
        b2 = f.unite(total) * ((1.0 - k[m - 4]) / 3.0);
    } else {
        // courbure nulle aux deux bouts
        let (u1, u2) = (k[4], k[5]);
        let f = 6.0 / u1;
        l1[..3].copy_from_slice(&[f / u1, -f * (u1 + u2) / (u1 * u2), f / u2]);
        let (v1, v2) = (k[m - 4], k[m - 5]);
        let f = 6.0 / (1.0 - v1);
        l2[n..].copy_from_slice(&[f / (1.0 - v2), -f * (2.0 - v1 - v2) / (1.0 - v1) / (1.0 - v2), f / (1.0 - v1)]);
    }
    lignes.insert(1, l1);
    lignes.insert(lignes.len() - 1, l2);
    b.insert(1, b1);
    b.insert(b.len() - 1, b2);
    Some(Base { controles: resout(lignes, b)?, ..base })
}

/// Une B-spline ramenée à son domaine, ou rien s'il n'y a rien à changer.
///
/// La courbe n'existe qu'entre les nœuds `degre` et `n`. Une spline fermée
/// en a souvent au-delà : chaque bout est inséré comme nœud jusqu'à ce que
/// la courbe y passe, puis le surplus se coupe. Portage de `_bride`.
fn bride(s: &Spline) -> Option<Spline> {
    let (n, p) = (s.controles.len(), s.degre);
    let mut k = s.noeuds.clone();
    if p < 1 || n <= p || k.len() != n + p + 1 || (!s.poids.is_empty() && s.poids.len() != n) {
        return None;
    }
    if k.iter().any(|v| !v.is_finite()) || k.windows(2).any(|w| w[0] > w[1]) {
        return None;
    }
    let jeu = 1e-9 * (k[n + p] - k[0]);
    let (debut, fin) = (k[p], k[n]);
    if fin - debut <= jeu || (k[p] - k[0] <= jeu && k[n + p] - k[n] <= jeu) {
        return None;
    }
    for v in &mut k {
        if (*v - debut).abs() <= jeu {
            *v = debut;
        } else if (*v - fin).abs() <= jeu {
            *v = fin;
        }
    }
    // (point × poids, poids)
    let mut c: Vec<(V3, f64)> =
        s.controles.iter().enumerate().map(|(i, x)| (i, x, s.poids.get(i).copied().unwrap_or(1.0))).map(|(_, x, w)| (*x * w, w)).collect();
    for u in [debut, fin] {
        while k.iter().filter(|v| **v == u).count() < p {
            let t = k.iter().rposition(|v| *v <= u)?;
            let neufs = (0..=c.len())
                .map(|i| {
                    if i + p <= t {
                        return c[i];
                    }
                    if i > t {
                        return c[i - 1];
                    }
                    let a = (u - k[i]) / (k[i + p] - k[i]);
                    let (x, y) = (c[i - 1], c[i.min(c.len() - 1)]);
                    (y.0 * a + x.0 * (1.0 - a), y.1 * a + x.1 * (1.0 - a))
                })
                .collect();
            c = neufs;
            k.insert(t + 1, u);
        }
    }
    let premier = k.iter().rposition(|v| *v == debut)? - p;
    let dernier = k.iter().position(|v| *v == fin)?;
    let c = c.get(premier..dernier)?;
    if c.iter().any(|q| q.1.abs() < 1e-12) {
        return None;
    }
    let mut noeuds = vec![debut; p + 1];
    noeuds.extend(k.iter().filter(|v| debut < **v && **v < fin));
    noeuds.extend(std::iter::repeat_n(fin, p + 1));
    Some(Spline {
        noeuds,
        controles: c.iter().map(|q| q.0 * (1.0 / q.1)).collect(),
        poids: if s.poids.is_empty() { Vec::new() } else { c.iter().map(|q| q.1).collect() },
        ..s.clone()
    })
}

impl Spline {
    /// Vrai si le tracé a pu être ajouté.
    pub fn trace(&self, t: &mut Trace) -> bool {
        if let Some(s) = bride(self) {
            return s.trace(t);
        }
        let base = if !self.controles.is_empty() {
            Base::new(self.controles.clone(), self.degre + 1, self.noeuds.clone(), self.poids.clone())
        } else if self.passages.len() >= 2 {
            par_points(&self.passages, self.tangentes)
        } else {
            None
        };
        let Some(b) = base else { return false };
        if t.pas.is_empty() {
            t.depart = b.point(0.0);
        }
        t.beziers(if self.exacte(&b) { b.decoupe() } else { b.approche() });
        true
    }

    fn exacte(&self, b: &Base) -> bool {
        b.ordre == 4 && b.poids.is_empty() && b.bridee()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cercle_a_la_tolerance() {
        let mut t = Trace::default();
        Ellipse::arc(v3(5.0, 0.0, 0.0), 10.0, Z, 0.0, 360.0).trace(&mut t);
        let p = &t.aplatit(0.02)[0];
        assert!(p.len() > 20);
        assert!(p.iter().all(|q| ((q.0 - 5.0).hypot(q.1) - 10.0).abs() < 0.005));
    }

    #[test]
    fn renflement_demi_cercle() {
        let t = polyligne(&[(0.0, 0.0, 1.0), (2.0, 0.0, 0.0)], false, &Ocs::new(Z), 0.0);
        let bas = t.aplatit(0.001)[0].iter().map(|p| p.1).fold(0.0, f64::min);
        assert!((bas + 1.0).abs() < 1e-3);
    }

    #[test]
    fn spline_passe_par_ses_points() {
        let pts = [v3(0.0, 0.0, 0.0), v3(1.0, 2.0, 0.0), v3(3.0, 1.0, 0.0), v3(4.0, 4.0, 0.0)];
        let b = par_points(&pts, None).unwrap();
        for (u, p) in cordes(&pts).into_iter().zip(pts) {
            assert!(b.point(u).distance(p) < 1e-9);
        }
    }

    #[test]
    fn miroir_echange_les_angles() {
        let m = M44 { ux: -X, uy: Y, uz: Z, t: NUL };
        let e = Ellipse::arc(NUL, 1.0, Z, 0.0, 90.0).transforme(&m).unwrap();
        assert!((balayage(e.debut, e.fin, TAU) - FRAC_PI_2).abs() < 1e-9);
    }
}
