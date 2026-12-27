//! Querschnitt vor jedem Handler: CORS, Anmeldung und Rechte, Ratenbegrenzung, Zeitlimit, Kopfzeilen, Zähler.
//! Es wird nie die Abfragezeichenfolge protokolliert (Anschriften sind personenbezogen).

use crate::AppState;
use axum::{
    body::Body,
    extract::{ConnectInfo, State},
    http::{header, HeaderValue, Method, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use geo_auth::Entscheidung;
use serde_json::json;
use std::{
    net::SocketAddr,
    sync::{atomic::Ordering, Arc},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Offene Pfade: Adresssuche und Geocoding (K1 bis K6). Sie brauchen keinen Schlüssel; es gilt nur die Ratenbegrenzung je Adresse.
pub fn ist_offen(methode: &Method, pfad: &str) -> bool {
    let lesen = *methode == Method::GET;
    // Adresssuche und Geocoding (Nutzerentscheidung 30.11.2026)
    (lesen && (matches!(pfad, "/autocomplete" | "/validate" | "/validate_voice" | "/reverse" | "/house_numbers" | "/places" | "/strassen" | "/locate" | "/nominatim/search" | "/api" | "/api/" | "/api/reverse") || pfad.starts_with("/photon/")))
        // Routing, Verkehrslage, Meldungen lesen (Nutzerentscheidung 03.12.2026: lesend ohne Schlüssel).
        // `POST /route` berechnet nur und ändert nichts.
        || (matches!(pfad, "/route") && (lesen || *methode == Method::POST))
        || (lesen && (pfad == "/gh/route" || pfad == "/traffic/incidents" || pfad == "/traffic/incidents/reports"))
}

/// Anfragen je Minute und Adresse für die Straßenliste eines Ortes (große Antworten, ändern sich selten).
const STRASSEN_JE_MINUTE: u32 = 60;

/// Anfragen je Minute und Adresse für Meldungen ohne Schlüssel.
const MELDUNGEN_JE_MINUTE: u32 = 30;

fn ist_meldung(methode: &Method, pfad: &str) -> bool {
    *methode == Method::POST
        && (pfad == "/traffic/incidents/report"
            || pfad
                .strip_prefix("/traffic/incidents/")
                .and_then(|r| r.strip_suffix("/verify"))
                .is_some_and(|id| !id.is_empty() && !id.contains('/')))
}

/// Welches Recht ein Pfad verlangt; `None` = ohne API-Schlüssel erreichbar (Gesundheit, offene Lese-Pfade, Telemetrie mit JWT).
/// Schreibende Pfade (`/traffic/incidents/report`, `.../verify`) verlangen `traffic:write`.
pub fn benoetigtes_recht(methode: &Method, pfad: &str) -> Option<&'static str> {
    if ist_offen(methode, pfad) {
        return None;
    }
    match pfad {
        "/" | "/en" | "/en/" | "/de" | "/de/" | "/favicon.ico" | "/robots.txt" | "/sitemap.xml" | "/docs"
        | "/redoc" | "/openapi.json" | "/health" | "/health/ready" => None,
        p if (p.starts_with("/web/") || p.starts_with("/static/"))
            && (*methode == Method::GET || *methode == Method::HEAD) =>
        {
            None
        }
        // die Telemetrie meldet sich mit dem JWT des Fahrers an (nicht mit einem API-Schlüssel)
        "/telemetry/ws" => None,
        p if p.starts_with("/admin/") || p == "/metrics" => Some("admin:*"),
        p if p.starts_with("/traffic/") => Some("traffic:write"),
        p if p.starts_with("/telemetry/") => Some("telemetry:write"),
        // alles andere (auch unbekannte Pfade und Schreibversuche auf Lese-Pfaden) verlangt das strengste Recht
        _ => Some("admin:*"),
    }
}

fn ist_proxy_ip(s: &str) -> bool {
    let Ok(ip) = s.parse::<std::net::IpAddr>() else {
        return false;
    };
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        std::net::IpAddr::V6(v6) => {
            let oct = v6.octets();
            v6.is_loopback() || (oct[0] & 0xfe) == 0xfc || (oct[0] == 0xfe && (oct[1] & 0xc0) == 0x80)
        }
    }
}

pub(crate) fn client_adresse(state: &AppState, req: &Request<Body>) -> String {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or_else(|| "unbekannt".into(), |c| c.0.ip().to_string());
    if state.vertraut_proxy && ist_proxy_ip(&peer) {
        if let Some(xff) = req.headers().get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
            let hops: Vec<&str> = xff.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
            for hop in hops.iter().rev() {
                if !ist_proxy_ip(hop) {
                    return hop.chars().take(64).collect();
                }
            }
            if let Some(erste) = hops.first() {
                return erste.chars().take(64).collect();
            }
        }
    }
    peer
}

