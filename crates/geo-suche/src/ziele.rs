//! Suche über Orte von Interesse (POI) und Haltestellen: Kandidaten über Wortanfangs-Schlüssel, Bewertung der Namensgüte,
//! Rückfall über Trigramme (Teilstring, Tippfehler). Die Rangfolge **über alle Arten hinweg** steht in `einheitlich.rs`.
//!
//! Namensgüte (`score`, 0..1, gleiche Skala wie die Straßensuche):
//!
//! | Klasse | Bedingung | Wert |
//! |---|---|---|
//! | exakt | kompakte Eingabe = kompakter Name | 1,00 (Marke: 0,97) |
//! | Präfix | kompakter Name beginnt mit der kompakten Eingabe | 0,85 + 0,15 · Anteil |
//! | Wortanfang | jedes Eingabewort ist Anfang eines eigenen Namenswortes | 0,70 + 0,15 · Anteil |
//! | Kontext | jedes Eingabewort passt auf ein Wort aus Name, Marke, Ort, Straße, PLZ oder Art-Begriff | 0,55 + 0,10 · Anteil im Namen |
//! | Teilstring | ein Eingabewort (mind. 4 Zeichen) steckt mitten in einem Namen | 0,50 + 0,10 · Anteil |
//! | unscharf | ein Eingabewort ist einem Namenswort ähnlich (Editierabstand, Ähnlichkeit ab 0,72) | 0,40 + 0,10 · Ähnlichkeit |

use geo_core::{
    aehnlichkeit, art_begriffe, haversine_km, normalisiere_kompakt, station_des_ortes, station_gesucht, such_woerter,
    Station, ZielArt,
};
use geo_index::{Index, ZielRef, ZELLE_LAT};
use std::collections::HashMap;

/// Mehr Schlüssel als das lassen einen Wortanfang als Kandidatenquelle ausscheiden ("a", "ber" im ganzen Land).
const MAX_SCHLUESSEL: usize = 20_000;
/// So viele Kandidaten werden höchstens einzeln bewertet (Zeitgrenze: p99 unter 50 ms, auch für "restaurant" in Berlin; gemessen in 4.10).
pub(crate) const MAX_KANDIDATEN: usize = 1_500;
const MAX_TRIGRAMM_LISTE: u64 = 150_000;
const MAX_UNSCHARF: usize = 500;

#[derive(Clone, Debug)]
pub struct ZielTreffer {
    pub ziel: ZielRef,
    /// Namensgüte 0..1 (siehe Tabelle im Kopf der Datei)
    pub score: f64,
    pub abstand_km: Option<f64>,
    /// Rang für die Sortierung: Namensgüte mit Artgewicht, Kettenfaktor und Nähe (siehe `einheitlich.rs`)
    pub rang: f64,
}

pub(crate) const GEWICHT_ADRESSE: f64 = 1.10;
pub(crate) const GEWICHT_STRASSE: f64 = 1.00;
const GEWICHT_HALT: f64 = 1.00;
const GEWICHT_POI: f64 = 0.97;
const KETTE_JE_STUFE: f64 = 0.02;
/// Entfernung, bei der der Rang auf die Hälfte fällt (km); wie bisher in der Straßensuche.
const NAEHE_KM: f64 = 25.0;

pub(crate) fn naehe(abstand_km: Option<f64>) -> f64 {
    1.0 / (1.0 + abstand_km.unwrap_or(0.0) / NAEHE_KM)
}

/// Aufschlag für die gesuchte Station ihres Ortes: sie steht vor einer gleich benannten Straße.
const GEWICHT_STATION: f64 = 1.05;

/// Namensgüte der Station eines Ortes für eine Eingabe "Ort + Hbf/Bf/ZOB" (auch nur "Hauptbahnhof"); Kopf der Datei.
fn stations_guete(z: &ZielRef, tokens: &[String]) -> Option<f64> {
    let (gesucht, rest) = station_gesucht(tokens)?;
    if z.art != ZielArt::Halt {
        return None;
    }
    let ort = such_woerter(z.ort.as_deref()?);
    let Some(station) = station_des_ortes(z.art, &z.name, z.ort.as_deref()) else {
        return ortsteil_guete(z, gesucht, &rest, &ort);
    };
    // unter mehreren Einträgen ist der ohne Zusatz die Station selbst ("Hauptbahnhof" vor "Hauptbahnhof (Pariser Platz)")
    let zusatz = if z.name.contains(['(', '[']) { 0.005 } else { 0.0 };
    if !rest.iter().all(|t| ort.iter().any(|w| wort_passt(w, t))) {
        return None;
    }
    use Station::{Bahnhof, Busbahnhof, Hauptbahnhof, Ortsmitte};
    match (gesucht, station) {
        (Busbahnhof, Busbahnhof) | (Bahnhof | Hauptbahnhof, Hauptbahnhof) | (Bahnhof, Bahnhof) => Some(1.0),
        // ohne Ort im Text ist eine Haltestelle, die nur wie ihr Dorf heißt, keine Antwort auf "Bahnhof"
        (Bahnhof | Hauptbahnhof, Ortsmitte) if !rest.is_empty() => Some(0.99),
        (Hauptbahnhof, Bahnhof) => Some(0.90),
        _ => None,
    }
    .map(|g| g - zusatz)
}

/// "Hamburg Altona Bahnhof": Bahnhof eines Ortsteils, den die zHV nur mit seinem Namen führt ("Hamburg, Hamburg-Altona").
fn ortsteil_guete(z: &ZielRef, gesucht: Station, rest: &[&str], ort: &[String]) -> Option<f64> {
    if gesucht != Station::Bahnhof {
        return None;
    }
    let ohne_ort = |w: &[&str]| -> Vec<String> {
        let w = w
            .iter()
            .filter(|w| !ort.iter().any(|o| o == *w) && !matches!(**w, "s" | "u"));
        w.map(|w| w.to_string()).collect()
    };
    let name = such_woerter(&z.name);
    let teil = ohne_ort(rest);
    let genannt = teil.len() < rest.len();
    let name: Vec<&str> = name.iter().map(String::as_str).collect();
    (genannt && !teil.is_empty() && ohne_ort(&name) == teil).then_some(0.90)
}

