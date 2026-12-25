//! Meldungen des Verkehrsdienstes (`toyu.traffic.sperrexport --meldungen`): GeoJSON, minütlich geholt und in
//! `GET /traffic/incidents` mitgeliefert. Ist die Quelle nicht erreichbar, gilt der letzte Stand weiter.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde_json::Value;

static STAND: RwLock<Option<Arc<Vec<Value>>>> = RwLock::new(None);
const MAX_BYTES: u64 = 30 * 1024 * 1024;

/// Übernimmt eine FeatureCollection; Einträge ohne Kennung oder Punkte fallen weg. Rückgabe: Anzahl.
pub fn setze(json: &str) -> Result<usize, String> {
    let mut daten: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let Some(Value::Array(mut liste)) = daten.get_mut("features").map(Value::take) else {
        return Err("keine FeatureCollection".into());
    };
    liste.retain(|f| f["properties"]["id"].is_string() && punkte(f).next().is_some());
    let zahl = liste.len();
    *STAND.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(liste));
    Ok(zahl)
}

pub fn alle() -> Arc<Vec<Value>> {
    STAND
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// (Breite, Länge) aller Punkte eines Features (Punkt oder Linie).
pub fn punkte(feature: &Value) -> impl Iterator<Item = (f64, f64)> + '_ {
    let g = &feature["geometry"];
    let linie = (g["type"] == "LineString")
        .then(|| g["coordinates"].as_array())
        .flatten();
    let punkt = (g["type"] == "Point").then(|| &g["coordinates"]);
    punkt
        .into_iter()
        .chain(linie.into_iter().flatten())
        .filter_map(|p| Some((p[1].as_f64()?, p[0].as_f64()?)))
}

/// Holt die Meldungen in einem eigenen Faden, sofort und dann jede Minute.
pub fn starte_abruf(url: String) {
    std::thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        loop {
            let ergebnis = agent
                .get(&url)
                .call()
                .and_then(|mut a| a.body_mut().with_config().limit(MAX_BYTES).read_to_string())
                .map_err(|e| e.to_string())
                .and_then(|t| setze(&t));
            if ergebnis.is_err() {
                eprintln!("geo-routing: Meldungen nicht geholt, alter Stand gilt weiter");
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}
