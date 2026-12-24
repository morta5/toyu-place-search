//! Eine Telemetrie-Sitzung (ein Fahrer, eine Verbindung): Zeile lesen, Position zuordnen, Verkehr eintragen,
//! Tempolimit zurückgeben, Warnungen vor Meldungen voraus. Regeln wie `TelemetryWebSocketHandler` des Altdienstes.

use crate::{peilung, snap, Meldung, Verkehr};
use geo_core::{haversine_km, in_deutschland};
use geo_index::Index;
use std::collections::HashMap;

/// Weiter als das von der Straße entfernt, ist das Fahrzeug nicht auf ihr (Altdienst: 25 m).
pub const MAX_ABSTAND_VERKEHR_M: f64 = 25.0;
/// Für die Anzeige des Tempolimits genügt eine größere Toleranz (GPS-Abweichung).
pub const MAX_ABSTAND_ZUORDNUNG_M: f64 = 50.0;
const MAX_ZEILE: usize = 200;

#[derive(Debug, PartialEq, Eq)]
pub enum ZeilenFehler {
    ZuLang,
    Felder,
    Zahl,
    Bereich,
}

#[derive(Default)]
pub struct Sitzung {
    /// Prüfsumme-Eingabe: Mandant und Fahrerkennung (gleiche Kennung in verschiedenen Mandanten sind verschiedene Fahrer)
    pub fahrer: String,
    letzte: Option<(f64, f64)>,
    letzte_peilung: Option<f64>,
    /// Meldungs-Kennung -> Epoche, in der gewarnt wurde
    gewarnt: HashMap<String, u64>,
}

impl Sitzung {
    pub fn neu(mandant: &str, fahrer: &str) -> Sitzung {
        Sitzung {
            fahrer: format!("{mandant}\u{1f}{fahrer}"),
            ..Default::default()
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Antwort {
    /// `None`: am Abschnitt steht kein eindeutiges Tempolimit (nichts geraten)
    pub tempolimit_kmh: Option<u32>,
    pub warnungen: Vec<Meldung>,
}

struct Zeile {
    lat: f64,
    lon: f64,
    kmh: f64,
    peilung: Option<f64>,
}

fn lies(z: &str) -> Result<Zeile, ZeilenFehler> {
    if z.len() > MAX_ZEILE {
        return Err(ZeilenFehler::ZuLang);
    }
    let f: Vec<&str> = z.split(',').map(str::trim).collect();
    if f.len() < 5 {
        return Err(ZeilenFehler::Felder);
    }
    let zahl = |s: &str| {
        s.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or(ZeilenFehler::Zahl)
    };
    let (lat, lon, kmh) = (zahl(f[0])?, zahl(f[1])?, zahl(f[2])?);
    let peilung = match f[3] {
        "" | "null" | "NULL" => None,
        p => Some(zahl(p)?).filter(|p| (0.0..360.0).contains(p) || *p == 360.0),
    };
    f[4].parse::<u64>().map_err(|_| ZeilenFehler::Zahl)?;
    if !in_deutschland(lat, lon) || !(0.0..=400.0).contains(&kmh) {
        return Err(ZeilenFehler::Bereich);
    }
    Ok(Zeile { lat, lon, kmh, peilung })
}

/// Verarbeitet `lat,lon,kmh,peilung,zeit_s`. `Ok(None)`: gültige Zeile, aber nirgends zuzuordnen (keine Antwort, wie der Altdienst).
pub fn verarbeite(
    idx: &Index,
    verkehr: &Verkehr,
    s: &mut Sitzung,
    zeile: &str,
    jetzt_ms: u64,
) -> Result<Option<Antwort>, ZeilenFehler> {
    let z = lies(zeile)?;
    // Richtung: ab 5 km/h gilt die Peilung des Geräts, sonst (oder ohne) die Positionsänderung bzw. die letzte verlässliche Peilung
    let mut peil = z.peilung;
    if z.kmh >= 5.0 {
        if let Some(p) = peil {
            s.letzte_peilung = Some(p);
        } else if let Some((la, lo)) = s.letzte {
            if haversine_km(la, lo, z.lat, z.lon) * 1000.0 > 15.0 {
                peil = Some(peilung(la, lo, z.lat, z.lon));
                s.letzte_peilung = peil;
            }
        }
    } else if let Some(p) = s.letzte_peilung {
        peil = Some(p);
    }
    s.letzte = Some((z.lat, z.lon));

    let Some(sn) = snap(idx, z.lat, z.lon, peil, MAX_ABSTAND_ZUORDNUNG_M) else {
        return Ok(None);
    };
    if sn.gegen_einbahn && peil.is_some() && z.kmh >= 5.0 {
        return Ok(None); // gegen die Einbahnrichtung: nicht zuverlässig, nichts eintragen
    }
    // Verkehrslage nur von öffentlichen Straßen, nahe an ihr, und nicht im Rückstau vor einer Kreuzung
    if sn.oeffentlich && sn.abstand_m <= MAX_ABSTAND_VERKEHR_M && !(z.kmh < 5.0 && sn.nahe_kreuzung) {
        verkehr.messung(&sn, &s.fahrer, z.kmh, jetzt_ms);
    }

    // Warnungen vor Meldungen auf derselben Straße
    let strasse = idx.strasse(sn.strasse).name;
    let mut warnungen = Vec::new();
    for m in verkehr.meldungen(jetzt_ms) {
        if !(m.way_id == sn.way_id || (!strasse.is_empty() && m.strasse.eq_ignore_ascii_case(&strasse))) {
            continue;
        }
        let abstand = haversine_km(z.lat, z.lon, m.lat, m.lon) * 1000.0;
        let grenze = 300.0_f64.max(z.kmh * 3.0);
        let epoche = verkehr.epoche(&m.id);
        if abstand < grenze {
            if let Some(p) = peil {
                let zum = peilung(z.lat, z.lon, m.lat, m.lon);
                let diff = |a: f64, b: f64| {
                    let d = (a - b).abs() % 360.0;
                    if d > 180.0 {
                        360.0 - d
                    } else {
                        d
                    }
                };
                if diff(p, zum) > 90.0 {
                    continue;
                }
                if m.peilung >= 0.0 && diff(p, m.peilung) > 75.0 {
                    continue;
                }
            }
            if s.gewarnt.get(&m.id) != Some(&epoche) {
                s.gewarnt.insert(m.id.clone(), epoche);
                warnungen.push(m);
            }
        } else if abstand > grenze * 1.5 {
            s.gewarnt.remove(&m.id);
        }
    }
    Ok(Some(Antwort {
        tempolimit_kmh: sn.tempolimit_kmh,
        warnungen,
    }))
}
