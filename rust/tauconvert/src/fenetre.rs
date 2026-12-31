//! La fenêtre : un mode d'emploi, trois boutons, une ligne d'état. C'est
//! délibérément tout. Win32 nu — ni cadre, ni bibliothèque à livrer.

use crate::menu;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use tau_noyau::convert::SOURCES;
use tau_noyau::ecriture::CIBLES;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows_sys::Win32::UI::Controls::{EM_SETREADONLY, NMHDR};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const TITRE: &str = "TauDrive — convertisseur";
/// Numéro de l'icône dans les ressources : voir `build.rs`.
const ICONE: usize = 1;
const POSER: usize = 101;
const OTER: usize = 102;
const FERMER: usize = IDCANCEL as usize;
/// Mesures en points d'écran à 96 ppp.
const LARGEUR: i32 = 620;
const MARGE: i32 = 18;
const BOUTON: (i32, i32) = (104, 30);

// `richedit.h`, que windows-sys ne porte pas
const EM_REQUESTRESIZE: u32 = WM_USER + 65;
const EM_SETBKGNDCOLOR: u32 = WM_USER + 67;
const EM_SETEVENTMASK: u32 = WM_USER + 69;
const EM_SETTEXTEX: u32 = WM_USER + 97;
const ENM_REQUESTRESIZE: isize = 0x4_0000;
const EN_REQUESTRESIZE: u32 = 0x701;

#[repr(C)]
struct SetTextEx {
    flags: u32,
    codepage: u32,
}

#[repr(C)]
struct ReqResize {
    nmhdr: NMHDR,
    rc: RECT,
}

