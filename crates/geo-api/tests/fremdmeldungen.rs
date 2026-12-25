//! Meldungen des Verkehrsdienstes (`GEO_MELDUNGEN_URL`) stehen in `GET /traffic/incidents`.

mod gemeinsam;

use gemeinsam::{get, testapp};

const FREMD: &str = r#"{"type":"FeatureCollection","features":[
 {"type":"Feature","geometry":{"type":"Point","coordinates":[10.12,54.32]},"properties":{"id":"nah","type":"closure","source":"berlin"}},
 {"type":"Feature","geometry":{"type":"LineString","coordinates":[[13.40,52.50],[10.121,54.321]]},"properties":{"id":"linie","type":"jam"}},
 {"type":"Feature","geometry":{"type":"Point","coordinates":[13.40,52.50]},"properties":{"id":"fern","type":"closure"}},
 {"type":"Feature","geometry":{"type":"Point","coordinates":[10.12,54.32]},"properties":{"type":"closure"}},
 {"type":"Feature","geometry":null,"properties":{"id":"ohne-ort"}}]}"#;

#[tokio::test]
async fn nahe_fremde_meldungen_stehen_in_der_verkehrslage() {
    let app = testapp();
    assert_eq!(
        geo_routing::fremdmeldungen::setze(FREMD),
        Ok(3),
        "ohne Kennung oder Ort fällt weg"
    );
    let (_, v) = get(&app, "/traffic/incidents?lat=54.32&lon=10.12&radius=5000").await;
    let ids: Vec<&str> = v["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["properties"]["id"].as_str())
        .collect();
    assert_eq!(ids, ["nah", "linie"]);
    assert!(geo_routing::fremdmeldungen::setze("<html>").is_err());
    let (_, v) = get(&app, "/traffic/incidents?lat=52.5&lon=13.4&radius=100").await;
    assert_eq!(
        v["features"].as_array().unwrap().len(),
        2,
        "der letzte Stand gilt weiter"
    );

    // ohne Ausschnitt (ältere Apps) keine fremden Einträge; wer den ganzen Bestand will, sagt es
    let (_, v) = get(&app, "/traffic/incidents").await;
    assert_eq!(v["features"].as_array().unwrap().len(), 0);
    let (_, v) = get(&app, "/traffic/incidents?quellen=alle").await;
    assert_eq!(v["features"].as_array().unwrap().len(), 3);
}
