//! Alarm über ntfy (https://ntfy.sh): ein HTTP-POST mit dem Text als Körper an die Themen-URL.
//!
//! Konfiguration nur über die Umgebung, nichts davon gehört ins Repository:
//! - `GEO_NTFY_URL`: vollständige Themen-URL, z. B. `https://<ntfy-host>/<thema>`
//! - `GEO_NTFY_TOKEN`: optional, Zugriffstoken (wird als `Authorization: Bearer` gesendet, nie protokolliert)
//! Ist `GEO_NTFY_URL` nicht gesetzt, wird nur ins Journal geschrieben (stderr).

use std::time::Duration;

pub struct Alarm {
    url: Option<String>,
    token: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stufe {
    Info,
    Warnung,
    Fehler,
}

impl Alarm {
    pub fn aus_umgebung() -> Alarm {
        let lies = |n: &str| std::env::var(n).ok().filter(|v| !v.trim().is_empty());
        Alarm {
            url: lies("GEO_NTFY_URL"),
            token: lies("GEO_NTFY_TOKEN"),
        }
    }

    pub fn neu(url: Option<String>, token: Option<String>) -> Alarm {
        Alarm { url, token }
    }

    pub fn ist_eingerichtet(&self) -> bool {
        self.url.is_some()
    }

    /// Sendet die Meldung. Gibt zurück, ob sie angekommen ist; ein Fehler beim Senden ist nie fatal (nur Journal).
    /// Die Meldung enthält nur Betriebsangaben, keine Anschriften und keine Zugangsdaten.
    pub fn melde(&self, stufe: Stufe, titel: &str, text: &str) -> bool {
        eprintln!("geo-pipeline: [{stufe:?}] {titel}: {text}");
        let Some(url) = &self.url else { return false };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        let (prio, tags) = match stufe {
            Stufe::Info => ("default", "information_source"),
            Stufe::Warnung => ("high", "warning"),
            Stufe::Fehler => ("urgent", "rotating_light"),
        };
        // HTTP-Kopfzeilen dürfen kein Zeilenende enthalten
        let titel: String = titel.chars().filter(|c| !c.is_control()).collect();
        let mut anfrage = agent
            .post(url)
            .header("Title", &titel)
            .header("Priority", prio)
            .header("Tags", tags);
        if let Some(t) = &self.token {
            anfrage = anfrage.header("Authorization", &format!("Bearer {t}"));
        }
        match anfrage.send(text.as_bytes()) {
            Ok(_) => true,
            Err(e) => {
                eprintln!(
                    "geo-pipeline: ntfy nicht erreichbar: {}",
                    e.to_string().replace(url.as_str(), "<ntfy-url>")
                );
                false
            }
        }
    }
}
