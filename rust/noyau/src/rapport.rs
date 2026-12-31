//! Ce qui a été lu, et ce qui ne l'a pas été.

use crate::geom::{bornes, Boite, Polyligne};
use std::collections::BTreeMap;

/// Au-delà, une coordonnée n'est plus une cote : mille kilomètres.
pub const COTE_ABSURDE_MM: f64 = 1e9;

pub const ILLISIBLE: &str = "aucun point lisible : toutes les cotes de ce fichier sont \
non numériques, infinies ou démesurées. Il est sans doute abîmé — le réexporter depuis \
le logiciel qui l'a produit";

#[derive(Debug, Clone, Default)]
pub struct Rapport {
    pub unites_mm: f64,
    pub calques: BTreeMap<String, usize>,
    pub textes_ignores: usize,
    /// Entités qu'on ne sait pas rendre, par type.
    pub non_geres: BTreeMap<String, usize>,
    /// Entités lues mais sans longueur, par type.
    pub vides: BTreeMap<String, usize>,
    pub notes: Vec<String>,
    /// Police déclarée absente du poste : nombre de textes concernés.
    pub substitutions: BTreeMap<String, usize>,
    pub polylignes: usize,
    pub emprise: Option<Boite>,
}

impl Rapport {
    pub fn compte(table: &mut BTreeMap<String, usize>, cle: &str) {
        *table.entry(cle.to_string()).or_insert(0) += 1;
    }
}

fn cote(p: &(f64, f64)) -> bool {
    p.0.is_finite() && p.1.is_finite() && p.0.abs() <= COTE_ABSURDE_MM && p.1.abs() <= COTE_ABSURDE_MM
}

/// Écarte les points qui ne sont pas des cotes, en coupant le tracé là où
/// ils étaient. Rend le nombre de points écartés.
pub fn assainir(polys: Vec<Polyligne>) -> (Vec<Polyligne>, usize) {
    if polys.iter().all(|p| p.iter().all(cote)) {
        return (polys, 0);
    }
    let (mut sortie, mut ecartes) = (Vec::new(), 0);
    for poly in polys {
        let mut morceau = Vec::new();
        for p in poly {
            if cote(&p) {
                morceau.push(p);
                continue;
            }
            ecartes += 1;
            if morceau.len() >= 2 {
                sortie.push(std::mem::take(&mut morceau));
            }
            morceau.clear();
        }
        if morceau.len() >= 2 {
            sortie.push(morceau);
        }
    }
    (sortie, ecartes)
}

pub fn note_ecartes(n: usize) -> String {
    format!(
        "{n} point(s) illisible(s) écarté(s) — valeur non numérique, infinie ou \
         démesurée : le fichier est sans doute abîmé"
    )
}

/// Les polylignes d'un calque, son nom devant.
pub type Calques = Vec<(String, Vec<Polyligne>)>;

pub fn emprise(calques: &Calques) -> Option<Boite> {
    bornes(calques.iter().flat_map(|(_, p)| p.iter()))
}
