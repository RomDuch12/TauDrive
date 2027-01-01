//! Les polices d'un PDF : des codes d'une chaîne aux contours des lettres.
//! Portage de `pdffont.py`.
//!
//! Un PDF écrit des **codes** de sa propre police, qu'il incorpore presque
//! toujours : les vraies formes sont dans le fichier, et ce sont elles
//! qu'on trace. TrueType, CFF et OpenType se lisent, en police simple (un
//! octet par lettre) ou composite (deux octets) ; pour le reste, on prend
//! une police du poste, avec le nom, le texte et les largeurs donnés ici.

use crate::geom::{contours_non_nuls, Polyligne};
use crate::polices::{decalage, Crayon};
use lopdf::{Dictionary, Document, Object};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;
use ttf_parser::{cff, Face, GlyphId, PlatformId};

const SYMBOLIQUE: i64 = 4;

/// Codage standard d'Adobe, là où il s'écarte de l'ASCII.
const STANDARD: [(u8, u16); 51] = [
    (39, 0x2019), (96, 0x2018), (161, 0xa1), (162, 0xa2), (163, 0xa3), (164, 0x2044), (165, 0xa5), (166, 0x192),
    (167, 0xa7), (168, 0xa4), (169, 0x27), (170, 0x201c), (171, 0xab), (172, 0x2039), (173, 0x203a), (174, 0xfb01),
    (175, 0xfb02), (177, 0x2013), (178, 0x2020), (179, 0x2021), (180, 0xb7), (182, 0xb6), (183, 0x2022), (184, 0x201a),
    (185, 0x201e), (186, 0x201d), (187, 0xbb), (188, 0x2026), (189, 0x2030), (191, 0xbf), (193, 0x60), (194, 0xb4),
    (195, 0x2c6), (196, 0x2dc), (197, 0xaf), (198, 0x2d8), (199, 0x2d9), (200, 0xa8), (202, 0x2da), (203, 0xb8),
    (205, 0x2dd), (206, 0x2db), (207, 0x2c7), (208, 0x2014), (225, 0xc6), (227, 0xaa), (232, 0x141), (233, 0xd8),
    (234, 0x152), (235, 0xba), (241, 0xe6),
];
const STANDARD_FIN: [(u8, u16); 5] = [(245, 0x131), (248, 0x142), (249, 0xf8), (250, 0x153), (251, 0xdf)];

struct Noms {
    par_nom: HashMap<&'static str, u32>,
    par_caractere: HashMap<u32, &'static str>,
}

fn noms() -> &'static Noms {
    static NOMS: OnceLock<Noms> = OnceLock::new();
    NOMS.get_or_init(|| {
        let mut n = Noms { par_nom: HashMap::new(), par_caractere: HashMap::new() };
        for ligne in include_str!("noms_glyphes.txt").lines().filter(|l| !l.starts_with('#')) {
            let Some((nom, valeur)) = ligne.split_once(' ') else { continue };
            let prefere = valeur.ends_with('!');
            let Ok(v) = u32::from_str_radix(valeur.trim_end_matches('!'), 16) else { continue };
            n.par_nom.insert(nom, v);
            if prefere {
                n.par_caractere.insert(v, nom);
            }
        }
        n
    })
}

/// Le caractère d'un nom de glyphe (`eacute`, `uni00E9`), ou 0.
fn unicode_du_nom(nom: &str) -> u32 {
    let nom = nom.split('.').next().unwrap_or("");
    if let Some(v) = noms().par_nom.get(nom) {
        return *v;
    }
    let hexa = |t: &str| {
        t.bytes().all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c)).then(|| u32::from_str_radix(t, 16).ok()).flatten()
    };
    let v = match (nom.strip_prefix("uni"), nom.strip_prefix('u')) {
        (Some(t), _) if t.len() == 4 => hexa(t),
        (_, Some(t)) if (4..=6).contains(&t.len()) => hexa(t),
        _ => None,
    };
    v.filter(|&v| char::from_u32(v).is_some()).unwrap_or(0)
}

fn codage(nom: &[u8]) -> [u32; 256] {
    let mut out = [0u32; 256];
    let table = match nom {
        b"MacRomanEncoding" => encoding_rs::MACINTOSH,
        b"WinAnsiEncoding" => encoding_rs::WINDOWS_1252,
        _ => {
            for (code, c) in out.iter_mut().enumerate().take(127).skip(32) {
                *c = code as u32;
            }
            for &(code, c) in STANDARD.iter().chain(&STANDARD_FIN) {
                out[code as usize] = u32::from(c);
            }
            return out;
        }
    };
    for code in 32..=255u8 {
        // les cinq trous de Windows-1252, que l'encodage du web comble
        if table == encoding_rs::WINDOWS_1252 && [0x81, 0x8d, 0x8f, 0x90, 0x9d].contains(&code) {
            continue;
        }
        let lu = table.decode_without_bom_handling(&[code]).0.chars().next();
        out[code as usize] = lu.filter(|c| *c != '\u{fffd}').map_or(0, u32::from);
    }
    out
}

