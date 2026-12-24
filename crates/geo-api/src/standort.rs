//! Ungefährer Standort aus der IP-Adresse, aus einer Datenbank auf dem eigenen Rechner (DB-IP Lite oder GeoLite2, Format MMDB).
//! Weder die Adresse noch das Ergebnis werden gespeichert oder protokolliert; kein Aufruf an Dritte.

use crate::{schutz::client_adresse, AppState};
use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, Request},
    response::IntoResponse,
    Json,
};
use maxminddb::{geoip2, Reader};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    net::IpAddr,
    path::PathBuf,
    sync::{Arc, RwLock},
    time::{Duration, Instant, SystemTime},
};

/// So oft wird nachgesehen, ob die Datei erneuert wurde.
const PRUEFEN: Duration = Duration::from_secs(600);

#[derive(Default)]
struct Stand {
    leser: Option<Arc<Reader<Vec<u8>>>>,
    geaendert: Option<SystemTime>,
    geprueft: Option<Instant>,
}

pub struct IpDatenbank {
    datei: PathBuf,
    stand: RwLock<Stand>,
}

impl IpDatenbank {
    /// Die Datei darf noch fehlen: sie wird später gelesen, ebenso jede neue Fassung.
    pub fn neu(datei: PathBuf) -> Self {
        Self {
            datei,
            stand: Default::default(),
        }
    }

    fn leser(&self) -> Option<Arc<Reader<Vec<u8>>>> {
        {
            let s = self.stand.read().expect("Sperre");
            if s.geprueft.is_some_and(|t| t.elapsed() < PRUEFEN) && s.leser.is_some() {
                return s.leser.clone();
            }
        }
        let mut s = self.stand.write().expect("Sperre");
        let geaendert = std::fs::metadata(&self.datei).and_then(|m| m.modified()).ok();
        if geaendert.is_some() && geaendert != s.geaendert {
            match Reader::open_readfile(&self.datei) {
                Ok(r) => (s.leser, s.geaendert) = (Some(Arc::new(r)), geaendert),
                Err(e) => eprintln!("IP-Datenbank nicht lesbar: {e}"),
            }
        }
        s.geprueft = Some(Instant::now());
        s.leser.clone()
    }

    /// Breite und Länge (auf zwei Stellen, rund 1 km) und der Ortsname in `sprache`.
    fn suche(&self, ip: IpAddr, sprache: &str) -> Option<(f64, f64, Option<String>)> {
        let leser = self.leser()?;
        let treffer = leser.lookup(ip).ok()?.decode::<geoip2::City>().ok()??;
        let rund = |w: f64| (w * 100.0).round() / 100.0;
        let ort = if sprache == "en" {
            treffer.city.names.english
        } else {
            treffer.city.names.german.or(treffer.city.names.english)
        };
        Some((
            rund(treffer.location.latitude?),
            rund(treffer.location.longitude?),
            ort.map(String::from),
        ))
    }
}

/// `GET /locate`: ungefährer Standort des Aufrufers, sonst `{"source": null}`.
pub async fn standort(
    State(s): State<Arc<AppState>>,
    Query(p): Query<HashMap<String, String>>,
    anfrage: Request<Body>,
) -> impl IntoResponse {
    let sprache = p.get("lang").map_or("de", String::as_str);
    let gefunden = client_adresse(&s, &anfrage)
        .parse::<IpAddr>()
        .ok()
        .and_then(|ip| s.ip_datenbank.as_ref()?.suche(ip, sprache));
    let antwort: Value = match gefunden {
        Some((lat, lon, city)) => json!({"source": "ip", "latitude": lat, "longitude": lon, "city": city}),
        None => json!({"source": null}),
    };
    ([(header::CACHE_CONTROL, "no-store")], Json(antwort))
}