pub fn large(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Un message à l'écran.
pub fn dire(parent: HWND, titre: &str, texte: &str, erreur: bool) {
    let genre = MB_OK | if erreur { MB_ICONWARNING } else { MB_ICONINFORMATION };
    // SAFETY: chaînes terminées par zéro, vivantes pendant l'appel.
    unsafe { MessageBoxW(parent, large(texte).as_ptr(), large(titre).as_ptr(), genre) };
}

/// Le mode d'emploi. `*gras*`, `_italique_` ; une ligne par paragraphe,
/// `!` devant pour un avertissement, `>` pour une commande.
pub fn mode_d_emploi() -> String {
    let entrees = SOURCES.map(|s| s.trim_start_matches('.').to_uppercase()).join(", ");
    let sorties = CIBLES.map(|c| c.1).join(", ");
    format!(
        "Version réduite de TauDrive : la conversion seule, sans gravure ni machine.\n\
         *1 — Posez le menu.* Le bouton _Installer_ ajoute au clic droit de l'explorateur, sur les fichiers \
         *{entrees}*, un sous-menu « Convertir avec TauDrive ».\n\
         *2 — Servez-vous-en.* Clic droit sur un dessin, puis le format voulu : *{sorties}*. Le fichier converti est \
         écrit *à côté de l'original*, qui n'est jamais modifié. Un fichier du même nom n'est jamais écrasé : la \
         conversion prend un nom numéroté.\n\
         !*Sous Windows 11*, l'entrée est sous _Afficher plus d'options_ — ou *Maj+F10* au clavier. Ce n'est pas un \
         défaut d'installation : le menu court de Windows 11 n'accepte que les paquets signés.\n\
         *3 — Retirez-le quand vous voulez.* Le bouton _Retirer_ efface tout ce qui a été posé, sans laisser une clé. \
         L'inscription vit sous votre seul compte Windows : aucun droit d'administrateur n'est demandé, et les \
         autres comptes du poste ne sont pas touchés.\n\
         Vous pouvez aussi convertir sans passer par le menu :\n\
         >TauConvert.exe --convert dessin.ai --to dxf"
    )
}

/// Le texte en RTF : c'est ce que lit le contrôle d'édition riche.
fn rtf(etat: &(bool, String)) -> Vec<u8> {
    let mut o = String::from(
        "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Segoe UI;}{\\f1 Consolas;}}\
         {\\colortbl;\\red150\\green80\\blue0;\\red20\\green110\\blue50;}\\f0",
    );
    let mut ajoute = |tete: &str, texte: &str, balises: bool| {
        o.push_str(tete);
        let (mut gras, mut ital) = (false, false);
        for c in texte.chars() {
            match c {
                '*' if balises => {
                    gras = !gras;
                    o.push_str(if gras { "{\\b " } else { "}" });
                }
                '_' if balises => {
                    ital = !ital;
                    o.push_str(if ital { "{\\i " } else { "}" });
                }
                '\n' => o.push_str("\\line "),
                '\\' | '{' | '}' => o.extend(['\\', c]),
                c if c.is_ascii() => o.push(c),
                c => {
                    let mut t = [0; 2];
                    c.encode_utf16(&mut t).iter().for_each(|u| o.push_str(&format!("\\u{}?", *u as i16)));
                }
            }
        }
        o.push_str("\\par}");
    };
    ajoute("{\\pard\\sa100\\b\\fs30 ", "Convertir des dessins vectoriels", false);
    for p in mode_d_emploi().lines() {
        match p.as_bytes()[0] {
            b'!' => ajoute("{\\pard\\sa140\\fs19\\cf1 ", &p[1..], true),
            b'>' => ajoute("{\\pard\\sa160\\li200\\f1\\fs19 ", &p[1..], false),
            _ => ajoute("{\\pard\\sa140\\fs19 ", p, true),
        }
    }
    ajoute(if etat.0 { "{\\pard\\b\\fs19\\cf2 " } else { "{\\pard\\b\\fs19\\cf1 " }, &etat.1, false);
    // le dernier saut ferait une ligne vide
    if let Some(i) = o.rfind("\\par}") {
        o.replace_range(i..i + 4, "");
    }
    o.push('}');
    o.into_bytes().into_iter().chain([0]).collect()
}

struct Vue {
    texte: HWND,
    boutons: [HWND; 3],
    police: HFONT,
    /// Hauteur que le texte demande, en pixels.
    haut: i32,
}

thread_local!(static VUE: RefCell<Option<Vue>> = const { RefCell::new(None) });

/// Les poignées de la vue — copiées : un message envoyé à Windows peut
/// rappeler `procedure` avant de rendre la main.
fn vue() -> Option<(HWND, [HWND; 3], i32)> {
    VUE.with_borrow(|v| v.as_ref().map(|v| (v.texte, v.boutons, v.haut)))
}

unsafe fn px(f: HWND, v: i32) -> i32 {
    v * GetDpiForWindow(f).max(96) as i32 / 96
}

/// Écrit l'état du menu, et accorde les boutons.
unsafe fn rafraichir() {
    let Some((texte, boutons, _)) = vue() else { return };
    let etat = menu::etat();
    let mode = SetTextEx { flags: 0, codepage: 0 };
    let contenu = rtf(&etat);
    SendMessageW(texte, EM_SETTEXTEX, &mode as *const _ as usize, contenu.as_ptr() as isize);
    EnableWindow(boutons[1], i32::from(etat.0));
    SendMessageW(texte, EM_REQUESTRESIZE, 0, 0);
}

/// Place tout, la fenêtre prenant la hauteur du texte.
unsafe fn disposer(f: HWND) {
    let Some((texte, boutons, haut)) = vue() else { return };
    let (m, l) = (px(f, MARGE), px(f, LARGEUR));
    let (bl, bh) = (px(f, BOUTON.0), px(f, BOUTON.1));
    MoveWindow(texte, m, m, l - 2 * m, haut, 1);
    let y = m + haut + px(f, 14);
    MoveWindow(boutons[0], m, y, bl, bh, 1);
    MoveWindow(boutons[1], m + bl + px(f, 8), y, bl, bh, 1);
    MoveWindow(boutons[2], l - m - bl, y, bl, bh, 1);
    let mut r = RECT { left: 0, top: 0, right: l, bottom: y + bh + m };
    let style = GetWindowLongW(f, GWL_STYLE) as u32;
    AdjustWindowRectExForDpi(&mut r, style, 0, 0, GetDpiForWindow(f));
    SetWindowPos(f, null_mut(), 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
}

unsafe fn habiller(f: HWND) {
    let mut n: NONCLIENTMETRICSW = std::mem::zeroed();
    n.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
    SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, n.cbSize, (&raw mut n).cast(), 0, GetDpiForWindow(f));
    let police = CreateFontIndirectW(&n.lfMessageFont);
    let Some((_, boutons, _)) = vue() else { return };
    for b in boutons {
        SendMessageW(b, WM_SETFONT, police as usize, 1);
    }
    let vieille = VUE.with_borrow_mut(|v| v.as_mut().map(|v| std::mem::replace(&mut v.police, police)));
    if let Some(v) = vieille.filter(|v| !v.is_null()) {
        DeleteObject(v);
    }
}

unsafe fn creer(f: HWND) -> bool {
    let instance = GetModuleHandleW(null());
    let enfant = |classe: &str, texte: &str, style: u32, id: usize| {
        CreateWindowExW(
            0, large(classe).as_ptr(), large(texte).as_ptr(), WS_CHILD | WS_VISIBLE | style,
            0, 0, 10, 10, f, id as HMENU, instance, null(),
        )
    };
    let texte = enfant("RICHEDIT50W", "", (ES_MULTILINE | ES_READONLY) as u32, 100);
    let bouton = |t: &str, id: usize, defaut: bool| {
        enfant("BUTTON", t, WS_TABSTOP | if defaut { BS_DEFPUSHBUTTON as u32 } else { 0 }, id)
    };
    let boutons = [bouton("&Installer", POSER, true), bouton("&Retirer", OTER, false), bouton("&Fermer", FERMER, false)];
    if texte.is_null() || boutons.iter().any(|b| b.is_null()) {
        return false;
    }
    SendMessageW(texte, EM_SETREADONLY, 1, 0);
    SendMessageW(texte, EM_SETBKGNDCOLOR, 0, GetSysColor(COLOR_WINDOW) as isize);
    SendMessageW(texte, EM_SETEVENTMASK, 0, ENM_REQUESTRESIZE);
    VUE.set(Some(Vue { texte, boutons, police: null_mut(), haut: px(f, 440) }));
    habiller(f);
    disposer(f);
    rafraichir();
    true
}

unsafe extern "system" fn procedure(f: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_CREATE => return if creer(f) { 0 } else { -1 },
        WM_COMMAND => match w & 0xffff {
            POSER => {
                match menu::installer() {
                    Ok(n) => {
                        rafraichir();
                        dire(
                            f,
                            "Menu contextuel",
                            &format!(
                                "Menu posé sur {n} type(s) de fichier.\n\nSous Windows 11, ouvrez le clic droit puis \
                                 « Afficher plus d'options »."
                            ),
                            false,
                        );
                    }
                    Err(e) => {
                        rafraichir();
                        dire(f, "Menu contextuel", &e.to_string(), true);
                    }
                }
            }
            OTER => {
                menu::retirer();
                rafraichir();
                // un bouton éteint ne garde pas le clavier
                if let Some((_, b, _)) = vue() {
                    SetFocus(b[0]);
                }
            }
            FERMER => {
                DestroyWindow(f);
            }
            _ => {}
        },
        WM_NOTIFY => {
            // SAFETY: EN_REQUESTRESIZE porte un ReqResize.
            let r = &*(l as *const ReqResize);
            if r.nmhdr.code == EN_REQUESTRESIZE {
                let haut = r.rc.bottom - r.rc.top;
                let change = VUE.with_borrow_mut(|v| {
                    v.as_mut().is_some_and(|v| std::mem::replace(&mut v.haut, haut) != haut)
                });
                if change {
                    disposer(f);
                }
            }
        }
        WM_DPICHANGED => {
            let r = &*(l as *const RECT);
            SetWindowPos(f, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            habiller(f);
            disposer(f);
            rafraichir();
        }
        // posé ou retiré par TauDrive entre-temps : l'état se relit
        WM_ACTIVATE if w & 0xffff != 0 => {
            rafraichir();
            return DefWindowProcW(f, m, w, l);
        }
        WM_DESTROY => {
            if let Some(v) = VUE.take() {
                DeleteObject(v.police);
            }
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(f, m, w, l),
    }
    0
}

/// Construit la fenêtre, montrée ou non. Nulle si Windows refuse.
pub fn construire(montrer: bool) -> HWND {
    // SAFETY: tout se passe sur ce fil ; les chaînes vivent le temps des
    // appels, la classe porte une procédure statique.
    unsafe {
        LoadLibraryW(large("Msftedit.dll").as_ptr());
        let instance = GetModuleHandleW(null());
        let nom = large("TauConvert");
        let icone = |cx, cy| LoadImageW(instance, ICONE as *const u16, IMAGE_ICON, cx, cy, LR_SHARED) as HICON;
        let classe = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(procedure),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: icone(GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            lpszMenuName: null(),
            lpszClassName: nom.as_ptr(),
            hIconSm: icone(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)),
        };
        RegisterClassExW(&classe);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let f = CreateWindowExW(
            WS_EX_CONTROLPARENT, nom.as_ptr(), large(TITRE).as_ptr(), style, CW_USEDEFAULT, CW_USEDEFAULT,
            LARGEUR, 600, null_mut(), null_mut(), instance, null(),
        );
        if !f.is_null() && montrer {
            ShowWindow(f, SW_SHOWNORMAL);
            if let Some((_, b, _)) = vue() {
                SetFocus(b[0]);
            }
        }
        f
    }
}

/// Titre et boutons d'une fenêtre construite, relus chez Windows.
pub fn relire(f: HWND) -> Vec<String> {
    let texte = |h: HWND| {
        let mut t = [0u16; 128];
        // SAFETY: le tampon est passé avec sa taille.
        let n = unsafe { GetWindowTextW(h, t.as_mut_ptr(), t.len() as i32) };
        String::from_utf16_lossy(&t[..n.max(0) as usize])
    };
    let mut v = vec![texte(f)];
    v.extend(vue().into_iter().flat_map(|v| v.1).map(texte));
    v
}

pub fn detruire(f: HWND) {
    // SAFETY: fenêtre créée par `construire`, sur ce fil.
    unsafe { DestroyWindow(f) };
}

pub fn ouvrir() -> u8 {
    let f = construire(true);
    if f.is_null() {
        dire(null_mut(), TITRE, "La fenêtre n'a pas pu s'ouvrir.", true);
        return 1;
    }
    // SAFETY: boucle de messages ordinaire.
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(f, &m) == 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
    0
}
