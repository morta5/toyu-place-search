//! Startseite im Browser und die eingebettete JavaScript-Bibliothek.

mod gemeinsam;

use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use tower::ServiceExt;

async fn hole(app: &gemeinsam::Testapp, pfad: &str, accept: &str) -> (u16, String, String, String) {
    let r = app
        .router
        .clone()
        .oneshot(Request::get(pfad).header("accept", accept).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let kopf = |n: &str| {
        r.headers()
            .get(n)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    };
    let (status, typ, cors) = (
        r.status().as_u16(),
        kopf("content-type"),
        kopf("access-control-allow-origin"),
    );
    let text = String::from_utf8_lossy(&r.into_body().collect().await.unwrap().to_bytes()).into_owned();
    (status, typ, cors, text)
}

#[tokio::test]
async fn startseite_und_bibliothek_ohne_schluessel() {
    let app = gemeinsam::testapp_mit(geo_auth::Auth::aus());
    let (s, typ, _, text) = hole(&app, "/", "text/html,*/*").await;
    assert_eq!(s, 200);
    assert!(typ.starts_with("text/html"), "{typ}");
    assert!(text.contains("<geo-address-search") && text.contains("Impressum"));
    // Programme bekommen weiter JSON
    assert!(hole(&app, "/", "application/json")
        .await
        .1
        .starts_with("application/json"));
    for (datei, typ) in [
        ("index.js", "text/javascript"),
        ("element.js", "text/javascript"),
        ("client.js", "text/javascript"),
        ("seite.js", "text/javascript"),
        ("seite.css", "text/css"),
        ("logo.png", "image/png"),
        ("logo-dunkel.png", "image/png"),
        ("favicon.png", "image/png"),
        ("favicon-dunkel.png", "image/png"),
        ("icons.js", "text/javascript"),
        ("leaflet.js", "text/javascript"),
        ("leaflet.css", "text/css"),
    ] {
        let (s, t, cors, _) = hole(&app, &format!("/web/{datei}"), "*/*").await;
        assert_eq!((s, cors.as_str()), (200, "*"), "{datei}");
        assert!(t.starts_with(typ), "{datei}: {t}");
    }
    assert_eq!(hole(&app, "/web/nichts", "*/*").await.0, 404);
    // wie die alte Startseite: beide Sprachen, Adresssuche, Prüfung, Reverse Geocoding und die Bitte um einen Stern
    for pfad in ["/", "/en"] {
        let (s, _, _, text) = hole(&app, pfad, "text/html").await;
        assert_eq!(s, 200, "{pfad}");
        for teil in [
            "<geo-address-search",
            "id=\"pruefen\"",
            "id=\"rueck\"",
            "github.com/morta5/toyu-place-search",
            "logo-dunkel.png",
        ] {
            assert!(text.contains(teil), "{pfad}: {teil}");
        }
    }
}

/// Die eingebetteten Dateien sind der Bau der Bibliothek (`cd js && npm run build`, dann kopieren).
#[test]
fn eingebettete_bibliothek_ist_aktuell() {
    let wurzel = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for datei in ["index.js", "element.js", "client.js", "icons.js"] {
        let bau = wurzel.join("../../js/dist").join(datei);
        if let Ok(neu) = std::fs::read_to_string(bau) {
            let alt = std::fs::read_to_string(wurzel.join("web").join(datei)).unwrap();
            assert_eq!(alt, neu, "web/{datei} veraltet");
        }
    }
}
