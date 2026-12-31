//! Géométrie plane : emprises, courbes, et la règle non nulle ramenée au
//! pair-impair. Portage de `geometry.py`.

use std::collections::{HashMap, HashSet};

pub type Point = (f64, f64);
pub type Polyligne = Vec<Point>;
/// x min, y min, x max, y max.
pub type Boite = (f64, f64, f64, f64);
type Segment = (f64, f64, f64, f64);

pub fn bornes<'a>(polys: impl IntoIterator<Item = &'a Polyligne>) -> Option<Boite> {
    let mut b: Option<Boite> = None;
    for &(x, y) in polys.into_iter().flatten() {
        b = Some(match b {
            None => (x, y, x, y),
            Some((x1, y1, x2, y2)) => (x1.min(x), y1.min(y), x2.max(x), y2.max(y)),
        });
    }
    b
}

/// `math.hypot` de Python, au bit près : la norme est corrigée de son
/// erreur d'arrondi, ce que ne fait pas `f64::hypot`.
pub fn hypot(x: f64, y: f64) -> f64 {
    let (x, y) = (x.abs(), y.abs());
    let max = x.max(y);
    if max == 0.0 || !max.is_finite() || max < 1e-290 {
        return x.hypot(y);
    }
    // la puissance de deux juste au-dessus de `max`
    let e = ((max.to_bits() >> 52) as i64) - 1022;
    let echelle = f64::from_bits(((1023 - e) as u64) << 52);
    let (mut somme, mut f1, mut f2) = (1.0f64, 0.0f64, 0.0f64);
    let mut ajoute = |a: f64, b: f64| {
        let haut = a * b;
        let bas = a.mul_add(b, -haut);
        let s = somme + haut;
        f2 += (somme - s) + haut;
        somme = s;
        f1 += bas;
        somme - 1.0 + (f1 + f2)
    };
    ajoute(x * echelle, x * echelle);
    let h = ajoute(y * echelle, y * echelle).sqrt();
    let r = ajoute(-h, h);
    (h + r / (2.0 * h)) / echelle
}

/// Discrétise une Bézier cubique, **hors point de départ**.
pub fn cubique(p0: Point, p1: Point, p2: Point, p3: Point, tolerance: f64) -> Polyligne {
    let d = (p0.0 - 2.0 * p1.0 + p2.0).abs()
        + (p0.1 - 2.0 * p1.1 + p2.1).abs()
        + (p1.0 - 2.0 * p2.0 + p3.0).abs()
        + (p1.1 - 2.0 * p2.1 + p3.1).abs();
    if !d.is_finite() {
        // point illisible : la corde seule, que l'import écarte ensuite
        return vec![p3];
    }
    let n = ((d / tolerance.max(1e-6)).sqrt() * 2.0).min(64.0) as usize;
    let n = n.max(2);
    (1..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let f = |a: f64, b: f64, c: f64, d: f64| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            (f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1))
        })
        .collect()
}

// --- la règle non nulle ----------------------------------------------------

/// Clé d'un point : `-0.0` et `0.0` n'en font qu'une, comme en Python.
fn cle(p: Point) -> (u64, u64) {
    ((p.0 + 0.0).to_bits(), (p.1 + 0.0).to_bits())
}

type Coupes = HashMap<usize, Vec<(f64, Point)>>;

