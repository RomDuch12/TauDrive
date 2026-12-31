//! Hachurage : segments parallèles, ou rangées enchaînées d'un seul trait.
//! Portage de `geometry.hatch`, `hatch_linked` et `chain_open`.
//!
//! Les résultats sont ceux du Python **au bit près** : mêmes opérations,
//! dans le même ordre. Les sinus et cosinus viennent de l'appelant — deux
//! bibliothèques mathématiques n'arrondissent pas toujours pareil.

use crate::geom::{bornes, hypot, Point, Polyligne};
use std::collections::HashMap;

/// Cosinus et sinus d'un angle ; `None` pour un angle nul.
pub type Angle = Option<(f64, f64)>;
type Intervalle = (f64, f64);

/// Au-delà, le rangement par tranches ne tiendrait plus en mémoire.
const RANGEMENTS_MAX: u64 = 200_000_000;

#[inline]
fn tourne(p: Point, a: Angle) -> Point {
    match a {
        // `+ 0.0` : le Python ajoute le centre, qui est nul ; -0 devient 0
        Some((ca, sa)) => (p.0 * ca - p.1 * sa + 0.0, p.0 * sa + p.1 * ca + 0.0),
        None => p,
    }
}

/// Les arêtes de contours, rangées par tranche horizontale.
struct Tranches {
    hauteur: f64,
    premiere: i64,
    aretes: Vec<(f64, f64, f64, f64)>,
    /// `rangs[debuts[k]..debuts[k + 1]]` : les arêtes de la tranche k.
    debuts: Vec<u32>,
    rangs: Vec<u32>,
}

impl Tranches {
    fn new(contours: &[Polyligne], hauteur: f64) -> Option<Self> {
        let mut aretes = Vec::new();
        for c in contours {
            let mut ajoute = |a: Point, b: Point| {
                if a.1 != b.1 {
                    aretes.push((a.0, a.1, b.0, b.1));
                }
            };
            c.windows(2).for_each(|w| ajoute(w[0], w[1]));
            if let (Some(&d), Some(&f)) = (c.first(), c.last()) {
                if d != f {
                    ajoute(f, d);
                }
            }
        }
        let tranche = |y: f64| (y / hauteur).floor() as i64;
        let portee = |s: &(f64, f64, f64, f64)| (tranche(s.1.min(s.3)), tranche(s.1.max(s.3)));
        let premiere = aretes.iter().map(|s| portee(s).0).min().unwrap_or(0);
        let derniere = aretes.iter().map(|s| portee(s).1).max().unwrap_or(0);
        let total = aretes.iter().try_fold(0u64, |n, s| {
            let (k0, k1) = portee(s);
            n.checked_add(k1.abs_diff(k0) + 1).filter(|&n| n <= RANGEMENTS_MAX)
        })?;
        let nombre = derniere.abs_diff(premiere).checked_add(1).filter(|&n| n <= RANGEMENTS_MAX)? as usize;
        let mut debuts = vec![0u32; nombre + 1];
        for s in &aretes {
            let (k0, k1) = portee(s);
            for k in k0..=k1 {
                debuts[(k - premiere) as usize + 1] += 1;
            }
        }
        for k in 0..nombre {
            debuts[k + 1] += debuts[k];
        }
        let mut place = debuts.clone();
        let mut rangs = vec![0u32; total as usize];
        for (i, s) in aretes.iter().enumerate() {
            let (k0, k1) = portee(s);
            for k in k0..=k1 {
                let p = &mut place[(k - premiere) as usize];
                rangs[*p as usize] = i as u32;
                *p += 1;
            }
        }
        Some(Tranches { hauteur, premiere, aretes, debuts, rangs })
    }

