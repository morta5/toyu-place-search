//! Google-Polyline mit wählbarer Genauigkeit (Valhalla/OSRM: 6 Nachkommastellen, GraphHopper: 5).

/// Dekodiert nach `(lat, lon)`.
pub fn polyline_dekodieren(s: &str, praezision: u32) -> Vec<(f64, f64)> {
    let faktor = 10f64.powi(praezision as i32);
    let b = s.as_bytes();
    let (mut i, mut lat, mut lon) = (0usize, 0i64, 0i64);
    let mut aus = Vec::new();
    let zahl = |i: &mut usize| -> Option<i64> {
        let (mut ergebnis, mut schub) = (0i64, 0u32);
        loop {
            let c = i64::from(*b.get(*i)?) - 63;
            *i += 1;
            ergebnis |= (c & 0x1f) << schub;
            schub += 5;
            if c < 0x20 {
                break;
            }
            if schub > 60 {
                return None;
            }
        }
        Some(if ergebnis & 1 != 0 {
            !(ergebnis >> 1)
        } else {
            ergebnis >> 1
        })
    };
    while i < b.len() {
        let (Some(dla), Some(dlo)) = (zahl(&mut i), zahl(&mut i)) else {
            break;
        };
        lat += dla;
        lon += dlo;
        aus.push((lat as f64 / faktor, lon as f64 / faktor));
    }
    aus
}

pub fn polyline_kodieren(punkte: &[(f64, f64)], praezision: u32) -> String {
    let faktor = 10f64.powi(praezision as i32);
    let (mut vla, mut vlo, mut aus) = (0i64, 0i64, String::new());
    let schreibe = |wert: i64, aus: &mut String| {
        let mut v = if wert < 0 { !(wert << 1) } else { wert << 1 };
        while v >= 0x20 {
            aus.push((((v & 0x1f) | 0x20) as u8 + 63) as char);
            v >>= 5;
        }
        aus.push((v as u8 + 63) as char);
    };
    for (la, lo) in punkte {
        let (la, lo) = ((la * faktor).round() as i64, (lo * faktor).round() as i64);
        schreibe(la - vla, &mut aus);
        schreibe(lo - vlo, &mut aus);
        (vla, vlo) = (la, lo);
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_beispiel() {
        // Beispiel aus der Dokumentation des Formats
        let p = polyline_dekodieren("_p~iF~ps|U_ulLnnqC_mqNvxq`@", 5);
        assert_eq!(p, vec![(38.5, -120.2), (40.7, -120.95), (43.252, -126.453)]);
        assert_eq!(polyline_kodieren(&p, 5), "_p~iF~ps|U_ulLnnqC_mqNvxq`@");
    }

    #[test]
    fn rundreise_praezision_6_und_muell() {
        let p = vec![(54.321_234, 10.123_456), (54.321_300, 10.123_999), (54.3, 10.0)];
        assert_eq!(polyline_dekodieren(&polyline_kodieren(&p, 6), 6), p);
        assert!(polyline_dekodieren("", 5).is_empty());
        let _ = polyline_dekodieren("\u{7f}\u{7f}\u{7f}\u{7f}", 5); // darf nicht abstürzen
    }
}
