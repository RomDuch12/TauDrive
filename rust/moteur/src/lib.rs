//! Le moteur de TauDrive, en bibliothèque appelée par le Python
//! (`src/engrave/moteur.py`).
//!
//! Les polylignes passent à plat : `points` — x et y alternés — et
//! `longueurs`, le nombre de points de chacune. Un résultat est un `Rendu`,
//! que l'appelant recopie puis rend par `tau_libere`. Une fonction rend
//! `FAIT`, `INCHANGE` ou `REFUS` ; sur un refus, le Python fait le calcul.

mod iso;
mod mesure;

use std::panic::{catch_unwind, AssertUnwindSafe};
use tau_noyau::decalage;
use tau_noyau::elargissement::{self, Issue};
use tau_noyau::geom::{self, Polyligne};
use tau_noyau::ordre::{self, Trace};
use tau_noyau::remplissage::{self, Angle};

/// À monter dès qu'une signature change : le Python refuse les autres.
const INTERFACE: u32 = 5;

const FAIT: i32 = 0;
const INCHANGE: i32 = 1;
const REFUS: i32 = 2;

#[repr(C)]
pub struct Entree {
    points: *const f64,
    longueurs: *const u64,
    nombre: usize,
}

#[repr(C)]
pub struct Rendu {
    points: *mut f64,
    n_valeurs: usize,
    longueurs: *mut u64,
    nombre: usize,
    texte: *mut u8,
    n_octets: usize,
}

impl Entree {
    /// # Safety
    /// `longueurs` désigne `nombre` entiers, et `points` deux flottants par
    /// point annoncé.
    unsafe fn plates(&self) -> (&[f64], &[u64]) {
        fn tranche<'a, T>(p: *const T, n: usize) -> &'a [T] {
            if n == 0 || p.is_null() {
                return &[];
            }
            // SAFETY : garanti par l'appelant de `plates`
            unsafe { std::slice::from_raw_parts(p, n) }
        }
        let longueurs = tranche(self.longueurs, self.nombre);
        let total: u64 = longueurs.iter().sum();
        (tranche(self.points, total as usize * 2), longueurs)
    }

    /// Les polylignes, ou `None` si une coordonnée n'est pas un nombre fini.
    ///
    /// # Safety
    /// Voir `plates`.
    unsafe fn polylignes(&self) -> Option<Vec<Polyligne>> {
        let (points, longueurs) = self.plates();
        if points.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let mut suite = points.chunks_exact(2).map(|p| (p[0], p[1]));
        Some(longueurs.iter().map(|&n| suite.by_ref().take(n as usize).collect()).collect())
    }
}

fn cede<T>(v: Vec<T>) -> (*mut T, usize) {
    let b = v.into_boxed_slice();
    let n = b.len();
    (Box::into_raw(b).cast::<T>(), n)
}

fn rendu(points: Vec<f64>, longueurs: Vec<u64>, texte: Vec<u8>) -> Rendu {
    let (points, n_valeurs) = cede(points);
    let (longueurs, nombre) = cede(longueurs);
    let (texte, n_octets) = cede(texte);
    Rendu { points, n_valeurs, longueurs, nombre, texte, n_octets }
}

fn a_plat(polys: &[Polyligne]) -> Rendu {
    let points = polys.iter().flatten().flat_map(|p| [p.0, p.1]).collect();
    rendu(points, polys.iter().map(|p| p.len() as u64).collect(), Vec::new())
}

/// Lance le calcul ; une panique est un refus, jamais un plantage.
///
/// # Safety
/// `sortie` désigne un `Rendu` où écrire.
unsafe fn calcule(sortie: *mut Rendu, f: impl FnOnce() -> Result<Rendu, i32>) -> i32 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(r)) => {
            sortie.write(r);
            FAIT
        }
        Ok(Err(code)) => code,
        Err(_) => REFUS,
    }
}

#[no_mangle]
pub extern "C" fn tau_interface() -> u32 {
    INTERFACE
}

/// # Safety
/// `r` vient d'une fonction de ce module, et n'est rendu qu'une fois.
#[no_mangle]
pub unsafe extern "C" fn tau_libere(r: *mut Rendu) {
    unsafe fn reprend<T>(p: *mut T, n: usize) {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n)));
    }
    let r = r.read();
    reprend(r.points, r.n_valeurs);
    reprend(r.longueurs, r.nombre);
    reprend(r.texte, r.n_octets);
}

/// `angles` : cosinus et sinus de l'aller, puis du retour ; nul si l'angle
/// est nul. `liees` : rangées enchaînées.
///
/// # Safety
/// Voir `Entree::plates` ; `angles` est nul ou désigne quatre flottants.
#[no_mangle]
pub unsafe extern "C" fn tau_hachures(e: &Entree, pas: f64, angles: *const f64, liees: i32, sortie: *mut Rendu) -> i32 {
    calcule(sortie, || {
        let polys = e.polylignes().ok_or(REFUS)?;
        let (aller, retour): (Angle, Angle) = match angles.cast::<[f64; 4]>().as_ref() {
            Some(a) => (Some((a[0], a[1])), Some((a[2], a[3]))),
            None => (None, None),
        };
        if liees != 0 {
            return remplissage::hachures_liees(&polys, pas, aller, retour).map(|c| a_plat(&c)).ok_or(REFUS);
        }
        let segments = remplissage::hachures(&polys, pas, aller, retour).ok_or(REFUS)?;
        let points = segments.iter().flatten().flat_map(|p| [p.0, p.1]).collect();
        Ok(rendu(points, vec![2; segments.len()], Vec::new()))
    })
}

