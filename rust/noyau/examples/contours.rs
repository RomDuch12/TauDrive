//! Contours d'un texte dans chaque police reçue sur l'entrée standard :
//! `désignation<TAB>nombre de contours<TAB>points<TAB>somme<TAB>avance`.
use std::io::BufRead;
fn main() {
    let texte = std::env::args().nth(1).unwrap_or_else(|| "HÉAgj&8Ø +".into());
    let mut p = tau_noyau::polices::Polices::new();
    for spec in std::io::stdin().lock().lines().map_while(Result::ok) {
        let spec = spec.trim();
        let c = p.contours(&texte, 10.0, spec, 0.02, false).unwrap_or_default();
        let s: f64 = c.iter().flatten().map(|q| q.0 + 3.0 * q.1).sum();
        println!(
            "{spec}\t{}\t{}\t{s:.5}\t{:.6}\t{:.6}",
            c.len(),
            c.iter().map(Vec::len).sum::<usize>(),
            p.largeur(&texte, 10.0, spec, false).unwrap_or(0.0),
            p.rapport_cadratin(spec).unwrap_or(0.0)
        );
    }
}
