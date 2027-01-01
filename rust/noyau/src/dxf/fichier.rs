//! Le fichier DXF : jetons, encodage, tables, blocs et entités brutes.

use super::maths::{v3, V3};
use crate::nombres::flottant;
use crate::{Erreur, Resultat};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct Jeton<'a> {
    pub c: i32,
    pub v: &'a str,
}

impl Jeton<'_> {
    pub fn f(&self) -> f64 {
        flottant(self.v).unwrap_or(0.0)
    }
    pub fn i(&self) -> i64 {
        self.v.trim().parse().unwrap_or_else(|_| self.f() as i64)
    }
}

/// Une entité telle que le fichier la porte.
#[derive(Clone, Debug)]
pub struct Brute<'a> {
    pub genre: &'a str,
    pub jetons: Vec<Jeton<'a>>,
    /// Sommets d'une POLYLINE.
    pub sommets: Vec<Brute<'a>>,
}

impl<'a> Brute<'a> {
    pub fn jeton(&self, c: i32) -> Option<&Jeton<'a>> {
        self.jetons.iter().find(|j| j.c == c)
    }
    pub fn f(&self, c: i32) -> Option<f64> {
        self.jeton(c).and_then(|j| flottant(j.v))
    }
    pub fn i(&self, c: i32) -> Option<i64> {
        self.jeton(c).map(Jeton::i)
    }
    pub fn s(&self, c: i32) -> Option<&'a str> {
        self.jeton(c).map(|j| j.v)
    }
    pub fn p(&self, c: i32) -> Option<V3> {
        self.jetons.iter().position(|j| j.c == c).map(|i| point(&self.jetons, i))
    }
    pub fn calque(&self) -> String {
        let nom = self.s(8).map(unicode).unwrap_or_default();
        if nom.is_empty() {
            "0".into()
        } else {
            nom
        }
    }
    /// Direction d'extrusion ; un vecteur nul vaut l'axe Z.
    pub fn extrusion(&self) -> V3 {
        self.p(210).filter(|e| e.norme() > 1e-12).unwrap_or(super::maths::Z)
    }
}

/// Le point dont l'abscisse est au rang `i`.
pub fn point(j: &[Jeton], i: usize) -> V3 {
    let c = j[i].c;
    let suivant = |k: usize, code: i32| j.get(i + k).filter(|t| t.c == code).map(Jeton::f);
    let y = suivant(1, c + 10);
    let z = y.and_then(|_| suivant(2, c + 20));
    v3(j[i].f(), y.unwrap_or(0.0), z.unwrap_or(0.0))
}

/// Remplace les `\U+XXXX` d'une chaîne.
pub fn unicode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut reste = s;
    while let Some(i) = reste.find("\\U+") {
        out.push_str(&reste[..i]);
        let c = reste
            .get(i + 3..i + 7)
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .and_then(char::from_u32);
        match c {
            Some(c) => {
                out.push(c);
                reste = &reste[i + 7..];
            }
            None => {
                out.push_str("\\U+");
                reste = &reste[i + 3..];
            }
        }
    }
    out.push_str(reste);
    out
}

fn codec(brut: &[u8]) -> &'static encoding_rs::Encoding {
    use encoding_rs::*;
    let tete = String::from_utf8_lossy(&brut[..brut.len().min(65536)]).into_owned();
    let valeur = |cle: &str| {
        let i = tete.find(cle)?;
        tete[i..].lines().nth(2).map(|s| s.trim().to_uppercase())
    };
    if valeur("$ACADVER").is_some_and(|v| v.as_str() >= "AC1021") || brut.starts_with(b"\xef\xbb\xbf") {
        return UTF_8;
    }
    let page = valeur("$DWGCODEPAGE").unwrap_or_default();
    match page.rsplit('_').next().unwrap_or("") {
        "874" => WINDOWS_874,
        "932" => SHIFT_JIS,
        "936" => GBK,
        "949" => EUC_KR,
        "950" => BIG5,
        "1250" => WINDOWS_1250,
        "1251" => WINDOWS_1251,
        "1253" => WINDOWS_1253,
        "1254" => WINDOWS_1254,
        "1255" => WINDOWS_1255,
        "1256" => WINDOWS_1256,
        "1257" => WINDOWS_1257,
        "1258" => WINDOWS_1258,
        _ => WINDOWS_1252,
    }
}

const BINAIRE: &[u8] = b"AutoCAD Binary DXF\r\n\x1a\x00";

