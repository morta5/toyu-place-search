//! Ablösung von Photon und adresssuche: die alten Aufrufer sollen nur die Basis-Adresse wechseln müssen.
//! Die erwarteten Formen stammen aus echten Antworten der Altdienste (24.12.2026).

mod gemeinsam;

use axum::{body::Body, http::Request, http::StatusCode};
use gemeinsam::*;
use tower::ServiceExt;

#[tokio::test]
async fn photon_ohne_schraegstrich_wie_bei_dispatch_api_und_provider() {
    let app = testapp_kiel();
    let (s, v) = get(&app, "/photon/api?q=Holstenstr&limit=5&lang=de&lat=54.07&lon=9.98").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["type"], "FeatureCollection");
    assert!(!v["features"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn autocomplete_ohne_types_liefert_auf_wunsch_nur_strassen_wie_die_altloesung() {
    let app = testapp_kiel_mit(|s| s.mit_standard_arten("street").expect("bekannte Art"));
    let (_, v) = get(&app, "/autocomplete?query=Holsten&limit=20").await;
    let l = v.as_array().unwrap();
    assert!(!l.is_empty() && l.iter().all(|e| e["type"] == "street"), "{v}");
    // ausdrückliche Wahl bleibt möglich
    let (_, v) = get(&app, "/autocomplete?query=Penny&types=poi").await;
    assert_eq!(v[0]["type"], "poi");
    // Photon bleibt gemischt
    let (_, v) = get(&app, "/photon/api/?q=Penny").await;
    assert!(!v["features"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn vorabfrage_des_browsers_auf_offenen_pfaden_darf_den_schluesselkopf_senden() {
    let app = testapp_kiel();
    let r = app
        .router
        .clone()
        .oneshot(
            Request::options("/autocomplete?query=a")
                .header("origin", "https://kunde.example")
                .header("access-control-request-method", "GET")
                .header("access-control-request-headers", "x-api-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    assert!(r.headers()["access-control-allow-headers"]
        .to_str()
        .unwrap()
        .contains("x-api-key"));
}

#[tokio::test]
async fn browser_schluessel_gilt_nur_von_seiner_herkunft_und_mit_eigener_rate() {
    let (klartext, mut e) = geo_auth::neuer_schluessel("web", "kunde", &["geocode:read"], "abcdef0123456789", PEPPER);
    e.rate_pro_minute = 2;
    e.herkuenfte = vec!["https://kunde.example".into()];
    let auth = geo_auth::Auth::neu(
        geo_auth::Modus::Erzwingen,
        Default::default(),
        PEPPER.into(),
        vec![e],
        100,
    )
    .unwrap();
    let app = testapp_mit(auth);
    let frage = |herkunft: Option<&'static str>, schluessel: String| {
        let mut b = Request::get("/autocomplete?query=Te").header("x-api-key", schluessel);
        if let Some(h) = herkunft {
            b = b.header("origin", h);
        }
        app.router.clone().oneshot(b.body(Body::empty()).unwrap())
    };
    let gut = Some("https://kunde.example");
    assert_eq!(
        frage(Some("https://fremd.example"), klartext.clone())
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        frage(None, klartext.clone()).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        frage(gut, "geo_web_falsch".into()).await.unwrap().status(),
        StatusCode::OK,
        "unbekannter Schlüssel zählt wie keiner"
    );
    assert_eq!(frage(gut, klartext.clone()).await.unwrap().status(), StatusCode::OK);
    assert_eq!(frage(gut, klartext.clone()).await.unwrap().status(), StatusCode::OK);
    assert_eq!(
        frage(gut, klartext.clone()).await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    // ohne Schlüssel bleibt Lesen offen (Nutzerentscheidung 30.11.2026)
    let (s, _) = get(&app, "/autocomplete?query=Te").await;
    assert_eq!(s, StatusCode::OK);
}

/// Programme, die einen Photon-Server erwarten (`/api`, `/api/`): dispatch-api, provider-api, Kunden-Web, Medical, Überwachung.
#[tokio::test]
async fn photon_unter_api_und_mit_den_feldern_die_die_programme_lesen() {
    let app = testapp_kiel();
    for pfad in [
        "/api?q=Holstenstr&limit=1&lang=de",
        "/api/?q=Holstenstr&limit=25&lang=de&lat=54.07&lon=9.98",
    ] {
        let (s, v) = get(&app, pfad).await;
        assert_eq!(s, StatusCode::OK, "{pfad}");
        assert!(!v["features"].as_array().unwrap().is_empty(), "{pfad}");
    }
    // Straße: nur `name` (sonst setzt provider-api „Holstenstraße, Holstenstraße, …“ zusammen)
    let (_, v) = get(&app, "/api?q=Holstenstr&limit=1&osm_tag=highway").await;
    let p = &v["features"][0]["properties"];
    assert_eq!(
        (p["type"].as_str(), p["street"].as_str()),
        (Some("street"), None),
        "{p}"
    );
    assert!(p["name"].is_string() && p["city"].is_string());
    // Anschrift: `street` und `housenumber`, kein `name`, Art wie bei Photon
    let (_, v) = get(&app, "/api?q=Holstenstra%C3%9Fe+10&lat=54.0735&lon=9.98").await;
    let p = &v["features"][0]["properties"];
    assert_eq!((p["type"].as_str(), p["name"].as_str()), (Some("house"), None), "{p}");
    assert_eq!(
        (p["street"].as_str(), p["housenumber"].as_str()),
        (Some("Holstenstraße"), Some("10"))
    );
    assert_eq!(
        (p["osm_key"].as_str(), p["osm_value"].as_str()),
        (Some("place"), Some("house"))
    );
}
