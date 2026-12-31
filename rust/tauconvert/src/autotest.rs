//! `--autotest` : ce que l'exécutable livré sait faire, vérifié par
//! lui-même. Ni registre ni dessin de l'utilisateur ne sont touchés.

use crate::{fenetre, menu, sortie};
use tau_noyau::convert::{convertir, lire, SOURCES, TOLERANCE_MM};
use tau_noyau::ecriture::CIBLES;
use tau_noyau::polices::Polices;

const DESSIN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60">
<rect x="10" y="10" width="80" height="40" fill="none"/></svg>"#;
const TEXTE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60">
<text x="10" y="40" font-family="Arial" font-size="10">Hé</text></svg>"#;

pub fn lancer() -> u8 {
    let bac = std::env::temp_dir().join(format!("tauconvert-autotest-{}", std::process::id()));
    let mut controles: Vec<(&str, bool, String)> = Vec::new();
    let mut p = Polices::new();
    let source = bac.join("cote.svg");
    let dehors = bac.join("sortie");
    let pret = std::fs::create_dir_all(&bac)
        .and_then(|()| std::fs::write(&source, DESSIN))
        .and_then(|()| std::fs::write(bac.join("texte.svg"), TEXTE));
    controles.push(("dossier de passage : créé", pret.is_ok(), bac.display().to_string()));

    let mut relus = Vec::new();
    for (genre, _) in CIBLES {
        let cote = convertir(&source, genre, Some(&dehors), &mut p)
            .and_then(|c| lire(&c, TOLERANCE_MM, &mut p))
            .ok()
            .and_then(|(_, r)| r.emprise)
            .map(|b| (b.2 - b.0, b.3 - b.1));
        relus.push((genre, cote));
    }
    let juste = |c: &Option<(f64, f64)>| c.is_some_and(|c| (c.0 - 80.0).abs() < 0.01 && (c.1 - 40.0).abs() < 0.01);
    controles.push((
        "conversion : la cote traverse chaque format de sortie, relu",
        relus.iter().all(|r| juste(&r.1)),
        relus
            .iter()
            .map(|(g, c)| c.map_or(format!("{g} illisible"), |c| format!("{g} {:.2}×{:.2}", c.0, c.1)))
            .collect::<Vec<_>>()
            .join(" · "),
    ));

    let avant = std::fs::read(dehors.join("cote.dxf")).unwrap_or_default();
    let second = convertir(&source, "dxf", Some(&dehors), &mut p);
    controles.push((
        "conversion : un fichier du même nom n'est jamais écrasé",
        second.as_ref().is_ok_and(|c| c.ends_with("cote (2).dxf"))
            && !avant.is_empty()
            && std::fs::read(dehors.join("cote.dxf")).is_ok_and(|a| a == avant),
        second.map_or_else(|e| e.to_string(), |c| c.file_name().unwrap_or_default().to_string_lossy().into_owned()),
    ));
    controles.push((
        "conversion : la source reste intacte",
        std::fs::read(&source).is_ok_and(|s| s == DESSIN.as_bytes()),
        String::new(),
    ));
    let texte = lire(&bac.join("texte.svg"), TOLERANCE_MM, &mut p);
    controles.push((
        "texte : rendu en contours",
        texte.as_ref().is_ok_and(|t| t.1.polylignes >= 4),
        texte.map_or_else(|e| e.to_string(), |t| format!("{} contours, {} polices", t.1.polylignes, p.liste().len())),
    ));

    let f = fenetre::construire(false);
    let vus = fenetre::relire(f);
    if !f.is_null() {
        fenetre::detruire(f);
    }
    controles.push((
        "fenêtre : construite, avec ses trois boutons",
        vus.len() == 4 && vus[0] == fenetre::TITRE && vus.iter().all(|t| !t.is_empty()),
        vus.join(" · "),
    ));
    let inscrits = menu::inscriptions(&menu::programme());
    let commandes = inscrits.iter().filter(|i| i.0.ends_with("command"));
    controles.push((
        "menu contextuel : la version réduite s'inscrit elle-même",
        commandes.clone().count() == 30
            && commandes.clone().all(|i| i.2.contains("TauConvert") && i.2.contains("--convert \"%1\"")),
        format!("{} extensions · {} formats de sortie", SOURCES.len(), CIBLES.len()),
    ));
    let mode = fenetre::mode_d_emploi();
    controles.push(("mode d'emploi : présent", mode.len() > 600, format!("{} caractères", mode.chars().count())));

    let _ = std::fs::remove_dir_all(&bac);
    let largeur = controles.iter().map(|c| c.0.chars().count()).max().unwrap_or(0);
    let rates = controles.iter().filter(|c| !c.1).count();
    for (libelle, ok, detail) in &controles {
        sortie(&format!("  [{}] {libelle:largeur$}  {detail}", if *ok { "OK " } else { "KO " }));
    }
    sortie(&format!("\n{}/{} contrôles passés", controles.len() - rates, controles.len()));
    u8::from(rates > 0)
}
