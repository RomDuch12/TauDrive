//! Écriture DXF, EPS, AI, SVG et PDF. Portage de `vecexport.py` : mêmes
//! fichiers, à la date près.

use crate::geom::{bornes, Boite, Point, Polyligne};
use crate::nombres::repr;
use crate::rapport::Calques;
use crate::{Erreur, Resultat};
use std::collections::HashSet;
use std::fmt::Write;

/// Clé, libellé : les formats de sortie, dans l'ordre du menu.
pub const CIBLES: [(&str, &str); 5] =
    [("dxf", "DXF"), ("ai", "Illustrator"), ("svg", "SVG"), ("eps", "PostScript"), ("pdf", "PDF")];

const MM_PT: f64 = 72.0 / 25.4;
const MODELE: &str = include_str!("modele.dxf");
/// Premier identifiant libre du modèle — voir `outils/modele_dxf.py`.
const LIBRE: usize = 0x8A;

/// Date et heure locales, jour julien compris.
struct Quand {
    a: u16,
    mo: u16,
    j: u16,
    h: u16,
    mi: u16,
    s: u16,
    ms: u16,
}

impl Quand {
    fn maintenant() -> Quand {
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        // SAFETY: Windows remplit la structure, valide pour l'appel.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        Quand { a: t.wYear, mo: t.wMonth, j: t.wDay, h: t.wHour, mi: t.wMinute, s: t.wSecond, ms: t.wMilliseconds }
    }
    fn minute(&self) -> String {
        format!("{:04}-{:02}-{:02} {:02}:{:02}", self.a, self.mo, self.j, self.h, self.mi)
    }
    fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}", self.a, self.mo, self.j, self.h, self.mi, self.s, self.ms)
    }
    fn julien(&self) -> f64 {
        let y = f64::from(self.a) + (f64::from(self.mo) - 2.85) / 12.0;
        let a = (367.0 * y).floor() - 1.75 * y.floor() + f64::from(self.j);
        let b = a.floor() - 0.75 * (y / 100.0).floor();
        let s = f64::from(self.h) * 3600.0 + f64::from(self.mi) * 60.0 + f64::from(self.s);
        b.floor() + 1_721_115.0 + s / 86400.0
    }
}

fn guid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let h = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let (a, b) = (h(), h());
    format!(
        "{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}",
        a >> 32,
        a >> 16 & 0xffff,
        a & 0xfff,
        b >> 48 & 0x3fff | 0x8000,
        b & 0xffff_ffff_ffff
    )
}

/// Les points à écrire, et si le contour se referme.
fn ouvre(p: &Polyligne, tol: f64) -> (&[Point], bool) {
    let (a, b) = (p[0], p[p.len() - 1]);
    let ferme = (a.0 - b.0).abs() < tol && (a.1 - b.1).abs() < tol;
    (if ferme { &p[..p.len() - 1] } else { p }, ferme)
}

fn ascii(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            '(' => '[',
            ')' => ']',
            c if c.is_ascii() => c,
            _ => '?',
        })
        .filter(|c| (' '..='~').contains(c))
        .collect()
}

/// Nom de calque sûr : le DXF n'accepte pas tout.
pub fn nom_calque(brut: &str) -> String {
    let propre: String = brut.chars().map(|c| if "<>/\\\":;?*|='`".contains(c) { '_' } else { c }).collect();
    let nom: String = propre.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(31).collect();
    if nom.is_empty() {
        "forme".into()
    } else {
        nom
    }
}

fn cp1252(t: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.len());
    for c in t.chars() {
        if c.is_ascii() {
            out.push(c as u8);
            continue;
        }
        let mut tampon = [0; 4];
        let (o, _, perdu) = encoding_rs::WINDOWS_1252.encode(c.encode_utf8(&mut tampon));
        if perdu {
            out.extend(format!("\\U+{:04x}", c as u32).bytes());
        } else {
            out.extend(o.iter());
        }
    }
    out
}

