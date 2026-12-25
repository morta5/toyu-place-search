//! Vertrag der alten Adresssuche (docs/01, 1.3): `/autocomplete`, `/validate`, `/validate_voice`, `/reverse`.
//! "Nicht gefunden" ist immer HTTP 200; Parameterfehler sind 422 mit `{"detail":[...]}`.

use crate::{
    params::{Params, Ungueltig},
    suche_json::{arten_param, autocomplete_mit_staat},
    AppState,
};
use axum::{
    extract::{RawQuery, State},
    http::header,
    response::{IntoResponse, Response},
    Json,
};
use geo_suche::{SuchAnfrage, Validierung};
use serde_json::{json, Map, Value};
use std::sync::Arc;

/// `country_code`, wenn der Satz einem Staat zugeordnet ist.
fn mit_land(mut antwort: Value, idx: &geo_index::Index, staat: u16) -> Value {
    if let Some((code, _)) = idx.staat(staat).filter(|_| antwort["exists"] == true) {
        antwort["country_code"] = code.into();
    }
    antwort
}

pub fn validierung_json(v: &Validierung) -> Value {
    // wie die alte Adresssuche: immer alle Felder, fehlende als `null`
    let mut m = Map::new();
    let mut setze = |k: &str, w: Value| {
        m.insert(k.into(), w);
    };
    setze("exists", v.exists.into());
    setze("address_id", v.address_id.into());
    setze("street_name", v.street_name.clone().into());
    setze("city", v.city.clone().into());
    setze("postal_code", v.postal_code.clone().into());
    setze("house_number", v.house_number.clone().into());
    setze("latitude", v.latitude.into());
    setze("longitude", v.longitude.into());
    setze("distance_km", v.distance_km.into());
    setze("match_type", v.match_type.into());
    setze("confidence", v.confidence.into());
    if v.approximate {
        setze("approximate", true.into());
    }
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
    let plz = p.text_opt("postcode", 16);
    let (lat, lon) = standort(&mut p);
    let limit = p.ganzzahl("limit", 1, 100, 10);
    let arten = arten_param(&mut p, s.standard_arten);
    let land = p.text_opt("countrycode", 2);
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
            land,
            plz,
        },
    );
    Ok(Json(Value::Array(
        funde.iter().map(|f| autocomplete_mit_staat(f, &idx)).collect(),
    )))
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
    Ok(Json(mit_land(validierung_json(&v), &idx, v.staat)))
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
    let max = p.zahl_opt("max_distance_km", 0.0, 20000.0);
    p.fertig()?;
    let idx = s.index.hole();
    let v = geo_suche::reverse(&idx, lat, lon, max);
    Ok(Json(mit_land(validierung_json(&v), &idx, v.staat)))
}

/// Orte mit PLZ für die Formularfelder „PLZ“ und „Ort“: Anfang von Name oder PLZ.
pub async fn orte(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let query = p.text("query", 1, 128);
    let limit = p.ganzzahl("limit", 1, 50, 10);
    p.fertig()?;
    let idx = s.index.hole();
    Ok(Json(Value::Array(
        geo_suche::orte(&idx, &query, limit as usize)
            .into_iter()
            .map(|(city, plz)| json!({"city": city, "postal_code": plz}))
            .collect(),
    )))
}

/// Größte Länge der Straßenliste.
const MAX_STRASSEN: i64 = 5000;

/// Alle Straßennamen eines Ortes (Vorgabe für die Spracherkennung, Abgleich verhörter Namen). Öffentliche Kartendaten, die sich nur
/// mit dem Index ändern.
pub async fn strassen(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Response, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let ort = p.text("ort", 1, 128);
    let plz = p.text_opt("plz", 10);
    let limit = p.ganzzahl("limit", 1, MAX_STRASSEN, MAX_STRASSEN) as usize;
    p.fertig()?;
    let idx = s.index.hole();
    let mut namen = tokio::task::spawn_blocking({
        let (idx, ort) = (idx.clone(), ort.clone());
        move || geo_suche::strassennamen(&idx, &ort, plz.as_deref())
    })
    .await
    .unwrap_or_default();
    let abgeschnitten = namen.len() > limit;
    namen.truncate(limit);
    Ok((
        [(header::CACHE_CONTROL, "public, max-age=86400")],
        Json(json!({"ort": ort.trim(), "anzahl": namen.len(), "abgeschnitten": abgeschnitten, "strassen": namen})),
    )
        .into_response())
}

/// Alle Hausnummern einer Straße aus `/autocomplete` (`street_id`), natürlich sortiert. `street` (der Straßenname) schützt vor einer
/// veralteten Kennung nach einem Indexwechsel: passt er nicht, ist die Liste leer.
pub async fn hausnummern(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let id = p.text("street_id", 1, 10);
    let name = p.text_opt("street", 256);
    p.fertig()?;
    let idx = s.index.hole();
    let Some(id) = id.parse::<u32>().ok().filter(|i| *i < idx.anzahl_strassen()) else {
        return Ok(Json(Value::Array(vec![])));
    };
    let strasse = idx.strasse(id);
    if name.is_some_and(|n| n != strasse.name) {
        return Ok(Json(Value::Array(vec![])));
    }
    let mut nummern: Vec<_> = idx.adressen_der_strasse(&strasse).collect();
    nummern.sort_by_cached_key(|a| {
        let zahl: String = a.hausnummer.chars().take_while(char::is_ascii_digit).collect();
        (zahl.parse::<u32>().unwrap_or(u32::MAX), a.hausnummer.to_lowercase())
    });
    Ok(Json(Value::Array(
        nummern
            .iter()
            .map(|a| {
                json!({"house_number": a.hausnummer, "address_id": a.id, "latitude": a.lat, "longitude": a.lon,
                "postal_code": a.plz.as_ref().or(strasse.plz.as_ref())})
            })
            .collect(),
    )))
}
