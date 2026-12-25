//! Ziele der einheitlichen Suche: Orte von Interesse (POI aus OSM) und Haltestellen (zHV). Reine Typen und Textregeln;
//! die Einordnung der OSM-Tags steht in `geo-osm`, die Rangfolge in `geo-suche`.

use crate::{normalisiere, Land};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZielArt {
    Poi,
    Halt,
}

impl ZielArt {
    pub fn code(self) -> u32 {
        match self {
            ZielArt::Poi => 0,
            ZielArt::Halt => 1,
        }
    }

    pub fn aus_code(c: u32) -> ZielArt {
        if c == 1 {
            ZielArt::Halt
        } else {
            ZielArt::Poi
        }
    }
}

/// Ortschaft aus OSM (`place=*`) als Ziel: Photon liefert zu "Flensburg" die Stadt selbst. Rückgabe: Ranggewicht.
pub fn ort_gewicht(unterart: &str) -> Option<f64> {
    match unterart {
        "city" => Some(1.25),
        "town" => Some(1.20),
        "village" => Some(1.10),
        "suburb" => Some(1.05),
        _ => None,
    }
}

/// Grobe Kategorie eines Ziels (Wertebereich der Antwort `category`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kategorie {
    EssenTrinken,
    Einkaufen,
    Gesundheit,
    Dienstleistung,
    Freizeit,
    Verkehr,
    Unterkunft,
    Bildung,
}

impl Kategorie {
    pub const ALLE: [Kategorie; 8] = [
        Kategorie::EssenTrinken,
        Kategorie::Einkaufen,
        Kategorie::Gesundheit,
        Kategorie::Dienstleistung,
        Kategorie::Freizeit,
        Kategorie::Verkehr,
        Kategorie::Unterkunft,
        Kategorie::Bildung,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kategorie::EssenTrinken => "essen_trinken",
            Kategorie::Einkaufen => "einkaufen",
            Kategorie::Gesundheit => "gesundheit",
            Kategorie::Dienstleistung => "dienstleistung",
            Kategorie::Freizeit => "freizeit",
            Kategorie::Verkehr => "verkehr",
            Kategorie::Unterkunft => "unterkunft",
            Kategorie::Bildung => "bildung",
        }
    }

    pub fn code(self) -> u32 {
        Kategorie::ALLE.iter().position(|k| *k == self).unwrap_or(0) as u32
    }

    pub fn aus_code(c: u32) -> Kategorie {
        Kategorie::ALLE
            .get(c as usize)
            .copied()
            .unwrap_or(Kategorie::Dienstleistung)
    }
}

/// Ein Ziel vor dem Schreiben des Index.
#[derive(Clone, Debug, PartialEq)]
pub struct Ziel {
    pub art: ZielArt,
    pub name: String,
    /// Marke (`brand`), falls vom Namen verschieden oder zusätzlich angegeben
    pub marke: Option<String>,
    pub kategorie: Kategorie,
    /// OSM-Wert der Art ("supermarket", "kebab" ...) oder "haltestelle"
    pub unterart: Arc<str>,
    /// "Straße Nummer" nach `addr:*`, falls vorhanden
    pub adresse: Option<String>,
    pub plz: Option<Arc<str>>,
    pub ort: Option<Arc<str>>,
    pub lat: f64,
    pub lon: f64,
    pub land: Option<Land>,
    pub staat: u16,
    /// nur Haltestellen: DHID aus der zHV
    pub stop_id: Option<String>,
}

/// Wortlisten für die Suche: normalisiert (Umlaute, Bindestriche) und mit festen Kurzformen aufgelöst.
/// "Hbf" -> "hauptbahnhof", "Bf"/"Bhf" -> "bahnhof", "Str" -> "strasse". Ein angetipptes "Westr" bleibt, wie es ist (die Auflösung von
/// "Holstenstr" zu "Holstenstrasse" macht die Suche als zweite Fassung, sonst würde jedes Präfix auf "str" umgedeutet).
pub fn such_woerter(s: &str) -> Vec<String> {
    // Klammern, Schrägstriche und Ähnliches trennen Wörter ("Husum(Nordsee)", "S+U", "Hbf/ZOB")
    normalisiere(&s.replace(['(', ')', '[', ']', '/', ',', ';', '+'], " "))
        .split(' ')
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "hbf" | "hauptbf" | "hauptbhf" => "hauptbahnhof".to_string(),
            "bf" | "bhf" => "bahnhof".to_string(),
            "str" => "strasse".to_string(),
            w => w.to_string(),
        })
        .collect()
}

/// Heißt eine Haltestelle wie ihre Gemeinde ("Neumünster" in Neumünster), ist sie in der zHV die Hauptstation des Ortes; die zHV nennt sie
/// nicht "Hbf". Für die Suche gelten dann "Bahnhof" und "Hauptbahnhof" auch für sie (Schlüssel im Index und Bewertung).
pub fn ist_hauptstation(art: ZielArt, name: &str, ort: Option<&str>) -> bool {
    art == ZielArt::Halt && ort.is_some_and(|o| such_woerter(o).concat() == such_woerter(name).concat())
}

