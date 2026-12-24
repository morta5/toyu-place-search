//! Verkehrslage, Meldungen und Telemetrie-Logik des Fahrerdienstes (Ersatz für `InMemoryTrafficDatabase` und
//! `TelemetryWebSocketHandler` des Altdienstes). Reine Logik über `geo_index::Index`; kein HTTP.
//!
//! Wesentliche Regeln (aus dem Altdienst übernommen, Quelle in den Kommentaren):
//! - Kartenzuordnung: höchstens 25 m von einer öffentlichen Straße, sonst keine Verkehrslage (Standplatz, Hof).
//! - Stau: mindestens 2 verschiedene Fahrer, Messung höchstens 8 min alt, mehr als die Hälfte unter 60 % des Tempolimits,
//!   Straße mit Tempolimit mindestens 25 km/h. **Fahrer verschiedener Mandanten zählen zusammen** (Nutzerentscheidung 30.11.2026);
//!   gespeichert wird nur eine Prüfsumme aus Mandant und Fahrerkennung, nie der Klartext.
//! - Meldungen sind global (für alle sichtbar, ohne Mandantentrennung); wer meldet, wird nicht gespeichert.

mod meldungen;
mod sitzung;
mod snap;
#[cfg(test)]
mod tests;
mod verkehr;

pub use meldungen::Meldung;
pub use sitzung::{verarbeite, Antwort, Sitzung, ZeilenFehler};
pub use snap::{peilung, richtung_und_verbot, snap, tempolimit_kmh, Richtung, Snap};
pub use verkehr::{Stau, Verkehr};

pub(crate) fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
