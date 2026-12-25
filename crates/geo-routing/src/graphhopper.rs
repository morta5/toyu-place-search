//! OSRM-Antwort von Valhalla -> GraphHopper-Antwort (`paths[0]`). Zeit in Millisekunden, Punkte mit Genauigkeit 5 kodiert
//! oder als GeoJSON-LineString (Länge zuerst).

use crate::polyline::{polyline_dekodieren, polyline_kodieren};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
pub struct GhOptionen {
    pub points_encoded: bool,
    pub calc_points: bool,
    pub instructions: bool,
    pub dauer_ms: u64,
}

impl Default for GhOptionen {
    fn default() -> Self {
        GhOptionen {
            points_encoded: true,
            calc_points: true,
            instructions: true,
            dauer_ms: 0,
        }
    }
}

fn zeichen(maneuver: &Value) -> i64 {
    let (typ, modifier) = (
        maneuver["type"].as_str().unwrap_or(""),
        maneuver["modifier"].as_str().unwrap_or(""),
    );
    match (typ, modifier) {
        ("arrive", _) => 4,
        ("roundabout" | "rotary", _) => 6,
        (_, "sharp left") => -3,
        (_, "left") => -2,
        (_, "slight left") => -1,
        (_, "slight right") => 1,
        (_, "right") => 2,
        (_, "sharp right") => 3,
        (_, "uturn") => -98,
        _ => 0,
    }
}

fn koordinaten(punkte: &[(f64, f64)], kodiert: bool) -> Value {
    if kodiert {
        Value::String(polyline_kodieren(punkte, 5))
    } else {
        json!({"type": "LineString", "coordinates": punkte.iter().map(|(la, lo)| json!([lo, la])).collect::<Vec<_>>()})
    }
}

pub fn zu_graphhopper(osrm: &Value, o: GhOptionen) -> Value {
    let route = &osrm["routes"][0];
    let punkte = polyline_dekodieren(route["geometry"].as_str().unwrap_or(""), 6);
    let wegpunkte: Vec<(f64, f64)> = osrm["waypoints"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(|p| Some((p["location"][1].as_f64()?, p["location"][0].as_f64()?)))
                .collect()
        })
        .unwrap_or_default();
    let dauer_s = route["duration"].as_f64().unwrap_or(0.0);
    let mut pfad = json!({
        "distance": route["distance"].as_f64().unwrap_or(0.0),
        "weight": route["weight"].as_f64().unwrap_or(dauer_s),
        "time": (dauer_s * 1000.0).round() as i64,
        // Felder des Altdienstes ohne Höhendaten und Zusatzangaben
        "ascend": 0.0,
        "descend": 0.0,
        "details": {},
        "transfers": 0,
        "legs": [],
        "points_encoded": o.points_encoded,
        "snapped_waypoints": koordinaten(&wegpunkte, o.points_encoded),
    });
    if o.points_encoded {
        pfad["points_encoded_multiplier"] = json!(100000.0);
    }
    if o.calc_points && !punkte.is_empty() {
        pfad["points"] = koordinaten(&punkte, o.points_encoded);
        let (mut la0, mut lo0, mut la1, mut lo1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (la, lo) in &punkte {
            (la0, lo0, la1, lo1) = (la0.min(*la), lo0.min(*lo), la1.max(*la), lo1.max(*lo));
        }
        pfad["bbox"] = json!([lo0, la0, lo1, la1]);
        if o.instructions {
            let schritte = route["legs"][0]["steps"].as_array().cloned().unwrap_or_default();
            let start = |i: usize| {
                schritte
                    .get(i)
                    .and_then(|s| s["intersections"][0]["geometry_index"].as_u64())
                    .unwrap_or(0)
            };
            let letzter = punkte.len().saturating_sub(1) as u64;
            pfad["instructions"] = Value::Array(
                schritte
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let (von, bis) = (start(i), if i + 1 < schritte.len() { start(i + 1) } else { letzter });
                        json!({
                            "distance": s["distance"].as_f64().unwrap_or(0.0),
                            "time": (s["duration"].as_f64().unwrap_or(0.0) * 1000.0).round() as i64,
                            "text": s["maneuver"]["instruction"].as_str().unwrap_or(""),
                            "street_name": s["name"].as_str().unwrap_or(""),
                            "sign": zeichen(&s["maneuver"]),
                            "interval": [von, bis.max(von)],
                        })
                    })
                    .collect(),
            );
        }
    }
    json!({
        "hints": {},
        "info": {"copyrights": ["Valhalla", "OpenStreetMap contributors"], "took": o.dauer_ms},
        "paths": [pfad],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn osrm() -> Value {
        serde_json::from_str(geo_testkit::ANTWORT).unwrap()
    }

    #[test]
    fn zeit_distanz_und_zeichen() {
        let g = zu_graphhopper(&osrm(), GhOptionen::default());
        assert_eq!(g["paths"][0]["time"], 622_874);
        let ins = g["paths"][0]["instructions"].as_array().unwrap();
        assert_eq!(ins.last().unwrap()["sign"], 4);
        // Intervalle liegen in den Punkten und sind aufsteigend
        let n = polyline_dekodieren(osrm()["routes"][0]["geometry"].as_str().unwrap(), 6).len() as u64;
        let mut vor = 0;
        for i in ins {
            let (a, b) = (i["interval"][0].as_u64().unwrap(), i["interval"][1].as_u64().unwrap());
            assert!(a >= vor && b >= a && b < n, "{a} {b} {n}");
            vor = a;
        }
    }

    #[test]
    fn ohne_punkte_keine_anweisungen_und_keine_bbox() {
        let g = zu_graphhopper(
            &osrm(),
            GhOptionen {
                calc_points: false,
                ..Default::default()
            },
        );
        assert!(
            g["paths"][0].get("points").is_none()
                && g["paths"][0].get("instructions").is_none()
                && g["paths"][0].get("bbox").is_none()
        );
    }

    #[test]
    fn leere_antwort_stuerzt_nicht() {
        let g = zu_graphhopper(&json!({"routes": [{}]}), GhOptionen::default());
        assert_eq!(g["paths"][0]["time"], 0);
    }
}
