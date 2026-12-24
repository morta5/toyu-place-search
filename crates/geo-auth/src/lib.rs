//! Schlüsselprüfung, Rechte (Bereiche), Mandant aus dem Schlüssel und Ratenbegrenzung.
//!
//! Schlüsselform: `geo_<kennung>_<geheimnis>`. Gespeichert wird nur `sha256(pepper ":" geheimnis)`; der Pepper kommt aus der
//! Umgebung, nie aus einer Datei im Repository. Der Mandant gehört zum Schlüssel, nie zu einem Anfrageparameter.
//! Betriebsarten je Bereich: `aus`, `beobachten` (nur zählen, nichts ablehnen), `erzwingen`.

pub mod jwt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modus {
    Aus,
    Beobachten,
    Erzwingen,
}

impl Modus {
    pub fn parse(s: &str) -> Option<Modus> {
        match s.trim().to_lowercase().as_str() {
            "aus" => Some(Modus::Aus),
            "beobachten" => Some(Modus::Beobachten),
            "erzwingen" => Some(Modus::Erzwingen),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Eintrag {
    pub id: String,
    pub mandant: String,
    pub hash: String,
    pub scopes: Vec<String>,
    /// Anfragen je Minute (Standard 600)
    #[serde(default = "standard_rate")]
    pub rate_pro_minute: u32,
    /// Ablauf (Sekunden seit 1970), `None` = unbefristet
    #[serde(default)]
    pub laeuft_ab: Option<u64>,
    /// Schlüssel für Browser (öffentlich sichtbar): nur von diesen Herkünften (`Origin`) und nur auf den offenen Lese-Pfaden.
    /// Ein Schutz gegen fremde Webseiten, nicht gegen Skripte, die die Kopfzeile selbst setzen; dafür gilt die Rate.
    #[serde(default)]
    pub herkuenfte: Vec<String>,
}

fn standard_rate() -> u32 {
    600
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entscheidung {
    Erlaubt {
        schluessel: String,
        mandant: String,
    },
    /// kein Schlüssel, aber der Bereich ist nicht erzwungen (Beobachten/Aus)
    Anonym {
        beobachtet_ohne_schluessel: bool,
    },
    Abgelehnt {
        status: u16,
        grund: &'static str,
    },
}

pub fn hash_geheimnis(pepper: &str, geheimnis: &str) -> String {
    let mut h = Sha256::new();
    h.update(pepper.as_bytes());
    h.update(b":");
    h.update(geheimnis.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn gleich_konstant(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut d = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().min(b.len()) {
        d |= a[i] ^ b[i];
    }
    d == 0
}

/// Erzeugt einen neuen Schlüssel aus Kennung und Zufall des Aufrufers (z. B. 32 Byte aus `/dev/urandom`, hex).
/// Rückgabe: (Klartext `geo_<id>_<geheimnis>`, Eintrag). Der Klartext wird nur einmal angezeigt.
pub fn neuer_schluessel(id: &str, mandant: &str, scopes: &[&str], zufall_hex: &str, pepper: &str) -> (String, Eintrag) {
    let klartext = format!("geo_{id}_{zufall_hex}");
    let eintrag = Eintrag {
        id: id.into(),
        mandant: mandant.into(),
        hash: hash_geheimnis(pepper, zufall_hex),
        scopes: scopes.iter().map(|s| (*s).into()).collect(),
        rate_pro_minute: standard_rate(),
        laeuft_ab: None,
        herkuenfte: vec![],
    };
    (klartext, eintrag)
}

struct Eimer {
    fuell: f64,
    zuletzt: f64,
}

pub struct Auth {
    standard: Modus,
    je_bereich: HashMap<String, Modus>,
    pepper: String,
    eintraege: HashMap<String, Eintrag>,
    eimer: Mutex<HashMap<String, Eimer>>,
    /// Anfragen je Minute für Aufrufer ohne Schlüssel (je Adresse)
    anonym_rate: u32,
    gezaehlt_ohne_schluessel: Mutex<HashMap<String, u64>>,
}

#[derive(Debug)]
pub struct AuthFehler(pub String);

impl Auth {
    /// `pepper` darf nur leer sein, wenn alle Bereiche `aus` sind.
    pub fn neu(
        standard: Modus,
        je_bereich: HashMap<String, Modus>,
        pepper: String,
        eintraege: Vec<Eintrag>,
        anonym_rate: u32,
    ) -> Result<Auth, AuthFehler> {
        let braucht = standard != Modus::Aus || je_bereich.values().any(|m| *m != Modus::Aus);
        if braucht && pepper.len() < 16 {
            return Err(AuthFehler(
                "Pepper fehlt oder ist kürzer als 16 Zeichen (GEO_KEY_PEPPER)".into(),
            ));
        }
        Ok(Auth {
            standard,
            je_bereich,
            pepper,
            eintraege: eintraege.into_iter().map(|e| (e.id.clone(), e)).collect(),
            eimer: Mutex::new(HashMap::new()),
            anonym_rate: anonym_rate.max(1),
            gezaehlt_ohne_schluessel: Mutex::new(HashMap::new()),
        })
    }

    pub fn aus() -> Auth {
        Auth::neu(Modus::Aus, HashMap::new(), String::new(), vec![], 1_000_000).unwrap()
    }

    pub fn modus(&self, bereich: &str) -> Modus {
        self.je_bereich.get(bereich).copied().unwrap_or(self.standard)
    }

    /// Wie oft ein Bereich ohne Schlüssel aufgerufen wurde (Betriebsart `beobachten`), nach Bereich.
    pub fn beobachtet(&self) -> HashMap<String, u64> {
        self.gezaehlt_ohne_schluessel.lock().unwrap().clone()
    }

    /// Ratenbegrenzung ohne Anmeldung (Missbrauchsschutz offener Pfade): ein Eimer je `name`, `rate_pro_minute` Anfragen.
    pub fn begrenze(&self, name: &str, rate_pro_minute: u32, jetzt: f64) -> bool {
        self.verbrauche(&format!("offen:{name}"), rate_pro_minute, jetzt)
    }

    fn verbrauche(&self, name: &str, rate_pro_minute: u32, jetzt: f64) -> bool {
        let mut m = self.eimer.lock().unwrap();
        let kapazitaet = f64::from(rate_pro_minute);
        let e = m.entry(name.to_string()).or_insert(Eimer {
            fuell: kapazitaet,
            zuletzt: jetzt,
        });
        e.fuell = (e.fuell + (jetzt - e.zuletzt).max(0.0) * kapazitaet / 60.0).min(kapazitaet);
        e.zuletzt = jetzt;
        if e.fuell >= 1.0 {
            e.fuell -= 1.0;
            true
        } else {
            false
        }
    }

    /// Browser-Schlüssel auf einem offenen Pfad: `Some((Status, Grund))`, wenn die Anfrage abzulehnen ist. Unbekannte Schlüssel
    /// und Schlüssel ohne Herkunftsliste zählen hier wie "kein Schlüssel" (Lesen ist offen).
    pub fn pruefe_offen(
        &self,
        schluessel: &str,
        herkunft: Option<&str>,
        jetzt: f64,
        jetzt_unix: u64,
    ) -> Option<(u16, &'static str)> {
        let e = self.suche(schluessel).filter(|e| !e.herkuenfte.is_empty())?;
        if e.laeuft_ab.is_some_and(|t| t <= jetzt_unix) {
            return Some((401, "Schlüssel abgelaufen"));
        }
        if !herkunft.is_some_and(|h| e.herkuenfte.iter().any(|o| o == h)) {
            return Some((403, "Schlüssel gilt nicht für diese Herkunft"));
        }
        if !self.verbrauche(&format!("key:{}", e.id), e.rate_pro_minute, jetzt) {
            return Some((429, "Zu viele Anfragen"));
        }
        None
    }

    /// `bereich` ist der Rechte-Name (`geocode:read`, `route:read`, `admin:*` ...); der Teil vor dem ":" wählt die Betriebsart.
    /// `schluessel_kopf` ist der Wert nach `Bearer ` bzw. `X-API-Key`. `client` die Adresse des Aufrufers; `jetzt` in Sekunden.
    pub fn pruefe(
        &self,
        schluessel_kopf: Option<&str>,
        recht: &str,
        client: &str,
        jetzt: f64,
        jetzt_unix: u64,
    ) -> Entscheidung {
        let gruppe = recht.split(':').next().unwrap_or(recht);
        let modus = self.modus(gruppe);
        if modus == Modus::Aus && schluessel_kopf.is_none() {
            return Entscheidung::Anonym {
                beobachtet_ohne_schluessel: false,
            };
        }
        let Some(kopf) = schluessel_kopf else {
            if modus == Modus::Erzwingen {
                return Entscheidung::Abgelehnt {
                    status: 401,
                    grund: "Schlüssel fehlt",
                };
            }
            *self
                .gezaehlt_ohne_schluessel
                .lock()
                .unwrap()
                .entry(gruppe.to_string())
                .or_default() += 1;
            if !self.verbrauche(&format!("ip:{client}"), self.anonym_rate, jetzt) {
                return Entscheidung::Abgelehnt {
                    status: 429,
                    grund: "Zu viele Anfragen",
                };
            }
            return Entscheidung::Anonym {
                beobachtet_ohne_schluessel: true,
            };
        };
        let Some(eintrag) = self.suche(kopf) else {
            // ungültiger Schlüssel wird in `beobachten` wie "kein Schlüssel" behandelt, in `erzwingen` abgelehnt
            if modus == Modus::Erzwingen {
                return Entscheidung::Abgelehnt {
                    status: 401,
                    grund: "Schlüssel ungültig",
                };
            }
            *self
                .gezaehlt_ohne_schluessel
                .lock()
                .unwrap()
                .entry(gruppe.to_string())
                .or_default() += 1;
            return Entscheidung::Anonym {
                beobachtet_ohne_schluessel: true,
            };
        };
        if eintrag.laeuft_ab.is_some_and(|t| t <= jetzt_unix) {
            return Entscheidung::Abgelehnt {
                status: 401,
                grund: "Schlüssel abgelaufen",
            };
        }
        // öffentliche Browser-Schlüssel öffnen nie einen geschützten Pfad
        if !eintrag.herkuenfte.is_empty() {
            return Entscheidung::Abgelehnt {
                status: 403,
                grund: "Recht fehlt",
            };
        }
        let recht_ok = eintrag
            .scopes
            .iter()
            .any(|s| s == recht || s == "*" || s.strip_suffix('*').is_some_and(|p| recht.starts_with(p)));
        if !recht_ok && modus == Modus::Erzwingen {
            return Entscheidung::Abgelehnt {
                status: 403,
                grund: "Recht fehlt",
            };
        }
        if !self.verbrauche(&format!("key:{}", eintrag.id), eintrag.rate_pro_minute, jetzt) {
            return Entscheidung::Abgelehnt {
                status: 429,
                grund: "Zu viele Anfragen",
            };
        }
        Entscheidung::Erlaubt {
            schluessel: eintrag.id.clone(),
            mandant: eintrag.mandant.clone(),
        }
    }

    fn suche(&self, kopf: &str) -> Option<&Eintrag> {
        let rest = kopf.strip_prefix("geo_")?;
        let (id, geheimnis) = rest.split_once('_')?;
        let e = self.eintraege.get(id)?;
        gleich_konstant(&e.hash, &hash_geheimnis(&self.pepper, geheimnis)).then_some(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEPPER: &str = "test-pepper-0123456789";

    fn auth(modus: Modus, rate: u32) -> (Auth, String) {
        let (klartext, mut e) = neuer_schluessel("web", "mandant-a", &["geocode:read"], "abcdef0123456789", PEPPER);
        e.rate_pro_minute = rate;
        (
            Auth::neu(modus, HashMap::new(), PEPPER.into(), vec![e], 5).unwrap(),
            klartext,
        )
    }

    #[test]
    fn erzwingen_ohne_schluessel_401() {
        let (a, _) = auth(Modus::Erzwingen, 60);
        assert_eq!(
            a.pruefe(None, "geocode:read", "1.2.3.4", 0.0, 0),
            Entscheidung::Abgelehnt {
                status: 401,
                grund: "Schlüssel fehlt"
            }
        );
    }

    #[test]
    fn erzwingen_falscher_schluessel_401_und_kein_hinweis_welcher_teil() {
        let (a, _) = auth(Modus::Erzwingen, 60);
        for falsch in [
            "geo_web_falsch",
            "geo_unbekannt_abcdef0123456789",
            "kaputt",
            "geo_",
            "geo_web",
        ] {
            assert_eq!(
                a.pruefe(Some(falsch), "geocode:read", "x", 0.0, 0),
                Entscheidung::Abgelehnt {
                    status: 401,
                    grund: "Schlüssel ungültig"
                },
                "{falsch}"
            );
        }
    }

    #[test]
    fn richtiger_schluessel_liefert_mandanten() {
        let (a, k) = auth(Modus::Erzwingen, 60);
        assert_eq!(
            a.pruefe(Some(&k), "geocode:read", "x", 0.0, 0),
            Entscheidung::Erlaubt {
                schluessel: "web".into(),
                mandant: "mandant-a".into()
            }
        );
    }

    #[test]
    fn fehlendes_recht_403_nur_wenn_erzwungen() {
        let (a, k) = auth(Modus::Erzwingen, 60);
        assert_eq!(
            a.pruefe(Some(&k), "route:read", "x", 0.0, 0),
            Entscheidung::Abgelehnt {
                status: 403,
                grund: "Recht fehlt"
            }
        );
        assert_eq!(
            a.pruefe(Some(&k), "admin:reload", "x", 0.0, 0),
            Entscheidung::Abgelehnt {
                status: 403,
                grund: "Recht fehlt"
            }
        );
    }

    #[test]
    fn stern_recht_passt_auf_praefix() {
        let (k, mut e) = neuer_schluessel("adm", "intern", &["admin:*"], "00ff00ff00ff00ff", PEPPER);
        e.rate_pro_minute = 10;
        let a = Auth::neu(Modus::Erzwingen, HashMap::new(), PEPPER.into(), vec![e], 5).unwrap();
        assert!(matches!(
            a.pruefe(Some(&k), "admin:reload", "x", 0.0, 0),
            Entscheidung::Erlaubt { .. }
        ));
        assert!(matches!(
            a.pruefe(Some(&k), "geocode:read", "x", 0.0, 0),
            Entscheidung::Abgelehnt { status: 403, .. }
        ));
    }

    #[test]
    fn rate_begrenzung_je_schluessel_und_auffuellen() {
        let (a, k) = auth(Modus::Erzwingen, 3);
        for _ in 0..3 {
            assert!(matches!(
                a.pruefe(Some(&k), "geocode:read", "x", 0.0, 0),
                Entscheidung::Erlaubt { .. }
            ));
        }
        assert_eq!(
            a.pruefe(Some(&k), "geocode:read", "x", 0.0, 0),
            Entscheidung::Abgelehnt {
                status: 429,
                grund: "Zu viele Anfragen"
            }
        );
        // nach 20 s ist (bei 3/min) wieder eine Anfrage frei
        assert!(matches!(
            a.pruefe(Some(&k), "geocode:read", "x", 20.0, 0),
            Entscheidung::Erlaubt { .. }
        ));
    }

    #[test]
    fn beobachten_lehnt_nicht_ab_zaehlt_aber() {
        let (a, _) = auth(Modus::Beobachten, 60);
        assert_eq!(
            a.pruefe(None, "geocode:read", "1.1.1.1", 0.0, 0),
            Entscheidung::Anonym {
                beobachtet_ohne_schluessel: true
            }
        );
        assert_eq!(a.beobachtet()["geocode"], 1);
    }

    #[test]
    fn anonyme_rate_je_adresse_auch_beim_beobachten() {
        let (a, _) = auth(Modus::Beobachten, 60);
        for _ in 0..5 {
            assert!(matches!(
                a.pruefe(None, "geocode:read", "1.1.1.1", 0.0, 0),
                Entscheidung::Anonym { .. }
            ));
        }
        assert!(matches!(
            a.pruefe(None, "geocode:read", "1.1.1.1", 0.0, 0),
            Entscheidung::Abgelehnt { status: 429, .. }
        ));
        assert!(matches!(
            a.pruefe(None, "geocode:read", "2.2.2.2", 0.0, 0),
            Entscheidung::Anonym { .. }
        ));
    }

    #[test]
    fn aus_ohne_schluessel_ist_frei() {
        let a = Auth::aus();
        assert_eq!(
            a.pruefe(None, "admin:reload", "x", 0.0, 0),
            Entscheidung::Anonym {
                beobachtet_ohne_schluessel: false
            }
        );
    }

    #[test]
    fn bereichsweise_betriebsart() {
        let (_, e) = neuer_schluessel("web", "m", &["geocode:read"], "abcdef0123456789", PEPPER);
        let mut je = HashMap::new();
        je.insert("admin".to_string(), Modus::Erzwingen);
        let a = Auth::neu(Modus::Aus, je, PEPPER.into(), vec![e], 5).unwrap();
        assert!(matches!(
            a.pruefe(None, "geocode:read", "x", 0.0, 0),
            Entscheidung::Anonym { .. }
        ));
        assert!(matches!(
            a.pruefe(None, "admin:reload", "x", 0.0, 0),
            Entscheidung::Abgelehnt { status: 401, .. }
        ));
    }

    #[test]
    fn abgelaufen_und_start_ohne_pepper() {
        let (k, mut e) = neuer_schluessel("alt", "m", &["geocode:read"], "abcdef0123456789", PEPPER);
        e.laeuft_ab = Some(100);
        let a = Auth::neu(Modus::Erzwingen, HashMap::new(), PEPPER.into(), vec![e], 5).unwrap();
        assert_eq!(
            a.pruefe(Some(&k), "geocode:read", "x", 0.0, 100),
            Entscheidung::Abgelehnt {
                status: 401,
                grund: "Schlüssel abgelaufen"
            }
        );
        assert!(Auth::neu(Modus::Erzwingen, HashMap::new(), "kurz".into(), vec![], 5).is_err());
    }

    #[test]
    fn hash_enthaelt_kein_klartext() {
        let (k, e) = neuer_schluessel("web", "m", &[], "abcdef0123456789", PEPPER);
        assert!(!e.hash.contains("abcdef") && !serde_json::to_string(&e).unwrap().contains(&k));
    }
}
