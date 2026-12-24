//! Flächen aus Grenzrelationen: Ringe aus Wegen zusammensetzen, Punkt-in-Fläche über ein grobes Gitter.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlaechenArt {
    /// Verwaltungsebene 8
    Gemeinde,
    /// Verwaltungsebene 6 (Kreis, kreisfreie Stadt; Stadtgemeinden von Bremen)
    Kreis,
    /// Verwaltungsebene 4 (Bundesland)
    Land,
    /// Verwaltungsebene 7 (Ortsebene in manchen Ländern)
    Gemeindeteil,
    /// Verwaltungsebene 2 mit ISO-3166-1-Kennung; der Name ist "KENNUNG|Name"
    Staat,
    Plz,
}

#[derive(Clone, Debug)]
pub struct Flaeche {
    pub art: FlaechenArt,
    pub name: String,
    pub bbox: (f64, f64, f64, f64), // lat_min, lon_min, lat_max, lon_max
    /// geschlossene Außenringe (Rolle `outer` oder ohne Rolle); ein Punkt liegt drin, wenn er in **irgendeinem** Außenring liegt
    pub ringe: Vec<Vec<(f64, f64)>>,
    /// Innenringe (Rolle `inner`); ein Punkt darin gehört nicht zur Fläche
    pub loecher: Vec<Vec<(f64, f64)>>,
}

const ZELLE: f64 = 0.1;

#[derive(Default)]
pub struct FlaechenIndex {
    flaechen: Vec<Flaeche>,
    gitter: HashMap<(i32, i32), Vec<u32>>,
}

fn zelle(lat: f64, lon: f64) -> (i32, i32) {
    ((lat / ZELLE).floor() as i32, (lon / ZELLE).floor() as i32)
}

impl FlaechenIndex {
    pub fn neu(flaechen: Vec<Flaeche>) -> Self {
        let mut gitter: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, f) in flaechen.iter().enumerate() {
            let (a, b) = (zelle(f.bbox.0, f.bbox.1), zelle(f.bbox.2, f.bbox.3));
            for la in a.0..=b.0 {
                for lo in a.1..=b.1 {
                    gitter.entry((la, lo)).or_default().push(i as u32);
                }
            }
        }
        FlaechenIndex { flaechen, gitter }
    }

    pub fn len(&self) -> usize {
        self.flaechen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.flaechen.is_empty()
    }

    /// Kleinste Fläche der Art, die den Punkt enthält (kleinste Bounding-Box als Näherung bei Überlappung).
    pub fn finde(&self, art: FlaechenArt, lat: f64, lon: f64) -> Option<&Flaeche> {
        let kandidaten = self.gitter.get(&zelle(lat, lon))?;
        kandidaten
            .iter()
            .map(|&i| &self.flaechen[i as usize])
            .filter(|f| f.art == art && lat >= f.bbox.0 && lat <= f.bbox.2 && lon >= f.bbox.1 && lon <= f.bbox.3)
            .filter(|f| enthaelt(f, lat, lon))
            .min_by(|a, b| {
                let ga = (a.bbox.2 - a.bbox.0) * (a.bbox.3 - a.bbox.1);
                let gb = (b.bbox.2 - b.bbox.0) * (b.bbox.3 - b.bbox.1);
                ga.total_cmp(&gb)
            })
    }
}

fn im_ring(ring: &[(f64, f64)], lat: f64, lon: f64) -> bool {
    let mut innen = false;
    let mut j = ring.len().wrapping_sub(1);
    for i in 0..ring.len() {
        let (yi, xi) = ring[i];
        let (yj, xj) = ring[j];
        if (yi > lat) != (yj > lat) && lon < (xj - xi) * (lat - yi) / (yj - yi) + xi {
            innen = !innen;
        }
        j = i;
    }
    innen
}