/// Was eine Haltestelle oder eine Eingabe als Station bezeichnet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Hauptbahnhof,
    Bahnhof,
    Busbahnhof,
    /// Haltestelle, die wie ihre Gemeinde heißt (siehe `ist_hauptstation`)
    Ortsmitte,
}

fn stationswort(w: &str) -> Option<Station> {
    match w {
        "hauptbahnhof" => Some(Station::Hauptbahnhof),
        "bahnhof" => Some(Station::Bahnhof),
        "zob" | "busbahnhof" | "omnibusbahnhof" => Some(Station::Busbahnhof),
        _ => None,
    }
}

/// Eingabe "Ort + Stationswort" in beliebiger Reihenfolge: (Station, übrige Wörter).
pub fn station_gesucht(woerter: &[String]) -> Option<(Station, Vec<&str>)> {
    let station = woerter.iter().find_map(|w| stationswort(w))?;
    let rest = woerter
        .iter()
        .filter(|w| stationswort(w).is_none())
        .map(String::as_str)
        .collect();
    Some((station, rest))
}

/// Text ohne Zusätze zwischen `auf` und `zu`.
fn ohne_zusatz(s: &str, auf: char, zu: char) -> String {
    let mut tiefe = 0usize;
    s.chars()
        .filter(|&c| {
            if c == auf {
                tiefe += 1;
            }
            let behalten = tiefe == 0;
            if c == zu {
                tiefe = tiefe.saturating_sub(1);
            }
            behalten
        })
        .map(|c| if c == auf || c == zu { ' ' } else { c })
        .collect()
}

/// Ist diese Haltestelle **die** Station ihres Ortes? Der Name besteht nur aus dem Ort und dem Stationswort ("Kiel Hbf",
/// "S+U Berlin Hauptbahnhof [Gleis 1-8]", "Frankfurt (Main) Hauptbahnhof", "Hauptbahnhof" in Stuttgart) oder ist der Ort selbst
/// ("Rendsburg"). "Lübeck Hbf/Beim Retteich" und "Kiel Bahnhof (Fähre)" sind es nicht.
pub fn station_des_ortes(art: ZielArt, name: &str, ort: Option<&str>) -> Option<Station> {
    if art != ZielArt::Halt {
        return None;
    }
    let ort = such_woerter(ort?);
    let ohne_gleise = ohne_zusatz(name, '[', ']');
    let kern = |n: &str| -> Option<Station> {
        let mut station = None;
        for w in such_woerter(n) {
            match stationswort(&w) {
                Some(s) => station = Some(s),
                None if w == "s" || w == "u" || ort.contains(&w) => {}
                None => return None,
            }
        }
        station.or_else(|| (such_woerter(n).concat() == ort.concat()).then_some(Station::Ortsmitte))
    };
    // ein Klammerzusatz am Hauptbahnhof oder Ortsnamen ("(U, Tram)", "(Nordsee)") zählt nicht, an "Bahnhof" schon ("(Fähre)")
    match kern(&ohne_zusatz(&ohne_gleise, '(', ')')) {
        Some(Station::Bahnhof) => kern(&ohne_gleise),
        k => k,
    }
}

