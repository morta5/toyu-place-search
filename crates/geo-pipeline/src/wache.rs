//! Wächter für den ausbleibenden Lauf: meldet über ntfy, wenn der letzte erfolgreiche Lauf älter als die Grenze ist
//! (Vorgabe 36 Stunden, docs/02, 2.7). Der Wächter läuft getrennt vom Lauf (eigener Timer), damit auch ein Lauf auffällt,
//! der gar nicht erst startet.

use crate::alarm::{Alarm, Stufe};
use serde_json::Value;
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub enum Befund {
    Frisch { alter_s: u64 },
    Veraltet { alter_s: u64 },
    NieErfolgreich,
}

/// Zeitpunkt (Unixzeit) des letzten Protokolls mit Ergebnis "aktiv" unter `<wurzel>/protokolle/`.
pub fn letzter_erfolg(wurzel: &Path) -> Option<u64> {
    std::fs::read_dir(wurzel.join("protokolle"))
        .ok()?
        .flatten()
        .filter_map(|e| serde_json::from_slice::<Value>(&std::fs::read(e.path()).ok()?).ok())
        .filter(|v| v["ergebnis"] == "aktiv")
        .filter_map(|v| v["ende"].as_u64())
        .max()
}

pub fn bewerte(wurzel: &Path, jetzt: u64, grenze_s: u64) -> Befund {
    match letzter_erfolg(wurzel) {
        None => Befund::NieErfolgreich,
        Some(t) if jetzt.saturating_sub(t) > grenze_s => Befund::Veraltet {
            alter_s: jetzt.saturating_sub(t),
        },
        Some(t) => Befund::Frisch {
            alter_s: jetzt.saturating_sub(t),
        },
    }
}

/// Prüft und meldet bei Bedarf. Rückgabe: `true`, wenn alles in Ordnung ist.
pub fn wache(wurzel: &Path, jetzt: u64, grenze_s: u64, alarm: &Alarm) -> bool {
    match bewerte(wurzel, jetzt, grenze_s) {
        Befund::Frisch { .. } => true,
        Befund::Veraltet { alter_s } => {
            alarm.melde(
                Stufe::Fehler,
                "geo: kein erfolgreicher Lauf",
                &format!(
                    "Der letzte erfolgreiche Lauf ist {} Stunden her (Grenze {} Stunden).",
                    alter_s / 3600,
                    grenze_s / 3600
                ),
            );
            false
        }
        Befund::NieErfolgreich => {
            alarm.melde(
                Stufe::Fehler,
                "geo: noch kein erfolgreicher Lauf",
                "Unter protokolle/ gibt es keinen Lauf mit Ergebnis aktiv.",
            );
            false
        }
    }
}

/// Wächter neben dem Dienst (z. B. CronJob im Cluster): fragt `/health/ready` jeder Instanz. Er fällt auch dann auf, wenn
/// der Rechner, der baut, ausgeschaltet ist.
pub fn wache_dienst(urls: &[String], grenze_s: u64, alarm: &Alarm) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .build()
        .into();
    let mut gut = true;
    for url in urls {
        let antwort = agent
            .get(url)
            .call()
            .ok()
            .and_then(|mut r| r.body_mut().read_json::<Value>().ok());
        let problem = match antwort {
            None => "nicht erreichbar".to_string(),
            Some(v) => match v["alter_sekunden"].as_u64() {
                Some(a) if a > grenze_s => format!("Stand ist {} Stunden alt", a / 3600),
                Some(_) if v["status"] != "defekt" => continue,
                _ => "defekt".to_string(),
            },
        };
        gut = false;
        alarm.melde(Stufe::Fehler, "geo: Dienst im Cluster", &format!("{url}: {problem}"));
    }
    gut
}

#[cfg(test)]
mod tests {
    use super::*;

    fn protokoll(w: &Path, name: &str, ergebnis: &str, ende: u64) {
        std::fs::create_dir_all(w.join("protokolle")).unwrap();
        std::fs::write(
            w.join(format!("protokolle/{name}.json")),
            format!(r#"{{"ergebnis":"{ergebnis}","ende":{ende}}}"#),
        )
        .unwrap();
    }

    #[test]
    fn befunde() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(bewerte(d.path(), 1000, 100), Befund::NieErfolgreich);
        protokoll(d.path(), "a", "verworfen", 990);
        assert_eq!(
            bewerte(d.path(), 1000, 100),
            Befund::NieErfolgreich,
            "verworfene Läufe zählen nicht"
        );
        protokoll(d.path(), "b", "aktiv", 900);
        assert_eq!(bewerte(d.path(), 1000, 100), Befund::Frisch { alter_s: 100 });
        assert_eq!(bewerte(d.path(), 1001, 100), Befund::Veraltet { alter_s: 101 });
    }
}
