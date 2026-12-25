//! Vollsperrungen des Verkehrsdienstes (`toyu.traffic.sperrexport`): `[{"lat","lon","peilung"}]`, minütlich geholt.
//! Ist die Quelle nicht erreichbar, gilt der letzte Stand weiter.

use std::sync::RwLock;
use std::time::Duration;

use crate::Sperre;

static STAND: RwLock<Vec<Sperre>> = RwLock::new(Vec::new());
const MAX_BYTES: u64 = 20 * 1024 * 1024;

pub fn setze(json: &str) -> Result<usize, String> {
    let liste: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let neu: Vec<Sperre> = liste
        .iter()
        .filter_map(|v| {
            let (lat, lon) = (v["lat"].as_f64()?, v["lon"].as_f64()?);
            ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then(|| Sperre {
                lat,
                lon,
                peilung: v["peilung"].as_f64().unwrap_or(-1.0),
            })
        })
        .collect();
    let zahl = neu.len();
    *STAND.write().unwrap_or_else(|e| e.into_inner()) = neu;
    Ok(zahl)
}

pub fn alle() -> Vec<Sperre> {
    STAND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Holt die Liste in einem eigenen Faden, sofort und dann jede Minute.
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
                eprintln!("geo-routing: Sperrungen nicht geholt, alter Stand gilt weiter");
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}