enum Dessin {
    Sfnt(Vec<u8>),
    Cff(Vec<u8>),
}

type Contours = HashMap<(u32, u64), Rc<Vec<Polyligne>>>;

pub struct PolicePdf {
    pub composite: bool,
    pub nom: String,
    dessin: Option<Dessin>,
    /// `Identity-H` : le code est le numéro du glyphe.
    identite: bool,
    symbole: bool,
    /// Le fichier dit lui-même quel caractère porte un code.
    code: bool,
    base: bool,
    unicodes: [u32; 256],
    noms: HashMap<u8, String>,
    largeurs: HashMap<u32, f64>,
    defaut: f64,
    table: Vec<u8>,
    cids: HashMap<u16, GlyphId>,
    contours: RefCell<Contours>,
}

fn suit<'a>(doc: &'a Document, d: Option<&'a Dictionary>, cle: &[u8]) -> Option<&'a Object> {
    doc.dereference(d?.get(cle).ok()?).ok().map(|(_, o)| o)
}

fn reel(o: Option<&Object>) -> Option<f64> {
    match o? {
        Object::Integer(n) => Some(*n as f64),
        Object::Real(r) => Some(*r),
        _ => None,
    }
}

fn octets(o: Option<&Object>) -> Option<Vec<u8>> {
    let s = o?.as_stream().ok()?;
    Some(s.decompressed_content().unwrap_or_else(|_| s.content.clone()))
}

impl PolicePdf {
    pub fn lire(doc: &Document, objet: &Dictionary) -> PolicePdf {
        let nom_de = |d, cle: &[u8]| suit(doc, Some(d), cle).and_then(|o| o.as_name().ok()).unwrap_or(b"");
        let composite = nom_de(objet, b"Subtype") == b"Type0";
        let encodage = suit(doc, Some(objet), b"Encoding");
        let mut p = PolicePdf {
            composite,
            nom: nettoie_nom(&String::from_utf8_lossy(nom_de(objet, b"BaseFont"))),
            dessin: None,
            identite: encodage.and_then(|o| o.as_name().ok()) == Some(b"Identity-H"),
            symbole: false,
            code: encodage.is_some(),
            base: false,
            unicodes: [0; 256],
            noms: HashMap::new(),
            largeurs: HashMap::new(),
            defaut: 0.0,
            table: Vec::new(),
            cids: HashMap::new(),
            contours: RefCell::default(),
        };
        let mut source = Some(objet);
        if composite {
            source = suit(doc, Some(objet), b"DescendantFonts")
                .and_then(|o| o.as_array().ok())
                .and_then(|a| doc.dereference(a.first()?).ok())
                .and_then(|(_, o)| o.as_dict().ok());
            p.defaut = reel(suit(doc, source, b"DW")).unwrap_or(1000.0);
            if let Some(w) = suit(doc, source, b"W").and_then(|o| o.as_array().ok()) {
                p.largeurs_cid(doc, w);
            }
        }
        let descripteur = suit(doc, source, b"FontDescriptor").and_then(|o| o.as_dict().ok());
        if !composite {
            let premier = reel(suit(doc, source, b"FirstChar")).unwrap_or(0.0) as i64;
            if let Some(w) = suit(doc, source, b"Widths").and_then(|o| o.as_array().ok()) {
                for (i, v) in w.iter().enumerate() {
                    let v = reel(doc.dereference(v).ok().map(|(_, o)| o));
                    if let (Some(v), Ok(c)) = (v, u32::try_from(premier + i as i64)) {
                        p.largeurs.insert(c, v);
                    }
                }
            }
            p.defaut = reel(suit(doc, descripteur, b"MissingWidth")).unwrap_or(0.0);
            p.lit_codage(doc, encodage);
        }
        p.symbole = reel(suit(doc, descripteur, b"Flags")).unwrap_or(0.0) as i64 & SYMBOLIQUE != 0;
        let fichier = octets(suit(doc, descripteur, b"FontFile2")).or_else(|| octets(suit(doc, descripteur, b"FontFile3")));
        if composite {
            p.table = octets(suit(doc, source, b"CIDToGIDMap")).unwrap_or_default();
        }
        if let Some(f) = fichier.filter(|_| !composite || p.identite) {
            p.dessin = p.ouvre(f);
        }
        p
    }

