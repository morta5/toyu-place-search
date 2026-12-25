//! Eine Suche für Adressen, Straßen, Orte von Interesse (POI) und Haltestellen in **einer** nach Relevanz sortierten Liste.
//!
//! Rangfolge (deterministisch, ohne Lernverfahren; die Zahlen stehen auch in `docs/04`, Abschnitt 4.10):
//!
//! `rang = Namensgüte × Artgewicht × Kettenfaktor / (1 + Abstand_km / 25)`
//!
//! * **Namensgüte** (`score`, 0..1): exakt > Präfix > Wortanfang > Kontext > Teilstring > unscharf (Tabelle in `ziele.rs`, für Straßen
//!   die bestehenden Stufen in `autocomplete.rs`; beide auf derselben Skala).
//! * **Artgewicht** (moderat): Adresse 1,10 (die Eingabe nannte eine Hausnummer, ein Treffer ist genau das Gesuchte), Straße 1,00,
//!   Haltestelle 1,00, Ort von Interesse 0,97.
//! * **Kettenfaktor** nur für Orte von Interesse: `1 + 0,02 × Stufe` mit Stufe 0..3 aus der **gezählten** Zahl gleichnamiger Ziele in
//!   Deutschland (unter 10 / 100 / 1000 / mehr). Das ist Bekanntheit, gemessen am Datenbestand; kein Lernverfahren, keine Klickdaten.
//! * **Nähe** zur übergebenen Kartenmitte; ohne Kartenmitte entfällt der Nenner (Abstand 0).
//! * Gleicher Rang: höhere Namensgüte, dann Art (Adresse, Straße, Haltestelle, POI), dann Name, dann Kennung.
//! * Station eines Ortes (`geo_core::station_des_ortes`) zu "Ort + Hbf/Bf/ZOB": Namensgüte wie in `ziele.rs`, Artgewicht 1,05.
//! * Nennt die Eingabe neben anderem den Ort eines Ziels, zählt dessen Abstand nur zu einem Zehntel.
//! * Zwei Einträge derselben Haltestelle in unter 400 m ("Kiel Hbf", "Kiel Hauptbahnhof") erscheinen einmal.
//! * Ein guter Treffer (Namensgüte ab 0,85) verdrängt alle Treffer unter 0,5 (schwache Nachzügler).

use crate::autocomplete::{stadt_im_text, stadt_kandidaten};
use crate::ziele::{naehe, GEWICHT_ADRESSE, GEWICHT_STRASSE};
use crate::{
    abstand_zu, autocomplete, parse_anschrift_mit, stadt_passt, suche_ziele, validate, AutoAnfrage, StrassenTreffer,
    Validierung,
};
use geo_core::ZielArt;
use geo_index::{Index, ZielRef};

#[derive(Clone, Debug, Default)]
pub struct SuchAnfrage {
    pub query: String,
    pub city: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub limit: usize,
    /// Welche Arten gesucht werden (Bits `ART_*`); 0 = alle
    pub arten: u8,
    /// ISO-Kennung: nur Treffer dieses Staats
    pub land: Option<String>,
    /// PLZ als eigenes Feld: grenzt die Straßensuche ein
    pub plz: Option<String>,
}

/// Abschlag für eine Straße außerhalb des genannten Orts.
const ANDERER_ORT: f64 = 0.5;

pub const ART_ADRESSE: u8 = 1;
pub const ART_STRASSE: u8 = 2;
pub const ART_HALT: u8 = 4;
pub const ART_POI: u8 = 8;
pub const ART_ALLE: u8 = 15;

#[derive(Clone, Debug)]
pub enum Gegenstand {
    Strasse(StrassenTreffer),
    Adresse(Validierung),
    Ziel(ZielRef),
}

#[derive(Clone, Debug)]
pub struct Fund {
    pub gegenstand: Gegenstand,
    /// Namensgüte 0..1
    pub score: f64,
    /// Rang für die Sortierung (siehe Kopf der Datei)
    pub rang: f64,
    pub abstand_km: Option<f64>,
    /// Staat des Treffers (`Index::staat`)
    pub staat: u16,
}

