//! Le noyau de TauDrive : lire un dessin vectoriel, le mettre en
//! polylignes millimétriques, l'écrire dans un autre format.
//!
//! Portage du Python `src/engrave/` (`dxfimport`, `vecimport`, `svgread`,
//! `textvec`, `fontmap`, `vecexport`, `convert`), éprouvé fichier par
//! fichier contre lui — `outils/comparer_rust.py`. **Aucune commande de
//! machine ici** : ni laser, ni port série, ni fichier ISO.

pub mod convert;
pub mod decalage;
pub mod dxf;
pub mod elargissement;
pub mod ordre;
pub mod ecriture;
pub mod geom;
pub mod nombres;
pub mod pdf;
pub mod polices;
mod polices_pdf;
pub mod postscript;
pub mod rapport;
pub mod registre;
pub mod remplissage;
pub mod svg;
pub mod trace;

pub use geom::{Point, Polyligne};
pub use rapport::Rapport;

/// Pourquoi une lecture ou une écriture n'a pas pu se faire, dit à
/// l'opérateur tel quel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erreur(pub String);

impl Erreur {
    pub fn new(texte: impl Into<String>) -> Self {
        Erreur(texte.into())
    }
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erreur {}

pub type Resultat<T> = Result<T, Erreur>;