    /// Les intervalles intérieurs d'une horizontale, règle pair-impair.
    /// Borne basse inclusive, haute exclusive : un sommet partagé n'est
    /// compté qu'une fois.
    fn intervalles(&self, y: f64, xs: &mut Vec<f64>) -> Vec<Intervalle> {
        xs.clear();
        let k = (y / self.hauteur).floor() as i64 - self.premiere;
        if k < 0 || k as usize + 1 >= self.debuts.len() {
            return Vec::new();
        }
        let k = k as usize;
        for &i in &self.rangs[self.debuts[k] as usize..self.debuts[k + 1] as usize] {
            let (ax, ay, bx, by) = self.aretes[i as usize];
            let (bas, haut) = if ay < by { (ay, by) } else { (by, ay) };
            if bas <= y && y < haut {
                xs.push(ax + (y - ay) * (bx - ax) / (by - ay));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        xs.chunks_exact(2).filter(|p| p[1] - p[0] > 1e-9).map(|p| (p[0], p[1])).collect()
    }
}

/// Les hauteurs des rangées, de bas en haut.
fn hauteurs(contours: &[Polyligne], pas: f64) -> Option<impl Iterator<Item = (u64, f64)>> {
    let (_, y1, _, y2) = bornes(contours)?;
    let n = ((y2 - y1) / pas) as u64 + 1;
    Some((0..=n).map(move |i| (i, y1 + i as f64 * pas)).take_while(move |&(_, y)| y <= y2))
}

/// Remplit de segments parallèles, en zigzag. `None` : trop grand.
pub fn hachures(contours: &[Polyligne], pas: f64, aller: Angle, retour: Angle) -> Option<Vec<[Point; 2]>> {
    let travail: Vec<Polyligne> = contours.iter().map(|c| c.iter().map(|&p| tourne(p, aller)).collect()).collect();
    let Some(rangees) = hauteurs(&travail, pas) else {
        return Some(Vec::new());
    };
    let tranches = Tranches::new(&travail, pas)?;
    let (mut sortie, mut xs) = (Vec::new(), Vec::new());
    for (i, y) in rangees {
        let ivs = tranches.intervalles(y, &mut xs);
        if i % 2 == 1 {
            sortie.extend(ivs.iter().rev().map(|&(a, b)| [tourne((b, y), retour), tourne((a, y), retour)]));
        } else {
            sortie.extend(ivs.iter().map(|&(a, b)| [tourne((a, y), retour), tourne((b, y), retour)]));
        }
    }
    Some(sortie)
}

/// `round(y, 9)` du Python, qui arrondit la valeur décimale exacte.
fn arrondi9(y: f64) -> u64 {
    let v: f64 = format!("{y:.9}").parse().unwrap_or(y);
    (v + 0.0).to_bits()
}

/// Vrai si `x` est dans l'un des intervalles, triés.
fn dans(ivs: &[Intervalle], x: f64) -> bool {
    let i = ivs.partition_point(|iv| iv.0 <= x);
    i > 0 && ivs[i - 1].0 <= x && x <= ivs[i - 1].1
}

struct Zone<'a> {
    tranches: &'a Tranches,
    memoire: HashMap<u64, Vec<Intervalle>>,
    xs: Vec<f64>,
    /// Sommets du bord, `(y, x)` par hauteur : là où un lien peut rogner
    /// un coin.
    sommets: Vec<(f64, f64)>,
    pas: f64,
}

impl Zone<'_> {
    fn dedans(&mut self, x: f64, y: f64) -> bool {
        let (t, xs) = (self.tranches, &mut self.xs);
        dans(self.memoire.entry(arrondi9(y)).or_insert_with(|| t.intervalles(y, xs)), x)
    }

    /// Le lien de `(x0, y0)` à `(x1, y1)`, rentré de `rentre`, reste-t-il
    /// dans la zone ? Éprouvé en trois points, puis de part et d'autre de
    /// chaque sommet voisin.
    fn lien_valide(&mut self, (x0, y0): Point, (x1, y1): Point, rentre: f64) -> bool {
        for t in [0.25, 0.5, 0.75] {
            if !self.dedans(x0 + t * (x1 - x0) + rentre, y0 + t * (y1 - y0)) {
                return false;
            }
        }
        let eps = (y1 - y0) * 1e-4;
        let (xa, xb) = (x0.min(x1) - self.pas, x0.max(x1) + self.pas);
        let debut = self.sommets.partition_point(|s| s.0 <= y0);
        let fin = self.sommets.partition_point(|s| s.0 < y1);
        for i in debut..fin.max(debut) {
            let (yv, xv) = self.sommets[i];
            if !(xa <= xv && xv <= xb) {
                continue;
            }
            for yt in [yv - eps, yv + eps] {
                if !(y0 < yt && yt < y1) {
                    continue;
                }
                let t = (yt - y0) / (y1 - y0);
                if !self.dedans(x0 + t * (x1 - x0) + rentre, yt) {
                    return false;
                }
            }
        }
        true
    }
}

