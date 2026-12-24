//! Photon-artiger Vertrag (docs/01, K5): GeoJSON `FeatureCollection`, Koordinaten `[lon, lat]`.

use crate::{
    params::{Params, Ungueltig},
    suche_json::mit_staat,
    suche_json::{arten_param, photon_feature},
    AppState,
};
use axum::{
    extract::{RawQuery, State},
    Json,
};
use geo_index::Index;
use geo_suche::{SuchAnfrage, Validierung};
use serde_json::{json, Value};
use std::sync::Arc;

fn feature(
    lat: f64,
    lon: f64,
    id: u32,
    strasse: &str,
    stadt: &str,
    plz: Option<&str>,
    hausnummer: Option<&str>,
) -> Value {
    let mut props = json!({
        "osm_id": id,
        "type": "house",
        "osm_key": "place",
        "osm_value": "house",
        "name": strasse,
        "street": strasse,
        "city": stadt,
    });
    if let Some(p) = plz {
        props["postcode"] = p.into();
    }
    if let Some(h) = hausnummer {
        props["housenumber"] = h.into();
    }
    json!({"type": "Feature", "geometry": {"type": "Point", "coordinates": [lon, lat]}, "properties": props})
}

pub(crate) fn feature_aus_validierung(v: &Validierung) -> Option<Value> {
    if !v.exists {
        return None;
    }
    let nr = v.house_number.as_deref().filter(|h| *h != "0");
    let s = v.street_name.as_deref()?;
    let Some(nr) = nr else {
        let mut props =
            json!({"osm_id": 0, "type": "street", "osm_key": "highway", "name": s, "street": s, "city": v.city});
        if let Some(p) = &v.postal_code {
            props["postcode"] = p.as_str().into();
        }
        let punkt = json!({"type": "Point", "coordinates": [v.longitude?, v.latitude?]});
        return Some(json!({"type": "Feature", "geometry": punkt, "properties": props}));
    };
    Some(feature(
        v.latitude?,
        v.longitude?,
        v.address_id.unwrap_or(0),
        s,
        v.city.as_deref()?,
        v.postal_code.as_deref(),
        Some(nr),
    ))
}

/// Gemeinsame Suche für Photon und Nominatim: eine Liste aus Adressen, Straßen, Orten von Interesse und Haltestellen.
pub(crate) fn suche_features(
    idx: &Index,
    q: &str,
    limit: usize,
    lat: Option<f64>,
    lon: Option<f64>,
    arten: u8,
    land: Option<String>,
) -> Vec<Value> {
    let funde = geo_suche::suche(
        idx,
        &SuchAnfrage {
            query: q.to_string(),
            city: None,
            lat,
            lon,
            limit,
            arten,
            land,
            plz: None,
        },
    );
    funde
        .iter()
        .filter_map(|f| photon_feature(f).map(|v| mit_staat(v, idx, f.staat)))
        .collect()
}

/// So antwortet Photon selbst: eine Anschrift ohne `name`, eine Straße nur mit ihrem Namen. Unter `/photon/...` bleibt die
/// Form der alten Adresssuche, mit beiden Feldern.
fn wie_photon(mut f: Value) -> Value {
    let feld = match f["properties"]["type"].as_str() {
        Some("house") => "name",
        Some("street") => "street",
        _ => return f,
    };
    if let Some(p) = f["properties"].as_object_mut() {
        p.remove(feld);
    }
    f
}

fn sammlung(features: Vec<Value>) -> Json<Value> {
    Json(json!({"type": "FeatureCollection", "features": features}))
}

/// `/api`: für Programme, die einen Photon-Server erwarten.
pub async fn suche_wie_photon(s: State<Arc<AppState>>, q: RawQuery) -> Result<Json<Value>, Ungueltig> {
    let Json(v) = suche(s, q).await?;
    Ok(sammlung(
        v["features"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(wie_photon)
            .collect(),
    ))
}

/// `/api/reverse`: ebenso (`/reverse` gehört der Form der alten Adresssuche).
pub async fn reverse_wie_photon(s: State<Arc<AppState>>, q: RawQuery) -> Result<Json<Value>, Ungueltig> {
    let Json(v) = reverse(s, q).await?;
    Ok(sammlung(
        v["features"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(wie_photon)
            .collect(),
    ))
}

pub async fn suche(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let text = p.text("q", 1, 256);
    let limit = p.ganzzahl("limit", 1, 100, 10);
    let lat = p.zahl_opt("lat", -90.0, 90.0);
    let lon = p.zahl_opt("lon", -180.0, 180.0);
    let _sprache = p.text_opt("lang", 8); // angenommen, ignoriert: der Dienst antwortet nur deutsch
    let arten = arten_param(&mut p, geo_suche::ART_ALLE);
    let land = p.text_opt("countrycode", 2);
    p.fertig()?;
    let idx = s.index.hole();
    let (lat, lon) = if lat.is_some() && lon.is_some() {
        (lat, lon)
    } else {
        (None, None)
    };
    Ok(sammlung(suche_features(
        &idx,
        &text,
        limit as usize,
        lat,
        lon,
        arten,
        land,
    )))
}

pub async fn reverse(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let lat = p.zahl("lat", -90.0, 90.0);
    let lon = p.zahl("lon", -180.0, 180.0);
    p.fertig()?;
    let idx = s.index.hole();
    let v = geo_suche::reverse(&idx, lat, lon, None);
    Ok(sammlung(
        feature_aus_validierung(&v)
            .into_iter()
            .map(|f| mit_staat(f, &idx, v.staat))
            .collect(),
    ))
}