fn schluessel_aus_kopf(req: &Request<Body>) -> Option<String> {
    if let Some(v) = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        return v
            .strip_prefix("Bearer ")
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
    }
    req.headers()
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
}

/// Gesetzte Liste (`GEO_CORS_ORIGINS`) gilt für alle Pfade. Ohne Liste sind nur die offenen Pfade für jede Herkunft lesbar
/// (`*`, nie mit Cookies); geschützte Pfade bleiben ohne CORS.
fn cors_erlaubt(state: &AppState, origin: &str, offen: bool) -> Option<HeaderValue> {
    if state.cors.is_empty() && offen {
        return Some(HeaderValue::from_static("*"));
    }
    // Wildcard-CORS gilt nie für geschützte Routen (auch wenn GEO_CORS_ORIGINS=* gesetzt ist).
    if offen && state.cors.iter().any(|o| o == "*") {
        return Some(HeaderValue::from_static("*"));
    }
    state
        .cors
        .iter()
        .any(|o| o == origin)
        .then(|| HeaderValue::from_str(origin).ok())
        .flatten()
}

fn fehler(status: u16, grund: &str) -> Response {
    let mut r = (StatusCode::from_u16(status).unwrap(), Json(json!({"message": grund}))).into_response();
    if status == 401 {
        r.headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    }
    if status == 429 {
        r.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
    }
    r
}

