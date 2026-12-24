//! Einheitliche Suche über HTTP: `/autocomplete` und `/photon/api/` liefern Adressen, Straßen, Orte von Interesse und Haltestellen in
//! einer Liste mit `type` (street, address, poi, stop), `category`, `brand` und `stop_id`. Die Felder der Altlösung bleiben.

mod gemeinsam;
use axum::http::StatusCode;
use gemeinsam::*;
use serde_json::Value;

const KIEL_HBF: &str = "latitude=54.3155&longitude=10.1307";

fn typen(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn autocomplete_poi_mit_kategorie_marke_und_abstand() {
    let app = testapp_kiel();
    let (s, v) = get(&app, &format!("/autocomplete?query=Penny&{KIEL_HBF}")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(typen(&v), ["poi", "poi", "poi", "poi"]);
    let e = &v[0];
    assert_eq!(
        (e["name"].as_str(), e["category"].as_str(), e["brand"].as_str()),
        (Some("Penny"), Some("einkaufen"), Some("Penny"))
    );
    assert_eq!(e["subtype"], "supermarket");
    assert_eq!(e["address"], "Holstenstraße 15");
    assert_eq!(
        (e["street"].as_str(), e["house_number"].as_str()),
        (Some("Holstenstraße"), Some("15"))
    );
    assert_eq!(e["city"], "Kiel");
    for feld in ["latitude", "longitude", "distance_km", "match_score", "poi_id"] {
        assert!(e.get(feld).is_some_and(|x| !x.is_null()), "{feld} fehlt: {e}");
    }
    assert!(e.get("stop_id").is_none() && e.get("street_id").is_none(), "{e}");
    assert!(e["distance_km"].as_f64().unwrap() < 2.0);
    let abstaende: Vec<f64> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["distance_km"].as_f64().unwrap())
        .collect();
    assert!(
        abstaende.windows(2).all(|w| w[0] <= w[1]),
        "gleichwertige Filialen nach Nähe: {abstaende:?}"
    );
}

#[tokio::test]
async fn autocomplete_haltestelle_mit_kennung_vor_strassen() {
    let app = testapp_kiel();
    let (_, v) = get(&app, &format!("/autocomplete?query={}&{KIEL_HBF}", q("Kiel Hbf"))).await;
    let e = &v[0];
    assert_eq!(
        (
            e["type"].as_str(),
            e["name"].as_str(),
            e["stop_id"].as_str(),
            e["category"].as_str()
        ),
        (
            Some("stop"),
            Some("Kiel Hauptbahnhof"),
            Some("de:01002:49076"),
            Some("verkehr")
        )
    );
    assert_eq!(e["city"], "Kiel");
    // Haltestellen stehen nach Trefferqualität, nicht am Ende: "Holstenstraße" -> Straße und Haltestelle vor der Apotheke
    let (_, v) = get(&app, &format!("/autocomplete?query={}&{KIEL_HBF}", q("Holstenstraße"))).await;
    let t = typen(&v);
    let apotheke = v
        .as_array()
        .unwrap()
        .iter()
        .position(|e| e["name"] == "Holstenstraße Apotheke")
        .unwrap();
    assert!(
        t[..apotheke].contains(&"stop".to_string()) && t[..apotheke].contains(&"street".to_string()),
        "{t:?}"
    );
}

#[tokio::test]
async fn autocomplete_adresse_mit_hausnummer_und_strasse_dahinter() {
    let app = testapp_kiel();
    let (_, v) = get(
        &app,
        &format!("/autocomplete?query={}&{KIEL_HBF}", q("Holstenstraße 10")),
    )
    .await;
    let e = &v[0];
    assert_eq!(
        (e["type"].as_str(), e["house_number"].as_str(), e["city"].as_str()),
        (Some("address"), Some("10"), Some("Kiel"))
    );
    assert_eq!(e["name"], "Holstenstraße");
    assert!(e["latitude"].is_number() && e["longitude"].is_number());
    assert!(typen(&v).contains(&"street".to_string()));
    let strasse = v.as_array().unwrap().iter().find(|x| x["type"] == "street").unwrap();
    assert!(strasse["street_id"].is_number());
}

#[tokio::test]
async fn autocomplete_arten_waehlen_und_falsche_art_ist_422() {
    let app = testapp_kiel();
    let (_, v) = get(&app, "/autocomplete?query=Holstenstra%C3%9Fe&types=street").await;
    assert!(typen(&v).iter().all(|t| t == "street"), "{v}");
    let (_, v) = get(&app, "/autocomplete?query=Holstenstra%C3%9Fe&types=stop,poi").await;
    assert!(
        typen(&v).iter().all(|t| t == "stop" || t == "poi") && !v.as_array().unwrap().is_empty(),
        "{v}"
    );
    assert_eq!(
        get(&app, "/autocomplete?query=a&types=banane").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn altfelder_der_strassen_bleiben_und_type_ist_gefuellt() {
    let app = testapp();
    let (_, v) = get(&app, "/autocomplete?query=haupt").await;
    let e = &v[0];
    assert_eq!(e["type"], "street");
    for feld in [
        "street_id",
        "name",
        "city",
        "postal_code",
        "latitude",
        "longitude",
        "match_score",
    ] {
        assert!(e.get(feld).is_some(), "{feld}");
    }
}

#[tokio::test]
async fn photon_properties_mit_type_category_brand_stop_id() {
    let app = testapp_kiel();
    let (_, v) = get(&app, "/photon/api/?q=Penny&lat=54.3155&lon=10.1307&limit=3").await;
    let p = &v["features"][0]["properties"];
    assert_eq!(
        (
            p["type"].as_str(),
            p["name"].as_str(),
            p["category"].as_str(),
            p["brand"].as_str()
        ),
        (Some("poi"), Some("Penny"), Some("einkaufen"), Some("Penny"))
    );
    assert_eq!(
        (p["street"].as_str(), p["housenumber"].as_str(), p["city"].as_str()),
        (Some("Holstenstraße"), Some("15"), Some("Kiel"))
    );
    assert_eq!(v["features"].as_array().unwrap().len(), 3, "limit gilt");
    let (_, v) = get(
        &app,
        &format!("/photon/api/?q={}&lat=54.3155&lon=10.1307", q("Kiel Hbf")),
    )
    .await;
    let f = &v["features"][0];
    assert_eq!(
        (f["properties"]["type"].as_str(), f["properties"]["stop_id"].as_str()),
        (Some("stop"), Some("de:01002:49076"))
    );
    assert!(
        (f["geometry"]["coordinates"][0].as_f64().unwrap() - 10.130686).abs() < 1e-5,
        "Länge zuerst"
    );
    let (_, v) = get(&app, "/photon/api/?q=Holstenstra%C3%9Fe+10&lat=54.0735&lon=9.98").await;
    let p = &v["features"][0]["properties"];
    assert_eq!(
        (p["type"].as_str(), p["housenumber"].as_str(), p["city"].as_str()),
        (Some("address"), Some("10"), Some("Neumünster"))
    );
}

#[tokio::test]
async fn nominatim_zeigt_auch_orte_von_interesse() {
    let app = testapp_kiel();
    let (_, v) = get(&app, "/nominatim/search?q=Sophienhof&format=json").await;
    let e = &v[0];
    assert!(e["display_name"].as_str().unwrap().starts_with("Sophienhof"), "{e}");
    assert!(e["lat"].is_string());
}

#[tokio::test]
async fn teststadt_ohne_ziele_antwortet_wie_vorher() {
    let app = testapp();
    let (_, v) = get(&app, "/autocomplete?query=Penny").await;
    assert_eq!(v, serde_json::json!([]));
    let (_, v) = get(&app, "/photon/api/?q=Penny").await;
    assert_eq!(v["features"], serde_json::json!([]));
}
