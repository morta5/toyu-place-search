//! Valhalla als gekapselter Routenmotor (nur HTTP/JSON zu einer festen Adresse, nie nach außen) und die zwei Antwortformen
//! der Altdienste: OSRM (Valhalla-Antwort unverändert, `routing-service`) und GraphHopper (`paths[0].time/distance/points`).

pub mod fremdmeldungen;
pub mod fremdsperren;
mod graphhopper;
mod polyline;
mod sperren;

pub use graphhopper::{zu_graphhopper, GhOptionen};
pub use polyline::{polyline_dekodieren, polyline_kodieren};
pub use sperren::{am_ende, befaehrt, Sperre};

use serde_json::{json, Value};
use std::time::Duration;

/// Was optimiert wird. Ohne Verkehr rechnen Preise (`optimize=shortest`) und Vorlauf (`traffic=false`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Modus {
    /// schnellste Route mit Live-Verkehr
    #[default]
    MitVerkehr,
    /// schnellste Route ohne Verkehr
    OhneVerkehr,
    /// kürzeste Strecke, immer ohne Verkehr
    Kuerzeste,
}

#[derive(Debug, PartialEq)]
pub enum RouteFehler {
    /// Valhalla findet keine Route oder keinen Straßenpunkt (HTTP 400 des Altdienstes, `code: NoRoute`)
    KeineRoute(String),
    /// Valhalla nicht erreichbar, Zeitüberschreitung oder unbrauchbare Antwort (HTTP 503)
    NichtErreichbar,
    /// Der Punkt Nr. `punkt` läge `meter` neben der nächsten Straße der Karte (HTTP 400, `code: NoSegment`)
    NichtAbgedeckt { punkt: usize, meter: u64 },
}

/// Weiter darf Valhalla einen Punkt nicht versetzen. Außerhalb der Kacheln rastet es sonst still auf die nächste bekannte Straße ein.
pub const MAX_VERSATZ_M: f64 = 500.0;

fn zu_weit_versetzt(punkte: &[(f64, f64)], antwort: &Value) -> Option<RouteFehler> {
    punkte.iter().enumerate().find_map(|(i, (la, lo))| {
        let ort = &antwort["waypoints"][i]["location"];
        let (wlo, wla) = (ort[0].as_f64()?, ort[1].as_f64()?);
        let h = ((wla - la).to_radians() / 2.0).sin().powi(2)
            + la.to_radians().cos() * wla.to_radians().cos() * ((wlo - lo).to_radians() / 2.0).sin().powi(2);
        let meter = 2.0 * 6_371_000.0 * h.sqrt().asin();
        (meter > MAX_VERSATZ_M).then(|| RouteFehler::NichtAbgedeckt {
            punkt: i,
            meter: meter.round() as u64,
        })
    })
}

#[derive(Clone)]
pub struct Valhalla {
    url: String,
    costing: String,
    agent: ureq::Agent,
    /// Gewicht der Strecke gegenüber der Zeit (Valhalla `use_distance`), nur für Antworten in GraphHopper-Form
    gh_distanz: f64,
    mit_distanz: bool,
}

/// Sprache der Anfrage: "de" -> "de-DE" (wie `ValhallaClient.anfrage`).
pub fn sprache(locale: &str) -> String {
    let l = locale.trim();
    if l.len() == 2 {
        format!("{l}-{}", l.to_uppercase())
    } else {
        l.to_string()
    }
}

