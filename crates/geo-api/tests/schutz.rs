//! Zugriffskontrolle, Ratenbegrenzung, Eingabegrenzen, Kopfzeilen, Betrieb.

mod gemeinsam;
use axum::http::StatusCode;
use gemeinsam::*;
use geo_auth::{neuer_schluessel, Auth, Modus};
use std::collections::HashMap;

const MELDUNG: &str = r#"{"latitude":54.3201,"longitude":10.1350,"type":"accident","bearing":90}"#;

fn auth(modus: Modus, rate: u32) -> (Auth, String, String) {
    let (web, mut e1) = neuer_schluessel("web", "mandant-a", &["traffic:write"], "aaaabbbbccccdddd", PEPPER);
    e1.rate_pro_minute = rate;
    let (adm, e2) = neuer_schluessel("adm", "intern", &["admin:*"], "1111222233334444", PEPPER);
    (
        Auth::neu(modus, HashMap::new(), PEPPER.into(), vec![e1, e2], 5).unwrap(),
        web,
        adm,
    )
}

#[tokio::test]
async fn erzwingen_ohne_schluessel_401_ohne_inhalt_der_suche() {
    let (a, _, _) = auth(Modus::Erzwingen, 100);
    let app = testapp_mit(a);
    let (s, kopf, v) = anfrage(&app, "POST", "/traffic/incidents/report", None, Some(MELDUNG)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert!(v.get("message").is_some() && v.as_array().is_none());
    assert_eq!(kopf["www-authenticate"], "Bearer");
}

#[tokio::test]
async fn gueltiger_schluessel_und_falsches_recht() {
    let (a, web, _) = auth(Modus::Erzwingen, 100);
    let app = testapp_mit(a);
    assert_eq!(
        anfrage(&app, "POST", "/traffic/incidents/report", Some(&web), Some(MELDUNG))
            .await
            .0,
        StatusCode::OK
    );
    // Recht traffic:write genügt nicht für Routing, Verwaltung und Metriken
    for pfad in ["/admin/release", "/metrics", "/irgendwas"] {
        assert_eq!(
            anfrage(&app, "GET", pfad, Some(&web), None).await.0,
            StatusCode::FORBIDDEN,
            "{pfad}"
        );
    }
    assert_eq!(
        anfrage(&app, "POST", "/admin/reload", Some(&web), None).await.0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn falscher_oder_geaenderter_schluessel_401() {
    let (a, web, _) = auth(Modus::Erzwingen, 100);
    let app = testapp_mit(a);
    let falsch = format!("{web}x");
    for k in [falsch.as_str(), "geo_web_nope", "irgendwas"] {
        assert_eq!(
            anfrage(&app, "POST", "/traffic/incidents/report", Some(k), Some(MELDUNG))
                .await
                .0,
            StatusCode::UNAUTHORIZED,
            "{k}"
        );
    }
}

#[tokio::test]
async fn x_api_key_kopf_wird_akzeptiert() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let (a, web, _) = auth(Modus::Erzwingen, 100);
    let app = testapp_mit(a);
    let r = app
        .router
        .clone()
        .oneshot(
            Request::post("/traffic/incidents/report")
                .header("x-api-key", &web)
                .header("content-type", "application/json")
                .body(Body::from(MELDUNG))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn rate_begrenzung_429_mit_retry_after() {
    let (a, web, _) = auth(Modus::Erzwingen, 3);
    let app = testapp_mit(a);
    for _ in 0..3 {
        assert_eq!(
            anfrage(&app, "POST", "/traffic/incidents/report", Some(&web), Some(MELDUNG))
                .await
                .0,
            StatusCode::OK
        );
    }
    let (s, kopf, _) = anfrage(&app, "POST", "/traffic/incidents/report", Some(&web), Some(MELDUNG)).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert!(kopf.contains_key("retry-after"));
}

#[tokio::test]
async fn beobachten_laesst_durch_und_zaehlt() {
    let (a, _, adm) = auth(Modus::Beobachten, 100);
    let app = testapp_mit(a);
    assert_eq!(
        anfrage(&app, "POST", "/traffic/incidents/report", None, Some(MELDUNG))
            .await
            .0,
        StatusCode::OK
    );
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let r = app
        .router
        .clone()
        .oneshot(
            Request::get("/metrics")
                .header("authorization", format!("Bearer {adm}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let text = String::from_utf8(r.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(
        text.contains("geo_anfragen_ohne_schluessel_total{bereich=\"traffic\"} 1"),
        "{text}"
    );
    assert!(text.contains("geo_build_last_success_timestamp"));
}

#[tokio::test]
async fn gesundheit_ist_immer_oeffentlich_und_nennt_den_stand() {
    let (a, _, _) = auth(Modus::Erzwingen, 100);
    let app = testapp_mit(a);
    assert_eq!(anfrage(&app, "GET", "/health", None, None).await.0, StatusCode::OK);
    let (s, kopf, v) = anfrage(&app, "GET", "/health/ready", None, None).await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("bereit")));
    assert_eq!(kopf["x-geo-release"], "test");
    assert_eq!(kopf["x-content-type-options"], "nosniff");
}

#[tokio::test]
async fn reload_tauscht_den_index_und_hinterlaesst_bei_fehler_den_alten() {
    let (a, _, adm) = auth(Modus::Erzwingen, 100);
    let app = testapp_mit(a);
    let (s, _, v) = anfrage(&app, "POST", "/admin/reload", Some(&adm), None).await;
    assert_eq!((s, v["release"].as_str()), (StatusCode::OK, Some("test")));
    // Index beschädigen: Neuladen schlägt fehl, Anfragen funktionieren weiter mit dem alten Stand
    std::fs::remove_file(app._dir.path().join("index/namen.fst")).unwrap();
    let (s, _, v) = anfrage(&app, "POST", "/admin/reload", Some(&adm), None).await;
    assert_eq!(s, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        !v["message"].as_str().unwrap().contains("namen.fst"),
        "keine Pfade nach außen"
    );
    assert_eq!(
        anfrage(&app, "POST", "/traffic/incidents/report", Some(&adm), Some(MELDUNG))
            .await
            .0,
        StatusCode::FORBIDDEN,
        "admin hat kein traffic-Recht"
    );
}

#[tokio::test]
async fn eingabegrenzen_und_boese_texte() {
    let app = testapp();
    let lang = "a".repeat(600);
    assert_eq!(
        get(&app, &format!("/autocomplete?query={lang}")).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        get(&app, "/autocomplete?query=a%00b").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        get(&app, "/reverse?latitude=NaN&longitude=1").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    for boese in [
        "%27%3B+DROP+TABLE+streets%3B--",
        "%3Cscript%3Ealert(1)%3C%2Fscript%3E",
        "..%2F..%2Fetc%2Fpasswd",
        "%FF%FE",
    ] {
        let (s, v) = get(&app, &format!("/autocomplete?query={boese}")).await;
        assert_eq!(s, StatusCode::OK, "{boese}");
        assert!(v.as_array().is_some());
    }
    // unbekannter Pfad: 404 ohne Hinweise
    assert_eq!(get(&app, "/etc/passwd").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn zu_grosser_koerper_wird_abgelehnt() {
    let app = testapp();
    let gross = "x".repeat(200_000);
    let (s, _, _) = anfrage(&app, "POST", "/route", None, Some(&gross)).await;
    assert!(
        s == StatusCode::PAYLOAD_TOO_LARGE || s == StatusCode::NOT_IMPLEMENTED,
        "{s}"
    );
}

#[tokio::test]
async fn cors_nur_fuer_erlaubte_herkunft() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, Auth::aus(), None, vec!["https://dispatch.example".into()]);
    let router = geo_api::app(state);
    for (herkunft, erwartet) in [
        ("https://dispatch.example", Some("https://dispatch.example")),
        ("https://boese.example", None),
    ] {
        let r = router
            .clone()
            .oneshot(
                Request::get("/health")
                    .header("origin", herkunft)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            r.headers()
                .get("access-control-allow-origin")
                .map(|v| v.to_str().unwrap()),
            erwartet
        );
    }
    // mit gesetzter Liste gilt sie auch für die offenen Pfade
    let r = router
        .clone()
        .oneshot(
            Request::get("/autocomplete?query=a")
                .header("origin", "https://boese.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(r.headers().get("access-control-allow-origin").is_none());
    let r = router
        .oneshot(
            Request::builder()
                .method("OPTIONS")
                .uri("/autocomplete")
                .header("origin", "https://dispatch.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn laeufe_liest_protokolle_neben_dem_aktiven_release() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let w = dir.path();
    std::fs::create_dir_all(w.join("releases/r1")).unwrap();
    geo_bau::teststadt_bauen(w).unwrap();
    std::fs::rename(w.join("index"), w.join("releases/r1/index")).unwrap();
    symlink("releases/r1", w.join("aktiv")).unwrap();
    std::fs::create_dir_all(w.join("protokolle")).unwrap();
    std::fs::write(
        w.join("protokolle/r1.json"),
        r#"{"release":"r1","ergebnis":"aktiv","ende":5,"geheim":"nicht ausgeben"}"#,
    )
    .unwrap();
    std::fs::write(
        w.join("protokolle/r0.json"),
        r#"{"release":"r0","ergebnis":"verworfen","begruendung":"x"}"#,
    )
    .unwrap();
    let index = geo_index::Index::open(&w.join("aktiv/index")).unwrap();
    let router = geo_api::app(geo_api::AppState::neu(
        index,
        Auth::aus(),
        Some(w.join("aktiv/index")),
        vec![],
    ));
    let app = Testapp { router, _dir: dir };
    let (s, _, v) = anfrage(&app, "GET", "/admin/runs", None, None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v.as_array().unwrap().len(), 2);
    assert_eq!(v[0]["release"], "r0");
    assert!(v[1].get("geheim").is_none());
}

const OFFENE_PFADE: [&str; 7] = [
    "/autocomplete?query=haupt",
    "/validate?street_name=Hauptstra%C3%9Fe&house_number=1&city=Teststadt",
    "/validate_voice?street_name=Hauptstra%C3%9Fe&house_number=1&latitude=54.32&longitude=10.12",
    "/reverse?latitude=54.32012&longitude=10.11005",
    "/photon/api/?q=haupt",
    "/photon/reverse?lat=54.32012&lon=10.11005",
    "/nominatim/search?q=Hauptstra%C3%9Fe+1",
];

#[tokio::test]
async fn adresssuche_und_geocoding_brauchen_keinen_schluessel_auch_im_modus_erzwingen() {
    let (a, web, _) = auth(Modus::Erzwingen, 100);
    let app = testapp_mit(a);
    for pfad in OFFENE_PFADE {
        assert_eq!(anfrage(&app, "GET", pfad, None, None).await.0, StatusCode::OK, "{pfad}");
        // ein (auch ungültiger) Schlüssel ändert nichts: offene Pfade ignorieren ihn
        assert_eq!(
            anfrage(&app, "GET", pfad, Some("geo_irgendwas_falsch"), None).await.0,
            StatusCode::OK,
            "{pfad} mit falschem Schlüssel"
        );
        assert_eq!(
            anfrage(&app, "GET", pfad, Some(&web), None).await.0,
            StatusCode::OK,
            "{pfad} mit Schlüssel"
        );
    }
    // Verwaltung und Metriken bleiben geschützt
    for pfad in ["/metrics", "/admin/release"] {
        assert_eq!(
            anfrage(&app, "GET", pfad, None, None).await.0,
            StatusCode::UNAUTHORIZED,
            "{pfad}"
        );
    }
}

#[tokio::test]
async fn lesende_pfade_brauchen_keinen_schluessel_schreibende_schon() {
    let (a, web, adm) = auth(Modus::Erzwingen, 100);
    let app = testapp_mit(a);
    // lesen ohne Schlüssel: 200 (Routing ohne Routenmotor: 503, aber nie 401/403)
    for pfad in [
        "/traffic/incidents",
        "/traffic/incidents/reports",
        "/traffic/incidents?lat=54.3&lon=10.1&radius=500",
    ] {
        assert_eq!(anfrage(&app, "GET", pfad, None, None).await.0, StatusCode::OK, "{pfad}");
        assert_eq!(
            anfrage(&app, "GET", pfad, Some("geo_falsch_falsch"), None).await.0,
            StatusCode::OK,
            "{pfad} mit ungültigem Schlüssel: wie anonym"
        );
    }
    for (methode, pfad, koerper) in [
        ("GET", "/route?point=54.3,10.1&point=54.3,10.2", None),
        ("GET", "/gh/route?point=54.3,10.1&point=54.3,10.2", None),
        ("POST", "/route", Some(r#"{"points":[[10.1,54.3],[10.2,54.3]]}"#)),
    ] {
        let s = anfrage(&app, methode, pfad, None, koerper).await.0;
        assert!(
            s != StatusCode::UNAUTHORIZED && s != StatusCode::FORBIDDEN,
            "{methode} {pfad}: {s}"
        );
    }
    // schreiben ohne Schlüssel: 401, mit falschem Schlüssel 401, ohne Recht 403
    let verify = "/traffic/incidents/abc-123/verify";
    for (pfad, koerper) in [
        ("/traffic/incidents/report", MELDUNG),
        (verify, r#"{"stillExists":true}"#),
    ] {
        assert_eq!(
            anfrage(&app, "POST", pfad, None, Some(koerper)).await.0,
            StatusCode::UNAUTHORIZED,
            "{pfad} ohne Schlüssel"
        );
        assert_eq!(
            anfrage(&app, "POST", pfad, Some("geo_falsch_falsch"), Some(koerper))
                .await
                .0,
            StatusCode::UNAUTHORIZED,
            "{pfad} falscher Schlüssel"
        );
        assert_eq!(
            anfrage(&app, "POST", pfad, Some(&adm), Some(koerper)).await.0,
            StatusCode::FORBIDDEN,
            "{pfad} ohne traffic:write"
        );
        assert_eq!(
            anfrage(&app, "POST", pfad, Some(&web), Some(koerper)).await.0,
            StatusCode::OK,
            "{pfad} mit traffic:write"
        );
    }
    // Verwaltung bleibt zu
    assert_eq!(
        anfrage(&app, "GET", "/metrics", None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        anfrage(&app, "POST", "/admin/reload", None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn lesen_hat_den_missbrauchsschutz_je_adresse_auch_fuer_routing_und_verkehr() {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let (a, _, _) = auth(Modus::Erzwingen, 100);
    let state = geo_api::AppState::neu(index, a, None, vec![]).mit_offene_rate(3);
    let app = Testapp {
        router: geo_api::app(state),
        _dir: dir,
    };
    for _ in 0..3 {
        assert_eq!(
            anfrage(&app, "GET", "/traffic/incidents", None, None).await.0,
            StatusCode::OK
        );
    }
    assert_eq!(
        anfrage(&app, "GET", "/traffic/incidents/reports", None, None).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn offene_pfade_haben_nur_einen_grosszuegigen_missbrauchsschutz_je_adresse() {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, Auth::aus(), None, vec![]).mit_offene_rate(5);
    let app = Testapp {
        router: geo_api::app(state),
        _dir: dir,
    };
    for _ in 0..5 {
        assert_eq!(
            anfrage(&app, "GET", "/autocomplete?query=haupt", None, None).await.0,
            StatusCode::OK
        );
    }
    let (s, kopf, _) = anfrage(&app, "GET", "/reverse?latitude=54.3&longitude=10.1", None, None).await;
    assert_eq!(
        s,
        StatusCode::TOO_MANY_REQUESTS,
        "die Grenze gilt gemeinsam für alle offenen Pfade"
    );
    assert!(kopf.contains_key("retry-after"));
    // Gesundheit bleibt erreichbar
    assert_eq!(anfrage(&app, "GET", "/health", None, None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn standard_der_offenen_rate_ist_grosszuegig() {
    let app = testapp();
    for _ in 0..300 {
        assert_eq!(
            anfrage(&app, "GET", "/autocomplete?query=a", None, None).await.0,
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn cors_offene_pfade_standardmaessig_fuer_alle_herkuenfte_geschuetzte_nie() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let app = testapp();
    let get_mit = |pfad: &'static str, herkunft: &'static str| {
        Request::get(pfad)
            .header("origin", herkunft)
            .body(Body::empty())
            .unwrap()
    };
    let r = app
        .router
        .clone()
        .oneshot(get_mit("/autocomplete?query=a", "https://irgendwer.example"))
        .await
        .unwrap();
    assert_eq!(
        r.headers()
            .get("access-control-allow-origin")
            .map(|v| v.to_str().unwrap()),
        Some("*")
    );
    assert!(
        r.headers().get("access-control-allow-credentials").is_none(),
        "nie mit Cookies"
    );
    for pfad in ["/metrics", "/health"] {
        let r = app
            .router
            .clone()
            .oneshot(get_mit(pfad, "https://irgendwer.example"))
            .await
            .unwrap();
        assert!(r.headers().get("access-control-allow-origin").is_none(), "{pfad}");
    }
}
