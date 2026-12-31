//! TauConvert — le convertisseur seul.
//!
//! Une version réduite de TauDrive, pour les postes qui n'ont pas à
//! graver : poser ou retirer le sous-menu « Convertir avec TauDrive » du
//! clic droit, convertir ce que ce menu envoie, expliquer comment s'en
//! servir. Ni plan de travail, ni process, ni machine.
//!
//! ```text
//! TauConvert.exe                                   la fenêtre
//! TauConvert.exe --convert a.ai b.pdf --to dxf     [--dossier D] [--silencieux]
//! TauConvert.exe --autotest
//! ```
#![windows_subsystem = "windows"]

mod autotest;
mod fenetre;
mod menu;

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tau_noyau::convert;
use tau_noyau::polices::Polices;
use tau_noyau::Erreur;

/// Écrit sur la console ou dans un tuyau ; sans l'un ni l'autre, rien.
pub fn sortie(texte: &str) {
    let _ = writeln!(std::io::stdout(), "{texte}");
}

fn nom(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn annoncer(message: &str, silencieux: bool, erreur: bool) {
    if erreur {
        let _ = writeln!(std::io::stderr(), "{message}");
    } else {
        sortie(message);
    }
    if !silencieux {
        fenetre::dire(std::ptr::null_mut(), "TauDrive", message, erreur);
    }
}

/// `--convert` : une erreur sur un fichier n'arrête pas les autres.
fn convertir(args: &[OsString]) -> u8 {
    let (mut fichiers, mut genre, mut dossier) = (Vec::new(), String::from("dxf"), None);
    let (mut silencieux, mut lecture) = (false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--convert") => lecture = true,
            Some("--to") => {
                genre = it.next().map_or("dxf".into(), |g| g.to_string_lossy().to_lowercase());
                lecture = false;
            }
            Some("--dossier") => {
                dossier = it.next().map(PathBuf::from);
                lecture = false;
            }
            Some(m) if m.starts_with("--") => {
                silencieux |= m == "--silencieux" || m == "--quiet";
                lecture = false;
            }
            _ if lecture => fichiers.push(PathBuf::from(a)),
            _ => {}
        }
    }
    if fichiers.is_empty() {
        annoncer("Aucun fichier à convertir.", silencieux, true);
        return 2;
    }
    let mut polices = Polices::new();
    let mut rates = Vec::new();
    for f in &fichiers {
        // un dessin qui ferait tomber la lecture n'emporte pas les autres
        let essai = std::panic::AssertUnwindSafe(|| convert::convertir(f, &genre, dossier.as_deref(), &mut polices));
        let fait = std::panic::catch_unwind(essai).unwrap_or_else(|_| Err(Erreur::new("erreur inattendue")));
        match fait {
            Ok(cible) => {
                let ko = std::fs::metadata(&cible).map_or(0, |m| m.len()) / 1024;
                sortie(&format!("{} -> {} ({} ko)", nom(f), nom(&cible), ko.max(1)));
            }
            Err(e) => rates.push(format!("{} : {e}", nom(f))),
        }
    }
    if !rates.is_empty() {
        annoncer(&format!("{} fichier(s) non converti(s) :\n{}", rates.len(), rates.join("\n")), silencieux, true);
        return 1;
    }
    if fichiers.len() > 1 && !silencieux {
        annoncer(&format!("{} fichier(s) convertis en {}.", fichiers.len(), genre.to_uppercase()), false, false);
    }
    0
}

fn main() -> ExitCode {
    // sans console à soi, on parle dans celle de l'appelant, s'il y en a
    // une ; une sortie redirigée garde la sienne
    // SAFETY: appel sans pointeur ; l'échec est sans conséquence.
    unsafe {
        use windows_sys::Win32::System::Console::*;
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let demande = |m: &str| args.iter().any(|a| a == m);
    let code = if demande("--autotest") {
        autotest::lancer()
    } else if demande("--version") {
        sortie(env!("TAU_VERSION"));
        0
    } else if demande("--convert") {
        // une pile large : un SVG peut imbriquer des milliers de groupes
        let fil = std::thread::Builder::new().stack_size(512 << 20).spawn(move || convertir(&args));
        fil.ok().and_then(|f| f.join().ok()).unwrap_or(1)
    } else {
        fenetre::ouvrir()
    };
    code.into()
}
