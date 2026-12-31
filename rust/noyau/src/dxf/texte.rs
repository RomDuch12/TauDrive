//! TEXT et MTEXT en contours, dans les unités du dessin.

use super::entites::{Texte, TexteMultiple};
use super::fichier::Dessin;
use crate::geom::Polyligne;
use crate::polices::Polices;
use crate::rapport::Rapport;
use crate::Resultat;

/// Le nom de police d'un style : le fichier s'il est TrueType, sinon le
/// nom du style.
fn police(d: &Dessin, style: &str) -> String {
    // un texte sans style prend le style « Standard » du dessin
    let style = if style.is_empty() { "Standard" } else { style };
    let fichier = d.styles.get(&style.to_lowercase()).map_or("", |s| s.as_str());
    let bas = fichier.to_lowercase();
    if [".ttf", ".ttc", ".otf"].iter().any(|s| bas.ends_with(s)) {
        let nom = fichier.rsplit(['/', '\\']).next().unwrap_or(fichier);
        return nom[..nom.len() - 4].to_string();
    }
    style.to_string()
}

/// `^I` et consorts : codes de contrôle d'un MTEXT.
fn accents(t: &str) -> Vec<char> {
    let mut out = Vec::new();
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        match it.peek() {
            Some(&s) if c == '^' && s != '\n' => {
                out.extend(char::from_u32((s as i64 - 64).rem_euclid(126) as u32));
                it.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// Le texte d'un MTEXT, codes de mise en forme retirés.
fn nu(texte: &str) -> String {
    let c = accents(&texte.replace('\r', "").replace('\n', "\\P"));
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let k = c[i];
        i += 1;
        match k {
            '\\' => {
                let Some(&k) = c.get(i) else { break };
                i += 1;
                match k {
                    '\\' | '{' | '}' => out.push(k),
                    'P' => out.push('\n'),
                    'N' => out.push(' '),
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' | 'X' => {}
                    _ => match c[i..].iter().position(|&x| x == ';') {
                        Some(n) => {
                            if k == 'S' {
                                out.extend(&c[i..i + n]);
                            }
                            i += n + 1;
                        }
                        None => {
                            if k == 'S' {
                                out.extend(&c[i..]);
                            }
                            out.push('\\');
                            out.push(k);
                        }
                    },
                }
            }
            '{' | '}' => {}
            '%' if c.get(i) == Some(&'%') => {
                i += 1;
                let Some(&k) = c.get(i) else { break };
                i += 1;
                match k.to_ascii_lowercase() {
                    'c' => out.push('Ø'),
                    'd' => out.push('°'),
                    'p' => out.push('±'),
                    _ => out.extend(['%', '%', k]),
                }
            }
            _ => out.push(k),
        }
    }
    if !texte.contains("\\S") {
        return out;
    }
    // une tolérance empilée se rend en ligne : +0,06/+0,02
    let mut ligne = String::new();
    let mut reste = out.as_str();
    while let Some(i) = reste.find(['^', '#']) {
        ligne.push_str(reste[..i].trim_end());
        ligne.push('/');
        reste = reste[i + 1..].trim_start();
    }
    ligne + reste
}

#[derive(Clone, Copy, PartialEq)]
enum Colonne {
    Gauche,
    Centre,
    Droite,
}

#[derive(Clone, Copy, PartialEq)]
enum Rang {
    Base,
    Haut,
    Milieu,
    Bas,
}

struct Pose<'t> {
    lignes: Vec<&'t str>,
    hauteur: f64,
    pas: f64,
    colonne: Colonne,
    rang: Rang,
    /// Milieu compté sur les capitales seules (TEXT).
    simple: bool,
    largeur: f64,
    oblique: f64,
    rotation: f64,
    ou: (f64, f64),
}

fn pose(p: &Pose, nom: &str, tolerance: f64, polices: &mut Polices, r: &mut Rapport) -> Resultat<Vec<Polyligne>> {
    let (spec, exacte) = polices.resoudre(nom)?;
    if !exacte {
        Rapport::compte(&mut r.substitutions, nom);
    }
    let cisaille = if p.oblique != 0.0 { p.oblique.to_radians().tan() } else { 0.0 };
    let mut largeurs = Vec::new();
    for l in &p.lignes {
        largeurs.push(polices.largeur(l, p.hauteur, &spec)? * p.largeur);
    }
    let bloc = largeurs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let bas = -p.pas * (p.lignes.len() - 1) as f64 - p.hauteur * 0.25;
    let dx = match p.colonne {
        Colonne::Gauche => 0.0,
        Colonne::Centre => -bloc / 2.0,
        Colonne::Droite => -bloc,
    };
    let dy = match p.rang {
        Rang::Base => 0.0,
        Rang::Haut => -p.hauteur,
        Rang::Bas => -bas,
        Rang::Milieu if p.simple => -p.hauteur / 2.0,
        Rang::Milieu => -(p.hauteur + bas) / 2.0,
    };
    let (s, c) = p.rotation.to_radians().sin_cos();
    let mut out = Vec::new();
    for (i, (l, largeur)) in p.lignes.iter().zip(&largeurs).enumerate() {
        if l.trim().is_empty() {
            continue;
        }
        let x0 = match p.colonne {
            Colonne::Gauche => 0.0,
            Colonne::Centre => (bloc - largeur) / 2.0,
            Colonne::Droite => bloc - largeur,
        };
        let y0 = -(i as f64) * p.pas;
        for poly in polices.contours(l, p.hauteur, &spec, tolerance)? {
            out.push(
                poly.into_iter()
                    .map(|(x, y)| {
                        let (x, y) = (x * p.largeur + y * cisaille + x0 + dx, y + y0 + dy);
                        (x * c - y * s + p.ou.0, x * s + y * c + p.ou.1)
                    })
                    .collect(),
            );
        }
    }
    Ok(out)
}

/// Codes d'un TEXT : `%%c` Ø, `%%d` °, `%%p` ±, `%%%` %, `%%216` le
/// caractère 216 ; `%%u`, `%%o` et `%%k` soulignent, surlignent ou barrent.
fn codes(texte: &str) -> String {
    let (mut out, mut reste) = (String::new(), texte);
    while let Some(i) = reste.find("%%") {
        out.push_str(&reste[..i]);
        let suite = &reste[i + 2..];
        let numero = suite
            .get(..3)
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| *n >= 32);
        let court = match suite.as_bytes().first().map(u8::to_ascii_lowercase) {
            Some(b'c') => Some("Ø"),
            Some(b'd') => Some("°"),
            Some(b'p') => Some("±"),
            Some(b'%') => Some("%"),
            Some(b'u' | b'o' | b'k') => Some(""),
            _ => None,
        };
        if let Some(n) = numero {
            out.push(char::from(n));
            reste = &suite[3..];
        } else if let Some(c) = court {
            out.push_str(c);
            reste = &suite[1..];
        } else {
            // `%%` sans suite connue : un pas de plus, et on relit
            out.push('%');
            reste = &reste[i + 1..];
        }
    }
    out + reste
}

