//! Constructeur de tracés commun au PDF et au PostScript, et le découpage
//! du flux en jetons. Portage de `vecimport.py`.

use crate::geom::{cubique, Point, Polyligne};
use crate::polices::{lier, Polices};
use crate::polices_pdf::PolicePdf;
use crate::Resultat;
use std::collections::BTreeMap;

/// `[a b c d e f]` : (x, y) → (a·x + c·y + e, b·x + d·y + f).
pub type Matrice = [f64; 6];
pub const IDENTITE: Matrice = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
const PT_MM: f64 = 25.4 / 72.0;
/// Au-delà, on rend ce qui a été lu plutôt que de faire attendre.
const SEGMENTS_MAX: usize = 2_000_000;

/// `m` **puis** `n`.
pub fn compose(m: Matrice, n: Matrice) -> Matrice {
    let ([a, b, c, d, e, f], [aa, bb, cc, dd, ee, ff]) = (m, n);
    [a * aa + b * cc, a * bb + b * dd, c * aa + d * cc, c * bb + d * dd, e * aa + f * cc + ee, e * bb + f * dd + ff]
}

pub fn applique(m: Matrice, (x, y): Point) -> Point {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// Espacements d'un texte PDF : `Tc`, `Tw`, `Tz`, `Ts`.
#[derive(Clone, Copy)]
pub struct Espacement {
    pub tc: f64,
    pub tw: f64,
    pub tz: f64,
    pub ts: f64,
}

/// Ce qu'un fichier dit d'un texte, en plus de ses lettres.
#[derive(Clone, Copy)]
pub struct Rendu<'a> {
    /// Nom de la police.
    pub nom: &'a str,
    /// Largeur donnée par le fichier, en cadratins ; 0 s'il ne la dit pas.
    pub voulue: f64,
    /// Faux : le texte avance sans se dessiner.
    pub visible: bool,
}

/// La tolérance d'aplatissement avant `m`, arrondie à la puissance de deux
/// au-dessous : une même lettre se calcule une fois, pas à chaque corps.
fn tolerance_avant(voulue: f64, m: Matrice) -> f64 {
    let k = m[0].hypot(m[1]).max(m[2].hypot(m[3]));
    if !(k > 0.0 && k.is_finite()) {
        return 1.0;
    }
    (voulue / k).clamp(1e-6, 1e6).log2().floor().exp2()
}

pub struct Traceur {
    pub tolerance: f64,
    pub polylignes: Vec<Polyligne>,
    courant: Polyligne,
    depart: Option<Point>,
    point: Option<Point>,
    pub ctm: Matrice,
    pub pile: Vec<Matrice>,
    /// Où commence, dans `polylignes`, le chemin en construction.
    chemin: Option<usize>,
    segments: usize,
    pub tronque: bool,
    pub images: usize,
    pub textes: usize,
    pub substitutions: BTreeMap<String, usize>,
}

impl Traceur {
    pub fn new(tolerance: f64) -> Self {
        Traceur {
            tolerance,
            polylignes: Vec::new(),
            courant: Vec::new(),
            depart: None,
            point: None,
            ctm: IDENTITE,
            chemin: None,
            pile: Vec::new(),
            segments: 0,
            tronque: false,
            images: 0,
            textes: 0,
            substitutions: BTreeMap::new(),
        }
    }

    pub fn garde(&mut self) {
        self.pile.push(self.ctm);
    }

    pub fn rend(&mut self) {
        if let Some(m) = self.pile.pop() {
            self.ctm = m;
        }
    }

    pub fn concat(&mut self, m: Matrice) {
        self.ctm = compose(m, self.ctm);
    }

    fn place(&self, x: f64, y: f64) -> Point {
        let (px, py) = applique(self.ctm, (x, y));
        (px * PT_MM, py * PT_MM)
    }

    pub fn va(&mut self, x: f64, y: f64) {
        self.range();
        self.chemin.get_or_insert(self.polylignes.len());
        let p = self.place(x, y);
        self.point = Some(p);
        self.depart = Some(p);
        self.courant = vec![p];
    }

    pub fn ligne(&mut self, x: f64, y: f64) {
        if self.point.is_none() {
            return self.va(x, y);
        }
        let p = self.place(x, y);
        self.point = Some(p);
        self.courant.push(p);
        self.segments += 1;
    }

    pub fn courbe(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x3: f64, y3: f64) {
        let Some(p0) = self.point else {
            return self.va(x3, y3);
        };
        let p3 = self.place(x3, y3);
        let pts = cubique(p0, self.place(x1, y1), self.place(x2, y2), p3, self.tolerance);
        self.segments += pts.len();
        self.courant.extend(pts);
        self.point = Some(p3);
    }