/// Jeder Ring wird für sich geprüft (Gerade-Ungerade je Ring). Überlappende oder doppelte Außenringe (unvollständige Auszüge, Wege,
/// die in zwei Ringen vorkommen) kippen damit nicht die Zuordnung, wie es bei einer Zählung über alle Ringe gemeinsam geschähe.
fn enthaelt(f: &Flaeche, lat: f64, lon: f64) -> bool {
    f.ringe.iter().any(|r| im_ring(r, lat, lon)) && !f.loecher.iter().any(|r| im_ring(r, lat, lon))
}

/// Größte Lücke (Grad, grob 15 km), die beim Zusammensetzen eines Rings geradlinig geschlossen wird, und Mindestlänge der Kette.
const LUECKE_MAX_GRAD: f64 = 0.15;
const LUECKE_MIN_PUNKTE: usize = 100;

/// Setzt Wegstücke (jeweils Punktfolgen) zu geschlossenen Ringen zusammen. Nicht schließbare Reste werden verworfen.
pub fn ringe_bauen(mut stuecke: Vec<Vec<(f64, f64)>>) -> Vec<Vec<(f64, f64)>> {
    let mut ringe = Vec::new();
    stuecke.retain(|s| s.len() >= 2);
    while let Some(mut ring) = stuecke.pop() {
        // vorwärts anhängen; läuft die Kette tot (offene Kette), einmal umdrehen und von der anderen Seite weiterführen
        let mut umgedreht = false;
        loop {
            if ring.first() == ring.last() && ring.len() >= 4 {
                ringe.push(ring);
                break;
            }
            let ende = *ring.last().unwrap();
            let Some(pos) = stuecke.iter().position(|s| s[0] == ende || *s.last().unwrap() == ende) else {
                if !umgedreht {
                    ring.reverse();
                    umgedreht = true;
                    continue;
                }
                // Lücke (ein Weg der Grenze fehlt im Auszug): eine lange Kette, deren Enden nah beieinander liegen, wird geradlinig
                // geschlossen. Kurze Reste und Ketten mit weit entfernten Enden (am Auszugsrand abgeschnitten) bleiben verworfen.
                let (a, b) = (ring[0], ende);
                if ring.len() >= LUECKE_MIN_PUNKTE
                    && (a.0 - b.0).abs() <= LUECKE_MAX_GRAD
                    && (a.1 - b.1).abs() <= LUECKE_MAX_GRAD
                {
                    ring.push(a);
                    ringe.push(ring);
                }
                break;
            };
            let mut s = stuecke.swap_remove(pos);
            if s[0] != ende {
                s.reverse();
            }
            ring.extend(s.into_iter().skip(1));
        }
    }
    ringe
}

