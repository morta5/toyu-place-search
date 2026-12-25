//! GraphHopper gewichtet die Strecke mit; nur Anfragen in seiner Form bekommen deshalb `use_distance` (`GEO_GH_DISTANZ`).

mod gemeinsam;

use axum::http::StatusCode;
use gemeinsam::{anfrage, testapp_gh_distanz};
use serde_json::Value;

const KISTE: &str = "point=54.32,10.11&point=54.32,10.15";

#[tokio::test]
async fn nur_die_graphhopper_form_gewichtet_die_strecke() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_gh_distanz(&v.url, 0.6);
    for uri in [
        format!("/gh/route?{KISTE}"),
        format!("/route?{KISTE}"),
        format!("/gh/route?{KISTE}&optimize=shortest"),
    ] {
        assert_eq!(anfrage(&app, "GET", &uri, None, None).await.0, StatusCode::OK);
    }
    let gewicht = |i: usize| {
        let k: Value = serde_json::from_str(&v.koerper.lock().unwrap()[i]).unwrap();
        k["costing_options"]["taxi"]["use_distance"].as_f64()
    };
    assert_eq!((gewicht(0), gewicht(1), gewicht(2)), (Some(0.6), None, None));
}

#[tokio::test]
async fn die_graphhopper_antwort_hat_die_felder_des_altdienstes() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_gh_distanz(&v.url, 0.6);
    let (_, _, j) = anfrage(&app, "GET", &format!("/gh/route?{KISTE}"), None, None).await;
    let pfad = &j["paths"][0];
    assert!(
        pfad["details"].is_object() && pfad["ascend"].is_number() && pfad["descend"].is_number(),
        "{pfad}"
    );
}
