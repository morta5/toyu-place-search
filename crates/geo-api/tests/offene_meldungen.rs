//! `GEO_MELDEN_OFFEN`: Meldungen und Bestätigungen ohne Schlüssel, wie beim abgelösten Routingdienst (die Fahrer-App schickt keinen).

mod gemeinsam;

use axum::http::StatusCode;
use gemeinsam::{anfrage, testapp_mit, testapp_offen, Testapp};

fn mit_anmeldung() -> Testapp {
    let auth = geo_auth::Auth::neu(
        geo_auth::Modus::Erzwingen,
        Default::default(),
        "pfefferpfefferpfeffer".into(),
        vec![],
        120,
    )
    .unwrap();
    testapp_mit(auth)
}

fn testapp_offene_meldungen() -> Testapp {
    let auth = geo_auth::Auth::neu(
        geo_auth::Modus::Erzwingen,
        Default::default(),
        "pfefferpfefferpfeffer".into(),
        vec![],
        120,
    )
    .unwrap();
    testapp_offen(auth)
}

const MELDUNG: &str = r#"{"latitude":54.3233,"longitude":10.1228,"type":"sperrung"}"#;
const BESTAETIGEN: &str = r#"{"stillExists":true}"#;

#[tokio::test]
async fn ohne_schalter_braucht_das_melden_einen_schluessel() {
    let app = mit_anmeldung();
    let (s, _, _) = anfrage(&app, "POST", "/traffic/incidents/report", None, Some(MELDUNG)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn mit_schalter_geht_melden_und_bestaetigen_ohne_schluessel() {
    let app = testapp_offene_meldungen();
    let (s, _, _) = anfrage(&app, "POST", "/traffic/incidents/report", None, Some(MELDUNG)).await;
    assert_ne!(s, StatusCode::UNAUTHORIZED);
    let (s, _, _) = anfrage(&app, "POST", "/traffic/incidents/abc/verify", None, Some(BESTAETIGEN)).await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn offenes_melden_oeffnet_nichts_anderes_und_ist_begrenzt() {
    let app = testapp_offene_meldungen();
    let (s, _, _) = anfrage(&app, "POST", "/admin/reload", None, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let mut letzte = StatusCode::OK;
    for _ in 0..40 {
        letzte = anfrage(&app, "POST", "/traffic/incidents/abc/verify", None, Some(BESTAETIGEN))
            .await
            .0;
    }
    assert_eq!(letzte, StatusCode::TOO_MANY_REQUESTS);
}
