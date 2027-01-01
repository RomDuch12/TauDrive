//! Texte en contours, et choix de la police. Portage de `textvec.py` et
//! `fontmap.py`.
//!
//! La taille d'un texte est sa **hauteur de capitale** ; un SVG ou un PDF
//! donnent un cadratin : voir `rapport_cadratin`.

use crate::geom::{bornes, contours_non_nuls, cubique, racine, se_touchent, Point, Polyligne};
use crate::registre::{self, Ruche};
use crate::{Erreur, Resultat};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
use ttf_parser::{Face, GlyphId, OutlineBuilder, PlatformId};

const DOSSIER: &str = "C:/Windows/Fonts";
const DEFAUTS: [&str; 5] = ["arial.ttf", "segoeui.ttf", "calibri.ttf", "consola.ttf", "DejaVuSans.ttf"];
const SUFFIXES: [&str; 4] = ["ttf", "otf", "ttc", "otc"];
/// Les réglages de TauDrive, partagés : polices ajoutées, substitutions.
const REGLAGES: &str = r"Software\Cielle\TauDrive\polices";

const ALIAS: [(&str, &str); 14] = [
    ("arial", "Arial"),
    ("helvetica", "Arial"),
    ("arialmt", "Arial"),
    ("times new roman", "Times New Roman"),
    ("times", "Times New Roman"),
    ("timesnewromanpsmt", "Times New Roman"),
    ("courier new", "Courier New"),
    ("courier", "Courier New"),
    ("couriernewpsmt", "Courier New"),
    ("calibri", "Calibri"),
    ("segoe ui", "Segoe UI"),
    ("verdana", "Verdana"),
    ("tahoma", "Tahoma"),
    ("georgia", "Georgia"),
];

fn suffixe(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// `(chemin, rang)` d'une désignation : `msgothic.ttc#2`.
fn designation(spec: &str) -> (&str, u32) {
    if let Some((chemin, rang)) = spec.rsplit_once('#') {
        if let Ok(n) = rang.parse() {
            return (chemin, n);
        }
    }
    (spec, 0)
}

// --- la liste des polices du poste -----------------------------------------

fn u16be(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?)))
}

