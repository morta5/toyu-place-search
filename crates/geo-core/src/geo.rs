//! Geodäsie: Abstände, Punkt-zu-Strecke, Deutschland-Rechteck.

const ERDRADIUS_KM: f64 = 6371.0;

pub fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dlat = p2 - p1;
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * a.sqrt().asin() * ERDRADIUS_KM
}

/// Grobes Rechteck um Deutschland (Eingabeprüfung, kein Grenzverlauf).
pub fn in_deutschland(lat: f64, lon: f64) -> bool {
    lat.is_finite() && lon.is_finite() && (47.0..=55.2).contains(&lat) && (5.5..=15.2).contains(&lon)
}

/// Kürzester Abstand (km) eines Punktes zu einer Strecke und Fußpunkt `(abstand, lat, lon)`.
pub fn punkt_zu_strecke_km(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> (f64, f64, f64) {
    let cos = ((p.0 + a.0 + b.0) / 3.0).to_radians().cos();
    let (px, py, ax, ay, bx, by) = (p.1 * cos, p.0, a.1 * cos, a.0, b.1 * cos, b.0);
    let (abx, aby) = (bx - ax, by - ay);
    let l2 = abx * abx + aby * aby;
    if l2 < 1e-12 {
        return (haversine_km(p.0, p.1, a.0, a.1), a.0, a.1);
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / l2).clamp(0.0, 1.0);
    let lat = ay + t * aby;
    let lon = if cos.abs() > 1e-6 { (ax + t * abx) / cos } else { p.1 };
    (haversine_km(p.0, p.1, lat, lon), lat, lon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kiel_hamburg() {
        let d = haversine_km(54.3233, 10.1228, 53.5511, 9.9937);
        assert!((d - 86.0).abs() < 3.0, "{d}");
    }

    #[test]
    fn fusspunkt_auf_strecke() {
        let (d, lat, _) = punkt_zu_strecke_km((54.0010, 10.0), (54.0, 9.99), (54.0, 10.01));
        assert!((d - 0.111).abs() < 0.01, "{d}");
        assert!((lat - 54.0).abs() < 1e-9);
    }

    #[test]
    fn strecke_ist_punkt() {
        let (d, _, _) = punkt_zu_strecke_km((54.0, 10.0), (54.0, 10.0), (54.0, 10.0));
        assert!(d < 1e-9);
    }

    #[test]
    fn deutschland_rechteck() {
        assert!(in_deutschland(54.3, 10.1));
        assert!(!in_deutschland(48.85, 2.35));
        assert!(!in_deutschland(f64::NAN, 10.0));
    }
}
