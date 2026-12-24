use crate::{
    fnv,
    meldungen::neue_id,
    snap::{Richtung, Snap},
    Meldung,
};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Mutex};

/// Eine Messung zählt für die Stau-Anzeige nur, wenn sie höchstens so alt ist (Altdienst `STAU_FRISCHE_MS`).
pub const STAU_FRISCHE_MS: u64 = 8 * 60 * 1000;
/// Aufbewahrung der Messungen (Altdienst: 30 Minuten).
pub const MESSUNG_ABLAUF_MS: u64 = 30 * 60 * 1000;
/// Meldungen ohne Bestätigung verfallen nach 2 Stunden (Altdienst `evictObsoleteRecords`).
pub const MELDUNG_ABLAUF_MS: u64 = 2 * 3600 * 1000;
pub const STAU_MIN_FAHRER: usize = 2;
pub const STAU_VERHAELTNIS: f64 = 0.6;
pub const STAU_MIN_TEMPOLIMIT_KMH: u32 = 25;
const MAX_MESSUNGEN: usize = 500_000;
const MAX_MELDUNGEN: usize = 20_000;
/// So viele Ablehnungen nehmen eine Meldung zurück.
const ABLEHNUNGEN_BIS_ENTFERNEN: u32 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Stau {
    pub way_id: i64,
    pub richtung: Richtung,
    /// m/s, wie im Altdienst (Einheitenvertrag RT-EINHEITEN)
    pub basis_mps: f64,
    pub aktuell_mps: f64,
    pub verhaeltnis: f64,
    pub geometrie: Vec<(f64, f64)>,
}

#[derive(Clone, Copy)]
struct Messung {
    kmh: f64,
    ms: u64,
}

struct Kante {
    geometrie: Vec<(f64, f64)>,
    /// ohne bekanntes Tempolimit gibt es keinen Maßstab für einen Stau
    tempolimit_kmh: Option<u32>,
    fahrer: HashMap<u64, Messung>,
}

#[derive(Default)]
struct Innen {
    kanten: HashMap<(i64, u8), Kante>,
    meldungen: HashMap<String, Meldung>,
    /// wird bei jeder (erneuten) Meldung erhöht, damit Fahrer erneut gewarnt werden können
    epochen: HashMap<String, u64>,
    anzahl_messungen: usize,
}

#[derive(Default)]
pub struct Verkehr {
    innen: Mutex<Innen>,
}

fn richtung_nr(r: Richtung) -> u8 {
    match r {
        Richtung::Vor => 0,
        Richtung::Zurueck => 1,
        Richtung::Unbekannt => 2,
    }
}

fn richtung_aus(n: u8) -> Richtung {
    match n {
        0 => Richtung::Vor,
        1 => Richtung::Zurueck,
        _ => Richtung::Unbekannt,
    }
}

impl Verkehr {
    /// Trägt eine Geschwindigkeit ein. `fahrer` ist eine Prüfsumme aus Mandant und Fahrerkennung.
    pub fn messung(&self, snap: &Snap, fahrer: &str, kmh: f64, jetzt_ms: u64) {
        let mut i = self.innen.lock().unwrap();
        if i.anzahl_messungen >= MAX_MESSUNGEN {
            Self::raeume(&mut i, jetzt_ms);
            if i.anzahl_messungen >= MAX_MESSUNGEN {
                return; // Schutz vor Speicherwachstum
            }
        }
        let k = i
            .kanten
            .entry((snap.way_id, richtung_nr(snap.richtung)))
            .or_insert_with(|| Kante {
                geometrie: snap.geometrie.clone(),
                tempolimit_kmh: snap.tempolimit_kmh,
                fahrer: HashMap::new(),
            });
        let neu = k.fahrer.insert(fnv(fahrer), Messung { kmh, ms: jetzt_ms }).is_none();
        if neu {
            i.anzahl_messungen += 1;
        }
    }

