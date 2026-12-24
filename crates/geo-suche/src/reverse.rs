use crate::validieren::Validierung;
use geo_core::{haversine_km, punkt_zu_strecke_km};
use geo_index::{AdresseRef, Index};

const HAUSNUMMER_KM: f64 = 0.2;
/// So nah an einer Hausnummer gilt sie immer (der Punkt liegt am Haus).
const AM_HAUS_KM: f64 = 0.015;
/// So weit darf die Hausnummer der Straße sein, auf der der Punkt liegt, wenn eine andere Straße die nähere Nummer hat.
const AN_DER_STRASSE_KM: f64 = 0.05;
/// So nah gilt der Punkt als auf der Straße; weiter weg ist die nächste Hausnummer die bessere Auskunft.
const AUF_DER_STRASSE_KM: f64 = 0.025;
/// Ab diesem Abstand ist das Haus nur noch die Auskunft, wenn keine andere Straße näher liegt.
const HAUS_FERN_KM: f64 = 0.04;
const STUFEN_KM: [f64; 3] = [0.1, 1.0, 5.0];

fn ringe(km: f64) -> i64 {
    ((km * 1000.0) / 190.0).ceil().max(1.0) as i64
}

/// Nächste Hausnummer bis 200 m (außer der Punkt liegt näher an einer anderen Straße), sonst nächster Straßenabschnitt (Fußpunkt) in den Stufen 0,1 / 1 / 5 km
/// (oder bis `max_km`, wenn angegeben). Kein Treffer: `exists = false`.
pub fn reverse(idx: &Index, lat: f64, lon: f64, max_km: Option<f64>) -> Validierung {
    let grenze = max_km.map_or(*STUFEN_KM.last().unwrap(), |m| m.clamp(0.01, 20.0));
    let adresse_km = HAUSNUMMER_KM.min(grenze.max(0.01)).max(if max_km.is_some() {
        grenze.min(HAUSNUMMER_KM)
    } else {
        HAUSNUMMER_KM
    });

    let mut naechste: Vec<(f64, AdresseRef)> = idx
        .adressen_nahe(lat, lon, ringe(adresse_km))
        .into_iter()
        .map(|i| idx.adresse(i))
        .map(|a| (haversine_km(lat, lon, a.lat, a.lon), a))
        .filter(|(d, _)| *d <= adresse_km)
        .collect();
    naechste.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.id.cmp(&y.1.id)));

    // Liegt der Punkt auf einer anderen Straße als der nächsten Hausnummer (und nicht am Haus selbst), oder ist das Haus weiter
    // weg und eine andere Straße näher, gehört er zu dieser Straße: sonst bekäme jede Straße ohne Hausnummern die Anschrift
    // der Nachbarstraße.
    let strasse = segment(idx, lat, lon, STUFEN_KM[0].min(grenze));
    let mut nah = naechste.first();
    if let (Some((da, a)), Some(seg)) = (nah, &strasse) {
        let auf_der_strasse = |a: &AdresseRef| {
            let s = idx.strasse(a.strasse);
            let t = idx.strasse(seg.strasse);
            s.name == t.name && s.ort == t.ort
        };
        let naeher = seg.km < *da && (seg.km <= AUF_DER_STRASSE_KM || *da > HAUS_FERN_KM);
        if *da > AM_HAUS_KM && naeher && !auf_der_strasse(a) {
            nah = naechste
                .iter()
                .find(|(d, a)| *d <= AN_DER_STRASSE_KM && auf_der_strasse(a));
        }
    }
    if let Some((d, a)) = nah {
        let s = idx.strasse(a.strasse);
        return Validierung {
            exists: true,
            address_id: Some(a.id),
            street_name: Some(s.name),
            city: Some(s.ort),
            postal_code: a.plz.clone().or(s.plz),
            house_number: Some(a.hausnummer.clone()),
            latitude: Some(a.lat),
            longitude: Some(a.lon),
            distance_km: Some((d * 1000.0).round() / 1000.0),
            match_type: Some("reverse_address"),
            confidence: None,
            approximate: false,
            staat: s.staat,
        };
    }

    let stufen: Vec<f64> = match max_km {
        Some(_) => vec![grenze],
        None => STUFEN_KM.to_vec(),
    };
    for stufe in stufen {
        if let Some(seg) = segment(idx, lat, lon, stufe) {
            let s = idx.strasse(seg.strasse);
            return Validierung {
                exists: true,
                street_name: Some(s.name),
                city: Some(s.ort),
                postal_code: s.plz,
                latitude: Some(seg.lat),
                longitude: Some(seg.lon),
                distance_km: Some((seg.km * 1000.0).round() / 1000.0),
                match_type: Some("street_segment"),
                staat: s.staat,
                ..Default::default()
            };
        }
    }
    Validierung::default()
}

/// Fußpunkt auf der nächsten Straße.
struct Segment {
    km: f64,
    lat: f64,
    lon: f64,
    strasse: u32,
}

fn segment(idx: &Index, lat: f64, lon: f64, bis_km: f64) -> Option<Segment> {
    let mut bester: Option<Segment> = None;
    for id in idx.abschnitte_nahe(lat, lon, ringe(bis_km)) {
        let ab = idx.abschnitt(id);
        let mut merke = |km: f64, fl: f64, fo: f64| {
            if km <= bis_km && bester.as_ref().map_or(true, |b| km < b.km) {
                bester = Some(Segment {
                    km,
                    lat: fl,
                    lon: fo,
                    strasse: ab.strasse,
                });
            }
        };
        for w in ab.punkte.windows(2) {
            let (d, fl, fo) = punkt_zu_strecke_km((lat, lon), w[0], w[1]);
            merke(d, fl, fo);
        }
        if let [(fl, fo)] = ab.punkte[..] {
            merke(haversine_km(lat, lon, fl, fo), fl, fo);
        }
    }
    bester
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdaten::index;

    #[test]
    fn adresse_segment_nichts() {
        let i = index();
        let v = reverse(i, 54.32012, 10.11005, None);
        assert_eq!(
            (v.match_type, v.house_number.as_deref()),
            (Some("reverse_address"), Some("1"))
        );
        let v = reverse(i, 54.325, 10.14, None);
        assert_eq!(
            (v.match_type, v.street_name.as_deref(), v.house_number),
            (Some("street_segment"), Some("Bahnhofstraße"), None)
        );
        assert!(!reverse(i, 53.0, 9.0, None).exists);
    }

    #[test]
    fn eigene_obergrenze_gilt() {
        // 300 m neben der Bahnhofstraße, mit Grenze 0,1 km kein Treffer, mit 1 km einer
        let (lat, lon) = (54.325, 10.1437);
        assert!(!reverse(index(), lat, lon, Some(0.1)).exists);
        assert!(reverse(index(), lat, lon, Some(1.0)).exists);
    }
}
