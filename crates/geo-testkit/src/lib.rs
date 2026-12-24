//! Prüfmaterial ohne Downloads und ohne Kundendaten: ein Schreiber für winzige OSM-PBF-Dateien (unkomprimiert)
//! und die synthetische "Teststadt" samt passender amtlicher CSV.

mod gold;
mod kiel;
mod pbf;
mod teststadt;
mod valhalla;

pub use gold::{gold_csv, GOLD, MUSTERWALDE};
pub use kiel::{kiel_pbf, kiel_zhv_csv};
pub use pbf::PbfBauer;
pub use teststadt::{teststadt_csv, teststadt_pbf};
pub use valhalla::{valhalla_attrappe, Attrappe, ANTWORT, KEINE_ROUTE_BREITE};
