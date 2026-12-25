//! Verträge aus Aufnahmen der Altdienste (24.12.2026, öffentliche Koordinaten in Kiel): `route.toyumobility.de` (GraphHopper).
//! Die Aufrufer bleiben unverändert, wenn der neue Dienst jedes Feld der alten Antwort liefert, das jemand lesen könnte.

mod gemeinsam;

use axum::http::StatusCode;
use gemeinsam::{anfrage, testapp_routing};
use serde_json::Value;
use std::collections::BTreeSet;

/// Felder, die der neue Dienst bewusst nicht liefert: Innereien des GraphHopper bzw. Höhen- und Peilungswerte, die kein Aufrufer liest.
const FEHLT_BEWUSST: [&str; 9] = [
    ".hints.visited_nodes.average",
    ".hints.visited_nodes.sum",
    ".info.road_data_timestamp",
    ".paths[].ascend",
    ".paths[].descend",
    ".paths[].instructions[].heading",
    ".paths[].instructions[].last_heading",
    ".paths[].instructions[].ferry",
    ".paths[].instructions[].street_ref",
];

fn felder(v: &Value, pfad: String, aus: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => o.iter().for_each(|(k, x)| felder(x, format!("{pfad}.{k}"), aus)),
        Value::Array(a) => a.iter().for_each(|x| felder(x, format!("{pfad}[]"), aus)),
        _ => {
            aus.insert(pfad);
        }
    }
}

async fn vergleiche(abfrage: &str, aufnahme: &str) {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (status, _, neu) = anfrage(&app, "GET", abfrage, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let (mut alt_felder, mut neu_felder) = (BTreeSet::new(), BTreeSet::new());
    felder(&serde_json::from_str(aufnahme).unwrap(), String::new(), &mut alt_felder);
    felder(&neu, String::new(), &mut neu_felder);
    let fehlt: Vec<_> = alt_felder
        .difference(&neu_felder)
        .filter(|f| !FEHLT_BEWUSST.contains(&f.as_str()))
        .collect();
    assert!(fehlt.is_empty(), "Felder des Altdienstes fehlen: {fehlt:?}");
}

#[tokio::test]
async fn graphhopper_kurzform_von_dispatch_und_provider() {
    vergleiche(
        "/route?point=54.32,10.11&point=54.32,10.15&profile=car&locale=en&calc_points=false",
        include_str!("aufnahmen/graphhopper-kurz.json"),
    )
    .await;
}

#[tokio::test]
async fn graphhopper_mit_punkten_als_liste() {
    vergleiche(
        "/route?point=54.32,10.11&point=54.32,10.15&profile=car&points_encoded=false",
        include_str!("aufnahmen/graphhopper-punkte.json"),
    )
    .await;
}

/// `route.api` (Fahrer-App, dispatch): der geo-dienst reicht die OSRM-Antwort von Valhalla unverändert durch; die Aufnahme aus
/// dem neuen Valhalla muss jedes Feld der Altantwort enthalten.
#[test]
fn osrm_des_neuen_valhalla_hat_alle_felder_von_route_api() {
    let (mut alt, mut neu) = (BTreeSet::new(), BTreeSet::new());
    felder(
        &serde_json::from_str(include_str!("aufnahmen/osrm-routeapi.json")).unwrap(),
        String::new(),
        &mut alt,
    );
    felder(
        &serde_json::from_str(include_str!("aufnahmen/osrm-valhalla.json")).unwrap(),
        String::new(),
        &mut neu,
    );
    let fehlt: Vec<_> = alt.difference(&neu).collect();
    assert!(fehlt.is_empty(), "Felder fehlen: {fehlt:?}");
}

#[tokio::test]
async fn verkehrslage_hat_die_form_von_route_api() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (status, _, neu) = anfrage(&app, "GET", "/traffic/incidents", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let alt: Value = serde_json::from_str(include_str!("aufnahmen/incidents-routeapi.json")).unwrap();
    assert_eq!(neu["type"], alt["type"]);
    assert!(neu["features"].is_array() && alt["features"].is_array());
}
