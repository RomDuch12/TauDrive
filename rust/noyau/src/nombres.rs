//! Lire et écrire les nombres comme le fait Python : c'est ce qui permet
//! de comparer les fichiers produits octet par octet.

/// `repr(float)` : la plus courte écriture qui se relit exactement.
pub fn repr(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let sci = format!("{v:e}");
    let (mantisse, exposant) = sci.split_once('e').unwrap_or((&sci, "0"));
    let e: i32 = exposant.parse().unwrap_or(0);
    if v != 0.0 && !(-4..16).contains(&e) {
        let signe = if e < 0 { '-' } else { '+' };
        return format!("{mantisse}e{signe}{:02}", e.abs());
    }
    let simple = format!("{v}");
    if simple.contains('.') {
        simple
    } else {
        simple + ".0"
    }
}

/// `float(texte)`, ou rien.
pub fn flottant(texte: &str) -> Option<f64> {
    texte.trim().parse().ok()
}

/// Les nombres d'un attribut SVG :
/// `[-+]?(\d*\.\d+|\d+\.?)([eE][-+]?\d+)?`, le reste est sauté.
pub fn nombres(texte: &str) -> Vec<f64> {
    let (mut sortie, mut i) = (Vec::new(), 0);
    while let Some((v, _, fin)) = nombre(texte, i) {
        sortie.push(v);
        i = fin;
    }
    sortie
}

/// Les nombres d'un arc SVG, dont les deux drapeaux se lisent sur un seul
/// caractère : « a2 2 0 00-2 2 » en porte sept.
pub fn nombres_arc(texte: &str) -> Vec<f64> {
    let t = texte.as_bytes();
    let (mut sortie, mut i) = (Vec::new(), 0);
    loop {
        if matches!(sortie.len() % 7, 3 | 4) {
            while i < t.len() && (t[i].is_ascii_whitespace() || t[i] == b',') {
                i += 1;
            }
            if i < t.len() && matches!(t[i], b'0' | b'1') {
                sortie.push(f64::from(t[i] - b'0'));
                i += 1;
                continue;
            }
        }
        let Some((v, _, fin)) = nombre(texte, i) else { return sortie };
        sortie.push(v);
        i = fin;
    }
}

/// Les nombres d'une liste, chacun avec l'unité qui le suit aussitôt.
pub fn mesures(texte: &str) -> Vec<(f64, &str)> {
    let (mut sortie, mut i) = (Vec::new(), 0);
    while let Some((v, _, fin)) = nombre(texte, i) {
        i = fin + unite(&texte[fin..]);
        sortie.push((v, &texte[fin..i]));
    }
    sortie
}

/// Un nombre et son unité, sans rien d'autre autour.
pub fn mesure_seule(texte: &str) -> Option<(f64, &str)> {
    let (v, debut, fin) = nombre(texte, 0)?;
    (debut == 0 && fin + unite(&texte[fin..]) == texte.len()).then(|| (v, &texte[fin..]))
}

fn unite(t: &str) -> usize {
    if t.starts_with('%') { 1 } else { t.bytes().take_while(u8::is_ascii_alphabetic).count() }
}

/// Le premier nombre à partir de l'octet `i`, où il commence et où il finit.
fn nombre(texte: &str, mut i: usize) -> Option<(f64, usize, usize)> {
    let t = texte.as_bytes();
    let chiffres = |mut i: usize| {
        while i < t.len() && t[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    while i < t.len() {
        let debut = i;
        let j = if matches!(t[i], b'-' | b'+') { i + 1 } else { i };
        let entier = chiffres(j);
        let mut fin = if entier < t.len() && t[entier] == b'.' {
            let decimales = chiffres(entier + 1);
            if decimales > entier + 1 || entier > j {
                decimales
            } else {
                j
            }
        } else {
            entier
        };
        if fin == j {
            i += 1;
            continue;
        }
        if fin < t.len() && matches!(t[fin], b'e' | b'E') {
            let mut k = fin + 1;
            if k < t.len() && matches!(t[k], b'-' | b'+') {
                k += 1;
            }
            let bout = chiffres(k);
            if bout > k {
                fin = bout;
            }
        }
        if let Ok(v) = texte[debut..fin].parse() {
            return Some((v, debut, fin));
        }
        i = fin;
    }
    None
}

/// `math.isclose`.
pub fn proche(a: f64, b: f64, rel: f64, abs: f64) -> bool {
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let d = (b - a).abs();
    d <= (rel * b).abs() || d <= (rel * a).abs() || d <= abs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_comme_python() {
        for (v, attendu) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (100.0, "100.0"),
            (1.0 / 3.0, "0.3333333333333333"),
            (1e-7, "1e-07"),
            (1e-17, "1e-17"),
            (0.0001, "0.0001"),
            (1e16, "1e+16"),
            (1e22, "1e+22"),
            (123456789012345.0, "123456789012345.0"),
            (1.5e-5, "1.5e-05"),
        ] {
            assert_eq!(repr(v), attendu);
        }
    }

    #[test]
    fn nombres_svg() {
        assert_eq!(nombres("10-5.5.25e1, +3."), vec![10.0, -5.5, 2.5, 3.0]);
        assert_eq!(nombres("1e, -.5 . - a7px"), vec![1.0, -0.5, 7.0]);
    }
}
