//! Dilater ou éroder des contours fermés. Portage de
//! `toolpath.offset_contours`, **au bit près**.
//!
//! Seule la recherche du segment voisin change de méthode : un arbre de
//! boîtes, au lieu des cases et de shapely. La question est la même — un
//! segment passe-t-il à moins du seuil ? — et le calcul de distance aussi.

use crate::geom::{bornes, hypot, Boite, Point, Polyligne};

const ONGLET_MAX: f64 = 4.0;
const TOLERANCE: f64 = 0.92;
const COUTURE_MAX: f64 = 6.0;
/// Au-delà, un seul côté demanderait trop de points : au Python.
const POINTS_MAX: f64 = 2e8;

/// `sum()` de Python 3.12 et suivants, qui compense les arrondis.
pub fn somme(valeurs: impl Iterator<Item = f64>) -> f64 {
    let (mut total, mut reste) = (0.0f64, 0.0f64);
    for v in valeurs {
        let t = total + v;
        reste += if total.abs() >= v.abs() { (total - t) + v } else { (v - t) + total };
        total = t;
    }
    total + reste
}

pub(crate) fn longueur(p: &[Point]) -> f64 {
    somme(p.windows(2).map(|w| hypot(w[1].0 - w[0].0, w[1].1 - w[0].1)))
}

/// Les points sans la fermeture, s'il y en a une.
fn ouvert(p: &[Point]) -> &[Point] {
    if p.len() > 2 && p[0] == p[p.len() - 1] {
        &p[..p.len() - 1]
    } else {
        p
    }
}

fn aire(p: &[Point]) -> f64 {
    let pts = ouvert(p);
    let mut total = 0.0;
    for (i, a) in pts.iter().enumerate() {
        let b = pts[(i + 1) % pts.len()];
        total += a.0 * b.1 - b.0 * a.1;
    }
    total / 2.0
}

/// Lancer de rayon horizontal : nombre de croisements impair = dedans.
fn dedans((x, y): Point, p: &[Point]) -> bool {
    let pts = ouvert(p);
    let mut dedans = false;
    for (i, &(ax, ay)) in pts.iter().enumerate() {
        let (bx, by) = pts[if i == 0 { pts.len() - 1 } else { i - 1 }];
        if (ay > y) != (by > y) && ax + (y - ay) / (by - ay) * (bx - ax) > x {
            dedans = !dedans;
        }
    }
    dedans
}

fn unitaire(x: f64, y: f64) -> Option<Point> {
    let l = hypot(x, y);
    (l > 1e-12).then_some((x / l, y / l))
}

/// Décale une polyligne d'exactement `d`, raccords en onglet.
fn decale(poly: &[Point], d: f64) -> Polyligne {
    if poly.len() < 2 {
        return Vec::new();
    }
    let pts = ouvert(poly);
    let ferme = pts.len() < poly.len();
    let n = pts.len();
    let mut out = Vec::with_capacity(n + 1);
    for (i, &(x, y)) in pts.iter().enumerate() {
        let avant = (i > 0 || ferme).then(|| pts[if i == 0 { n - 1 } else { i - 1 }]);
        let apres = (i + 1 < n || ferme).then(|| pts[(i + 1) % n]);
        let n1 = avant.and_then(|a| unitaire(y - a.1, a.0 - x));
        let n2 = apres.and_then(|b| unitaire(b.1 - y, x - b.0));
        out.push(match (n1, n2) {
            (None, None) => (x, y),
            (Some(v), None) | (None, Some(v)) => (x + v.0 * d, y + v.1 * d),
            (Some(a), Some(b)) => {
                let denom = 1.0 + (a.0 * b.0 + a.1 * b.1);
                if denom <= 1.0 / ONGLET_MAX {
                    let m = unitaire(a.0 + b.0, a.1 + b.1).unwrap_or(a);
                    (x + m.0 * d * ONGLET_MAX, y + m.1 * d * ONGLET_MAX)
                } else {
                    (x + (a.0 + b.0) / denom * d, y + (a.1 + b.1) / denom * d)
                }
            }
        });
    }
    if ferme {
        out.push(out[0]);
    }
    out
}

// --- le voisin le plus proche ----------------------------------------------

#[derive(Clone, Copy)]
struct Segment {
    ax: f64,
    ay: f64,
    dx: f64,
    dy: f64,
    carre: f64,
}

impl Segment {
    fn new(a: Point, b: Point) -> Self {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        Segment { ax: a.0, ay: a.1, dx, dy, carre: dx * dx + dy * dy }
    }

