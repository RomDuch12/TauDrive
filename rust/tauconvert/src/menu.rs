//! Le sous-menu « Convertir avec TauDrive » du clic droit. Portage de
//! `shellmenu.py` : mêmes clés, donc un seul menu si TauDrive est aussi
//! sur le poste.
//!
//! Rien n'est écrit hors de `HKEY_CURRENT_USER`.

use tau_noyau::convert::SOURCES;
use tau_noyau::ecriture::CIBLES;
use tau_noyau::registre::{self, Ruche};

const CLASSES: &str = r"Software\Classes";
const VERBE: &str = "TauDrive.Convertir";

pub fn programme() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

fn cibles(suffixe: &str) -> impl Iterator<Item = &'static (&'static str, &'static str)> + '_ {
    // jamais un DXF en DXF
    CIBLES.iter().filter(move |c| c.0 != suffixe.trim_start_matches('.'))
}

fn sous_menu(suffixe: &str) -> String {
    format!("{VERBE}.{}", suffixe.trim_start_matches('.'))
}

fn verbe(suffixe: &str) -> String {
    format!(r"{CLASSES}\SystemFileAssociations\{suffixe}\shell\{VERBE}")
}

pub fn commande(programme: &str, genre: &str) -> String {
    format!("\"{programme}\" --convert \"%1\" --to {genre}")
}

/// Tout ce qui s'écrit au registre : clé, nom, valeur.
pub fn inscriptions(programme: &str) -> Vec<(String, &'static str, String)> {
    let icone = format!("{programme},0");
    let mut v = Vec::new();
    for s in SOURCES {
        for (rang, (genre, libelle)) in cibles(s).enumerate() {
            let c = format!(r"{CLASSES}\{}\shell\{:02}{genre}", sous_menu(s), rang + 1);
            v.push((c.clone(), "MUIVerb", format!("en {libelle}")));
            v.push((c.clone(), "Icon", icone.clone()));
            v.push((format!(r"{c}\command"), "", commande(programme, genre)));
        }
        v.push((verbe(s), "MUIVerb", "Convertir avec TauDrive".into()));
        v.push((verbe(s), "Icon", icone.clone()));
        v.push((verbe(s), "ExtendedSubCommandsKey", sous_menu(s)));
    }
    v
}

pub fn installer() -> std::io::Result<usize> {
    for (chemin, nom, valeur) in inscriptions(&programme()) {
        registre::poser(&chemin, nom, &valeur)?;
    }
    prevenir();
    Ok(SOURCES.len())
}

pub fn retirer() {
    for s in SOURCES {
        registre::retirer(&verbe(s));
        registre::retirer(&format!(r"{CLASSES}\{}", sous_menu(s)));
    }
    prevenir();
}

/// Sans cela, le menu n'apparaît qu'à la session suivante.
fn prevenir() {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    // SAFETY: cette notification n'attend aucun pointeur.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
}

/// Vrai si le menu est posé, et ce qu'il faut en dire. Il peut désigner
/// un **autre** programme : TauDrive, ou un dossier déplacé.
pub fn etat() -> (bool, String) {
    if !SOURCES.iter().any(|s| registre::existe(Ruche::Utilisateur, &verbe(s))) {
        return (false, "Non installé.".into());
    }
    let attendu = programme().to_lowercase();
    for s in SOURCES {
        let Some(c) = cibles(s).next() else { continue };
        let chemin = format!(r"{CLASSES}\{}\shell\01{}\command", sous_menu(s), c.0);
        let Some(inscrite) = registre::lire(Ruche::Utilisateur, &chemin, "").into_iter().next() else { continue };
        if !inscrite.to_lowercase().contains(&attendu) {
            // en développement : l'interpréteur, puis le script
            let noms: Vec<&str> = inscrite.split('"').skip(1).step_by(2).filter(|n| *n != "%1").collect();
            let inscrit = noms.last().and_then(|n| n.rsplit(['\\', '/']).next()).unwrap_or("un autre programme");
            return (
                true,
                format!(
                    "Installé, mais le clic droit appelle {inscrit}.\nCliquez sur Installer pour qu'il appelle \
                     celui-ci à la place."
                ),
            );
        }
        break;
    }
    (true, format!("Installé pour {} type(s) de fichier.", SOURCES.len()))
}