fn coupes(segs: &[Segment], tol: f64) -> Coupes {
    const EPS: f64 = 1e-9;
    let x_min: Vec<f64> = segs.iter().map(|s| s.0.min(s.2)).collect();
    let x_max: Vec<f64> = segs.iter().map(|s| s.0.max(s.2)).collect();
    let y_min: Vec<f64> = segs.iter().map(|s| s.1.min(s.3)).collect();
    let y_max: Vec<f64> = segs.iter().map(|s| s.1.max(s.3)).collect();
    let mut ordre: Vec<usize> = (0..segs.len()).collect();
    ordre.sort_by(|&a, &b| x_min[a].total_cmp(&x_min[b]));
    let mut actifs: Vec<usize> = Vec::new();
    let mut out = Coupes::new();
    for k in ordre {
        let (ax, ay, bx, by) = segs[k];
        let gauche = x_min[k] - tol;
        actifs.retain(|&j| x_max[j] >= gauche);
        let (bas, haut) = (y_min[k] - tol, y_max[k] + tol);
        let (rx, ry) = (bx - ax, by - ay);
        let lr = hypot(rx, ry);
        for &j in &actifs {
            if y_max[j] < bas || y_min[j] > haut {
                continue;
            }
            let (cx, cy, dx, dy) = segs[j];
            let (sx, sy) = (dx - cx, dy - cy);
            let ls = hypot(sx, sy);
            let (qx, qy) = (cx - ax, cy - ay);
            let den = rx * sy - ry * sx;
            if den.abs() <= 1e-12 * lr * ls {
                // parallèles : seul un recouvrement colinéaire compte
                if (qx * ry - qy * rx).abs() > tol * lr {
                    continue;
                }
                for (px, py) in [(cx, cy), (dx, dy)] {
                    let t = ((px - ax) * rx + (py - ay) * ry) / (lr * lr);
                    if EPS < t && t < 1.0 - EPS {
                        out.entry(k).or_default().push((t, (px, py)));
                    }
                }
                for (px, py) in [(ax, ay), (bx, by)] {
                    let u = ((px - cx) * sx + (py - cy) * sy) / (ls * ls);
                    if EPS < u && u < 1.0 - EPS {
                        out.entry(j).or_default().push((u, (px, py)));
                    }
                }
                continue;
            }
            let t = (qx * sy - qy * sx) / den;
            let u = (qx * ry - qy * rx) / den;
            if !(-EPS..=1.0 + EPS).contains(&t) || !(-EPS..=1.0 + EPS).contains(&u) {
                continue;
            }
            let dans_t = EPS < t && t < 1.0 - EPS;
            let dans_u = EPS < u && u < 1.0 - EPS;
            if !(dans_t || dans_u) {
                continue; // un sommet partagé
            }
            // un seul point pour les deux segments : ils se rechaînent
            let p = if !dans_t {
                if t <= EPS { (ax, ay) } else { (bx, by) }
            } else if !dans_u {
                if u <= EPS { (cx, cy) } else { (dx, dy) }
            } else {
                (ax + t * rx, ay + t * ry)
            };
            if dans_t {
                out.entry(k).or_default().push((t, p));
            }
            if dans_u {
                out.entry(j).or_default().push((u, p));
            }
        }
        actifs.push(k);
    }
    out
}

/// Nombre d'enroulement autour d'une boucle, ses arêtes par tranche.
struct Tranches {
    y0: f64,
    h: f64,
    tranches: HashMap<i64, Vec<Segment>>,
}

impl Tranches {
    fn new(segs: &[Segment]) -> Self {
        let y0 = segs.iter().map(|s| s.1.min(s.3)).fold(f64::INFINITY, f64::min);
        let y1 = segs.iter().map(|s| s.1.max(s.3)).fold(f64::NEG_INFINITY, f64::max);
        let nb = ((segs.len() as f64).sqrt() as usize).max(1);
        let h = ((y1 - y0) / nb as f64).max(1e-12);
        let mut tranches: HashMap<i64, Vec<Segment>> = HashMap::new();
        for s in segs.iter().filter(|s| s.1 != s.3) {
            let (lo, hi) = (s.1.min(s.3), s.1.max(s.3));
            for k in ((lo - y0) / h) as i64..=((hi - y0) / h) as i64 {
                tranches.entry(k).or_default().push(*s);
            }
        }
        Tranches { y0, h, tranches }
    }

    fn enroulement(&self, px: f64, py: f64) -> i32 {
        let mut w = 0;
        for &(ax, ay, bx, by) in self.tranches.get(&(((py - self.y0) / self.h) as i64)).into_iter().flatten() {
            let gauche = (bx - ax) * (py - ay) - (px - ax) * (by - ay);
            if ay <= py && py < by {
                w += i32::from(gauche > 0.0);
            } else if by <= py && py < ay {
                w -= i32::from(gauche < 0.0);
            }
        }
        w
    }
}

/// Enroulement d'un point, boucle par boucle, par une grille d'emprises.
struct Enroulement {
    boucles: Vec<(Boite, Tranches)>,
    x0: f64,
    y0: f64,
    lx: f64,
    ly: f64,
    cote: i64,
    cases: HashMap<(i64, i64), Vec<usize>>,
}

