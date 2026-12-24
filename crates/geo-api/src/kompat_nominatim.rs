//! Nominatim-artiger Vertrag (docs/01, K6): `/nominatim/search`, Zahlen als Text, Standardlimit 1.

use crate::{
    kompat_photon::suche_features,
    params::{Params, Ungueltig},
    AppState,
};
use axum::{
    extract::{RawQuery, State},
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn suche(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Result<Json<Value>, Ungueltig> {
    let mut p = Params::aus(q.as_deref());
    let text = p.text("q", 1, 512);
    let format = p.text_opt("format", 16).unwrap_or_else(|| "json".into());
    if format != "json" && format != "jsonv2" {
        p.fehler("format", "Input should be 'json' or 'jsonv2'", "literal_error");
    }
    let limit = p.ganzzahl("limit", 1, 100, 1);
    p.fertig()?;
    let idx = s.index.hole();
    let liste: Vec<Value> = suche_features(&idx, &text, limit as usize, None, None, geo_suche::ART_ALLE, None)
        .into_iter()
        // Nennt die Eingabe eine Anschrift, die es nicht gibt, ist die Antwort leer (wie bei der alten Adresssuche), nicht
        // irgendeine ähnlich klingende Straße
        .filter(|f| !nennt_hausnummer(&text) || f["properties"]["type"] == "house")
        .map(|f| {
            let (lon, lat) = (f["geometry"]["coordinates"][0].as_f64().unwrap_or(0.0), f["geometry"]["coordinates"][1].as_f64().unwrap_or(0.0));
            let pr = &f["properties"];
            let teil = |k: &str| pr[k].as_str().unwrap_or("").to_string();
            let strasse = match pr["housenumber"].as_str() {
                Some(h) => format!("{} {h}", teil("street")),
                None => teil("street"),
            };
            // Orte von Interesse und Haltestellen beginnen mit ihrem Namen
            let strasse = if matches!(pr["type"].as_str(), Some("poi" | "stop")) {
                [teil("name"), strasse].iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(", ")
            } else {
                strasse
            };
            let ort = [teil("postcode"), teil("city")].iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" ");
            json!({"lat": format!("{lat:.7}"), "lon": format!("{lon:.7}"), "display_name": ([strasse, ort, teil("country")].iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(", "))})
        })
        .collect();
    Ok(Json(Value::Array(liste)))
}

/// „Straße 12, …“: Der Teil vor dem ersten Komma endet auf eine Hausnummer.
fn nennt_hausnummer(q: &str) -> bool {
    let mut woerter = q.split(',').next().unwrap_or("").split_whitespace().rev();
    woerter
        .next()
        .is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        && woerter.next().is_some()
}
