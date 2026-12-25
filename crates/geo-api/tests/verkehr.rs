//! K10 (Verkehrsmeldungen und Verkehrslage) und K12 (medizinische Einrichtungen) gegen die Teststadt.

mod gemeinsam;
use axum::http::StatusCode;
use gemeinsam::*;
use geo_auth::{neuer_schluessel, Auth, Modus};
use serde_json::Value;
use std::collections::HashMap;

const MELDUNG: &str = r#"{"latitude":54.3201,"longitude":10.1350,"type":"accident","bearing":90}"#;

async fn melde(app: &Testapp, schluessel: Option<&str>, body: &str) -> (StatusCode, Value) {
    let (s, _, v) = anfrage(app, "POST", "/traffic/incidents/report", schluessel, Some(body)).await;
    (s, v)
}

#[tokio::test]
async fn k10_melden_liefert_die_meldung_und_bestaetigt_beim_zweiten_mal() {
    let app = testapp();
    let (s, m) = melde(&app, None, MELDUNG).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(m["id"].as_str().unwrap().len(), 36);
    assert_eq!(
        (m["edgeId"].clone(), m["type"].clone(), m["bearing"].clone()),
        (500.into(), "accident".into(), 90.0.into())
    );
    assert_eq!(
        (m["acknowledgements"].clone(), m["dismissals"].clone()),
        (1.into(), 0.into())
    );
    for feld in ["latitude", "longitude", "reportedAt", "lastAcknowledgedAt"] {
        assert!(m.get(feld).is_some(), "{feld}");
    }
    let (_, m2) = melde(&app, None, MELDUNG).await;
    assert_eq!(
        (m2["id"].clone(), m2["acknowledgements"].clone()),
        (m["id"].clone(), 2.into())
    );
}

#[tokio::test]
async fn k10_peilung_einer_einbahnstrasse_wird_ergaenzt_wenn_sie_fehlt() {
    let app = testapp();
    let (_, m) = melde(
        &app,
        None,
        r#"{"latitude":54.3300,"longitude":10.1450,"type":"hazard"}"#,
    )
    .await;
    assert!(
        (m["bearing"].as_f64().unwrap() - 90.0).abs() < 1.0,
        "Einbahn nach Osten: {m}"
    );
    let (_, m) = melde(
        &app,
        None,
        r#"{"latitude":54.3201,"longitude":10.1450,"type":"hazard2"}"#,
    )
    .await;
    assert_eq!(m["bearing"], -1.0, "ohne Einbahn und ohne Angabe: unbekannt");
}

#[tokio::test]
async fn k10_peilung_bei_oneway_minus_eins_ist_die_gegenrichtung() {
    let app = testapp();
    let (_, m) = melde(
        &app,
        None,
        r#"{"latitude":54.3150,"longitude":10.1500,"type":"hazard"}"#,
    )
    .await;
    assert!(
        (m["bearing"].as_f64().unwrap() - 270.0).abs() < 1.0,
        "oneway=-1 erlaubt nur nach Westen: {m}"
    );
}

