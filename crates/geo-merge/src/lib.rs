//! Zusammenführung amtlicher und OSM-Daten zum Endbestand mit Herkunft je Adresse.
//!
//! Regeln (docs/02, Abschnitt 2.4), je Feld:
//! - Existenz einer Hausnummer: Vereinigung beider Quellen.
//! - Koordinate, Schreibweise der Straße und der Nummer, Ort: amtlich vor OSM.
//! - PLZ: amtlich, dann OSM (`addr:postcode`, PLZ-Fläche), dann häufigste PLZ der Straße (Kennzeichen "abgeleitet").
//! - Weichen Koordinaten um mehr als `KONFLIKT_M` Meter oder PLZ voneinander ab: bleibt amtlich, Kennzeichen Konflikt.
//! - Zuordnung: Straße (normalisiert) + Hausnummer (normalisiert); bei gleichem Schlüssel gewinnt der Treffer in derselben
//!   Gemeinde, sonst der nächste innerhalb `MATCH_RADIUS_M`; sonst bleibt es ein eigener Datensatz (kein Raten).

use geo_core::{
    haversine_km, normalisiere_hausnummer, normalisiere_kompakt, normalisiere_strasse, Herkunft, Kandidat, Land,
};
use geo_osm::Segment;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

pub const KONFLIKT_M: f64 = 50.0;
pub const MATCH_RADIUS_M: f64 = 150.0;
/// Gleichnamige Orte ("Hohenfelde") gibt es mehrfach im Land: auch bei gleichem Ortsnamen muss die Adresse nah sein.
pub const MATCH_RADIUS_GLEICHER_ORT_M: f64 = 2000.0;
/// Gleichnamige Straßen im gleichnamigen Ort ("Dorfstraße" in zwei Orten namens "Hohenfelde") werden getrennt, wenn sie weiter
/// als dies von der bisherigen Straßenmitte entfernt liegen.
pub const STRASSEN_CLUSTER_KM: f64 = 5.0;

#[derive(Clone, Debug)]
pub struct Strasse {
    pub name: String,
    pub ort: String,
    pub plz: Option<String>,
    pub aliase: Vec<String>,
    pub lat: f64,
    pub lon: f64,
    pub land: Option<Land>,
    /// Nummer in `Meta::staaten` (ab 1); 0 = der eine Staat des Bestands
    pub staat: u16,
}

#[derive(Clone, Debug)]
pub struct Adresse {
    pub strasse: u32,
    pub hausnummer: String,
    pub plz: Option<Arc<str>>,
    pub lat: f64,
    pub lon: f64,
    pub herkunft: Herkunft,
    pub land: Option<Land>,
    pub staat: u16,
}

