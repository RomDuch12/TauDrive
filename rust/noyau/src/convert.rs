//! D'un fichier à l'autre : reconnaître, lire, recentrer, écrire. La
//! source n'est jamais modifiée, et rien n'est jamais écrasé.

use crate::polices::Polices;
use crate::rapport::{assainir, note_ecartes, Calques, Rapport, ILLISIBLE};
use crate::{dxf, ecriture, geom, pdf, postscript, svg, Erreur, Resultat};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub const SOURCES: [&str; 7] = [".dxf", ".pdf", ".ai", ".eps", ".ps", ".svg", ".cdr"];
pub const TOLERANCE_MM: f64 = 0.02;

const NOTE_CDR: &str = "Le format CorelDRAW (.cdr) est propriétaire et non documenté.
Aucun lecteur libre n'en couvre toutes les versions, et TauDrive n'en
embarque pas.

Deux voies :

* Exporter depuis CorelDRAW en PDF, EPS, AI ou DXF — TauDrive lit les
  quatre nativement, et sans perte de précision ;
* Installer un convertisseur, que TauDrive emploiera alors
  automatiquement :

    Inkscape 1.0 ou plus récent
    https://inkscape.org/release/

    LibreOffice 6.0 ou plus récent
    https://www.libreoffice.org/download/download-libreoffice/";

pub fn suffixe(p: &Path) -> String {
    p.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// Ce que le fichier **est**, et non ce que dit son nom.
fn genre(brut: &[u8], p: &Path) -> &'static str {
    let tete = &brut[..brut.len().min(1024)];
    let contient = |m: &[u8]| tete.windows(m.len()).any(|f| f.eq_ignore_ascii_case(m));
    if tete.starts_with(b"%PDF") {
        return "pdf";
    }
    if tete.starts_with(b"\xc5\xd0\xd3\xc6") || tete.starts_with(b"%!") {
        return "eps";
    }
    if contient(b"<svg") || (tete.trim_ascii_start().starts_with(b"<?xml") && contient(b"svg")) {
        return "svg";
    }
    let riff = tete.starts_with(b"RIFF") && tete[..tete.len().min(24)].windows(3).any(|f| f.eq_ignore_ascii_case(b"CDR"));
    if riff || tete.starts_with(b"CDR") || tete.starts_with(b"\xd0\xcf\x11\xe0") {
        return "cdr";
    }
    if tete.starts_with(b"\x00\x05\x16\x07") {
        // le compagnon `._nom` que macOS pose à côté de chaque fichier
        return "macos";
    }
    match suffixe(p).as_str() {
        ".svg" => "svg",
        ".pdf" | ".ai" => "pdf",
        ".eps" | ".ps" => "eps",
        ".cdr" => "cdr",
        _ => "",
    }
}

// --- CorelDRAW, par un convertisseur installé ------------------------------

fn convertisseur() -> Option<(PathBuf, bool)> {
    const LIEUX: [(&str, bool); 5] = [
        (r"C:\Program Files\Inkscape\bin\inkscape.exe", true),
        (r"C:\Program Files\Inkscape\inkscape.exe", true),
        (r"C:\Program Files (x86)\Inkscape\bin\inkscape.exe", true),
        (r"C:\Program Files (x86)\Inkscape\inkscape.exe", true),
        (r"C:\Program Files\LibreOffice\program\soffice.exe", false),
    ];
    LIEUX.iter().map(|l| (PathBuf::from(l.0), l.1)).find(|l| l.0.is_file()).or_else(|| {
        let chemins = std::env::var_os("PATH")?;
        [("inkscape.exe", true), ("soffice.exe", false)].iter().find_map(|(nom, ink)| {
            std::env::split_paths(&chemins).filter(|d| d.is_absolute()).map(|d| d.join(nom)).find(|p| p.is_file()).map(|p| (p, *ink))
        })
    })
}

fn sans_fenetre(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    c.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
}

fn version_ancienne(outil: &Path) -> bool {
    let Ok(s) = sans_fenetre(Command::new(outil).arg("--version")).output() else { return false };
    let t = String::from_utf8_lossy(&s.stdout).into_owned();
    // « Inkscape 0.92.4 … » : avant 1.0, l'export s'écrivait autrement
    t.split_whitespace().find(|m| m.starts_with(|c: char| c.is_ascii_digit())).is_some_and(|v| v.starts_with("0."))
}

