//! Kompatibilitätstests K1-K15 (docs/01, Abschnitt 1.5) gegen den Teststadt-Index.
//! K1-K6 sind Pflicht dieses Meilensteins (M3); K7-K15 gehören zu M4/M5 und sind mit Grund `ignore` markiert
//! (sie laufen mit `cargo test -- --ignored` und sind dort absichtlich rot, bis der Meilenstein umgesetzt ist).

mod gemeinsam;
use axum::http::StatusCode;
use gemeinsam::*;

fn namen(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect()
}

// ---------- K1 /autocomplete ----------

#[tokio::test]
async fn k1_praefix_liefert_felder_der_altlosung() {
    let app = testapp();
    let (s, v) = get(&app, "/autocomplete?query=haupt").await;
    assert_eq!(s, StatusCode::OK);
    let liste = v.as_array().unwrap();
    assert_eq!(liste.len(), 2, "Hauptstraße in Teststadt und in Nachbarort");
    let e = &liste[0];
    for feld in [
        "street_id",
        "name",
        "city",
        "postal_code",
        "latitude",
        "longitude",
        "match_score",
    ] {
        assert!(e.get(feld).is_some(), "Feld {feld} fehlt: {e}");
    }
    assert_eq!(e["name"], "Hauptstraße");
    assert!(
        e.get("distance_km").map_or(true, |d| d.is_null()),
        "ohne Standort kein Abstand"
    );
}

#[tokio::test]
async fn k1_stadtfilter_und_stadt_im_text() {
    let app = testapp();
    let (_, v) = get(&app, "/autocomplete?query=hauptstra&city=Nachbarort").await;
    assert_eq!(v.as_array().unwrap().len(), 1);
    assert_eq!(v[0]["city"], "Nachbarort");
    let (_, v) = get(&app, &format!("/autocomplete?query={}", q("Hauptstraße Nachbarort"))).await;
    assert_eq!(v.as_array().unwrap().len(), 1);
    assert_eq!(v[0]["city"], "Nachbarort");
}

#[tokio::test]
async fn k1_vollanschrift_mit_komma_plz_und_ort_findet_die_strasse() {
    let app = gemeinsam::testapp_gold();
    for eingabe in [
        "An den Gärten, 29999 Musterwalde",
        "An den Gärten 29999 Musterwalde",
        "An den Gaerten, Musterwalde",
    ] {
        let (_, v) = get(&app, &format!("/autocomplete?query={}", q(eingabe))).await;
        assert_eq!(
            namen(&v).first().map(String::as_str),
            Some("An den Gärten"),
            "Eingabe {eingabe}: {v}"
        );
        assert_eq!(v[0]["city"], "Musterwalde", "Eingabe {eingabe}");
    }
}

#[tokio::test]
async fn k1_standort_sortiert_nach_naehe_und_gibt_abstand() {
    let app = testapp();
    let (_, v) = get(&app, "/autocomplete?query=haupt&latitude=54.36&longitude=10.12").await;
    assert_eq!(v[0]["city"], "Nachbarort");
    assert!(v[0]["distance_km"].as_f64().unwrap() < 2.0);
    let (_, v) = get(&app, "/autocomplete?query=haupt&latitude=54.32&longitude=10.12").await;
    assert_eq!(v[0]["city"], "Teststadt");
}

#[tokio::test]
async fn k1_tippfehler_und_phonetik() {
    let app = testapp();
    for eingabe in ["banhofstrasse", "bahnhofstrase", "bahnhof strasse", "Bahnhofstr."] {
        let (_, v) = get(&app, &format!("/autocomplete?query={}", q(eingabe))).await;
        assert_eq!(namen(&v), vec!["Bahnhofstraße"], "Eingabe {eingabe}");
    }
}

#[tokio::test]
async fn k1_unbekannt_ist_leere_liste_200_und_limit_gilt() {
    let app = testapp();
    let (s, v) = get(&app, "/autocomplete?query=qqqqqqqq").await;
    assert_eq!((s, v), (StatusCode::OK, serde_json::json!([])));
    let (_, v) = get(&app, "/autocomplete?query=s&limit=2").await;
    assert!(v.as_array().unwrap().len() <= 2);
}