/// Deutsche Suchbegriffe je Unterart (nur belegte OSM-Werte; kein Raten). Die Begriffe machen "Döner Neumünster" auch dann
/// findbar, wenn der Name des Imbisses keinen dieser Begriffe enthält.
const ARTEN: &[(&[&str], &str)] = &[
    (&["supermarket"], "Supermarkt Lebensmittel"),
    (&["convenience"], "Kiosk Spätkauf"),
    (&["bakery"], "Bäckerei Bäcker"),
    (&["butcher"], "Metzgerei Fleischerei"),
    (&["kiosk"], "Kiosk"),
    (&["chemist"], "Drogerie"),
    (&["clothes"], "Bekleidung Mode"),
    (&["shoes"], "Schuhe"),
    (&["books"], "Buchhandlung"),
    (&["electronics"], "Elektronik"),
    (&["hardware", "doityourself"], "Baumarkt"),
    (&["furniture"], "Möbel"),
    (&["mall"], "Einkaufszentrum"),
    (&["department_store"], "Kaufhaus"),
    (&["florist"], "Blumen Florist"),
    (&["car", "car_repair"], "Autohaus Werkstatt"),
    (&["pharmacy"], "Apotheke"),
    (&["doctors"], "Arzt Arztpraxis"),
    (&["dentist"], "Zahnarzt"),
    (&["hospital"], "Krankenhaus Klinik"),
    (&["clinic"], "Klinik"),
    (&["veterinary"], "Tierarzt"),
    (&["optician"], "Optiker"),
    (&["restaurant"], "Restaurant"),
    (&["cafe"], "Cafe Kaffee"),
    (&["fast_food"], "Imbiss Schnellrestaurant"),
    (&["kebab"], "Döner Kebab Imbiss"),
    (&["pub", "bar"], "Kneipe Bar"),
    (&["biergarten"], "Biergarten"),
    (&["ice_cream"], "Eisdiele Eis"),
    (&["fuel"], "Tankstelle"),
    (&["car_rental"], "Autovermietung"),
    (&["car_wash"], "Autowäsche"),
    (&["charging_station"], "Ladestation"),
    (&["parking"], "Parkplatz Parkhaus"),
    (&["hotel"], "Hotel"),
    (&["hostel"], "Hostel Herberge"),
    (&["guest_house"], "Pension Gästehaus"),
    (&["bank"], "Bank"),
    (&["atm"], "Geldautomat"),
    (&["post_office"], "Post"),
    (&["townhall"], "Rathaus"),
    (&["police"], "Polizei"),
    (&["fire_station"], "Feuerwehr"),
    (&["hairdresser"], "Friseur"),
    (&["school"], "Schule"),
    (&["kindergarten"], "Kita Kindergarten"),
    (&["university"], "Universität Hochschule"),
    (&["college"], "Hochschule"),
    (&["library"], "Bibliothek Bücherei"),
    (&["cinema"], "Kino"),
    (&["theatre"], "Theater"),
    (&["museum"], "Museum"),
    (&["park"], "Park"),
    (&["swimming_pool"], "Schwimmbad"),
    (&["fitness_centre"], "Fitnessstudio"),
    (&["sports_centre"], "Sporthalle Sportzentrum"),
    (&["stadium"], "Stadion"),
    (&["place_of_worship"], "Kirche"),
    (&["zoo"], "Zoo Tierpark"),
    (&["attraction"], "Sehenswürdigkeit"),
    (&["haltestelle"], "Haltestelle"),
];

/// Suchbegriffe zu einer Unterart (leer, wenn keine belegt ist).
pub fn art_begriffe(unterart: &str) -> &'static str {
    ARTEN.iter().find(|(k, _)| k.contains(&unterart)).map_or("", |(_, v)| v)
}

/// Alle einzelnen Art-Wörter der Tabelle, normalisiert (mindestens 4 Zeichen): Grundlage für die Zerlegung von "Dönerladen".
pub fn art_woerter() -> &'static [String] {
    static W: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let mut w: Vec<String> = ARTEN
            .iter()
            .flat_map(|(_, v)| such_woerter(v))
            .filter(|w| w.chars().count() >= 4)
            .collect();
        w.sort();
        w.dedup();
        w
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kurzformen_werden_aufgeloest() {
        assert_eq!(such_woerter("Kiel Hbf"), ["kiel", "hauptbahnhof"]);
        assert_eq!(such_woerter("Kiel Hauptbf"), ["kiel", "hauptbahnhof"]);
        assert_eq!(such_woerter("Neumünster Bhf."), ["neumuenster", "bahnhof"]);
        assert_eq!(
            such_woerter("Holstenstr 10"),
            ["holstenstr", "10"],
            "Präfix bleibt Präfix"
        );
        assert_eq!(such_woerter("Westr"), ["westr"]);
        assert_eq!(such_woerter("Ost-West  Str."), ["ost", "west", "strasse"]);
        assert!(such_woerter("  ").is_empty());
    }

    #[test]
    fn hauptstation_nur_bei_haltestelle_mit_dem_namen_der_gemeinde() {
        assert!(ist_hauptstation(ZielArt::Halt, "Neumünster", Some("Neumünster")));
        assert!(ist_hauptstation(ZielArt::Halt, "Neumuenster", Some("Neumünster")));
        assert!(!ist_hauptstation(ZielArt::Halt, "Neumünster ZOB", Some("Neumünster")));
        assert!(!ist_hauptstation(ZielArt::Poi, "Neumünster", Some("Neumünster")));
        assert!(!ist_hauptstation(ZielArt::Halt, "Neumünster", None));
    }

    #[test]
    fn codes_sind_umkehrbar() {
        for k in Kategorie::ALLE {
            assert_eq!(Kategorie::aus_code(k.code()), k);
        }
        assert_eq!(ZielArt::aus_code(ZielArt::Halt.code()), ZielArt::Halt);
        assert_eq!(ZielArt::aus_code(ZielArt::Poi.code()), ZielArt::Poi);
    }

    #[test]
    fn art_woerter_sind_normalisiert_und_enthalten_die_tabelle() {
        let w = art_woerter();
        for erwartet in ["doener", "apotheke", "supermarkt", "baeckerei", "imbiss"] {
            assert!(w.iter().any(|x| x == erwartet), "{erwartet} fehlt");
        }
        assert!(w.iter().all(|x| x.chars().count() >= 4));
    }

    #[test]
    fn begriffe_nur_fuer_belegte_arten() {
        assert!(art_begriffe("kebab").contains("Döner"));
        assert_eq!(art_begriffe("gibt_es_nicht"), "");
    }
}
