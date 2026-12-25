//! Abfragen auf dem Index: Straßensuche (mehrstufig), Validierung (auch Sprache), Reverse-Geocoding, Anschriftentext.
//! Reine Logik über `geo_index::Index`; kein HTTP, keine Anmeldung.

mod anschrift;
mod autocomplete;
mod einheitlich;
mod orte;
mod reverse;
mod validieren;
mod ziele;

pub use anschrift::{parse_anschrift, parse_anschrift_mit, Anschrift};
pub use autocomplete::{autocomplete, AutoAnfrage, StrassenTreffer};
pub use einheitlich::{suche, Fund, Gegenstand, SuchAnfrage, ART_ADRESSE, ART_ALLE, ART_HALT, ART_POI, ART_STRASSE};
pub use orte::{orte, strassennamen};
pub use reverse::reverse;
pub use validieren::{validate, validate_voice, Validierung};
pub use ziele::{suche_ziele, ZielTreffer};

use geo_core::{normalisiere_kompakt, Land};
use geo_index::{Index, StrasseRef};

/// Städtevergleich: kompakt normalisiert; "Henstedt Ulzburg" = "Henstedt-Ulzburg", "Test-stadt" = "Teststadt".
pub(crate) fn stadt_passt(s: &StrasseRef, gesucht_kompakt: &str) -> bool {
    let ort = normalisiere_kompakt(&s.ort);
    ort == gesucht_kompakt
        || ort.strip_prefix("kreis").is_some_and(|r| r == gesucht_kompakt)
        || ohne_zusatz(&s.ort).is_some_and(|k| normalisiere_kompakt(k) == gesucht_kompakt)
}

/// „Frankfurt am Main“, „Halle (Saale)“, „Freiburg im Breisgau“: der Name ohne den unterscheidenden Zusatz, so wie man ihn sagt.
fn ohne_zusatz(ort: &str) -> Option<&str> {
    [" (", " am ", " an ", " a. ", " im ", " in ", " ob ", " vor ", " bei "]
        .iter()
        .filter_map(|z| ort.find(z))
        .min()
        .map(|p| &ort[..p])
}

pub(crate) fn abstand_zu(s: &StrasseRef, lat: f64, lon: f64) -> f64 {
    geo_core::haversine_km(lat, lon, s.lat, s.lon)
}

#[allow(dead_code)]
pub(crate) fn land_kuerzel(l: Option<Land>) -> &'static str {
    l.map_or("?", Land::kuerzel)
}

pub(crate) fn lade<'a>(idx: &'a Index, ids: impl IntoIterator<Item = u32>) -> Vec<StrasseRef> {
    let mut v: Vec<u32> = ids.into_iter().collect();
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|i| idx.strasse(i)).collect()
}

#[cfg(test)]
pub(crate) mod testdaten {
    use geo_index::Index;
    use std::sync::OnceLock;

    /// Teststadt-Index einmal je Testprozess.
    pub fn index() -> &'static Index {
        static I: OnceLock<(tempfile::TempDir, Index)> = OnceLock::new();
        &I.get_or_init(|| {
            let d = tempfile::tempdir().unwrap();
            geo_bau::teststadt_bauen(d.path()).unwrap();
            let i = Index::open(&d.path().join("index")).unwrap();
            (d, i)
        })
        .1
    }

    /// Gold-Index: Teststadt plus die Gold-Adressen aus ganz Deutschland und Musterwalde, einmal je Testprozess.
    pub fn gold() -> &'static Index {
        static I: OnceLock<(tempfile::TempDir, Index)> = OnceLock::new();
        &I.get_or_init(|| {
            let d = tempfile::tempdir().unwrap();
            geo_bau::gold_bauen(d.path()).unwrap();
            let i = Index::open(&d.path().join("index")).unwrap();
            (d, i)
        })
        .1
    }

    /// Kiel/Neumünster-Fixture mit Orten von Interesse und Haltestellen einmal je Testprozess.
    pub fn kiel() -> &'static Index {
        static I: OnceLock<(tempfile::TempDir, Index)> = OnceLock::new();
        &I.get_or_init(|| {
            let d = tempfile::tempdir().unwrap();
            geo_bau::kiel_bauen(d.path()).unwrap();
            let i = Index::open(&d.path().join("index")).unwrap();
            (d, i)
        })
        .1
    }
}