#[tokio::test]
async fn k1_parameterfehler_sind_422_mit_detail() {
    let app = testapp();
    for uri in [
        "/autocomplete",
        "/autocomplete?query=",
        "/autocomplete?query=a&limit=0",
        "/autocomplete?query=a&limit=101",
        "/autocomplete?query=a&latitude=abc",
    ] {
        let (s, v) = get(&app, uri).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
        assert!(v["detail"].is_array(), "{uri}: {v}");
    }
}

// ---------- K2 /validate ----------

#[tokio::test]
async fn k2_exakter_treffer() {
    let app = testapp();
    let (s, v) = get(
        &app,
        &format!(
            "/validate?street_name={}&house_number=1&city=Teststadt",
            q("Hauptstraße")
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["exists"], true);
    assert_eq!(
        (
            v["street_name"].as_str(),
            v["house_number"].as_str(),
            v["city"].as_str()
        ),
        (Some("Hauptstraße"), Some("1"), Some("Teststadt"))
    );
    assert_eq!(v["postal_code"], "24100");
    assert!(
        (v["latitude"].as_f64().unwrap() - 54.32014).abs() < 1e-4,
        "amtliche Koordinate gewinnt: {v}"
    );
    assert_eq!(v["match_type"], "exact");
    assert!(v["address_id"].is_number());
}

#[tokio::test]
async fn k2_hausnummer_gross_klein_und_leerzeichen_egal() {
    let app = testapp();
    for hn in ["11a", "11A", "11+a", "11%20A"] {
        let (_, v) = get(
            &app,
            &format!("/validate?street_name=Hauptstra%C3%9Fe&house_number={hn}&city=Teststadt"),
        )
        .await;
        assert_eq!(v["exists"], true, "{hn}");
        assert_eq!(v["house_number"], "11 A", "Anzeige der amtlichen Quelle");
    }
}

#[tokio::test]
async fn k2_weicher_treffer_naechste_hausnummer() {
    let app = testapp();
    let (_, v) = get(
        &app,
        &format!(
            "/validate?street_name={}&house_number=8&city=Teststadt",
            q("Hauptstraße")
        ),
    )
    .await;
    assert_eq!(v["exists"], true);
    // die eingegebene Nummer mit der Lage der nächsten bekannten (Nutzerentscheidung 24.12.2026)
    assert_eq!(v["house_number"], "8");
    assert_eq!(v["match_type"], "nearest_house_number");
    assert_eq!(v["approximate"], true);
    assert!(v["latitude"].is_f64() && v["address_id"].is_null(), "{v}");
    let (_, a) = get(
        &app,
        &format!("/autocomplete?query={}&types=address", q("Hauptstraße 8, Teststadt")),
    )
    .await;
    assert_eq!(
        (a[0]["house_number"].as_str(), a[0]["approximate"].as_bool()),
        (Some("8"), Some(true)),
        "{a}"
    );
}

#[tokio::test]
async fn k2_null_heisst_strasse_ohne_hausnummer() {
    let app = testapp();
    let (_, v) = get(
        &app,
        &format!(
            "/validate?street_name={}&house_number=0&city=Teststadt",
            q("Straße ohne Hausnummern")
        ),
    )
    .await;
    assert_eq!(
        (v["exists"].clone(), v["house_number"].clone()),
        (true.into(), "0".into())
    );
    // Straße ohne Hausnummern, andere Nummer verlangt: die Nummer mit der Lage der Straße, als ungefähr markiert
    let (_, v) = get(
        &app,
        &format!(
            "/validate?street_name={}&house_number=5&city=Teststadt",
            q("Straße ohne Hausnummern")
        ),
    )
    .await;
    assert_eq!(
        (v["exists"].clone(), v["house_number"].clone()),
        (true.into(), "5".into())
    );
    assert_eq!(v["approximate"], true);
}

#[tokio::test]
async fn k2_unbekannt_ist_exists_false_mit_200() {
    let app = testapp();
    let (s, v) = get(&app, "/validate?street_name=Gibtesnicht&house_number=1&city=Teststadt").await;
    assert_eq!((s, v["exists"].clone()), (StatusCode::OK, false.into()));
}

#[tokio::test]
async fn k2_ohne_stadt_entscheidet_der_standort_sonst_der_erste() {
    let app = testapp();
    let (_, v) = get(
        &app,
        "/validate?street_name=Hauptstra%C3%9Fe&house_number=9&latitude=54.36&longitude=10.12",
    )
    .await;
    assert_eq!(v["city"], "Nachbarort");
    let (_, v) = get(&app, "/validate?street_name=Hauptstra%C3%9Fe&house_number=1").await;
    assert_eq!(v["city"], "Teststadt");
}

#[tokio::test]
async fn k2_stadtvarianten_und_tippfehler_in_der_strasse() {
    let app = testapp();
    let (_, v) = get(&app, "/validate?street_name=Hauptstrase&house_number=1&city=Test-stadt").await;
    assert_eq!(v["exists"], true, "{v}");
    assert_eq!(v["street_name"], "Hauptstraße");
}

#[tokio::test]
async fn k2_pflichtparameter_422() {
    let app = testapp();
    for uri in ["/validate", "/validate?street_name=A", "/validate?house_number=1"] {
        assert_eq!(get(&app, uri).await.0, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
    }
}

// ---------- K3 /validate_voice ----------

#[tokio::test]
async fn k3_sprachfehler_findet_aehnlich_klingende_strasse() {
    let app = testapp();
    let (s, v) = get(
        &app,
        &format!(
            "/validate_voice?street_name={}&house_number=12&latitude=54.335&longitude=10.12",
            q("Buschlederstraße")
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["exists"], true, "{v}");
    assert_eq!(v["street_name"], "Boostedter Straße");
    assert_eq!(v["match_type"], "phonetic_voice");
    assert!(v["confidence"].as_f64().unwrap() >= 0.65);
}

#[tokio::test]
async fn k3_unter_der_schwelle_oder_zu_weit_weg_ist_false() {
    let app = testapp();
    let (_, v) = get(
        &app,
        &format!(
            "/validate_voice?street_name={}&house_number=1&latitude=54.335&longitude=10.12",
            q("Zzzzzzzzweg")
        ),
    )
    .await;
    assert_eq!(v["exists"], false);
    // Standort 100 km entfernt: kein Treffer (50-km-Umkreis, kein bundesweiter Rückfall)
    let (_, v) = get(
        &app,
        &format!(
            "/validate_voice?street_name={}&house_number=12&latitude=53.55&longitude=9.99",
            q("Buschlederstraße")
        ),
    )
    .await;
    assert_eq!(v["exists"], false);
}

// ---------- K4 /reverse ----------

#[tokio::test]
async fn k4_reverse_mit_hausnummer_bis_200_m() {
    let app = testapp();
    let (s, v) = get(&app, "/reverse?latitude=54.32012&longitude=10.11005").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        (v["exists"].clone(), v["street_name"].clone(), v["house_number"].clone()),
        (true.into(), "Hauptstraße".into(), "1".into())
    );
    assert_eq!(v["city"], "Teststadt");
}

#[tokio::test]
async fn k4_lat_lon_kurzform_wird_akzeptiert() {
    let app = testapp();
    let (_, v) = get(&app, "/reverse?lat=54.32012&lon=10.11005").await;
    assert_eq!(v["house_number"], "1");
}

#[tokio::test]
async fn k4_ohne_nahe_hausnummer_nur_strasse_mit_fusspunkt() {
    let app = testapp();
    // Bahnhofstraße bei 54.325: nächste Hausnummer (12 bei 54.32) ist weit über 200 m entfernt? -> 556 m
    let (_, v) = get(&app, "/reverse?latitude=54.3250&longitude=10.1400").await;
    assert_eq!(v["exists"], true, "{v}");
    assert_eq!(v["street_name"], "Bahnhofstraße");
    assert!(v["house_number"].is_null());
    assert!(
        (v["longitude"].as_f64().unwrap() - 10.14).abs() < 1e-4,
        "Fußpunkt auf der Straße"
    );
}

#[tokio::test]
async fn k4_nichts_in_der_naehe_ist_exists_false_200_und_grenzen_422() {
    let app = testapp();
    let (s, v) = get(&app, "/reverse?latitude=53.0&longitude=9.0").await;
    assert_eq!((s, v["exists"].as_bool()), (StatusCode::OK, Some(false)));
    assert!(v["street_name"].is_null() && v.as_object().unwrap().len() == 11, "{v}");
    assert_eq!(
        get(&app, "/reverse?latitude=95&longitude=10").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(get(&app, "/reverse").await.0, StatusCode::UNPROCESSABLE_ENTITY);
}

// ---------- K5 Photon ----------

#[tokio::test]
async fn k5_photon_adresse_als_geojson() {
    let app = testapp();
    let (s, v) = get(
        &app,
        &format!("/photon/api/?q={}&limit=3", q("Hauptstraße 1, Teststadt")),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["type"], "FeatureCollection");
    let f = &v["features"][0];
    assert_eq!(f["geometry"]["type"], "Point");
    assert!(
        (f["geometry"]["coordinates"][0].as_f64().unwrap() - 10.11005).abs() < 1e-4,
        "Länge zuerst"
    );
    let p = &f["properties"];
    assert_eq!(
        (
            p["street"].as_str(),
            p["housenumber"].as_str(),
            p["city"].as_str(),
            p["postcode"].as_str()
        ),
        (Some("Hauptstraße"), Some("1"), Some("Teststadt"), Some("24100"))
    );
    assert_eq!(
        (p["country"].as_str(), p["countrycode"].as_str()),
        (Some("Deutschland"), Some("DE"))
    );
}

#[tokio::test]
async fn k5_photon_strassensuche_und_ortsparameter() {
    let app = testapp();
    let (_, v) = get(&app, "/photon/api/?q=bahnhof&limit=5&lang=de&lat=54.32&lon=10.14").await;
    assert_eq!(v["features"][0]["properties"]["name"], "Bahnhofstraße");
    assert!(v["features"][0]["properties"]
        .get("housenumber")
        .map_or(true, |h| h.is_null()));
    let (_, v) = get(&app, "/photon/api/?q=gibtesnicht").await;
    assert_eq!(v["features"], serde_json::json!([]));
}

#[tokio::test]
async fn k5_photon_reverse_und_grenzen() {
    let app = testapp();
    let (_, v) = get(&app, "/photon/reverse?lat=54.32012&lon=10.11005").await;
    assert_eq!(v["features"][0]["properties"]["housenumber"], "1");
    let (_, v) = get(&app, "/photon/reverse?lat=50.0&lon=7.0").await;
    assert_eq!(v["features"], serde_json::json!([]));
    assert_eq!(
        get(&app, "/photon/reverse?lat=91&lon=7").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(get(&app, "/photon/api/?q=").await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        get(&app, &format!("/photon/api/?q={}", "a".repeat(257))).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

// ---------- K6 Nominatim ----------

#[tokio::test]
async fn k6_nominatim_zahlen_als_text() {
    let app = testapp();
    let (s, v) = get(
        &app,
        &format!(
            "/nominatim/search?q={}&format=json",
            q("Hauptstraße 1, 24100 Teststadt")
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let e = &v[0];
    assert!(e["lat"].is_string() && e["lon"].is_string(), "Zahlen als Text: {e}");
    assert!(e["lat"].as_str().unwrap().starts_with("54.320"));
    assert!(e["display_name"].as_str().unwrap().contains("Hauptstraße"));
    assert_eq!(v.as_array().unwrap().len(), 1, "Standardlimit 1");
}

#[tokio::test]
async fn k6_nominatim_strasse_ohne_nummer_unbekannt_und_format() {
    let app = testapp();
    let (_, v) = get(&app, "/nominatim/search?q=Bahnhofstra%C3%9Fe&format=jsonv2&limit=5").await;
    assert_eq!(v[0]["lat"].as_str().is_some(), true);
    let (s, v) = get(&app, "/nominatim/search?q=Nirgendwostrasse+99").await;
    assert_eq!((s, v), (StatusCode::OK, serde_json::json!([])));
    assert_eq!(
        get(&app, "/nominatim/search?q=a&format=xml").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(get(&app, "/nominatim/search").await.0, StatusCode::UNPROCESSABLE_ENTITY);
}

// ---------- K7-K9 Routing (M4) ----------

const KISTE: &str = "point=54.32,10.11&point=54.32,10.15";

#[tokio::test]
async fn k7_route_osrm_format_unveraendert_von_valhalla() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (s, _, j) = anfrage(&app, "GET", &format!("/route?{KISTE}&locale=de"), None, None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(j["code"], "Ok");
    assert!(j["routes"][0]["geometry"].is_string() && j["routes"][0]["legs"][0]["steps"].as_array().unwrap().len() > 3);
    assert!(
        j["routes"][0]["legs"][0]["steps"][0]["bannerInstructions"].is_array()
            || j["routes"][0]["legs"][0]["steps"][0].get("maneuver").is_some()
    );
    // Anfrage an Valhalla: Punkte, Kosten, OSRM-Format, Sprache, Abfahrt "jetzt" (Live-Verkehr)
    let k: serde_json::Value = serde_json::from_str(&v.koerper.lock().unwrap()[0]).unwrap();
    assert_eq!(k["costing"], "taxi");
    assert_eq!(k["format"], "osrm");
    assert_eq!(k["language"], "de-DE");
    assert_eq!(k["date_time"]["type"], 0);
    assert_eq!(k["locations"][0]["lat"], 54.32);
    assert_eq!(k["locations"][1]["lon"], 10.15);
    assert_eq!(k["banner_instructions"], true);
}

#[tokio::test]
async fn k8_post_route_hat_laenge_zuerst() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (s, _, j) = anfrage(
        &app,
        "POST",
        "/route",
        None,
        Some(r#"{"points":[[10.11,54.32],[10.15,54.32]],"locale":"de"}"#),
    )
    .await;
    assert_eq!((s, j["code"].as_str()), (StatusCode::OK, Some("Ok")));
    let k: serde_json::Value = serde_json::from_str(&v.koerper.lock().unwrap()[0]).unwrap();
    assert_eq!(
        (k["locations"][0]["lat"].clone(), k["locations"][0]["lon"].clone()),
        (54.32.into(), 10.11.into())
    );
}

#[tokio::test]
async fn k9_graphhopper_format_mit_profil_car() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (s, _, j) = anfrage(
        &app,
        "GET",
        &format!("/route?{KISTE}&profile=car&calc_points=false&locale=en"),
        None,
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let p = &j["paths"][0];
    assert!((p["distance"].as_f64().unwrap() - 5806.541).abs() < 0.01);
    assert_eq!(p["time"].as_i64().unwrap(), 622_874, "Millisekunden");
    assert!(p.get("points").is_none(), "calc_points=false lässt die Punkte weg");
    assert_eq!(p["points_encoded"], true);
    assert!(j.get("code").is_none() && j["info"]["copyrights"].is_array());
}

#[tokio::test]
async fn k9_punkte_unkodiert_als_koordinatenliste_lon_lat() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (_, _, j) = anfrage(
        &app,
        "GET",
        &format!("/route?{KISTE}&profile=car&points_encoded=false"),
        None,
        None,
    )
    .await;
    let p = &j["paths"][0];
    assert_eq!(p["points_encoded"], false);
    assert_eq!(p["points"]["type"], "LineString");
    let c = p["points"]["coordinates"].as_array().unwrap();
    assert!(c.len() > 20);
    let (lon, lat) = (c[0][0].as_f64().unwrap(), c[0][1].as_f64().unwrap());
    assert!(
        (lon - 10.11).abs() < 0.01 && (lat - 54.32).abs() < 0.01,
        "Länge zuerst: {lon} {lat}"
    );
    assert_eq!(p["bbox"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn k9_kodierte_punkte_sind_polyline_praezision_5_und_ergeben_dieselbe_strecke() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (_, _, a) = anfrage(&app, "GET", &format!("/route?{KISTE}&profile=car"), None, None).await;
    let (_, _, b) = anfrage(
        &app,
        "GET",
        &format!("/route?{KISTE}&profile=car&points_encoded=false"),
        None,
        None,
    )
    .await;
    let kodiert = a["paths"][0]["points"].as_str().unwrap();
    let dekodiert = geo_routing::polyline_dekodieren(kodiert, 5);
    let frei = b["paths"][0]["points"]["coordinates"].as_array().unwrap();
    assert_eq!(dekodiert.len(), frei.len());
    for (d, f) in dekodiert.iter().zip(frei) {
        assert!((d.0 - f[1].as_f64().unwrap()).abs() < 2e-5 && (d.1 - f[0].as_f64().unwrap()).abs() < 2e-5);
    }
}

#[tokio::test]
async fn k9_gh_pfad_und_formatparameter_und_anweisungen() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    for uri in [
        format!("/gh/route?{KISTE}"),
        format!("/route?{KISTE}&format=graphhopper"),
        format!("/route?{KISTE}&taxi_car=1&profile=taxi_car&format=gh"),
    ] {
        let (s, _, j) = anfrage(&app, "GET", &uri, None, None).await;
        assert_eq!(s, StatusCode::OK, "{uri}");
        assert!(j["paths"][0]["time"].is_i64(), "{uri}");
    }
    let (_, _, j) = anfrage(
        &app,
        "GET",
        &format!("/route?{KISTE}&profile=car&points_encoded=false"),
        None,
        None,
    )
    .await;
    let ins = j["paths"][0]["instructions"].as_array().unwrap();
    assert!(ins.len() > 3 && ins[0]["text"].is_string() && ins[0]["distance"].is_number() && ins[0]["time"].is_i64());
    assert_eq!(ins.last().unwrap()["sign"], 4, "Ziel");
}

#[tokio::test]
async fn k7_k9_post_im_graphhopper_stil() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (s, _, j) = anfrage(
        &app,
        "POST",
        "/route",
        None,
        Some(r#"{"points":[[10.11,54.32],[10.15,54.32]],"profile":"car","points_encoded":false,"calc_points":true}"#),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(j["paths"][0]["points"]["coordinates"].is_array());
}

#[tokio::test]
async fn route_eingabepruefung() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let viele: String = (0..21).map(|i| format!("point=54.3,10.{i:02}&")).collect();
    for uri in [
        "/route".to_string(),
        "/route?point=54.32,10.11".to_string(),
        format!("/route?{viele}"),
        "/route?point=48.85,2.35&point=54.32,10.11".to_string(),
        "/route?point=abc&point=54.32,10.11".to_string(),
        "/route?point=NaN,10&point=54,10".to_string(),
        format!("/route?{KISTE}&locale=de%00"),
    ] {
        let (s, _, j) = anfrage(&app, "GET", &uri, None, None).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
        assert!(j["detail"].is_array());
    }
    assert!(
        v.koerper.lock().unwrap().is_empty(),
        "ungültige Anfragen erreichen Valhalla nicht"
    );
    let (s, _, j) = anfrage(&app, "GET", &format!("/route?{KISTE}&profile=bike"), None, None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(j["message"].as_str().unwrap().contains("bike"));
    let (s, _, _) = anfrage(&app, "POST", "/route", None, Some("kein json")).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn route_fehlerbilder_keine_route_nicht_erreichbar_nicht_konfiguriert() {
    let v = geo_testkit::valhalla_attrappe();
    let app = testapp_routing(&v.url);
    let (s, _, j) = anfrage(&app, "GET", "/route?point=54.9999,10.1&point=54.32,10.15", None, None).await;
    assert_eq!((s, j["code"].as_str()), (StatusCode::BAD_REQUEST, Some("NoRoute")));
    // Valhalla nicht erreichbar: 503 mit Retry-After, keine Innereien in der Antwort
    let tot = testapp_routing("http://127.0.0.1:1");
    let (s, kopf, j) = anfrage(&tot, "GET", &format!("/route?{KISTE}"), None, None).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    assert!(kopf.contains_key("retry-after") && !j.to_string().contains("127.0.0.1"));
    // ohne Routenmotor: 503
    let ohne = testapp();
    assert_eq!(
        anfrage(&ohne, "GET", &format!("/route?{KISTE}"), None, None).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn ungefaehre_anschrift_steht_vorn_und_hat_keine_kennung() {
    let app = testapp();
    // auch zwischen Straßen und Orten steht die eingegebene Anschrift vorn
    let (_, a) = get(&app, &format!("/autocomplete?query={}", q("Hauptstraße 8, Teststadt"))).await;
    assert_eq!(
        (a[0]["type"].as_str(), a[0]["house_number"].as_str()),
        (Some("address"), Some("8")),
        "{a}"
    );
    assert!(a[0].get("address_id").is_none(), "{a}");
}
