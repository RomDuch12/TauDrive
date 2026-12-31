//! Le numéro de version, l'icône et le manifeste.
//!
//! Le numéro est celui de TauDrive (`src/engrave/__init__.py`) : un seul
//! endroit à changer. Les ressources Windows sont écrites ici en objet
//! COFF, l'éditeur de liens les prend telles quelles : aucun compilateur
//! de ressources n'est demandé.

use std::path::{Path, PathBuf};

const MANIFESTE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
<dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
<longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
</windowsSettings></application>
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
</assembly>"#;

/// Type, numéro, contenu.
type Ressource = (u32, u32, Vec<u8>);

fn mots(v: &mut Vec<u8>, m: &[u16]) {
    m.iter().for_each(|m| v.extend(m.to_le_bytes()));
}

/// Un nœud de VS_VERSIONINFO : longueur, taille de valeur, genre, clé.
fn noeud(cle: &str, valeur: &[u8], taille: usize, texte: bool, enfants: &[Vec<u8>]) -> Vec<u8> {
    let mut v = Vec::new();
    mots(&mut v, &[0, taille as u16, u16::from(texte)]);
    mots(&mut v, &cle.encode_utf16().chain([0]).collect::<Vec<_>>());
    v.resize(v.len().next_multiple_of(4), 0);
    v.extend(valeur);
    for e in enfants {
        v.resize(v.len().next_multiple_of(4), 0);
        v.extend(e);
    }
    let n = v.len() as u16;
    v[..2].copy_from_slice(&n.to_le_bytes());
    v
}

fn version_info(version: &str) -> Vec<u8> {
    let n: Vec<u32> = version.split('.').map(|x| x.parse().unwrap()).collect();
    let mut fixe = Vec::new();
    let (haut, bas) = (n[0] << 16 | n[1], n[2] << 16);
    for d in [0xFEEF_04BD, 0x1_0000, haut, bas, haut, bas, 0x3f, 0, 0x4_0004, 1, 0, 0, 0u32] {
        fixe.extend(d.to_le_bytes());
    }
    let chaines: Vec<_> = [
        ("CompanyName", "romduch@gmail.com"),
        ("FileDescription", "TauConvert — conversion de dessins vectoriels"),
        ("FileVersion", version),
        ("InternalName", "TauConvert"),
        ("LegalCopyright", "© 2026 romduch@gmail.com"),
        ("OriginalFilename", "TauConvert.exe"),
        ("ProductName", "TauDrive"),
        ("ProductVersion", version),
    ]
    .iter()
    .map(|(c, t)| {
        let mut v = Vec::new();
        mots(&mut v, &t.encode_utf16().chain([0]).collect::<Vec<_>>());
        let taille = v.len() / 2;
        noeud(c, &v, taille, true, &[])
    })
    .collect();
    let mut langue = Vec::new();
    mots(&mut langue, &[0x040c, 1200]);
    noeud(
        "VS_VERSION_INFO",
        &fixe,
        fixe.len(),
        false,
        &[
            noeud("StringFileInfo", &[], 0, true, &[noeud("040C04B0", &[], 0, true, &chaines)]),
            noeud("VarFileInfo", &[], 0, true, &[noeud("Translation", &langue, 4, false, &[])]),
        ],
    )
}

fn icone(chemin: &Path) -> Vec<Ressource> {
    let ico = std::fs::read(chemin).expect("ressources/taudrive.ico");
    let nb = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut groupe = ico[..6].to_vec();
    let mut out = Vec::new();
    for i in 0..nb {
        let e = &ico[6 + i * 16..22 + i * 16];
        let lit = |k: usize| u32::from_le_bytes(e[k..k + 4].try_into().unwrap()) as usize;
        groupe.extend(&e[..12]);
        groupe.extend((i as u16 + 1).to_le_bytes());
        out.push((3, i as u32 + 1, ico[lit(12)..lit(12) + lit(8)].to_vec()));
    }
    out.push((14, 1, groupe));
    out
}