    fn largeurs_cid(&mut self, doc: &Document, w: &[Object]) {
        let v: Vec<&Object> = w.iter().filter_map(|o| doc.dereference(o).ok().map(|(_, o)| o)).collect();
        let mut i = 0;
        // des plages qui se recouvrent sans fin : un fichier abîmé
        let mut reste = 1_000_000u32;
        while i + 1 < v.len() && reste > 0 {
            let Some(premier) = reel(Some(v[i])) else { return };
            let premier = premier as u32;
            if let Ok(liste) = v[i + 1].as_array() {
                for (k, l) in liste.iter().enumerate() {
                    let Some(l) = reel(doc.dereference(l).ok().map(|(_, o)| o)) else { return };
                    self.largeurs.insert(premier.saturating_add(k as u32), l);
                }
                i += 2;
                continue;
            }
            let (Some(dernier), Some(l)) = (reel(Some(v[i + 1])), v.get(i + 2).and_then(|o| reel(Some(o)))) else { return };
            let dernier = (dernier as u32).min(0xffff);
            reste = reste.saturating_sub(dernier.saturating_sub(premier));
            for cid in premier..=dernier {
                self.largeurs.insert(cid, l);
            }
            i += 3;
        }
    }

    fn lit_codage(&mut self, doc: &Document, encodage: Option<&Object>) {
        let d = encodage.and_then(|o| o.as_dict().ok());
        let base = encodage.and_then(|o| o.as_name().ok()).or_else(|| suit(doc, d, b"BaseEncoding").and_then(|o| o.as_name().ok()));
        self.base = base.is_some();
        self.unicodes = codage(base.unwrap_or(b""));
        let mut code = 0i64;
        for o in suit(doc, d, b"Differences").and_then(|o| o.as_array().ok()).into_iter().flatten() {
            let Ok((_, o)) = doc.dereference(o) else { continue };
            if let Ok(nom) = o.as_name() {
                if let Ok(c) = u8::try_from(code) {
                    let nom = String::from_utf8_lossy(nom).into_owned();
                    self.unicodes[c as usize] = unicode_du_nom(&nom);
                    self.noms.insert(c, nom);
                }
                code += 1;
            } else if let Some(n) = reel(Some(o)) {
                code = n as i64;
            }
        }
    }

    /// Retient le fichier de police s'il se lit.
    fn ouvre(&mut self, f: Vec<u8>) -> Option<Dessin> {
        let sfnt = matches!(f.get(..4)?, b"\0\x01\0\0" | b"true" | b"OTTO" | b"ttcf");
        let recense = |t: &cff::Table| -> HashMap<u16, GlyphId> {
            (0..t.number_of_glyphs()).filter_map(|i| Some((t.glyph_cid(GlyphId(i))?, GlyphId(i)))).collect()
        };
        if sfnt {
            let face = Face::parse(&f, 0).ok()?;
            if let Some(t) = face.tables().cff {
                self.cids = recense(&t);
            }
            return Some(Dessin::Sfnt(f));
        }
        self.cids = recense(&cff::Table::parse(&f)?);
        Some(Dessin::Cff(f))
    }

    /// Les lettres du fichier se lisent.
    pub fn incorporee(&self) -> bool {
        self.dessin.is_some()
    }

    /// On sait au moins quel texte est écrit.
    pub fn lisible(&self) -> bool {
        self.incorporee() || !self.composite
    }

    pub fn codes(&self, octets: &[u8]) -> Vec<u32> {
        if self.composite {
            octets.chunks_exact(2).map(|p| u32::from(p[0]) << 8 | u32::from(p[1])).collect()
        } else {
            octets.iter().map(|&o| u32::from(o)).collect()
        }
    }

    /// L'avance d'un code, en cadratins.
    pub fn largeur(&self, code: u32) -> f64 {
        self.largeurs.get(&code).copied().unwrap_or(self.defaut) / 1000.0
    }

    /// La largeur d'une chaîne, 0 si le fichier ne la donne pas.
    pub fn largeur_de(&self, octets: &[u8]) -> f64 {
        if self.largeurs.is_empty() {
            return 0.0;
        }
        octets.iter().map(|&o| self.largeur(u32::from(o))).sum()
    }

    /// Le texte d'une police simple ; un code sans lettre donne une espace.
    pub fn texte(&self, octets: &[u8]) -> String {
        octets.iter().map(|&o| char::from_u32(self.unicodes[o as usize]).filter(|c| *c != '\0').unwrap_or(' ')).collect()
    }