impl Enroulement {
    fn new(segs: &[Segment]) -> Self {
        let mut boucles = Vec::new();
        let mut ajoute = |b: &[Segment]| {
            let emprise = b.iter().fold(
                (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
                |e, s| (e.0.min(s.0).min(s.2), e.1.min(s.1).min(s.3), e.2.max(s.0).max(s.2), e.3.max(s.1).max(s.3)),
            );
            boucles.push((emprise, Tranches::new(b)));
        };
        let mut debut = 0;
        for (i, s) in segs.iter().enumerate() {
            if s.2 == segs[debut].0 && s.3 == segs[debut].1 {
                ajoute(&segs[debut..=i]);
                debut = i + 1;
            }
        }
        if debut < segs.len() {
            ajoute(&segs[debut..]);
        }
        let ext = |f: fn(&Boite) -> f64, g: fn(f64, f64) -> f64, i: f64| boucles.iter().map(|b| f(&b.0)).fold(i, g);
        let x0 = ext(|b| b.0, f64::min, f64::INFINITY);
        let y0 = ext(|b| b.1, f64::min, f64::INFINITY);
        let x1 = ext(|b| b.2, f64::max, f64::NEG_INFINITY);
        let y1 = ext(|b| b.3, f64::max, f64::NEG_INFINITY);
        let cote = ((boucles.len() as f64).sqrt() as i64).max(1);
        let mut e = Enroulement {
            x0,
            y0,
            lx: ((x1 - x0) / cote as f64).max(1e-12),
            ly: ((y1 - y0) / cote as f64).max(1e-12),
            cote,
            cases: HashMap::new(),
            boucles: Vec::new(),
        };
        for (n, (b, _)) in boucles.iter().enumerate() {
            for i in e.i(b.0)..=e.i(b.2) {
                for j in e.j(b.1)..=e.j(b.3) {
                    e.cases.entry((i, j)).or_default().push(n);
                }
            }
        }
        e.boucles = boucles;
        e
    }

    fn i(&self, x: f64) -> i64 {
        (((x - self.x0) / self.lx) as i64).clamp(0, self.cote - 1)
    }

    fn j(&self, y: f64) -> i64 {
        (((y - self.y0) / self.ly) as i64).clamp(0, self.cote - 1)
    }

    fn plein(&self, px: f64, py: f64) -> bool {
        let mut w = 0;
        for &n in self.cases.get(&(self.i(px), self.j(py))).into_iter().flatten() {
            let (b, t) = &self.boucles[n];
            if b.0 <= px && px <= b.2 && b.1 <= py && py <= b.3 {
                w += t.enroulement(px, py);
            }
        }
        w != 0
    }
}

/// Les contours ouverts, sans point répété ; moins de trois points :
/// écarté.
fn anneaux(contours: &[Polyligne]) -> Vec<Polyligne> {
    contours
        .iter()
        .filter_map(|c| {
            let mut pts = c.clone();
            if pts.len() > 1 && pts.first() == pts.last() {
                pts.pop();
            }
            let n = pts.len();
            let net: Polyligne = (0..n).filter(|&i| pts[i] != pts[(i + n - 1) % n]).map(|i| pts[i]).collect();
            (net.len() >= 3).then_some(net)
        })
        .collect()
}

fn sommets_partages(anneaux: &[Polyligne]) -> bool {
    let mut vus: HashMap<(u64, u64), usize> = HashMap::new();
    anneaux
        .iter()
        .enumerate()
        .any(|(rang, a)| a.iter().any(|&p| *vus.entry(cle(p)).or_insert(rang) != rang))
}

fn aretes(anneaux: &[Polyligne]) -> Vec<Segment> {
    anneaux
        .iter()
        .flat_map(|a| (0..a.len()).map(move |i| (a[i], a[(i + 1) % a.len()])))
        .map(|(p, q)| (p.0, p.1, q.0, q.1))
        .collect()
}

pub(crate) fn racine(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Chaque point vers le représentant de sa grappe — voir `_grappes`.
fn grappes(points: impl Iterator<Item = Point>, pas: f64) -> HashMap<(u64, u64), Point> {
    let mut uniques: Vec<Point> = points.collect();
    uniques.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    uniques.dedup();
    let mut parent: Vec<usize> = (0..uniques.len()).collect();
    for a in 0..uniques.len() {
        for b in a + 1..uniques.len() {
            if uniques[b].0 - uniques[a].0 > pas {
                break;
            }
            if (uniques[b].1 - uniques[a].1).abs() <= pas {
                let (ra, rb) = (racine(&mut parent, a), racine(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb)] = ra.min(rb);
                }
            }
        }
    }
    (0..uniques.len()).map(|i| (cle(uniques[i]), uniques[racine(&mut parent, i)])).collect()
}

fn echelle(segs: &[Segment]) -> f64 {
    segs.iter().fold(1.0, |m, s| f64::max(m, s.0.abs().max(s.1.abs())))
}

/// Vrai si un contour de `a` croise un contour de `b`, ou le touche
/// ailleurs qu'en un sommet commun.
pub fn se_touchent(a: &[Polyligne], b: &[Polyligne]) -> bool {
    let (Some(ba), Some(bb)) = (bornes(a), bornes(b)) else {
        return false;
    };
    let (x0, y0) = (ba.0.max(bb.0), ba.1.max(bb.1));
    let (x1, y1) = (ba.2.min(bb.2), ba.3.min(bb.3));
    if x0 > x1 || y0 > y1 {
        return false;
    }
    let dedans = |s: &Segment| {
        !(s.0.max(s.2) < x0 || s.0.min(s.2) > x1 || s.1.max(s.3) < y0 || s.1.min(s.3) > y1)
    };
    let mut segs: Vec<Segment> = aretes(&anneaux(a)).into_iter().filter(dedans).collect();
    let na = segs.len();
    segs.extend(aretes(&anneaux(b)).into_iter().filter(dedans));
    if na == 0 || segs.len() == na {
        return false;
    }
    let tol = 1e-9 * echelle(&segs);
    !coupes(&segs, tol).is_empty()
}

/// Contours équivalents en pair-impair au remplissage **non nul**. Des
/// contours qui ne se croisent pas reviennent tels quels.
pub fn contours_non_nuls(contours: Vec<Polyligne>) -> Vec<Polyligne> {
    non_nuls(&contours).unwrap_or(contours)
}

/// Les contours refaits, ou `None` s'ils conviennent tels quels.
pub fn non_nuls(contours: &[Polyligne]) -> Option<Vec<Polyligne>> {
    let an = anneaux(contours);
    if an.is_empty() {
        return None;
    }
    let segs = aretes(&an);
    let ech = echelle(&segs);
    let tol = 1e-9 * ech;
    let mut coup = coupes(&segs, tol);
    if coup.is_empty() && !sommets_partages(&an) {
        return None;
    }
    let mut morceaux: Vec<(Point, Point)> = Vec::new();
    for (k, &(ax, ay, bx, by)) in segs.iter().enumerate() {
        let mut jalons = coup.remove(&k).unwrap_or_default();
        jalons.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut avant = (ax, ay);
        for p in jalons.into_iter().map(|j| j.1).chain([(bx, by)]) {
            if p != avant {
                morceaux.push((avant, p));
            }
            avant = p;
        }
    }
    let enr = Enroulement::new(&segs);
    let (delta, pas) = (1e-8 * ech, 1e-7 * ech);
    let mut gardes = Vec::new();
    for (p0, p1) in morceaux {
        let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
        let n = hypot(dx, dy);
        if n <= tol {
            continue;
        }
        let (mx, my) = ((p0.0 + p1.0) / 2.0, (p0.1 + p1.1) / 2.0);
        let (nx, ny) = (-dy / n * delta, dx / n * delta);
        let gauche = enr.plein(mx + nx, my + ny);
        let droite = enr.plein(mx - nx, my - ny);
        if gauche != droite {
            gardes.push(if droite { (p0, p1) } else { (p1, p0) });
        }
    }
    let rep = grappes(gardes.iter().flat_map(|g| [g.0, g.1]), pas);
    let mut vus = HashSet::new();
    let mut bords: Vec<(Point, Point)> = Vec::new();
    for (p0, p1) in gardes {
        let (a, b) = (rep[&cle(p0)], rep[&cle(p1)]);
        if a != b && vus.insert((cle(a), cle(b))) {
            bords.push((a, b));
        }
    }
    let mut depart: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    for (i, b) in bords.iter().enumerate() {
        depart.entry(cle(b.0)).or_default().push(i);
    }
    let mut pris = vec![false; bords.len()];
    let mut sortie = Vec::new();
    for i0 in 0..bords.len() {
        if pris[i0] {
            continue;
        }
        let origine = bords[i0].0;
        let mut anneau = vec![origine];
        let mut i = i0;
        loop {
            pris[i] = true;
            anneau.push(bords[i].1);
            if bords[i].1 == origine {
                break;
            }
            // chaîne rompue : l'original
            i = depart.get(&cle(bords[i].1))?.iter().copied().find(|&j| !pris[j])?;
        }
        if anneau.len() >= 4 {
            sortie.push(anneau);
        }
    }
    Some(sortie)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carre(x: f64, y: f64, c: f64) -> Polyligne {
        // sens horaire : la matière à droite, comme en TrueType
        vec![(x, y), (x, y + c), (x + c, y + c), (x + c, y), (x, y)]
    }

    #[test]
    fn carres_separes_intacts() {
        let c = vec![carre(0.0, 0.0, 1.0), carre(5.0, 0.0, 1.0)];
        assert_eq!(contours_non_nuls(c.clone()), c);
    }

    #[test]
    fn carres_croises_fondus() {
        let f = contours_non_nuls(vec![carre(0.0, 0.0, 2.0), carre(1.0, 1.0, 2.0)]);
        assert_eq!(f.len(), 1);
        let aire: f64 = f[0].windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum::<f64>() / 2.0;
        assert!((aire.abs() - 7.0).abs() < 1e-9);
    }

    #[test]
    fn courbe_illisible_reduite_a_sa_corde() {
        assert_eq!(cubique((0.0, 0.0), (f64::NAN, 0.0), (1.0, 1.0), (2.0, 0.0), 0.02).len(), 1);
    }
}
