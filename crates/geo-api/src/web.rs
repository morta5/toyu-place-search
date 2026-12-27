//! Startseite mit Probierfeld und die JavaScript-Bibliothek, fest in die Binärdatei eingebettet (nichts von Dritten).

use crate::betrieb;
use axum::{
    extract::Path,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect, Response},
};

const SEITE: &str = include_str!("../web/index.html");
const SEITE_EN: &str = include_str!("../web/en.html");
/// Die Vorschlagsliste liegt im Schattenbaum der Komponente und braucht `style-src 'unsafe-inline'`.
/// Kartenkacheln von openstreetmap.org lädt die Seite erst auf Knopfdruck.
const RICHTLINIE: &str =
    "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https://tile.openstreetmap.org; \
                          frame-ancestors 'none'; base-uri 'none'";

/// Browser, Crawler und Standardanfragen bekommen die Seite; nur bei ausdrücklichem `Accept: application/json`
/// (ohne `text/html`) gibt es die kurze JSON-Auskunft.
pub async fn wurzel(kopf: HeaderMap) -> Response {
    let nur_json = kopf
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json") && !v.contains("text/html"));
    let mut antwort = if nur_json {
        betrieb::wurzel().await.into_response()
    } else {
        seite(SEITE)
    };
    antwort
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Accept"));
    antwort
}

pub async fn deutsch() -> Response {
    seite(SEITE)
}

pub async fn englisch() -> Response {
    seite(SEITE_EN)
}

pub async fn favicon() -> Response {
    Redirect::permanent("/web/favicon.png").into_response()
}

fn seite(inhalt: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CONTENT_SECURITY_POLICY, RICHTLINIE),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        inhalt,
    )
        .into_response()
}

pub async fn datei(Path(name): Path<String>) -> Response {
    let (typ, cache, inhalt): (&str, &str, &[u8]) = match name.as_str() {
        "index.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/index.js"),
        ),
        "element.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/element.js"),
        ),
        "client.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/client.js"),
        ),
        "seite.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/seite.js"),
        ),
        "seite.css" => (
            "text/css; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/seite.css"),
        ),
        "icons.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/icons.js"),
        ),
        "view.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/view.js"),
        ),
        "position.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/position.js"),
        ),
        "logo.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/logo.js"),
        ),
        // Leaflet 1.9.4 (BSD-2-Clause) für die Karte der Startseite
        "leaflet.js" => (
            "text/javascript; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/leaflet.js"),
        ),
        "leaflet.css" => (
            "text/css; charset=utf-8",
            "public, max-age=600",
            include_bytes!("../web/leaflet.css"),
        ),
        "logo.png" => ("image/png", "public, max-age=86400", include_bytes!("../web/logo.png")),
        "logo-dunkel.png" => (
            "image/png",
            "public, max-age=86400",
            include_bytes!("../web/logo-dunkel.png"),
        ),
        "favicon.png" => (
            "image/png",
            "public, max-age=86400",
            include_bytes!("../web/favicon.png"),
        ),
        "favicon-dunkel.png" => (
            "image/png",
            "public, max-age=86400",
            include_bytes!("../web/favicon-dunkel.png"),
        ),
        "og.png" => ("image/png", "public, max-age=86400", include_bytes!("../web/og.png")),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // fremde Seiten binden die Bibliothek als Modul ein: dafür braucht es CORS
    (
        [
            (header::CONTENT_TYPE, typ),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::CACHE_CONTROL, cache),
        ],
        inhalt,
    )
        .into_response()
}

pub async fn robots() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        "User-agent: *\nAllow: /$\nAllow: /en$\nAllow: /de$\nAllow: /sitemap.xml$\nAllow: /favicon.ico$\nAllow: /web/\nAllow: /static/\nDisallow: /\n\nSitemap: https://geo-search.toyumobility.de/sitemap.xml\n",
    )
        .into_response()
}

pub async fn sitemap() -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/xml; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\n",
            "  <url>\n",
            "    <loc>https://geo-search.toyumobility.de/</loc>\n",
            "    <xhtml:link rel=\"alternate\" hreflang=\"de\" href=\"https://geo-search.toyumobility.de/\"/>\n",
            "    <xhtml:link rel=\"alternate\" hreflang=\"en\" href=\"https://geo-search.toyumobility.de/en\"/>\n",
            "    <xhtml:link rel=\"alternate\" hreflang=\"x-default\" href=\"https://geo-search.toyumobility.de/en\"/>\n",
            "  </url>\n",
            "  <url>\n",
            "    <loc>https://geo-search.toyumobility.de/en</loc>\n",
            "    <xhtml:link rel=\"alternate\" hreflang=\"de\" href=\"https://geo-search.toyumobility.de/\"/>\n",
            "    <xhtml:link rel=\"alternate\" hreflang=\"en\" href=\"https://geo-search.toyumobility.de/en\"/>\n",
            "    <xhtml:link rel=\"alternate\" hreflang=\"x-default\" href=\"https://geo-search.toyumobility.de/en\"/>\n",
            "  </url>\n",
            "</urlset>\n"
        ),
    )
        .into_response()
}