fn art_ordnung(g: &Gegenstand) -> u8 {
    match g {
        Gegenstand::Adresse(_) => 0,
        Gegenstand::Strasse(_) => 1,
        Gegenstand::Ziel(z) if z.art == ZielArt::Halt => 2,
        Gegenstand::Ziel(_) => 3,
    }
}

fn sortiername(g: &Gegenstand) -> &str {
    match g {
        Gegenstand::Adresse(v) => v.street_name.as_deref().unwrap_or(""),
        Gegenstand::Strasse(s) => &s.strasse.name,
        Gegenstand::Ziel(z) => &z.name,
    }
}

fn kennung(g: &Gegenstand) -> u32 {
    match g {
        Gegenstand::Adresse(v) => v.address_id.unwrap_or(0),
        Gegenstand::Strasse(s) => s.strasse.id,
        Gegenstand::Ziel(z) => z.id,
    }
}

/// "Kiel Holstenstraße 10" -> "Holstenstraße 10, Kiel": die ersten ein bis drei Wörter sind ein bekannter Ort.
fn ort_nach_hinten(idx: &Index, q: &str) -> Option<String> {
    let w: Vec<&str> = q.split_whitespace().collect();
    (1..=3.min(w.len().saturating_sub(2)))
        .rev()
        .find(|&n| {
            idx.ort_bekannt(&geo_core::normalisiere_kompakt(&w[..n].join(" ")))
                .is_some()
        })
        .map(|n| format!("{}, {}", w[n..].join(" "), w[..n].join(" ")))
}

/// So nah beieinander sind zwei gleich benannte Haltestellen eine.
const GLEICHE_HALTESTELLE_KM: f64 = 0.4;

/// Behält je Haltestelle den bestplatzierten Eintrag.
fn halte_einmal(funde: &mut Vec<Fund>) {
    let mut gesehen: Vec<(String, f64, f64)> = Vec::new();
    funde.retain(|f| {
        let Gegenstand::Ziel(z) = &f.gegenstand else {
            return true;
        };
        if z.art != ZielArt::Halt {
            return true;
        }
        // die Station eines Ortes heißt je nach Eintrag "Hbf", "Hauptbahnhof" oder wie der Ort; der ZOB ist eine eigene
        let name = match geo_core::station_des_ortes(z.art, &z.name, z.ort.as_deref()) {
            Some(geo_core::Station::Busbahnhof) | None => geo_core::such_woerter(&z.name).concat(),
            Some(_) => format!("station {}", z.ort.as_deref().unwrap_or_default()),
        };
        let doppelt = gesehen
            .iter()
            .any(|(n, la, lo)| *n == name && geo_core::haversine_km(*la, *lo, z.lat, z.lon) < GLEICHE_HALTESTELLE_KM);
        if !doppelt {
            gesehen.push((name, z.lat, z.lon));
        }
        !doppelt
    });
}

/// So weit darf das Haus entfernt sein, dessen Anschrift ein Ort ohne eigene Angabe bekommt.
const ANSCHRIFT_AM_ORT_KM: f64 = 0.1;

/// Orte von Interesse ohne `addr:street`/`addr:housenumber` bekommen Straße und Nummer des Hauses an ihrer Lage; steht dort nur eine
/// Straße, nur diese (nie eine geratene Nummer). Eigene Angaben bleiben.
fn anschrift_ergaenzen(idx: &Index, z: &mut ZielRef) {
    if z.art != ZielArt::Poi || geo_core::ort_gewicht(&z.unterart).is_some() {
        return;
    }
    let hat_nummer = |a: &str| {
        a.rsplit_once(' ')
            .is_some_and(|(_, n)| n.starts_with(|c: char| c.is_ascii_digit()))
    };
    if z.adresse.as_deref().is_some_and(hat_nummer) {
        return;
    }
    let v = crate::reverse(idx, z.lat, z.lon, Some(ANSCHRIFT_AM_ORT_KM));
    let Some(strasse) = v.street_name.filter(|_| v.exists) else {
        return;
    };
    // nur die Nummer derselben Straße ergänzen, wenn das Ziel schon eine Straße nennt
    if z.adresse
        .as_deref()
        .is_some_and(|a| geo_core::normalisiere_strasse(a) != geo_core::normalisiere_strasse(&strasse))
    {
        return;
    }
    // eine Straße, deren Name auf eine Zahl endet ("B 76"), sähe ohne Nummer wie eine Nummer aus
    match v.house_number.filter(|n| n != "0") {
        Some(n) => z.adresse = Some(format!("{strasse} {n}")),
        None if !hat_nummer(&strasse) => z.adresse = Some(strasse),
        None => return,
    }
    z.plz = z.plz.take().or(v.postal_code);
    z.ort = z.ort.take().or(v.city);
}

