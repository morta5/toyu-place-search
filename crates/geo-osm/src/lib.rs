//! OSM-PBF einlesen: benannte Straßen (mit Geometrie), Adressen (`addr:*` an Knoten und Wegen) und Flächen
//! (Gemeinde Ebene 8, Bundesland Ebene 4, Postleitzahlen) in wenigen sequentiellen Durchläufen.
//!
//! Speicher: Koordinaten werden nur für gebrauchte Knoten gehalten (sortierte Vektoren, Zusammenführung
//! statt Hash-Tabelle). Die PBF-Datei muss nach Kennung sortiert sein (Geofabrik: ja); sonst Fehler.

pub mod flaechen;
mod lesen;
pub mod poi;

pub use flaechen::{Flaeche, FlaechenArt, FlaechenIndex};
pub use lesen::{einbahn, lese_pbf, maxspeed_tags, maxspeed_wert, Ergebnis, Segment, Zaehler};
pub use poi::{entdoppeln, ist_poi, poi_aus_tags, RohPoi};