    /// Chaque code a sa lettre.
    pub fn connus(&self, octets: &[u8]) -> bool {
        let lu = |o: &u8| self.unicodes[*o as usize] != 0;
        octets.iter().filter(|o| **o >= 32).all(lu) && octets.iter().any(lu)
    }

    fn par_composite(&self, code: u32) -> Option<GlyphId> {
        if !self.cids.is_empty() {
            return self.cids.get(&(code as u16)).copied().filter(|_| code != 0);
        }
        let rang = if self.table.is_empty() {
            code as u16
        } else {
            let i = 2 * code as usize;
            self.table.get(i..i + 2).map_or(0, |p| u16::from_be_bytes([p[0], p[1]]))
        };
        Some(GlyphId(rang)).filter(|g| g.0 != 0)
    }

    fn par_cff(&self, t: &cff::Table, code: u32) -> Option<GlyphId> {
        let caractere = self.unicodes[code as usize];
        let nom = self.noms.get(&(code as u8)).map(String::as_str);
        let nom = nom.or_else(|| self.base.then(|| noms().par_caractere.get(&caractere).copied()).flatten());
        match nom {
            Some(n) => t.glyph_index_by_name(n),
            // le codage que porte la police elle-même
            None => t.glyph_index(code as u8),
        }
        .filter(|g| g.0 != 0)
    }

    fn par_sfnt(&self, face: &Face, code: u32) -> Option<GlyphId> {
        let caractere = self.unicodes[code as usize];
        let tables: Vec<_> = face.tables().cmap.into_iter().flat_map(|c| c.subtables).collect();
        let cherche = |platef: PlatformId, codage: u16, c: u32| {
            tables
                .iter()
                .find(|t| t.platform_id == platef && t.encoding_id == codage)
                .and_then(|t| t.glyph_index(c))
                .filter(|g| g.0 != 0)
        };
        use PlatformId::{Macintosh, Unicode, Windows};
        let par_nom = || {
            (caractere != 0)
                .then(|| {
                    [(Windows, 1), (Windows, 10), (Unicode, 3), (Unicode, 4), (Unicode, 1), (Unicode, 0)]
                        .into_iter()
                        .find_map(|(p, e)| cherche(p, e, caractere))
                        .or_else(|| {
                            let lettre = char::from_u32(caractere)?.to_string();
                            let (o, _, perdu) = encoding_rs::MACINTOSH.encode(&lettre);
                            (!perdu).then(|| cherche(Macintosh, 0, u32::from(*o.first()?))).flatten()
                        })
                })
                .flatten()
                .or_else(|| face.glyph_index_by_name(self.noms.get(&(code as u8))?))
        };
        let par_code = || {
            [(Windows, 0, 0xf000), (Windows, 0, 0), (Macintosh, 0, 0), (Windows, 1, 0xf000), (Windows, 1, 0)]
                .into_iter()
                .find_map(|(p, e, base)| cherche(p, e, base + code))
        };
        // une police symbolique suit d'abord ses propres codes
        let trouve = if self.symbole || !self.code { par_code().or_else(par_nom) } else { par_nom().or_else(par_code) };
        trouve.or_else(|| (tables.is_empty() && code != 0).then_some(GlyphId(code as u16)))
    }

    /// Les contours d'un code, en cadratins, à `tolerance` cadratins.
    pub fn contours(&self, code: u32, tolerance: f64) -> Rc<Vec<Polyligne>> {
        let cle = (code, tolerance.to_bits());
        if let Some(c) = self.contours.borrow().get(&cle) {
            return c.clone();
        }
        let c = Rc::new(self.trace(code, tolerance).unwrap_or_default());
        self.contours.borrow_mut().insert(cle, c.clone());
        c
    }

    fn trace(&self, code: u32, tolerance: f64) -> Option<Vec<Polyligne>> {
        let trace_cff = |t: &cff::Table| {
            let unite = Some(f64::from(t.matrix().sx)).filter(|u| *u != 0.0).unwrap_or(0.001);
            let g = if self.composite { self.par_composite(code) } else { self.par_cff(t, code) }?;
            let mut crayon = Crayon::new(tolerance / unite);
            t.outline(g, &mut crayon).ok()?;
            Some((crayon, unite, 0.0))
        };
        let (mut crayon, unite, dx) = match self.dessin.as_ref()? {
            Dessin::Cff(f) => trace_cff(&cff::Table::parse(f)?)?,
            Dessin::Sfnt(f) => {
                let face = Face::parse(f, 0).ok()?;
                if let Some(t) = face.tables().cff {
                    trace_cff(&t)?
                } else {
                    let unite = 1.0 / f64::from(face.units_per_em());
                    let g = if self.composite { self.par_composite(code) } else { self.par_sfnt(&face, code) }?;
                    let mut crayon = Crayon::new(tolerance / unite);
                    face.outline_glyph(g, &mut crayon)?;
                    (crayon, unite, decalage(&face, g))
                }
            }
        };
        crayon.range();
        let mut c = std::mem::take(&mut crayon.contours);
        if dx != 0.0 {
            c.iter_mut().flatten().for_each(|p| p.0 += dx);
        }
        let mut c = contours_non_nuls(c);
        c.iter_mut().flatten().for_each(|p| *p = (p.0 * unite, p.1 * unite));
        Some(c)
    }
}

