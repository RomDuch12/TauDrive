//! L'ordre de gravure : plus proche voisin, puis 2-opt borné en
//! évaluations. Portage d'`ordering.ordre_optimal`, égalités comprises :
//! le même document sort dans le même ordre par les deux moteurs.

use std::collections::HashMap;

use crate::geom::{hypot, Boite, Point};

/// Portées successives du 2-opt : courtes d'abord, puis sans limite.
const FENETRES: [Option<usize>; 2] = [Some(32), None];
/// Au-delà, une case de la grille passe dans un arbre.
const CASE_LOURDE: usize = 64;
const FEUILLE: usize = 32;
/// Ce que la racine rapide peut perdre sur `hypot`, largement.
const RABAIS: f64 = 1.0 - 1e-12;

/// Un tracé vu de l'ordonnancement : ses deux bouts.
#[derive(Clone, Copy)]
pub struct Trace {
    pub debut: Point,
    pub fin: Point,
    /// Fermé, il ne se parcourt que dans son sens.
    pub ferme: bool,
}

fn vite(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

/// La distance si elle ne dépasse pas `max`.
fn distance(a: Point, b: Point, max: f64) -> Option<f64> {
    let (x, y) = (a.0 - b.0, a.1 - b.1);
    if vite(x, y) * RABAIS > max {
        return None;
    }
    let d = hypot(x, y);
    (d <= max).then_some(d)
}

// --- l'arbre d'une case trop chargée ----------------------------------------

struct Noeud {
    boite: Boite,
    parent: Option<usize>,
    /// Le fils gauche suit le nœud ; `None` pour une feuille.
    droite: Option<usize>,
    /// Points encore vivants dessous.
    compte: usize,
    /// Les points d'une feuille.
    points: Vec<usize>,
}

/// Les extrémités confondues ne font qu'un point, qui garde ses rangs dans
/// l'ordre : à distance égale, c'est le plus petit rang qui l'emporte.
struct Arbre {
    ou: Vec<Point>,
    rangs: Vec<Vec<usize>>,
    feuille_de: Vec<usize>,
    point_de: HashMap<usize, usize>,
    noeuds: Vec<Noeud>,
}

impl Arbre {
    fn new(entrees: &[Entree], ks: &[usize]) -> Self {
        let mut vus: HashMap<(u64, u64), usize> = HashMap::new();
        let mut a =
            Arbre { ou: vec![], rangs: vec![], feuille_de: vec![], point_de: HashMap::new(), noeuds: vec![] };
        for &k in ks {
            let p = entrees[k].ou;
            // `+ 0.0` : 0 et -0 sont le même endroit
            let s = *vus.entry(((p.0 + 0.0).to_bits(), (p.1 + 0.0).to_bits())).or_insert_with(|| {
                a.ou.push(p);
                a.rangs.push(Vec::new());
                a.ou.len() - 1
            });
            a.rangs[s].push(k);
            a.point_de.insert(k, s);
        }
        a.feuille_de = vec![0; a.ou.len()];
        a.batit((0..a.ou.len()).collect(), None);
        a
    }

    fn batit(&mut self, mut points: Vec<usize>, parent: Option<usize>) {
        let infini = f64::INFINITY;
        let boite = points.iter().fold((infini, infini, -infini, -infini), |b, &s| {
            let p = self.ou[s];
            (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
        });
        let ici = self.noeuds.len();
        self.noeuds.push(Noeud { boite, parent, droite: None, compte: points.len(), points: Vec::new() });
        if points.len() <= FEUILLE {
            points.iter().for_each(|&s| self.feuille_de[s] = ici);
            self.noeuds[ici].points = points;
            return;
        }
        let en_x = boite.2 - boite.0 >= boite.3 - boite.1;
        let cle = |s: &usize| if en_x { self.ou[*s].0 } else { self.ou[*s].1 };
        let milieu = points.len() / 2;
        points.select_nth_unstable_by(milieu, |a, b| cle(a).total_cmp(&cle(b)));
        let droite = points.split_off(milieu);
        self.batit(points, Some(ici));
        self.noeuds[ici].droite = Some(self.noeuds.len());
        self.batit(droite, Some(ici));
    }

    /// Retire une extrémité consommée ; vrai si l'arbre est vide.
    fn retire(&mut self, k: usize) -> bool {
        let s = self.point_de[&k];
        self.rangs[s].retain(|&r| r != k);
        if self.rangs[s].is_empty() {
            let mut n = Some(self.feuille_de[s]);
            self.noeuds[self.feuille_de[s]].points.retain(|&p| p != s);
            while let Some(i) = n {
                self.noeuds[i].compte -= 1;
                n = self.noeuds[i].parent;
            }
        }
        self.noeuds[0].compte == 0
    }

    /// La plus proche de `c`, si elle est **strictement** plus près que
    /// `mieux.0`.
    fn plus_proche(&self, c: Point, mieux: &mut (f64, Option<usize>)) {
        let (mut d_min, mut trouve) = (mieux.0, None);
        let vers = |b: Boite| vite((b.0 - c.0).max(c.0 - b.2).max(0.0), (b.1 - c.1).max(c.1 - b.3).max(0.0)) * RABAIS;
        let mut pile = vec![(0.0, 0)];
        while let Some((borne, i)) = pile.pop() {
            let n = &self.noeuds[i];
            if borne > d_min || n.compte == 0 {
                continue;
            }
            if let Some(droite) = n.droite {
                let (g, d) = (vers(self.noeuds[i + 1].boite), vers(self.noeuds[droite].boite));
                if g <= d {
                    pile.extend([(d, droite), (g, i + 1)]);
                } else {
                    pile.extend([(g, i + 1), (d, droite)]);
                }
                continue;
            }
            for &s in &n.points {
                if let Some(d) = distance(c, self.ou[s], d_min) {
                    let k = self.rangs[s][0];
                    if d < d_min || trouve.is_some_and(|t| k < t) {
                        (d_min, trouve) = (d, Some(k));
                    }
                }
            }
        }
        if trouve.is_some() {
            *mieux = (d_min, trouve);
        }
    }
}

// --- le plus proche voisin -----------------------------------------------------

/// Un point d'entrée : la tête d'un tracé, ou sa queue s'il est ouvert.
struct Entree {
    ou: Point,
    trace: usize,
    envers: bool,
}

enum Case {
    Liste(Vec<usize>),
    Lourde(Arbre),
}

fn plus_proche_voisin(traces: &[Trace], depart: Point) -> Vec<(usize, bool)> {
    if traces.len() < 2 {
        return traces.iter().map(|_| (0, false)).collect();
    }
    let mut entrees = Vec::with_capacity(traces.len() * 2);
    let mut premiere = Vec::with_capacity(traces.len());
    for (i, t) in traces.iter().enumerate() {
        premiere.push(entrees.len());
        entrees.push(Entree { ou: t.debut, trace: i, envers: false });
        if !t.ferme {
            entrees.push(Entree { ou: t.fin, trace: i, envers: true });
        }
    }
    let infini = f64::INFINITY;
    let b = entrees.iter().fold((infini, infini, -infini, -infini), |b, e| {
        (b.0.min(e.ou.0), b.1.min(e.ou.1), b.2.max(e.ou.0), b.3.max(e.ou.1))
    });
    let etendue = (b.2 - b.0).max(b.3 - b.1);
    let cote = if etendue <= 1e-12 { 1.0 } else { etendue / ((entrees.len() as f64).sqrt() as i64).max(1) as f64 };
    let case_de = |p: Point| (((p.0 - b.0) / cote) as i64, ((p.1 - b.1) / cote) as i64);

    let mut listes: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, e) in entrees.iter().enumerate() {
        listes.entry(case_de(e.ou)).or_default().push(k);
    }
    let etendue_de = |f: fn(&(i64, i64)) -> i64| {
        listes.keys().map(f).max().unwrap_or(0) - listes.keys().map(f).min().unwrap_or(0) + 1
    };
    let anneaux = etendue_de(|c| c.0).max(etendue_de(|c| c.1)) + 2;
    let mut grille: HashMap<(i64, i64), Case> = listes
        .into_iter()
        .map(|(c, ks)| (c, if ks.len() > CASE_LOURDE { Case::Lourde(Arbre::new(&entrees, &ks)) } else { Case::Liste(ks) }))
        .collect();

    let mut pris = vec![false; traces.len()];
    let mut premier_libre = 0;
    let mut ordre = Vec::with_capacity(traces.len());
    let mut ici = depart;
    for _ in 0..traces.len() {
        let (cx, cy) = case_de(ici);
        let mut mieux: (f64, Option<usize>) = (infini, None);
        for r in 0..=anneaux {
            // un anneau plus loin que le meilleur n'apporte plus rien
            if mieux.1.is_some() && (r - 1) as f64 * cote > mieux.0 {
                break;
            }
            for gx in cx.saturating_sub(r)..=cx.saturating_add(r) {
                // le pourtour seul, dans l'ordre du carré entier
                let dedans = r > 0 && cx.saturating_sub(r) < gx && gx < cx.saturating_add(r);
                let mut gy = cy.saturating_sub(r);
                while gy <= cy.saturating_add(r) {
                    match grille.get(&(gx, gy)) {
                        Some(Case::Liste(ks)) => {
                            for &k in ks {
                                if let Some(d) = distance(ici, entrees[k].ou, mieux.0) {
                                    if d < mieux.0 {
                                        mieux = (d, Some(k));
                                    }
                                }
                            }
                        }
                        Some(Case::Lourde(a)) => a.plus_proche(ici, &mut mieux),
                        None => {}
                    }
                    gy += if dedans { 2 * r } else { 1 };
                }
            }
        }
        let (trace, envers) = match mieux.1 {
            Some(k) => (entrees[k].trace, entrees[k].envers),
            None => {
                // très loin de la grille : le premier qui reste
                while pris[premier_libre] {
                    premier_libre += 1;
                }
                (premier_libre, false)
            }
        };
        pris[trace] = true;
        let t = &traces[trace];
        let siennes = if t.ferme { 1 } else { 2 };
        for (k, e) in entrees.iter().enumerate().skip(premiere[trace]).take(siennes) {
            let c = case_de(e.ou);
            let vide = match grille.get_mut(&c) {
                Some(Case::Liste(ks)) => {
                    ks.retain(|&x| x != k);
                    ks.is_empty()
                }
                Some(Case::Lourde(a)) => a.retire(k),
                None => false,
            };
            if vide {
                grille.remove(&c);
            }
        }
        ordre.push((trace, envers));
        ici = if envers { t.debut } else { t.fin };
    }
    ordre
}

// --- le 2-opt ---------------------------------------------------------------------

/// Inverse des sous-suites tant que le parcours à vide raccourcit.
fn deux_opt(ordre: &mut [(usize, bool)], traces: &[Trace], depart: Point, budget: u64) {
    let n = ordre.len();
    // (début, fin) de chaque position, dans le sens où elle est parcourue
    let mut bouts: Vec<(Point, Point)> = ordre
        .iter()
        .map(|&(i, r)| if r { (traces[i].fin, traces[i].debut) } else { (traces[i].debut, traces[i].fin) })
        .collect();
    let ecart = |a: Point, b: Point| (a.0 - b.0, a.1 - b.1);
    let mut faites = 0;
    for fenetre in FENETRES {
        let mut ameliore = true;
        while ameliore && faites < budget {
            ameliore = false;
            for i in 0..n - 1 {
                if faites >= budget {
                    break;
                }
                let a = if i > 0 { bouts[i - 1].1 } else { depart };
                let mut b = bouts[i].0;
                let bout = fenetre.map_or(n, |f| n.min(i + 1 + f));
                let mut j = i + 1;
                while j < bout && faites < budget {
                    faites += 1;
                    let c = bouts[j].1;
                    let d = (j + 1 < n).then(|| bouts[j + 1].0);
                    let sommes = |h: fn(f64, f64) -> f64| {
                        let h = |(x, y): Point| h(x, y);
                        let (mut avant, mut apres) = (h(ecart(a, b)), h(ecart(a, c)));
                        if let Some(d) = d {
                            avant += h(ecart(c, d));
                            apres += h(ecart(b, d));
                        }
                        (avant, apres)
                    };
                    let (avant, apres) = sommes(vite);
                    // la racine rapide écarte ; près du seuil, `hypot` juge
                    if apres * RABAIS < avant {
                        let (avant, apres) = sommes(hypot);
                        if apres < avant - 1e-12 {
                            ordre[i..=j].reverse();
                            ordre[i..=j].iter_mut().for_each(|o| o.1 = !o.1);
                            bouts[i..=j].reverse();
                            bouts[i..=j].iter_mut().for_each(|t| *t = (t.1, t.0));
                            b = bouts[i].0;
                            ameliore = true;
                        }
                    }
                    j += 1;
                }
            }
        }
    }
}

/// Le rang de chaque tracé dans l'ordre de gravure, et s'il se parcourt à
/// l'envers.
pub fn optimal(traces: &[Trace], depart: Point, budget: u64) -> Vec<(usize, bool)> {
    let mut ordre = plus_proche_voisin(traces, depart);
    if ordre.len() >= 4 {
        deux_opt(&mut ordre, traces, depart, budget);
    }
    ordre
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trait_(x: f64) -> Trace {
        Trace { debut: (x, 0.0), fin: (x + 1.0, 0.0), ferme: false }
    }

    #[test]
    fn de_proche_en_proche() {
        let t: Vec<_> = [40.0, 0.0, 20.0, 60.0].map(trait_).to_vec();
        assert_eq!(optimal(&t, (0.0, 0.0), 1000), [(1, false), (2, false), (0, false), (3, false)]);
    }

    #[test]
    fn un_trace_ouvert_se_prend_par_sa_queue() {
        assert_eq!(optimal(&[trait_(0.0), trait_(5.0)], (9.0, 0.0), 0), [(1, true), (0, true)]);
    }

    #[test]
    fn rayons_confondus_et_case_lourde() {
        // deux cents rayons partent du même point : chacun sert une fois
        let t: Vec<_> = (0..200)
            .map(|i| Trace { debut: (0.0, 0.0), fin: (f64::from(i).cos(), f64::from(i).sin()), ferme: false })
            .collect();
        let mut r: Vec<_> = optimal(&t, (0.0, 0.0), 10_000).iter().map(|o| o.0).collect();
        r.sort_unstable();
        assert_eq!(r, (0..200).collect::<Vec<_>>());
    }
}