/// # Safety
/// Voir `Entree::plates`.
#[no_mangle]
pub unsafe extern "C" fn tau_chaine(e: &Entree, tol: f64, sortie: *mut Rendu) -> i32 {
    calcule(sortie, || {
        let polys = e.polylignes().ok_or(REFUS)?;
        if polys.iter().any(Vec::is_empty) || !(tol > 0.0) {
            return Err(REFUS);
        }
        Ok(a_plat(&remplissage::chaine_ouvertes(&polys, tol)))
    })
}

/// `retournes` : `n_retournes` rangs de contours tenus pour des creux.
///
/// # Safety
/// Voir `Entree::plates` ; de même pour `retournes`.
#[no_mangle]
pub unsafe extern "C" fn tau_decale(
    e: &Entree,
    distance: f64,
    retournes: *const u64,
    n_retournes: usize,
    sortie: *mut Rendu,
) -> i32 {
    calcule(sortie, || {
        let polys = e.polylignes().ok_or(REFUS)?;
        let retournes = if n_retournes == 0 { &[] } else { std::slice::from_raw_parts(retournes, n_retournes) };
        decalage::contours(&polys, distance, retournes).map(|c| a_plat(&c)).ok_or(REFUS)
    })
}

/// Les `n_base` premières polylignes sont intouchables, les autres se
/// rognent. `INCHANGE` : trop d'échantillons, rien n'est retiré.
///
/// # Safety
/// Voir `Entree::plates`.
#[no_mangle]
pub unsafe extern "C" fn tau_normalise(e: &Entree, n_base: usize, espacement: f64, sortie: *mut Rendu) -> i32 {
    calcule(sortie, || {
        let polys = e.polylignes().ok_or(REFUS)?;
        let (base, ajoutes) = polys.split_at(n_base);
        match elargissement::normalise(base, ajoutes, espacement) {
            Issue::Fait(c) => Ok(a_plat(&c)),
            Issue::Inchange => Err(INCHANGE),
            Issue::Refus => Err(REFUS),
        }
    })
}

/// L'ordre de gravure. Chaque polyligne n'a que deux points, les bouts d'un
/// tracé ; `fermes` : un octet par tracé. Le rang de chacun revient dans
/// `longueurs`, doublé, plus un s'il se parcourt à l'envers.
///
/// # Safety
/// Voir `Entree::plates` ; `fermes` désigne un octet par polyligne.
#[no_mangle]
pub unsafe extern "C" fn tau_ordre(
    e: &Entree,
    fermes: *const u8,
    x: f64,
    y: f64,
    budget: u64,
    sortie: *mut Rendu,
) -> i32 {
    calcule(sortie, || {
        let (points, longueurs) = e.plates();
        if longueurs.is_empty() || longueurs.iter().any(|&n| n != 2) || points.iter().any(|v| !v.is_finite()) {
            return Err(REFUS);
        }
        let fermes = std::slice::from_raw_parts(fermes, longueurs.len());
        let traces: Vec<Trace> = points
            .chunks_exact(4)
            .zip(fermes)
            .map(|(p, &f)| Trace { debut: (p[0], p[1]), fin: (p[2], p[3]), ferme: f != 0 })
            .collect();
        let ordre = ordre::optimal(&traces, (x, y), budget);
        Ok(rendu(Vec::new(), ordre.iter().map(|&(i, r)| i as u64 * 2 + u64::from(r)).collect(), Vec::new()))
    })
}

/// # Safety
/// Voir `Entree::plates`.
#[no_mangle]
pub unsafe extern "C" fn tau_non_nul(e: &Entree, sortie: *mut Rendu) -> i32 {
    calcule(sortie, || {
        let polys = e.polylignes().ok_or(REFUS)?;
        geom::non_nuls(&polys).map(|c| a_plat(&c)).ok_or(INCHANGE)
    })
}

/// La longueur de chaque polyligne, dans `points`, et ses virages plus serrés
/// que `cos_virage`, dans `longueurs`.
///
/// # Safety
/// Voir `Entree::plates`.
#[no_mangle]
pub unsafe extern "C" fn tau_mesures(e: &Entree, cos_virage: f64, sortie: *mut Rendu) -> i32 {
    calcule(sortie, || {
        let (mut points, longueurs) = e.plates();
        let mut normes = Vec::with_capacity(longueurs.len());
        let mut virages = Vec::with_capacity(longueurs.len());
        for &n in longueurs {
            let (poly, reste) = points.split_at(n as usize * 2);
            let (longueur, v) = mesure::mesure(poly, cos_virage).ok_or(REFUS)?;
            normes.push(longueur);
            virages.push(v);
            points = reste;
        }
        Ok(rendu(normes, virages, Vec::new()))
    })
}

/// Le corps d'un fichier ISO. `mots` : les lignes « outil posé », « outil
/// levé » et la vitesse, séparées par des sauts de ligne.
///
/// # Safety
/// Voir `Entree::plates` ; `mots` désigne `n_mots` octets.
#[no_mangle]
pub unsafe extern "C" fn tau_iso(e: &Entree, mots: *const u8, n_mots: usize, sortie: *mut Rendu) -> i32 {
    calcule(sortie, || {
        let mots = std::str::from_utf8(std::slice::from_raw_parts(mots, n_mots)).map_err(|_| REFUS)?;
        let [pose, leve, vitesse] = mots.split('\n').collect::<Vec<_>>()[..] else {
            return Err(REFUS);
        };
        let (points, longueurs) = e.plates();
        let texte = iso::corps(points, longueurs, pose, leve, vitesse).ok_or(REFUS)?;
        Ok(rendu(Vec::new(), Vec::new(), texte))
    })
}
