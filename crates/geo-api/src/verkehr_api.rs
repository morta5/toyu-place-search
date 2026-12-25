//! K10: Verkehrslage und Verkehrsmeldungen (docs/01, 1.1). Meldungen sind global (keine Mandantentrennung); wer meldet, wird nicht
//! gespeichert. Lesen ist offen, Melden und Bestätigen verlangt `traffic:write` (Schutzschicht). K12 (`/medical-facilities`) entfällt.

use crate::{
    jetzt_ms,
    params::{Params, Ungueltig},
    AppState,
};
use axum::{
    body::Bytes,
    extract::{Path, RawQuery, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use geo_core::{haversine_km, in_deutschland};
use geo_verkehr::{snap, Meldung, Richtung, Stau};
use serde_json::{json, Value};
use std::sync::Arc;

const MAX_ABSTAND_MELDUNG_M: f64 = 50.0;
/// Nennungstexte der eigenen Einträge (die Straßengeometrie stammt aus OpenStreetMap, ODbL).
const NENNUNG_MESSUNG: &str = "Fahrzeugmessungen · © OpenStreetMap-Mitwirkende";
const NENNUNG_MELDUNG: &str = "Meldung von Verkehrsteilnehmern";
/// Höchstens so viele Meldungen des Verkehrsdienstes je Antwort (Sperrungen und Schweres stehen dort zuerst).
const MAX_FREMDE: usize = 1500;
/// Obergrenze für den ganzen Bestand (`quellen=alle`).
const MAX_BESTAND: usize = 10_000;

fn fehler422(loc: &str, msg: &str) -> Ungueltig {
    Ungueltig(vec![json!({"loc": ["body", loc], "msg": msg, "type": "value_error"})])
}

/// JSON-Form der Meldung wie beim Altdienst (Jackson: camelCase).
fn meldung_json(m: &Meldung) -> Value {
    json!({
        "id": m.id, "edgeId": m.way_id, "latitude": m.lat, "longitude": m.lon, "type": m.art, "bearing": m.peilung,
        "reportedAt": m.gemeldet_ms, "lastAcknowledgedAt": m.letzte_bestaetigung_ms,
        "acknowledgements": m.bestaetigungen, "dismissals": m.ablehnungen,
    })
}

/// Versetzt eine Linie um ca. 3 m seitlich, damit Hin- und Rückrichtung getrennt sichtbar sind (wie der Altdienst).
fn versetzt(punkte: &[(f64, f64)], positiv: bool) -> Vec<(f64, f64)> {
    let (Some(a), Some(b)) = (punkte.first(), punkte.last()) else {
        return vec![];
    };
    let (dx, dy) = (b.1 - a.1, b.0 - a.0);
    let l = (dx * dx + dy * dy).sqrt();
    if l == 0.0 {
        return punkte.to_vec();
    }
    let (nx, ny) = (-dy / l, dx / l);
    let v = if positiv { 3e-5 } else { -3e-5 };
    punkte.iter().map(|(la, lo)| (la + v * ny, lo + v * nx)).collect()
}

fn stau_feature(s: &Stau) -> Value {
    let punkte = match s.richtung {
        Richtung::Vor => versetzt(&s.geometrie, true),
        Richtung::Zurueck => versetzt(&s.geometrie, false),
        Richtung::Unbekannt => s.geometrie.clone(),
    };
    json!({
        "type": "Feature",
        "geometry": {"type": "LineString", "coordinates": punkte.iter().map(|(la, lo)| json!([lo, la])).collect::<Vec<_>>()},
        "properties": {
            "edge_id": s.way_id,
            "directed_id": format!("{}:{}", s.way_id, s.richtung.text()),
            "direction": s.richtung.text(),
            "base_speed": s.basis_mps,
            "current_speed": s.aktuell_mps,
            "congestion_ratio": s.verhaeltnis,
            "severity": if s.verhaeltnis < 0.4 { "heavy" } else { "moderate" },
            "attribution": NENNUNG_MESSUNG,
        },
    })
}

fn meldung_feature(m: &Meldung) -> Value {
    json!({
        "type": "Feature",
        "geometry": {"type": "Point", "coordinates": [m.lon, m.lat]},
        "properties": {
            "id": m.id, "edge_id": m.way_id, "type": m.art, "reported_at": m.gemeldet_ms,
            "last_acknowledged_at": m.letzte_bestaetigung_ms, "acknowledgements": m.bestaetigungen,
            "dismissals": m.ablehnungen, "bearing": m.peilung, "severity": "incident",
            "attribution": NENNUNG_MELDUNG,
        },
    })
}

pub async fn liste(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let lat = p.zahl_opt("lat", -90.0, 90.0);
    let lon = p.zahl_opt("lon", -180.0, 180.0);
    let radius = p.zahl_opt("radius", 1.0, 100_000.0).unwrap_or(10_000.0);
    let alle = p.text_opt("quellen", 8).is_some_and(|q| q == "alle");
    p.fertig()?;
    let mitte = lat.zip(lon);
    let nah = |la: f64, lo: f64| mitte.map_or(true, |(a, b)| haversine_km(a, b, la, lo) * 1000.0 <= radius);
    let jetzt = jetzt_ms();
    let mut features: Vec<Value> = s
        .verkehr
        .staus(jetzt)
        .iter()
        .filter(|st| st.geometrie.iter().any(|(la, lo)| nah(*la, *lo)))
        .map(stau_feature)
        .collect();
    features.extend(
        s.verkehr
            .meldungen(jetzt)
            .iter()
            .filter(|m| nah(m.lat, m.lon))
            .map(meldung_feature),
    );
    // Meldungen des Verkehrsdienstes nur für den Ausschnitt oder auf Wunsch (`quellen=alle`): ältere Apps fragen ohne Ausschnitt
    // und bekämen sonst jede Minute den Bestand des ganzen Landes.
    let hoechstens = match (mitte, alle) {
        (Some(_), _) => MAX_FREMDE,
        (None, true) => MAX_BESTAND,
        (None, false) => 0,
    };
    features.extend(
        geo_routing::fremdmeldungen::alle()
            .iter()
            .filter(|f| geo_routing::fremdmeldungen::punkte(f).any(|(la, lo)| nah(la, lo)))
            .take(hoechstens)
            .cloned(),
    );
    Ok(Json(json!({"type": "FeatureCollection", "features": features})))
}

pub async fn berichte(State(s): State<Arc<AppState>>) -> Json<Value> {
    Json(Value::Array(
        s.verkehr.meldungen(jetzt_ms()).iter().map(meldung_json).collect(),
    ))
}

pub async fn melden(State(s): State<Arc<AppState>>, body: Bytes) -> Result<Json<Value>, Response> {
    let v: Value = serde_json::from_slice(&body)
        .map_err(|_| fehler422("body", "Körper ist kein gültiges JSON").into_response())?;
    let (lat, lon) = (v["latitude"].as_f64(), v["longitude"].as_f64());
    let (Some(lat), Some(lon)) = (lat, lon).clone() else {
        return Err(fehler422("latitude", "latitude und longitude sind Pflicht (Zahlen)").into_response());
    };
    if !in_deutschland(lat, lon) {
        return Err(fehler422("latitude", "Koordinate liegt außerhalb von Deutschland").into_response());
    }
    let art = v["type"].as_str().unwrap_or("").trim().to_string();
    if art.is_empty()
        || art.chars().count() > 32
        || !art.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '))
    {
        return Err(fehler422(
            "type",
            "type ist Pflicht: 1 bis 32 Zeichen (Buchstaben, Ziffern, _ - Leerzeichen)",
        )
        .into_response());
    }
    let peil = match &v["bearing"] {
        Value::Null => None,
        b => match b.as_f64() {
            Some(p) if (-1.0..=360.0).contains(&p) => Some(p).filter(|p| *p >= 0.0),
            _ => return Err(fehler422("bearing", "bearing muss -1 bis 360 sein").into_response()),
        },
    };
    let idx = s.index.hole();
    let Some(sn) = snap(&idx, lat, lon, peil, MAX_ABSTAND_MELDUNG_M) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"message": "Could not snap coordinates to road network"})),
        )
            .into_response());
    };
    // Ohne Angabe gilt bei Einbahnstraßen die erlaubte Richtung (wie der Altdienst)
    let peil = peil.or(sn.erlaubte_peilung);
    let strasse = idx.strasse(sn.strasse).name;
    let m = s
        .verkehr
        .melden(sn.way_id, &strasse, lat, lon, &art, peil.unwrap_or(-1.0), jetzt_ms());
    Ok(Json(meldung_json(&m)))
}

pub async fn bestaetigen(
    State(s): State<Arc<AppState>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Result<StatusCode, Ungueltig> {
    if id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(Ungueltig(vec![
            json!({"loc": ["path", "id"], "msg": "ungültige Kennung", "type": "value_error"}),
        ]));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| fehler422("body", "Körper ist kein gültiges JSON"))?;
    let Some(noch_da) = v["stillExists"].as_bool() else {
        return Err(fehler422("stillExists", "stillExists muss true oder false sein"));
    };
    // unbekannte oder fremde Kennung: ebenfalls 200, damit niemand die Kennungen anderer Mandanten ausprobieren kann
    s.verkehr.bestaetigen(&id, noch_da, jetzt_ms());
    Ok(StatusCode::OK)
}