/// Retire toutes les occurrences d'un mot, casse ignorée ; dit s'il y était.
/// `sauf` : les débuts qui en font un autre mot (« Semibold »).
fn retire(texte: &mut String, mot: &str, sauf: &[&str]) -> bool {
    let (mut vu, mut depuis) = (false, 0);
    while let Some(i) = texte.to_ascii_lowercase()[depuis..].find(mot).map(|i| i + depuis) {
        if sauf.iter().any(|s| texte[..i].to_ascii_lowercase().ends_with(s)) {
            depuis = i + mot.len();
        } else {
            texte.replace_range(i..i + mot.len(), "");
            vu = true;
        }
    }
    vu
}

/// Le nom d'un PDF tel que Windows l'écrit : `ABCDEF+Arial-BoldMT` →
/// `Arial Bold`, `CenturyGothic,Italic` → `Century Gothic Italic`.
fn nettoie_nom(nom: &str) -> String {
    let o = nom.as_bytes();
    let sous = o.len() > 7 && o[6] == b'+' && o[..6].iter().any(u8::is_ascii_uppercase) && !o[..6].iter().any(u8::is_ascii_lowercase);
    let nom = if sous && nom.is_char_boundary(7) { &nom[7..] } else { nom }.replace(',', "-");
    let (mut famille, style) = nom.split_once('-').unwrap_or((&nom, ""));
    for fin in ["PSMT", "PS", "MT"] {
        famille = famille.strip_suffix(fin).unwrap_or(famille);
    }
    let famille = match famille.replace(' ', "").to_lowercase().as_str() {
        "times" | "timesnewroman" => "Times New Roman".to_string(),
        "helvetica" | "arial" => "Arial".to_string(),
        "courier" | "couriernew" => "Courier New".to_string(),
        _ => {
            let mut out = String::new();
            let mut avant = ' ';
            for c in famille.chars() {
                if avant.is_ascii_lowercase() && c.is_ascii_uppercase() {
                    out.push(' ');
                }
                out.push(c);
                avant = c;
            }
            out
        }
    };
    let mut reste = style.strip_suffix("MT").unwrap_or(style).to_string();
    let gras = retire(&mut reste, "bold", &["semi", "demi"]);
    let penche = retire(&mut reste, "italic", &[]) | retire(&mut reste, "oblique", &[]);
    for mot in ["roman", "regular", "normal"] {
        retire(&mut reste, mot, &[]);
    }
    let reste = reste.replace('-', " ");
    let mut mots = vec![famille.as_str()];
    mots.extend(reste.split_whitespace());
    mots.extend(gras.then_some("Bold"));
    mots.extend(penche.then_some("Italic"));
    mots.join(" ")
}

#[cfg(test)]
mod tests {
    use super::{codage, nettoie_nom, unicode_du_nom};

    #[test]
    fn noms_de_polices() {
        for (pdf, attendu) in [
            ("ABCDEF+Arial-BoldMT", "Arial Bold"),
            ("TimesNewRomanPS-BoldItalicMT", "Times New Roman Bold Italic"),
            ("Times-Roman", "Times New Roman"),
            ("Helvetica-BoldOblique", "Arial Bold Italic"),
            ("CenturyGothic,Italic", "Century Gothic Italic"),
            ("SegoeUI-Semibold", "Segoe UI Semibold"),
        ] {
            assert_eq!(nettoie_nom(pdf), attendu);
        }
    }

    #[test]
    fn noms_de_glyphes() {
        assert_eq!(unicode_du_nom("eacute"), 0xe9);
        assert_eq!(unicode_du_nom("uni20AC.alt"), 0x20ac);
        assert_eq!(unicode_du_nom("g44"), 0);
        assert_eq!((codage(b"")[39], codage(b"WinAnsiEncoding")[128], codage(b"MacRomanEncoding")[142]), (0x2019, 0x20ac, 0xe9));
    }
}
