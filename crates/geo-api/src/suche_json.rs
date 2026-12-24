//! Antwortformen der einheitlichen Suche (`/autocomplete`, `/photon/api/`, `/nominatim/search`): ein Fund wird je nach Art als
//! `street`, `address`, `poi` oder `stop` ausgegeben. Felder der Altlösung bleiben unverändert; neu sind `type`, bei Orten von
//! Interesse `category`, `subtype`, `brand`, `address`, bei Haltestellen `stop_id`.

use crate::params::Params;
use geo_core::ZielArt;
use geo_suche::{Fund, Gegenstand, ART_ADRESSE, ART_ALLE, ART_HALT, ART_POI, ART_STRASSE};
use serde_json::{json, Map, Value};

/// `types=street,address,poi,stop` (Standard: alle). Unbekannte Werte sind ein Parameterfehler (422).
pub(crate) fn arten_param(p: &mut Params, standard: u8) -> u8 {
    let Some(t) = p.text_opt("types", 64) else {
        return standard;
    };
    let mut bits = 0u8;
    for teil in t.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        bits |= match teil {
            "street" => ART_STRASSE,
            "address" => ART_ADRESSE,
            "poi" => ART_POI,
            "stop" => ART_HALT,
            _ => {
                p.fehler(
                    "types",
                    "Input should be 'street', 'address', 'poi' or 'stop'",
                    "literal_error",
                );
                return ART_ALLE;
            }
        };
    }
    if bits == 0 {
        standard
    } else {
        bits
    }
}

/// `types`-Liste als Bits (für die Voreinstellung des Dienstes).
pub(crate) fn arten_aus_text(t: &str) -> Option<u8> {
    let mut p = Params::aus(Some(&format!("types={t}")));
    let bits = arten_param(&mut p, ART_ALLE);
    p.fertig().ok().map(|()| bits)
}

/// "Westring 431" -> ("Westring", Some("431")): die Hausnummer ist das letzte Wort, wenn es mit einer Ziffer beginnt.
pub(crate) fn adresse_teile(a: &str) -> (String, Option<String>) {
    match a.rsplit_once(' ') {
        Some((s, n)) if n.starts_with(|c: char| c.is_ascii_digit()) && !s.is_empty() => {
            (s.to_string(), Some(n.to_string()))
        }
        _ => (a.to_string(), None),
    }
}

fn rund(x: f64, stellen: f64) -> f64 {
    (x * stellen).round() / stellen
}

/// Eintrag der Antwortliste von `/autocomplete`.
pub(crate) fn autocomplete_mit_staat(f: &Fund, idx: &geo_index::Index) -> Value {
    let mut e = autocomplete_eintrag(f);
    if let Some((code, _)) = idx.staat(f.staat) {
        e["country_code"] = code.into();
    }
    e
}

fn autocomplete_eintrag(f: &Fund) -> Value {
    let abstand = f.abstand_km.map(|d| rund(d, 100.0));
    let score = rund(f.score, 10_000.0);
    match &f.gegenstand {
        Gegenstand::Strasse(t) => json!({
            "type": "street",
            "street_id": t.strasse.id,
            "name": t.strasse.name,
            "city": t.strasse.ort,
            "postal_code": t.strasse.plz,
            "latitude": t.strasse.lat,
            "longitude": t.strasse.lon,
            "distance_km": abstand,
            "match_score": score,
        }),
        Gegenstand::Adresse(v) => {
            let mut e = json!({
            "type": "address",
            "address_id": v.address_id,
            "name": v.street_name,
            "house_number": v.house_number,
            "city": v.city,
            "postal_code": v.postal_code,
            "latitude": v.latitude,
            "longitude": v.longitude,
            "distance_km": abstand,
            "match_score": score,
            });
            if v.approximate {
                e["approximate"] = true.into();
                e.as_object_mut().map(|m| m.remove("address_id"));
            }
            e
        }
        Gegenstand::Ziel(z) => {
            let mut m = Map::new();
            let mut setze = |k: &str, v: Value| {
                m.insert(k.into(), v);
            };
            setze("type", if z.art == ZielArt::Halt { "stop" } else { "poi" }.into());
            if z.art == ZielArt::Halt {
                setze("stop_id", z.stop_id.clone().into());
            } else {
                setze("poi_id", z.id.into());
            }
            setze("name", z.name.clone().into());
            let ort = geo_core::ort_gewicht(&z.unterart).is_some();
            setze("category", if ort { "ort" } else { z.kategorie.name() }.into());
            setze("subtype", z.unterart.clone().into());
            if let Some(b) = &z.marke {
                setze("brand", b.clone().into());
            }
            if let Some(a) = &z.adresse {
                let (s, n) = adresse_teile(a);
                setze("address", a.clone().into());
                setze("street", s.into());
                if let Some(n) = n {
                    setze("house_number", n.into());
                }
            }
            setze("city", z.ort.clone().into());
            setze("postal_code", z.plz.clone().into());
            setze("latitude", z.lat.into());
            setze("longitude", z.lon.into());
            setze("distance_km", abstand.into());
            setze("match_score", score.into());
            Value::Object(m)
        }
    }
}