pub fn suche(idx: &Index, a: &SuchAnfrage) -> Vec<Fund> {
    let limit = a.limit.clamp(1, 100);
    let arten = if a.arten == 0 { ART_ALLE } else { a.arten };
    let lage = a.lat.zip(a.lon);
    let anschrift = parse_anschrift_mit(
        &a.query,
        &|t| idx.ort_bekannt(&geo_core::normalisiere_kompakt(t)).is_some(),
        &geo_core::postleitzahl::PlzFormen::aus(&idx.meta.plz_formen),
    );
    let stadt = a.city.clone().or_else(|| anschrift.ort.clone());
    let mut funde: Vec<Fund> = Vec::new();

    // Adresse: nur, wenn die Eingabe eine Hausnummer nennt und es sie gibt
    // Straßenteil ohne Ort, PLZ und Hausnummer; Ort und PLZ filtern die Straßensuche (siehe autocomplete.rs)
    let strassentext = if anschrift.strasse.is_empty() {
        a.query.clone()
    } else {
        anschrift.strasse.clone()
    };
    if let Some(hn) = anschrift.hausnummer.as_ref().filter(|_| arten & ART_ADRESSE != 0) {
        let v = validate(idx, &anschrift.strasse, hn, stadt.as_deref(), a.lat, a.lon);
        let im_staat = |n: u16| {
            a.land
                .as_deref()
                .map_or(true, |l| idx.staat(n).is_some_and(|x| x.0.eq_ignore_ascii_case(l)))
        };
        if im_staat(v.staat) && v.exists && v.latitude.is_some() && v.house_number.as_deref() != Some("0") {
            let score = v.confidence.unwrap_or(1.0).clamp(0.0, 1.0);
            let abstand = v.distance_km.filter(|_| lage.is_some());
            funde.push(Fund {
                // eine ungefähre Lage kostet Sicherheit, nicht den ersten Platz: die Anschrift ist, was eingegeben wurde
                rang: if v.approximate { score / 0.9 } else { score } * GEWICHT_ADRESSE,
                score,
                abstand_km: abstand,
                staat: v.staat,
                gegenstand: Gegenstand::Adresse(v),
            });
        }
    }

    // Ort vor der Straße mit Hausnummer und ohne Komma ("Kiel Holstenstraße 10"): noch einmal mit dem Ort hinten
    if funde.is_empty() && anschrift.hausnummer.is_some() && a.city.is_none() && !a.query.contains(',') {
        if let Some(umgestellt) = ort_nach_hinten(idx, &a.query) {
            let mehr = suche(
                idx,
                &SuchAnfrage {
                    query: umgestellt,
                    ..a.clone()
                },
            );
            if mehr
                .first()
                .is_some_and(|f| matches!(f.gegenstand, Gegenstand::Adresse(_)))
            {
                return mehr;
            }
        }
    }

    // Straßen
    let strassen = if arten & ART_STRASSE != 0 {
        autocomplete(
            idx,
            &AutoAnfrage {
                query: strassentext.clone(),
                city: stadt.clone(),
                land: a.land.clone(),
                plz: a.plz.clone().or_else(|| anschrift.plz.clone()),
                lat: a.lat,
                lon: a.lon,
                limit,
            },
        )
    } else {
        vec![]
    };
    let mut strassen = strassen;
    if arten & ART_STRASSE != 0 && strassen.iter().all(|t| t.score < 0.99) {
        for lang in geo_core::ausgeschrieben(&strassentext) {
            let mehr = suche(
                idx,
                &SuchAnfrage {
                    query: a.query.replacen(&strassentext, &lang, 1),
                    ..a.clone()
                },
            );
            if mehr.first().is_some_and(|f| f.score >= 0.85) {
                return mehr;
            }
        }
    }
    // Die Straßensuche weicht auf alle Orte aus, wenn es die Straße im genannten Ort nicht gibt. Solche Treffer stehen
    // hinter dem, was im genannten Ort liegt ("Rathaus Neumünster"). Führt die Straße den Ort im Namen, war er Teil des Namens.
    // Ohne Komma und Hausnummer ("Rathaus Neumünster") erkennt erst die Straßensuche den Ort am Ende
    let im_text = || stadt_im_text(idx, &geo_core::normalisiere_strasse(&strassentext)).map(|(_, ort)| ort);
    let orte = stadt
        .clone()
        .or_else(im_text)
        .map(|o| stadt_kandidaten(&o))
        .unwrap_or_default();
    let mut strasse_getroffen = false;
    for t in strassen.drain(..) {
        // nur der Rang sinkt: die Güte des Namens bleibt, wie sie in der Antwort steht
        let name = geo_core::normalisiere_kompakt(&t.strasse.name);
        let anderswo = !orte.is_empty()
            && !orte
                .iter()
                .any(|o| stadt_passt(&t.strasse, o) || name.contains(o.as_str()));
        let abschlag = if anderswo { ANDERER_ORT } else { 1.0 };
        strasse_getroffen |= !anderswo && t.score >= 0.99;
        let abstand = lage.map(|(la, lo)| abstand_zu(&t.strasse, la, lo));
        funde.push(Fund {
            rang: t.score * abschlag * GEWICHT_STRASSE * naehe(abstand),
            score: t.score,
            abstand_km: abstand,
            staat: t.strasse.staat,
            gegenstand: Gegenstand::Strasse(t),
        });
    }

    // Orte von Interesse und Haltestellen
    let ziele = if arten & (ART_HALT | ART_POI) != 0 {
        // beim Staatsfilter mehr holen, als gebraucht wird: gefiltert wird danach
        let mehr = if a.land.is_some() { limit * 20 } else { limit };
        suche_ziele(idx, &a.query, lage, a.city.as_deref(), mehr)
    } else {
        vec![]
    };
    // Nennt die Eingabe (ohne Hausnummer) genau eine Straße, zählen nur Ziele, die so heißen (etwa die Haltestelle
    // "Kieler Straße"), nicht die vielen, die dort bloß liegen
    let strasse_genannt = anschrift.hausnummer.is_none() && strasse_getroffen;
    for t in ziele
        .into_iter()
        .filter(|t| !strasse_genannt || t.score >= 0.75)
        .filter(|t| {
            a.land.as_deref().map_or(true, |l| {
                idx.staat(t.ziel.staat).is_some_and(|x| x.0.eq_ignore_ascii_case(l))
            })
        })
        .filter(|t| match t.ziel.art {
            ZielArt::Halt => arten & ART_HALT != 0,
            ZielArt::Poi => arten & ART_POI != 0,
        })
    {
        funde.push(Fund {
            rang: t.rang,
            score: t.score,
            abstand_km: t.abstand_km,
            staat: t.ziel.staat,
            gegenstand: Gegenstand::Ziel(t.ziel),
        });
    }

    funde.sort_by(|x, y| {
        y.rang
            .total_cmp(&x.rang)
            .then_with(|| y.score.total_cmp(&x.score))
            .then_with(|| art_ordnung(&x.gegenstand).cmp(&art_ordnung(&y.gegenstand)))
            .then_with(|| sortiername(&x.gegenstand).cmp(sortiername(&y.gegenstand)))
            .then_with(|| kennung(&x.gegenstand).cmp(&kennung(&y.gegenstand)))
    });
    if funde.iter().any(|f| f.score >= 0.85) {
        funde.retain(|f| f.score >= 0.5);
    }
    halte_einmal(&mut funde);
    funde.truncate(limit);
    for f in &mut funde {
        if let Gegenstand::Ziel(z) = &mut f.gegenstand {
            anschrift_ergaenzen(idx, z);
        }
    }
    funde
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdaten::kiel;
    use geo_core::{Kategorie, ZielArt};

    /// Kartenmitten: Kiel Hauptbahnhof, Südrand von Kiel (nahe der zweiten Penny-Filiale), Neumünster Zentrum, Flensburg.
    const KIEL_HBF: (f64, f64) = (54.3155, 10.1307);
    const KIEL_SUED: (f64, f64) = (54.3060, 10.1255);
    const NEUMUENSTER: (f64, f64) = (54.0735, 9.9800);
    const WESTRING: (f64, f64) = (54.3460, 10.1220);

    /// Gold-Index (mit Musterwalde, PLZ 29999) ohne Standort.
    fn adressfrage(q: &str) -> Vec<Fund> {
        suche(
            crate::testdaten::gold(),
            &SuchAnfrage {
                query: q.into(),
                limit: 10,
                ..Default::default()
            },
        )
    }

    /// Wer eine Straße mit Ort eingibt, meint die Straße: keine Geschäfte, die nur dort liegen (gemeldet mit
    /// "Kieler Straße Neumünster": Treffer "... Kieler Straße 515" und Ähnliches).
    #[test]
    fn strasse_mit_ort_bringt_keine_ziele_die_nur_dort_liegen() {
        let f = suche(
            kiel(),
            &SuchAnfrage {
                query: "Holstenstraße Kiel".into(),
                limit: 10,
                ..Default::default()
            },
        );
        assert!(matches!(&f[0].gegenstand, Gegenstand::Strasse(s) if s.strasse.name == "Holstenstraße"));
        for x in &f {
            if let Gegenstand::Ziel(z) = &x.gegenstand {
                assert!(
                    z.name.contains("Holstenstraße"),
                    "nur an der Straße gelegen: {}",
                    z.name
                );
            }
        }
    }

    #[test]
    fn anschriftsformen_finden_die_strasse_in_musterwalde() {
        for q in [
            "An den Gärten, 29999 Musterwalde",
            "An den Gärten 29999 Musterwalde",
            "29999 Musterwalde, An den Gärten",
            "Musterwalde, An den Gärten",
            "An den Gaerten, 29999 Musterwalde",
            "an den gärten musterwalde",
            "An den Gärten 29999",
            "An den Gärten 1, Musterwalde",
            "Musterwalde, An den Gärten 1",
            "29999 Musterwalde, An den Gärten 1",
            "An den Gärten 1, 29999 Musterwalde",
            "An den Gärten 1 29999 Musterwalde",
            "An den Gärten, 29999 Musterwalde-Hinterort",
        ] {
            let f = adressfrage(q);
            let erster = f.first().unwrap_or_else(|| panic!("{q}: leer"));
            let (name, ort) = match &erster.gegenstand {
                Gegenstand::Strasse(s) => (s.strasse.name.clone(), s.strasse.ort.clone()),
                Gegenstand::Adresse(v) => (
                    v.street_name.clone().unwrap_or_default(),
                    v.city.clone().unwrap_or_default(),
                ),
                Gegenstand::Ziel(_) => panic!("{q}: Ziel statt Straße"),
            };
            assert_eq!((name.as_str(), ort.as_str()), ("An den Gärten", "Musterwalde"), "{q}");
        }
    }

    #[test]
    fn strasse_mit_komma_plz_und_ort_findet_die_strasse() {
        for q in [
            "An den Gärten, 29999 Musterwalde",
            "An den Gärten Musterwalde",
            "An den Gärten 29999 Musterwalde",
        ] {
            let f = adressfrage(q);
            assert!(!f.is_empty(), "{q}: leer");
            match &f[0].gegenstand {
                Gegenstand::Strasse(s) => assert_eq!(
                    (s.strasse.name.as_str(), s.strasse.ort.as_str()),
                    ("An den Gärten", "Musterwalde"),
                    "{q}"
                ),
                _ => panic!("{q}: keine Straße"),
            }
        }
    }

    fn frage(q: &str, lage: Option<(f64, f64)>) -> Vec<Fund> {
        suche(
            kiel(),
            &SuchAnfrage {
                query: q.into(),
                lat: lage.map(|l| l.0),
                lon: lage.map(|l| l.1),
                limit: 10,
                ..Default::default()
            },
        )
    }

    fn name(f: &Fund) -> String {
        match &f.gegenstand {
            Gegenstand::Strasse(s) => format!("strasse:{}:{}", s.strasse.name, s.strasse.ort),
            Gegenstand::Adresse(v) => format!(
                "adresse:{} {}:{}",
                v.street_name.clone().unwrap_or_default(),
                v.house_number.clone().unwrap_or_default(),
                v.city.clone().unwrap_or_default()
            ),
            Gegenstand::Ziel(z) => format!(
                "{}:{}:{}",
                if z.art == ZielArt::Halt { "halt" } else { "poi" },
                z.name,
                z.ort.clone().unwrap_or_default()
            ),
        }
    }

    fn namen(v: &[Fund]) -> Vec<String> {
        v.iter().map(name).collect()
    }

    fn ziel(f: &Fund) -> &ZielRef {
        match &f.gegenstand {
            Gegenstand::Ziel(z) => z,
            _ => panic!("kein Ziel: {}", name(f)),
        }
    }

    #[test]
    fn gold_penny_in_kiel_naechste_filiale_zuerst_dubletten_sauber() {
        let r = frage("Penny", Some(KIEL_HBF));
        // vier Filialen: Kiel Holstenstraße 15 (Knoten und Fläche sind eine), Kiel Süd, Neumünster, Flensburg
        assert_eq!(r.len(), 4, "{:?}", namen(&r));
        assert!(r.iter().all(|f| ziel(f).name == "Penny"));
        assert_eq!(
            ziel(&r[0]).adresse.as_deref(),
            Some("Holstenstraße 15"),
            "{:?}",
            namen(&r)
        );
        assert_eq!(ziel(&r[1]).ort.as_deref(), Some("Kiel"));
        assert_eq!(ziel(&r[2]).ort.as_deref(), Some("Neumünster"));
        assert_eq!(ziel(&r[3]).ort.as_deref(), Some("Flensburg"));
        // die Kartenmitte entscheidet zwischen gleichwertigen Filialen
        let r = frage("Penny", Some(KIEL_SUED));
        assert_eq!(ziel(&r[0]).adresse, None, "Süd-Filiale ist hier näher");
        let r = frage("penny", Some(NEUMUENSTER));
        assert_eq!(ziel(&r[0]).ort.as_deref(), Some("Neumünster"));
        assert_eq!(ziel(&r[0]).marke.as_deref(), Some("Penny"));
        assert_eq!(ziel(&r[0]).kategorie, Kategorie::Einkaufen);
    }

    #[test]
    fn gold_doener_in_neumuenster() {
        let r = frage("Döner", Some(NEUMUENSTER));
        let n = namen(&r);
        assert_eq!(n[0], "poi:Mevlana Döner:Neumünster", "{n:?}");
        assert_eq!(
            n[1], "poi:Antalya Imbiss:Neumünster",
            "Art belegt (cuisine=kebab), Name ohne das Wort: {n:?}"
        );
        assert!(
            n.contains(&"poi:Dönerladen Holsten:Kiel".to_string()),
            "weit entfernt, aber gefunden: {n:?}"
        );
        assert!(!n.iter().any(|x| x.contains("Burger")), "{n:?}");
        // mit Ort im Text: nur Neumünster
        let r = frage("Döner Neumünster", Some(KIEL_HBF));
        assert_eq!(
            namen(&r),
            ["poi:Mevlana Döner:Neumünster", "poi:Antalya Imbiss:Neumünster"]
        );
    }

    #[test]
    fn gold_doenerladen_wird_als_doener_gesucht_und_der_exakte_name_bleibt_auffindbar() {
        for q in ["Dönerladen", "Döner Imbiss", "Döner Laden"] {
            let r = frage(q, Some(NEUMUENSTER));
            let n = namen(&r);
            assert_eq!(n[0], "poi:Mevlana Döner:Neumünster", "{q}: {n:?}");
            assert!(n.contains(&"poi:Antalya Imbiss:Neumünster".to_string()), "{q}: {n:?}");
        }
        // das Ziel, das wirklich "Dönerladen ..." heißt, ist mit seinem Namen weiter exakt zu finden
        let r = frage("Dönerladen Holsten", Some(KIEL_HBF));
        assert_eq!(name(&r[0]), "poi:Dönerladen Holsten:Kiel");
    }

    #[test]
    fn gold_getrennt_geschriebene_marke_findet_den_zusammengeschriebenen_namen() {
        for q in ["Mc Donalds", "McDonalds", "mc donald"] {
            let r = frage(q, Some(KIEL_HBF));
            assert_eq!(name(&r[0]), "poi:McDonald's:Kiel", "{q}: {:?}", namen(&r));
            assert_eq!(ziel(&r[0]).marke.as_deref(), Some("McDonald's"));
        }
    }

    #[test]
    fn gold_hauptstation_heisst_in_der_zhv_wie_der_ort_und_wird_auch_als_hbf_gefunden() {
        // zHV: die Hauptstation von Flensburg heißt "Flensburg"; "Flensburg ZOB" ist ein anderer Halt
        for q in ["Flensburg Hbf", "Flensburg Bahnhof", "Flensburg Hauptbahnhof"] {
            let r = frage(q, Some((54.78, 9.43)));
            assert_eq!(name(&r[0]), "halt:Flensburg:Flensburg", "{q}: {:?}", namen(&r));
            assert_eq!(ziel(&r[0]).stop_id.as_deref(), Some("de:01059:30000"));
        }
        // "Kiel Hbf" bleibt bei der Haltestelle, die so heißt (Name gleich Ort trifft dort nicht zu)
        assert_eq!(ziel(&frage("Kiel Hbf", Some(KIEL_HBF))[0]).name, "Kiel Hauptbahnhof");
    }

    #[test]
    fn gold_kiel_hbf_haltestelle_zuerst_mit_kennung() {
        for q in ["Kiel Hbf", "kiel hauptbahnhof", "Kiel Hauptbf", "Hbf Kiel"] {
            let r = frage(q, Some(KIEL_HBF));
            let z = ziel(&r[0]);
            assert_eq!(
                (z.art, z.name.as_str()),
                (ZielArt::Halt, "Kiel Hauptbahnhof"),
                "{q}: {:?}",
                namen(&r)
            );
            assert_eq!(z.stop_id.as_deref(), Some("de:01002:49076"), "{q}");
        }
        // ohne Kartenmitte und mit der falschen Stadt bleibt der Treffer oben, weil er der einzige gute ist
        assert_eq!(ziel(&frage("Kiel Hbf", None)[0]).name, "Kiel Hauptbahnhof");
        // "Hbf" allein: die nähere Haltestelle zuerst, die ferne folgt (Haltestellen stehen nicht am Ende)
        let r = frage("Hbf", Some(NEUMUENSTER));
        assert_eq!(ziel(&r[0]).name, "Neumünster Hauptbahnhof", "{:?}", namen(&r));
        assert_eq!(ziel(&r[1]).name, "Kiel Hauptbahnhof");
        // der OSM-Bahnhof ist kein POI
        assert!(frage("Kiel Hbf", None).iter().all(|f| ziel(f).art == ZielArt::Halt));
    }

    #[test]
    fn gold_holstenstrasse_10_adresse_zuerst_dann_strasse_haltestelle_und_ort_der_karte() {
        let r = frage("Holstenstraße 10", Some(KIEL_HBF));
        let n = namen(&r);
        assert_eq!(n[0], "adresse:Holstenstraße 10:Kiel", "{n:?}");
        assert!(n.contains(&"strasse:Holstenstraße:Kiel".to_string()), "{n:?}");
        // gleichnamige Straße in Neumünster: die Karte entscheidet
        let r = frage("Holstenstraße 10", Some(NEUMUENSTER));
        assert_eq!(name(&r[0]), "adresse:Holstenstraße 10:Neumünster", "{:?}", namen(&r));
        // ohne Nummer: Straße und gleichnamige Haltestelle vor der Apotheke, die nur "Holstenstraße" im Namen führt
        let r = frage("Holstenstraße", Some(KIEL_HBF));
        let n = namen(&r);
        let pos = |s: &str| {
            n.iter()
                .position(|x| x == s)
                .unwrap_or_else(|| panic!("{s} fehlt in {n:?}"))
        };
        assert!(
            pos("strasse:Holstenstraße:Kiel") < pos("poi:Holstenstraße Apotheke:Kiel"),
            "{n:?}"
        );
        assert!(
            pos("halt:Holstenstraße:Kiel") < pos("poi:Holstenstraße Apotheke:Kiel"),
            "{n:?}"
        );
    }

    #[test]
    fn gold_uni_westring_poi_mit_adresse_am_westring() {
        let r = frage("Uni Westring", Some(WESTRING));
        let n = namen(&r);
        assert_eq!(n[0], "poi:Universität Kiel Rechenzentrum:Kiel", "{n:?}");
        assert_eq!(ziel(&r[0]).adresse.as_deref(), Some("Westring 431"));
        assert_eq!(ziel(&r[0]).kategorie, Kategorie::Bildung);
        // die Universität in Neumünster hat keine Adresse am Westring
        assert!(!n.iter().any(|x| x.contains("Neumünster Außenstelle")), "{n:?}");
    }

    #[test]
    fn tippfehler_teilstring_und_flaeche_als_relation() {
        let r = frage("Peny", Some(KIEL_HBF));
        assert_eq!(ziel(&r[0]).name, "Penny", "{:?}", namen(&r));
        let r = frage("phienhof", None);
        assert_eq!(ziel(&r[0]).name, "Sophienhof", "Teilstring: {:?}", namen(&r));
        let r = frage("Sophien", None);
        assert_eq!(ziel(&r[0]).name, "Sophienhof");
        assert_eq!(ziel(&r[0]).kategorie, Kategorie::Einkaufen);
    }

    #[test]
    fn ort_im_parameter_filtert_und_die_antwort_ist_deterministisch() {
        let a = SuchAnfrage {
            query: "Penny".into(),
            city: Some("Neumünster".into()),
            limit: 10,
            ..Default::default()
        };
        let r = suche(kiel(), &a);
        assert_eq!(r.len(), 1);
        assert_eq!(ziel(&r[0]).ort.as_deref(), Some("Neumünster"));
        let x = namen(&frage("Penny", Some(KIEL_HBF)));
        for _ in 0..5 {
            assert_eq!(x, namen(&frage("Penny", Some(KIEL_HBF))));
        }
    }

    #[test]
    fn limit_leer_und_boese_eingaben() {
        let mut a = SuchAnfrage {
            query: "Penny".into(),
            limit: 2,
            ..Default::default()
        };
        assert_eq!(suche(kiel(), &a).len(), 2);
        a.limit = 1000;
        assert!(suche(kiel(), &a).len() <= 100);
        for q in ["", "   ", "%%%", "'; DROP TABLE streets;--", "a", "\u{0}"] {
            a.query = q.into();
            let _ = suche(kiel(), &a);
        }
        assert!(frage("", None).is_empty());
    }

    #[test]
    fn rang_ist_absteigend_sortiert_und_gute_treffer_verdraengen_schwache() {
        let r = frage("Penny", Some(KIEL_HBF));
        assert!(r.windows(2).all(|w| w[0].rang >= w[1].rang));
        let r = frage("Holstenstraße", Some(KIEL_HBF));
        assert!(r.windows(2).all(|w| w[0].rang >= w[1].rang));
        assert!(
            r.iter().all(|f| f.score >= 0.5),
            "schwache Nachzügler neben exakten Treffern"
        );
    }
}