pub fn dxf(couches: &Calques) -> Vec<u8> {
    let quand = Quand::maintenant();
    let mut id = LIBRE;
    let mut suivant = || {
        id += 1;
        id - 1
    };
    let (mut calques, mut traces) = (String::new(), String::new());
    let mut connus: HashSet<String> = HashSet::from(["0".into(), "defpoints".into()]);
    for (nom, polys) in couches {
        if connus.insert(nom.to_lowercase()) {
            let h = suivant();
            let _ = write!(
                calques,
                "  0\nLAYER\n  5\n{h:X}\n330\n1\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n  2\n{nom}\n \
                 70\n0\n 62\n7\n  6\nContinuous\n370\n-3\n390\n13\n"
            );
        }
        for p in polys.iter().filter(|p| p.len() >= 2) {
            let (points, ferme) = ouvre(p, 1e-6);
            let h = suivant();
            let _ = write!(
                traces,
                "  0\nLWPOLYLINE\n  5\n{h:X}\n330\n17\n100\nAcDbEntity\n  8\n{nom}\n100\nAcDbPolyline\n 90\n{}\n \
                 70\n{}\n",
                points.len(),
                u8::from(ferme)
            );
            for (x, y) in points {
                let _ = write!(traces, " 10\n{}\n 20\n{}\n", repr(*x), repr(*y));
            }
        }
    }
    let mut out = String::with_capacity(MODELE.len() + calques.len() + traces.len());
    for (i, bout) in MODELE.split('@').enumerate() {
        match bout {
            "CALQUES" => out.push_str(calques.trim_end_matches('\n')),
            "TRACES" => out.push_str(traces.trim_end_matches('\n')),
            "JOUR" => out.push_str(&repr(quand.julien())),
            "GUID" => out.push_str(&guid()),
            "DATE" => out.push_str(&quand.iso()),
            "H0" | "H1" | "H2" | "H3" => {
                let _ = write!(out, "{:X}", id + usize::from(bout.as_bytes()[1] - b'0'));
            }
            // l'arobase de « 1.4.3 @ » n'ouvre pas un repère
            _ => {
                if i > 0 && bout == " " {
                    out.push('@');
                }
                out.push_str(bout);
            }
        }
    }
    cp1252(&out.replace('\n', "\r\n"))
}

fn emprise(couches: &Calques) -> Resultat<Boite> {
    bornes(couches.iter().flat_map(|c| &c.1).filter(|p| p.len() >= 2))
        .ok_or_else(|| Erreur::new("rien à exporter : aucun tracé visible."))
}

/// Les tracés en opérateurs PostScript ou PDF.
fn trace_pt(out: &mut String, p: &Polyligne, b: Boite) {
    let (points, ferme) = ouvre(p, 1e-9);
    for (i, (x, y)) in points.iter().enumerate() {
        let _ = writeln!(out, "{:.4} {:.4} {}", (x - b.0) * MM_PT, (y - b.1) * MM_PT, if i == 0 { 'm' } else { 'l' });
    }
    out.push_str(if ferme { "h S\n" } else { "S\n" });
}

pub fn eps(couches: &Calques, titre: &str, illustrator: bool) -> Resultat<Vec<u8>> {
    let b = emprise(couches)?;
    let (l, h) = ((b.2 - b.0) * MM_PT, (b.3 - b.1) * MM_PT);
    let titre = ascii(titre);
    let mut o = format!(
        "%!PS-Adobe-3.0 EPSF-3.0\n%%Creator: TauDrive\n%%Title: {titre}\n%%CreationDate: {}\n\
         %%BoundingBox: 0 0 {} {}\n%%HiResBoundingBox: 0 0 {l:.4} {h:.4}\n",
        Quand::maintenant().minute(),
        l as i64 + 1,
        h as i64 + 1
    );
    if illustrator {
        let _ = write!(o, "%%AI8_CreatorVersion: 8.0\n%%DocumentProcessColors: Black\n%%For: {titre}\n");
    }
    o.push_str(
        "%%LanguageLevel: 2\n%%EndComments\n%%BeginProlog\n/m {moveto} bind def\n/l {lineto} bind def\n\
         /S {stroke} bind def\n/h {closepath} bind def\n%%EndProlog\n%%BeginSetup\n%%EndSetup\n\
         0.24 setlinewidth\n1 setlinecap\n1 setlinejoin\n0 setgray\n",
    );
    for (nom, polys) in couches {
        let nom = ascii(nom);
        if illustrator {
            let _ = writeln!(o, "%%AI5_BeginLayer: 1 1 1 1 0 0 0 79 128 255 ({nom}) 0 0");
        }
        let _ = writeln!(o, "% couche : {nom}");
        for p in polys.iter().filter(|p| p.len() >= 2) {
            o.push_str("newpath ");
            trace_pt(&mut o, p, b);
        }
        if illustrator {
            o.push_str("%%AI5_EndLayer--\n");
        }
    }
    o.push_str("showpage\n%%EOF\n");
    Ok(o.replace('\n', "\r\n").into_bytes())
}

