use crate::validieren::Validierung;
use geo_core::{haversine_km, punkt_zu_strecke_km};
use geo_index::Index;

const HAUSNUMMER_KM: f64 = 0.2;
const STUFEN_KM: [f64; 3] = [0.1, 1.0, 5.0];

fn ringe(km: f64) -> i64 {
    ((km * 1000.0) / 190.0).ceil().max(1.0) as i64
}

/// Nächste Hausnummer bis 200 m, sonst nächster Straßenabschnitt (Fußpunkt) in den Stufen 0,1 / 1 / 5 km
/// (oder bis `max_km`, wenn angegeben). Kein Treffer: `exists = false`.
pub fn reverse(idx: &Index, lat: f64, lon: f64, max_km: Option<f64>) -> Validierung {
    let grenze = max_km.map_or(*STUFEN_KM.last().unwrap(), |m| m.clamp(0.01, 20.0));
    let adresse_km = HAUSNUMMER_KM.min(grenze.max(0.01)).max(if max_km.is_some() {
        grenze.min(HAUSNUMMER_KM)
    } else {
        HAUSNUMMER_KM
    });

    let nah = idx
        .adressen_nahe(lat, lon, ringe(adresse_km))
        .into_iter()
        .map(|i| idx.adresse(i))
        .map(|a| (haversine_km(lat, lon, a.lat, a.lon), a))
        .filter(|(d, _)| *d <= adresse_km)
        .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.id.cmp(&y.1.id)));
    if let Some((d, a)) = nah {
        let s = idx.strasse(a.strasse);
        return Validierung {
            exists: true,
            address_id: Some(a.id),
            street_name: Some(s.name),
            city: Some(s.ort),
            postal_code: a.plz.or(s.plz),
            house_number: Some(a.hausnummer),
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
        let mut bester: Option<(f64, f64, f64, u32)> = None;
        for id in idx.abschnitte_nahe(lat, lon, ringe(stufe)) {
            let ab = idx.abschnitt(id);
            for w in ab.punkte.windows(2) {
                let (d, fl, fo) = punkt_zu_strecke_km((lat, lon), w[0], w[1]);
                if d <= stufe && bester.map_or(true, |b| d < b.0) {
                    bester = Some((d, fl, fo, ab.strasse));
                }
            }
            if ab.punkte.len() == 1 {
                let d = haversine_km(lat, lon, ab.punkte[0].0, ab.punkte[0].1);
                if d <= stufe && bester.map_or(true, |b| d < b.0) {
                    bester = Some((d, ab.punkte[0].0, ab.punkte[0].1, ab.strasse));
                }
            }
        }
        if let Some((d, fl, fo, sid)) = bester {
            let s = idx.strasse(sid);
            return Validierung {
                exists: true,
                street_name: Some(s.name),
                city: Some(s.ort),
                postal_code: s.plz,
                latitude: Some(fl),
                longitude: Some(fo),
                distance_km: Some((d * 1000.0).round() / 1000.0),
                match_type: Some("street_segment"),
                ..Default::default()
            };
        }
    }
    Validierung::default()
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
