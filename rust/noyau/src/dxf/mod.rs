//! Lecture DXF : un tracé par calque, blocs éclatés, texte en contours.
//! Portage de `dxfimport.py`.

pub mod entites;
pub mod fichier;
pub mod maths;
mod repere;
mod texte;

use crate::geom::Polyligne;
use crate::polices::Polices;
use crate::rapport::{assainir, emprise, note_ecartes, Calques, Rapport, COTE_ABSURDE_MM, ILLISIBLE};
use crate::{Erreur, Resultat};
use entites::{Entite, Forme, Parcours};
use maths::M44;
use std::collections::BTreeMap;

/// Millimètres par unité, selon `$INSUNITS`.
fn unites(code: i64) -> f64 {
    match code {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.0,
        5 => 10.0,
        6 => 1000.0,
        7 => 1e6,
        8 => 2.54e-5,
        9 => 0.0254,
        10 => 914.4,
        11 => 1e-7,
        12 => 1e-6,
        13 => 1e-3,
        14 => 100.0,
        15 => 1e4,
        16 => 1e5,
        _ => 1.0,
    }
}

/// Polylignes d'une entité ; `None` si elle est illisible, vide si elle
/// n'a pas de longueur.
fn aplatit(e: &Entite, m: Option<&M44>, tolerance: f64) -> Option<Vec<Polyligne>> {
    let mut t = e.trace()?;
    if let Some(m) = m {
        t.applique(|p| m.pt(p));
    }
    let demesure = |v: f64| v.abs() > COTE_ABSURDE_MM;
    if t.sommets().any(|p| demesure(p.x) || demesure(p.y)) {
        return None;
    }
    // une courbe au point NaN ne se discrétise pas ; des segments, si :
    // `assainir` les coupera
    if t.a_courbe() && t.sommets().any(|p| p.x.is_nan() || p.y.is_nan()) {
        return None;
    }
    Some(t.aplatit(tolerance))
}

pub fn lire(brut: &[u8], tolerance_mm: f64, polices: &mut Polices) -> Resultat<(Calques, Rapport)> {
    let contenu = fichier::texte(brut)?;
    let d = fichier::Dessin::new(&contenu)?;
    let echelle = d.entete.get("$INSUNITS").map_or(1.0, |j| unites(j.i()));
    let tolerance = (tolerance_mm / echelle).max(1e-6);
    let mut r = Rapport { unites_mm: echelle, ..Default::default() };

    let mut calques: BTreeMap<String, Vec<Polyligne>> = BTreeMap::new();
    let mut sautes: BTreeMap<String, usize> = BTreeMap::new();
    let mut panne = None;
    let rend = |e: Entite, m: Option<&M44>| {
        if d.caches.contains_key(&e.calque) {
            return Rapport::compte(&mut sautes, &e.calque);
        }
        let polys = match (&e.forme, e.genre.as_str()) {
            (_, "POINT" | "VIEWPORT" | "ATTDEF") => return,
            (_, "ATTRIB") => {
                r.textes_ignores += 1;
                return;
            }
            (Forme::Texte(_) | Forme::TexteMultiple(_), _) => {
                let lu = match &e.forme {
                    Forme::Texte(x) => texte::simple(&d, x, m, tolerance, polices, &mut r),
                    Forme::TexteMultiple(x) => texte::multiple(&d, x, m, tolerance, polices, &mut r),
                    _ => return,
                };
                match lu {
                    Ok(p) if p.is_empty() => {
                        r.textes_ignores += 1;
                        return;
                    }
                    Ok(p) => p,
                    Err(e) => {
                        panne = Some(e);
                        return;
                    }
                }
            }
            _ => match aplatit(&e, m, tolerance) {
                None => return Rapport::compte(&mut r.non_geres, &e.genre),
                Some(p) if p.is_empty() => return Rapport::compte(&mut r.vides, &e.genre),
                Some(p) => p,
            },
        };
        let mis = polys.into_iter().map(|p| p.into_iter().map(|(x, y)| (x * echelle, y * echelle)).collect());
        calques.entry(e.calque).or_default().extend(mis);
    };
    Parcours { d: &d, rend, rendues: 0 }.tout(&d.entites, None, 0);
    if let Some(e) = panne {
        return Err(e);
    }

    let lus = !calques.is_empty();
    let mut ecartes = 0;
    let mut sains: Calques = Vec::new();
    for (nom, polys) in calques {
        let (polys, n) = assainir(polys);
        ecartes += n;
        if !polys.is_empty() {
            sains.push((nom, polys));
        }
    }
    if sains.is_empty() {
        return Err(Erreur::new(if lus { ILLISIBLE } else { "aucune géométrie exploitable dans ce fichier" }));
    }
    if ecartes > 0 {
        r.notes.push(note_ecartes(ecartes));
    }
    for (nom, n) in sautes {
        r.notes.push(format!("calque « {nom} » {} : {n} entité(s) non importée(s)", d.caches[&nom]));
    }
    r.calques = sains.iter().map(|(n, p)| (n.clone(), p.len())).collect();
    r.polylignes = r.calques.values().sum();
    r.emprise = emprise(&sains);
    Ok((sains, r))
}