/// Nennt die Eingabe neben anderem den Ort des Ziels? Dann ist er gemeint, auch wenn er weit weg liegt.
fn ort_genannt(z: &ZielRef, tokens: &[String]) -> bool {
    z.ort
        .as_deref()
        .and_then(|o| such_woerter(o).into_iter().next())
        .is_some_and(|w| tokens.len() > 1 && tokens.contains(&w))
}

/// Rang eines Ziels: `Namensgüte × Artgewicht × Kettenfaktor / (1 + Abstand_km / 25)`; der Kettenfaktor gilt nur für Orte von Interesse.
pub(crate) fn ziel_rang(score: f64, z: &ZielRef, abstand_km: Option<f64>, tokens: &[String]) -> f64 {
    let station = stations_guete(z, tokens).is_some();
    let (gewicht, kette) = match z.art {
        ZielArt::Halt if station => (GEWICHT_STATION, 1.0),
        ZielArt::Halt => (GEWICHT_HALT, 1.0),
        // Ortschaften stehen vor gleichnamigen Haltestellen und Straßen; gleiche Ortsnamen sind keine "Kette"
        ZielArt::Poi => match geo_core::ort_gewicht(&z.unterart) {
            Some(g) => (g, 1.0),
            None => (GEWICHT_POI, 1.0 + KETTE_JE_STUFE * f64::from(z.kette)),
        },
    };
    // wer eine Stadt beim vollen Namen nennt, meint sie auch aus der Ferne; bei Dörfern und Ortsteilen (viele gleiche
    // Namen) entscheidet weiter die Nähe, aber nur zu einem Zehntel
    let abstand = match geo_core::ort_gewicht(&z.unterart) {
        Some(g) if g >= 1.2 && score >= 0.99 => None,
        Some(_) => abstand_km.map(|d| d / 10.0),
        // die verlangte Station des genannten Ortes steht auch aus der Ferne oben; gleiche Ortsnamen trennt die Nähe
        None if station && ort_genannt(z, tokens) => abstand_km.map(|d| d / 100.0),
        None if ort_genannt(z, tokens) => abstand_km.map(|d| d / 10.0),
        None => abstand_km,
    };
    score * gewicht * kette * naehe(abstand)
}

const FLUGHAFEN: [&str; 2] = ["flughafen", "airport"];

/// Mitte einer Stadt, die die Eingabe nennt (ein bis drei Wörter): die bedeutendste Ortschaft genau dieses Namens.
fn genannte_stadt(idx: &Index, tokens: &[String]) -> Option<(f64, f64)> {
    let mut beste: Option<(f64, (f64, f64))> = None;
    for n in 1..=3.min(tokens.len().saturating_sub(1)) {
        for w in tokens.windows(n) {
            for id in idx.ziele_praefix(&format!("={}", w.concat()), MAX_SCHLUESSEL) {
                let z = idx.ziel(id);
                let gewicht = geo_core::ort_gewicht(&z.unterart).filter(|g| *g >= 1.2);
                if let Some(g) = gewicht.filter(|g| beste.is_none_or(|(b, _)| *g > b)) {
                    beste = Some((g, (z.lat, z.lon)));
                }
            }
        }
    }
    beste.map(|(_, mitte)| mitte)
}

