//! Startseite mit Probierfeld und die JavaScript-Bibliothek, fest in die Binärdatei eingebettet (nichts von Dritten).

use crate::betrieb;
use axum::{
    extract::Path,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};

const SEITE: &str = include_str!("../web/index.html");
const SEITE_EN: &str = include_str!("../web/en.html");
/// Die Vorschlagsliste liegt im Schattenbaum der Komponente und braucht `style-src 'unsafe-inline'`.
/// Kartenkacheln von openstreetmap.org lädt die Seite erst auf Knopfdruck.
const RICHTLINIE: &str =
    "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https://tile.openstreetmap.org; \
                          frame-ancestors 'none'; base-uri 'none'";

/// Browser bekommen die Seite, alle anderen wie bisher eine kurze JSON-Auskunft.
pub async fn wurzel(kopf: HeaderMap) -> Response {
    let html = kopf
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/html"));
    if !html {
        return betrieb::wurzel().await.into_response();
    }
    seite(SEITE)
}

pub async fn deutsch() -> Response {
    seite(SEITE)
}

pub async fn englisch() -> Response {
    seite(SEITE_EN)
}

fn seite(inhalt: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CONTENT_SECURITY_POLICY, RICHTLINIE),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        inhalt,
    )
        .into_response()
}

pub async fn datei(Path(name): Path<String>) -> Response {
    let (typ, inhalt): (&str, &[u8]) = match name.as_str() {
        "index.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/index.js")),
        "element.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/element.js")),
        "client.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/client.js")),
        "seite.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/seite.js")),
        "seite.css" => ("text/css; charset=utf-8", include_bytes!("../web/seite.css")),
        "icons.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/icons.js")),
        "view.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/view.js")),
        "position.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/position.js")),
        "logo.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/logo.js")),
        // Leaflet 1.9.4 (BSD-2-Clause) für die Karte der Startseite
        "leaflet.js" => ("text/javascript; charset=utf-8", include_bytes!("../web/leaflet.js")),
        "leaflet.css" => ("text/css; charset=utf-8", include_bytes!("../web/leaflet.css")),
        "logo.png" => ("image/png", include_bytes!("../web/logo.png")),
        "logo-dunkel.png" => ("image/png", include_bytes!("../web/logo-dunkel.png")),
        "favicon.png" => ("image/png", include_bytes!("../web/favicon.png")),
        "favicon-dunkel.png" => ("image/png", include_bytes!("../web/favicon-dunkel.png")),
        "og.png" => ("image/png", include_bytes!("../web/og.png")),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // fremde Seiten binden die Bibliothek als Modul ein: dafür braucht es CORS
    (
        [
            (header::CONTENT_TYPE, typ),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::CACHE_CONTROL, "public, max-age=600"),
        ],
        inhalt,
    )
        .into_response()
}

pub async fn robots() -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "User-agent: *\nAllow: /$\nAllow: /en\nAllow: /web/\nAllow: /static/\nDisallow: /\n\nSitemap: https://geo-search.toyumobility.de/sitemap.xml\n",
    )
        .into_response()
}

pub async fn sitemap() -> Response {
    (
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
            "<url><loc>https://geo-search.toyumobility.de/</loc></url>\n",
            "<url><loc>https://geo-search.toyumobility.de/en</loc></url>\n",
            "</urlset>\n"
        ),
    )
        .into_response()
}
