//! Prüfung eines neuen Index vor dem Umschalten (docs/02, 2.5 Schritt "validate"). Alle Schwellen sind Einstellungen;
//! die ersten Werte sind Vorschläge und werden nach den ersten echten Läufen gemessen und angepasst.

use geo_core::{normalisiere_hausnummer, normalisiere_kompakt, Land};
use geo_index::Index;
use geo_merge::Protokoll;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Schwellen {
    /// größte erlaubte Abweichung der Adressenzahl je Land zum aktiven Stand
    pub max_abweichung_land: f64,
    /// Länder mit weniger Adressen im aktiven Stand werden nicht verglichen (zu kleine Zahlen schwanken stark)
    pub min_alt_fuer_vergleich: u64,
    pub min_adressen: u64,
    pub min_strassen: u64,
    /// Länder, die mindestens eine Adresse haben müssen (Deutschlandlauf: alle 16)
    pub erwartete_laender: Vec<Land>,
    pub konflikt_warnung: f64,
    pub konflikt_fehler: f64,
    /// Mindestmengen für Orte von Interesse und Haltestellen (0 = nicht verlangt; der Lauf mit zHV verlangt Haltestellen)
    pub min_pois: u64,
    pub min_halte: u64,
    /// größte erlaubte Abweichung der Zahl der Orte von Interesse und Haltestellen zum aktiven Stand
    pub max_abweichung_ziele: f64,
    /// Rechteck (Breite von/bis, Länge von/bis), in dem alle Daten liegen müssen; ohne Angabe nur gültige Koordinaten
    pub gebiet: Option<(f64, f64, f64, f64)>,
}

