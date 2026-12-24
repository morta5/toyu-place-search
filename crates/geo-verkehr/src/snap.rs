//! Kartenzuordnung: nächster Straßenabschnitt zu einer Position, mit Blick auf die Fahrtrichtung.

use geo_core::{haversine_km, punkt_zu_strecke_km, Einbahn};
use geo_index::Index;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Richtung {
    /// entlang der Punktfolge des OSM-Weges
    Vor,
    Zurueck,
    Unbekannt,
}

impl Richtung {
    pub fn text(self) -> &'static str {
        match self {
            Richtung::Vor => "fwd",
            Richtung::Zurueck => "rev",
            Richtung::Unbekannt => "unknown",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Snap {
    pub abschnitt: u32,
    pub way_id: i64,
    pub strasse: u32,
    pub abstand_m: f64,
    pub fusspunkt: (f64, f64),
    pub kante_peilung: f64,
    pub richtung: Richtung,
    /// nur, wenn am Weg eindeutig angegeben (für die Fahrtrichtung: `maxspeed:forward/backward`); nie geraten
    pub tempolimit_kmh: Option<u32>,
    pub oeffentlich: bool,
    pub einbahn: Einbahn,
    /// Fahrtrichtung zeigt gegen die Einbahnrichtung (nur bei bekannter Peilung)
    pub gegen_einbahn: bool,
    /// erlaubte Fahrtrichtung in Grad bei fester Einbahn (`oneway=yes`: Kantenpeilung, `-1`: Gegenrichtung), sonst `None`
    pub erlaubte_peilung: Option<f64>,
    /// Fußpunkt höchstens 30 m vom Anfang oder Ende des Abschnitts
    pub nahe_kreuzung: bool,
    pub geometrie: Vec<(f64, f64)>,
}

pub fn peilung(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2, dl) = (lat1.to_radians(), lat2.to_radians(), (lon2 - lon1).to_radians());
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    (y.atan2(x).to_degrees() + 360.0) % 360.0
}

fn winkel_diff(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    if d > 180.0 {
        360.0 - d
    } else {
        d
    }
}

/// Tempolimit für die Fahrtrichtung aus den Tags des Abschnitts. **Wird nie geraten:** ohne eindeutigen Wert `None`.
/// Bei unbekannter Richtung gilt nur ein allgemeiner Wert oder zwei gleiche Richtungswerte.
pub fn tempolimit_kmh(
    allgemein: Option<u16>,
    vor: Option<u16>,
    zurueck: Option<u16>,
    richtung: Richtung,
) -> Option<u32> {
    let wert = match richtung {
        Richtung::Vor => vor.or(allgemein),
        Richtung::Zurueck => zurueck.or(allgemein),
        Richtung::Unbekannt => allgemein.or(match (vor, zurueck) {
            (Some(a), Some(b)) if a == b => Some(a),
            _ => None,
        }),
    };
    wert.map(u32::from)
}

/// Fahrtrichtung relativ zur Punktfolge und ob sie gegen eine feste Einbahn verstößt. `oneway=-1` (`Zurueck`) erlaubt nur die
/// Fahrt gegen die Punktfolge; bei wechselnder Richtung wird nichts erzwungen.
pub fn richtung_und_verbot(einbahn: Einbahn, peil: Option<f64>, kante_peilung: f64) -> (Richtung, bool) {
    let entlang = peil.map(|p| winkel_diff(p, kante_peilung) <= 90.0);
    match (einbahn, entlang) {
        (Einbahn::Vor, e) => (Richtung::Vor, e == Some(false)),
        (Einbahn::Zurueck, e) => (Richtung::Zurueck, e == Some(true)),
        (_, Some(true)) => (Richtung::Vor, false),
        (_, Some(false)) => (Richtung::Zurueck, false),
        (_, None) => (Richtung::Unbekannt, false),
    }
}

/// Nächster Abschnitt innerhalb `max_abstand_m`. Mit Peilung werden Abschnitte bevorzugt, die höchstens 45 Grad quer zur
/// Fahrtrichtung liegen (Querstraßen); gibt es keinen, gilt der nächste überhaupt.
pub fn snap(idx: &Index, lat: f64, lon: f64, peil: Option<f64>, max_abstand_m: f64) -> Option<Snap> {
    let mut ids = idx.abschnitte_nahe(lat, lon, 2);
    ids.sort_unstable();
    ids.dedup();
    // (ausgerichtet, Abstand m, Abschnitt, Fußpunkt, Kantenpeilung)
    let mut beste: Option<(bool, f64, u32, (f64, f64), f64)> = None;
    for id in ids {
        let a = idx.abschnitt(id);
        for w in a.punkte.windows(2) {
            let (d_km, fl, fo) = punkt_zu_strecke_km((lat, lon), w[0], w[1]);
            let d = d_km * 1000.0;
            if d > max_abstand_m {
                continue;
            }
            let kp = peilung(w[0].0, w[0].1, w[1].0, w[1].1);
            let ausgerichtet = peil.map_or(true, |p| {
                let diff = winkel_diff(p, kp);
                diff.min(180.0 - diff) <= 45.0
            });
            let besser = match &beste {
                None => true,
                Some((a_alt, d_alt, ..)) => (ausgerichtet && !a_alt) || (ausgerichtet == *a_alt && d < *d_alt),
            };
            if besser {
                beste = Some((ausgerichtet, d, id, (fl, fo), kp));
            }
        }
    }
    let (_, abstand_m, id, fusspunkt, kante_peilung) = beste?;
    let a = idx.abschnitt(id);
    let (richtung, gegen) = richtung_und_verbot(a.einbahn, peil, kante_peilung);
    let erlaubte_peilung = match a.einbahn {
        Einbahn::Vor => Some(kante_peilung),
        Einbahn::Zurueck => Some((kante_peilung + 180.0) % 360.0),
        _ => None,
    };
    let ende_nah = |p: (f64, f64)| haversine_km(fusspunkt.0, fusspunkt.1, p.0, p.1) * 1000.0 <= 30.0;
    let nahe_kreuzung = a.punkte.first().is_some_and(|p| ende_nah(*p)) || a.punkte.last().is_some_and(|p| ende_nah(*p));
    Some(Snap {
        abschnitt: id,
        way_id: a.way_id,
        strasse: a.strasse,
        abstand_m,
        fusspunkt,
        kante_peilung,
        richtung,
        tempolimit_kmh: tempolimit_kmh(a.maxspeed, a.maxspeed_vor, a.maxspeed_zurueck, richtung),
        oeffentlich: a.oeffentlich,
        einbahn: a.einbahn,
        gegen_einbahn: gegen,
        erlaubte_peilung,
        nahe_kreuzung,
        geometrie: a.punkte,
    })
}