    /// `v` : le premier contrôle est le point courant.
    pub fn courbe_v(&mut self, a: &[f64]) {
        if let Some(p) = self.point {
            let (x0, y0) = self.deplace(p);
            self.courbe(x0, y0, a[0], a[1], a[2], a[3]);
        }
    }

    /// Un point millimétré, ramené dans le repère du flux.
    fn deplace(&self, p: Point) -> Point {
        let [a, b, c, d, e, f] = self.ctm;
        let det = a * d - b * c;
        if det.abs() < 1e-12 {
            return (0.0, 0.0);
        }
        let (x, y) = (p.0 / PT_MM - e, p.1 / PT_MM - f);
        ((x * d - y * c) / det, (y * a - x * b) / det)
    }

    pub fn ferme(&mut self) {
        if let (Some(d), Some(p)) = (self.depart, self.point) {
            if d != p {
                self.courant.push(d);
                self.segments += 1;
            }
        }
        self.point = self.depart;
    }

    pub fn range(&mut self) {
        let c = std::mem::take(&mut self.courant);
        if c.len() >= 2 {
            self.polylignes.push(c);
        }
    }

    /// Fin de tracé, peint ou non : c'est le contour qu'on grave.
    pub fn fin(&mut self) {
        self.range();
        self.chemin = None;
        self.point = None;
        self.depart = None;
        self.tronque |= self.plein();
    }

    /// Oublie le chemin en construction, tous ses morceaux compris.
    pub fn abandonne(&mut self) {
        if let Some(n) = self.chemin.take() {
            self.polylignes.truncate(n);
        }
        self.decoupe();
    }

    /// Un chemin de découpe borne ce qui suit ; il n'est pas gravé.
    pub fn decoupe(&mut self) {
        self.courant.clear();
        self.point = None;
        self.depart = None;
    }

    pub fn plein(&self) -> bool {
        self.segments > SEGMENTS_MAX
    }

    /// Dessine une chaîne et rend son avance, en unités de texte.
    pub fn texte(&mut self, polices: &mut Polices, texte: &str, tm: Matrice, taille: f64, esp: Espacement, rendu: Rendu) -> Resultat<f64> {
        let nom = rendu.nom;
        let texte = texte.trim_matches('\0');
        if texte.is_empty() || taille == 0.0 || !taille.is_finite() {
            return Ok(0.0);
        }
        if taille < 0.0 {
            // un corps négatif retourne la lettre autour de son origine
            let esp = Espacement { tc: -esp.tc, tw: -esp.tw, tz: esp.tz, ts: -esp.ts };
            let tm = compose([-1.0, 0.0, 0.0, -1.0, 0.0, 0.0], tm);
            return Ok(-self.texte(polices, texte, tm, -taille, esp, rendu)?);
        }
        let (police, exacte) = polices.resoudre(if nom.is_empty() { "sans-serif" } else { nom })?;
        let capitale = taille * polices.rapport_cadratin(&police)?;
        let echelle = if esp.tz == 0.0 { 1.0 } else { esp.tz / 100.0 };
        let espaces = texte.matches(' ').count() as f64;
        let propre = polices.largeur(texte, capitale, &police)?;
        let mut serre = 1.0;
        if rendu.voulue > 0.0 && propre > 0.0 {
            serre = rendu.voulue * taille / propre;
            if (serre - 1.0f64).abs() < 0.01 {
                serre = 1.0;
            }
        }
        let avance = (propre * serre + esp.tc * texte.chars().count() as f64 + esp.tw * espaces) * echelle;
        if texte.trim().is_empty() || !rendu.visible {
            return Ok(avance);
        }
        if !exacte {
            let cle = if nom.is_empty() { "(non déclarée)" } else { nom };
            *self.substitutions.entry(cle.to_string()).or_insert(0) += 1;
        }
        // la tolérance vaut sur la pièce, pas dans le repère du texte
        let tol = tolerance_avant(self.tolerance / PT_MM, compose(tm, self.ctm));
        let mut contours = polices.contours(texte, capitale, &police, tol)?;
        if contours.is_empty() {
            return Ok(avance);
        }
        if serre != 1.0 {
            contours.iter_mut().flatten().for_each(|p| p.0 *= serre);
        }
        if esp.tc != 0.0 || esp.tw != 0.0 {
            // l'espacement se répartit lettre par lettre
            contours.clear();
            let mut x = 0.0;
            let mut tampon = [0u8; 4];
            for c in texte.chars() {
                let lettre: &str = c.encode_utf8(&mut tampon);
                if !c.is_whitespace() {
                    for poly in polices.contours(lettre, capitale, &police, tol)? {
                        contours.push(poly.into_iter().map(|(px, py)| (px * serre + x, py)).collect());
                    }
                }
                x += polices.largeur(lettre, capitale, &police)? * serre + esp.tc + if c == ' ' { esp.tw } else { 0.0 };
            }
        }
        self.pose(contours, compose([echelle, 0.0, 0.0, 1.0, 0.0, esp.ts], tm));
        Ok(avance)
    }

