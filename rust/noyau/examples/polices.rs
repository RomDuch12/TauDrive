//! Liste les polices vues par le noyau, ou résout des noms donnés.
fn main() {
    let mut p = tau_noyau::polices::Polices::new();
    let noms: Vec<String> = std::env::args().skip(1).collect();
    if noms.is_empty() {
        p.liste().iter().for_each(|(n, f)| println!("{n}|{}", f.replace('/', "\\")));
    }
    for n in noms {
        println!("{n} -> {:?}", p.resoudre(&n));
    }
}
