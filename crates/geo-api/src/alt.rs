//! Ersatz der alten Adresssuche (`adresssuche.toyumobility.de`): die Bibliothek und ihre Beispiele unter den alten Adressen und
//! die dauerhafte Umleitung des alten Namens (`GEO_UMLEITUNG="alter.host=https://neuer.host"`).
//!
//! Umgeleitet werden nur Browser (308, mit CORS, Methode und Pfad bleiben). Programme, die Umleitungen nicht folgen (z. B.
//! `httpx` ohne `follow_redirects`), werden unter dem alten Namen weiter direkt bedient; Vorabfragen (OPTIONS) ebenso, denn eine
//! Vorabfrage darf nicht umgeleitet werden.

use crate::AppState;
use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, Method, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};
use std::sync::Arc;

const DOKU: &str = "https://github.com/morta5/toyu-place-search#api";

/// Was die alte Adresssuche unter `/static/` auslieferte.
pub async fn statisch(Path(name): Path<String>) -> Response {
    let (typ, inhalt) = match name.as_str() {
        "address-autocomplete.js" => (
            "text/javascript; charset=utf-8",
            include_str!("../web/alt/address-autocomplete.js"),
        ),
        "examples/single-field-example.html" => (
            "text/html; charset=utf-8",
            include_str!("../web/alt/single-field-example.html"),
        ),
        "examples/multi-field-example.html" => (
            "text/html; charset=utf-8",
            include_str!("../web/alt/multi-field-example.html"),
        ),
        "examples/reverse-example.html" => (
            "text/html; charset=utf-8",
            include_str!("../web/alt/reverse-example.html"),
        ),
        "index.html" => return Redirect::permanent("/en").into_response(),
        "de.html" => return Redirect::permanent("/de").into_response(),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, typ),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            // eine Stunde: Verbesserungen kommen bald an, ohne dass jeder Seitenaufruf die Datei neu lädt
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        inhalt,
    )
        .into_response()
}

/// `/docs`, `/redoc`, `/openapi.json` der alten Adresssuche: die Beschreibung steht im Repository.
pub async fn doku() -> Redirect {
    Redirect::temporary(DOKU)
}

fn ist_browser(req: &Request<Body>) -> bool {
    let kopf = req.headers();
    kopf.contains_key(header::ORIGIN)
        || kopf.contains_key("sec-fetch-mode")
        || kopf
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("Mozilla/"))
}

pub async fn umleiten(State(state): State<Arc<AppState>>, req: Request<Body>, next: Next) -> Response {
    let Some((host, ziel)) = state.umleitung.as_ref() else {
        return next.run(req).await;
    };
    let gefragt = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| req.uri().host())
        .and_then(|v| v.split(':').next());
    let pfad = req.uri().path();
    let bleibt = req.method() == Method::OPTIONS || pfad.starts_with("/health");
    if !gefragt.is_some_and(|g| g.eq_ignore_ascii_case(host)) || bleibt || !ist_browser(&req) {
        return next.run(req).await;
    }
    let weg = req.uri().path_and_query().map_or("/", |p| p.as_str());
    (
        StatusCode::PERMANENT_REDIRECT,
        [
            (header::LOCATION, format!("{ziel}{weg}")),
            // ohne CORS bräche der Browser an der Umleitung ab; eine Stunde, damit ein Zurücknehmen bald wirkt
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".into()),
            (header::CACHE_CONTROL, "public, max-age=3600".into()),
            (header::VARY, "Origin, Sec-Fetch-Mode, User-Agent".into()),
        ],
    )
        .into_response()
}