    fn raeume(i: &mut Innen, jetzt_ms: u64) {
        for k in i.kanten.values_mut() {
            k.fahrer
                .retain(|_, m| jetzt_ms.saturating_sub(m.ms) <= MESSUNG_ABLAUF_MS);
        }
        i.kanten.retain(|_, k| !k.fahrer.is_empty());
        i.anzahl_messungen = i.kanten.values().map(|k| k.fahrer.len()).sum();
        i.meldungen
            .retain(|_, m| jetzt_ms.saturating_sub(m.letzte_bestaetigung_ms) <= MELDUNG_ABLAUF_MS);
        let aktiv: std::collections::HashSet<String> = i.meldungen.keys().cloned().collect();
        i.epochen.retain(|k, _| aktiv.contains(k));
    }

    pub fn aufraeumen(&self, jetzt_ms: u64) {
        Self::raeume(&mut self.innen.lock().unwrap(), jetzt_ms);
    }

    /// Staus über alle Mandanten (anonymisierte Messwerte).
    pub fn staus(&self, jetzt_ms: u64) -> Vec<Stau> {
        let i = self.innen.lock().unwrap();
        let mut aus: Vec<Stau> = i
            .kanten
            .iter()
            .filter_map(|(key, k)| {
                k.tempolimit_kmh
                    .filter(|t| *t >= STAU_MIN_TEMPOLIMIT_KMH)
                    .map(|t| (key, k, t))
            })
            .filter_map(|((way, r), k, tempolimit)| {
                let frisch: Vec<f64> = k
                    .fahrer
                    .values()
                    .filter(|m| jetzt_ms.saturating_sub(m.ms) <= STAU_FRISCHE_MS)
                    .map(|m| m.kmh)
                    .collect();
                if frisch.len() < STAU_MIN_FAHRER {
                    return None;
                }
                let grenze = STAU_VERHAELTNIS * f64::from(tempolimit);
                let langsam = frisch.iter().filter(|v| **v < grenze).count();
                if langsam < STAU_MIN_FAHRER || langsam * 2 <= frisch.len() {
                    return None;
                }
                let mut s = frisch.clone();
                s.sort_by(f64::total_cmp);
                let median = s[s.len() / 2];
                let verhaeltnis = median / f64::from(tempolimit);
                (verhaeltnis < STAU_VERHAELTNIS).then(|| Stau {
                    way_id: *way,
                    richtung: richtung_aus(*r),
                    basis_mps: f64::from(tempolimit) / 3.6,
                    aktuell_mps: median / 3.6,
                    verhaeltnis,
                    geometrie: k.geometrie.clone(),
                })
            })
            .collect();
        aus.sort_by_key(|s| (s.way_id, richtung_nr(s.richtung)));
        aus
    }

    /// Neue Meldung oder Bestätigung der vorhandenen (gleicher Abschnitt, gleiche Art ohne Groß-/Kleinschreibung). Global: es gibt
    /// keine Mandantentrennung, und wer meldet, wird nicht gespeichert.
    pub fn melden(
        &self,
        way_id: i64,
        strasse: &str,
        lat: f64,
        lon: f64,
        art: &str,
        peilung: f64,
        jetzt_ms: u64,
    ) -> Meldung {
        let mut i = self.innen.lock().unwrap();
        if i.meldungen.len() >= MAX_MELDUNGEN {
            Self::raeume(&mut i, jetzt_ms);
        }
        let vorhanden = i
            .meldungen
            .values()
            .find(|m| m.way_id == way_id && m.art.eq_ignore_ascii_case(art))
            .map(|m| m.id.clone());
        let id = match vorhanden {
            Some(id) => {
                let m = i.meldungen.get_mut(&id).unwrap();
                m.bestaetigungen += 1;
                m.letzte_bestaetigung_ms = jetzt_ms;
                id
            }
            None => {
                if i.meldungen.len() >= MAX_MELDUNGEN {
                    // Obergrenze: älteste verdrängen statt unbegrenzt wachsen
                    if let Some(alt) = i
                        .meldungen
                        .values()
                        .min_by_key(|m| m.letzte_bestaetigung_ms)
                        .map(|m| m.id.clone())
                    {
                        i.meldungen.remove(&alt);
                    }
                }
                let m = Meldung {
                    id: neue_id(),
                    way_id,
                    strasse: strasse.into(),
                    lat,
                    lon,
                    art: art.into(),
                    peilung,
                    gemeldet_ms: jetzt_ms,
                    letzte_bestaetigung_ms: jetzt_ms,
                    bestaetigungen: 1,
                    ablehnungen: 0,
                };
                let id = m.id.clone();
                i.meldungen.insert(id.clone(), m);
                id
            }
        };
        *i.epochen.entry(id.clone()).or_default() += 1;
        i.meldungen[&id].clone()
    }