/// Comme `hachures`, mais les rangées d'une même île sont gravées d'un
/// seul trait. `None` : trop grand.
pub fn hachures_liees(contours: &[Polyligne], pas: f64, aller: Angle, retour: Angle) -> Option<Vec<Polyligne>> {
    let travail: Vec<Polyligne> = contours.iter().map(|c| c.iter().map(|&p| tourne(p, aller)).collect()).collect();
    let Some(rangees) = hauteurs(&travail, pas) else {
        return Some(Vec::new());
    };
    let tranches = Tranches::new(&travail, pas)?;
    let mut sommets: Vec<(f64, f64)> = travail.iter().flatten().map(|p| (p.1, p.0)).collect();
    sommets.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut zone = Zone { tranches: &tranches, memoire: HashMap::new(), xs: Vec::new(), sommets, pas };
    let rentre = 1e-4f64.min(pas * 0.1);
    let lien_max = 6.0 * pas;

    struct Ouverte {
        chaine: usize,
        iv: Intervalle,
        /// La chaîne s'achève à droite de l'intervalle.
        a_droite: bool,
    }
    let mut chaines: Vec<Polyligne> = Vec::new();
    let mut ouvertes: Vec<Ouverte> = Vec::new();
    let mut avant: Option<f64> = None;
    let (mut rang, mut xs) = (0usize, Vec::new());
    for (_, y) in rangees {
        let ivs = tranches.intervalles(y, &mut xs);
        if ivs.is_empty() {
            continue;
        }
        let y_prec = avant.unwrap_or(y);
        if y - y_prec > 1.5 * pas {
            ouvertes.clear(); // trou entre deux rangées
        }
        // une fourche arrête les chaînes : seul un recouvrement unique des
        // deux côtés se prolonge
        let mut suivant = vec![(0usize, 0usize); ouvertes.len()];
        let mut precedents = vec![0usize; ivs.len()];
        for (o, s) in ouvertes.iter().zip(&mut suivant) {
            for (j, iv) in ivs.iter().enumerate() {
                if o.iv.0 <= iv.1 && iv.0 <= o.iv.1 {
                    *s = (s.0 + 1, j);
                    precedents[j] += 1;
                }
            }
        }
        let mut nouvelles = Vec::with_capacity(ivs.len());
        let mut prises = vec![false; ivs.len()];
        for (o, (nombre, j)) in ouvertes.iter().zip(suivant) {
            if nombre != 1 || precedents[j] != 1 {
                continue;
            }
            let ((a, b), (c, d)) = (o.iv, ivs[j]);
            let (x0, x1, fin, sens) = if o.a_droite { (b, d, c, -1.0) } else { (a, c, d, 1.0) };
            if (x1 - x0).abs() > lien_max || !zone.lien_valide((x0, y_prec), (x1, y), sens * rentre) {
                continue;
            }
            chaines[o.chaine].extend([(x1, y), (fin, y)]);
            nouvelles.push(Ouverte { chaine: o.chaine, iv: (c, d), a_droite: !o.a_droite });
            prises[j] = true;
        }
        for (j, &(c, d)) in ivs.iter().enumerate() {
            if prises[j] {
                continue;
            }
            let a_droite = rang % 2 == 0;
            nouvelles.push(Ouverte { chaine: chaines.len(), iv: (c, d), a_droite });
            chaines.push(if a_droite { vec![(c, y), (d, y)] } else { vec![(d, y), (c, y)] });
        }
        ouvertes = nouvelles;
        avant = Some(y);
        rang += 1;
    }
    for p in chaines.iter_mut().flatten() {
        *p = tourne(*p, retour);
    }
    Some(chaines)
}

