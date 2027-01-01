//! PDF, et donc Illustrator moderne : tracés et texte de la première page.

use crate::polices::Polices;
use crate::polices_pdf::PolicePdf;
use crate::trace::{blanc, compose, derniers, empile, matrice, nombre, Espacement, Matrice, Rendu, Traceur, IDENTITE};
use crate::{Erreur, Resultat};
use lopdf::{Dictionary, Document, Object};
use std::collections::HashMap;
use std::rc::Rc;

/// La police la plus fréquente parmi les `/BaseFont` du fichier.
fn police_du_document(brut: &[u8]) -> String {
    let motif = b"/BaseFont";
    let mut noms: Vec<(String, usize)> = Vec::new();
    let mut i = 0;
    while let Some(p) = brut[i..].windows(motif.len()).position(|f| f == motif) {
        i += p + motif.len();
        let mut j = i;
        while brut.get(j).is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)) {
            j += 1;
        }
        if brut.get(j) != Some(&b'/') {
            continue;
        }
        let fin = brut[j + 1..]
            .iter()
            .position(|c| !(c.is_ascii_alphanumeric() || b"+-,.".contains(c)))
            .map_or(brut.len(), |n| j + 1 + n);
        let mut nom = String::from_utf8_lossy(&brut[j + 1..fin]).into_owned();
        if nom.is_empty() {
            continue;
        }
        let o = nom.as_bytes();
        // préfixe de sous-ensemble : `ABCDEF+Arial-Bold`
        if o.len() > 7
            && o[6] == b'+'
            && o[..6].iter().any(u8::is_ascii_uppercase)
            && !o[..6].iter().any(u8::is_ascii_lowercase)
        {
            nom = nom[7..].to_string();
        }
        let nom = nom.replace(['-', ','], " ");
        match noms.iter_mut().find(|n| n.0 == nom) {
            Some(n) => n.1 += 1,
            None => noms.push((nom, 1)),
        }
    }
    let max = noms.iter().map(|n| n.1).max().unwrap_or(0);
    noms.into_iter().find(|n| n.1 == max).map(|n| n.0).unwrap_or_default()
}