fn xml(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn svg(couches: &Calques, titre: &str) -> Resultat<Vec<u8>> {
    let b = emprise(couches)?;
    let (l, h) = ((b.2 - b.0).max(1e-6), (b.3 - b.1).max(1e-6));
    let titre = xml(titre);
    let mut o = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- TauDrive · {titre} · {} -->\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" \
         version=\"1.1\"\n     width=\"{l:.4}mm\" height=\"{h:.4}mm\"\n     viewBox=\"0 0 {l:.4} {h:.4}\">\n  \
         <title>{titre}</title>\n",
        Quand::maintenant().minute()
    );
    for (nom, polys) in couches {
        if !polys.iter().any(|p| p.len() >= 2) {
            continue;
        }
        let id: String = nom.chars().map(|c| if c.is_alphanumeric() || "-_".contains(c) { c } else { '-' }).collect();
        let _ = writeln!(
            o,
            "  <g inkscape:label=\"{}\" inkscape:groupmode=\"layer\" id=\"couche-{}\" fill=\"none\" \
             stroke=\"#000000\" stroke-width=\"0.1\" stroke-linecap=\"round\" stroke-linejoin=\"round\">",
            xml(nom),
            id.trim_matches('-')
        );
        for p in polys.iter().filter(|p| p.len() >= 2) {
            let (points, ferme) = ouvre(p, 1e-9);
            o.push_str("    <path d=\"");
            for (i, (x, y)) in points.iter().enumerate() {
                // l'ordonnée se retourne ici : le SVG descend
                let _ = write!(o, "{}{:.4} {:.4}", if i == 0 { "M " } else { " L " }, x - b.0, b.3 - y);
            }
            o.push_str(if ferme { " Z\"/>\n" } else { "\"/>\n" });
        }
        o.push_str("  </g>\n");
    }
    o.push_str("</svg>\n");
    Ok(o.replace('\n', "\r\n").into_bytes())
}

pub fn pdf(couches: &Calques, titre: &str) -> Resultat<Vec<u8>> {
    let b = emprise(couches)?;
    let (l, h) = (((b.2 - b.0) * MM_PT).max(1.0), ((b.3 - b.1) * MM_PT).max(1.0));
    let mut flux = String::from("0.24 w 1 J 1 j 0 G\n");
    for (nom, polys) in couches {
        let _ = writeln!(flux, "% {}", ascii(nom));
        polys.iter().filter(|p| p.len() >= 2).for_each(|p| trace_pt(&mut flux, p, b));
    }
    flux.pop();
    let objets = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {l:.4} {h:.4}] /Contents 4 0 R /Resources << >> >>"),
        format!("<< /Length {} >>stream\n{flux}\nendstream", flux.len()),
    ];
    let mut o = format!("%PDF-1.4\n%titre : {}\n", ascii(titre));
    let mut places = Vec::new();
    for (i, c) in objets.iter().enumerate() {
        places.push(o.len());
        let _ = write!(o, "{} 0 obj\n{c}\nendobj\n", i + 1);
    }
    let xref = o.len();
    let _ = write!(o, "xref\n0 5\n0000000000 65535 f \n");
    for p in places {
        let _ = writeln!(o, "{p:010} 00000 n ");
    }
    let _ = write!(o, "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n");
    Ok(o.into_bytes())
}

pub fn ecrire(couches: &Calques, titre: &str, genre: &str) -> Resultat<Vec<u8>> {
    match genre {
        "dxf" => Ok(dxf(couches)),
        "eps" => eps(couches, titre, false),
        "ai" => eps(couches, titre, true),
        "svg" => svg(couches, titre),
        "pdf" => pdf(couches, titre),
        _ => Err(Erreur(format!("format de sortie inconnu : {genre}"))),
    }
}
