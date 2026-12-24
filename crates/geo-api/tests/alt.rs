//! Ersatz der alten Adresssuche: alte Adressen, alte Antwortform, Umleitung des alten Namens.

mod gemeinsam;

use axum::{body::Body, http::Request};
use gemeinsam::{anfrage, testapp, testapp_kiel_mit};
use tower::ServiceExt;

#[tokio::test]
async fn bibliothek_beispiele_und_doku_unter_den_alten_adressen() {
    let app = testapp();
    for pfad in [
        "/static/address-autocomplete.js",
        "/static/examples/single-field-example.html",
        "/static/examples/multi-field-example.html",
        "/static/examples/reverse-example.html",
        "/de",
    ] {
        let (s, _, _) = anfrage(&app, "GET", pfad, None, None).await;
        assert_eq!(s, 200, "{pfad}");
    }
    for (pfad, code) in [
        ("/static/de.html", 308),
        ("/static/index.html", 308),
        ("/docs", 307),
        ("/openapi.json", 307),
        ("/redoc", 307),
    ] {
        let (s, _, _) = anfrage(&app, "GET", pfad, None, None).await;
        assert_eq!(s, code, "{pfad}");
    }
}

#[tokio::test]
async fn pruefung_und_reverse_nennen_alle_felder_wie_frueher() {
    let app = testapp();
    let felder = [
        "exists",
        "address_id",
        "street_name",
        "city",
        "postal_code",
        "house_number",
        "latitude",
        "longitude",
        "distance_km",
        "match_type",
        "confidence",
    ];
    for pfad in [
        "/validate?street_name=Gibtsnicht&house_number=1",
        "/reverse?latitude=0&longitude=0",
    ] {
        let (s, _, v) = anfrage(&app, "GET", pfad, None, None).await;
        assert_eq!(s, 200, "{pfad}");
        assert_eq!(v["exists"], false);
        for f in felder {
            assert!(v.as_object().unwrap().contains_key(f), "{pfad}: {f} fehlt in {v}");
        }
    }
}

#[tokio::test]
async fn nur_browser_werden_unter_dem_alten_namen_umgeleitet() {
    let router = testapp_kiel_mit(|s| s.mit_umleitung("alt.example=https://neu.example").unwrap()).router;
    let frage = |methode: &str, host: &str, kopf: Option<(&str, &str)>| {
        let mut r = Request::builder()
            .method(methode)
            .uri("/autocomplete?query=Haupt&limit=2")
            .header("host", host);
        if let Some((k, v)) = kopf {
            r = r.header(k, v);
        }
        router.clone().oneshot(r.body(Body::empty()).unwrap())
    };
    for kopf in [
        ("origin", "https://kunde.example"),
        ("user-agent", "Mozilla/5.0"),
        ("sec-fetch-mode", "no-cors"),
    ] {
        let a = frage("GET", "alt.example", Some(kopf)).await.unwrap();
        assert_eq!(a.status(), 308, "{kopf:?}");
        assert_eq!(
            a.headers()["location"],
            "https://neu.example/autocomplete?query=Haupt&limit=2"
        );
        assert_eq!(a.headers()["access-control-allow-origin"], "*");
    }
    // Programme, die Umleitungen nicht folgen, und der neue Name werden bedient; Vorabfragen nie umgeleitet
    assert_eq!(
        frage("GET", "alt.example", Some(("user-agent", "python-httpx/0.27")))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        frage("GET", "neu.example", Some(("origin", "https://kunde.example")))
            .await
            .unwrap()
            .status(),
        200
    );
    let vorab = router
        .clone()
        .oneshot(
            Request::builder()
                .method("OPTIONS")
                .uri("/autocomplete?query=a")
                .header("host", "alt.example")
                .header("origin", "https://kunde.example")
                .header("access-control-request-method", "GET")
                .header("access-control-request-headers", "x-requested-with")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(vorab.status(), 204);
    assert_eq!(vorab.headers()["access-control-allow-headers"], "x-requested-with");
}

#[tokio::test]
async fn orte_und_postleitzahlen_fuer_einzelne_formularfelder() {
    let app = testapp();
    // Orte nach Namensanfang, je Ort und PLZ eine Zeile
    let (s, _, orte) = anfrage(&app, "GET", "/places?query=a", None, None).await;
    assert_eq!(s, 200);
    let (_, _, strassen) = anfrage(&app, "GET", "/autocomplete?query=Bahnhofstr", None, None).await;
    let (stadt, plz) = (
        strassen[0]["city"].as_str().unwrap(),
        strassen[0]["postal_code"].as_str().unwrap(),
    );
    let kodiert = |t: &str| t.replace(' ', "%20");
    let (_, _, nach_name) = anfrage(
        &app,
        "GET",
        &format!("/places?query={}", kodiert(&stadt.chars().take(3).collect::<String>())),
        None,
        None,
    )
    .await;
    let (_, _, nach_plz) = anfrage(&app, "GET", &format!("/places?query={}", &plz[..3]), None, None).await;
    for liste in [&nach_name, &nach_plz] {
        assert!(
            liste
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["city"] == stadt && o["postal_code"] == plz),
            "{stadt} {plz} fehlt: {liste}"
        );
    }
    assert!(orte.is_array());
    // die PLZ grenzt die Straßensuche ein
    let (_, _, passend) = anfrage(
        &app,
        "GET",
        &format!("/autocomplete?query=Bahnhofstr&postcode={plz}"),
        None,
        None,
    )
    .await;
    assert!(
        passend.as_array().unwrap().iter().all(|t| t["postal_code"] == plz),
        "{passend}"
    );
}