fn u32be(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn morceau(f: &mut std::fs::File, ou: u64, taille: usize) -> Option<Vec<u8>> {
    let mut v = vec![0; taille];
    f.seek(SeekFrom::Start(ou)).ok()?;
    f.read_exact(&mut v).ok()?;
    Some(v)
}

/// Le nom complet d'une face, à défaut sa famille, dans la table `name`.
/// Seule cette table est lue : la liste du poste se fait sans charger des
/// centaines de mégaoctets.
fn nom_face(f: &mut std::fs::File, debut: u64) -> Option<String> {
    let entete = morceau(f, debut, 12)?;
    let nb = u16be(&entete, 4)? as usize;
    let tables = morceau(f, debut + 12, nb * 16)?;
    let t = tables.chunks(16).find(|t| &t[..4] == b"name")?;
    let (ou, taille) = (u32be(t, 8)?, u32be(t, 12)?);
    let table = morceau(f, u64::from(ou), taille.min(4 << 20) as usize)?;
    let (nb, base) = (u16be(&table, 2)? as usize, u16be(&table, 4)? as usize);
    let mut meilleur = String::new();
    for i in 0..nb {
        let e = 6 + i * 12;
        let id = u16be(&table, e + 6)?;
        if id != 4 && id != 1 {
            continue;
        }
        let (platef, codage) = (u16be(&table, e)?, u16be(&table, e + 2)?);
        let (l, o) = (u16be(&table, e + 8)? as usize, u16be(&table, e + 10)? as usize);
        let Some(brut) = table.get(base + o..base + o + l) else { continue };
        let Some(nom) = decode_nom(platef, codage, brut) else { continue };
        let nom = nom.trim().to_string();
        if !nom.is_empty() && (meilleur.is_empty() || id == 4) {
            meilleur = nom;
            if id == 4 {
                break;
            }
        }
    }
    Some(meilleur)
}

fn decode_nom(platef: u32, codage: u32, brut: &[u8]) -> Option<String> {
    use encoding_rs::*;
    let codec = match (platef, codage) {
        (1, 0) => MACINTOSH,
        (1, 1) | (3, 2) => SHIFT_JIS,
        (1, 2) | (3, 4) => BIG5,
        (1, 3) | (3, 5) => EUC_KR,
        (1, 25) | (3, 3) => GBK,
        (1, _) => return None,
        _ => {
            let mots: Vec<u16> = brut.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            return String::from_utf16(&mots).ok();
        }
    };
    codec.decode_without_bom_handling_and_without_replacement(brut).map(|c| c.into_owned())
}

/// Les faces d'un fichier : `(nom, désignation)`.
fn faces(chemin: &Path) -> Vec<(String, String)> {
    let base = chemin.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let texte = chemin.to_string_lossy().into_owned();
    let seule = |nom: Option<String>| vec![(nom.filter(|n| !n.is_empty()).unwrap_or(base.clone()), texte.clone())];
    let Ok(mut f) = std::fs::File::open(chemin) else {
        return seule(None);
    };
    if !matches!(suffixe(chemin).as_str(), "ttc" | "otc") {
        return seule(nom_face(&mut f, 0));
    }
    let rangs = (|| {
        let tete = morceau(&mut f, 0, 12)?;
        let nb = (&tete[..4] == b"ttcf").then(|| u32be(&tete, 8))??;
        let table = morceau(&mut f, 12, nb.min(256) as usize * 4)?;
        Some(table.chunks(4).filter_map(|c| u32be(c, 0)).collect::<Vec<_>>())
    })();
    match rangs {
        None => seule(nom_face(&mut f, 0)),
        Some(rangs) => rangs
            .into_iter()
            .enumerate()
            .map(|(i, debut)| {
                let nom = nom_face(&mut f, u64::from(debut)).filter(|n| !n.is_empty());
                let spec = if i == 0 { texte.clone() } else { format!("{texte}#{i}") };
                (nom.unwrap_or_else(|| format!("{base} {}", i + 1)), spec)
            })
            .collect(),
    }
}

fn recense() -> Vec<(String, String)> {
    let mut fichiers: Vec<PathBuf> = Vec::new();
    let mut vus = HashSet::new();
    // `existe` en dernier : c'est un accès au disque, et le registre redit
    // presque tout ce que les dossiers ont déjà donné
    let mut retenir = |p: PathBuf, existe: bool| {
        if SUFFIXES.contains(&suffixe(&p).as_str())
            && vus.insert(p.to_string_lossy().replace('/', "\\").to_lowercase())
            && (existe || p.is_file())
        {
            fichiers.push(p);
        }
    };
    let mut dossiers = vec![PathBuf::from(r"C:\Windows\Fonts")];
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|l| !l.is_empty()) {
        dossiers.push(PathBuf::from(local).join(r"Microsoft\Windows\Fonts"));
    }
    for d in dossiers {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            retenir(e.path(), e.file_type().is_ok_and(|t| t.is_file()));
        }
    }
    for ruche in [Ruche::Machine, Ruche::Utilisateur] {
        for v in registre::valeurs(ruche, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts") {
            let p = PathBuf::from(&v);
            retenir(if p.is_absolute() { p } else { Path::new(r"C:\Windows\Fonts").join(p) }, false);
        }
    }
    for v in registre::lire(Ruche::Utilisateur, REGLAGES, "fichiers") {
        retenir(PathBuf::from(v), false);
    }
    let mut noms = HashSet::new();
    // des centaines de fichiers à ouvrir : répartis, mais rendus dans l'ordre
    let fils = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let lot = fichiers.len().div_ceil(fils).max(1);
    let lus: Vec<(String, String)> = std::thread::scope(|s| {
        let lots: Vec<_> =
            fichiers.chunks(lot).map(|l| s.spawn(move || l.iter().flat_map(|f| faces(f)).collect::<Vec<_>>())).collect();
        lots.into_iter().flat_map(|l| l.join().unwrap_or_default()).collect()
    });
    let mut liste: Vec<(String, String)> = lus.into_iter().filter(|(nom, _)| noms.insert(nom.clone())).collect();
    liste.sort_by_cached_key(|(nom, _)| nom.to_lowercase());
    liste
}

// --- une police ouverte ----------------------------------------------------

/// Glyphe et tolérance → contours.
type Glyphes = HashMap<(u16, u64), Rc<Vec<Polyligne>>>;

