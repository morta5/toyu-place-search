//! Vertrag der alten Adresssuche (docs/01, 1.3): `/autocomplete`, `/validate`, `/validate_voice`, `/reverse`.
//! "Nicht gefunden" ist immer HTTP 200; Parameterfehler sind 422 mit `{"detail":[...]}`.

use crate::{
    params::{Params, Ungueltig},
    suche_json::{arten_param, autocomplete_eintrag},
    AppState,
};
use axum::{
    extract::{RawQuery, State},
    Json,
};
use geo_suche::{SuchAnfrage, Validierung};
use serde_json::{Map, Value};
use std::sync::Arc;

pub fn validierung_json(v: &Validierung) -> Value {
    let mut m = Map::new();
    m.insert("exists".into(), v.exists.into());
    let mut setze = |k: &str, w: Option<Value>| {
        if let Some(w) = w {
            m.insert(k.into(), w);
        }
    };
    setze("address_id", v.address_id.map(Into::into));
    setze("street_name", v.street_name.clone().map(Into::into));
    setze("city", v.city.clone().map(Into::into));
    setze("postal_code", v.postal_code.clone().map(Into::into));
    setze("house_number", v.house_number.clone().map(Into::into));
    setze("latitude", v.latitude.map(Into::into));
    setze("longitude", v.longitude.map(Into::into));
    setze("distance_km", v.distance_km.map(Into::into));
    setze("match_type", v.match_type.map(Into::into));
    setze("confidence", v.confidence.map(Into::into));
    Value::Object(m)
}

pub(crate) fn standort(p: &mut Params) -> (Option<f64>, Option<f64>) {
    let lat = p.zahl_opt("latitude", -90.0, 90.0);
    let lon = p.zahl_opt("longitude", -180.0, 180.0);
    match (lat, lon) {
        (Some(a), Some(b)) => (Some(a), Some(b)),
        _ => (None, None),
    }
}

pub async fn autocomplete(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let query = p.text("query", 1, 512);
    let city = p.text_opt("city", 128);
    let (lat, lon) = standort(&mut p);
    let limit = p.ganzzahl("limit", 1, 100, 10);
    let arten = arten_param(&mut p, s.standard_arten);
    p.fertig()?;
    let idx = s.index.hole();
    let funde = geo_suche::suche(
        &idx,
        &SuchAnfrage {
            query,
            city,
            lat,
            lon,
            limit: limit as usize,
            arten,
        },
    );
    Ok(Json(Value::Array(funde.iter().map(autocomplete_eintrag).collect())))
}

fn validiere(s: &AppState, q: Option<String>, sprache: bool) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let strasse = p.text("street_name", 1, 256);
    let nummer = p.text("house_number", 1, 32);
    let city = p.text_opt("city", 128);
    let (lat, lon) = standort(&mut p);
    p.fertig()?;
    let idx = s.index.hole();
    let v = if sprache {
        geo_suche::validate_voice(&idx, &strasse, &nummer, city.as_deref(), lat, lon)
    } else {
        geo_suche::validate(&idx, &strasse, &nummer, city.as_deref(), lat, lon)
    };
    Ok(Json(validierung_json(&v)))
}

pub async fn validate(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    validiere(&s, q, false)
}

pub async fn validate_voice(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    validiere(&s, q, true)
}

pub async fn reverse(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    // Fahrer-App und Kommentare der Altlösung nennen beide Schreibweisen: latitude/longitude und lat/lon
    let lat = p.zahl_alias("latitude", "lat", -90.0, 90.0);
    let lon = p.zahl_alias("longitude", "lon", -180.0, 180.0);
    let max = p.zahl_opt("max_distance_km", 0.01, 20.0);
    p.fertig()?;
    let idx = s.index.hole();
    Ok(Json(validierung_json(&geo_suche::reverse(&idx, lat, lon, max))))
}
