//! Amtliche Adressquellen: Esri Deutschland Open-Data-Hub (je Bundesland ein FeatureServer) und CSV-Leser.
//! Jede Quelle liefert `Kandidat`en; Geheimnisse gibt es hier nicht (öffentliche Dienste).

pub mod csvdatei;
pub mod esri;
pub mod zhv;

pub use csvdatei::{lese_esri_original, lese_standard, plz_normal, schreibe_standard};
pub use esri::{kandidat_aus_feature, Dienst, DIENSTE};
pub use zhv::{land_aus_dhid, lese_zhv_csv, lese_zhv_datei, ZhvErgebnis};