fn feature(lat: f64, lon: f64, id: u32, typ: &str, props: Value) -> Value {
    let mut p = json!({
        "osm_id": id,
        "type": typ,
    });
    if let (Some(p), Some(extra)) = (p.as_object_mut(), props.as_object()) {
        for (k, v) in extra {
            if !v.is_null() {
                p.insert(k.clone(), v.clone());
            }
        }
    }
    json!({"type": "Feature", "geometry": {"type": "Point", "coordinates": [lon, lat]}, "properties": p})
}

/// GeoJSON-Feature im Photon-Vertrag (Koordinaten `[lon, lat]`).
pub(crate) fn photon_feature(f: &Fund) -> Option<Value> {
    Some(match &f.gegenstand {
        Gegenstand::Strasse(t) => feature(
            t.strasse.lat,
            t.strasse.lon,
            t.strasse.id,
            "street",
            json!({"name": t.strasse.name, "street": t.strasse.name, "city": t.strasse.ort, "postcode": t.strasse.plz}),
        ),
        Gegenstand::Adresse(v) => {
            let nr = v.house_number.as_deref().filter(|h| *h != "0");
            let s = v.street_name.as_deref()?;
            feature(
                v.latitude?,
                v.longitude?,
                v.address_id.unwrap_or(0),
                "house",
                json!({"name": s, "street": s, "city": v.city, "postcode": v.postal_code, "housenumber": nr, "osm_key": "place", "osm_value": "house"}),
            )
        }
        Gegenstand::Ziel(z) => {
            let (strasse, nr) = z.adresse.as_deref().map_or((None, None), |a| {
                let (s, n) = adresse_teile(a);
                (Some(s), n)
            });
            let halt = z.art == ZielArt::Halt;
            if geo_core::ort_gewicht(&z.unterart).is_some() {
                // Photon-Form einer Ortschaft: `type` city bzw. district, `osm_key` place
                let typ = if &*z.unterart == "suburb" { "district" } else { "city" };
                return Some(feature(
                    z.lat,
                    z.lon,
                    z.id,
                    typ,
                    json!({"name": z.name, "city": z.ort, "postcode": z.plz, "osm_key": "place", "osm_value": z.unterart}),
                ));
            }
            feature(
                z.lat,
                z.lon,
                z.id,
                if halt { "stop" } else { "poi" },
                json!({
                    "name": z.name,
                    "street": strasse,
                    "housenumber": nr,
                    "city": z.ort,
                    "postcode": z.plz,
                    "category": z.kategorie.name(),
                    "osm_value": z.unterart,
                    "brand": z.marke,
                    "stop_id": z.stop_id,
                }),
            )
        }
    })
}

/// `country` und `countrycode` aus dem Index; fehlen beide, wenn der Satz keinem Staat zugeordnet ist.
pub(crate) fn mit_staat(mut feature: Value, idx: &geo_index::Index, staat: u16) -> Value {
    if let Some((code, name)) = idx.staat(staat) {
        feature["properties"]["country"] = name.into();
        feature["properties"]["countrycode"] = code.into();
    }
    feature
}
