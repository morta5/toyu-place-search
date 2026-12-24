//! Gesundheit, Metriken, Verwaltung.

use crate::AppState;
use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde_json::{json, Value};
use std::{
    sync::{atomic::Ordering, Arc},
    time::{SystemTime, UNIX_EPOCH},
};

/// Ab diesem Alter (Sekunden) gilt der Index als veraltet (docs/02, 2.7): der Dienst läuft weiter und meldet es nur.
pub const VERALTET_NACH_S: u64 = 48 * 3600;

fn jetzt() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub async fn wurzel() -> impl IntoResponse {
    Json(json!({"message": "geo-dienst", "docs": "geo-software/geo-dienst/docs"}))
}

pub async fn health() -> impl IntoResponse {
    Json(json!({"status": "ok"}))
}

pub async fn bereit(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    let i = s.index.hole();
    let alter = jetzt().saturating_sub(i.meta.gebaut_am);
    let status = if i.meta.adressen == 0 && i.meta.strassen == 0 {
        "defekt"
    } else if alter > VERALTET_NACH_S {
        "veraltet"
    } else {
        "bereit"
    };
    let code = if status == "defekt" {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };
    (
        code,
        Json(json!({"status": status, "release": i.meta.release, "alter_sekunden": alter})),
    )
}

pub async fn metriken(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    let i = s.index.hole();
    let m = &i.meta;
    let z = |a: &std::sync::atomic::AtomicU64| a.load(Ordering::Relaxed);
    let beobachtet: String = {
        let mut v: Vec<_> = s.auth.beobachtet().into_iter().collect();
        v.sort();
        v.iter()
            .map(|(b, n)| format!("geo_anfragen_ohne_schluessel_total{{bereich=\"{b}\"}} {n}\n"))
            .collect()
    };
    let text = format!(
        "geo_anfragen_total {}\ngeo_antworten_total{{klasse=\"2xx\"}} {}\ngeo_antworten_total{{klasse=\"4xx\"}} {}\ngeo_antworten_total{{klasse=\"5xx\"}} {}\n\
geo_index_neu_geladen_total {}\ngeo_index_adressen {}\ngeo_index_strassen {}\ngeo_index_abschnitte {}\n\
geo_build_last_success_timestamp {}\ngeo_index_alter_sekunden {}\ngeo_laufzeit_sekunden {}\n{beobachtet}",
        z(&s.anfragen),
        z(&s.antworten_2xx),
        z(&s.antworten_4xx),
        z(&s.antworten_5xx),
        z(&s.neu_geladen),
        m.adressen,
        m.strassen,
        m.abschnitte,
        m.gebaut_am,
        jetzt().saturating_sub(m.gebaut_am),
        s.start.elapsed().as_secs(),
    );
    ([(axum::http::header::CONTENT_TYPE, "text/plain; version=0.0.4")], text)
}

pub async fn neu_laden(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    match s.neu_laden() {
        Ok(release) => (StatusCode::OK, Json(json!({"release": release}))),
        // Fehlertext ohne Pfade nach außen; Einzelheiten stehen im Journal
        Err(e) => {
            eprintln!("geo-dienst: Neuladen fehlgeschlagen: {e:#}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"message": "Neuladen fehlgeschlagen, alter Stand bleibt aktiv"})),
            )
        }
    }
}

pub async fn release(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    Json(serde_json::to_value(&s.index.hole().meta).unwrap_or(Value::Null))
}

/// Protokolle der Läufe aus `<wurzel>/protokolle/*.json` (Kurzfassung). Die Wurzel ergibt sich aus dem Indexpfad
/// `<wurzel>/aktiv/index` (aufgelöst: `<wurzel>/releases/<id>/index`).
pub async fn laeufe(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    let mut liste = Vec::new();
    let wurzel = s
        .index_pfad
        .as_ref()
        .and_then(|p| std::fs::canonicalize(p).ok())
        .and_then(|p| Some(p.parent()?.parent()?.parent()?.to_path_buf()));
    if let Some(dir) = wurzel.map(|w| w.join("protokolle")) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if let Some(v) = std::fs::read_to_string(e.path())
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            {
                liste.push(json!({"release": v.get("release"), "ergebnis": v.get("ergebnis"), "ende": v.get("ende"), "begruendung": v.get("begruendung"), "teilausfaelle": v.get("teilausfaelle")}));
            }
        }
    }
    liste.sort_by_key(|v| v["release"].as_str().map(str::to_string));
    Json(Value::Array(liste))
}