/// Joint bout à bout les polylignes ouvertes qui se touchent, à `tol` près.
/// Aucune polyligne vide n'est admise.
pub fn chaine_ouvertes(polys: &[Polyligne], tol: f64) -> Vec<Polyligne> {
    let bouts = |i: usize| (polys[i][0], polys[i][polys[i].len() - 1]);
    let ouvertes: Vec<usize> = (0..polys.len())
        .filter(|&i| {
            let (a, b) = bouts(i);
            polys[i].len() > 1 && !(hypot(a.0 - b.0, a.1 - b.1) <= tol)
        })
        .collect();
    if ouvertes.len() < 2 {
        return polys.to_vec();
    }
    let case = |p: Point| ((p.0 / tol).floor() as i64, (p.1 / tol).floor() as i64);
    let mut grille: HashMap<(i64, i64), Vec<(usize, bool)>> = HashMap::new();
    for &i in &ouvertes {
        let (a, b) = bouts(i);
        grille.entry(case(a)).or_default().push((i, false));
        grille.entry(case(b)).or_default().push((i, true));
    }
    let mut pris = vec![false; polys.len()];
    let voisin = |pt: Point, pris: &[bool]| {
        let (cx, cy) = case(pt);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(v) = cx.checked_add(dx).zip(cy.checked_add(dy)).and_then(|c| grille.get(&c)) else {
                    continue;
                };
                for &(i, fin) in v {
                    let q = if fin { bouts(i).1 } else { bouts(i).0 };
                    if !pris[i] && hypot(q.0 - pt.0, q.1 - pt.1) <= tol {
                        return Some((i, fin));
                    }
                }
            }
        }
        None
    };
    let mut chaine_de: HashMap<usize, Polyligne> = HashMap::new();
    for &i in &ouvertes {
        if pris[i] {
            continue;
        }
        pris[i] = true;
        let mut chaine = polys[i].clone();
        while let Some((j, fin)) = voisin(chaine[chaine.len() - 1], &pris) {
            pris[j] = true;
            if fin {
                chaine.extend(polys[j].iter().rev().skip(1));
            } else {
                chaine.extend(&polys[j][1..]);
            }
        }
        // vers l'arrière : la chaîne se construit à l'envers
        chaine.reverse();
        while let Some((j, fin)) = voisin(chaine[chaine.len() - 1], &pris) {
            pris[j] = true;
            if fin {
                chaine.extend(polys[j].iter().rev().skip(1));
            } else {
                chaine.extend(&polys[j][1..]);
            }
        }
        chaine.reverse();
        chaine_de.insert(i, chaine);
    }
    (0..polys.len())
        .filter_map(|i| chaine_de.remove(&i).or_else(|| (!pris[i]).then(|| polys[i].clone())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carre(c: f64) -> Polyligne {
        vec![(0.0, 0.0), (c, 0.0), (c, c), (0.0, c), (0.0, 0.0)]
    }

    #[test]
    fn zigzag() {
        let h = hachures(&[carre(2.0)], 1.0, None, None).unwrap();
        assert_eq!(h, vec![[(0.0, 0.0), (2.0, 0.0)], [(2.0, 1.0), (0.0, 1.0)]]);
    }

    #[test]
    fn une_ile_un_trait() {
        let h = hachures_liees(&[carre(2.0)], 0.5, None, None).unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].len(), 8);
    }

    #[test]
    fn pas_demesure_refuse() {
        assert!(hachures(&[carre(1e6)], 1e-6, None, None).is_none());
    }

    #[test]
    fn fragments_joints() {
        let f = [vec![(0.0, 0.0), (1.0, 0.0)], vec![(2.0, 0.0), (1.0, 0.0)], vec![(0.0, 0.0), (0.0, 1.0)]];
        assert_eq!(chaine_ouvertes(&f, 1e-3), vec![vec![(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (2.0, 0.0)]]);
    }
}