/// Section `.rsrc` : type → numéro → langue → données, puis l'objet COFF.
fn objet(mut r: Vec<Ressource>) -> Vec<u8> {
    r.sort_by_key(|x| (x.0, x.1));
    let mut types: Vec<u32> = r.iter().map(|x| x.0).collect();
    types.dedup();
    let entete = |v: &mut Vec<u8>, n: usize| {
        v.extend([0u8; 12]);
        mots(v, &[0, n as u16]);
    };
    let n = r.len();
    let debut_noms = 16 + 8 * types.len();
    let debut_langues = debut_noms + types.len() * 16 + n * 8;
    let debut_fiches = debut_langues + n * 24;
    let debut_donnees = debut_fiches + n * 16;
    let mut s = Vec::new();
    let paire = |s: &mut Vec<u8>, a: u32, b: usize| {
        s.extend(a.to_le_bytes());
        s.extend((b as u32).to_le_bytes());
    };
    entete(&mut s, types.len());
    let mut ou = debut_noms;
    for t in &types {
        paire(&mut s, *t, ou | 0x8000_0000);
        ou += 16 + 8 * r.iter().filter(|x| x.0 == *t).count();
    }
    for t in &types {
        entete(&mut s, r.iter().filter(|x| x.0 == *t).count());
        for (i, x) in r.iter().enumerate().filter(|(_, x)| x.0 == *t) {
            paire(&mut s, x.1, (debut_langues + i * 24) | 0x8000_0000);
        }
    }
    for i in 0..n {
        entete(&mut s, 1);
        paire(&mut s, 0x040c, debut_fiches + i * 16);
    }
    let mut ou = debut_donnees;
    let mut reloge = Vec::new();
    for x in &r {
        reloge.push(s.len() as u32);
        paire(&mut s, ou as u32, x.2.len());
        s.extend([0; 8]);
        ou = (ou + x.2.len()).next_multiple_of(8);
    }
    for x in &r {
        s.extend(&x.2);
        s.resize(s.len().next_multiple_of(8), 0);
    }
    let mut o = Vec::new();
    mots(&mut o, &[0x8664, 1]);
    let symboles = 20 + 40 + s.len() + reloge.len() * 10;
    for d in [0u32, symboles as u32, 1] {
        o.extend(d.to_le_bytes());
    }
    mots(&mut o, &[0, 0]);
    o.extend(b".rsrc\0\0\0");
    for d in [0, 0, s.len() as u32, 60, 60 + s.len() as u32, 0] {
        o.extend(d.to_le_bytes());
    }
    mots(&mut o, &[reloge.len() as u16, 0]);
    o.extend(0x4000_0040u32.to_le_bytes());
    o.extend(&s);
    for a in reloge {
        o.extend(a.to_le_bytes());
        o.extend(0u32.to_le_bytes());
        mots(&mut o, &[3]); // IMAGE_REL_AMD64_ADDR32NB
    }
    o.extend(b".rsrc\0\0\0");
    o.extend(0u32.to_le_bytes());
    mots(&mut o, &[1, 0]);
    o.extend([3, 0]);
    o.extend(4u32.to_le_bytes());
    o
}

fn main() {
    let racine = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let source = racine.join("src/engrave/__init__.py");
    let ico = racine.join("ressources/taudrive.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-changed={}", ico.display());
    let texte = std::fs::read_to_string(&source).expect("src/engrave/__init__.py");
    let version = texte
        .split("__version__ = '")
        .nth(1)
        .and_then(|s| s.split('\'').next())
        .expect("__version__ = 'x.y.z'");
    println!("cargo:rustc-env=TAU_VERSION={version}");
    let mut r = icone(&ico);
    r.push((16, 1, version_info(version)));
    r.push((24, 1, MANIFESTE.as_bytes().to_vec()));
    let cible = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("ressources.o");
    std::fs::write(&cible, objet(r)).unwrap();
    println!("cargo:rustc-link-arg-bins={}", cible.display());
}
