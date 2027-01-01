//! Lignes de repère : LEADER et MULTILEADER, qui ne portent pas leur
//! dessin mais de quoi le refaire.

use super::entites::{Entite, Forme, TexteMultiple};
use super::fichier::{point, unicode, Brute, Dessin, Jeton};
use super::maths::*;

/// La flèche pleine d'AutoCAD, pointe en `p`, tournée de `angle` radians.
fn fleche(calque: &str, p: V3, taille: f64, angle: f64) -> Entite {
    let h = (18.924644_f64 / 2.0).to_radians().sin() * taille;
    let m = M44::rotation(Z, angle);
    let q = [v3(-taille, h, 0.0), NUL, v3(-taille, -h, 0.0)].map(|v| m.dir(v) + p);
    Entite { genre: "SOLID".into(), calque: calque.into(), forme: Forme::Quad { p: [q[0], q[1], q[2], q[2]], ext: Z } }
}

fn ligne(calque: &str, a: V3, b: V3) -> Entite {
    Entite { genre: "LINE".into(), calque: calque.into(), forme: Forme::Ligne(a, b) }
}

fn courbe(calque: &str, passages: Vec<V3>, tangentes: (V3, V3)) -> Entite {
    let s = Spline { degre: 3, passages, tangentes: Some(tangentes), ..Default::default() };
    Entite { genre: "SPLINE".into(), calque: calque.into(), forme: Forme::Spline(s) }
}

/// Les valeurs de style qu'une entité surcharge : `1070 code, valeur`.
fn surcharge<'a>(e: &Brute<'a>, code: i64) -> Option<Jeton<'a>> {
    let debut = e.jetons.iter().position(|j| j.c == 1000 && j.v.trim() == "DSTYLE")?;
    e.jetons[debut + 1..]
        .iter()
        .skip_while(|j| j.c == 1002)
        .take_while(|j| j.c != 1002)
        .collect::<Vec<_>>()
        .chunks_exact(2)
        .find(|c| c[0].i() == code)
        .map(|c| *c[1])
}

pub fn repere(d: &Dessin, e: &Brute, m: Option<&M44>) -> Vec<Entite> {
    let calque = e.calque();
    let place = |p: V3| m.map_or(p, |m| m.pt(p));
    let mut s: Vec<V3> =
        (0..e.jetons.len()).filter(|&i| e.jetons[i].c == 10).map(|i| place(point(&e.jetons, i))).collect();
    if s.len() < 2 {
        return Vec::new();
    }
    let style = d.cotes.get(&unicode(e.s(3).unwrap_or("Standard")).to_lowercase());
    let valeur = |code: i32| surcharge(e, i64::from(code)).or_else(|| style.and_then(|s| s.jeton(code).copied()));
    let nombre = |code: i32, defaut: f64| valeur(code).map_or(defaut, |j| j.f());
    let echelle = Some(nombre(40, 1.0)).filter(|v| *v != 0.0).unwrap_or(1.0);
    let bit = |c: i32| e.i(c).unwrap_or(1) != 0;
    let largeur = e.f(41).unwrap_or(1.0);
    if e.i(73) == Some(0) && bit(75) && nombre(77, 1.0) != 0.0 && largeur > 0.0 {
        let mut h = e.p(211).unwrap_or(X);
        if let Some(m) = m {
            h = m.dir(h);
        }
        if bit(74) {
            h = -h;
        }
        s.push(s[s.len() - 1] + h * (nombre(147, 0.625) * echelle + largeur));
    }
    let mut out = Vec::new();
    let n = s.len();
    if e.i(72) == Some(1) {
        out.push(courbe(&calque, s.clone(), (s[1] - s[0], s[n - 1] - s[n - 2])));
    } else {
        out.extend(s.windows(2).map(|w| ligne(&calque, w[0], w[1])));
    }
    if bit(71) {
        let taille = nombre(41, 2.5) * echelle;
        let angle = (s[0] - s[1]).direction();
        let id = valeur(341).map(|j| j.v.trim().to_uppercase()).unwrap_or_default();
        match d.noms_blocs.get(&id).and_then(|nom| d.bloc(nom)) {
            Some(b) => {
                let r = M44::rotation(Z, angle);
                let n = M44 { ux: r.ux * taille, uy: r.uy * taille, uz: r.uz * taille, t: NUL };
                let n = M44 { t: s[0] - n.dir(b.base), ..n };
                out.extend(b.entites.iter().map(Entite::lire).flat_map(|e| e.transforme(&n)));
            }
            None => out.push(fleche(&calque, s[0], taille, angle)),
        }
    }
    out
}