    /// `noch_da`: Bestätigung (verlängert die Meldung); sonst Ablehnung, drei Ablehnungen entfernen sie.
    pub fn bestaetigen(&self, id: &str, noch_da: bool, jetzt_ms: u64) {
        let mut i = self.innen.lock().unwrap();
        let Some(m) = i.meldungen.get_mut(id) else { return };
        if noch_da {
            m.bestaetigungen += 1;
            m.letzte_bestaetigung_ms = jetzt_ms;
        } else {
            m.ablehnungen += 1;
            if m.ablehnungen >= ABLEHNUNGEN_BIS_ENTFERNEN {
                i.meldungen.remove(id);
            }
        }
    }

    /// Alle Meldungen, die noch nicht abgelaufen sind (2 Stunden ohne Bestätigung).
    pub fn meldungen(&self, jetzt_ms: u64) -> Vec<Meldung> {
        let i = self.innen.lock().unwrap();
        let mut v: Vec<Meldung> = i
            .meldungen
            .values()
            .filter(|m| jetzt_ms.saturating_sub(m.letzte_bestaetigung_ms) <= MELDUNG_ABLAUF_MS)
            .cloned()
            .collect();
        v.sort_by(|a, b| a.gemeldet_ms.cmp(&b.gemeldet_ms).then(a.id.cmp(&b.id)));
        v
    }

    pub fn epoche(&self, id: &str) -> u64 {
        self.innen.lock().unwrap().epochen.get(id).copied().unwrap_or(0)
    }

    /// Kleiner Schnappschuss (Meldungen und frische Messungen) für den Neustart.
    pub fn schnappschuss(&self) -> Value {
        let i = self.innen.lock().unwrap();
        json!({
            "meldungen": i.meldungen.values().collect::<Vec<_>>(),
            "kanten": i.kanten.iter().map(|((w, r), k)| json!({
                "way": w, "richtung": r, "tempolimit": k.tempolimit_kmh, "geometrie": k.geometrie,
                "fahrer": k.fahrer.iter().map(|(f, m)| json!([f, m.kmh, m.ms])).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }

    /// Lädt einen Schnappschuss; unbrauchbare Einträge werden übersprungen. Rückgabe: (Meldungen, Kanten).
    pub fn laden(&self, v: &Value, jetzt_ms: u64) -> (usize, usize) {
        let mut i = self.innen.lock().unwrap();
        let (mut nm, mut nk) = (0, 0);
        for m in v["meldungen"].as_array().into_iter().flatten() {
            if let Ok(m) = serde_json::from_value::<Meldung>(m.clone()) {
                i.meldungen.insert(m.id.clone(), m);
                nm += 1;
            }
        }
        for k in v["kanten"].as_array().into_iter().flatten() {
            let (Some(w), Some(r)) = (k["way"].as_i64(), k["richtung"].as_u64()) else {
                continue;
            };
            let geometrie: Vec<(f64, f64)> = serde_json::from_value(k["geometrie"].clone()).unwrap_or_default();
            let fahrer = k["fahrer"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| {
                    Some((
                        f[0].as_u64()?,
                        Messung {
                            kmh: f[1].as_f64()?,
                            ms: f[2].as_u64()?,
                        },
                    ))
                })
                .filter(|(_, m)| jetzt_ms.saturating_sub(m.ms) <= MESSUNG_ABLAUF_MS)
                .collect::<HashMap<_, _>>();
            if !fahrer.is_empty() && !geometrie.is_empty() {
                i.anzahl_messungen += fahrer.len();
                i.kanten.insert(
                    (w, r as u8),
                    Kante {
                        geometrie,
                        tempolimit_kmh: k["tempolimit"].as_u64().map(|t| t as u32),
                        fahrer,
                    },
                );
                nk += 1;
            }
        }
        (nm, nk)
    }
}
