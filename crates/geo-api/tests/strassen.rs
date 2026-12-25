//! `GET /strassen`: alle Straßennamen eines Ortes (Vorgabe für Spracherkennung, Abgleich verhörter Namen).

mod gemeinsam;

use axum::http::StatusCode;
use gemeinsam::{anfrage, get, q, testapp};

#[tokio::test]
async fn nennt_jede_strasse_des_ortes_einmal_und_sortiert() {
    let app = testapp();
    let (s, v) = get(&app, "/strassen?ort=Nachbarort").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["strassen"], serde_json::json!(["Hauptstraße"]));
    assert_eq!(
        (v["ort"].as_str(), v["anzahl"].as_u64(), v["abgeschnitten"].as_bool()),
        (Some("Nachbarort"), Some(1), Some(false))
    );

    let (_, v) = get(&app, "/strassen?ort=Teststadt").await;
    let namen: Vec<&str> = v["strassen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap())
        .collect();
    assert!(
        namen.contains(&"Boostedter Straße") && namen.contains(&"Straße ohne Hausnummern"),
        "{namen:?}"
    );
    assert_eq!(namen.iter().filter(|n| **n == "Hauptstraße").count(), 1);
    let mut sortiert = namen.clone();
    sortiert.sort_by_key(|n| geo_core::normalisiere_kompakt(n));
    assert_eq!(namen, sortiert);
}

#[tokio::test]
async fn schreibweise_und_postleitzahl() {
    let app = testapp();
    let (_, v) = get(&app, &format!("/strassen?ort={}", q(" teststadt "))).await;
    assert!(v["anzahl"].as_u64().unwrap() > 3);
    let (_, v) = get(&app, "/strassen?ort=Teststadt&plz=24101").await;
    let namen = v["strassen"].to_string();
    assert!(namen.contains("Einbahnstraße") && !namen.contains("Hofweg"), "{namen}");
}

#[tokio::test]
async fn unbekannt_leer_begrenzt_und_zwischenspeicherbar() {
    let app = testapp();
    let (s, v) = get(&app, "/strassen?ort=Nirgendwo").await;
    assert_eq!((s, v["anzahl"].as_u64()), (StatusCode::OK, Some(0)));
    let (_, v) = get(&app, "/strassen?ort=Teststadt&limit=2").await;
    assert_eq!(
        (v["strassen"].as_array().unwrap().len(), v["abgeschnitten"].as_bool()),
        (2, Some(true))
    );
    for falsch in [
        "/strassen",
        "/strassen?ort=",
        "/strassen?ort=Teststadt&limit=0",
        "/strassen?ort=Teststadt&limit=100000",
    ] {
        assert_eq!(get(&app, falsch).await.0, StatusCode::UNPROCESSABLE_ENTITY, "{falsch}");
    }
    let (_, kopf, _) = anfrage(&app, "GET", "/strassen?ort=Teststadt", None, None).await;
    assert_eq!(kopf["cache-control"], "public, max-age=86400");
}

#[tokio::test]
async fn ist_je_adresse_enger_begrenzt_als_die_suche() {
    let app = testapp();
    let mut letzte = StatusCode::OK;
    for _ in 0..70 {
        letzte = get(&app, "/strassen?ort=Teststadt").await.0;
    }
    assert_eq!(letzte, StatusCode::TOO_MANY_REQUESTS);
}
