#![allow(dead_code)]
use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

pub struct Testapp {
    pub router: Router,
    pub _dir: tempfile::TempDir,
}

pub const PEPPER: &str = "test-pepper-0123456789";

/// Dienst mit Teststadt-Index und abgeschalteter Anmeldung.
pub fn testapp() -> Testapp {
    testapp_mit(geo_auth::Auth::aus())
}

/// Dienst mit Gold-Index (Teststadt plus Gold-Adressen aus ganz Deutschland und Musterwalde), Anmeldung aus.
pub fn testapp_gold() -> Testapp {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::gold_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, geo_auth::Auth::aus(), Some(dir.path().join("index")), vec![]);
    Testapp {
        router: geo_api::app(state),
        _dir: dir,
    }
}

pub fn testapp_mit(auth: geo_auth::Auth) -> Testapp {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, auth, Some(dir.path().join("index")), vec![]);
    Testapp {
        router: geo_api::app(state),
        _dir: dir,
    }
}

/// Kieler Index mit zusätzlichen Einstellungen des Dienstes.
pub fn testapp_kiel_mit(
    f: impl FnOnce(std::sync::Arc<geo_api::AppState>) -> std::sync::Arc<geo_api::AppState>,
) -> Testapp {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::kiel_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, geo_auth::Auth::aus(), Some(dir.path().join("index")), vec![]);
    Testapp {
        router: geo_api::app(f(state)),
        _dir: dir,
    }
}

pub async fn anfrage(
    app: &Testapp,
    methode: &str,
    uri: &str,
    schluessel: Option<&str>,
    koerper: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut b = Request::builder().method(methode).uri(uri);
    if let Some(k) = schluessel {
        b = b.header("authorization", format!("Bearer {k}"));
    }
    if koerper.is_some() {
        b = b.header("content-type", "application/json");
    }
    let r = app
        .router
        .clone()
        .oneshot(b.body(Body::from(koerper.unwrap_or("").to_string())).unwrap())
        .await
        .unwrap();
    let (status, kopf) = (r.status(), r.headers().clone());
    let bytes = r.into_body().collect().await.unwrap().to_bytes();
    (status, kopf, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

pub async fn get(app: &Testapp, uri: &str) -> (StatusCode, Value) {
    let (s, _, v) = anfrage(app, "GET", uri, None, None).await;
    (s, v)
}

/// Prozent-Kodierung für Abfragetexte (nur was die Tests brauchen).
pub fn q(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// Dienst mit Teststadt-Index und Valhalla-Attrappe (oder beliebiger URL) als Routenmotor.
pub fn testapp_routing(valhalla_url: &str) -> Testapp {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, geo_auth::Auth::aus(), Some(dir.path().join("index")), vec![])
        .mit_routing(geo_routing::Valhalla::neu(valhalla_url, "taxi", 5000));
    Testapp {
        router: geo_api::app(state),
        _dir: dir,
    }
}

/// Wie `testapp_mit`, aber Meldungen ohne Schlüssel (`GEO_MELDEN_OFFEN`).
pub fn testapp_offen(auth: geo_auth::Auth) -> Testapp {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, auth, Some(dir.path().join("index")), vec![]).mit_offenen_meldungen();
    Testapp {
        router: geo_api::app(state),
        _dir: dir,
    }
}

pub fn testapp_gh_distanz(valhalla_url: &str, gewicht: f64) -> Testapp {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, geo_auth::Auth::aus(), Some(dir.path().join("index")), vec![])
        .mit_routing(geo_routing::Valhalla::neu(valhalla_url, "taxi", 5000).mit_gh_distanz(gewicht));
    Testapp {
        router: geo_api::app(state),
        _dir: dir,
    }
}

/// Dienst mit dem Kieler Index (Straßen, Adressen, Orte von Interesse, Haltestellen) und abgeschalteter Anmeldung.
pub fn testapp_kiel() -> Testapp {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::kiel_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, geo_auth::Auth::aus(), Some(dir.path().join("index")), vec![]);
    Testapp {
        router: geo_api::app(state),
        _dir: dir,
    }
}

pub fn testapp_mit_standort(datei: std::path::PathBuf) -> Testapp {
    testapp_kiel_mit(|s| s.mit_ip_datenbank(datei).mit_proxy(true))
}

/// GET mit der Adresse, die der Proxy davor meldet.
pub async fn anfrage_von(app: &Testapp, uri: &str, ip: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
    anfrage_ueber(app, uri, "10.0.0.1", ip).await
}

/// GET von der Gegenstelle `peer`, die im Kopf die Adresse `ip` behauptet.
pub async fn anfrage_ueber(
    app: &Testapp,
    uri: &str,
    peer: &str,
    ip: &str,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut anfrage = Request::builder()
        .uri(uri)
        .header("x-forwarded-for", ip)
        .body(Body::empty())
        .unwrap();
    let peer = std::net::SocketAddr::new(peer.parse().unwrap(), 40000);
    anfrage.extensions_mut().insert(axum::extract::ConnectInfo(peer));
    let r = app.router.clone().oneshot(anfrage).await.unwrap();
    let (status, kopf) = (r.status(), r.headers().clone());
    let bytes = r.into_body().collect().await.unwrap().to_bytes();
    (status, kopf, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}