/// Un DXF binaire, réécrit en texte : un seul lecteur ensuite.
fn binaire(brut: &[u8]) -> Option<Vec<u8>> {
    let d = &brut[BINAIRE.len()..];
    // R12 code ses groupes sur un octet ; le premier est `0 SECTION`
    let court = d.get(1) != Some(&0);
    let mut out = Vec::with_capacity(d.len() * 2);
    let mut i = 0;
    while i < d.len() {
        let mut c = if court { i32::from(d[i]) } else { i32::from(i16::from_le_bytes([d[i], *d.get(i + 1)?])) };
        i += if court { 1 } else { 2 };
        if court && c == 255 {
            c = i32::from(i16::from_le_bytes([*d.get(i)?, *d.get(i + 1)?]));
            i += 2;
        }
        let mut prend = |n: usize| {
            let s = d.get(i..i + n);
            i += n;
            s
        };
        let v: Vec<u8> = match c {
            10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059 => {
                crate::nombres::repr(f64::from_le_bytes(prend(8)?.try_into().ok()?)).into_bytes()
            }
            60..=79 | 170..=179 | 270..=289 | 370..=389 | 400..=409 | 1060..=1070 => {
                i16::from_le_bytes(prend(2)?.try_into().ok()?).to_string().into_bytes()
            }
            90..=99 | 420..=429 | 440..=459 | 1071 => {
                i32::from_le_bytes(prend(4)?.try_into().ok()?).to_string().into_bytes()
            }
            160..=169 => i64::from_le_bytes(prend(8)?.try_into().ok()?).to_string().into_bytes(),
            290..=299 => prend(1)?[0].to_string().into_bytes(),
            310..=319 | 1004 => {
                let n = usize::from(prend(1)?[0]);
                prend(n)?;
                Vec::new()
            }
            _ => {
                let n = d[i..].iter().position(|&b| b == 0)?;
                let s = d[i..i + n].to_vec();
                i += n + 1;
                s
            }
        };
        out.extend(format!("{c}\n").bytes());
        out.extend(v);
        out.push(b'\n');
    }
    Some(out)
}

/// Le texte d'un fichier DXF, encodage et forme binaire résolus.
pub fn texte(brut: &[u8]) -> Resultat<String> {
    let converti;
    let brut = if brut.starts_with(BINAIRE) {
        converti = binaire(brut).ok_or_else(|| Erreur::new("fichier illisible, sans doute abîmé"))?;
        &converti
    } else {
        brut
    };
    Ok(codec(brut).decode_with_bom_removal(brut).0.into_owned())
}

fn jetons(texte: &str) -> Resultat<Vec<Jeton<'_>>> {
    let mut out = Vec::with_capacity(texte.len() / 12);
    let mut lignes = texte.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let mut n = 1;
    while let Some(code) = lignes.next() {
        let Some(v) = lignes.next() else { break };
        let c = code.trim().parse().map_err(|_| {
            Erreur(format!("lecture impossible : Invalid group code \"{}\" at line {n}.", code.chars().take(40).collect::<String>()))
        })?;
        n += 2;
        if c == 0 && v == "EOF" {
            break;
        }
        if c != 999 {
            out.push(Jeton { c, v });
        }
    }
    Ok(out)
}

pub struct Bloc<'a> {
    pub base: V3,
    pub entites: Vec<Brute<'a>>,
}

#[derive(Default)]
pub struct Dessin<'a> {
    pub entete: HashMap<&'a str, Jeton<'a>>,
    /// Calques que la CAO ne dessine pas : nom, raison.
    pub caches: HashMap<String, &'static str>,
    /// Styles de texte : nom en minuscules → fichier de police.
    pub styles: HashMap<String, String>,
    pub styles_par_id: HashMap<String, String>,
    pub cotes: HashMap<String, Brute<'a>>,
    /// Identifiant d'un enregistrement de bloc → nom.
    pub noms_blocs: HashMap<String, String>,
    pub blocs: HashMap<String, Bloc<'a>>,
    pub entites: Vec<Brute<'a>>,
}

fn entites<'a>(j: &[Jeton<'a>]) -> Vec<Brute<'a>> {
    let mut out: Vec<Brute<'a>> = Vec::new();
    let mut i = 0;
    let mut dans_polyligne = false;
    while i < j.len() {
        let fin = j[i + 1..].iter().position(|t| t.c == 0).map_or(j.len(), |n| i + 1 + n);
        let genre = j[i].v.trim();
        // au-delà de 101, un objet incorporé répète les mêmes codes
        let utile = j[i + 1..fin].iter().position(|t| t.c == 101 || t.c >= 1000).filter(|_| genre != "LEADER");
        let e = Brute { genre, jetons: j[i + 1..utile.map_or(fin, |n| i + 1 + n)].to_vec(), sommets: Vec::new() };
        i = fin;
        match genre {
            "VERTEX" if dans_polyligne => {
                if let Some(p) = out.last_mut() {
                    p.sommets.push(e);
                }
                continue;
            }
            // attributs d'un INSERT : ils doublent le texte visible
            "SEQEND" => {}
            "ATTRIB" if out.last().is_some_and(|p| p.genre == "INSERT") => continue,
            _ => out.push(e),
        }
        dans_polyligne = genre == "POLYLINE";
    }
    out
}