/// Passt das Eingabewort `t` auf das Wort `w`? Wortanfang; ein Zahlwort (Hausnummer) aber nur ganz oder mit Buchstabenzusatz ("10" trifft
/// "10" und "10a", nicht "100").
fn wort_passt(w: &str, t: &str) -> bool {
    w.starts_with(t)
        && (!t.starts_with(|c: char| c.is_ascii_digit()) || !w[t.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

fn praefix_von(a: &str, b: &str) -> bool {
    b.starts_with(a)
}

/// Beste Namensgüte eines Ziels zu den Eingabewörtern, ohne Rückfall über Trigramme.
pub(crate) fn bewerte(z: &ZielRef, tokens: &[String]) -> Option<f64> {
    let qc = tokens.concat();
    if qc.is_empty() {
        return None;
    }
    let name_w = such_woerter(&z.name);
    let marke_w = z.marke.as_deref().map(such_woerter).unwrap_or_default();
    let (nc, mc) = (name_w.concat(), marke_w.concat());
    let anteil = |q: usize, g: &str| (q as f64 / g.chars().count().max(1) as f64).min(1.0);
    let ql = qc.chars().count();

    // Flughäfen heißen in OSM oft englisch ("Hamburg Airport"): "Flughafen Hamburg" meint ihn trotzdem
    if z.unterart == "aerodrome" {
        let rest: Vec<&String> = tokens.iter().filter(|t| !FLUGHAFEN.contains(&t.as_str())).collect();
        let lage = kontext_von(z).0;
        if !rest.is_empty()
            && rest.len() < tokens.len()
            && rest
                .iter()
                .all(|t| name_w.iter().chain(lage.iter()).any(|w| wort_passt(w, t)))
        {
            return Some(1.0);
        }
    }

    let mut werte: Vec<f64> = Vec::new();
    if nc == qc {
        werte.push(1.0);
    } else if praefix_von(&qc, &nc) {
        werte.push(0.85 + 0.15 * anteil(ql, &nc));
    }
    if !mc.is_empty() {
        if mc == qc {
            werte.push(0.97);
        } else if praefix_von(&qc, &mc) {
            werte.push((0.85 + 0.15 * anteil(ql, &mc)) * 0.97);
        }
    }
    if let Some(b) = werte.iter().copied().reduce(f64::max) {
        return Some(b);
    }

    // Wortanfang: jedes Eingabewort an einem eigenen Namenswort
    let wortanfang = |woerter: &[String], gesamt: &str| -> Option<f64> {
        let mut benutzt = vec![false; woerter.len()];
        for t in tokens {
            let i = (0..woerter.len()).find(|&i| !benutzt[i] && wort_passt(&woerter[i], t))?;
            benutzt[i] = true;
        }
        Some(0.70 + 0.15 * anteil(ql, gesamt))
    };
    werte.extend(wortanfang(&name_w, &nc));
    werte.extend(wortanfang(&marke_w, &mc).map(|w| w * 0.97));
    if let Some(b) = werte.iter().copied().reduce(f64::max) {
        return Some(b);
    }

    // Kontext: Ort, Straße und Hausnummer, PLZ (Lage) sowie Art-Begriffe zählen mit
    let (lage, art) = kontext_von(z);
    let (mut im_namen, mut in_lage, mut in_art) = (Vec::new(), 0usize, 0usize);
    for t in tokens {
        if name_w.iter().chain(marke_w.iter()).any(|w| wort_passt(w, t)) {
            im_namen.push(t.as_str());
        } else if lage.iter().any(|w| wort_passt(w, t)) {
            in_lage += 1;
        } else if art.iter().any(|w| wort_passt(w, t)) {
            in_art += 1;
        } else {
            return None;
        }
    }
    // Name plus Ortszusatz ("Rewe Kiel", "Penny Holstenstraße"): der Namensteil ist der Name oder sein Anfang, der Rest nennt Ort,
    // Straße, Nummer oder PLZ dieses Ziels (kein Art-Begriff)
    if !im_namen.is_empty() && in_lage > 0 && in_art == 0 {
        let teil = im_namen.concat();
        let tl = teil.chars().count();
        for g in [&nc, &mc] {
            if *g == teil {
                return Some(0.93);
            }
            if !g.is_empty() && g.starts_with(&teil) {
                return Some(0.80 + 0.10 * anteil(tl, g));
            }
        }
    }
    Some(0.55 + 0.10 * im_namen.len() as f64 / tokens.len() as f64)
}

/// Wörter, die ein Ziel zusätzlich zum Namen trägt: (Lage: Ort, Straße mit Nummer, PLZ; Art-Begriffe). Eine Haltestelle, die wie ihre
/// Gemeinde heißt, ist in der zHV die Hauptstation des Ortes ("Neumünster"): "Bahnhof" und "Hauptbahnhof" gelten dort als Art-Begriff.
fn kontext_von(z: &ZielRef) -> (Vec<String>, Vec<String>) {
    let mut lage: Vec<String> = Vec::new();
    for q in [z.ort.as_deref(), z.adresse.as_deref()].into_iter().flatten() {
        lage.extend(such_woerter(q));
    }
    if let Some(p) = &z.plz {
        lage.push(p.clone());
    }
    let mut art = such_woerter(art_begriffe(&z.unterart));
    if geo_core::ist_hauptstation(z.art, &z.name, z.ort.as_deref()) {
        art.extend(["bahnhof".to_string(), "hauptbahnhof".to_string()]);
    }
    (lage, art)
}

/// Wörter, die ein Eingabewort zu einer Art ergänzen, ohne etwas zu bedeuten ("Dönerladen", "Döner Imbiss").
const GENERISCH: [&str; 10] = [
    "laden",
    "imbiss",
    "bude",
    "shop",
    "stube",
    "stand",
    "geschaeft",
    "lokal",
    "haus",
    "restaurant",
];

/// Zerlegung eines zusammengesetzten Artwortes: Artwort aus der Tabelle plus ein allgemeines Wort ("dönerladen" -> "döner").
fn zerlege(t: &str) -> Option<String> {
    geo_core::art_woerter()
        .iter()
        .filter(|k| !GENERISCH.contains(&k.as_str()))
        .find_map(|k| {
            t.strip_prefix(k.as_str())
                .filter(|rest| GENERISCH.contains(rest))
                .map(|_| k.clone())
        })
}

/// Die Eingabe und, wenn sie sich ergibt, die Eingabe mit zerlegten Artwörtern und ohne allgemeine Beiwörter, wenn daneben ein Artwort
/// steht ("Döner Imbiss" -> "Döner"). Beide Fassungen werden gesucht, die bessere Bewertung gilt (ein Ziel namens "Dönerladen" bleibt exakt).
pub(crate) fn varianten(tokens: &[String]) -> Vec<Vec<String>> {
    let mut zerlegt: Vec<String> = tokens.iter().map(|t| zerlege(t).unwrap_or_else(|| t.clone())).collect();
    let hat_art = zerlegt
        .iter()
        .any(|t| !GENERISCH.contains(&t.as_str()) && geo_core::art_woerter().iter().any(|k| k == t));
    if hat_art && zerlegt.len() > 1 {
        zerlegt.retain(|t| !GENERISCH.contains(&t.as_str()));
    }
    let mut v = vec![tokens.to_vec()];
    // "Lübeck Bf" meint auch den "Lübeck Hbf", "Busbahnhof" heißt in der zHV "ZOB"
    for (wort, auch) in [
        ("bahnhof", "hauptbahnhof"),
        ("busbahnhof", "zob"),
        ("omnibusbahnhof", "zob"),
    ] {
        if let Some(i) = tokens.iter().position(|t| t == wort) {
            let mut w = tokens.to_vec();
            w[i] = auch.into();
            v.push(w);
        }
    }
    if !zerlegt.is_empty() && zerlegt != tokens {
        v.push(zerlegt);
    }
    // "Holstenstr" meint die Straße; als Präfix ("Westr" auf dem Weg zu "Westring") bleibt es zugleich unverändert in der ersten Fassung
    let ausgeschrieben: Vec<String> = tokens
        .iter()
        .map(|t| match t.strip_suffix("str") {
            Some(stamm) if t.chars().count() > 5 && !stamm.is_empty() => format!("{t}asse"),
            _ => t.clone(),
        })
        .collect();
    if ausgeschrieben != tokens {
        v.push(ausgeschrieben);
    }
    // Marke getrennt geschrieben ("Mc Donalds" für "McDonald's"): zwei oder drei Wörter auch zusammengezogen suchen
    if (2..=3).contains(&tokens.len()) && !tokens.iter().any(|t| t.starts_with(|c: char| c.is_ascii_digit())) {
        let eins = tokens.concat();
        if eins.chars().count() >= 5 {
            v.push(vec![eins]);
        }
    }
    // "Hamburg Hb" auf dem Weg zu "Hamburg Hbf": das letzte Wort "hb" ist schon der Anfang der Kurzform
    if tokens.last().is_some_and(|t| t == "hb") {
        let mut w = tokens.to_vec();
        *w.last_mut().unwrap() = "hauptbahnhof".into();
        v.push(w);
    }
    v
}

/// Rückfall für ein Eingabewort, das keinen Wortanfang trifft: Teilstring im Namen oder ein ähnliches Namenswort (Tippfehler).
/// Alle anderen Eingabewörter müssen ganz normal als Wortanfang (Name oder Kontext) passen.
fn bewerte_unscharf(z: &ZielRef, tokens: &[String], schwach: usize) -> Option<f64> {
    let t = &tokens[schwach];
    let name_w = such_woerter(&z.name);
    let marke_w = z.marke.as_deref().map(such_woerter).unwrap_or_default();
    let (lage, art) = kontext_von(z);
    let kontext: Vec<String> = lage.into_iter().chain(art).collect();
    for (i, q) in tokens.iter().enumerate() {
        if i != schwach
            && !name_w
                .iter()
                .chain(marke_w.iter())
                .chain(kontext.iter())
                .any(|w| wort_passt(w, q))
        {
            return None;
        }
    }
    let nc = name_w.concat();
    let tl = t.chars().count();
    if nc.contains(t.as_str()) {
        return Some(0.50 + 0.10 * (tl as f64 / nc.chars().count().max(1) as f64).min(1.0));
    }
    let beste = name_w
        .iter()
        .chain(marke_w.iter())
        .map(|w| {
            // dem Anfang des Wortes in der Länge der Eingabe gegenüberstellen (Tippfehler beim Tippen eines Präfixes)
            let anfang: String = w.chars().take(tl).collect();
            aehnlichkeit(t, w).max(aehnlichkeit(t, &anfang))
        })
        .fold(0.0, f64::max);
    (beste >= 0.72).then_some(0.40 + 0.10 * beste)
}

fn breitenzelle(e7: i32) -> i64 {
    i64::from(e7).div_euclid(ZELLE_LAT)
}

/// Mehr Kandidaten als `max`: mit Kartenmitte zuerst ein Breitenstreifen darum (die Kennungen liegen nach Breite sortiert, der Streifen
/// ist ein zusammenhängender Ausschnitt), zuletzt die nächsten `max`; ohne Kartenmitte gleichmäßig verteilt (jeder k-te).
fn begrenzen(idx: &Index, ids: Vec<u32>, lage: Option<(f64, f64)>, max: usize) -> Vec<u32> {
    if ids.len() <= max {
        return ids;
    }
    let Some((la, lo)) = lage else {
        let schritt = ids.len().div_ceil(max);
        return ids.into_iter().step_by(schritt).collect();
    };
    for halbe_breite in [0.5, 0.15, 0.05] {
        let (von_z, bis_z) = (
            breitenzelle(geo_index::e7(la - halbe_breite)),
            breitenzelle(geo_index::e7(la + halbe_breite)),
        );
        let von = ids.partition_point(|&i| breitenzelle(idx.ziel_breite_e7(i)) < von_z);
        let bis = ids.partition_point(|&i| breitenzelle(idx.ziel_breite_e7(i)) <= bis_z);
        if bis - von <= max {
            return ids[von..bis].to_vec();
        }
    }
    let mut mit_abstand: Vec<(f64, u32)> = ids
        .into_iter()
        .map(|i| {
            let (a, b) = idx.ziel_lage(i);
            ((a - la).powi(2) + ((b - lo) * la.to_radians().cos()).powi(2), i)
        })
        .collect();
    mit_abstand.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    mit_abstand.truncate(max);
    let mut aus: Vec<u32> = mit_abstand.into_iter().map(|x| x.1).collect();
    aus.sort_unstable();
    aus
}

/// Kandidaten aus dem Wortanfang mit den wenigsten Treffern; `None`, wenn kein Wort als Quelle taugt, `Some(leer)`, wenn ein Wort
/// nirgends vorkommt.
fn kandidaten(idx: &Index, tokens: &[String], lage: Option<(f64, f64)>, max: usize) -> Option<Vec<u32>> {
    let mut quelle: Option<(&String, u64)> = None;
    // zwei Zeichen sind zu unspezifisch für Kandidaten ("ba", "ho": tausende Namen); ab drei Zeichen oder mit einem längeren Wort daneben
    for t in tokens.iter().filter(|t| t.chars().count() >= 3) {
        match idx.ziele_praefix_groesse(t, MAX_SCHLUESSEL) {
            // Hausnummern stehen nicht unter den Schlüsseln, sondern werden nur an den Kandidaten geprüft
            Some(0) if t.starts_with(|c: char| c.is_ascii_digit()) => {}
            Some(0) => return Some(vec![]),
            Some(n) if quelle.is_none_or(|(_, m)| n < m) => quelle = Some((t, n)),
            _ => {}
        }
    }
    let (t, _) = quelle?;
    Some(begrenzen(idx, idx.ziele_praefix(t, MAX_SCHLUESSEL), lage, max))
}

/// Kandidaten über Trigramme des längsten Eingabewortes (mindestens 4 Zeichen): Teilstring und Tippfehler.
fn kandidaten_unscharf(idx: &Index, tokens: &[String], lage: Option<(f64, f64)>) -> Option<(usize, Vec<u32>)> {
    let (schwach, t) = tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| t.chars().count() >= 4)
        .max_by_key(|(i, t)| (t.chars().count(), std::cmp::Reverse(*i)))?;
    // Nur die seltensten Trigramme (höchstens fünf, zusammen höchstens 40.000 Kennungen): die häufigen ("str", "ste") kosten viel und
    // trennen nichts. Trigramme, die es nirgends gibt, sind ein Tippfehler und zählen nicht mit.
    let mut listen: Vec<(u64, String)> = geo_index::trigramme(t)
        .into_iter()
        .map(|g| (idx.ziele_trigramm_groesse(&g), g))
        .filter(|(n, _)| *n > 0 && *n <= MAX_TRIGRAMM_LISTE)
        .collect();
    listen.sort();
    let mut summe = 0u64;
    listen.retain(|(n, _)| {
        summe += n;
        summe <= 40_000
    });
    listen.truncate(5);
    let mut zaehler: HashMap<u32, usize> = HashMap::new();
    let benutzt = listen.len();
    for (_, g) in &listen {
        for id in idx.ziele_trigramm(g) {
            *zaehler.entry(id).or_default() += 1;
        }
    }
    if benutzt == 0 {
        return None;
    }
    let schwelle = benutzt.div_ceil(2).max(1);
    let treffer: Vec<(usize, u32)> = zaehler
        .into_iter()
        .filter(|(_, n)| *n >= schwelle)
        .map(|(id, n)| (n, id))
        .collect();
    // alle, die genug Trigramme teilen, dann um die Kartenmitte begrenzt (nicht nach Trefferzahl: ein Tippfehler lässt oft nur ein Trigramm übrig)
    let mut ids: Vec<u32> = treffer.into_iter().map(|x| x.1).collect();
    ids.sort_unstable();
    Some((schwach, begrenzen(idx, ids, lage, MAX_UNSCHARF)))
}

/// So weit darf das Haus entfernt sein, dessen Anschrift ein Ort ohne eigene Angabe bekommt.
const ANSCHRIFT_AM_ORT_KM: f64 = 0.1;

/// Orte von Interesse ohne `addr:street`/`addr:housenumber` bekommen Straße und Nummer des Hauses an ihrer Lage; steht dort nur eine
/// Straße, nur diese (nie eine geratene Nummer). Eigene Angaben bleiben.
pub(crate) fn anschrift_ergaenzen(idx: &Index, z: &mut ZielRef) {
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

/// "Name + Straße": so viele passende Straßen werden geprüft, so weit (km) um ihren Bezugspunkt liegen Orte "an der Straße",
/// und höchstens so viele Orte bekommen je Anfrage die Anschrift ihrer Lage (jedes Mal Lesezugriffe auf die Adressen).
const MAX_STRASSEN: usize = 8;
const AN_DER_STRASSE_KM: f64 = 3.0;
const MAX_MIT_LAGE: usize = 40;

/// Die Straßen, die `text` (auch mit Ort dahinter) nennt, nahe `lage` zuerst.
fn genannte_strassen(idx: &Index, text: &str, lage: Option<(f64, f64)>) -> Vec<(f64, f64)> {
    // "Herzog Friedrich Straße" ist "Herzog-Friedrich-Straße": ohne Leerzeichen verglichen
    let kompakt = such_woerter(text).concat();
    crate::autocomplete(
        idx,
        &crate::AutoAnfrage {
            query: text.to_string(),
            lat: lage.map(|l| l.0),
            lon: lage.map(|l| l.1),
            limit: MAX_STRASSEN,
            ..Default::default()
        },
    )
    .into_iter()
    .filter(|t| t.score >= 0.85 || such_woerter(&t.strasse.name).concat() == kompakt)
    .map(|t| (t.strasse.lat, t.strasse.lon))
    .collect()
}

/// "Penny Rendsburger Straße": die Straße vieler Orte folgt erst aus ihrer Lage und steht nicht unter den Schlüsseln des Index.
/// Teilt die Eingabe in Name und Straße, sucht die Orte dieses Namens an den so heißenden Straßen und bewertet sie mit der
/// Anschrift ihrer Lage.
fn name_und_strasse(
    idx: &Index,
    tokens: &[String],
    lage: Option<(f64, f64)>,
    max_kandidaten: usize,
    vermerke: &mut dyn FnMut(ZielRef, f64),
) {
    let n = tokens.len();
    if !(2..=6).contains(&n) {
        return;
    }
    // Name vorn ("Penny Rendsburger Straße") oder hinten ("Rendsburger Straße Penny")
    let teilungen = (1..n)
        .map(|k| (&tokens[..k], &tokens[k..]))
        .chain((1..n).map(|k| (&tokens[k..], &tokens[..k])));
    for (name, rest) in teilungen {
        let strasse = rest.join(" ");
        if strasse.chars().count() < 4 {
            continue;
        }
        let strassen = genannte_strassen(idx, &strasse, lage);
        // je Straße die Kandidaten um sie herum, nicht um die Kartenmitte: sonst fielen ferne Straßen leer aus
        let mut orte: HashMap<u32, (f64, ZielRef)> = HashMap::new();
        for &(sla, slo) in &strassen {
            for id in kandidaten(idx, name, Some((sla, slo)), max_kandidaten).unwrap_or_default() {
                let (la, lo) = idx.ziel_lage(id);
                let d = haversine_km(sla, slo, la, lo);
                if d > AN_DER_STRASSE_KM {
                    continue;
                }
                let z = idx.ziel(id);
                if z.art != ZielArt::Poi || geo_core::ort_gewicht(&z.unterart).is_some() {
                    continue;
                }
                let mut w = such_woerter(&z.name);
                w.extend(z.marke.as_deref().map(such_woerter).unwrap_or_default());
                if name.iter().all(|t| w.iter().any(|w| wort_passt(w, t))) {
                    let e = orte.entry(id).or_insert((d, z));
                    e.0 = e.0.min(d);
                }
            }
        }
        // die nächsten an der Kartenmitte zuerst, ohne sie die nächsten an der Straße
        let mut orte: Vec<(f64, ZielRef)> = orte
            .into_values()
            .map(|(d, z)| (lage.map_or(d, |(la, lo)| haversine_km(la, lo, z.lat, z.lon)), z))
            .collect();
        orte.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        let mut gefunden = false;
        for (_, mut z) in orte.into_iter().take(MAX_MIT_LAGE) {
            anschrift_ergaenzen(idx, &mut z);
            // bewertet wird nur, wenn jedes Eingabewort passt; steht die Straße an der Anschrift, ist der Ort gemeint,
            // auch wenn nur ein Teil des Namens genannt ist ("Netto" für "Netto Marken-Discount")
            let Some(mut w) = bewerte(&z, tokens) else {
                continue;
            };
            let an_der_strasse = z.adresse.as_deref().is_some_and(|a| {
                let a = such_woerter(a);
                rest.iter().any(|t| a.iter().any(|w| wort_passt(w, t)))
            });
            if an_der_strasse {
                w = w.max(0.9);
            }
            gefunden = true;
            vermerke(z, w);
        }
        if gefunden {
            return;
        }
    }
}

/// Orte von Interesse und Haltestellen zu einem Suchtext, nach Rang sortiert und **danach** auf `limit` gekürzt (sonst fiele ein naher
/// Treffer mit etwas geringerer Namensgüte vor dem Mischen mit anderen Arten heraus);
/// die Mischung mit Straßen und Adressen macht `einheitlich::suche`.
pub fn suche_ziele(
    idx: &Index,
    text: &str,
    lage: Option<(f64, f64)>,
    stadt: Option<&str>,
    limit: usize,
) -> Vec<ZielTreffer> {
    suche_ziele_mit(idx, text, lage, stadt, limit, MAX_KANDIDATEN)
}

pub(crate) fn suche_ziele_mit(
    idx: &Index,
    text: &str,
    lage: Option<(f64, f64)>,
    stadt: Option<&str>,
    limit: usize,
    max_kandidaten: usize,
) -> Vec<ZielTreffer> {
    if !idx.hat_ziele() {
        return vec![];
    }
    let tokens = such_woerter(text);
    if tokens.is_empty() || tokens.len() > 8 {
        return vec![];
    }
    let limit = limit.clamp(1, 100);
    let stadt_k = stadt.map(normalisiere_kompakt).filter(|s| !s.is_empty());
    let stadt_passt = |z: &ZielRef| {
        stadt_k
            .as_deref()
            .is_none_or(|s| z.ort.as_deref().map(normalisiere_kompakt).as_deref() == Some(s))
    };

    let mut punkte: HashMap<u32, (f64, ZielRef)> = HashMap::new();
    let vermerke = |ids: Vec<u32>, f: &dyn Fn(&ZielRef) -> Option<f64>, punkte: &mut HashMap<u32, (f64, ZielRef)>| {
        for id in ids {
            let z = idx.ziel(id);
            if !stadt_passt(&z) {
                continue;
            }
            if let Some(w) = stations_guete(&z, &tokens).into_iter().chain(f(&z)).reduce(f64::max) {
                let e = punkte.entry(id).or_insert((0.0, z));
                if w > e.0 {
                    e.0 = w;
                }
            }
        }
    };
    vermerke(
        idx.ziele_praefix(&format!("={}", tokens.concat()), MAX_SCHLUESSEL),
        &|z| bewerte(z, &tokens),
        &mut punkte,
    );
    let mut fassungen = varianten(&tokens);
    if let Some(i) = tokens.iter().position(|t| t == "flughafen") {
        let mut w = tokens.clone();
        w[i] = "airport".into();
        fassungen.push(w);
    }
    // Nennt die Eingabe eine Stadt, zählen auch die Kandidaten um diese Stadt: sonst begrenzte die Kartenmitte sie auf ihre Umgebung
    let stadtmitte = lage.and_then(|_| genannte_stadt(idx, &tokens));
    for fassung in &fassungen {
        for mitte in std::iter::once(lage).chain(stadtmitte.map(Some)) {
            if let Some(ids) = kandidaten(idx, fassung, mitte, max_kandidaten) {
                vermerke(ids, &|z| bewerte(z, fassung), &mut punkte);
            }
        }
    }
    // Stationen eines Ortes heißen oft anders als gesucht ("Rendsburg", "Lübeck Hbf" für "Lübeck Bf"): Kandidaten über den Ort
    if let Some((_, rest)) = station_gesucht(&tokens) {
        let ort: Vec<String> = rest.iter().map(|t| t.to_string()).collect();
        for mitte in std::iter::once(lage).chain(stadtmitte.map(Some)) {
            if let Some(ids) = kandidaten(idx, &ort, mitte, max_kandidaten) {
                vermerke(ids, &|z| stations_guete(z, &tokens), &mut punkte);
            }
        }
    }
    name_und_strasse(idx, &tokens, lage, max_kandidaten, &mut |z, w| {
        if stadt_passt(&z) {
            let e = punkte.entry(z.id).or_insert((0.0, z));
            if w > e.0 {
                e.0 = w;
            }
        }
    });
    // Rückfall nur, wenn es gar keinen Treffer gibt (auch keinen über Ort, Straße oder Art) und die Eingabe keine Hausnummer enthält
    // (Anschriften sucht die Adress- und Straßensuche): Teilstring und Tippfehler
    let mit_zahl = tokens.iter().any(|t| t.starts_with(|c: char| c.is_ascii_digit()));
    if !mit_zahl && !punkte.values().any(|(s, _)| *s >= 0.55) {
        if let Some((schwach, ids)) = kandidaten_unscharf(idx, &tokens, lage) {
            vermerke(
                ids,
                &|z| bewerte(z, &tokens).or_else(|| bewerte_unscharf(z, &tokens, schwach)),
                &mut punkte,
            );
        }
    }

    let mut treffer: Vec<ZielTreffer> = punkte
        .into_values()
        .map(|(score, ziel)| {
            let abstand_km = lage.map(|(la, lo)| haversine_km(la, lo, ziel.lat, ziel.lon));
            ZielTreffer {
                rang: ziel_rang(score, &ziel, abstand_km, &tokens),
                abstand_km,
                ziel,
                score,
            }
        })
        .collect();
    treffer.sort_by(|a, b| {
        b.rang
            .total_cmp(&a.rang)
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.ziel.name.cmp(&b.ziel.name))
            .then_with(|| a.ziel.id.cmp(&b.ziel.id))
    });
    // eine Ortschaft steht unter mehreren Namen im Index, in der Liste aber nur einmal (der beste gewinnt)
    let mut gesehen = std::collections::HashSet::new();
    treffer.retain(|t| {
        geo_core::ort_gewicht(&t.ziel.unterart).is_none()
            || gesehen.insert((t.ziel.lat.to_bits(), t.ziel.lon.to_bits()))
    });
    treffer.truncate(limit);
    treffer
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo_core::{Kategorie, Ziel, ZielArt};

    fn pizza(n: usize, lat: f64, lon: f64) -> Ziel {
        Ziel {
            art: ZielArt::Poi,
            name: format!("Pizza {n:05}"),
            marke: None,
            kategorie: Kategorie::EssenTrinken,
            unterart: "restaurant".into(),
            adresse: None,
            plz: None,
            ort: Some("Irgendwo".into()),
            lat,
            lon,
            land: None,
            stop_id: None,
            staat: 0,
        }
    }

    /// 3.000 gleichartige Ziele über Deutschland verteilt: zu viele für die Einzelbewertung.
    fn viele() -> (tempfile::TempDir, Index) {
        let mut ziele = Vec::new();
        for i in 0..55 {
            for j in 0..55 {
                ziele.push(pizza(
                    i * 100 + j,
                    47.0 + f64::from(i as u32) * 0.145,
                    6.0 + f64::from(j as u32) * 0.17,
                ));
            }
        }
        ziele.push(pizza(99_999, 52.5201, 13.4051));
        let d = tempfile::tempdir().unwrap();
        let bestand = geo_merge::Bestand {
            strassen: vec![],
            adressen: vec![],
            abschnitte: vec![],
            ziele,
            protokoll: Default::default(),
        };
        geo_index::schreibe(&bestand, d.path(), Default::default()).unwrap();
        let i = Index::open(d.path()).unwrap();
        (d, i)
    }

    #[test]
    fn zu_viele_kandidaten_werden_um_die_kartenmitte_begrenzt_nicht_willkuerlich() {
        let (_d, idx) = viele();
        let r = suche_ziele_mit(&idx, "pizza", Some((52.5201, 13.4051)), None, 5, 200);
        assert_eq!(
            r[0].ziel.name, "Pizza 99999",
            "der Treffer an der Kartenmitte darf der Grenze nicht zum Opfer fallen"
        );
        assert!(r[0].abstand_km.unwrap() < 0.01);
        // ohne Grenze dasselbe Ergebnis
        let voll = suche_ziele_mit(&idx, "pizza", Some((52.5201, 13.4051)), None, 5, 100_000);
        let namen = |v: &[ZielTreffer]| v.iter().map(|t| t.ziel.id).collect::<Vec<_>>();
        assert_eq!(namen(&r[..1]), namen(&voll[..1]));
    }

    #[test]
    fn die_stadt_selbst_faellt_nie_der_kandidatengrenze_oder_der_entfernung_zum_opfer() {
        let mut ziele: Vec<Ziel> = (0..400)
            .map(|i| Ziel {
                ort: Some("Kiel".into()),
                ..pizza(i, 48.0 + f64::from(i as u32) * 0.001, 11.0)
            })
            .collect();
        ziele.push(Ziel {
            name: "Kiel".into(),
            unterart: "city".into(),
            ort: None,
            ..pizza(1, 54.3, 10.1)
        });
        let (_d, idx) = index_aus(ziele);
        // Grenze 50, Kartenmitte weit im Süden: die 50 nächsten Kandidaten sind alles Pizzerien
        let r = suche_ziele_mit(&idx, "kiel", Some((48.0, 11.0)), None, 5, 50);
        assert_eq!(
            r[0].ziel.name,
            "Kiel",
            "{:?}",
            r.iter().map(|t| &t.ziel.name).collect::<Vec<_>>()
        );
    }

    #[test]
    fn ohne_kartenmitte_wird_gleichmaessig_gesampelt_und_bleibt_stabil() {
        let (_d, idx) = viele();
        let a = suche_ziele_mit(&idx, "pizza", None, None, 20, 200);
        let b = suche_ziele_mit(&idx, "pizza", None, None, 20, 200);
        assert_eq!(a.len(), 20);
        assert_eq!(
            a.iter().map(|t| t.ziel.id).collect::<Vec<_>>(),
            b.iter().map(|t| t.ziel.id).collect::<Vec<_>>()
        );
    }

    fn mit_name(n: &str, lat: f64, lon: f64) -> Ziel {
        let mut z = pizza(0, lat, lon);
        z.name = n.into();
        z
    }

    fn index_aus(ziele: Vec<Ziel>) -> (tempfile::TempDir, Index) {
        let d = tempfile::tempdir().unwrap();
        let b = geo_merge::Bestand {
            strassen: vec![],
            adressen: vec![],
            abschnitte: vec![],
            ziele,
            protokoll: Default::default(),
        };
        geo_index::schreibe(&b, d.path(), Default::default()).unwrap();
        let i = Index::open(d.path()).unwrap();
        (d, i)
    }

    #[test]
    fn nahe_wortanfang_treffer_schlaegt_weit_entfernten_praefix_treffer_schon_vor_dem_kuerzen() {
        // Lag der Abstand erst nach dem Kürzen auf `limit` im Rang, fiele der nahe Treffer heraus (Fehler im Deutschlandtest)
        let (_d, idx) = index_aus(vec![
            mit_name("Dönerhaus", 54.30, 10.10),
            mit_name("Dönerei", 54.31, 10.11),
            mit_name("Ali Baba Döner", 54.07, 9.98),
        ]);
        let r = suche_ziele(&idx, "Döner", Some((54.0735, 9.98)), None, 1);
        assert_eq!(
            r[0].ziel.name,
            "Ali Baba Döner",
            "{:?}",
            r.iter().map(|t| (&t.ziel.name, t.rang)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn hausnummer_im_text_trifft_nur_dieselbe_nummer_nicht_100_fuer_10() {
        let mut a = mit_name("Rossmann", 54.3, 10.1);
        a.adresse = Some("Holstenstraße 100".into());
        let mut b = mit_name("Penny", 54.3, 10.1);
        b.adresse = Some("Holstenstraße 10".into());
        let mut c = mit_name("Aldi", 54.3, 10.1);
        c.adresse = Some("Holstenstraße 10a".into());
        let (_d, idx) = index_aus(vec![a, b, c]);
        let namen: Vec<_> = suche_ziele(&idx, "Holstenstraße 10", None, None, 10)
            .into_iter()
            .map(|t| t.ziel.name)
            .collect();
        assert_eq!(namen, ["Aldi", "Penny"], "10 und 10a ja, 100 nein");
    }

    fn zielref(
        art: ZielArt,
        name: &str,
        ort: &str,
        marke: Option<&str>,
        unterart: &str,
        adresse: Option<&str>,
    ) -> ZielRef {
        ZielRef {
            id: 0,
            art,
            name: name.into(),
            marke: marke.map(Into::into),
            staat: 0,
            stop_id: None,
            kategorie: Kategorie::Einkaufen,
            unterart: unterart.into(),
            adresse: adresse.map(Into::into),
            plz: None,
            ort: Some(ort.into()),
            lat: 54.0,
            lon: 10.0,
            land: None,
            kette: 0,
        }
    }

    fn t(s: &str) -> Vec<String> {
        such_woerter(s)
    }

    #[test]
    fn der_ort_selbst_steht_vor_den_haltestellen_gleichen_namens() {
        let ort = zielref(ZielArt::Poi, "Flensburg", "Flensburg", None, "city", None);
        let halt = zielref(ZielArt::Halt, "Flensburg", "Flensburg", None, "haltestelle", None);
        assert!(ziel_rang(1.0, &ort, None, &[]) > ziel_rang(1.0, &halt, None, &[]));
        let dorf = zielref(ZielArt::Poi, "Flensburg", "Flensburg", None, "village", None);
        assert!(
            ziel_rang(1.0, &ort, None, &[]) > ziel_rang(1.0, &dorf, None, &[]),
            "Stadt vor Dorf"
        );
    }

    #[test]
    fn name_mit_ortszusatz_schlaegt_wortanfang_in_fremdem_namen() {
        // "Rewe Kiel": die Filiale in Kiel ist genau das Gesuchte, die Haltestelle "Kiel REWE CENTER" nur ein Namensanklang
        let filiale = zielref(ZielArt::Poi, "Rewe", "Kiel", Some("Rewe"), "supermarket", None);
        let halt = zielref(ZielArt::Halt, "Kiel REWE CENTER", "Kiel", None, "haltestelle", None);
        let (f, h) = (
            bewerte(&filiale, &t("Rewe kiel")).unwrap(),
            bewerte(&halt, &t("Rewe kiel")).unwrap(),
        );
        assert!(f >= 0.9 && f > h, "Filiale {f}, Haltestelle {h}");
        // mit Straße als Zusatz ebenso
        let p = zielref(
            ZielArt::Poi,
            "Penny",
            "Kiel",
            Some("Penny"),
            "supermarket",
            Some("Holstenstraße 15"),
        );
        assert!(bewerte(&p, &t("Penny Holstenstraße")).unwrap() >= 0.9);
        // der Zusatz muss stimmen: andere Stadt ist kein Treffer
        assert_eq!(bewerte(&p, &t("Penny Hamburg")), None);
        // Art-Begriffe als Zusatz zählen nicht als Ortszusatz ("Penny Supermarkt" bleibt ein schwächerer Kontexttreffer)
        assert!(bewerte(&p, &t("Penny Supermarkt")).unwrap() < 0.9);
    }

    #[test]
    fn haltestelle_mit_dem_namen_der_gemeinde_ist_auch_der_bahnhof_des_ortes() {
        // zHV: "Neumünster" (Gemeinde Neumünster) ist die Hauptstation; die zHV nennt sie nicht "Hbf"
        let h = zielref(ZielArt::Halt, "Neumünster", "Neumünster", None, "haltestelle", None);
        assert!(bewerte(&h, &t("Neumünster Hbf")).unwrap() >= 0.55);
        assert!(bewerte(&h, &t("Neumünster Bahnhof")).is_some());
        // andere Haltestellen und andere Arten bekommen das Wort nicht
        let anders = zielref(
            ZielArt::Halt,
            "Neumünster Geerdtsstraße",
            "Neumünster",
            None,
            "haltestelle",
            None,
        );
        assert_eq!(bewerte(&anders, &t("Neumünster Hbf")), None);
    }

    #[test]
    fn zusammengesetzte_artwoerter_werden_zusaetzlich_zerlegt() {
        let v = |s: &str| varianten(&t(s));
        assert_eq!(v("Dönerladen"), [t("Dönerladen"), t("Döner")]);
        assert_eq!(v("Döner Imbiss"), [t("Döner Imbiss"), t("Döner"), t("Doenerimbiss")]);
        assert_eq!(
            v("Pizzeria Bude"),
            [t("Pizzeria Bude"), t("Pizzeriabude")],
            "Pizzeria ist kein Art-Begriff der Tabelle: nichts zerlegt, nur zusammengezogen"
        );
        assert_eq!(v("Penny"), [t("Penny")], "nichts zerlegen, was keine Art ist");
        assert_eq!(
            v("Holstenstr 10"),
            [t("Holstenstr 10"), vec!["holstenstrasse".to_string(), "10".to_string()]]
        );
        assert_eq!(
            v("Westr"),
            [t("Westr")],
            "zu kurz für die Auflösung: ein Präfix auf dem Weg zu Westring"
        );
        assert_eq!(
            v("Apothekenladen"),
            [t("Apothekenladen")],
            "nur der Wortstamm der Tabelle, keine Beugung geraten"
        );
        assert_eq!(
            v("Supermarkt Shop Kiel"),
            [t("Supermarkt Shop Kiel"), t("Supermarkt Kiel"), t("Supermarktshopkiel")]
        );
    }

    #[test]
    fn zwei_zeichen_sind_keine_suche_nach_orten_von_interesse() {
        let (_d, idx) = viele();
        assert!(suche_ziele(&idx, "pi", None, None, 10).is_empty());
        assert!(!suche_ziele(&idx, "piz", None, None, 10).is_empty());
    }

    #[test]
    fn unspezifische_woerter_liefern_nichts_statt_alles() {
        let (_d, idx) = viele();
        assert!(
            suche_ziele(&idx, "p", None, None, 10).is_empty(),
            "ein Zeichen ist keine Suche"
        );
        assert!(suche_ziele(
            &idx,
            "pizza pizza pizza pizza pizza pizza pizza pizza pizza",
            None,
            None,
            10
        )
        .is_empty());
    }

    #[test]
    fn index_ohne_ziele_format_3_antwortet_leer() {
        // die Teststadt hat keine Ziele (nur Straßen): leer, kein Absturz
        let i = crate::testdaten::index();
        assert!(suche_ziele(i, "hauptstraße", None, None, 10).is_empty() || i.hat_ziele());
    }
}
