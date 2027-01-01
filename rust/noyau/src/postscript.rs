//! EPS et Illustrator ancien. La lecture commence après le prologue, dont
//! les procédures abrégées sont connues d'avance.

use crate::trace::{derniers, empile, matrice, nombre, Jetons, Traceur};

fn cherche(d: &[u8], motif: &[u8]) -> Option<usize> {
    d.windows(motif.len()).position(|f| f == motif)
}

/// La partie PostScript d'un EPS, en-tête binaire DOS retiré.
fn section(brut: &[u8]) -> &[u8] {
    if brut.len() >= 12 && brut.starts_with(b"\xc5\xd0\xd3\xc6") {
        let lit = |i: usize| u32::from_le_bytes([brut[i], brut[i + 1], brut[i + 2], brut[i + 3]]) as usize;
        let (debut, longueur) = (lit(4), lit(8));
        if 0 < debut && debut < brut.len() {
            let fin = if longueur > 0 { (debut + longueur).min(brut.len()) } else { brut.len() };
            return &brut[debut..fin];
        }
    }
    brut
}

pub fn lire(brut: &[u8], tolerance: f64) -> Traceur {
    let ps = section(brut);
    let debut = ["%%EndPageSetup", "%%EndSetup", "%%EndProlog"]
        .iter()
        .filter_map(|m| cherche(ps, m.as_bytes()).map(|p| p + m.len()))
        .max()
        .unwrap_or(0);
    let mut b = Traceur::new(tolerance);
    let mut pile: Vec<f64> = Vec::new();
    let mut tableau: Option<Vec<f64>> = None;
    let mut profondeur = 0usize;
    for j in Jetons::new(&ps[debut..]) {
        match j[0] {
            b'%' => continue,
            b'{' => {
                profondeur += 1;
                continue;
            }
            b'}' => {
                profondeur = profondeur.saturating_sub(1);
                continue;
            }
            _ if profondeur > 0 => continue,
            b'[' => {
                tableau = Some(Vec::new());
                continue;
            }
            b']' => {
                pile = tableau.take().unwrap_or_default();
                continue;
            }
            b'(' | b'<' => continue,
            _ => {}
        }
        if let Some(v) = nombre(j) {
            match &mut tableau {
                Some(t) => t.push(v),
                None => empile(&mut pile, v),
            }
            continue;
        }
        operateur(&mut b, j, &mut pile);
        if b.plein() {
            b.tronque = true;
            break;
        }
    }
    if b.decoupe {
        b.abandonne();
    }
    b.fin();
    b
}

fn operateur(b: &mut Traceur, op: &[u8], pile: &mut Vec<f64>) {
    if b.decoupe && matches!(op, b"n" | b"N" | b"np" | b"newpath" | b"grestore" | b"Q" | b"restore") {
        b.abandonne();
        b.decoupe = false;
    }
    let d = |n: usize| derniers(pile, n);
    match op {
        b"m" | b"mo" | b"moveto" => {
            if let Some(a) = d(2) {
                b.va(a[0], a[1]);
            }
        }
        b"l" | b"L" | b"li" | b"lineto" => {
            if let Some(a) = d(2) {
                b.ligne(a[0], a[1]);
            }
        }
        b"c" | b"C" | b"cv" | b"curveto" => {
            if let Some(a) = d(6) {
                b.courbe(a[0], a[1], a[2], a[3], a[4], a[5]);
            }
        }
        b"v" | b"V" => {
            if let Some(a) = d(4) {
                b.courbe_v(a);
            }
        }
        b"y" | b"Y" => {
            if let Some(a) = d(4) {
                b.courbe(a[0], a[1], a[2], a[3], a[2], a[3]);
            }
        }
        b"image" | b"colorimage" | b"imagemask" => b.images += 1,
        b"f" | b"F" | b"ef" | b"eof" | b"s" | b"S" | b"b" | b"B" | b"n" | b"N" | b"@" | b"fill" | b"stroke"
        | b"eofill" | b"closepath_stroke" | b"sf" | b"ef*" => {
            b.decoupe = false;
            b.fin();
        }
        b"np" | b"newpath" => b.fin(),
        b"gsave" | b"q" | b"save" => b.garde(),
        b"grestore" | b"Q" | b"restore" => b.rend(),
        b"ct" | b"concat" | b"cm" | b"setmatrix" => {
            if let Some(m) = matrice(pile) {
                b.concat(m);
            }
        }
        b"scale" => {
            if let Some(a) = d(2) {
                b.concat([a[0], 0.0, 0.0, a[1], 0.0, 0.0]);
            }
        }
        b"translate" => {
            if let Some(a) = d(2) {
                b.concat([1.0, 0.0, 0.0, 1.0, a[0], a[1]]);
            }
        }
        b"cp" | b"closepath" | b"h" => {
            // la pile survit : `x y m … cp` ne consomme rien
            b.ferme();
            return;
        }
        // un chemin de découpe borne ce qui suit, il n'est pas gravé
        b"clp" | b"eclp" => b.abandonne(),
        // ceux-là gardent le chemin : peint ensuite, il est gravé
        b"clip" | b"eoclip" | b"W" | b"W*" => b.decoupe = true,
        _ => {}
    }
    pile.clear();
}
