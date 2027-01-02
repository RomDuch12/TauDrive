//! Longueur et virages serrés d'une polyligne — `toolpath._mesure`.
//!
//! Au bit près de Python : `decalage::somme` refait `sum` (addition
//! compensée), et `geom::hypot`, `math.hypot`.

use tau_noyau::{decalage::somme, geom::hypot};

/// Longueur et nombre de virages plus serrés que `cos_virage`. `points` : x
/// et y alternés. `None` : au Python de mesurer.
pub fn mesure(points: &[f64], cos_virage: f64) -> Option<(f64, u64)> {
    let mut suite = points.chunks_exact(2);
    let depart = suite.next()?;
    let (mut ax, mut ay) = (depart[0], depart[1]);
    let (mut ux, mut uy, mut nu) = (0.0, 0.0, 0.0);
    let mut normes = Vec::with_capacity(points.len() / 2);
    let mut virages = 0;
    for p in suite {
        let (wx, wy) = (p[0] - ax, p[1] - ay);
        let nw = hypot(wx, wy);
        if !nw.is_finite() {
            return None;
        }
        normes.push(nw);
        if nu >= 1e-9 && nw >= 1e-9 && (ux * wx + uy * wy) / (nu * nw) < cos_virage {
            virages += 1;
        }
        (ux, uy, nu) = (wx, wy, nw);
        (ax, ay) = (p[0], p[1]);
    }
    Some((somme(normes.into_iter()), virages))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carre() {
        let c = [0.0, 0.0, 3.0, 0.0, 3.0, 4.0, 0.0, 4.0, 0.0, 0.0];
        assert_eq!(mesure(&c, 0.5), Some((14.0, 3)));
        assert_eq!(mesure(&[0.0, 0.0, 3.0, 4.0], 0.5), Some((5.0, 0)));
        assert_eq!(mesure(&[1.0, 1.0], 0.5), Some((0.0, 0)));
    }

    #[test]
    fn demesure_refusee() {
        assert_eq!(mesure(&[0.0, 0.0, f64::INFINITY, 0.0], 0.5), None);
        assert_eq!(mesure(&[0.0, 0.0, f64::NAN, 1.0], 0.5), None);
    }
}
