//! Gemeldete Vollsperrungen: jede Route meidet sie, auch ohne Verkehr (Preis, Vorlauf) und auf der kürzesten Strecke.
//! Valhalla rechnet neu mit `exclude_locations`, bis die Route die Stelle nicht mehr in gesperrter Richtung befährt.

/// `peilung`: gesperrte Fahrtrichtung in Grad, negativ = beide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sperre {
    pub lat: f64,
    pub lon: f64,
    pub peilung: f64,
}

pub const NAH_M: f64 = 15.0;
pub const AM_ENDE_M: f64 = 30.0;
const WINKEL: f64 = 60.0;
const M_JE_GRAD: f64 = 111_320.0;

fn abstand(s: &Sperre, a: (f64, f64), b: (f64, f64)) -> f64 {
    let kx = M_JE_GRAD * s.lat.to_radians().cos();
    let (ax, ay) = ((a.1 - s.lon) * kx, (a.0 - s.lat) * M_JE_GRAD);
    let (ex, ey) = ((b.1 - a.1) * kx, (b.0 - a.0) * M_JE_GRAD);
    let n = ex * ex + ey * ey;
    let u = if n == 0.0 {
        0.0
    } else {
        (-(ax * ex + ay * ey) / n).clamp(0.0, 1.0)
    };
    (ax + u * ex).hypot(ay + u * ey)
}

/// Start oder Ziel an der Sperrung: sie ist nicht zu umfahren.
pub fn am_ende(s: &Sperre, punkte: &[(f64, f64)]) -> bool {
    punkte.iter().any(|&p| abstand(s, p, p) <= AM_ENDE_M)
}

/// `linie`: (lat, lon).
pub fn befaehrt(linie: &[(f64, f64)], s: &Sperre) -> bool {
    linie.windows(2).any(|w| {
        let (a, b) = (w[0], w[1]);
        let peilung = ((b.1 - a.1) * a.0.to_radians().cos()).atan2(b.0 - a.0).to_degrees();
        abstand(s, a, b) <= NAH_M
            && (s.peilung < 0.0 || ((peilung - s.peilung + 540.0).rem_euclid(360.0) - 180.0).abs() <= WINKEL)
    })
}