struct Police {
    face: Face<'static>,
    upem: f64,
    /// Rang de la table de caractères retenue dans `cmap`.
    table: Option<u16>,
    /// Hauteur de capitale mesurée sur le dessin ; 0 si introuvable.
    capitale: f64,
    glyphes: RefCell<Glyphes>,
    /// Rangs des lookups de crénage de `GPOS` ; rien si la police n'en a pas.
    crenage: Option<Vec<u16>>,
    /// Les tables `kern` lisibles, pour une police sans `GPOS`.
    vieux: Vec<ttf_parser::kern::Subtable0<'static>>,
    paires: RefCell<HashMap<(u16, u16), f64>>,
}

/// Les lookups du trait `kern`, pour l'écriture latine.
fn lookups_crenage(face: &Face) -> Option<Vec<u16>> {
    let t = face.tables().gpos?;
    let langue = [b"latn", b"DFLT", b"dflt"]
        .iter()
        .find_map(|n| t.scripts.find(ttf_parser::Tag::from_bytes(n)))?
        .default_language?;
    let traits: Vec<_> = langue
        .feature_indices
        .into_iter()
        .filter_map(|i| t.features.get(i))
        .filter(|f| f.tag == ttf_parser::Tag::from_bytes(b"kern"))
        .collect();
    if traits.is_empty() {
        return None;
    }
    let mut rangs: Vec<u16> = traits.iter().flat_map(|f| f.lookup_indices).collect();
    rangs.sort_unstable();
    rangs.dedup();
    Some(rangs)
}