/// Le même refus que `dxfimport.TRONQUE`.
const TRONQUE: &str = "fichier DXF incomplet : il s'arrête avant la fin du dessin. À réexporter, ou à copier de nouveau.";

impl<'a> Dessin<'a> {
    pub fn new(texte: &'a str) -> Resultat<Dessin<'a>> {
        let j = jetons(texte)?;
        let mut d = Dessin::default();
        let mut i = 0;
        let mut sections = 0;
        while i < j.len() {
            if !(j[i].c == 0 && j[i].v.trim() == "SECTION") {
                i += 1;
                continue;
            }
            // une section sans fin : le fichier est coupé, et rendre ce qui
            // reste passerait pour le dessin entier
            let Some(n) = j[i..].iter().position(|t| t.c == 0 && t.v.trim() == "ENDSEC") else {
                return Err(Erreur::new(TRONQUE));
            };
            let fin = i + n;
            let corps = &j[(i + 2).min(fin)..fin];
            sections += 1;
            match j.get(i + 1).map_or("", |t| t.v.trim()) {
                "HEADER" => {
                    for w in corps.windows(2).filter(|w| w[0].c == 9) {
                        d.entete.insert(w[0].v.trim(), w[1]);
                    }
                }
                "TABLES" => d.tables(corps),
                "BLOCKS" => d.lit_blocs(corps),
                "ENTITIES" => {
                    d.entites = entites(corps);
                    d.entites.retain(|e| e.i(67).unwrap_or(0) == 0);
                }
                _ => {}
            }
            i = fin + 1;
        }
        if sections == 0 {
            return Err(Erreur::new("lecture impossible : ce fichier n'est pas un DXF."));
        }
        Ok(d)
    }

    fn tables(&mut self, j: &[Jeton<'a>]) {
        for e in entites(j) {
            let Some(nom) = e.s(2).map(unicode) else { continue };
            // une cote porte son identifiant en 105
            let id = e.s(5).unwrap_or("").trim().to_uppercase();
            match e.genre {
                "LAYER" => {
                    let raison = if e.i(62).unwrap_or(7) < 0 {
                        "éteint"
                    } else if e.i(70).unwrap_or(0) & 1 != 0 {
                        "gelé"
                    } else if e.i(290) == Some(0) {
                        "non tracé"
                    } else {
                        continue;
                    };
                    self.caches.insert(nom, raison);
                }
                "STYLE" => {
                    self.styles.insert(nom.to_lowercase(), e.s(3).map(unicode).unwrap_or_default());
                    self.styles_par_id.insert(id, nom);
                }
                "DIMSTYLE" => {
                    self.cotes.insert(nom.to_lowercase(), e);
                }
                "BLOCK_RECORD" => {
                    self.noms_blocs.insert(id, nom);
                }
                _ => {}
            }
        }
    }

    fn lit_blocs(&mut self, j: &[Jeton<'a>]) {
        let mut courant: Option<(String, Bloc<'a>)> = None;
        for e in entites(j) {
            match e.genre {
                "BLOCK" => {
                    let nom = e.s(2).map(unicode).unwrap_or_default().to_lowercase();
                    courant = Some((nom, Bloc { base: e.p(10).unwrap_or_default(), entites: Vec::new() }));
                }
                "ENDBLK" => {
                    if let Some((nom, b)) = courant.take() {
                        self.blocs.insert(nom, b);
                    }
                }
                _ => {
                    if let Some((_, b)) = &mut courant {
                        b.entites.push(e);
                    }
                }
            }
        }
    }

    pub fn bloc(&self, nom: &str) -> Option<&Bloc<'a>> {
        self.blocs.get(&nom.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caractere_par_son_code() {
        assert_eq!(unicode(r"\U+65e5\U+672C \U+00g9 \U+d800"), r"日本 \U+00g9 \U+d800");
    }

    #[test]
    fn fichier_coupe_refuse() {
        let entier = "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n1\n0\nENDSEC\n0\nEOF\n";
        assert_eq!(Dessin::new(entier).map(|d| d.entites.len()).ok(), Some(1));
        assert!(Dessin::new(&entier[..36]).is_err());
    }
}