#[derive(Clone, Debug)]
pub struct Abschnitt {
    pub strasse: u32,
    pub way_id: i64,
    pub highway: String,
    pub maxspeed: Option<u16>,
    pub maxspeed_vor: Option<u16>,
    pub maxspeed_zurueck: Option<u16>,
    pub einbahn: geo_core::Einbahn,
    pub oeffentlich: bool,
    pub punkte: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Konflikt {
    pub anschrift: String,
    pub abstand_m: f64,
    pub art: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LandZaehler {
    pub adressen: u64,
    pub nur_amtlich: u64,
    pub nur_osm: u64,
    pub beide: u64,
    pub konflikte: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Protokoll {
    pub amtlich_gelesen: u64,
    pub amtlich_doppelt: u64,
    pub osm_gelesen: u64,
    pub osm_doppelt: u64,
    pub strassen_ohne_ort_verworfen: u64,
    pub plz_abgeleitet: u64,
    pub je_land: BTreeMap<String, LandZaehler>,
    /// die größten Abweichungen (höchstens 100)
    pub konflikte: Vec<Konflikt>,
}

impl Protokoll {
    /// Fügt das Protokoll eines weiteren Landes hinzu (Zähler addiert, Konflikte: die größten 100 bleiben).
    pub fn addiere(&mut self, o: Protokoll) {
        self.amtlich_gelesen += o.amtlich_gelesen;
        self.amtlich_doppelt += o.amtlich_doppelt;
        self.osm_gelesen += o.osm_gelesen;
        self.osm_doppelt += o.osm_doppelt;
        self.strassen_ohne_ort_verworfen += o.strassen_ohne_ort_verworfen;
        self.plz_abgeleitet += o.plz_abgeleitet;
        for (land, z) in o.je_land {
            let e = self.je_land.entry(land).or_default();
            e.adressen += z.adressen;
            e.nur_amtlich += z.nur_amtlich;
            e.nur_osm += z.nur_osm;
            e.beide += z.beide;
            e.konflikte += z.konflikte;
        }
        self.konflikte.extend(o.konflikte);
        self.konflikte.sort_by(|a, b| b.abstand_m.total_cmp(&a.abstand_m));
        self.konflikte.truncate(100);
    }
}

pub struct Bestand {
    pub strassen: Vec<Strasse>,
    pub adressen: Vec<Adresse>,
    pub abschnitte: Vec<Abschnitt>,
    /// Orte von Interesse und Haltestellen (kommen nicht aus der Zusammenführung, der Bau hängt sie an)
    pub ziele: Vec<geo_core::Ziel>,
    pub protokoll: Protokoll,
}

type StrassenSchluessel = (String, String);

fn strassen_schluessel(strasse: &str, ort: &str) -> StrassenSchluessel {
    (
        normalisiere_strasse(strasse).replace(' ', ""),
        normalisiere_kompakt(ort),
    )
}

struct Roh {
    name: String,
    ort: String,
    amtlich_name: bool,
    aliase: Vec<String>,
    plz_zaehler: HashMap<String, u32>,
    lat_sum: f64,
    lon_sum: f64,
    n: u32,
    land: Option<Land>,
    staat: u16,
}

impl Roh {
    fn neu(name: &str, ort: &str, amtlich: bool) -> Self {
        Roh {
            name: name.into(),
            ort: ort.into(),
            amtlich_name: amtlich,
            aliase: vec![],
            plz_zaehler: HashMap::new(),
            lat_sum: 0.0,
            lon_sum: 0.0,
            n: 0,
            land: None,
            staat: 0,
        }
    }

    fn namen(&mut self, name: &str, amtlich: bool) {
        if name != self.name {
            if amtlich && !self.amtlich_name {
                let alt = std::mem::replace(&mut self.name, name.into());
                self.aliase.push(alt);
                self.amtlich_name = true;
            } else if !self.aliase.iter().any(|a| a == name) {
                self.aliase.push(name.into());
            }
        } else if amtlich {
            self.amtlich_name = true;
        }
    }

    fn punkt(&mut self, lat: f64, lon: f64, plz: Option<&str>, land: Option<Land>, staat: u16) {
        if self.staat == 0 {
            self.staat = staat;
        }
        self.lat_sum += lat;
        self.lon_sum += lon;
        self.n += 1;
        if let Some(p) = plz {
            *self.plz_zaehler.entry(p.into()).or_default() += 1;
        }
        self.land = self.land.or(land);
    }
}

fn abstand_m(a: &Kandidat, b: &Kandidat) -> f64 {
    haversine_km(a.lat, a.lon, b.lat, b.lon) * 1000.0
}

struct Verschmolzen {
    strasse: Arc<str>,
    ort: Arc<str>,
    amtlich: bool,
    nummer: String,
    plz: Option<Arc<str>>,
    lat: f64,
    lon: f64,
    herkunft: u8,
    land: Option<Land>,
    staat: u16,
}

pub fn zusammenfuehren(amtlich: Vec<Kandidat>, osm: Vec<Kandidat>, segmente: Vec<Segment>) -> Bestand {
    let mut p = Protokoll {
        amtlich_gelesen: amtlich.len() as u64,
        osm_gelesen: osm.len() as u64,
        ..Default::default()
    };

    // Doppelte innerhalb einer Quelle entfernen (erste gewinnt, Reihenfolge der Quelle ist stabil)
    let dedup = |liste: Vec<Kandidat>, zaehler: &mut u64| -> Vec<Kandidat> {
        let mut gesehen = std::collections::HashSet::new();
        liste
            .into_iter()
            .filter(|k| {
                let ok = gesehen.insert((
                    normalisiere_strasse(&k.strasse),
                    normalisiere_hausnummer(&k.hausnummer),
                    normalisiere_kompakt(k.ort.as_deref().unwrap_or("")),
                ));
                if !ok {
                    *zaehler += 1;
                }
                ok
            })
            .collect()
    };
    let amtlich = dedup(amtlich, &mut p.amtlich_doppelt);
    let osm = dedup(osm, &mut p.osm_doppelt);

    // OSM nach (Straße, Nummer) indizieren
    let mut osm_index: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, k) in osm.iter().enumerate() {
        osm_index
            .entry((
                normalisiere_strasse(&k.strasse).replace(' ', ""),
                normalisiere_hausnummer(&k.hausnummer),
            ))
            .or_default()
            .push(i);
    }
    let mut osm_vergeben = vec![false; osm.len()];
    let mut verschmolzen: Vec<Verschmolzen> = Vec::with_capacity(amtlich.len() + osm.len());
    let mut konflikte: Vec<Konflikt> = Vec::new();
    let mut je_land: BTreeMap<String, LandZaehler> = BTreeMap::new();
    let mut zaehle = |land: Option<Land>, f: &dyn Fn(&mut LandZaehler)| {
        f(je_land.entry(land.map_or("?", Land::kuerzel).to_string()).or_default());
    };

    for a in &amtlich {
        let ort = a.ort.clone().unwrap_or_default();
        let schluessel = (
            normalisiere_strasse(&a.strasse).replace(' ', ""),
            normalisiere_hausnummer(&a.hausnummer),
        );
        let treffer = osm_index.get(&schluessel).and_then(|kand| {
            let frei = kand.iter().copied().filter(|&i| !osm_vergeben[i]);
            let gleiche_stadt = frei
                .clone()
                .filter(|&i| normalisiere_kompakt(osm[i].ort.as_deref().unwrap_or("")) == normalisiere_kompakt(&ort))
                .map(|i| (i, abstand_m(a, &osm[i])))
                .filter(|(_, d)| *d <= MATCH_RADIUS_GLEICHER_ORT_M)
                .min_by(|x, y| x.1.total_cmp(&y.1))
                .map(|x| x.0);
            gleiche_stadt.or_else(|| {
                frei.map(|i| (i, abstand_m(a, &osm[i])))
                    .filter(|(_, d)| *d <= MATCH_RADIUS_M)
                    .min_by(|x, y| x.1.total_cmp(&y.1))
                    .map(|x| x.0)
            })
        });
        let mut v = Verschmolzen {
            strasse: a.strasse.clone(),
            ort: ort.clone(),
            amtlich: true,
            nummer: a.hausnummer.clone(),
            plz: a.plz.clone(),
            lat: a.lat,
            lon: a.lon,
            herkunft: Herkunft::AMTLICH,
            land: a.land,
            staat: a.staat,
        };
        if let Some(i) = treffer {
            osm_vergeben[i] = true;
            let o = &osm[i];
            v.herkunft |= Herkunft::OSM;
            v.land = v.land.or(o.land);
            v.staat = o.staat;
            let d = abstand_m(a, o);
            let plz_verschieden = matches!((&a.plz, &o.plz), (Some(x), Some(y)) if x != y);
            if v.plz.is_none() {
                v.plz = o.plz.clone();
            }
            if d > KONFLIKT_M || plz_verschieden {
                v.herkunft |= Herkunft::KONFLIKT;
                let art = if d > KONFLIKT_M { "koordinate" } else { "plz" };
                konflikte.push(Konflikt {
                    anschrift: format!("{} {}, {}", a.strasse, a.hausnummer, ort),
                    abstand_m: (d * 10.0).round() / 10.0,
                    art: art.into(),
                });
                zaehle(v.land, &|z| z.konflikte += 1);
            }
            zaehle(v.land, &|z| z.beide += 1);
        } else {
            zaehle(v.land, &|z| z.nur_amtlich += 1);
        }
        zaehle(v.land, &|z| z.adressen += 1);
        verschmolzen.push(v);
    }
    for (i, o) in osm.iter().enumerate() {
        if osm_vergeben[i] {
            continue;
        }
        zaehle(o.land, &|z| {
            z.nur_osm += 1;
            z.adressen += 1;
        });
        verschmolzen.push(Verschmolzen {
            strasse: o.strasse.clone(),
            ort: o.ort.clone().unwrap_or_default(),
            amtlich: false,
            nummer: o.hausnummer.clone(),
            plz: o.plz.clone(),
            lat: o.lat,
            lon: o.lon,
            herkunft: Herkunft::OSM,
            land: o.land,
            staat: o.staat,
        });
    }
    // die Eingaben stecken jetzt in `verschmolzen`: freigeben, bevor Straßen und Adressen aufgebaut werden
    drop((amtlich, osm, osm_index, osm_vergeben));
    konflikte.sort_by(|a, b| b.abstand_m.total_cmp(&a.abstand_m));
    konflikte.truncate(100);
    p.konflikte = konflikte;
    p.je_land = je_land;

    // Straßen aufbauen: aus Adressen und OSM-Segmenten. Gleicher (Name, Ort) mit großem Abstand = verschiedene Straßen.
    let mut roh: HashMap<StrassenSchluessel, Vec<Roh>> = HashMap::new();
    fn slot<'a>(
        roh: &'a mut HashMap<StrassenSchluessel, Vec<Roh>>,
        k: StrassenSchluessel,
        name: &str,
        ort: &str,
        amtlich: bool,
        lat: f64,
        lon: f64,
    ) -> &'a mut Roh {
        let liste = roh.entry(k).or_default();
        let naechste = liste
            .iter()
            .enumerate()
            .map(|(i, r)| {
                (
                    i,
                    haversine_km(
                        lat,
                        lon,
                        r.lat_sum / f64::from(r.n.max(1)),
                        r.lon_sum / f64::from(r.n.max(1)),
                    ),
                )
            })
            .filter(|(_, d)| *d <= STRASSEN_CLUSTER_KM)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0);
        let i = naechste.unwrap_or_else(|| {
            liste.push(Roh::neu(name, ort, amtlich));
            liste.len() - 1
        });
        &mut liste[i]
    }
    for v in &verschmolzen {
        if v.ort.is_empty() {
            continue;
        }
        let r = slot(
            &mut roh,
            strassen_schluessel(&v.strasse, &v.ort),
            &v.strasse,
            &v.ort,
            v.amtlich,
            v.lat,
            v.lon,
        );
        r.namen(&v.strasse, v.amtlich);
        r.punkt(v.lat, v.lon, v.plz.as_deref(), v.land, v.staat);
    }
    for s in &segmente {
        let Some(ort) = s.ort.as_deref() else {
            p.strassen_ohne_ort_verworfen += 1;
            continue;
        };
        let m = s.punkte[s.punkte.len() / 2];
        let r = slot(
            &mut roh,
            strassen_schluessel(&s.name, ort),
            &s.name,
            ort,
            false,
            m.0,
            m.1,
        );
        r.namen(&s.name, false);
        for a in &s.aliase {
            if a != &r.name && !r.aliase.contains(a) {
                r.aliase.push(a.clone());
            }
        }
        r.punkt(m.0, m.1, s.plz.as_deref(), s.land, s.staat);
    }
    let mut schluessel: Vec<StrassenSchluessel> = roh.keys().cloned().collect();
    schluessel.sort();
    let mut id_von: HashMap<StrassenSchluessel, Vec<(u32, f64, f64)>> = HashMap::new();
    let mut strassen = Vec::new();
    for k in &schluessel {
        let mut liste: Vec<&Roh> = roh[k].iter().collect();
        liste.sort_by(|a, b| (a.lat_sum / f64::from(a.n.max(1))).total_cmp(&(b.lat_sum / f64::from(b.n.max(1)))));
        for r in liste {
            let plz = r
                .plz_zaehler
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                .map(|(p, _)| p.clone());
            let (lat, lon) = (r.lat_sum / f64::from(r.n.max(1)), r.lon_sum / f64::from(r.n.max(1)));
            id_von
                .entry(k.clone())
                .or_default()
                .push((strassen.len() as u32, lat, lon));
            strassen.push(Strasse {
                name: r.name.clone(),
                ort: r.ort.clone(),
                plz,
                aliase: r.aliase.clone(),
                lat,
                lon,
                land: r.land,
                staat: r.staat,
            });
        }
    }
    let finde = |k: &StrassenSchluessel, lat: f64, lon: f64| -> Option<u32> {
        id_von
            .get(k)?
            .iter()
            .min_by(|a, b| haversine_km(lat, lon, a.1, a.2).total_cmp(&haversine_km(lat, lon, b.1, b.2)))
            .map(|x| x.0)
    };

    let mut adressen: Vec<Adresse> = Vec::with_capacity(verschmolzen.len());
    for v in verschmolzen {
        if v.ort.is_empty() {
            continue;
        }
        let Some(sid) = finde(&strassen_schluessel(&v.strasse, &v.ort), v.lat, v.lon) else {
            continue;
        };
        let mut herkunft = Herkunft(v.herkunft);
        let plz = v.plz.or_else(|| {
            let abgeleitet: Option<Arc<str>> = strassen[sid as usize].plz.as_deref().map(Arc::from);
            if abgeleitet.is_some() {
                herkunft.0 |= Herkunft::PLZ_ABGELEITET;
                p.plz_abgeleitet += 1;
            }
            abgeleitet
        });
        adressen.push(Adresse {
            strasse: sid,
            hausnummer: v.nummer,
            plz,
            lat: v.lat,
            lon: v.lon,
            herkunft,
            land: v.land,
            staat: v.staat,
        });
    }
    adressen.sort_by(|a, b| {
        a.strasse
            .cmp(&b.strasse)
            .then_with(|| normalisiere_hausnummer(&a.hausnummer).cmp(&normalisiere_hausnummer(&b.hausnummer)))
    });

    let mut abschnitte = Vec::with_capacity(segmente.len());
    for s in segmente {
        let Some(ort) = s.ort.as_deref() else { continue };
        let m = s.punkte[s.punkte.len() / 2];
        if let Some(sid) = finde(&strassen_schluessel(&s.name, ort), m.0, m.1) {
            abschnitte.push(Abschnitt {
                strasse: sid,
                way_id: s.way_id,
                highway: s.highway,
                maxspeed: s.maxspeed,
                maxspeed_vor: s.maxspeed_vor,
                maxspeed_zurueck: s.maxspeed_zurueck,
                einbahn: s.einbahn,
                oeffentlich: s.oeffentlich,
                punkte: s.punkte,
            });
        }
    }
    Bestand {
        strassen,
        adressen,
        abschnitte,
        ziele: vec![],
        protokoll: p,
    }
}

#[cfg(test)]
mod tests;
