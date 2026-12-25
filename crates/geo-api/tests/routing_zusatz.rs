//! `traffic=false` (Preise, Vorlauf: schnellste Route ohne Verkehrslage) und Ablehnung von Punkten außerhalb der Karte.

mod gemeinsam;

use axum::http::StatusCode;
use gemeinsam::{anfrage, testapp_routing};
use serde_json::{json, Value};

const KISTE: &str = "point=54.32,10.11&point=54.32,10.15";

fn koerper(v: &geo_testkit::Attrappe, i: usize) -> Value {
    serde_json::from_str(&v.koerper.lock().unwrap()[i]).unwrap()
}

fn ohne_verkehr(k: &Value) {
    assert!(k.get("date_time").is_none(), "{k}");
    assert_eq!(
        k["costing_options"]["taxi"]["speed_types"],
        json!(["freeflow", "constrained", "predicted"])
    );
}

#[tokio::test]
async fn traffic_false_rechnet_ohne_live_verkehr() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    for uri in [
        format!("/route?{KISTE}&traffic=false"),
        format!("/gh/route?{KISTE}&traffic=false"),
    ] {
        assert_eq!(anfrage(&app, "GET", &uri, None, None).await.0, StatusCode::OK);
    }
    let body = r#"{"points":[[10.11,54.32],[10.15,54.32]],"traffic":false}"#;
    assert_eq!(
        anfrage(&app, "POST", "/route", None, Some(body)).await.0,
        StatusCode::OK
    );
    for i in 0..3 {
        ohne_verkehr(&koerper(&v, i));
    }
    // Ohne Angabe bleibt der Verkehr dabei.
    assert_eq!(
        anfrage(&app, "GET", &format!("/route?{KISTE}"), None, None).await.0,
        StatusCode::OK
    );
    assert_eq!(koerper(&v, 3)["date_time"]["type"], 0);
    assert!(koerper(&v, 3).get("costing_options").is_none());
}

#[tokio::test]
async fn punkt_ausserhalb_der_karte_wird_abgelehnt_statt_versetzt() {
    // Die Attrappe antwortet mit Wegpunkten bei Kiel; der Start in Hamburg läge rund 85 km daneben.
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (s, _, j) = anfrage(&app, "GET", "/route?point=53.5511,9.9937&point=54.32,10.15", None, None).await;
    assert_eq!(
        (s, j["code"].as_str(), j["waypoint_index"].as_u64()),
        (StatusCode::BAD_REQUEST, Some("NoSegment"), Some(0))
    );
}

#[tokio::test]
async fn optimize_shortest_ist_die_kuerzeste_strecke_ohne_verkehr() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    for uri in [
        format!("/route?{KISTE}&optimize=shortest"),
        format!("/gh/route?{KISTE}&optimize=shortest"),
    ] {
        let (s, _, j) = anfrage(&app, "GET", &uri, None, None).await;
        assert_eq!(
            (s, j["optimize"].as_str(), j["traffic"].as_bool()),
            (StatusCode::OK, Some("shortest"), Some(false))
        );
    }
    // shortest ist immer ohne Verkehr, auch wenn traffic=true dabeisteht
    let body = r#"{"points":[[10.11,54.32],[10.15,54.32]],"optimize":"shortest","traffic":true}"#;
    let (s, _, j) = anfrage(&app, "POST", "/route", None, Some(body)).await;
    assert_eq!((s, j["traffic"].as_bool()), (StatusCode::OK, Some(false)));
    for i in 0..3 {
        ohne_verkehr(&koerper(&v, i));
        assert_eq!(koerper(&v, i)["costing_options"]["taxi"]["shortest"], true);
    }
}

#[tokio::test]
async fn antwort_nennt_traffic_false_und_bleibt_ohne_angabe_unveraendert() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (_, _, j) = anfrage(&app, "GET", &format!("/route?{KISTE}&traffic=false"), None, None).await;
    assert_eq!(j["traffic"], false);
    assert!(j.get("optimize").is_none());
    let (_, _, j) = anfrage(&app, "GET", &format!("/route?{KISTE}"), None, None).await;
    assert!(j.get("traffic").is_none() && j.get("optimize").is_none());
    let (s, _, _) = anfrage(&app, "GET", &format!("/route?{KISTE}&optimize=billig"), None, None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn routen_ausserhalb_deutschlands_werden_gerechnet() {
    // Die Abdeckung bestimmt der Kartenauszug; was er nicht kennt, meldet die Versatzprüfung.
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (s, _, j) = anfrage(&app, "GET", "/route?point=48.85,2.35&point=54.32,10.15", None, None).await;
    assert_eq!((s, j["code"].as_str()), (StatusCode::BAD_REQUEST, Some("NoSegment")));
    assert_eq!(v.koerper.lock().unwrap().len(), 1);
}
