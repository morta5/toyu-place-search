//! Valhalla als gekapselter Routenmotor (nur HTTP/JSON zu einer festen Adresse, nie nach außen) und die zwei Antwortformen
//! der Altdienste: OSRM (Valhalla-Antwort unverändert, `routing-service`) und GraphHopper (`paths[0].time/distance/points`).

mod graphhopper;
mod polyline;

pub use graphhopper::{zu_graphhopper, GhOptionen};
pub use polyline::{polyline_dekodieren, polyline_kodieren};

use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, PartialEq)]
pub enum RouteFehler {
    /// Valhalla findet keine Route oder keinen Straßenpunkt (HTTP 400 des Altdienstes, `code: NoRoute`)
    KeineRoute(String),
    /// Valhalla nicht erreichbar, Zeitüberschreitung oder unbrauchbare Antwort (HTTP 503)
    NichtErreichbar,
}

#[derive(Clone)]
pub struct Valhalla {
    url: String,
    costing: String,
    agent: ureq::Agent,
}

/// Sprache der Anfrage: "de" -> "de-DE" (wie `ValhallaClient.anfrage`).
pub fn sprache(locale: &str) -> String {
    let l = locale.trim();
    if l.len() == 2 {
        format!("{l}-{}", l.to_uppercase())
    } else {
        l.to_string()
    }
}

impl Valhalla {
    pub fn neu(url: &str, costing: &str, timeout_ms: u64) -> Valhalla {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(timeout_ms)))
            .http_status_as_error(false)
            .build()
            .into();
        Valhalla {
            url: url.trim_end_matches('/').to_string(),
            costing: costing.to_string(),
            agent,
        }
    }

    /// Anfragekörper: Abfahrt "jetzt" (`date_time.type = 0`), nur dann rechnet Valhalla mit dem Live-Verkehr der Flotte.
    pub fn anfrage(&self, punkte: &[(f64, f64)], locale: &str) -> Value {
        json!({
            "locations": punkte.iter().map(|(la, lo)| json!({"lat": la, "lon": lo})).collect::<Vec<_>>(),
            "costing": self.costing,
            "format": "osrm",
            "banner_instructions": true,
            "voice_instructions": true,
            "date_time": {"type": 0},
            "language": sprache(locale),
        })
    }

    /// Blockierend (aus Handlern über `spawn_blocking` aufrufen). Liefert die OSRM-Antwort von Valhalla unverändert.
    pub fn route(&self, punkte: &[(f64, f64)], locale: &str) -> Result<Value, RouteFehler> {
        let mut antwort = self
            .agent
            .post(format!("{}/route", self.url))
            .send_json(self.anfrage(punkte, locale))
            .map_err(|e| {
                eprintln!(
                    "geo-routing: Valhalla nicht erreichbar: {}",
                    e.to_string().replace(&self.url, "<valhalla>")
                );
                RouteFehler::NichtErreichbar
            })?;
        let status = antwort.status().as_u16();
        let json: Value = antwort
            .body_mut()
            .read_json()
            .map_err(|_| RouteFehler::NichtErreichbar)?;
        match status {
            200 if json["code"] == "Ok" && json["routes"].as_array().is_some_and(|r| !r.is_empty()) => Ok(json),
            200 | 400 => Err(RouteFehler::KeineRoute(
                json["error"]
                    .as_str()
                    .or_else(|| json["message"].as_str())
                    .unwrap_or("No route found")
                    .chars()
                    .take(200)
                    .collect(),
            )),
            _ => Err(RouteFehler::NichtErreichbar),
        }
    }
}