    /// Dessine une chaîne avec la police que le PDF incorpore : ses formes,
    /// ses largeurs. Même contrat que `texte`.
    pub fn codes(&mut self, police: &PolicePdf, octets: &[u8], tm: Matrice, taille: f64, esp: Espacement, visible: bool) -> f64 {
        let echelle = if esp.tz == 0.0 { 1.0 } else { esp.tz / 100.0 };
        if !taille.is_finite() {
            return 0.0;
        }
        let k = taille.abs();
        let tol = if k > 0.0 { tolerance_avant(self.tolerance / PT_MM / k, compose(tm, self.ctm)) } else { 0.0 };
        let mut x = 0.0;
        let mut lettres: Vec<Vec<Polyligne>> = Vec::new();
        for code in police.codes(octets) {
            if visible && k > 0.0 {
                let c = police.contours(code, tol);
                if !c.is_empty() {
                    lettres.push(c.iter().map(|p| p.iter().map(|&(px, py)| (px * taille + x, py * taille)).collect()).collect());
                }
            }
            x += police.largeur(code) * taille + esp.tc;
            if code == 32 && !police.composite {
                x += esp.tw;
            }
        }
        if !lettres.is_empty() {
            self.pose(lier(lettres), compose([echelle, 0.0, 0.0, 1.0, 0.0, esp.ts], tm));
        }
        x * echelle
    }

    /// Range des contours de texte, amenés sur la pièce.
    fn pose(&mut self, contours: Vec<Polyligne>, m: Matrice) {
        let combine = compose(m, self.ctm);
        for poly in contours {
            let place: Polyligne = poly
                .into_iter()
                .map(|p| {
                    let (x, y) = applique(combine, p);
                    (x * PT_MM, y * PT_MM)
                })
                .collect();
            let n = place.len();
            if n >= 2 {
                self.polylignes.push(place);
            }
            if self.segments + n > SEGMENTS_MAX {
                self.tronque = true;
                return;
            }
            self.segments += n;
        }
    }
}

// --- jetons ----------------------------------------------------------------

/// Les jetons d'un flux PostScript ou PDF : commentaire, chaîne `(…)`,
/// `<…>`, crochet ou accolade, mot.
pub struct Jetons<'a> {
    d: &'a [u8],
    i: usize,
}

impl<'a> Jetons<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Jetons { d, i: 0 }
    }

    fn chaine(&self) -> Option<usize> {
        let mut j = self.i + 1;
        loop {
            match *self.d.get(j)? {
                b')' => return Some(j + 1),
                b'(' => return None,
                b'\\' if *self.d.get(j + 1)? == b'\n' => return None,
                b'\\' => j += 2,
                _ => j += 1,
            }
        }
    }
}

pub fn blanc(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

impl<'a> Iterator for Jetons<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        loop {
            let c = *self.d.get(self.i)?;
            let reste = &self.d[self.i..];
            let taille = match c {
                _ if blanc(c) => None,
                b'%' => Some(reste.iter().position(|c| matches!(c, b'\r' | b'\n')).unwrap_or(reste.len())),
                b'(' => self.chaine().map(|f| f - self.i),
                b'<' => reste.iter().position(|&c| c == b'>').map(|p| p + 1),
                b'[' | b']' | b'{' | b'}' => Some(1),
                b')' | b'>' => None,
                _ => Some(reste.iter().position(|&c| blanc(c) || b"[]{}()<>%".contains(&c)).unwrap_or(reste.len())),
            };
            match taille {
                Some(t) => {
                    self.i += t;
                    return Some(&reste[..t]);
                }
                None => self.i += 1,
            }
        }
    }
}

/// Le nombre d'un jeton, s'il en est un.
pub fn nombre(j: &[u8]) -> Option<f64> {
    // le premier octet écarte presque tous les opérateurs sans analyse
    if !matches!(j.first()?, b'0'..=b'9' | b'+' | b'-' | b'.' | b'i' | b'I' | b'n' | b'N') {
        return None;
    }
    std::str::from_utf8(j).ok()?.parse().ok()
}

/// Empile un opérande ; seuls les 64 derniers comptent.
pub fn empile(pile: &mut Vec<f64>, v: f64) {
    if pile.len() >= 64 {
        pile.remove(0);
    }
    pile.push(v);
}

/// Les `n` derniers opérandes, s'ils y sont.
pub fn derniers(pile: &[f64], n: usize) -> Option<&[f64]> {
    pile.len().checked_sub(n).map(|d| &pile[d..])
}

pub fn matrice(pile: &[f64]) -> Option<Matrice> {
    derniers(pile, 6).and_then(|a| a.try_into().ok())
}