impl Valhalla {
    pub fn neu(url: &str, costing: &str, timeout_ms: u64) -> Valhalla {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(timeout_ms)))
            .http_status_as_error(false)
            // je Anfrage eine neue Verbindung: hinter dem Kubernetes-Dienst trifft ein zweiter Versuch so auch die andere Kopie
            .max_idle_connections(0)
            .build()
            .into();
        Valhalla {
            url: url.trim_end_matches('/').to_string(),
            costing: costing.to_string(),
            agent,
            gh_distanz: 0.0,
            mit_distanz: false,
        }
    }

    /// GraphHopper rechnet nicht rein nach Zeit; seine Aufrufer (Fahrpreise) sollen ähnliche Strecken bekommen. 0 = aus.
    pub fn mit_gh_distanz(mut self, gewicht: f64) -> Valhalla {
        self.gh_distanz = gewicht.clamp(0.0, 1.0);
        self
    }

    /// Variante für Anfragen in GraphHopper-Form.
    pub fn fuer_graphhopper(&self) -> Valhalla {
        Valhalla {
            mit_distanz: true,
            ..self.clone()
        }
    }

    /// Anfragekörper. Mit `verkehr`: Abfahrt "jetzt" (`date_time.type = 0`), nur dann rechnet Valhalla mit dem Live-Verkehr.
    /// Ohne: keine Abfahrtszeit und ohne die aktuellen Geschwindigkeiten (Preise, Vorlauf).
    pub fn anfrage(&self, punkte: &[(f64, f64)], locale: &str, modus: Modus) -> Value {
        let mut anfrage = json!({
            "locations": punkte.iter().map(|(la, lo)| json!({"lat": la, "lon": lo})).collect::<Vec<_>>(),
            "costing": self.costing,
            "format": "osrm",
            "banner_instructions": true,
            "voice_instructions": true,
            "language": sprache(locale),
        });
        if modus == Modus::MitVerkehr {
            anfrage["date_time"] = json!({"type": 0});
        } else {
            let kosten = &mut anfrage["costing_options"][self.costing.as_str()];
            kosten["speed_types"] = json!(["freeflow", "constrained", "predicted"]);
            if modus == Modus::Kuerzeste {
                kosten["shortest"] = json!(true);
            }
        }
        if self.mit_distanz && self.gh_distanz > 0.0 && modus != Modus::Kuerzeste {
            anfrage["costing_options"][self.costing.as_str()]["use_distance"] = json!(self.gh_distanz);
        }
        anfrage
    }

    /// Wie `route`, um die Sperrungen herum; in `warnings` steht, wenn das nicht ging.
    pub fn route_um_sperren(
        &self,
        punkte: &[(f64, f64)],
        locale: &str,
        modus: Modus,
        sperren: &[Sperre],
    ) -> Result<Value, RouteFehler> {
        let offen: Vec<&Sperre> = sperren.iter().filter(|s| !am_ende(s, punkte)).collect();
        let mut ausnahmen: Vec<Sperre> = Vec::new();
        let mut antwort = self.frage(punkte, locale, modus, &ausnahmen)?;
        let mut befahren = false;
        for _ in 0..6 {
            let linie = polyline_dekodieren(antwort["routes"][0]["geometry"].as_str().unwrap_or(""), 6);
            let (mut sued, mut west, mut nord, mut ost) = (90f64, 180f64, -90f64, -180f64);
            for &(la, lo) in &linie {
                (sued, west, nord, ost) = (sued.min(la), west.min(lo), nord.max(la), ost.max(lo));
            }
            let treffer: Vec<Sperre> = offen
                .iter()
                .filter(|s| {
                    (sued - 0.001..=nord + 0.001).contains(&s.lat) && (west - 0.001..=ost + 0.001).contains(&s.lon)
                })
                .filter(|s| befaehrt(&linie, s))
                .map(|s| **s)
                .collect();
            befahren = !treffer.is_empty();
            if !befahren {
                break;
            }
            for s in treffer {
                if !ausnahmen.contains(&s) && ausnahmen.len() < 50 {
                    ausnahmen.push(s);
                }
            }
            match self.frage(punkte, locale, modus, &ausnahmen) {
                Ok(neu) => antwort = neu,
                Err(_) => break,
            }
        }
        let mut hinweise = Vec::new();
        if befahren {
            hinweise.push("closure_not_avoidable");
        }
        if offen.len() < sperren.len() {
            hinweise.push("closure_at_endpoint");
        }
        if !hinweise.is_empty() {
            antwort["warnings"] = json!(hinweise);
        }
        Ok(antwort)
    }

    /// Blockierend (aus Handlern über `spawn_blocking` aufrufen). Liefert die OSRM-Antwort von Valhalla unverändert.
    pub fn route(&self, punkte: &[(f64, f64)], locale: &str, modus: Modus) -> Result<Value, RouteFehler> {
        self.frage(punkte, locale, modus, &[])
    }

    fn sende(&self, koerper: &Value) -> Result<ureq::http::Response<ureq::Body>, RouteFehler> {
        self.agent
            .post(format!("{}/route", self.url))
            .send_json(koerper)
            .map_err(|e| {
                eprintln!(
                    "geo-routing: Valhalla nicht erreichbar: {}",
                    e.to_string().replace(&self.url, "<valhalla>")
                );
                RouteFehler::NichtErreichbar
            })
    }

    fn frage(
        &self,
        punkte: &[(f64, f64)],
        locale: &str,
        modus: Modus,
        ausnahmen: &[Sperre],
    ) -> Result<Value, RouteFehler> {
        let mut koerper = self.anfrage(punkte, locale, modus);
        if !ausnahmen.is_empty() {
            koerper["exclude_locations"] = json!(ausnahmen
                .iter()
                .map(|s| json!({"lat": s.lat, "lon": s.lon}))
                .collect::<Vec<_>>());
        }
        // Eine hängende oder gerade neu startende Kopie: einmal neu versuchen, bevor der Aufrufer 503 bekommt.
        let mut antwort = match self.sende(&koerper) {
            Ok(a) if a.status().as_u16() < 500 => a,
            _ => self.sende(&koerper)?,
        };
        let status = antwort.status().as_u16();
        let json: Value = antwort
            .body_mut()
            .read_json()
            .map_err(|_| RouteFehler::NichtErreichbar)?;
        match status {
            200 if json["code"] == "Ok" && json["routes"].as_array().is_some_and(|r| !r.is_empty()) => {
                zu_weit_versetzt(punkte, &json).map_or(Ok(json), Err)
            }
            200 | 400 => Err(RouteFehler::KeineRoute(
                json["error"]
                    .as_str()
                    .or_else(|| json["message"].as_str())
                    .unwrap_or("No route found")
                    .chars()
                    .take(200)
                    .collect(),
            )),
            _ => Err(RouteFehler::NichtErreichbar),
        }
    }
}
