//! La base de registre de Windows, réduite à ce qu'il faut : lire des
//! chaînes, en poser sous le compte de l'utilisateur, les retirer.

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ruche {
    Utilisateur,
    Machine,
}

impl Ruche {
    fn cle(self) -> HKEY {
        match self {
            Ruche::Utilisateur => HKEY_CURRENT_USER,
            Ruche::Machine => HKEY_LOCAL_MACHINE,
        }
    }
}

fn large(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Cle(HKEY);

impl Drop for Cle {
    fn drop(&mut self) {
        // SAFETY: la clé a été ouverte par nous, et n'est fermée qu'ici.
        unsafe { RegCloseKey(self.0) };
    }
}

fn ouvrir(ruche: Ruche, chemin: &str) -> Option<Cle> {
    let mut h: HKEY = std::ptr::null_mut();
    // SAFETY: chemin terminé par zéro, `h` valide le temps de l'appel.
    let code = unsafe { RegOpenKeyExW(ruche.cle(), large(chemin).as_ptr(), 0, KEY_READ, &mut h) };
    (code == ERROR_SUCCESS).then_some(Cle(h))
}

pub fn existe(ruche: Ruche, chemin: &str) -> bool {
    ouvrir(ruche, chemin).is_some()
}

fn chaines(genre: u32, brut: &[u16]) -> Vec<String> {
    match genre {
        REG_SZ | REG_EXPAND_SZ => {
            let fin = brut.iter().position(|&c| c == 0).unwrap_or(brut.len());
            vec![String::from_utf16_lossy(&brut[..fin])]
        }
        REG_MULTI_SZ => brut.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect(),
        _ => Vec::new(),
    }
}

/// Les chaînes d'une valeur ; `""` pour la valeur par défaut. Vide si elle
/// n'existe pas, ou n'est pas une chaîne.
pub fn lire(ruche: Ruche, chemin: &str, nom: &str) -> Vec<String> {
    let Some(cle) = ouvrir(ruche, chemin) else {
        return Vec::new();
    };
    let nom = large(nom);
    let (mut genre, mut octets) = (0u32, 0u32);
    // SAFETY: premier appel pour la taille, second avec un tampon de cette
    // taille ; `octets` borne ce que Windows écrit.
    unsafe {
        if RegQueryValueExW(cle.0, nom.as_ptr(), std::ptr::null(), &mut genre, std::ptr::null_mut(), &mut octets)
            != ERROR_SUCCESS
        {
            return Vec::new();
        }
        let mut tampon = vec![0u16; (octets as usize).div_ceil(2)];
        if RegQueryValueExW(cle.0, nom.as_ptr(), std::ptr::null(), &mut genre, tampon.as_mut_ptr().cast(), &mut octets)
            != ERROR_SUCCESS
        {
            return Vec::new();
        }
        tampon.truncate(octets as usize / 2);
        chaines(genre, &tampon)
    }
}

/// Toutes les chaînes simples d'une clé, dans l'ordre du registre.
pub fn valeurs(ruche: Ruche, chemin: &str) -> Vec<String> {
    let Some(cle) = ouvrir(ruche, chemin) else {
        return Vec::new();
    };
    let mut sortie = Vec::new();
    for i in 0.. {
        let mut nom = vec![0u16; 16384];
        let mut donnees = vec![0u16; 16384];
        let (mut ln, mut ld, mut genre) = (nom.len() as u32, (donnees.len() * 2) as u32, 0u32);
        // SAFETY: les deux tampons sont passés avec leur taille exacte.
        let code = unsafe {
            RegEnumValueW(cle.0, i, nom.as_mut_ptr(), &mut ln, std::ptr::null(), &mut genre, donnees.as_mut_ptr().cast(), &mut ld)
        };
        if code != ERROR_SUCCESS {
            break;
        }
        sortie.extend(chaines(genre, &donnees[..ld as usize / 2]));
    }
    sortie
}

/// Pose une chaîne sous `HKEY_CURRENT_USER`, clé créée au besoin.
pub fn poser(chemin: &str, nom: &str, valeur: &str) -> std::io::Result<()> {
    let mut h: HKEY = std::ptr::null_mut();
    let v = large(valeur);
    // SAFETY: chaînes terminées par zéro ; la taille passée est la leur.
    unsafe {
        let code = RegCreateKeyExW(
            HKEY_CURRENT_USER, large(chemin).as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE,
            KEY_READ | KEY_WRITE, std::ptr::null(), &mut h, std::ptr::null_mut(),
        );
        if code != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(code as i32));
        }
        let cle = Cle(h);
        let code = RegSetValueExW(cle.0, large(nom).as_ptr(), 0, REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32);
        if code != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(code as i32));
        }
    }
    Ok(())
}

/// Retire une clé de `HKEY_CURRENT_USER` et sa descendance. Vrai si elle
/// existait.
pub fn retirer(chemin: &str) -> bool {
    if chemin.trim_matches('\\').is_empty() || !existe(Ruche::Utilisateur, chemin) {
        return false;
    }
    // SAFETY: chemin non vide, terminé par zéro.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, large(chemin).as_ptr()) == ERROR_SUCCESS }
}