/// Un repère multiple : ce qu'il dessine, et les blocs qu'il pose.
pub fn multiple(d: &Dessin, e: &Brute) -> (Vec<Entite>, Vec<(String, M44)>) {
    let calque = e.calque();
    let (mut out, mut blocs) = (Vec::new(), Vec::new());
    let j = &e.jetons;
    // le contexte, puis les réglages de l'entité
    let Some(debut) = j.iter().position(|t| t.c == 300 && t.v.contains("CONTEXT_DATA")) else {
        return (out, blocs);
    };
    let fin = j[debut..].iter().position(|t| t.c == 301).map_or(j.len(), |n| debut + n);
    let premier = j[debut..fin].iter().position(|t| t.c == 302).map_or(fin, |n| debut + n);
    let bout = |a: usize, b: usize| Brute { genre: "", jetons: j[a..b].to_vec(), sommets: Vec::new() };
    let (ctx, regles) = (bout(debut + 1, premier), bout(fin, j.len()));
    let echelle = ctx.f(40).unwrap_or(1.0);
    if echelle.abs() <= 1e-9 {
        return (out, blocs);
    }
    // ce qui suit 290 est le texte, ce qui suit 296 le bloc
    if ctx.i(290) == Some(1) {
        out.push(Entite {
            genre: "MTEXT".into(),
            calque: calque.clone(),
            forme: Forme::TexteMultiple(TexteMultiple {
                texte: unicode(ctx.s(304).unwrap_or("")),
                style: ctx
                    .s(340)
                    .and_then(|h| d.styles_par_id.get(&h.trim().to_uppercase()).cloned())
                    .unwrap_or_else(|| "Standard".into()),
                insertion: ctx.p(12).unwrap_or_default(),
                hauteur: ctx.f(41).unwrap_or(0.0),
                ancrage: ctx.i(171).unwrap_or(1),
                interligne: ctx.f(45).unwrap_or(1.0).clamp(0.25, 4.0),
                pas_fixe: ctx.i(170) == Some(2),
                largeur: ctx.f(43).unwrap_or(0.0) * echelle,
                rotation: None,
                direction: ctx.p(13),
                ext: ctx.p(11).filter(|v| v.norme() > 1e-12).unwrap_or(Z),
            }),
        });
    } else if ctx.i(296) == Some(1) {
        if let Some(nom) = ctx.s(341).and_then(|h| d.noms_blocs.get(&h.trim().to_uppercase())) {
            let o = Ocs::new(ctx.p(14).filter(|v| v.norme() > 1e-12).unwrap_or(Z));
            let k = ctx.p(16).unwrap_or(v3(1.0, 1.0, 1.0));
            let m = M44 { ux: o.ux * k.x, uy: o.uy * k.y, uz: o.uz * k.z, t: NUL }
                .puis(&M44::rotation(o.uz, ctx.f(46).unwrap_or(0.0)));
            blocs.push((nom.clone(), M44 { t: ctx.p(15).unwrap_or_default(), ..m }));
        }
    }
    let genre = regles.i(170).unwrap_or(1);
    if genre == 0 {
        return (out, blocs);
    }
    let coude = regles.i(291).unwrap_or(1) != 0 && genre != 2;
    let taille = ctx.f(140).unwrap_or(4.0);
    let bloc_fleche = regles
        .s(342)
        .and_then(|h| d.noms_blocs.get(&h.trim().to_uppercase()))
        .filter(|n| d.bloc(n).is_some());
    let mut i = premier;
    while i < fin {
        let suite = j[i + 1..fin].iter().position(|t| t.c == 302).map_or(fin, |n| i + 1 + n);
        let groupe = &j[i..suite];
        i = suite;
        let tete = groupe.iter().position(|t| t.c == 304).unwrap_or(groupe.len());
        let g = Brute { genre: "", jetons: groupe[..tete].to_vec(), sommets: Vec::new() };
        let horizontal = groupe.iter().find(|t| t.c == 271).is_none_or(|t| t.i() == 0);
        let bout = g.p(10).unwrap_or_default();
        let l = g.f(40).unwrap_or(1.0);
        let v = g.p(11).filter(|v| g.i(291) == Some(1) && v.norme() > 1e-12).unwrap_or(X).unite(l);
        let mut k = tete;
        while k < groupe.len() {
            let f = groupe[k + 1..].iter().position(|t| t.c == 304).map_or(groupe.len(), |n| k + 1 + n);
            let mut s: Vec<V3> = (k..f).filter(|&n| groupe[n].c == 10).map(|n| point(groupe, n)).collect();
            k = f;
            if !horizontal || coude {
                s.push(bout);
            }
            if horizontal {
                s.push(bout + v);
            }
            if s.len() < 2 || s[0].egal(s[1]) {
                continue;
            }
            let dir = (s[1] - s[0]).unite(1.0);
            let angle = dir.direction() + std::f64::consts::PI;
            match bloc_fleche {
                Some(nom) => {
                    let r = M44::rotation(Z, angle);
                    let m = M44 { ux: r.ux * taille, uy: r.uy * taille, uz: r.uz * taille, t: s[0] };
                    blocs.push((nom.clone(), m));
                }
                None => out.push(fleche(&calque, s[0], taille, angle)),
            }
            s[0] = s[0] + dir * taille;
            if genre == 1 {
                out.extend(s.windows(2).map(|w| ligne(&calque, w[0], w[1])));
            } else {
                let arrivee = if horizontal { v } else { s[s.len() - 1] - s[s.len() - 2] };
                out.push(courbe(&calque, s, (dir, arrivee)));
            }
        }
    }
    (out, blocs)
}