/// Les tables `kern` horizontales, si leurs paires sont dans l'ordre : un
/// navigateur les cherche par dichotomie et ne tire rien des autres.
fn vieux_crenage(face: &Face<'static>) -> Vec<ttf_parser::kern::Subtable0<'static>> {
    let Some(t) = face.tables().kern else { return Vec::new() };
    t.subtables
        .into_iter()
        .filter(|s| s.horizontal && !s.variable && !s.has_cross_stream)
        .filter_map(|s| match s.format {
            ttf_parser::kern::Format::Format0(t) => Some(t),
            _ => None,
        })
        .filter(|t| t.pairs.into_iter().zip(t.pairs.into_iter().skip(1)).all(|(a, b)| a.pair <= b.pair))
        .collect()
}

/// Ce qu'une sous-table dit d'une paire ; rien : à la suivante de le dire.
fn paire_gpos(s: &PositioningSubtable, a: GlyphId, b: GlyphId) -> Option<f64> {
    let PositioningSubtable::Pair(p) = s else { return None };
    let (premier, _) = match p {
        PairAdjustment::Format1 { coverage, sets } => sets.get(coverage.get(a)?)?.get(b)?,
        PairAdjustment::Format2 { coverage, classes, matrix } => {
            coverage.get(a)?;
            // classe 0 : « tous les autres », la suite a son mot à dire
            let c2 = classes.1.get(b);
            matrix.get((classes.0.get(a), c2)).filter(|_| c2 != 0)?
        }
    };
    Some(f64::from(premier.x_advance))
}

pub(crate) struct Crayon {
    pub(crate) contours: Vec<Polyligne>,
    courant: Polyligne,
    tolerance: f64,
}

impl Crayon {
    pub(crate) fn new(tolerance: f64) -> Self {
        Crayon { contours: Vec::new(), courant: Vec::new(), tolerance }
    }

    pub(crate) fn range(&mut self) {
        let c = std::mem::take(&mut self.courant);
        // un contour réduit à un point (l'espace de certaines polices) ne
        // dessine rien
        if c.len() > 2 && c.iter().any(|p| *p != c[0]) {
            self.contours.push(c);
        }
    }

    fn courbe(&mut self, p1: Point, p2: Point, p3: Point) {
        let p0 = *self.courant.last().unwrap_or(&p1);
        self.courant.extend(cubique(p0, p1, p2, p3, self.tolerance));
    }
}

fn pt(x: f32, y: f32) -> Point {
    (f64::from(x), f64::from(y))
}

/// Une quadratique s'élève exactement en cubique.
pub fn eleve(p0: Point, q: Point, p3: Point) -> (Point, Point) {
    const K: f64 = 2.0 / 3.0;
    ((p0.0 + K * (q.0 - p0.0), p0.1 + K * (q.1 - p0.1)), (p3.0 + K * (q.0 - p3.0), p3.1 + K * (q.1 - p3.1)))
}

impl OutlineBuilder for Crayon {
    fn move_to(&mut self, x: f32, y: f32) {
        self.range();
        self.courant = vec![pt(x, y)];
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.courant.push(pt(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p0 = *self.courant.last().unwrap_or(&pt(x1, y1));
        let (a, b) = eleve(p0, pt(x1, y1), pt(x, y));
        self.courbe(a, b, pt(x, y));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.courbe(pt(x1, y1), pt(x2, y2), pt(x, y));
    }
    fn close(&mut self) {
        if let (Some(&a), Some(&b)) = (self.courant.first(), self.courant.last()) {
            if a != b {
                self.courant.push(a);
            }
        }
        self.range();
    }
}

/// Le plus haut point d'un glyphe, extrêmes des courbes compris.
struct Sommet {
    p: Point,
    y: f64,
}

impl Sommet {
    fn cub(&mut self, a: Point, b: Point, c: Point) {
        let (y0, y1, y2, y3) = (self.p.1, a.1, b.1, c.1);
        let (k3, k2, k1) = (y3 - 3.0 * y2 + 3.0 * y1 - y0, 3.0 * (y2 - 2.0 * y1 + y0), 3.0 * (y1 - y0));
        let (qa, qb) = (3.0 * k3, 2.0 * k2);
        let mut racines = Vec::new();
        if qa.abs() < 1e-9 {
            if qb.abs() > 1e-12 {
                racines.push(-k1 / qb);
            }
        } else {
            let d = qb * qb - 4.0 * qa * k1;
            if d >= 0.0 {
                racines.extend([(-qb + d.sqrt()) / (2.0 * qa), (-qb - d.sqrt()) / (2.0 * qa)]);
            }
        }
        for t in racines.into_iter().filter(|t| (0.0..=1.0).contains(t)) {
            self.y = self.y.max(((k3 * t + k2) * t + k1) * t + y0);
        }
        self.pose(c);
    }
    fn pose(&mut self, p: Point) {
        self.p = p;
        self.y = self.y.max(p.1);
    }
}

impl OutlineBuilder for Sommet {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pose(pt(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.pose(pt(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b) = eleve(self.p, pt(x1, y1), pt(x, y));
        self.cub(a, b, pt(x, y));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.cub(pt(x1, y1), pt(x2, y2), pt(x, y));
    }
    fn close(&mut self) {}
}

/// La table de caractères, **table symbole comprise** (Wingdings, AIGDT…).
fn table_caracteres(face: &Face) -> Option<u16> {
    let cmap = face.tables().cmap?;
    let numero = |p: PlatformId| match p {
        PlatformId::Unicode => 0,
        PlatformId::Macintosh => 1,
        PlatformId::Iso => 2,
        PlatformId::Windows => 3,
        PlatformId::Custom => 4,
    };
    let tables: Vec<(u16, u16)> = cmap.subtables.into_iter().map(|s| (numero(s.platform_id), s.encoding_id)).collect();
    [(3, 10), (3, 1), (0, 6), (0, 4), (0, 3), (0, 2), (0, 1), (0, 0), (3, 0), (1, 0)]
        .iter()
        .find_map(|v| tables.iter().position(|t| t == v))
        .or((!tables.is_empty()).then_some(0))
        .map(|i| i as u16)
}

/// Le bord gauche qu'un glyphe TrueType **déclare**, et non celui de son
/// dessin : c'est lui que l'approche suppose.
fn bord_gauche(face: &Face, g: GlyphId) -> Option<i16> {
    let brut = face.raw_face();
    let table = |nom: &[u8; 4]| brut.table(ttf_parser::Tag::from_bytes(nom));
    let (loca, glyf, i) = (table(b"loca")?, table(b"glyf")?, usize::from(g.0));
    let lit = |i: usize| match face.tables().head.index_to_location_format {
        ttf_parser::head::IndexToLocationFormat::Short => {
            loca.get(2 * i..2 * i + 2).map(|o| 2 * usize::from(u16::from_be_bytes([o[0], o[1]])))
        }
        ttf_parser::head::IndexToLocationFormat::Long => {
            loca.get(4 * i..4 * i + 4).map(|o| u32::from_be_bytes([o[0], o[1], o[2], o[3]]) as usize)
        }
    };
    let (debut, fin) = (lit(i)?, lit(i + 1)?);
    let entete = glyf.get(debut..fin)?.get(..4)?;
    // une lettre accentuée prend les mesures de sa lettre de base
    let composee = i16::from_be_bytes([entete[0], entete[1]]) < 0;
    (!composee).then(|| i16::from_be_bytes([entete[2], entete[3]]))
}

/// En TrueType, un glyphe se cale sur son approche gauche déclarée, et non
/// sur l'origine de son dessin.
pub(crate) fn decalage(face: &Face, g: GlyphId) -> f64 {
    // une table plus courte que promis ne dit plus rien de sûr : la lettre
    // reste où elle est dessinée
    let (longues, lettres) = (usize::from(face.tables().hhea.number_of_metrics), usize::from(face.number_of_glyphs()));
    let taille = face.raw_face().table(ttf_parser::Tag::from_bytes(b"hmtx")).map_or(0, <[u8]>::len);
    if taille < 4 * longues.min(lettres) + 2 * lettres.saturating_sub(longues) {
        return 0.0;
    }
    bord_gauche(face, g).zip(face.glyph_hor_side_bearing(g)).map_or(0.0, |(x, l)| f64::from(l) - f64::from(x))
}

impl Police {
    fn ouvrir(spec: &str) -> Option<Police> {
        let (chemin, rang) = designation(spec);
        // une poignée de polices par conversion : elles vivent autant que
        // le programme
        let octets: &'static [u8] = Box::leak(std::fs::read(chemin).ok()?.into_boxed_slice());
        let face = Face::parse(octets, rang).ok()?;
        let mut p = Police {
            upem: f64::from(face.units_per_em()),
            table: table_caracteres(&face),
            crenage: lookups_crenage(&face),
            vieux: vieux_crenage(&face),
            paires: RefCell::default(),
            face,
            capitale: 0.0,
            glyphes: RefCell::default(),
        };
        p.capitale = p.mesure_capitale();
        Some(p)
    }

    fn cherche(&self, code: u32) -> Option<GlyphId> {
        let t = self.face.tables().cmap?.subtables.get(self.table?)?;
        t.glyph_index(code).filter(|g| g.0 != 0)
    }

    fn glyphe(&self, c: char) -> Option<GlyphId> {
        self.cherche(c as u32).or_else(|| self.cherche(0xF000 + c as u32))
    }

    fn mesure_capitale(&self) -> f64 {
        for c in "HIEXTZ".chars() {
            // sans la zone privée : une police de symboles n'a pas de
            // capitales, et se cale sur sa hauteur déclarée
            let Some(g) = self.cherche(c as u32) else { continue };
            let mut s = Sommet { p: (0.0, 0.0), y: f64::NEG_INFINITY };
            if self.face.outline_glyph(g, &mut s).is_some() && s.y > 0.0 {
                return s.y;
            }
        }
        0.0
    }

    /// La hauteur de capitale déclarée, sinon mesurée.
    fn hauteur(&self) -> Option<f64> {
        self.face
            .capital_height()
            .filter(|&c| c > 0)
            .map(f64::from)
            .or((self.capitale > 0.0).then_some(self.capitale))
    }

    fn echelle(&self, taille: f64) -> f64 {
        taille / self.hauteur().unwrap_or_else(|| f64::from(self.face.ascender()))
    }

    /// Rapprochement de deux glyphes voisins, en unités de la police.
    fn crenage(&self, a: Option<GlyphId>, b: Option<GlyphId>) -> f64 {
        let (Some(a), Some(b)) = (a, b) else { return 0.0 };
        *self.paires.borrow_mut().entry((a.0, b.0)).or_insert_with(|| {
            if let (Some(rangs), Some(t)) = (&self.crenage, self.face.tables().gpos) {
                return rangs
                    .iter()
                    .filter_map(|&n| t.lookups.get(n))
                    .filter_map(|l| {
                        (0..l.subtables.len())
                            .filter_map(|i| l.subtables.get::<PositioningSubtable>(i))
                            .find_map(|s| paire_gpos(&s, a, b))
                    })
                    .sum();
            }
            self.vieux.iter().filter_map(|t| t.glyphs_kerning(a, b)).map(f64::from).sum()
        })
    }

    fn avance(&self, g: GlyphId) -> f64 {
        self.face.glyph_hor_advance(g).map_or(self.upem * 0.3, f64::from)
    }

    fn contours(&self, g: GlyphId, tolerance: f64) -> Rc<Vec<Polyligne>> {
        let cle = (g.0, tolerance.to_bits());
        if let Some(c) = self.glyphes.borrow().get(&cle) {
            return c.clone();
        }
        let mut crayon = Crayon::new(tolerance);
        self.face.outline_glyph(g, &mut crayon);
        crayon.range();
        let dx = decalage(&self.face, g);
        if dx != 0.0 {
            crayon.contours.iter_mut().flatten().for_each(|p| p.0 += dx);
        }
        // une police se remplit en non nul : les traits superposés d'une
        // police variable ne doivent pas se graver en trous
        let c = Rc::new(contours_non_nuls(crayon.contours));
        self.glyphes.borrow_mut().insert(cle, c.clone());
        c
    }
}

// --- le poste --------------------------------------------------------------

/// Les polices du poste, chargées à la demande et gardées.
#[derive(Default)]
pub struct Polices {
    liste: Option<Vec<(String, String)>>,
    ouvertes: HashMap<String, Rc<Police>>,
    resolues: HashMap<String, (String, bool)>,
}

impl Polices {
    pub fn new() -> Self {
        Self::default()
    }

    /// Toutes les polices du poste : `(nom, désignation)`, triées.
    pub fn liste(&mut self) -> &[(String, String)] {
        self.liste.get_or_insert_with(recense)
    }

    pub fn defaut() -> Resultat<String> {
        DEFAUTS
            .iter()
            .map(|n| Path::new(DOSSIER).join(n))
            .find(|p| p.exists())
            .map(|p| p.to_string_lossy().into_owned())
            .ok_or_else(|| Erreur::new("aucune police par défaut trouvée dans C:/Windows/Fonts"))
    }

    fn par_famille(&mut self, nom: &str) -> Option<String> {
        let cible = nom.trim().to_lowercase().replace(',', " ");
        if cible == "standard" {
            return None; // le style par défaut d'un DXF, pas une police
        }
        // le nom même ; sinon la famille la plus longue par laquelle il
        // commence ; sinon la première qui commence comme lui
        let (mut debut, mut suite): ((usize, Option<&String>), Option<&String>) = ((0, None), None);
        for (famille, chemin) in self.liste() {
            let f = famille.trim().to_lowercase();
            if f == cible {
                return Some(chemin.clone());
            }
            if cible.starts_with(&f) && f.chars().count() > debut.0 {
                debut = (f.chars().count(), Some(chemin));
            } else if suite.is_none() && f.starts_with(&cible) {
                suite = Some(chemin);
            }
        }
        debut.1.or(suite).cloned()
    }

    /// La police d'un nom déclaré, et si c'est bien elle : substitution
    /// mémorisée par TauDrive, nom installé, alias courant, puis défaut.
    pub fn resoudre(&mut self, nom: &str) -> Resultat<(String, bool)> {
        self.variante(nom, "")
    }

    /// De même, dans sa variante ` Bold` ou ` Italic` si elle est installée.
    pub fn variante(&mut self, nom: &str, graisse: &str) -> Resultat<(String, bool)> {
        let nom = nom.trim();
        if nom.is_empty() {
            return Ok((Self::defaut()?, false));
        }
        let complet = format!("{nom}{graisse}");
        if let Some(r) = self.resolues.get(&complet) {
            return Ok(r.clone());
        }
        let bas = nom.to_lowercase();
        let souvenir = registre::lire(Ruche::Utilisateur, &format!(r"{REGLAGES}\substitution"), &bas);
        let trouve = souvenir
            .into_iter()
            .next()
            .filter(|s| !s.is_empty())
            .or_else(|| self.par_famille(&complet))
            .or_else(|| ALIAS.iter().find(|a| a.0 == bas).and_then(|a| self.par_famille(&format!("{}{graisse}", a.1))));
        let r = match trouve {
            Some(chemin) => (chemin, true),
            None => (Self::defaut()?, false),
        };
        self.resolues.insert(complet, r.clone());
        Ok(r)
    }

    fn police(&mut self, spec: &str) -> Resultat<Rc<Police>> {
        if let Some(p) = self.ouvertes.get(spec) {
            return Ok(p.clone());
        }
        let p = match Police::ouvrir(spec) {
            Some(p) => Rc::new(p),
            None => {
                let defaut = Self::defaut()?;
                if defaut == spec {
                    return Err(Erreur::new("police par défaut illisible"));
                }
                self.police(&defaut)?
            }
        };
        self.ouvertes.insert(spec.to_string(), p.clone());
        Ok(p)
    }

    /// Hauteur de capitale rapportée au cadratin.
    pub fn rapport_cadratin(&mut self, spec: &str) -> Resultat<f64> {
        let p = self.police(spec)?;
        Ok(p.hauteur().filter(|_| p.upem > 0.0).map_or(0.7, |c| c / p.upem))
    }

    /// Rapprochement (négatif) ou écart entre deux caractères voisins.
    pub fn crenage(&mut self, a: char, b: char, taille: f64, spec: &str) -> Resultat<f64> {
        let p = self.police(spec)?;
        Ok(p.crenage(p.glyphe(a), p.glyphe(b)) * p.echelle(taille))
    }

    /// Largeur d'avance d'une ligne. `serre` : selon les paires de la police.
    pub fn largeur(&mut self, texte: &str, taille: f64, spec: &str, serre: bool) -> Resultat<f64> {
        if texte.is_empty() {
            return Ok(0.0);
        }
        let p = self.police(spec)?;
        let (mut total, mut avant) = (0.0, None);
        for g in texte.chars().map(|c| p.glyphe(c)) {
            if serre {
                total += p.crenage(avant, g);
            }
            avant = g;
            total += g.map_or(p.upem * 0.3, |g| p.avance(g));
        }
        Ok(total * p.echelle(taille))
    }

    /// Contours d'une ligne, sur sa ligne de base, début en x = 0.
    pub fn contours(
        &mut self,
        texte: &str,
        taille: f64,
        spec: &str,
        tolerance: f64,
        serre: bool,
    ) -> Resultat<Vec<Polyligne>> {
        if texte.is_empty() || !(taille > 0.0) {
            return Ok(Vec::new());
        }
        let p = self.police(spec)?;
        let echelle = p.echelle(taille);
        let tol = (tolerance / echelle).max(1e-3);
        let mut x = 0.0;
        let mut glyphes = Vec::new();
        let mut avant = None;
        for c in texte.chars() {
            let trouve = p.glyphe(c);
            if serre {
                x += p.crenage(avant, trouve);
            }
            avant = trouve;
            let Some(g) = trouve else {
                x += p.upem * 0.3; // caractère absent : espace
                continue;
            };
            glyphes.push(
                p.contours(g, tol)
                    .iter()
                    .map(|c| c.iter().map(|&(px, py)| ((px + x) * echelle, py * echelle)).collect())
                    .collect::<Vec<Polyligne>>(),
            );
            x += p.avance(g);
        }
        Ok(lier(glyphes))
    }
}

/// Fond en une seule matière les lettres qui se chevauchent (scripts).
pub(crate) fn lier(mut glyphes: Vec<Vec<Polyligne>>) -> Vec<Polyligne> {
    let boites: Vec<_> = glyphes.iter().map(bornes).collect();
    let mut parent: Vec<usize> = (0..glyphes.len()).collect();
    let mut ordre: Vec<(usize, crate::geom::Boite)> =
        boites.iter().enumerate().filter_map(|(i, b)| b.map(|b| (i, b))).collect();
    ordre.sort_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
    for (n, &(i, bi)) in ordre.iter().enumerate() {
        for &(j, bj) in &ordre[n + 1..] {
            if bj.0 > bi.2 {
                break;
            }
            if bj.1 > bi.3 || bj.3 < bi.1 || racine(&mut parent, i) == racine(&mut parent, j) {
                continue;
            }
            if se_touchent(&glyphes[i], &glyphes[j]) {
                let (ri, rj) = (racine(&mut parent, i), racine(&mut parent, j));
                parent[rj] = ri;
            }
        }
    }
    let mut paquets: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..glyphes.len() {
        paquets.entry(racine(&mut parent, i)).or_default().push(i);
    }
    let mut sortie = Vec::new();
    for i in 0..glyphes.len() {
        let Some(membres) = paquets.remove(&racine(&mut parent, i)) else { continue };
        let seul = membres.len() == 1;
        let tout: Vec<Polyligne> = membres.into_iter().flat_map(|m| std::mem::take(&mut glyphes[m])).collect();
        sortie.extend(if seul { tout } else { contours_non_nuls(tout) });
    }
    sortie
}
