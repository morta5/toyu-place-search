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
    // Programme mit Accept: application/json bekommen weiter JSON; Crawler/Standard (*/*) bekommen HTML
    assert!(hole(&app, "/", "application/json")
        .await
        .1
        .starts_with("application/json"));
    assert!(hole(&app, "/", "*/*").await.1.starts_with("text/html"));
    let ohne_accept = app
        .router
        .clone()
        .oneshot(Request::get("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert!(ohne_accept.headers()["content-type"]
        .to_str()
        .unwrap()
        .starts_with("text/html"));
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

#[tokio::test]
async fn startseite_ist_fuer_suchmaschinen_beschrieben() {
    let app = gemeinsam::testapp_mit(geo_auth::Auth::aus());
    const BASIS: &str = "https://geo-search.toyumobility.de";
    for (pfad, eigene) in [("/", format!("{BASIS}/")), ("/en", format!("{BASIS}/en"))] {
        let (_, _, _, text) = hole(&app, pfad, "text/html").await;
        for teil in [
            format!("<link rel=\"canonical\" href=\"{eigene}\">"),
            format!("<link rel=\"alternate\" hreflang=\"de\" href=\"{BASIS}/\">"),
            format!("<link rel=\"alternate\" hreflang=\"en\" href=\"{BASIS}/en\">"),
            format!("<link rel=\"alternate\" hreflang=\"x-default\" href=\"{BASIS}/en\">"),
            format!("<meta property=\"og:image\" content=\"{BASIS}/web/og.png\">"),
            "<meta name=\"twitter:card\" content=\"summary_large_image\">".into(),
        ] {
            assert!(text.contains(&teil), "{pfad}: {teil}");
        }
        let roh = text.split("<script type=\"application/ld+json\">").nth(1).expect(pfad);
        let daten: serde_json::Value = serde_json::from_str(roh.split("</script>").next().unwrap()).expect(pfad);
        assert_eq!(daten["url"].as_str(), Some(eigene.as_str()));
        let typen: Vec<&str> = daten["@type"]
            .as_array()
            .expect("@type array")
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(typen.contains(&"WebApplication") && typen.contains(&"SoftwareSourceCode"));
    }
    let (s, typ, _, text) = hole(&app, "/robots.txt", "*/*").await;
    assert_eq!(s, 200);
    assert!(
        typ.starts_with("text/plain")
            && text.contains("Allow: /sitemap.xml$")
            && text.contains("Allow: /en$")
            && text.contains("Allow: /de$")
            && text.contains("Allow: /favicon.ico$")
            && text.contains(&format!("Sitemap: {BASIS}/sitemap.xml")),
        "{text}"
    );
    let (s, typ, _, text) = hole(&app, "/sitemap.xml", "*/*").await;
    assert_eq!(s, 200);
    assert!(typ.starts_with("application/xml"), "{typ}");
    assert!(
        text.contains(&format!("<loc>{BASIS}/</loc>"))
            && text.contains(&format!("<loc>{BASIS}/en</loc>"))
            && text.contains("xmlns:xhtml=\"http://www.w3.org/1999/xhtml\"")
            && text.contains(&format!(
                "xhtml:link rel=\"alternate\" hreflang=\"x-default\" href=\"{BASIS}/en\""
            )),
        "{text}"
    );
    assert_eq!(hole(&app, "/web/og.png", "*/*").await.0, 200);
    // HEAD auf statische Dateien, Favicon und Schrägstrich-Weiterleitungen (kein 401)
    for pfad in ["/web/og.png", "/web/seite.css", "/static/address-autocomplete.js"] {
        let r = app
            .router
            .clone()
            .oneshot(Request::head(pfad).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 200, "HEAD {pfad}");
    }
    for (pfad, ziel) in [("/en/", "/en"), ("/de/", "/"), ("/favicon.ico", "/web/favicon.png")] {
        let r = app
            .router
            .clone()
            .oneshot(Request::get(pfad).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 308, "{pfad}");
        assert_eq!(r.headers()["location"], ziel, "{pfad}");
    }
    // Vary: Accept auf / (beide Darstellungen) und nicht von CORS überschrieben
    for accept in ["text/html", "application/json"] {
        let r = app
            .router
            .clone()
            .oneshot(Request::get("/").header("accept", accept).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.headers()["vary"], "Accept", "{accept}");
    }
}

#[tokio::test]
async fn dateien_duerfen_zwischengespeichert_werden_antworten_nicht() {
    let app = gemeinsam::testapp_mit(geo_auth::Auth::aus());
    let cache = |pfad: &'static str, accept: &'static str| {
        let r = app.router.clone();
        async move {
            let a = r
                .oneshot(Request::get(pfad).header("accept", accept).body(Body::empty()).unwrap())
                .await
                .unwrap();
            a.headers()["cache-control"].to_str().unwrap().to_string()
        }
    };
    assert_eq!(
        cache("/static/address-autocomplete.js", "*/*").await,
        "public, max-age=3600"
    );
    assert_eq!(cache("/web/seite.css", "*/*").await, "public, max-age=600");
    assert_eq!(cache("/web/og.png", "*/*").await, "public, max-age=86400");
    assert_eq!(cache("/robots.txt", "*/*").await, "public, max-age=3600");
    assert_eq!(cache("/sitemap.xml", "*/*").await, "public, max-age=3600");
    assert_eq!(cache("/", "text/html").await, "public, max-age=300");
    assert_eq!(cache("/en", "text/html").await, "public, max-age=300");
    assert_eq!(cache("/autocomplete?query=Haupt", "*/*").await, "no-store");
}
