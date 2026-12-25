//! `/route` in zwei Formen (docs/01, K7 bis K9): OSRM (Valhalla unverändert; `routing-service`, Fahrer-App) und GraphHopper
//! (`paths[0]`, für bestehende GraphHopper-Aufrufer). Die Form wählt `format=graphhopper|gh|osrm`, sonst
//! gilt GraphHopper bei `profile=car` oder einem der GraphHopper-Parameter (`points_encoded`, `calc_points`, `instructions`,
//! `key`), sonst OSRM. `/gh/route` liefert immer GraphHopper.

use crate::{
    params::{Params, Ungueltig},
    AppState,
};
use axum::{
    body::Bytes,
    extract::{RawQuery, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use geo_routing::{zu_graphhopper, GhOptionen, Modus, RouteFehler, Sperre};
use serde_json::{json, Value};
use std::{sync::Arc, time::Instant};

const MAX_PUNKTE: usize = 20;
const PROFILE: [&str; 2] = ["car", "taxi_car"];

struct Anfrage {
    punkte: Vec<(f64, f64)>,
    locale: String,
    profile: String,
    modus: Modus,
    graphhopper: bool,
    opt: GhOptionen,
}

fn locale_ok(l: &str) -> bool {
    !l.is_empty() && l.len() <= 16 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn format_wahl(format: Option<&str>, profile_ausdruecklich_car: bool, gh_parameter: bool) -> Result<bool, ()> {
    match format.map(str::to_lowercase).as_deref() {
        Some("graphhopper" | "gh") => Ok(true),
        Some("osrm") => Ok(false),
        None | Some("") => Ok(profile_ausdruecklich_car || gh_parameter),
        Some(_) => Err(()),
    }
}

/// `optimize=shortest` (immer ohne Verkehr) oder `traffic=false`; ohne Angabe die schnellste Route mit Verkehr.
fn modus(optimize: Option<&str>, verkehr: bool) -> Result<Modus, ()> {
    match optimize {
        Some("shortest") => Ok(Modus::Kuerzeste),
        None | Some("" | "fastest") if verkehr => Ok(Modus::MitVerkehr),
        None | Some("" | "fastest") => Ok(Modus::OhneVerkehr),
        Some(_) => Err(()),
    }
}

/// Die Antwort nennt, was gerechnet wurde; ohne Angabe bleibt sie wie bisher.
fn mit_modus(mut antwort: Value, modus: Modus) -> Value {
    if modus != Modus::MitVerkehr {
        antwort["traffic"] = json!(false);
    }
    if modus == Modus::Kuerzeste {
        antwort["optimize"] = json!("shortest");
    }
    antwort
}

/// Nur gültige Koordinaten; welche Länder gehen, bestimmt der Kartenauszug (was er nicht kennt, meldet `NoSegment`).
fn pruefe_punkt(p: (f64, f64), fehler: &mut Vec<Value>, wo: &str) -> bool {
    let ok = (-90.0..=90.0).contains(&p.0) && (-180.0..=180.0).contains(&p.1);
    if !ok {
        fehler.push(json!({"loc": [wo, "point"], "msg": "Koordinate ist ungültig", "type": "value_error"}));
    }
    ok
}

fn aus_get(q: Option<&str>, erzwinge_gh: bool) -> Result<Anfrage, Ungueltig> {
    let mut p = Params::aus(q);
    let roh = p.alle("point");
    let mut fehler = vec![];
    let mut punkte = vec![];
    if roh.len() < 2 || roh.len() > MAX_PUNKTE {
        fehler.push(json!({"loc": ["query", "point"], "msg": format!("Es werden 2 bis {MAX_PUNKTE} Punkte (lat,lon) erwartet"), "type": "value_error"}));
    }
    for r in roh.iter().take(MAX_PUNKTE) {
        let teile: Vec<&str> = r.split(',').collect();
        match (teile.len() == 2).then(|| (teile[0].trim().parse::<f64>(), teile[1].trim().parse::<f64>())) {
            Some((Ok(la), Ok(lo))) if pruefe_punkt((la, lo), &mut fehler, "query") => punkte.push((la, lo)),
            Some((Ok(_), Ok(_))) => {}
            _ => fehler.push(
                json!({"loc": ["query", "point"], "msg": "Punkt muss die Form lat,lon haben", "type": "value_error"}),
            ),
        }
    }
    let locale = p.text_opt("locale", 16).unwrap_or_else(|| "de".into());
    let profile = p.text_opt("profile", 32);
    let format = p.text_opt("format", 16);
    let verkehr = p.wahrheit("traffic", true);
    let optimize = p.text_opt("optimize", 16);
    let opt = GhOptionen {
        points_encoded: p.wahrheit("points_encoded", true),
        calc_points: p.wahrheit("calc_points", true),
        instructions: p.wahrheit("instructions", true),
        dauer_ms: 0,
    };
    let gh_param = ["points_encoded", "calc_points", "instructions", "key"]
        .iter()
        .any(|n| p.hat(n));
    if !locale_ok(&locale) {
        fehler.push(json!({"loc": ["query", "locale"], "msg": "ungültige Sprache", "type": "value_error"}));
    }
    let gh = match format_wahl(format.as_deref(), profile.as_deref() == Some("car"), gh_param) {
        Ok(g) => g || erzwinge_gh,
        Err(()) => {
            fehler.push(json!({"loc": ["query", "format"], "msg": "format muss osrm, graphhopper oder gh sein", "type": "value_error"}));
            false
        }
    };
    let modus = modus(optimize.as_deref(), verkehr).unwrap_or_else(|()| {
        fehler.push(json!({"loc": ["query", "optimize"], "msg": "optimize muss shortest oder fastest sein", "type": "value_error"}));
        Modus::default()
    });
    if let Err(Ungueltig(mut f)) = p.fertig() {
        fehler.append(&mut f);
    }
    if !fehler.is_empty() {
        return Err(Ungueltig(fehler));
    }
    Ok(Anfrage {
        punkte,
        locale,
        profile: profile.unwrap_or_else(|| "taxi_car".into()),
        modus,
        graphhopper: gh,
        opt,
    })
}

fn aus_body(b: &Bytes) -> Result<Anfrage, Ungueltig> {
    let fehl = |msg: &str| Ungueltig(vec![json!({"loc": ["body"], "msg": msg, "type": "value_error"})]);
    let v: Value = serde_json::from_slice(b).map_err(|_| fehl("Körper ist kein gültiges JSON"))?;
    let roh = v["points"].as_array().ok_or_else(|| fehl("points fehlt"))?;
    if roh.len() < 2 || roh.len() > MAX_PUNKTE {
        return Err(fehl(&format!("Es werden 2 bis {MAX_PUNKTE} Punkte [lon,lat] erwartet")));
    }
    let mut fehler = vec![];
    let mut punkte = vec![];
    for r in roh {
        // Achtung, bewusst wie im Altdienst: im Körper steht die Länge zuerst
        match (r[0].as_f64(), r[1].as_f64(), r.as_array().map(Vec::len)) {
            (Some(lo), Some(la), Some(2)) if pruefe_punkt((la, lo), &mut fehler, "body") => punkte.push((la, lo)),
            (Some(_), Some(_), Some(2)) => {}
            _ => fehler
                .push(json!({"loc": ["body", "points"], "msg": "Punkt muss [lon,lat] sein", "type": "value_error"})),
        }
    }
    let locale = v["locale"].as_str().unwrap_or("de").to_string();
    if !locale_ok(&locale) {
        fehler.push(json!({"loc": ["body", "locale"], "msg": "ungültige Sprache", "type": "value_error"}));
    }
    if !fehler.is_empty() {
        return Err(Ungueltig(fehler));
    }
    let profile = v["profile"]
        .as_str()
        .unwrap_or("taxi_car")
        .chars()
        .take(32)
        .collect::<String>();
    let gh_param = ["points_encoded", "calc_points", "instructions", "key"]
        .iter()
        .any(|n| v.get(*n).is_some());
    let gh = format_wahl(v["format"].as_str(), v["profile"] == "car", gh_param)
        .map_err(|()| fehl("format muss osrm, graphhopper oder gh sein"))?;
    let b = |n: &str, d: bool| v[n].as_bool().unwrap_or(d);
    Ok(Anfrage {
        punkte,
        locale,
        profile,
        modus: modus(v["optimize"].as_str(), b("traffic", true))
            .map_err(|()| fehl("optimize muss shortest oder fastest sein"))?,
        graphhopper: gh,
        opt: GhOptionen {
            points_encoded: b("points_encoded", true),
            calc_points: b("calc_points", true),
            instructions: b("instructions", true),
            dauer_ms: 0,
        },
    })
}

/// Die gemeldeten, noch gültigen Vollsperrungen.
fn sperren(s: &AppState) -> Vec<Sperre> {
    let jetzt = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    s.verkehr
        .meldungen(jetzt)
        .into_iter()
        .filter(|m| {
            let art = m.art.to_lowercase();
            ["sperr", "closure", "closed"].iter().any(|w| art.contains(w))
        })
        .map(|m| Sperre {
            lat: m.lat,
            lon: m.lon,
            peilung: m.peilung,
        })
        .chain(geo_routing::fremdsperren::alle())
        .collect()
}

async fn berechne(s: Arc<AppState>, a: Anfrage) -> Response {
    // bei unbekanntem Profil nennt der Altdienst das Profil (GraphHopper-Meldung); nur Zeichen aus einer festen Menge zurückgeben
    if !PROFILE.contains(&a.profile.as_str()) {
        let name: String = a
            .profile
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"message": format!("Das Profil '{name}' existiert nicht. Erlaubt: car, taxi_car")})),
        )
            .into_response();
    }
    let Some(valhalla) = s.routing.clone() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::RETRY_AFTER, "30")],
            Json(json!({"message": "Routing ist nicht konfiguriert"})),
        )
            .into_response();
    };
    let valhalla = if a.graphhopper {
        valhalla.fuer_graphhopper()
    } else {
        valhalla
    };
    let start = Instant::now();
    let (punkte, locale, modus) = (a.punkte.clone(), a.locale.clone(), a.modus);
    let sperren = sperren(&s);
    let ergebnis =
        tokio::task::spawn_blocking(move || valhalla.route_um_sperren(&punkte, &locale, modus, &sperren)).await;
    match ergebnis {
        Ok(Ok(osrm)) if a.graphhopper => {
            let opt = GhOptionen {
                dauer_ms: start.elapsed().as_millis() as u64,
                ..a.opt
            };
            Json(mit_modus(zu_graphhopper(&osrm, opt), a.modus)).into_response()
        }
        Ok(Ok(osrm)) => Json(mit_modus(osrm, a.modus)).into_response(),
        Ok(Err(RouteFehler::KeineRoute(m))) => {
            (StatusCode::BAD_REQUEST, Json(json!({"code": "NoRoute", "message": m}))).into_response()
        }
        Ok(Err(RouteFehler::NichtAbgedeckt { punkt, meter })) => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "code": "NoSegment",
                "message": format!("Punkt {} liegt außerhalb des Kartengebiets oder zu weit von einer befahrbaren Straße.", punkt + 1),
                "waypoint_index": punkt,
                "distance": meter,
            })),
        )
            .into_response(),
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::RETRY_AFTER, "5")],
            Json(json!({"message": "Routenmotor nicht erreichbar"})),
        )
            .into_response(),
    }
}

pub async fn get_route(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Response {
    match aus_get(q.as_deref(), false) {
        Ok(a) => berechne(s, a).await,
        Err(e) => e.into_response(),
    }
}

pub async fn get_route_gh(State(s): State<Arc<AppState>>, RawQuery(q): RawQuery) -> Response {
    match aus_get(q.as_deref(), true) {
        Ok(a) => berechne(s, a).await,
        Err(e) => e.into_response(),
    }
}

pub async fn post_route(State(s): State<Arc<AppState>>, body: Bytes) -> Response {
    match aus_body(&body) {
        Ok(a) => berechne(s, a).await,
        Err(e) => e.into_response(),
    }
}
