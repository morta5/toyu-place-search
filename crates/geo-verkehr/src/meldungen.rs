use serde::{Deserialize, Serialize};

/// Eine von Fahrern gemeldete Gefahr/Störung an einem Straßenabschnitt. Meldungen sind **global** (für alle sichtbar, ohne
/// Mandantentrennung); wer gemeldet hat, wird nicht gespeichert.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meldung {
    pub id: String,
    pub way_id: i64,
    /// Straßenname (für "gleiche Straße" bei der Warnung, auch über Abschnittsgrenzen)
    pub strasse: String,
    pub lat: f64,
    pub lon: f64,
    pub art: String,
    /// Fahrtrichtung der Gefahr in Grad, -1 = unbekannt
    pub peilung: f64,
    pub gemeldet_ms: u64,
    pub letzte_bestaetigung_ms: u64,
    pub bestaetigungen: u32,
    pub ablehnungen: u32,
}

/// UUID (Version 4) aus `/dev/urandom`; ohne Zufallsquelle aus Zeit und Zähler (nur Notfall, nicht ratbar genug für Geheimnisse,
/// die Kennung ist aber auch keines).
pub fn neue_id() -> String {
    use std::io::Read;
    static ZAEHLER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut b = [0u8; 16];
    if std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .is_err()
    {
        let z = ZAEHLER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        b[..8].copy_from_slice(&t.to_le_bytes());
        b[8..].copy_from_slice(&z.to_le_bytes());
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: Vec<String> = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        h[..4].concat(),
        h[4..6].concat(),
        h[6..8].concat(),
        h[8..10].concat(),
        h[10..].concat()
    )
}
