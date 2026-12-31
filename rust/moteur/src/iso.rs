//! Le corps d'un fichier ISO : déplacements et tracés. L'en-tête, l'outil
//! et la source laser restent écrits par le Python (`engrave/iso.py`).

use std::io::Write;

/// `%.6f`, arrondi comme en C : au plus proche de la valeur exacte.
fn nombre(o: &mut Vec<u8>, v: f64) {
    // Voie rapide : v·10⁶ est entier à un reste près, et ce reste dit seul
    // le sens de l'arrondi — sauf tout près d'un demi, laissé au format
    // exact, comme les grandes valeurs.
    let m = v.abs() * 1e6;
    if m < 1e15 {
        let bas = m.floor();
        let reste = m - bas;
        if (reste - 0.5).abs() > 1e-3 + m * 1e-15 {
            let n = bas as u64 + u64::from(reste > 0.5);
            if v.is_sign_negative() {
                o.push(b'-');
            }
            let mut t = [0u8; 24];
            let mut i = t.len();
            let mut r = n;
            for k in 0.. {
                if k == 6 {
                    i -= 1;
                    t[i] = b'.';
                }
                i -= 1;
                t[i] = b'0' + (r % 10) as u8;
                r /= 10;
                if r == 0 && k >= 6 {
                    break;
                }
            }
            o.extend_from_slice(&t[i..]);
            return;
        }
    }
    let _ = write!(o, "{v:.6}");
}

/// `None` si une coordonnée n'est pas un nombre fini.
pub fn corps(points: &[f64], longueurs: &[u64], pose: &str, leve: &str, vitesse: &str) -> Option<Vec<u8>> {
    if points.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut o = Vec::with_capacity(points.len() * 14 + longueurs.len() * 48);
    let mut reste = points;
    let mut premiere = true;
    for &n in longueurs {
        let (poly, suite) = reste.split_at(n as usize * 2);
        reste = suite;
        if n < 2 {
            continue;
        }
        for (i, p) in poly.chunks_exact(2).enumerate() {
            o.extend_from_slice(if i == 0 { b"G00X" } else { b"G01X" });
            nombre(&mut o, p[0]);
            o.push(b'Y');
            nombre(&mut o, p[1]);
            o.push(b'\n');
            if i == 0 {
                o.extend_from_slice(pose.as_bytes());
                o.push(b'\n');
                if premiere {
                    o.extend_from_slice(vitesse.as_bytes());
                    o.push(b'\n');
                    premiere = false;
                }
            }
        }
        o.extend_from_slice(leve.as_bytes());
        o.push(b'\n');
    }
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ecrit(v: f64) -> String {
        let mut o = Vec::new();
        nombre(&mut o, v);
        String::from_utf8(o).unwrap()
    }

    #[test]
    fn nombres_comme_le_format_exact() {
        let mut g = 0x9E37_79B9_7F4A_7C15u64;
        for i in 0..2_000_000u64 {
            g ^= g << 13;
            g ^= g >> 7;
            g ^= g << 17;
            let ech = [1e-6, 1e-3, 1.0, 50.0, 1e4, 1e10][i as usize % 6];
            let v = (g as i64 as f64 / i64::MAX as f64) * ech;
            // la moitié sur une grille, là où tombent les demis
            let v = if i % 2 == 0 { v } else { (v * 2e6).round() / 2e6 };
            assert_eq!(ecrit(v), format!("{v:.6}"), "{v:e}");
        }
        for v in [0.0, -0.0, 0.5e-6, -0.5e-6, 1.5e-6, 2.5e-6, 0.0000005, 999999.9999995, 1e15, -1e300, 5e-324] {
            assert_eq!(ecrit(v), format!("{v:.6}"));
        }
    }
}