pub fn simple(d: &Dessin, x: &Texte, tol: f64, polices: &mut Polices, r: &mut Rapport) -> Resultat<Vec<Polyligne>> {
    let texte = codes(&x.texte);
    if texte.trim().is_empty() || !(x.hauteur > 0.0) {
        return Ok(Vec::new());
    }
    let colonne = match x.halign {
        2 => Colonne::Droite,
        1 | 4 => Colonne::Centre,
        _ => Colonne::Gauche,
    };
    let rang = match (x.halign, x.valign) {
        (4, _) | (_, 2) => Rang::Milieu,
        (_, 1) => Rang::Bas,
        (_, 3) => Rang::Haut,
        _ => Rang::Base,
    };
    // hors gauche / ligne de base, c'est le second point qui compte
    let second = x.second.filter(|_| (x.halign != 0 || x.valign != 0) && x.halign != 3 && x.halign != 5);
    let ou = second.unwrap_or(x.insertion);
    let p = Pose {
        lignes: vec![&texte],
        hauteur: x.hauteur,
        pas: x.hauteur * 1.667,
        colonne,
        rang,
        simple: true,
        largeur: if x.largeur > 0.0 { x.largeur } else { 1.0 },
        oblique: x.oblique,
        rotation: x.rotation,
        ou: (ou.x, ou.y),
    };
    pose(&p, &police(d, &x.style), tol, polices, r)
}

pub fn multiple(d: &Dessin, x: &TexteMultiple, tol: f64, polices: &mut Polices, r: &mut Rapport) -> Resultat<Vec<Polyligne>> {
    let texte = nu(&x.texte);
    if texte.trim().is_empty() || !(x.hauteur > 0.0) {
        return Ok(Vec::new());
    }
    let colonne = match x.ancrage % 3 {
        1 => Colonne::Gauche,
        0 => Colonne::Droite,
        _ => Colonne::Centre,
    };
    let rang = match x.ancrage {
        ..=3 => Rang::Haut,
        7.. => Rang::Bas,
        _ => Rang::Milieu,
    };
    let p = Pose {
        lignes: texte.split('\n').collect(),
        hauteur: x.hauteur,
        pas: x.hauteur * 1.667 * x.interligne,
        colonne,
        rang,
        simple: false,
        largeur: 1.0,
        oblique: 0.0,
        // la direction, quand elle est donnée, l'emporte sur l'angle
        rotation: x
            .direction
            .filter(|v| v.x.hypot(v.y) > 1e-12)
            .map_or(x.rotation.unwrap_or(0.0), |v| v.y.atan2(v.x).to_degrees()),
        ou: (x.insertion.x, x.insertion.y),
    };
    pose(&p, &police(d, &x.style), tol, polices, r)
}

#[cfg(test)]
mod tests {
    use super::{codes, nu};

    #[test]
    fn codes_d_un_texte() {
        assert_eq!(codes("%%C10 %%p0,1 90%%d %%uA%%u 5%%% %%216 %%x %%999"), "Ø10 ±0,1 90° A 5% Ø %%x %%999");
    }

    #[test]
    fn codes_retires() {
        assert_eq!(nu(r"{\fArial|b0;%%c10}\PH7"), "Ø10\nH7");
        assert_eq!(nu(r"10\S+0,06#+0,02;"), "10+0,06/+0,02");
        assert_eq!(nu(r"a\H2x;b \\ 5%"), r"ab \ 5%");
    }
}
