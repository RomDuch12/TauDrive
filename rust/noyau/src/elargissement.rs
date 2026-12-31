//! Retirer des passages d'élargissement ce qui roule sur un passage déjà
//! retenu. Portage de `toolpath.normalise`, **au bit près**.
//!
//! La règle est celle du Python : un passage retenu est échantillonné au
//! tiers du pas, et un point est occupé s'il passe à moins de neuf dixièmes
//! de pas d'un échantillon. Tout le reste — cases, marges, tronçons — ne
//! sert qu'à éviter des épreuves dont la réponse est connue.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::decalage::longueur;
use crate::geom::{hypot, Point, Polyligne};

const RECOUVREMENT: f64 = 0.9;
const ECHANTILLONS_MAX: u64 = 4_000_000;
/// Points d'un tronçon, quand un long segment se parcourt.
const TRONCON: u64 = 48;
/// Au-delà, un seul segment demanderait trop de points : au Python.
const POINTS_MAX: f64 = 2e9;

/// Mélange de deux entiers : les clés sont des cases, rien d'hostile.
#[derive(Default)]
struct Melange(u64);

impl Hasher for Melange {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
    fn write(&mut self, octets: &[u8]) {
        octets.iter().for_each(|&o| self.write_i64(i64::from(o)));
    }
    fn write_i64(&mut self, v: i64) {
        self.0 = (self.0.rotate_left(26) ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

type Case = (i64, i64);

/// Un segment retenu et le nombre d'échantillons qu'il porte ; `n` nul pour
/// un point seul.
#[derive(Clone, Copy)]
struct Range {
    a: Point,
    b: Point,
    n: u64,
    longueur: f64,
}

/// Carré de la distance d'un point à un segment.
fn au_segment(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let carre = dx * dx + dy * dy;
    let t = if carre <= 1e-18 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / carre).clamp(0.0, 1.0) };
    let (ex, ey) = (p.0 - (a.0 + dx * t), p.1 - (a.1 + dy * t));
    ex * ex + ey * ey
}

/// Le segment [a, b] passe-t-il à moins de `marge` du rangé ? Peut dire oui
/// à tort, au milliardième près : les échantillons seront éprouvés.
fn approche(a: Point, b: Point, r: &Range, marge: f64) -> bool {
    let limite = marge * marge * (1.0 + 2e-9);
    // les boîtes d'abord
    let ecart = |a: f64, b: f64, c: f64, d: f64| (c.min(d) - a.max(b)).max(a.min(b) - c.max(d));
    if ecart(a.0, b.0, r.a.0, r.b.0) > marge * (1.0 + 1e-9) || ecart(a.1, b.1, r.a.1, r.b.1) > marge * (1.0 + 1e-9) {
        return false;
    }
    if au_segment(r.a, a, b) < limite {
        return true;
    }
    if r.n == 0 {
        return false;
    }
    if au_segment(r.b, a, b) < limite || au_segment(a, r.a, r.b) < limite || au_segment(b, r.a, r.b) < limite {
        return true;
    }
    // se croisent-ils ?
    let cote = |o: Point, d: Point, p: Point| (d.0 - o.0) * (p.1 - o.1) - (d.1 - o.1) * (p.0 - o.0);
    cote(a, b, r.a) * cote(a, b, r.b) < 0.0 && cote(r.a, r.b, a) * cote(r.a, r.b, b) < 0.0
}

struct Treillis {
    seuil: f64,
    pas: f64,
    cote: f64,
    ranges: Vec<Range>,
    cases: HashMap<Case, Vec<u32>, BuildHasherDefault<Melange>>,
    /// Les rangés d'avant ce rang sont dans les cases ; les autres y vont à
    /// la recherche suivante.
    places: usize,
    boite: (f64, f64, f64, f64),
    compte: u64,
    /// Dernière recherche qui a vu chaque rangé.
    vus: Vec<u32>,
    recherche: u32,
}

/// Les cases que touche [a, b] élargi de `marge`. Une case peut revenir.
fn cases(a: Point, b: Point, marge: f64, c: f64, mut f: impl FnMut(Case)) {
    let case = |v: f64| (v / c).floor() as i64;
    let mut pave = |a: Point, b: Point| {
        let (j0, j1) = (case(a.1.min(b.1) - marge), case(a.1.max(b.1) + marge));
        for i in case(a.0.min(b.0) - marge)..=case(a.0.max(b.0) + marge) {
            (j0..=j1).for_each(|j| f((i, j)));
        }
    };
    let etendue = |a: f64, b: f64| case(a.max(b) + marge) - case(a.min(b) - marge);
    let (ex, ey) = (etendue(a.0, b.0), etendue(a.1, b.1));
    if ex.min(ey) <= 2 {
        return pave(a, b);
    }
    let n = ex.max(ey);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let mut avant = a;
    for k in 1..=n {
        let t = k as f64;
        let ici = if k == n { b } else { (a.0 + dx * t / n as f64, a.1 + dy * t / n as f64) };
        pave(avant, ici);
        avant = ici;
    }
}

/// Le morceau de [a, b] dans la boîte — Liang et Barsky.
fn rogne(a: Point, b: Point, boite: (f64, f64, f64, f64)) -> Option<(Point, Point)> {
    let (mut t0, mut t1) = (0.0, 1.0);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    for (p, q) in [(-dx, a.0 - boite.0), (dx, boite.2 - a.0), (-dy, a.1 - boite.1), (dy, boite.3 - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            t0 = f64::max(t0, t);
        } else {
            t1 = f64::min(t1, t);
        }
        if t0 > t1 {
            return None;
        }
    }
    Some(((a.0 + dx * t0, a.1 + dy * t0), (a.0 + dx * t1, a.1 + dy * t1)))
}

impl Treillis {
    fn new(espacement: f64) -> Self {
        Treillis {
            seuil: espacement * RECOUVREMENT,
            pas: espacement / 3.0,
            cote: 2.0 * espacement,
            ranges: Vec::new(),
            cases: HashMap::default(),
            places: 0,
            boite: (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            compte: 0,
            vus: Vec::new(),
            recherche: 0,
        }
    }

    /// Combien de points l'échantillonnage pose sur un segment.
    fn nombre(&self, longueur: f64) -> Option<u64> {
        let n = longueur / self.pas;
        (n < POINTS_MAX).then(|| (n as u64).max(1))
    }

    fn range(&mut self, a: Point, b: Point, n: u64, longueur: f64) {
        self.ranges.push(Range { a, b, n, longueur });
        let d = &mut self.boite;
        *d = (d.0.min(a.0).min(b.0), d.1.min(a.1).min(b.1), d.2.max(a.0).max(b.0), d.3.max(a.1).max(b.1));
        self.compte += n.max(1);
    }

    fn occupe_par(&mut self, p: &[Point]) -> Option<()> {
        if p.len() > 1 {
            for w in p.windows(2) {
                let l = hypot(w[1].0 - w[0].0, w[1].1 - w[0].1);
                let n = self.nombre(l)?;
                self.range(w[0], w[1], n, l);
            }
        }
        // le dernier sommet, ou le seul
        if let Some(&fin) = p.last() {
            self.range(fin, fin, 0, 0.0);
        }
        Some(())
    }

    fn plein(&self) -> bool {
        self.compte > ECHANTILLONS_MAX
    }

    /// Le seuil, plus de quoi couvrir l'arrondi des échantillons.
    fn marge(&self, a: Point, b: Point) -> f64 {
        self.seuil + 1e-9 * (1e3 + a.0.abs() + a.1.abs() + b.0.abs() + b.1.abs())
    }

    /// Les rangés qui passent à portée du segment [a, b].
    fn proches(&mut self, a: Point, b: Point, out: &mut Vec<u32>) {
        out.clear();
        if self.ranges.is_empty() {
            return;
        }
        let marge = self.marge(a, b);
        let d = self.boite;
        let large = (d.0 - 2.0 * marge, d.1 - 2.0 * marge, d.2 + 2.0 * marge, d.3 + 2.0 * marge);
        let Some((ra, rb)) = rogne(a, b, large) else { return };
        for i in self.places..self.ranges.len() {
            let r = self.ranges[i];
            cases(r.a, r.b, 0.0, self.cote, |c| {
                let case = self.cases.entry(c).or_default();
                if case.last() != Some(&(i as u32)) {
                    case.push(i as u32);
                }
            });
        }
        self.places = self.ranges.len();
        self.vus.resize(self.places, 0);
        self.recherche += 1;
        let (vus, recherche, ranges) = (&mut self.vus, self.recherche, &self.ranges);
        cases(ra, rb, marge, self.cote, |c| {
            for &i in self.cases.get(&c).into_iter().flatten() {
                let vu = &mut vus[i as usize];
                if *vu != recherche {
                    *vu = recherche;
                    if approche(a, b, &ranges[i as usize], marge) {
                        out.push(i);
                    }
                }
            }
        });
    }

    /// Un échantillon de `proches` est-il à moins du seuil ? Le rangé touché
    /// passe en tête : le point suivant le touche presque toujours.
    fn occupe(&self, x: f64, y: f64, proches: &mut [u32], loin: f64) -> bool {
        let seuil = self.seuil * self.seuil;
        for i in 0..proches.len() {
            let r = &self.ranges[proches[i] as usize];
            let (x1, y1) = r.a;
            let touche = if r.n == 0 {
                (x1 - x) * (x1 - x) + (y1 - y) * (y1 - y) < seuil
            } else {
                let (dx, dy) = (r.b.0 - x1, r.b.1 - y1);
                if ((x - x1) * dy - (y - y1) * dx).abs() > loin * r.longueur {
                    continue;
                }
                let (premier, dernier) = if r.n == 1 {
                    (0, 0)
                } else {
                    let abscisse = ((x - x1) * dx + (y - y1) * dy) / r.longueur;
                    let rang = r.longueur / r.n as f64;
                    (
                        (((abscisse - self.seuil) / rang) as i64 - 1).max(0),
                        (((abscisse + self.seuil) / rang) as i64 + 1).min(r.n as i64 - 1),
                    )
                };
                (premier..=dernier).any(|k| {
                    let t = k as f64 / r.n as f64;
                    let (ex, ey) = ((x1 + dx * t) - x, (y1 + dy * t) - y);
                    ex * ex + ey * ey < seuil
                })
            };
            if touche {
                proches.swap(0, i);
                return true;
            }
        }
        false
    }

    /// Un des rangés porte-t-il un échantillon à portée de **chaque** point
    /// de [a, b] ? Au moindre doute, non.
    fn couvre(&self, a: Point, b: Point, proches: &[u32]) -> bool {
        let tol = self.marge(a, b) - self.seuil;
        let portee = self.seuil - tol;
        proches.iter().any(|&i| {
            let r = &self.ranges[i as usize];
            if r.n < 2 {
                return false;
            }
            let (dx, dy) = (r.b.0 - r.a.0, r.b.1 - r.a.1);
            let h = r.longueur / r.n as f64;
            let reste = portee * portee - h * h / 4.0;
            let dernier = (r.n - 1) as f64 * h - tol;
            reste > 0.0
                && [a, b].iter().all(|p| {
                    let (ex, ey) = (p.0 - r.a.0, p.1 - r.a.1);
                    let abscisse = (ex * dx + ey * dy) / r.longueur;
                    let d = (ex * dy - ey * dx) / r.longueur;
                    tol <= abscisse && abscisse <= dernier && d * d < reste
                })
        })
    }

    /// Ne garde d'une polyligne que ce qui ne roule pas sur un passage.
    fn taille(&mut self, p: &[Point], tampons: &mut (Vec<u32>, Vec<u32>)) -> Option<Vec<Polyligne>> {
        let (proches, locaux) = tampons;
        let mut morceaux: Vec<Polyligne> = Vec::new();
        let mut courant: Polyligne = Vec::new();
        // un point occupé clôt le morceau en cours
        let clot = |courant: &mut Polyligne, morceaux: &mut Vec<Polyligne>, q: Point| {
            if courant.is_empty() {
                return;
            }
            if courant.len() > 1 || courant[0] != q {
                courant.push(q);
            }
            let fini = std::mem::take(courant);
            if fini.len() > 1 {
                morceaux.push(fini);
            }
        };
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let ici = |t: f64| (a.0 + dx * t, a.1 + dy * t);
            let n = self.nombre(hypot(dx, dy))?;
            self.proches(a, b, proches);
            if proches.is_empty() {
                if courant.is_empty() {
                    courant.push(ici(0.0));
                }
                courant.push(ici(1.0));
                continue;
            }
            let loin = self.marge(a, b);
            let mut debut = 0;
            while debut <= n {
                let fin = (debut + TRONCON).min(n + 1);
                let (qa, qb) = (ici(debut as f64 / n as f64), ici((fin - 1) as f64 / n as f64));
                let entier = fin - debut == n + 1;
                locaux.clear();
                let marge = self.marge(qa, qb);
                locaux.extend(
                    proches.iter().filter(|&&i| entier || approche(qa, qb, &self.ranges[i as usize], marge)),
                );
                if self.couvre(qa, qb, locaux) {
                    clot(&mut courant, &mut morceaux, qa);
                    debut = fin;
                    continue;
                }
                for k in debut..fin {
                    let q = ici(k as f64 / n as f64);
                    if !locaux.is_empty() && self.occupe(q.0, q.1, locaux, loin) {
                        clot(&mut courant, &mut morceaux, q);
                    } else if courant.is_empty() || k == n {
                        courant.push(q);
                    }
                }
                debut = fin;
            }
        }
        if courant.len() > 1 {
            morceaux.push(courant);
        }
        morceaux.retain(|m| longueur(m) > self.pas);
        Some(morceaux)
    }
}

/// Ce qui reste d'un calcul : fait, rien à retirer, ou au Python.
pub enum Issue {
    Fait(Vec<Polyligne>),
    Inchange,
    Refus,
}

/// Les passages `ajoutes`, sans ce qui recouvre `base` ou eux-mêmes.
pub fn normalise(base: &[Polyligne], ajoutes: &[Polyligne], espacement: f64) -> Issue {
    let mut t = Treillis::new(espacement);
    for p in base {
        if t.occupe_par(p).is_none() {
            return Issue::Refus;
        }
        if t.plein() {
            return Issue::Inchange;
        }
    }
    let mut gardes = Vec::new();
    let mut tampons = Default::default();
    for p in ajoutes {
        if t.plein() {
            gardes.push(p.clone());
            continue;
        }
        let Some(morceaux) = t.taille(p, &mut tampons) else { return Issue::Refus };
        for m in morceaux {
            if t.occupe_par(&m).is_none() {
                return Issue::Refus;
            }
            gardes.push(m);
        }
    }
    Issue::Fait(gardes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fait(i: Issue) -> Vec<Polyligne> {
        match i {
            Issue::Fait(v) => v,
            _ => panic!("pas de résultat"),
        }
    }

    #[test]
    fn un_passage_loin_reste_entier() {
        let base = [vec![(0.0, 0.0), (10.0, 0.0)]];
        let p = vec![(0.0, 0.5), (10.0, 0.5)];
        assert_eq!(fait(normalise(&base, std::slice::from_ref(&p), 0.1)), [p]);
    }

    #[test]
    fn un_passage_superpose_disparait() {
        let base = [vec![(0.0, 0.0), (10.0, 0.0)]];
        assert!(fait(normalise(&base, &[vec![(1.0, 0.01), (9.0, 0.01)]], 0.1)).is_empty());
    }

    #[test]
    fn un_croisement_coupe_en_deux() {
        let base = [vec![(5.0, -5.0), (5.0, 5.0)]];
        let r = fait(normalise(&base, &[vec![(0.0, 0.0), (10.0, 0.0)]], 0.1));
        assert_eq!(r.len(), 2);
    }
}