pub fn flaeche_aus_ringen(
    art: FlaechenArt,
    name: String,
    ringe: Vec<Vec<(f64, f64)>>,
    loecher: Vec<Vec<(f64, f64)>>,
) -> Option<Flaeche> {
    if ringe.is_empty() {
        return None;
    }
    let (mut b0, mut b1, mut b2, mut b3) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(la, lo) in ringe.iter().flatten() {
        b0 = b0.min(la);
        b1 = b1.min(lo);
        b2 = b2.max(la);
        b3 = b3.max(lo);
    }
    Some(Flaeche {
        art,
        name,
        bbox: (b0, b1, b2, b3),
        ringe,
        loecher,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_aus_vier_stuecken_in_beliebiger_richtung() {
        let s = vec![
            vec![(0.0, 0.0), (0.0, 1.0)],
            vec![(1.0, 1.0), (0.0, 1.0)], // umgekehrt
            vec![(1.0, 1.0), (1.0, 0.0)],
            vec![(1.0, 0.0), (0.0, 0.0)],
        ];
        let r = ringe_bauen(s);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].len(), 5);
    }

    #[test]
    fn kleine_luecke_in_langer_kette_wird_geschlossen_grosse_oder_kurze_nicht() {
        let kette = |n: usize, breite: f64| -> Vec<Vec<(f64, f64)>> {
            // Halbkreis-artige offene Kette mit n Punkten, Enden `breite` Grad auseinander
            vec![(0..n)
                .map(|i| (54.0 + (i as f64) * 1e-5, 10.0 + breite * (i as f64 / n as f64)))
                .collect()]
        };
        let r = ringe_bauen(kette(200, 0.1));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].first(), r[0].last(), "geschlossen");
        assert!(
            ringe_bauen(kette(200, 0.5)).is_empty(),
            "Enden zu weit auseinander: am Auszugsrand abgeschnitten"
        );
        assert!(ringe_bauen(kette(20, 0.05)).is_empty(), "kurzer Rest bleibt verworfen");
    }

    #[test]
    fn offene_kette_wird_von_beiden_seiten_zusammengesetzt() {
        // Startstück liegt in der Mitte einer Kette mit Lücke: Vorwärtslauf allein ließe den Anfang liegen
        let weg = |a: usize, b: usize| -> Vec<(f64, f64)> {
            (a..=b)
                .map(|i| (54.0 + i as f64 * 1e-4, 10.0 + (i as f64 * 0.003).sin() * 0.01))
                .collect()
        };
        let stuecke = vec![weg(0, 60), weg(60, 130), weg(130, 200), weg(200, 260)];
        // zuletzt eingefügt = zuerst genommen: ein Stück aus der Mitte
        let mut s = stuecke.clone();
        s.swap(1, 3);
        let r = ringe_bauen(s);
        assert_eq!(r.len(), 1);
        assert!(r[0].len() >= 260, "alle Stücke in einem Ring: {}", r[0].len());
    }

    #[test]
    fn offener_rest_wird_verworfen() {
        assert!(ringe_bauen(vec![vec![(0.0, 0.0), (0.0, 1.0)]]).is_empty());
    }

    #[test]
    fn punkt_in_flaeche_mit_loch_und_kleinste_gewinnt() {
        let quadrat = |a: f64, b: f64| vec![(a, a), (a, b), (b, b), (b, a), (a, a)];
        let gross = flaeche_aus_ringen(
            FlaechenArt::Gemeinde,
            "Gross".into(),
            vec![quadrat(54.0, 54.09)],
            vec![quadrat(54.03, 54.05)],
        )
        .unwrap();
        let klein = flaeche_aus_ringen(
            FlaechenArt::Gemeinde,
            "Klein".into(),
            vec![quadrat(54.03, 54.05)],
            vec![],
        )
        .unwrap();
        let idx = FlaechenIndex::neu(vec![gross, klein]);
        assert_eq!(idx.finde(FlaechenArt::Gemeinde, 54.01, 54.01).unwrap().name, "Gross");
        assert_eq!(idx.finde(FlaechenArt::Gemeinde, 54.04, 54.04).unwrap().name, "Klein");
        assert!(idx.finde(FlaechenArt::Gemeinde, 55.0, 54.01).is_none());
        assert!(idx.finde(FlaechenArt::Plz, 54.01, 54.01).is_none());
    }

    #[test]
    fn doppelte_oder_ueberlappende_aussenringe_kippen_die_zuordnung_nicht() {
        // Sachsen-Anhalt im Geofabrik-Auszug: 13 geschlossene Ringe, Wege kommen mehrfach vor; nach der alten Zählung über alle
        // Ringe lagen fast alle Punkte "außerhalb"
        let quadrat = |a: f64, b: f64| vec![(a, a), (a, b), (b, b), (b, a), (a, a)];
        let f = flaeche_aus_ringen(
            FlaechenArt::Land,
            "L".into(),
            vec![quadrat(0.0, 10.0), quadrat(0.0, 10.0), quadrat(2.0, 6.0)],
            vec![],
        )
        .unwrap();
        let idx = FlaechenIndex::neu(vec![f]);
        assert!(idx.finde(FlaechenArt::Land, 1.0, 1.0).is_some());
        assert!(
            idx.finde(FlaechenArt::Land, 4.0, 4.0).is_some(),
            "im doppelten und im überlappenden Ring zugleich"
        );
        assert!(idx.finde(FlaechenArt::Land, 11.0, 1.0).is_none());
    }
}