pub async fn schutz(State(state): State<Arc<AppState>>, req: Request<Body>, next: Next) -> Response {
    let methode = req.method().clone();
    let pfad = req.uri().path().to_string();
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    // eine Vorabfrage (OPTIONS) zählt wie die angekündigte Anfrage, sonst bekäme der Browser auf offenen Pfaden kein CORS
    let gemeint = req
        .headers()
        .get(header::ACCESS_CONTROL_REQUEST_METHOD)
        .filter(|_| methode == Method::OPTIONS)
        .and_then(|v| Method::from_bytes(v.as_bytes()).ok())
        .unwrap_or_else(|| methode.clone());
    // wer einen Schlüssel nennt, wird auch bei offenen Meldungen mit ihm geprüft
    let freie_meldung = state.melden_offen && ist_meldung(&gemeint, &pfad) && schluessel_aus_kopf(&req).is_none();
    let offen = freie_meldung || ist_offen(&gemeint, &pfad);
    let cors = origin.as_deref().and_then(|o| cors_erlaubt(&state, o, offen));
    // offene Pfade erlauben wie die alte Adresssuche jede angekündigte Kopfzeile (ohne Cookies)
    let angekuendigt = req
        .headers()
        .get(header::ACCESS_CONTROL_REQUEST_HEADERS)
        .filter(|_| offen)
        .cloned();
    state.anfragen.fetch_add(1, Ordering::Relaxed);

    let mut antwort = if methode == Method::OPTIONS {
        StatusCode::NO_CONTENT.into_response()
    } else {
        let jetzt = state.start.elapsed().as_secs_f64();
        let zu_viele = (offen
            && !state
                .auth
                .begrenze(&client_adresse(&state, &req), state.offene_rate, jetzt))
            || (pfad == "/strassen"
                && !state.auth.begrenze(
                    &format!("strassen:{}", client_adresse(&state, &req)),
                    STRASSEN_JE_MINUTE,
                    jetzt,
                ))
            || (freie_meldung
                && !state.auth.begrenze(
                    &format!("melden:{}", client_adresse(&state, &req)),
                    MELDUNGEN_JE_MINUTE,
                    jetzt,
                ));
        // auf offenen Pfaden ist ein Schlüssel freiwillig; wird einer genannt, gelten seine Herkunft und seine Rate
        let abgelehnt = schluessel_aus_kopf(&req)
            .filter(|k| offen && k.starts_with("geo_"))
            .and_then(|k| {
                let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                state
                    .auth
                    .pruefe_offen(&k, origin.as_deref(), state.start.elapsed().as_secs_f64(), unix)
            });
        let entscheidung = match benoetigtes_recht(&methode, &pfad).filter(|_| !freie_meldung) {
            None => None,
            Some(recht) => {
                let jetzt = state.start.elapsed().as_secs_f64();
                let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                Some(state.auth.pruefe(
                    schluessel_aus_kopf(&req).as_deref(),
                    recht,
                    &client_adresse(&state, &req),
                    jetzt,
                    unix,
                ))
            }
        };
        match entscheidung {
            _ if zu_viele => fehler(429, "Zu viele Anfragen"),
            _ if abgelehnt.is_some() => {
                let (status, grund) = abgelehnt.unwrap_or((401, "Schlüssel ungültig"));
                fehler(status, grund)
            }
            Some(Entscheidung::Abgelehnt { status, grund }) => fehler(status, grund),
            _ => match tokio::time::timeout(Duration::from_secs(15), next.run(req)).await {
                Ok(r) => r,
                Err(_) => fehler(504, "Zeitüberschreitung"),
            },
        }
    };

    let kopf = antwort.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&state.index.hole().meta.release) {
        kopf.insert("x-geo-release", v);
    }
    kopf.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // Antworten der Schnittstellen nie zwischenspeichern; Dateien setzen selbst, wie lange sie gelten
    kopf.entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    if let Some(c) = cors {
        kopf.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, c);
        match kopf.get(header::VARY).and_then(|v| v.to_str().ok()) {
            Some(vorhanden) if vorhanden.split(',').any(|t| t.trim().eq_ignore_ascii_case("origin")) => {}
            Some(vorhanden) => {
                if let Ok(v) = HeaderValue::from_str(&format!("{vorhanden}, Origin")) {
                    kopf.insert(header::VARY, v);
                }
            }
            None => {
                kopf.insert(header::VARY, HeaderValue::from_static("Origin"));
            }
        }
        kopf.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            angekuendigt.unwrap_or_else(|| HeaderValue::from_static("authorization, x-api-key, content-type")),
        );
        kopf.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, OPTIONS"),
        );
    }
    let zaehler = match antwort.status().as_u16() {
        200..=299 => &state.antworten_2xx,
        400..=499 => &state.antworten_4xx,
        _ => &state.antworten_5xx,
    };
    zaehler.fetch_add(1, Ordering::Relaxed);
    antwort
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechte_je_pfad() {
        let g = Method::GET;
        assert_eq!(benoetigtes_recht(&g, "/health"), None);
        assert_eq!(benoetigtes_recht(&g, "/autocomplete"), None, "offen");
        assert_eq!(benoetigtes_recht(&g, "/house_numbers"), None, "offen");
        assert_eq!(benoetigtes_recht(&g, "/photon/api/"), None, "offen");
        assert!(ist_offen(&g, "/nominatim/search") && !ist_offen(&g, "/metrics"));
        assert_eq!(benoetigtes_recht(&g, "/traffic/incidents"), None, "Lesen offen");
        assert_eq!(
            benoetigtes_recht(&Method::POST, "/traffic/incidents/abc/verify"),
            Some("traffic:write")
        );
        assert_eq!(benoetigtes_recht(&Method::POST, "/route"), None);
        assert_eq!(
            benoetigtes_recht(&Method::POST, "/autocomplete"),
            Some("admin:*"),
            "Schreiben auf Lese-Pfaden bleibt zu"
        );
        assert_eq!(
            benoetigtes_recht(&Method::POST, "/traffic/incidents/report"),
            Some("traffic:write")
        );
        assert_eq!(benoetigtes_recht(&g, "/metrics"), Some("admin:*"));
        assert_eq!(benoetigtes_recht(&g, "/irgendwas"), Some("admin:*"));
    }

    #[test]
    fn proxy_ip_erkennung_und_wildcard_nur_offen() {
        assert!(ist_proxy_ip("10.244.1.2"));
        assert!(ist_proxy_ip("127.0.0.1"));
        assert!(ist_proxy_ip("192.168.178.1"));
        assert!(ist_proxy_ip("::1"));
        assert!(ist_proxy_ip("fd00::1"));
        assert!(!ist_proxy_ip("198.51.100.7"));
        assert!(!ist_proxy_ip("203.0.113.5"));
        assert!(!ist_proxy_ip("keine-ip"));
    }
}