/// Une entrée de la page, ou celle dont elle hérite.
fn herite<'a>(doc: &'a Document, page: lopdf::ObjectId, cle: &[u8]) -> Option<&'a Object> {
    let mut id = page;
    for _ in 0..32 {
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(o) = d.get(cle) {
            return doc.dereference(o).ok().map(|(_, o)| o);
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn boite(doc: &Document, page: lopdf::ObjectId) -> Option<[f64; 4]> {
    let v: Vec<f64> = herite(doc, page, b"MediaBox")?
        .as_array()
        .ok()?
        .iter()
        .filter_map(|x| doc.dereference(x).ok())
        .filter_map(|(_, x)| reel(x))
        .collect();
    v.try_into().ok()
}

pub fn lire(brut: &[u8], tolerance: f64, polices: &mut Polices) -> Resultat<Traceur> {
    let illisible = |e: String| Erreur(format!("PDF illisible : {e}"));
    let doc = Document::load_mem(brut).map_err(|e| illisible(e.to_string()))?;
    let page = *doc.get_pages().values().next().ok_or_else(|| illisible("aucune page".into()))?;
    let mut b = Traceur::new(tolerance);
    if let Some(m) = boite(&doc, page) {
        b.ctm = [1.0, 0.0, 0.0, 1.0, -m[0].min(m[2]), -m[1].min(m[3])];
        // un plan couché est souvent écrit debout, et tourné à l'affichage
        let (l, h) = ((m[2] - m[0]).abs(), (m[3] - m[1]).abs());
        b.ctm = match herite(&doc, page, b"Rotate").and_then(|o| o.as_i64().ok()).unwrap_or(0).div_euclid(90).rem_euclid(4) {
            1 => compose(b.ctm, [0.0, -1.0, 1.0, 0.0, 0.0, l]),
            2 => compose(b.ctm, [-1.0, 0.0, 0.0, -1.0, l, h]),
            3 => compose(b.ctm, [0.0, 1.0, -1.0, 0.0, h, 0.0]),
            _ => b.ctm,
        };
    }
    let mut donnees = Vec::new();
    for id in doc.get_page_contents(page) {
        let flux = doc
            .get_object(id)
            .and_then(Object::as_stream)
            .map_err(|e| Erreur(format!("flux PDF illisible : {e}")))?;
        donnees.extend(flux.decompressed_content().unwrap_or_else(|_| flux.content.clone()));
        donnees.push(b'\n');
    }
    let ressources = herite(&doc, page, b"Resources").and_then(|o| o.as_dict().ok());
    let mut c = Contexte { doc: &doc, nom: police_du_document(brut), polices, groupes: 0, ouvertes: HashMap::new() };
    flux(&mut b, &donnees, &mut c, ressources, 0)?;
    b.fin();
    Ok(b)
}

/// Une chaîne plus longue n'en est pas une : une parenthèse jamais fermée.
const CHAINE_MAX: usize = 65_536;

/// Les jetons d'un flux PDF. À la différence du PostScript : une chaîne a
/// des parenthèses imbriquées, un nom s'arrête à la barre du suivant, et
/// les octets d'une image écrite dans le flux (`BI … ID … EI`) sont sautés.
struct Flux<'a> {
    d: &'a [u8],
    i: usize,
}

impl<'a> Flux<'a> {
    /// La taille de la chaîne qui s'ouvre ici, si elle se ferme.
    fn chaine(&self) -> Option<usize> {
        let d = &self.d[self.i..self.d.len().min(self.i + CHAINE_MAX)];
        let (mut j, mut profondeur) = (0, 0);
        while let Some(&c) = d.get(j) {
            j += if c == b'\\' { 2 } else { 1 };
            match c {
                b'(' => profondeur += 1,
                b')' => {
                    profondeur -= 1;
                    if profondeur == 0 {
                        return Some(j);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Ce qui suit l'image commencée ici : `EI` seul entre deux blancs.
    fn fin_image(&self) -> usize {
        (self.i..self.d.len().saturating_sub(2))
            .find(|&k| blanc(self.d[k]) && &self.d[k + 1..k + 3] == b"EI" && self.d.get(k + 3).is_none_or(|&c| blanc(c)))
            .map_or(self.d.len(), |k| k + 3)
    }
}

impl<'a> Iterator for Flux<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        let mot = |r: &[u8]| r.iter().position(|&c| blanc(c) || b"[]{}()<>%/".contains(&c)).unwrap_or(r.len());
        loop {
            let c = *self.d.get(self.i)?;
            let reste = &self.d[self.i..];
            let taille = match c {
                _ if blanc(c) => None,
                b'%' => Some(reste.iter().position(|c| matches!(c, b'\r' | b'\n')).unwrap_or(reste.len())),
                b'(' => self.chaine(),
                b'<' if reste.get(1) == Some(&b'<') => Some(2),
                b'>' if reste.get(1) == Some(&b'>') => Some(2),
                b'<' => reste.iter().position(|&c| c == b'>').map(|p| p + 1),
                b'[' | b']' | b'{' | b'}' => Some(1),
                b')' | b'>' => None,
                b'/' => Some(1 + mot(&reste[1..])),
                _ => Some(mot(reste)),
            };
            let Some(t) = taille else {
                self.i += 1;
                continue;
            };
            self.i += t;
            if &reste[..t] == b"ID" {
                self.i = self.fin_image();
                continue;
            }
            return Some(&reste[..t]);
        }
    }
}

/// Les octets d'une chaîne `(…)` ou `<…>` : des codes de la police en
/// cours, qui seule dit ce qu'ils dessinent.
fn chaine(jeton: &[u8]) -> Vec<u8> {
    if jeton[0] == b'<' {
        let chiffres: Vec<u8> = jeton.iter().filter_map(|&c| char::from(c).to_digit(16)).map(|v| v as u8).collect();
        return chiffres.chunks(2).map(|p| p[0] << 4 | p.get(1).copied().unwrap_or(0)).collect();
    }
    let d = &jeton[1..jeton.len() - 1];
    let mut out = Vec::with_capacity(d.len());
    let mut i = 0;
    while i < d.len() {
        if d[i] != b'\\' || i + 1 >= d.len() {
            out.push(d[i]);
            i += 1;
            continue;
        }
        let s = d[i + 1];
        i += 2;
        match s {
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'0'..=b'7' => {
                let mut v = u32::from(s - b'0');
                for _ in 0..2 {
                    let Some(c @ b'0'..=b'7') = d.get(i) else { break };
                    v = v * 8 + u32::from(c - b'0');
                    i += 1;
                }
                out.push(v as u8);
            }
            b'\r' => i += usize::from(d.get(i) == Some(&b'\n')), // ligne repliée
            b'\n' => {}
            _ => out.push(s),
        }
    }
    out
}

enum Element {
    Texte(Vec<u8>),
    Decalage(f64),
}

/// L'état du texte, que `q` met de côté et que `Q` rend.
#[derive(Clone)]
struct Etat {
    esp: Espacement,
    tl: f64,
    tfs: f64,
    /// Mode de rendu : 3 et 7 n'affichent rien.
    tr: f64,
    police: Option<Rc<PolicePdf>>,
}

fn decale(x: f64, y: f64) -> Matrice {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

/// Groupes ouverts l'un dans l'autre, et au total : dix groupes de dix
/// groupes, neuf fois de suite, en feraient un milliard.
const GROUPES_IMBRIQUES: usize = 16;
const GROUPES_MAX: usize = 10_000;

struct Contexte<'a> {
    doc: &'a Document,
    nom: String,
    polices: &'a mut Polices,
    groupes: usize,
    /// Polices du fichier déjà ouvertes, par dictionnaire et par nom.
    ouvertes: HashMap<(usize, Vec<u8>), Option<Rc<PolicePdf>>>,
}

impl<'a> Contexte<'a> {
    fn suit(&self, d: &'a Dictionary, cle: &[u8]) -> Option<&'a Object> {
        self.doc.dereference(d.get(cle).ok()?).ok().map(|(_, o)| o)
    }

    /// La police appelée `nom` dans ces ressources.
    fn police(&mut self, r: Option<&'a Dictionary>, nom: &[u8]) -> Option<Rc<PolicePdf>> {
        let cle = (std::ptr::from_ref(r?) as usize, nom.to_vec());
        if let Some(p) = self.ouvertes.get(&cle) {
            return p.clone();
        }
        let objet = || self.suit(self.suit(r?, b"Font")?.as_dict().ok()?, nom)?.as_dict().ok();
        let p = objet().map(|d| Rc::new(PolicePdf::lire(self.doc, d)));
        self.ouvertes.insert(cle, p.clone());
        p
    }

    /// Dessine une chaîne et rend son avance ; lève `illisible` si elle ne se lit pas.
    fn ecrire(&mut self, b: &mut Traceur, octets: &[u8], tm: Matrice, e: &Etat, illisible: &mut bool) -> Resultat<f64> {
        let visible = !matches!(e.tr.trunc() as i64, 3 | 7);
        let Some(p) = &e.police else {
            if octets.iter().any(|c| *c < 32 && !b"\t\n\r".contains(c)) {
                // des codes sans leur police : on ne sait pas quoi écrire
                *illisible = true;
                return Ok(0.0);
            }
            let texte = encoding_rs::WINDOWS_1252.decode_without_bom_handling(octets).0;
            return b.texte(self.polices, &texte, tm, e.tfs, e.esp, Rendu { nom: &self.nom, voulue: 0.0, visible });
        };
        if !p.lisible() {
            *illisible = true;
            return Ok(0.0);
        }
        if p.incorporee() {
            return Ok(b.codes(p, octets, tm, e.tfs, e.esp, visible));
        }
        *illisible |= !octets.is_empty() && !p.connus(octets);
        let nom = if p.nom.is_empty() { &self.nom } else { &p.nom };
        b.texte(self.polices, &p.texte(octets), tm, e.tfs, e.esp, Rendu { nom, voulue: p.largeur_de(octets), visible })
    }

    /// Le groupe de tracés appelé `nom`, ou rien si c'est une image.
    fn groupe(&mut self, r: Option<&'a Dictionary>, nom: &[u8], profondeur: usize) -> Option<(Vec<u8>, Matrice, Option<&'a Dictionary>)> {
        let objet = self.suit(self.suit(r?, b"XObject")?.as_dict().ok()?, nom)?.as_stream().ok()?;
        let genre = self.suit(&objet.dict, b"Subtype")?.as_name().ok()?;
        if genre != b"Form" || profondeur >= GROUPES_IMBRIQUES || self.groupes >= GROUPES_MAX {
            return None;
        }
        self.groupes += 1;
        let valeurs: Vec<f64> = self
            .suit(&objet.dict, b"Matrix")
            .and_then(|o| o.as_array().ok())
            .map(|v| v.iter().filter_map(|x| self.doc.dereference(x).ok()).filter_map(|(_, x)| reel(x)).collect())
            .unwrap_or_default();
        Some((
            objet.decompressed_content().unwrap_or_else(|_| objet.content.clone()),
            valeurs.try_into().unwrap_or(IDENTITE),
            self.suit(&objet.dict, b"Resources").and_then(|o| o.as_dict().ok()).or(r),
        ))
    }
}

fn reel(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(n) => Some(*n as f64),
        Object::Real(r) => Some(*r),
        _ => None,
    }
}

/// Un nom PDF sans sa barre, ses codes `#20` rendus.
fn nom_pdf(j: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (Vec::new(), 1);
    while i < j.len() {
        let code = (j[i] == b'#').then(|| j.get(i + 1..i + 3)).flatten();
        let code = code.filter(|h| h.iter().all(u8::is_ascii_hexdigit));
        match code.and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(j[i]);
                i += 1;
            }
        }
    }
    out
}

fn flux<'a>(b: &mut Traceur, donnees: &[u8], cx: &mut Contexte<'a>, ressources: Option<&'a Dictionary>, profondeur: usize) -> Resultat<()> {
    let mut objet = Vec::new();
    let mut pile: Vec<f64> = Vec::new();
    let (mut tm, mut tlm) = (IDENTITE, IDENTITE);
    let mut e = Etat { esp: Espacement { tc: 0.0, tw: 0.0, tz: 100.0, ts: 0.0 }, tl: 0.0, tfs: 0.0, tr: 0.0, police: None };
    let mut etats: Vec<Etat> = Vec::new();
    let mut dernier = Vec::new();
    let mut ouvert = false;
    let mut tableau: Vec<Element> = Vec::new();

    let (mut code, mut decoupe) = (false, false);

    for j in (Flux { d: donnees, i: 0 }) {
        match j[0] {
            b'(' | b'<' if j != b"<<" => {
                if ouvert {
                    tableau.push(Element::Texte(chaine(j)));
                } else {
                    dernier = chaine(j);
                }
                continue;
            }
            b'/' => {
                objet = nom_pdf(j);
                continue;
            }
            b'%' | b'<' | b'>' | b'{' | b'}' => continue,
            b'[' => {
                ouvert = true;
                tableau.clear();
                continue;
            }
            b']' => {
                ouvert = false;
                continue;
            }
            _ => {}
        }
        if let Some(v) = nombre(j) {
            if ouvert {
                tableau.push(Element::Decalage(v));
            } else {
                empile(&mut pile, v);
            }
            continue;
        }
        let d = |n: usize| derniers(&pile, n);
        let un = pile.last().copied();
        match j {
            b"m" => {
                if let Some(a) = d(2) {
                    b.va(a[0], a[1]);
                }
            }
            b"l" => {
                if let Some(a) = d(2) {
                    b.ligne(a[0], a[1]);
                }
            }
            b"c" => {
                if let Some(a) = d(6) {
                    b.courbe(a[0], a[1], a[2], a[3], a[4], a[5]);
                }
            }
            b"v" => {
                if let Some(a) = d(4) {
                    b.courbe_v(a);
                }
            }
            b"y" => {
                if let Some(a) = d(4) {
                    b.courbe(a[0], a[1], a[2], a[3], a[2], a[3]);
                }
            }
            b"re" => {
                if let Some(a) = d(4) {
                    let (x, y, w, h) = (a[0], a[1], a[2], a[3]);
                    b.va(x, y);
                    b.ligne(x + w, y);
                    b.ligne(x + w, y + h);
                    b.ligne(x, y + h);
                    b.ferme();
                    b.range();
                }
            }
            // une découpe borne ce qui suit, elle n'est pas gravée ; un tracé
            // sans couleur, lui, l'est
            b"n" if std::mem::take(&mut decoupe) => b.abandonne(),
            b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                decoupe = false;
                b.fin();
            }
            b"q" => {
                b.garde();
                etats.push(e.clone());
            }
            b"Q" => {
                // et rien de plus : la matrice garde l'échelle que beaucoup
                // d'exporteurs posent en tête de page
                b.rend();
                if let Some(avant) = etats.pop() {
                    e = avant;
                }
            }
            b"cm" => {
                if let Some(m) = matrice(&pile) {
                    b.concat(m);
                }
            }
            b"h" => b.ferme(),
            b"W" | b"W*" => decoupe = true,
            b"Do" => match cx.groupe(ressources, &objet, profondeur) {
                Some((dedans, m, r)) => {
                    let (ctm, avant) = (b.ctm, b.pile.clone());
                    b.concat(m);
                    flux(b, &dedans, cx, r, profondeur + 1)?;
                    b.fin();
                    b.ctm = ctm;
                    b.pile = avant;
                }
                None => b.images += 1,
            },
            b"BI" => b.images += 1,
            b"BT" => {
                tm = IDENTITE;
                tlm = IDENTITE;
                code = false;
            }
            b"ET" => b.textes += usize::from(std::mem::take(&mut code)),
            b"Tf" => {
                if let Some(taille) = un {
                    e.tfs = taille;
                    e.police = cx.police(ressources, &objet);
                }
            }
            b"Tr" => e.tr = un.unwrap_or(e.tr),
            b"Tm" => {
                if let Some(m) = matrice(&pile) {
                    tm = m;
                    tlm = m;
                }
            }
            b"Td" | b"TD" => {
                if let Some(a) = d(2) {
                    if j == b"TD" {
                        e.tl = -a[1];
                    }
                    tlm = compose(decale(a[0], a[1]), tlm);
                    tm = tlm;
                }
            }
            b"T*" => {
                tlm = compose(decale(0.0, -e.tl), tlm);
                tm = tlm;
            }
            b"TL" => e.tl = un.unwrap_or(e.tl),
            b"Tc" => e.esp.tc = un.unwrap_or(e.esp.tc),
            b"Tw" => e.esp.tw = un.unwrap_or(e.esp.tw),
            b"Tz" => e.esp.tz = un.unwrap_or(e.esp.tz),
            b"Ts" => e.esp.ts = un.unwrap_or(e.esp.ts),
            b"Tj" | b"'" | b"\"" => {
                if j == b"\"" {
                    if let Some(a) = d(2) {
                        e.esp.tw = a[0];
                        e.esp.tc = a[1];
                    }
                }
                if j != b"Tj" {
                    tlm = compose(decale(0.0, -e.tl), tlm);
                    tm = tlm;
                }
                let t = std::mem::take(&mut dernier);
                let avance = cx.ecrire(b, &t, tm, &e, &mut code)?;
                tm = compose(decale(avance, 0.0), tm);
            }
            b"TJ" => {
                for element in std::mem::take(&mut tableau) {
                    let avance = match element {
                        Element::Texte(t) => cx.ecrire(b, &t, tm, &e, &mut code)?,
                        // en millièmes de cadratin, et à rebours
                        Element::Decalage(v) => -v / 1000.0 * e.tfs * e.esp.tz / 100.0,
                    };
                    tm = compose(decale(avance, 0.0), tm);
                }
            }
            _ => {}
        }
        pile.clear();
        if b.plein() {
            b.tronque = true;
            return Ok(());
        }
    }
    Ok(())
}
