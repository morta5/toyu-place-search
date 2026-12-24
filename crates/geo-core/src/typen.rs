//! Einheitliche Kandidaten aller Quellen und die Herkunft im Endbestand.

use crate::Land;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};

/// Pool für gleiche Zeichenketten (Straße, Ort, PLZ stehen je Hausnummer wieder): spart Arbeitsspeicher beim Bau.
#[derive(Default)]
pub struct Pool(HashSet<Arc<str>>);

impl Pool {
    pub fn kuerze(&mut self, s: &str) -> Arc<str> {
        if let Some(a) = self.0.get(s) {
            return a.clone();
        }
        let a: Arc<str> = Arc::from(s);
        self.0.insert(a.clone());
        a
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Quelle {
    /// amtliche Adressdaten (Esri Open Data Hub, je Land)
    Amtlich,
    Osm,
}

/// Bit-Maske je Adresse im Endbestand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Herkunft(pub u8);

impl Herkunft {
    pub const AMTLICH: u8 = 1;
    pub const OSM: u8 = 2;
    pub const KONFLIKT: u8 = 4;
    /// PLZ stammt nicht aus der Quelle selbst (abgeleitet aus Fläche oder Nachbar)
    pub const PLZ_ABGELEITET: u8 = 8;

    pub fn hat(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
}

/// Eine Adresse oder Straßenangabe aus einer Quelle, vor der Zusammenführung.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kandidat {
    pub quelle: Quelle,
    pub quelle_id: String,
    pub strasse: Arc<str>,
    pub hausnummer: String,
    pub plz: Option<Arc<str>>,
    pub ort: Option<Arc<str>>,
    pub gemeinde_schluessel: Option<String>,
    pub land: Option<Land>,
    /// Nummer in der Staatenliste des Auszugs (ab 1); 0 = unbekannt
    pub staat: u16,
    pub lat: f64,
    pub lon: f64,
    /// amtliche Qualitätsstufe (`A`...), falls vorhanden
    pub qualitaet: Option<char>,
}

/// Einbahnrichtung eines Straßenabschnitts relativ zur Punktfolge des OSM-Weges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Einbahn {
    /// in beide Richtungen befahrbar (auch `oneway=no`)
    #[default]
    Nein,
    /// nur entlang der Punktfolge (`oneway=yes`, Kreisverkehr, Autobahn)
    Vor,
    /// nur **gegen** die Punktfolge (`oneway=-1`)
    Zurueck,
    /// wechselnde Richtung (`reversible`, `alternating`): keine feste Richtung, es wird nichts erzwungen
    Wechselnd,
}

impl Einbahn {
    pub fn code(self) -> u32 {
        match self {
            Einbahn::Nein => 0,
            Einbahn::Vor => 1,
            Einbahn::Zurueck => 2,
            Einbahn::Wechselnd => 3,
        }
    }

    pub fn aus_code(c: u32) -> Einbahn {
        match c {
            1 => Einbahn::Vor,
            2 => Einbahn::Zurueck,
            3 => Einbahn::Wechselnd,
            _ => Einbahn::Nein,
        }
    }
}