fn cdr_en_pdf(source: &Path, dossier: &Path) -> Resultat<Vec<u8>> {
    let (outil, inkscape) = convertisseur().ok_or_else(|| Erreur::new(NOTE_CDR))?;
    let source = std::path::absolute(source).map_err(|e| Erreur(format!("conversion impossible : {e}")))?;
    let cible = dossier.join(source.file_stem().unwrap_or_default()).with_extension("pdf");
    let cible = if inkscape { dossier.join("dessin.pdf") } else { cible };
    let mut c = Command::new(&outil);
    if !inkscape {
        c.args(["--headless", "--convert-to", "pdf", "--outdir"]).arg(dossier).arg(&source);
    } else if version_ancienne(&outil) {
        c.arg(&source).arg(format!("--export-pdf={}", cible.display()));
    } else {
        c.arg(&source).arg("--export-type=pdf").arg(format!("--export-filename={}", cible.display()));
    }
    let nom = outil.file_name().unwrap_or_default().to_string_lossy().into_owned();
    // rien n'est capturé : un tuyau plein bloquerait l'outil
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let mut fils = sans_fenetre(&mut c).spawn().map_err(|e| Erreur(format!("conversion impossible : {e}")))?;
    let limite = Instant::now() + Duration::from_secs(120);
    while fils.try_wait().map_err(|e| Erreur(format!("conversion impossible : {e}")))?.is_none() {
        if Instant::now() > limite {
            let _ = fils.kill();
            let _ = fils.wait();
            return Err(Erreur(format!("{nom} n'a pas répondu en 120 s.")));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::read(&cible).map_err(|_| Erreur(format!("{nom} n'a produit aucun PDF.")))
}

// --- lecture ---------------------------------------------------------------

fn pourquoi_vide(genre: &str, images: usize, textes: usize) -> String {
    match (images, textes) {
        (1.., 0) => format!(
            "ce fichier ne contient pas de tracé, mais {images} image(s) matricielle(s) — une photo ou un scan.\n\n\
             Une gravure suit un contour : il faut vectoriser l'image d'abord (Inkscape ▸ Chemin ▸ Vectoriser le \
             bitmap), puis réimporter."
        ),
        (0, 1..) => format!(
            "ce fichier ne contient que du texte ({textes} bloc(s)), et aucune police n'a pu le rendre.\n\n\
             Installez la police du dessin, ou vectorisez le texte dans le logiciel d'origine."
        ),
        (1.., 1..) => {
            format!("ce fichier ne contient aucun tracé : {images} image(s) et {textes} bloc(s) de texte seulement.")
        }
        _ if genre == "eps" => "aucun tracé lisible dans ce PostScript.\n\nS'il vient d'un logiciel récent, \
             réexportez-le en PDF ou en AI : le vocabulaire y est mieux défini."
            .into(),
        _ => "ce fichier ne contient aucun tracé exploitable.\n\nVérifiez qu'il n'est pas vide, et qu'il a bien été \
             enregistré comme dessin vectoriel."
            .into(),
    }
}

/// Les tracés d'un fichier, en millimètres, calque par calque.
pub fn lire(source: &Path, tolerance: f64, polices: &mut Polices) -> Resultat<(Calques, Rapport)> {
    let mut brut = std::fs::read(source).map_err(|e| Erreur(format!("fichier illisible : {e}")))?;
    if suffixe(source) == ".dxf" {
        return dxf::lire(&brut, tolerance, polices);
    }
    let mut g = genre(&brut, source);
    if g == "cdr" {
        let bac = Bac::new()?;
        brut = cdr_en_pdf(source, &bac.0)?;
        g = "pdf";
    }
    let mut r = Rapport { unites_mm: 1.0, ..Default::default() };
    let (polys, images) = match g {
        "macos" => {
            return Err(Erreur::new(
                "ce fichier n'est pas le dessin, mais un fichier annexe de macOS qui porte presque le même nom. \
                 Demandez le fichier d'origine, sans « _ » ni « ._ » devant son nom.",
            ));
        }
        "svg" => {
            let (p, s) = svg::lire(&brut, tolerance, polices)?;
            r.unites_mm = s.echelle_mm;
            r.textes_ignores = s.textes;
            r.substitutions = s.substitutions;
            if s.invisibles > 0 {
                r.notes.push(format!(
                    "{} élément(s) sans trait ni remplissage, invisible(s) dans le dessin : non importé(s)",
                    s.invisibles
                ));
            }
            if s.rognes > 0 {
                r.notes.push(format!("{} tracé(s) caché(s) par une découpe : non importé(s)", s.rognes));
            }
            if s.depassent > 0 {
                r.notes.push(format!("{} tracé(s) dépassent d'une découpe : importé(s) en entier", s.depassent));
            }
            r.notes.extend(s.avertissement);
            if s.usages > 0 {
                r.non_geres.insert("références « use »".into(), s.usages);
            }
            (p, s.images)
        }
        "pdf" | "eps" => {
            let t = if g == "pdf" { pdf::lire(&brut, tolerance, polices)? } else { postscript::lire(&brut, tolerance) };
            r.substitutions = t.substitutions;
            r.textes_ignores = t.textes;
            if t.tronque {
                r.non_geres.insert("segments au-delà de la limite".into(), 1);
            }
            (t.polylignes, t.images)
        }
        _ => return Err(Erreur(format!("format non reconnu : {}", suffixe(source)))),
    };
    if images > 0 {
        r.non_geres.insert("images matricielles".into(), images);
    }
    let lus = !polys.is_empty();
    let (polys, ecartes) = assainir(polys);
    if ecartes > 0 {
        r.notes.push(note_ecartes(ecartes));
    }
    if polys.is_empty() {
        return Err(Erreur(if lus { ILLISIBLE.into() } else { pourquoi_vide(g, images, r.textes_ignores) }));
    }
    r.calques.insert(g.into(), polys.len());
    r.polylignes = polys.len();
    r.emprise = geom::bornes(&polys);
    Ok((vec![(suffixe(source).trim_start_matches('.').into(), polys)], r))
}

/// Un dossier de passage, retiré avec tout son contenu.
struct Bac(PathBuf);

impl Bac {
    fn new() -> Resultat<Bac> {
        let base = std::env::temp_dir();
        for n in 0..1000 {
            let d = base.join(format!("taudrive-cdr-{}-{n}", std::process::id()));
            if std::fs::create_dir(&d).is_ok() {
                return Ok(Bac(d));
            }
        }
        Err(Erreur::new("dossier temporaire inaccessible"))
    }
}

impl Drop for Bac {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// --- conversion ------------------------------------------------------------

/// Les couches à écrire : recentrées, nommées comme TauDrive nomme ses
/// formes.
pub fn couches(calques: Calques) -> Calques {
    let (dx, dy) = crate::rapport::emprise(&calques)
        .map_or((0.0, 0.0), |b| (-(b.0 + b.2) / 2.0, -(b.1 + b.3) / 2.0));
    calques
        .into_iter()
        .map(|(nom, polys)| {
            let titre = ecriture::nom_calque(&format!("tracé {} polyligne(s) — {nom}", polys.len()));
            let polys = polys.into_iter().map(|p| p.into_iter().map(|(x, y)| (x + dx, y + dy)).collect()).collect();
            (titre, polys)
        })
        .collect()
}

/// Écrit sous un nom libre — « dessin (2).dxf » — sans jamais rien
/// remplacer, même si un autre programme crée le fichier entre-temps.
fn pose(dossier: &Path, base: &str, genre: &str, octets: &[u8]) -> Resultat<PathBuf> {
    let refuse = |e: std::io::Error| Erreur(format!("écriture impossible : {e}"));
    for n in 1..10_000 {
        let nom = if n == 1 { format!("{base}.{genre}") } else { format!("{base} ({n}).{genre}") };
        let cible = dossier.join(nom);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&cible) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(octets) {
                    drop(f);
                    let _ = std::fs::remove_file(&cible); // le nôtre, à moitié écrit
                    return Err(refuse(e));
                }
                return Ok(cible);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(refuse(e)),
        }
    }
    Err(Erreur::new("écriture impossible : trop de fichiers du même nom"))
}

/// Convertit un fichier, à côté de la source ou dans `dossier`.
pub fn convertir(source: &Path, genre: &str, dossier: Option<&Path>, polices: &mut Polices) -> Resultat<PathBuf> {
    let genre = genre.to_lowercase();
    let genre = genre.trim_start_matches('.');
    if !ecriture::CIBLES.iter().any(|c| c.0 == genre) {
        return Err(Erreur(format!("format de sortie inconnu : {genre}")));
    }
    if !source.is_file() {
        return Err(Erreur(format!("introuvable : {}", source.display())));
    }
    let s = suffixe(source);
    if !SOURCES.contains(&s.as_str()) {
        let s = if s.is_empty() { "sans suffixe" } else { &s };
        return Err(Erreur(format!("format d'entrée non pris en charge : {s}")));
    }
    let base = source.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let octets = ecriture::ecrire(&couches(lire(source, TOLERANCE_MM, polices)?.0), &base, genre)?;
    let ou = dossier.or(source.parent()).unwrap_or(Path::new("."));
    if !ou.as_os_str().is_empty() {
        std::fs::create_dir_all(ou).map_err(|e| Erreur(format!("dossier de sortie inaccessible : {e}")))?;
    }
    pose(ou, &base, genre, &octets)
}
