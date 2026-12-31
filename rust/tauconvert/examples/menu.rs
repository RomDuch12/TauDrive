//! Les inscriptions du clic droit, sans rien écrire au registre.
#[allow(dead_code)]
#[path = "../src/menu.rs"]
mod menu;
fn main() {
    for (c, n, v) in menu::inscriptions(r"C:\X\TauConvert.exe") {
        println!("{c}\t{n}\t{v}");
    }
}
