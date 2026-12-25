//! Schreibgeschützter Index: Bauer (schreibt in ein Verzeichnis) und Leser (öffnet per `mmap`).
//! Kein SQLite zur Laufzeit; ein Release ist ein Verzeichnis und wird als Ganzes ausgetauscht.
//!
//! Dateien (alle little-endian): `meta.json`, `strings.bin`, `strassen.tab` (44 B), `adressen.tab` (32 B),
//! `abschnitte.tab` (40 B), `punkte.bin` (i32-Paare, 1e-7 Grad), `namen|trigramm|phonetik|orte.fst` mit
//! `*.post` (Anzahl + Kennungen), `grid_adressen.bin` und `grid_abschnitte.bin` (12 B: Zelle u64, Kennung u32).

mod ablage;
mod bauen;
mod lesen;
mod ziele;

pub use ablage::{Ausgelagert, Quelle};
pub use bauen::{schreibe, Meta};
pub use lesen::{AbschnittRef, AdresseRef, Index, StrasseRef};
pub use ziele::{ziel_schluessel, ZielRef};

/// Format 4 = Format 3 plus Ziele (`ziele.tab`, `ziele_namen.*`, `ziele_tri.*`); Format 3 wird noch gelesen (ohne Ziele).
pub const FORMAT: u32 = 4;
pub(crate) const STRASSE_B: usize = 44;
pub(crate) const ADRESSE_B: usize = 32;
pub(crate) const ABSCHNITT_B: usize = 40;
pub(crate) const GRID_B: usize = 12;
/// Zellgröße des Gitters in 1e-7 Grad (0,002 Grad Breite, 0,003 Grad Länge, grob 220 m)
pub const ZELLE_LAT: i64 = 20_000;
pub const ZELLE_LON: i64 = 30_000;

pub(crate) fn zelle(lat_e7: i32, lon_e7: i32) -> (i64, i64) {
    (
        i64::from(lat_e7).div_euclid(ZELLE_LAT),
        i64::from(lon_e7).div_euclid(ZELLE_LON),
    )
}

pub(crate) fn zellschluessel(la: i64, lo: i64) -> u64 {
    ((la + (1 << 30)) as u64) << 32 | (lo + (1 << 30)) as u64
}

pub fn e7(grad: f64) -> i32 {
    (grad * 1e7).round() as i32
}

/// Trigramme eines kompakten Namens; kürzere Namen ergeben ein einziges "Trigramm".
pub fn trigramme(kompakt: &str) -> Vec<String> {
    let z: Vec<char> = kompakt.chars().collect();
    if z.len() < 3 {
        return if z.is_empty() {
            vec![]
        } else {
            vec![kompakt.to_string()]
        };
    }
    let mut t: Vec<String> = z.windows(3).map(|w| w.iter().collect()).collect();
    t.sort();
    t.dedup();
    t
}

/// Schlüssel der Phonetik-Liste: Kölner Phonetik des ganzen Namens ("k:..."), deutsche Kurzkodierung ("d:...") und Kölner Phonetik des Namensstamms ("s:...").
pub fn phonetik_schluessel(name: &str) -> Vec<String> {
    let k = geo_core::phonetik::koelner(name);
    let d: String = geo_core::phonetik::deutsch(&geo_core::normalisiere_strasse(name)).replace(' ', "");
    let mut v = vec![];
    let stamm_code = geo_core::phonetik::koelner(&geo_core::stamm(name));
    if !stamm_code.is_empty() {
        v.push(format!("s:{stamm_code}"));
    }
    if !k.is_empty() {
        v.push(format!("k:{k}"));
    }
    if !d.is_empty() {
        v.push(format!("d:{d}"));
    }
    v
}
