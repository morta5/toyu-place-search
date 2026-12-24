//! Hausnummern einer Straße (für die Auswahl nach der Straße in der Bibliothek) und die neuen Dateien der Startseite.

mod gemeinsam;

use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

async fn json(app: &gemeinsam::Testapp, pfad: &str) -> (u16, Value) {
    let r = app
        .router
        .clone()
        .oneshot(Request::get(pfad).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

#[tokio::test]
async fn hausnummern_einer_strasse_natuerlich_sortiert_ohne_schluessel() {
    let app = gemeinsam::testapp_kiel_mit(|s| s);
    let (_, treffer) = json(&app, "/autocomplete?query=Holstenstra%C3%9Fe&types=street&city=Kiel").await;
    let id = treffer[0]["street_id"].as_u64().expect("Straße");
    let (s, v) = json(
        &app,
        &format!("/house_numbers?street_id={id}&street=Holstenstra%C3%9Fe"),
    )
    .await;
    assert_eq!(s, 200);
    let n: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["house_number"].as_str().unwrap())
        .collect();
    assert!(!n.is_empty());
    let zahl = |s: &str| {
        s.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0)
    };
    assert!(n.windows(2).all(|w| zahl(w[0]) <= zahl(w[1])), "{n:?}");
    assert!(v[0]["latitude"].is_f64() && v[0]["address_id"].is_u64());
    // die Postleitzahl gehört zur Adresse (eine lange Straße kann mehrere haben)
    assert!(v[0].get("postal_code").is_some(), "{}", v[0]);
    // veraltete Kennung nach einem Indexwechsel: lieber nichts als die falsche Straße
    assert_eq!(
        json(&app, &format!("/house_numbers?street_id={id}&street=Andere"))
            .await
            .1,
        Value::Array(vec![])
    );
    assert_eq!(
        json(&app, "/house_numbers?street_id=99999999").await.1,
        Value::Array(vec![])
    );
    assert_eq!(json(&app, "/house_numbers").await.0, 422);
}
