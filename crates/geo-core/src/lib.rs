//! Gemeinsame Typen, Normalisierung, Phonetik, Hausnummern und Geodäsie.
//! Reine Logik ohne Dateien und ohne Netz. Die Testfälle sind aus `adressSuche-hn` (`utils.py`, `phonetic.py`) übertragen.

pub mod geo;
pub mod hausnummer;
pub mod land;
pub mod phonetik;
pub mod postleitzahl;
pub mod text;
pub mod typen;
pub mod ziel;

pub use geo::{haversine_km, in_deutschland, punkt_zu_strecke_km};
pub use hausnummer::{finde_naechste_hausnummer, hausnummer_zahl, normalisiere_hausnummer};
pub use land::Land;
pub use text::{
    aehnlichkeit, ausgeschrieben, editierabstand, normalisiere, normalisiere_kompakt, normalisiere_strasse,
    schrift_teile, stamm,
};
pub use typen::{Einbahn, Herkunft, Kandidat, Pool, Quelle};
pub use ziel::{
    art_begriffe, art_woerter, ist_hauptstation, ort_gewicht, station_des_ortes, station_gesucht, such_woerter,
    Kategorie, Station, Ziel, ZielArt,
};