#[tokio::test]
async fn k10_nicht_zuordenbar_und_eingabepruefung() {
    let app = testapp();
    let (s, v) = melde(
        &app,
        None,
        r#"{"latitude":54.3260,"longitude":10.12,"type":"accident"}"#,
    )
    .await;
    assert_eq!(
        (s, v["message"].as_str()),
        (
            StatusCode::BAD_REQUEST,
            Some("Could not snap coordinates to road network")
        )
    );
    for body in [
        r#"{"latitude":48.85,"longitude":2.35,"type":"accident"}"#,
        r#"{"latitude":54.32,"longitude":10.13}"#,
        r#"{"latitude":54.32,"longitude":10.13,"type":""}"#,
        r#"{"latitude":54.32,"longitude":10.13,"type":"<script>alert(1)</script>"}"#,
        &format!(r#"{{"latitude":54.32,"longitude":10.13,"type":"{}"}}"#, "a".repeat(40)),
        r#"{"latitude":54.32,"longitude":10.13,"type":"x","bearing":400}"#,
        r#"{"latitude":"abc","longitude":10.13,"type":"x"}"#,
        "kein json",
    ] {
        let (s, v) = melde(&app, None, body).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(v["detail"].is_array());
    }
}

#[tokio::test]
async fn k10_liste_geojson_filter_und_berichte() {
    let app = testapp();
    melde(&app, None, MELDUNG).await;
    let (s, v) = get(&app, "/traffic/incidents").await;
    assert_eq!((s, v["type"].as_str()), (StatusCode::OK, Some("FeatureCollection")));
    let f = &v["features"][0];
    assert_eq!(f["geometry"]["type"], "Point");
    assert!(
        (f["geometry"]["coordinates"][0].as_f64().unwrap() - 10.135).abs() < 1e-6,
        "Länge zuerst"
    );
    let p = &f["properties"];
    assert_eq!(
        (p["edge_id"].clone(), p["type"].clone(), p["severity"].clone()),
        (500.into(), "accident".into(), "incident".into())
    );
    for feld in [
        "id",
        "reported_at",
        "last_acknowledged_at",
        "acknowledgements",
        "dismissals",
        "bearing",
    ] {
        assert!(p.get(feld).is_some(), "{feld}");
    }
    // Umkreis: nah dran (100 m) ja, weit weg (50 km) nein, Standard 10 km
    assert_eq!(
        get(&app, "/traffic/incidents?lat=54.3201&lon=10.136&radius=100")
            .await
            .1["features"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        get(&app, "/traffic/incidents?lat=54.9&lon=10.136&radius=100").await.1["features"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        get(&app, "/traffic/incidents?lat=54.3201&lon=10.136").await.1["features"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        get(&app, "/traffic/incidents?lat=abc").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (s, r) = get(&app, "/traffic/incidents/reports").await;
    assert_eq!((s, r.as_array().unwrap().len()), (StatusCode::OK, 1));
}

#[tokio::test]
async fn k10_verifizieren_dreimal_ablehnen_entfernt_unbekannte_kennung_ist_200() {
    let app = testapp();
    let (_, m) = melde(&app, None, MELDUNG).await;
    let id = m["id"].as_str().unwrap();
    let pfad = format!("/traffic/incidents/{id}/verify");
    let (s, _, _) = anfrage(&app, "POST", &pfad, None, Some(r#"{"stillExists":true}"#)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        get(&app, "/traffic/incidents/reports").await.1[0]["acknowledgements"],
        2
    );
    for _ in 0..3 {
        anfrage(&app, "POST", &pfad, None, Some(r#"{"stillExists":false}"#)).await;
    }
    assert_eq!(
        get(&app, "/traffic/incidents/reports")
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        anfrage(
            &app,
            "POST",
            "/traffic/incidents/gibt-es-nicht/verify",
            None,
            Some(r#"{"stillExists":false}"#)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        anfrage(&app, "POST", &pfad, None, Some(r#"{"stillExists":"ja"}"#))
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        anfrage(
            &app,
            "POST",
            &format!("/traffic/incidents/{}/verify", "x".repeat(200)),
            None,
            Some(r#"{"stillExists":true}"#)
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

fn mandanten_auth() -> (Auth, String, String, String) {
    let schluessel =
        |id: &str, mandant: &str, rechte: &[&str], z: &str| neuer_schluessel(id, mandant, rechte, z, PEPPER);
    let (a, ea) = schluessel("a", "mandant-a", &["traffic:read", "traffic:write"], "aaaaaaaaaaaaaaaa");
    let (b, eb) = schluessel("b", "mandant-b", &["traffic:read", "traffic:write"], "bbbbbbbbbbbbbbbb");
    let (r, er) = schluessel("nurlesen", "mandant-a", &["traffic:read"], "cccccccccccccccc");
    (
        Auth::neu(Modus::Erzwingen, HashMap::new(), PEPPER.into(), vec![ea, eb, er], 5).unwrap(),
        a,
        b,
        r,
    )
}

async fn liste(app: &Testapp, schluessel: Option<&str>) -> usize {
    anfrage(app, "GET", "/traffic/incidents/reports", schluessel, None)
        .await
        .2
        .as_array()
        .unwrap()
        .len()
}

async fn features(app: &Testapp, schluessel: Option<&str>) -> usize {
    anfrage(app, "GET", "/traffic/incidents", schluessel, None).await.2["features"]
        .as_array()
        .unwrap()
        .len()
}

/// Meldungen sind global (Nutzerkorrektur 03.12.2026): jeder liest alle, auch ohne Schlüssel; der Schlüssel entscheidet nur
/// über das Recht zu schreiben, nicht über die Sicht.
#[tokio::test]
async fn k10_meldungen_sind_global_lesen_ohne_schluessel_schreiben_mit_schluessel() {
    let (auth, a, b, nur_lesen) = mandanten_auth();
    let app = testapp_mit(auth);
    let (s, m) = melde(&app, Some(&a), MELDUNG).await;
    assert_eq!(s, StatusCode::OK);
    // eine einzelne Meldung ist sofort für alle sichtbar: anderer Schlüssel, Leser, kein Schlüssel, ungültiger Schlüssel
    for k in [
        Some(a.as_str()),
        Some(b.as_str()),
        Some(nur_lesen.as_str()),
        None,
        Some("geo_falsch_falsch"),
    ] {
        assert_eq!((liste(&app, k).await, features(&app, k).await), (1, 1), "{k:?}");
    }
    // der Bericht nennt keinen Melder
    let text = anfrage(&app, "GET", "/traffic/incidents/reports", None, None)
        .await
        .2
        .to_string();
    assert!(
        !text.contains("mandant") && !text.contains("tenant") && !text.contains("mandant-a"),
        "{text}"
    );
    // dieselbe Meldung von einem anderen Schlüssel ist eine Bestätigung derselben Meldung
    let (_, m2) = melde(&app, Some(&b), MELDUNG).await;
    assert_eq!(
        (m2["id"].clone(), m2["acknowledgements"].clone()),
        (m["id"].clone(), 2.into())
    );
    // der Mandant aus dem Körper wirkt nicht und trennt nichts
    assert_eq!(
        melde(
            &app,
            Some(&b),
            r#"{"latitude":54.3201,"longitude":10.1450,"type":"hazard","tenant":"x"}"#
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(liste(&app, None).await, 2);
    // Bestätigen/Ablehnen gilt für alle sichtbaren Meldungen, drei Ablehnungen (gleich von wem) entfernen sie
    let pfad = format!("/traffic/incidents/{}/verify", m["id"].as_str().unwrap());
    for k in [&a, &b, &a] {
        assert_eq!(
            anfrage(&app, "POST", &pfad, Some(k), Some(r#"{"stillExists":false}"#))
                .await
                .0,
            StatusCode::OK
        );
    }
    assert_eq!(liste(&app, None).await, 1, "drei Ablehnungen entfernen die Meldung");
    // schreiben nur mit Schlüssel und Recht
    assert_eq!(
        anfrage(&app, "POST", &pfad, None, Some(r#"{"stillExists":true}"#))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(melde(&app, None, MELDUNG).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(melde(&app, Some(&nur_lesen), MELDUNG).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn k10_stau_ist_ohne_schluessel_sichtbar_und_schreiben_braucht_das_recht() {
    let (auth, a, _, nur_lesen) = mandanten_auth();
    let app = testapp_mit(auth);
    assert_eq!(
        melde(&app, Some(&nur_lesen), MELDUNG).await.0,
        StatusCode::FORBIDDEN,
        "traffic:read genügt nicht zum Melden"
    );
    assert_eq!(melde(&app, None, MELDUNG).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(melde(&app, Some(&a), MELDUNG).await.0, StatusCode::OK);
}

// ---------- K12 entfällt bewusst ----------

#[tokio::test]
async fn k12_medical_facilities_entfaellt_der_pfad_existiert_nicht_mehr() {
    let app = testapp();
    for (methode, pfad) in [
        ("GET", "/medical-facilities"),
        ("GET", "/medical-facilities?point=54.32,10.12"),
        ("POST", "/medical-facilities"),
    ] {
        let (s, _, _) = anfrage(&app, methode, pfad, None, None).await;
        assert!(
            s == StatusCode::NOT_FOUND || s == StatusCode::UNAUTHORIZED,
            "{methode} {pfad}: {s}"
        );
    }
    assert_eq!(
        get(&app, "/medical-facilities?point=54.32,10.12").await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn zustand_ueberlebt_den_neustart_ueber_eine_datei() {
    let app = testapp();
    melde(&app, None, MELDUNG).await;
    let dir = tempfile::tempdir().unwrap();
    let datei = dir.path().join("verkehr.json");
    // eigener Zustand, weil die Testapp ihren AppState nicht herausgibt
    let idx_dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(idx_dir.path()).unwrap();
    let neu = || {
        geo_api::AppState::neu(
            geo_index::Index::open(&idx_dir.path().join("index")).unwrap(),
            Auth::aus(),
            None,
            vec![],
        )
    };
    let a = neu();
    a.verkehr()
        .melden(500, "Hauptstraße", 54.32, 10.135, "accident", 90.0, geo_api::jetzt_ms());
    a.zustand_speichern(&datei).unwrap();
    let b = neu();
    assert_eq!(b.zustand_laden(&datei).0, 1);
    assert_eq!(b.verkehr().meldungen(geo_api::jetzt_ms()).len(), 1);
    assert_eq!(neu().zustand_laden(&dir.path().join("fehlt.json")), (0, 0));
    std::fs::write(&datei, "{kaputt").unwrap();
    assert_eq!(neu().zustand_laden(&datei), (0, 0));
}

/// Die Karten nennen nur, was die Quelle schickt: jeder Eintrag der Verkehrslage braucht seinen Nennungstext.
#[tokio::test]
async fn jeder_eintrag_der_verkehrslage_nennt_seine_herkunft() {
    let app = testapp();
    let (s, _) = melde(&app, None, MELDUNG).await;
    assert_eq!(s, StatusCode::OK);
    let (_, v) = get(&app, "/traffic/incidents").await;
    let eintraege = v["features"].as_array().unwrap();
    assert!(!eintraege.is_empty());
    for e in eintraege {
        assert!(!e["properties"]["attribution"].as_str().unwrap_or("").is_empty(), "{e}");
    }
}
