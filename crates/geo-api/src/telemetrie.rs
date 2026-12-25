//! K11: `/telemetry/ws?token=<JWT>`. Eine Textzeile `lat,lon,kmh,peilung,zeit_s` je Position; Antwort `{"speed_limit": km/h}`
//! und bei Annäherung einmalig `{"type":"incident_warning","incident":{...}}`. Anmeldung nur über das JWT (HS256, Schlüssel aus der
//! Umgebung, **kein Rückfallschlüssel**). Ein ungültiges Token führt nach dem Aufbau zum Schließen mit `POLICY_VIOLATION` (1008),
//! wie beim Altdienst.

use crate::{jetzt_ms, params::parse_abfrage, AppState};
use axum::{
    extract::{
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
        RawQuery, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use geo_auth::jwt::pruefe_jwt;
use geo_verkehr::{verarbeite, Meldung, Sitzung};
use serde_json::json;
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const POLICY_VIOLATION: u16 = 1008;
const MAX_NACHRICHT: usize = 1024;
/// Obergrenze je Verbindung: 10 Nachrichten pro Sekunde, Stoß bis 20 (Geräte senden etwa eine pro Sekunde).
const RATE_PRO_S: f64 = 10.0;
const STOSS: f64 = 20.0;
const MAX_VERSTOESSE: u32 = 200;
const LEERLAUF: Duration = Duration::from_secs(600);

pub async fn ws(
    State(s): State<Arc<AppState>>,
    RawQuery(q): RawQuery,
    kopf: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if s.jwt_schluessel.is_none() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::RETRY_AFTER, "60")],
            Json(json!({"message": "Telemetrie ist nicht konfiguriert"})),
        )
            .into_response();
    }
    // Das Token steht wie beim Altdienst in der Abfrage; zusätzlich wird `Authorization: Bearer` angenommen. Es wird nie protokolliert.
    let token = parse_abfrage(q.as_deref()).remove("token").or_else(|| {
        kopf.get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::to_string)
    });
    upgrade
        .max_message_size(MAX_NACHRICHT)
        .max_frame_size(MAX_NACHRICHT)
        .on_upgrade(move |socket| sitzung(socket, s, token))
}

async fn schliesse(mut socket: WebSocket) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code: POLICY_VIOLATION,
            reason: "unauthorized".into(),
        })))
        .await;
}

fn warnung_json(m: &Meldung) -> String {
    json!({"type": "incident_warning", "incident": {
        "id": m.id, "edge_id": m.way_id, "latitude": m.lat, "longitude": m.lon, "type": m.art, "reported_at": m.gemeldet_ms, "bearing": m.peilung,
    }})
    .to_string()
}

async fn sitzung(mut socket: WebSocket, s: Arc<AppState>, token: Option<String>) {
    let jetzt_s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let anspruch = match (&token, &s.jwt_schluessel) {
        (Some(t), Some(k)) => pruefe_jwt(t, k, jetzt_s).ok(),
        _ => None,
    };
    let Some(anspruch) = anspruch else {
        return schliesse(socket).await;
    };
    let mut sitz = Sitzung::neu(&anspruch.mandant, &anspruch.subjekt);
    let (mut fuell, mut zuletzt, mut verstoesse) = (STOSS, Instant::now(), 0u32);
    let mut limit_gezeigt = false;
    loop {
        let nachricht = match tokio::time::timeout(LEERLAUF, socket.recv()).await {
            Ok(Some(Ok(m))) => m,
            _ => return,
        };
        let Message::Text(text) = nachricht else {
            if matches!(nachricht, Message::Close(_)) {
                return;
            }
            continue;
        };
        fuell = (fuell + zuletzt.elapsed().as_secs_f64() * RATE_PRO_S).min(STOSS);
        zuletzt = Instant::now();
        if fuell < 1.0 {
            verstoesse += 1;
            if verstoesse >= MAX_VERSTOESSE {
                return schliesse(socket).await;
            }
            continue;
        }
        fuell -= 1.0;
        let idx = s.index.hole();
        let Ok(Some(a)) = verarbeite(&idx, &s.verkehr, &mut sitz, text.as_str(), jetzt_ms()) else {
            continue;
        };
        // Ein Tempolimit gibt es nur, wenn es am Weg eindeutig steht (nichts geraten). Endet der bekannte Abschnitt, folgt
        // einmal `0`, damit die App das alte Limit nicht weiter anzeigt.
        let limit = a.tempolimit_kmh.map(u32::from).or(limit_gezeigt.then_some(0));
        limit_gezeigt = a.tempolimit_kmh.is_some();
        if let Some(limit) = limit {
            if socket
                .send(Message::text(json!({"speed_limit": limit}).to_string()))
                .await
                .is_err()
            {
                return;
            }
        }
        for w in &a.warnungen {
            if socket.send(Message::text(warnung_json(w))).await.is_err() {
                return;
            }
        }
    }
}