    /// Du point au segment, en x et en y.
    #[inline]
    fn ecart(&self, x: f64, y: f64) -> (f64, f64) {
        if self.carre <= 1e-18 {
            return (x - self.ax, y - self.ay);
        }
        let v = ((x - self.ax) * self.dx + (y - self.ay) * self.dy) / self.carre;
        let t = 0.0f64.max(1.0f64.min(v));
        (x - (self.ax + self.dx * t), y - (self.ay + self.dy * t))
    }

    fn boite(&self) -> Boite {
        let (bx, by) = (self.ax + self.dx, self.ay + self.dy);
        (self.ax.min(bx), self.ay.min(by), self.ax.max(bx), self.ay.max(by))
    }
}

struct Noeud {
    boite: Boite,
    /// Feuille : `debut..fin` dans les segments. Sinon, les deux enfants :
    /// le suivant dans le tableau, et `fin`.
    debut: u32,
    fin: u32,
    feuille: bool,
}

struct Arbre {
    segments: Vec<Segment>,
    noeuds: Vec<Noeud>,
    /// Ce que l'arrondi peut coûter à une distance entre boîtes.
    jeu: f64,
}

fn unit(a: Boite, b: Boite) -> Boite {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

impl Arbre {
    fn new(contours: &[Polyligne]) -> Self {
        let mut segments: Vec<Segment> =
            contours.iter().flat_map(|c| c.windows(2).map(|w| Segment::new(w[0], w[1]))).collect();
        let grand = contours.iter().flatten().fold(1.0f64, |m, p| m.max(p.0.abs()).max(p.1.abs()));
        let mut a = Arbre { segments: Vec::new(), noeuds: Vec::new(), jeu: 1e-12 * grand };
        if !segments.is_empty() {
            let n = segments.len();
            a.batit(&mut segments, 0, n);
        }
        a.segments = segments;
        a
    }

    fn batit(&mut self, s: &mut [Segment], debut: usize, fin: usize) {
        let part = &mut s[debut..fin];
        let boite = part.iter().map(Segment::boite).reduce(unit).unwrap_or_default();
        let ici = self.noeuds.len();
        let feuille = part.len() <= 4;
        self.noeuds.push(Noeud { boite, debut: debut as u32, fin: fin as u32, feuille });
        if feuille {
            return;
        }
        let milieu = part.len() / 2;
        let cle: fn(&Segment) -> f64 = if boite.2 - boite.0 >= boite.3 - boite.1 {
            |s| 2.0 * s.ax + s.dx
        } else {
            |s| 2.0 * s.ay + s.dy
        };
        part.select_nth_unstable_by(milieu, |a, b| cle(a).total_cmp(&cle(b)));
        self.batit(s, debut, debut + milieu);
        self.noeuds[ici].fin = self.noeuds.len() as u32;
        self.batit(s, debut + milieu, fin);
    }

    /// Un segment passe-t-il à moins de `seuil` du point ? `dernier` : celui
    /// qui répondait oui au point précédent, éprouvé d'abord.
    fn proche(&self, x: f64, y: f64, seuil: f64, dernier: &mut Option<usize>, pile: &mut Vec<u32>) -> bool {
        // le carré tranche, sauf au ras du seuil où la racine exacte décide
        let (bas, haut) = (seuil * seuil * (1.0 - 1e-12), seuil * seuil * (1.0 + 1e-12));
        let touche = |s: &Segment| {
            let (ex, ey) = s.ecart(x, y);
            let c = ex * ex + ey * ey;
            c < bas || (c <= haut && hypot(ex, ey) < seuil)
        };
        if dernier.is_some_and(|i| touche(&self.segments[i])) {
            return true;
        }
        let limite = (seuil + self.jeu) * (seuil + self.jeu) * (1.0 + 1e-9);
        let vers = |b: &Boite| {
            let ex = (b.0 - x).max(x - b.2).max(0.0);
            let ey = (b.1 - y).max(y - b.3).max(0.0);
            ex * ex + ey * ey
        };
        pile.clear();
        if !self.noeuds.is_empty() {
            pile.push(0);
        }
        while let Some(i) = pile.pop() {
            let n = &self.noeuds[i as usize];
            if vers(&n.boite) > limite {
                continue;
            }
            if n.feuille {
                if let Some(k) = (n.debut as usize..n.fin as usize).find(|&k| touche(&self.segments[k])) {
                    *dernier = Some(k);
                    return true;
                }
                continue;
            }
            let (g, d) = (i + 1, n.fin);
            // le plus proche en dernier : il sera vu d'abord
            if vers(&self.noeuds[g as usize].boite) <= vers(&self.noeuds[d as usize].boite) {
                pile.extend([d, g]);
            } else {
                pile.extend([g, d]);
            }
        }
        false
    }

    /// Un segment de l'arbre s'approche-t-il de `seuil`, ou presque, d'un
    /// point quelconque du côté `a`–`b` ? Peut dire oui à tort, jamais non.
    fn cote_voisin(&self, a: Point, b: Point, seuil: f64, pile: &mut Vec<u32>) -> bool {
        let cote = Segment::new(a, b);
        let grand = a.0.abs().max(a.1.abs()).max(b.0.abs()).max(b.1.abs());
        let limite = (seuil + self.jeu + 1e-12 * grand) * (1.0 + 1e-9);
        let c = cote.boite();
        let l = cote.carre.sqrt();
        let (nx, ny) = if l > 1e-9 { (-cote.dy / l, cote.dx / l) } else { (0.0, 0.0) };
        let loin = |b: &Boite| {
            let ex = (b.0 - c.2).max(c.0 - b.2).max(0.0);
            let ey = (b.1 - c.3).max(c.1 - b.3).max(0.0);
            if ex * ex + ey * ey > limite * limite {
                return true;
            }
            // de part et d'autre de la droite du côté
            let (mx, my) = ((b.0 + b.2) / 2.0 - cote.ax, (b.1 + b.3) / 2.0 - cote.ay);
            let demi = ((b.2 - b.0) * nx.abs() + (b.3 - b.1) * ny.abs()) / 2.0;
            (mx * nx + my * ny).abs() - demi > limite
        };
        let croise = |s: &Segment| {
            let d = cote.dx * s.dy - cote.dy * s.dx;
            let (qx, qy) = (s.ax - cote.ax, s.ay - cote.ay);
            let (t, u) = ((qx * s.dy - qy * s.dx) / d, (qx * cote.dy - qy * cote.dx) / d);
            (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u)
        };
        let pres = |(x, y): (f64, f64)| x * x + y * y <= limite * limite;
        pile.clear();
        if !self.noeuds.is_empty() {
            pile.push(0);
        }
        while let Some(i) = pile.pop() {
            let n = &self.noeuds[i as usize];
            if loin(&n.boite) {
                continue;
            }
            if !n.feuille {
                pile.extend([n.fin, i + 1]);
                continue;
            }
            if self.segments[n.debut as usize..n.fin as usize].iter().any(|s| {
                pres(s.ecart(a.0, a.1))
                    || pres(s.ecart(b.0, b.1))
                    || pres(cote.ecart(s.ax, s.ay))
                    || pres(cote.ecart(s.ax + s.dx, s.ay + s.dy))
                    || croise(s)
            }) {
                return true;
            }
        }
        false
    }
}

// --- l'élagage ----------------------------------------------------------------

/// Retire d'un contour décalé les boucles qu'il s'est faites : tout point
/// revenu trop près de la source. `None` : trop de points à éprouver.
fn elague(arbre: &Arbre, contour: Polyligne, distance: f64) -> Option<Vec<Polyligne>> {
    if contour.len() < 2 {
        return Some(if contour.is_empty() { Vec::new() } else { vec![contour] });
    }
    let voulu = distance.abs();
    let seuil = voulu * TOLERANCE;
    let pas = (voulu / 3.0).max(1e-4);
    let mut morceaux: Vec<Polyligne> = Vec::new();
    let mut courant: Polyligne = Vec::new();
    let (mut dernier, mut pile) = (None, Vec::new());
    for w in contour.windows(2) {
        let ((x1, y1), (x2, y2)) = (w[0], w[1]);
        let nombre = hypot(x2 - x1, y2 - y1) / pas;
        if !(nombre < POINTS_MAX) {
            return None;
        }
        let n = (nombre as u64).max(1);
        // un long côté sans voisin n'a que de bons points : seuls comptent
        // alors les rangs 0, 1 et n
        let libre = n > 8 && !arbre.cote_voisin(w[0], w[1], seuil, &mut pile);
        let mut k = 0;
        while k <= n {
            let t = k as f64 / n as f64;
            let (x, y) = (x1 + (x2 - x1) * t, y1 + (y2 - y1) * t);
            if libre || !arbre.proche(x, y, seuil, &mut dernier, &mut pile) {
                if courant.len() <= 1 || k == n {
                    courant.push((x, y));
                }
            } else if !courant.is_empty() {
                let m = std::mem::take(&mut courant);
                if m.len() > 1 {
                    morceaux.push(m);
                }
            }
            k = if libre && k == 1 { n.max(2) } else { k + 1 };
        }
    }
    if courant.len() > 1 {
        morceaux.push(courant);
    }
    if morceaux.len() == 1 && morceaux[0].len() >= contour.len() - 1 {
        return Some(vec![contour]); // rien n'a été coupé
    }
    morceaux.retain(|m| longueur(m) > pas);
    Some(recoud(morceaux, voulu))
}

fn ecart(a: Point, b: Point) -> f64 {
    hypot(b.0 - a.0, b.1 - a.1)
}

/// Recoud des morceaux d'un contour coupé en contours fermés.
fn recoud(mut pieces: Vec<Polyligne>, voulu: f64) -> Vec<Polyligne> {
    let saut = (voulu * COUTURE_MAX).max(1e-6);
    let bout = |p: &Polyligne| p[p.len() - 1];
    if pieces.len() > 1 && ecart(bout(&pieces[pieces.len() - 1]), pieces[0][0]) <= saut {
        // le point de départ tombait au milieu d'un morceau
        if let Some(mut fin) = pieces.pop() {
            fin.append(&mut pieces[0]);
            pieces[0] = fin;
        }
    }
    let mut out: Vec<Polyligne> = Vec::new();
    for m in pieces {
        match out.last_mut() {
            Some(c) if ecart(bout(c), m[0]) <= saut => c.extend(m),
            _ => out.push(m),
        }
    }
    out.retain(|c| c.len() >= 3);
    for c in &mut out {
        if ecart(c[0], bout(c)) > 1e-9 {
            c.push(c[0]);
        }
    }
    out
}

/// Dilate (`distance` > 0) ou érode des contours fermés. `retournes` : les
/// rangs de ceux que le groupe tient pour des creux. `None` : au Python.
pub fn contours(contours: &[Polyligne], distance: f64, retournes: &[u64]) -> Option<Vec<Polyligne>> {
    let boites: Vec<Option<Boite>> =
        contours.iter().map(|c| if c.len() >= 4 { bornes(std::iter::once(c)) } else { None }).collect();
    let mut arbre = None;
    let mut out = Vec::with_capacity(contours.len());
    for (rang, poly) in contours.iter().enumerate() {
        let depart = if poly.len() < 4 { 0.0 } else { aire(poly).abs() };
        if depart < 1e-12 {
            out.push(poly.clone());
            continue;
        }
        let (px, py) = poly[0];
        let autour = boites
            .iter()
            .enumerate()
            .filter(|&(j, b)| {
                j != rang
                    && b.is_some_and(|b| b.0 <= px && px <= b.2 && b.1 <= py && py <= b.3)
                    && dedans(poly[0], &contours[j])
            })
            .count();
        let creux = (autour % 2 == 1) != retournes.contains(&(rang as u64));
        // solide et dilatation, ou creux et érosion : l'aire doit croître
        let grandit = (distance > 0.0) != creux;
        let candidats = [decale(poly, distance.abs()), decale(poly, -distance.abs())];
        let aires = candidats.each_ref().map(|c| if c.len() >= 4 { aire(c).abs() } else { -1.0 });
        let premier = if grandit { aires[0] > aires[1] } else { aires[0] < aires[1] };
        let i = usize::from(!premier);
        // retourné sur lui-même : le détail a disparu
        if aires[i] < 0.0 || (!grandit && aires[i] >= depart) {
            continue;
        }
        let [a, b] = candidats;
        let retenu = if i == 0 { a } else { b };
        out.extend(elague(arbre.get_or_insert_with(|| Arbre::new(contours)), retenu, distance)?);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carre(x: f64, c: f64) -> Polyligne {
        vec![(x, x), (x + c, x), (x + c, x + c), (x, x + c), (x, x)]
    }

    #[test]
    fn plein_erode_et_creux_dilate() {
        let r = contours(&[carre(0.0, 10.0), carre(3.0, 4.0)], -0.5, &[]).unwrap();
        assert_eq!(bornes([&r[0]]), Some((0.5, 0.5, 9.5, 9.5)));
        assert_eq!(bornes([&r[1]]), Some((2.5, 2.5, 7.5, 7.5)));
    }

    #[test]
    fn nervure_trop_fine_disparait() {
        assert!(contours(&[carre(0.0, 1.0)], -0.6, &[]).unwrap().is_empty());
    }

    #[test]
    fn arbre_comme_la_force_brute() {
        let mut g = 7u64;
        let mut h = || {
            g ^= g << 13;
            g ^= g >> 7;
            g ^= g << 17;
            (g % 10_000) as f64 / 100.0
        };
        let c: Polyligne = (0..400).map(|_| (h(), h())).collect();
        let a = Arbre::new(std::slice::from_ref(&c));
        let (mut d, mut pile) = (None, Vec::new());
        for _ in 0..5000 {
            let (x, y, s) = (h(), h(), h() / 50.0);
            let vrai = c.windows(2).any(|w| {
                let e = Segment::new(w[0], w[1]).ecart(x, y);
                hypot(e.0, e.1) < s
            });
            assert_eq!(a.proche(x, y, s, &mut d, &mut pile), vrai);
        }
    }
}