impl Default for Schwellen {
    fn default() -> Self {
        Schwellen {
            max_abweichung_land: 0.03,
            min_alt_fuer_vergleich: 1000,
            min_adressen: 1,
            min_strassen: 1,
            erwartete_laender: vec![],
            konflikt_warnung: 0.02,
            konflikt_fehler: 0.10,
            min_pois: 0,
            min_halte: 0,
            max_abweichung_ziele: 0.10,
            gebiet: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Rauchtest {
    pub land: Option<String>,
    pub art: String,
    pub strasse: Option<String>,
    pub stadt: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

pub fn standard_rauchtests() -> Vec<Rauchtest> {
    serde_json::from_str(include_str!("../rauchtests.json")).expect("rauchtests.json ist gültig")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pruefung {
    pub name: String,
    pub ok: bool,
    /// Warnungen schlagen nicht fehl, werden aber gemeldet
    pub warnung: bool,
    pub soll: String,
    pub ist: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bericht {
    pub ok: bool,
    pub pruefungen: Vec<Pruefung>,
}

struct Sammler(Vec<Pruefung>);

impl Sammler {
    fn add(&mut self, name: &str, ok: bool, soll: impl ToString, ist: impl ToString) {
        self.0.push(Pruefung {
            name: name.into(),
            ok,
            warnung: false,
            soll: soll.to_string(),
            ist: ist.to_string(),
        });
    }
    fn warne(&mut self, name: &str, soll: impl ToString, ist: impl ToString) {
        self.0.push(Pruefung {
            name: name.into(),
            ok: true,
            warnung: true,
            soll: soll.to_string(),
            ist: ist.to_string(),
        });
    }
}

pub fn pruefe(
    neu: &Path,
    aktiv: Option<&Path>,
    s: &Schwellen,
    rauch: &[Rauchtest],
    merge: Option<&Protokoll>,
) -> Bericht {
    let mut b = Sammler(vec![]);
    let idx = match Index::open(neu) {
        Ok(i) => {
            b.add("struktur", true, "Index lesbar, Zähler stimmen", "ok");
            i
        }
        Err(e) => {
            b.add("struktur", false, "Index lesbar, Zähler stimmen", format!("{e:#}"));
            return Bericht {
                ok: false,
                pruefungen: b.0,
            };
        }
    };
    let m = &idx.meta;
    b.add(
        "mindestmenge_adressen",
        m.adressen >= s.min_adressen,
        format!(">= {}", s.min_adressen),
        m.adressen,
    );
    b.add(
        "mindestmenge_strassen",
        m.strassen >= s.min_strassen,
        format!(">= {}", s.min_strassen),
        m.strassen,
    );
    b.add(
        "mindestmenge_pois",
        m.pois >= s.min_pois,
        format!(">= {}", s.min_pois),
        m.pois,
    );
    b.add(
        "mindestmenge_halte",
        m.halte >= s.min_halte,
        format!(">= {}", s.min_halte),
        m.halte,
    );
    for l in &s.erwartete_laender {
        let n = m.adressen_je_land.get(l.kuerzel()).copied().unwrap_or(0);
        b.add(&format!("land_nicht_leer_{}", l.kuerzel()), n > 0, "> 0 Adressen", n);
    }

    // Mengenvergleich je Land zum aktiven Stand
    if let Some(Ok(alt)) = aktiv.map(Index::open) {
        for (land, &n_alt) in alt
            .meta
            .adressen_je_land
            .iter()
            .filter(|(_, n)| **n >= s.min_alt_fuer_vergleich)
        {
            let n_neu = m.adressen_je_land.get(land).copied().unwrap_or(0);
            let abw = (n_neu as f64 - n_alt as f64).abs() / n_alt as f64;
            b.add(
                &format!("menge_{land}"),
                abw <= s.max_abweichung_land,
                format!("±{:.1} % zu {n_alt}", s.max_abweichung_land * 100.0),
                format!(
                    "{n_neu} ({:+.2} %)",
                    (n_neu as f64 - n_alt as f64) / n_alt as f64 * 100.0
                ),
            );
        }
    }

    // Ziele: Orte von Interesse und Haltestellen gegen den aktiven Stand (nur wenn dieser welche hat und genug für einen Vergleich)
    if let Some(Ok(alt)) = aktiv.map(Index::open) {
        for (name, n_alt, n_neu, min) in [
            ("pois", alt.meta.pois, m.pois, 1000u64),
            ("halte", alt.meta.halte, m.halte, 100u64),
        ] {
            if n_alt >= min {
                let abw = (n_neu as f64 - n_alt as f64).abs() / n_alt as f64;
                b.add(
                    &format!("menge_{name}"),
                    abw <= s.max_abweichung_ziele,
                    format!("±{:.0} % zu {n_alt}", s.max_abweichung_ziele * 100.0),
                    format!(
                        "{n_neu} ({:+.2} %)",
                        (n_neu as f64 - n_alt as f64) / n_alt as f64 * 100.0
                    ),
                );
            }
        }
    }

    // Konflikte amtlich/OSM je Land
    if let Some(p) = merge {
        for (land, z) in p.je_land.iter().filter(|(_, z)| z.beide > 0) {
            let anteil = z.konflikte as f64 / z.beide as f64;
            if anteil > s.konflikt_fehler {
                b.add(
                    &format!("konflikte_{land}"),
                    false,
                    format!("<= {:.0} %", s.konflikt_fehler * 100.0),
                    format!("{:.2} %", anteil * 100.0),
                );
            } else if anteil > s.konflikt_warnung {
                b.warne(
                    &format!("konflikte_{land}"),
                    format!("<= {:.0} %", s.konflikt_warnung * 100.0),
                    format!("{:.2} %", anteil * 100.0),
                );
            }
        }
    }

    // Datenmuster
    let g = s.gebiet.unwrap_or((-90.0, 90.0, -180.0, 180.0));
    let im_gebiet = |lat: f64, lon: f64| (g.0..=g.1).contains(&lat) && (g.2..=g.3).contains(&lon);
    let (mut ausserhalb, mut doppelt, mut ohne_ort) = (0u64, 0u64, 0u64);
    let mut vorher: Option<(u32, String)> = None;
    for i in 0..idx.anzahl_adressen() {
        let a = idx.adresse(i);
        if !im_gebiet(a.lat, a.lon) {
            ausserhalb += 1;
        }
        let schluessel = (a.strasse, normalisiere_hausnummer(&a.hausnummer));
        if vorher.as_ref() == Some(&schluessel) {
            doppelt += 1;
        }
        vorher = Some(schluessel);
    }
    for i in 0..idx.anzahl_strassen() {
        let st = idx.strasse(i);
        if st.ort.is_empty() || !im_gebiet(st.lat, st.lon) {
            ohne_ort += 1;
        }
    }
    b.add(
        "muster_koordinaten_im_gebiet",
        ausserhalb == 0,
        "0 Adressen außerhalb",
        ausserhalb,
    );
    // Gleichnamige Straßen im selben Ort, die näher als der Clusterradius liegen, ergeben legitime Doppelte (z. B. zwei Ortsteile):
    // Warnung bis 0,1 % der Adressen, darüber Fehler (Hinweis auf einen Fehler in der Zusammenführung).
    let anteil = doppelt as f64 / f64::from(idx.anzahl_adressen().max(1));
    if doppelt > 0 && anteil <= 0.001 {
        b.warne(
            "muster_doppelte_schluessel",
            "<= 0,1 % doppelte (Straße, Nummer)",
            format!("{doppelt} ({:.4} %)", anteil * 100.0),
        );
    } else {
        b.add(
            "muster_keine_doppelten_schluessel",
            doppelt == 0,
            "0 doppelte (Straße, Nummer)",
            doppelt,
        );
    }
    b.add(
        "muster_strasse_hat_ort_und_liegt_im_gebiet",
        ohne_ort == 0,
        "0 Straßen ohne Ort oder außerhalb",
        ohne_ort,
    );

    // Rauchtests: nur Länder, die im Index vorkommen
    for t in rauch {
        let land = t.land.as_deref().unwrap_or("?");
        if t.land.is_some() && m.adressen_je_land.get(land).copied().unwrap_or(0) == 0 {
            continue;
        }
        let stadt = normalisiere_kompakt(&t.stadt);
        let (name, ok, ist) = match t.art.as_str() {
            "strasse" => {
                let q = t.strasse.clone().unwrap_or_default();
                let r = geo_suche::autocomplete(
                    &idx,
                    &geo_suche::AutoAnfrage {
                        query: q.clone(),
                        city: Some(t.stadt.clone()),
                        limit: 5,
                        ..Default::default()
                    },
                );
                let ok = r
                    .iter()
                    .any(|x| normalisiere_kompakt(&x.strasse.name) == normalisiere_kompakt(&q));
                (
                    format!("rauch_strasse_{}_{}", land, normalisiere_kompakt(&q)),
                    ok,
                    format!("{} Treffer", r.len()),
                )
            }
            "reverse" => {
                let v = geo_suche::reverse(&idx, t.lat.unwrap_or(0.0), t.lon.unwrap_or(0.0), None);
                let ok = v.exists && v.city.as_deref().map(normalisiere_kompakt).as_deref() == Some(stadt.as_str());
                (
                    format!("rauch_reverse_{land}_{stadt}"),
                    ok,
                    v.city.unwrap_or_else(|| "kein Treffer".into()),
                )
            }
            // Ort von Interesse oder Haltestelle in der einheitlichen Suche (nur, wenn der Index solche enthält)
            art @ ("halt" | "poi") => {
                let (soll_art, vorhanden) = if art == "halt" {
                    (geo_core::ZielArt::Halt, m.halte)
                } else {
                    (geo_core::ZielArt::Poi, m.pois)
                };
                if vorhanden == 0 {
                    continue;
                }
                let q = t.strasse.clone().unwrap_or_default();
                let r = geo_suche::suche(
                    &idx,
                    &geo_suche::SuchAnfrage {
                        query: q.clone(),
                        lat: t.lat,
                        lon: t.lon,
                        limit: 5,
                        ..Default::default()
                    },
                );
                let ok = r.iter().any(|f| match &f.gegenstand {
                    geo_suche::Gegenstand::Ziel(z) => {
                        z.art == soll_art
                            && z.ort.as_deref().map(normalisiere_kompakt).as_deref() == Some(stadt.as_str())
                    }
                    _ => false,
                });
                (
                    format!("rauch_{art}_{}_{}", land, normalisiere_kompakt(&q)),
                    ok,
                    format!("{} Treffer", r.len()),
                )
            }
            andere => (format!("rauch_unbekannt_{andere}"), false, "unbekannte Art".into()),
        };
        b.add(&name, ok, "erwarteter Treffer", ist);
    }
    b.warne(
        "routing_pruefung",
        "feste Routenpaare gegen neue Kacheln (M4)",
        "übersprungen, Routing noch nicht angebunden",
    );

    let ok = b.0.iter().all(|p| p.ok);
    Bericht { ok, pruefungen: b.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gebiet_ist_einstellbar() {
        let d = tempfile::tempdir().unwrap();
        geo_bau::teststadt_bauen(d.path()).unwrap();
        let index = d.path().join("index");
        let gebiet = |s: &Schwellen| {
            pruefe(&index, None, s, &[], None)
                .pruefungen
                .into_iter()
                .find(|p| p.name == "muster_koordinaten_im_gebiet")
                .unwrap()
                .ok
        };
        assert!(gebiet(&Schwellen::default()), "ohne Angabe: die ganze Erde");
        assert!(!gebiet(&Schwellen {
            gebiet: Some((0.0, 1.0, 0.0, 1.0)),
            ..Default::default()
        }));
    }
}
