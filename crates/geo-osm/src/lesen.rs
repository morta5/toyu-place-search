use crate::flaechen::{flaeche_aus_ringen, ringe_bauen, Flaeche, FlaechenArt, FlaechenIndex};
use crate::poi::{ist_poi, poi_aus_tags, RohPoi};
use anyhow::{bail, Result};
use geo_core::{Einbahn, Kandidat, Land, Pool, Quelle, Ziel, ZielArt};
use osmpbf::{Element, ElementReader, RelMemberType};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Segment {
    pub way_id: i64,
    pub name: String,
    pub highway: String,
    /// Tempolimit nur, wenn am Weg eindeutig angegeben (nichts geraten)
    pub maxspeed: Option<u16>,
    /// `maxspeed:forward` (entlang der Wegrichtung)
    pub maxspeed_vor: Option<u16>,
    pub maxspeed_zurueck: Option<u16>,
    pub einbahn: Einbahn,
    pub oeffentlich: bool,
    pub punkte: Vec<(f64, f64)>,
    pub ort: Option<String>,
    pub plz: Option<String>,
    pub land: Option<Land>,
    /// Nummer in `OsmDaten::staaten` (ab 1); 0 = außerhalb jeder Staatsgrenze des Auszugs
    pub staat: u16,
    /// weitere Schreibweisen (`name:en`, `name:latin`, `int_name`): Suche in lateinischer Schrift in anderen Ländern
    pub aliase: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Zaehler {
    pub adressen_gelesen: u64,
    pub adressen_ohne_strasse: u64,
    pub adressen_ohne_ort: u64,
    pub segmente: u64,
    pub segmente_ohne_geometrie: u64,
    pub gemeinden: u64,
    pub kreise: u64,
    pub laender: u64,
    pub plz_flaechen: u64,
    /// Orte von Interesse (Knoten, Wege, Relationen) vor der Entdopplung
    #[serde(default)]
    pub pois_gelesen: u64,
}

impl Zaehler {
    /// Summe zweier Zähler (Bau je Bundesland).
    pub fn addiere(&mut self, o: &Zaehler) {
        self.adressen_gelesen += o.adressen_gelesen;
        self.adressen_ohne_strasse += o.adressen_ohne_strasse;
        self.adressen_ohne_ort += o.adressen_ohne_ort;
        self.segmente += o.segmente;
        self.segmente_ohne_geometrie += o.segmente_ohne_geometrie;
        self.gemeinden += o.gemeinden;
        self.kreise += o.kreise;
        self.laender += o.laender;
        self.plz_flaechen += o.plz_flaechen;
        self.pois_gelesen += o.pois_gelesen;
    }
}

pub struct Ergebnis {
    pub adressen: Vec<Kandidat>,
    pub segmente: Vec<Segment>,
    /// Orte von Interesse mit Ort, PLZ und Land (Haltestellen nicht: die kommen aus der zHV)
    pub pois: Vec<Ziel>,
    pub zaehler: Zaehler,
    /// Staat des Auszugs (ISO 3166-1, Name), wenn mindestens 90 % der Objekte darin liegen
    pub staat: Option<(String, String)>,
    /// alle Staaten, in denen Sätze liegen (ISO-Kennung, Name)
    pub staaten: Vec<(String, String)>,
}

/// Ortschaft als Knoten: Ersatz für die Gemeindegrenze, wo es keine gibt. (Lage, Name, Reichweite in km)
fn ortsknoten(tags: &[(&str, &str)]) -> Option<(String, f64)> {
    let km = match tag(tags, "place")? {
        "city" => 15.0,
        "town" => 8.0,
        "village" => 4.0,
        "hamlet" => 2.0,
        _ => return None,
    };
    Some((tag(tags, "name")?.to_string(), km))
}

/// Ortschaften in einem Gitter; gewinnt der im Verhältnis zur Reichweite nächste.
#[derive(Default)]
struct Ortsgitter(HashMap<(i32, i32), Vec<(f64, f64, String, f64)>>);

impl Ortsgitter {
    fn neu(orte: Vec<(f64, f64, String, f64)>) -> Self {
        let mut g = Ortsgitter::default();
        for o in orte {
            g.0.entry(((o.0 * 4.0).floor() as i32, (o.1 * 4.0).floor() as i32))
                .or_default()
                .push(o);
        }
        g
    }

    fn naechster(&self, lat: f64, lon: f64) -> Option<String> {
        let (la, lo) = ((lat * 4.0).floor() as i32, (lon * 4.0).floor() as i32);
        let mut beste: Option<(f64, &str)> = None;
        for y in la - 1..=la + 1 {
            for x in lo - 2..=lo + 2 {
                for o in self.0.get(&(y, x)).into_iter().flatten() {
                    let anteil = geo_core::haversine_km(lat, lon, o.0, o.1) / o.3;
                    if anteil <= 1.0 && beste.map_or(true, |(a, _)| anteil < a) {
                        beste = Some((anteil, &o.2));
                    }
                }
            }
        }
        beste.map(|(_, n)| n.to_string())
    }
}

struct RohAdresse {
    strasse: String,
    nummer: String,
    ort: Option<String>,
    plz: Option<String>,
    lat: f64,
    lon: f64,
}

/// Roher Ort von Interesse mit Lage (Knoten, Wegmitte oder Mitte der Außenringe einer Relation).
struct RohPunkt {
    poi: RohPoi,
    lat: f64,
    lon: f64,
}

struct Rel {
    art: FlaechenArt,
    name: String,
    ways: Vec<(i64, bool)>, // Weg-Kennung, innen?
}

fn tag<'a>(tags: &[(&'a str, &'a str)], k: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(a, _)| *a == k)
        .map(|(_, v)| *v)
        .filter(|v| !v.trim().is_empty())
}

const KEIN_STRASSENTYP: [&str; 9] = [
    "proposed",
    "construction",
    "platform",
    "bus_stop",
    "elevator",
    "corridor",
    "razed",
    "abandoned",
    "rest_area",
];

fn strassenweg<'a>(tags: &[(&'a str, &'a str)]) -> Option<(&'a str, &'a str)> {
    let h = tag(tags, "highway")?;
    if KEIN_STRASSENTYP.contains(&h) {
        return None;
    }
    // Autobahnen und Landstraßen haben oft keinen Namen, nur eine Nummer (`ref`, bei mehreren zählt die erste). Auf der Autobahn
    // ist die Nummer die Auskunft, sonst geht der Name vor (Anschriften an Bundesstraßen führen den Namen).
    let name = tag(tags, "name");
    let nummer = tag(tags, "ref").and_then(|r| r.split(';').map(str::trim).find(|r| !r.is_empty()));
    let name = match h {
        "motorway" => nummer.or(name),
        "trunk" | "primary" | "secondary" | "tertiary" | "unclassified" => name.or(nummer),
        _ => name,
    };
    Some((name?, h))
}

fn adresse_tags<'a>(tags: &[(&'a str, &'a str)]) -> Option<(&'a str, &'a str)> {
    Some((tag(tags, "addr:street")?, tag(tags, "addr:housenumber")?))
}

fn grenze(tags: &[(&str, &str)]) -> Option<(FlaechenArt, String)> {
    match (tag(tags, "boundary"), tag(tags, "admin_level")) {
        (Some("administrative"), Some("8")) => Some((FlaechenArt::Gemeinde, tag(tags, "name")?.to_string())),
        (Some("administrative"), Some("6")) => Some((FlaechenArt::Kreis, tag(tags, "name")?.to_string())),
        (Some("administrative"), Some("4")) => Some((FlaechenArt::Land, tag(tags, "name")?.to_string())),
        (Some("administrative"), Some("7")) => Some((FlaechenArt::Gemeindeteil, tag(tags, "name")?.to_string())),
        (Some("administrative"), Some("2")) => {
            let code = tag(tags, "ISO3166-1").or_else(|| tag(tags, "ISO3166-1:alpha2"))?;
            Some((FlaechenArt::Staat, format!("{code}|{}", tag(tags, "name")?)))
        }
        (Some("postal_code"), _) => {
            let p = tag(tags, "postal_code").or_else(|| tag(tags, "ref"))?;
            Some((FlaechenArt::Plz, p.to_string()))
        }
        _ => None,
    }
}

/// Ein Tempolimit-Wert, nur wenn eindeutig: Zahl mit oder ohne "km/h", "mph" (umgerechnet) und die ausdrücklich am Weg stehenden
/// Zonenwerte `DE:urban` (50) und `DE:rural` (100). Alles andere (`none`, `signals`, `walk`, `DE:motorway`, Listen ...): kein Limit.
pub fn maxspeed_wert(v: &str) -> Option<u16> {
    let v = v.trim();
    let wert = match v {
        "DE:urban" => return Some(50),
        "DE:rural" => return Some(100),
        _ => {
            let (zahl, einheit) = match v.find(|c: char| !c.is_ascii_digit()) {
                Some(p) => (&v[..p], v[p..].trim()),
                None => (v, ""),
            };
            let n: f64 = zahl.parse().ok()?;
            match einheit {
                "" | "km/h" => n,
                "mph" => (n * 1.609_344).round(),
                _ => return None,
            }
        }
    };
    (5.0..=200.0).contains(&wert).then_some(wert as u16)
}

/// (allgemein, vorwärts, rückwärts): `maxspeed`, `maxspeed:forward`, `maxspeed:backward`; vorwärts heißt entlang der Wegrichtung.
pub fn maxspeed_tags(tags: &[(&str, &str)]) -> (Option<u16>, Option<u16>, Option<u16>) {
    let w = |k: &str| tag(tags, k).and_then(maxspeed_wert);
    (w("maxspeed"), w("maxspeed:forward"), w("maxspeed:backward"))
}

/// Einbahnrichtung relativ zur Wegrichtung. `oneway=-1` heißt **gegen** die Wegrichtung. Kreisverkehr und Autobahn gelten als Einbahn
/// (Folgerung aus OSM), außer `oneway=no` steht am Weg. `reversible`/`alternating`: keine feste Richtung. Unbekannte Werte: nichts erzwingen.
pub fn einbahn(tags: &[(&str, &str)], highway: &str) -> Einbahn {
    match tag(tags, "oneway") {
        Some("yes" | "true" | "1") => Einbahn::Vor,
        Some("-1" | "reverse") => Einbahn::Zurueck,
        Some("reversible" | "alternating") => Einbahn::Wechselnd,
        Some("no" | "false" | "0") => Einbahn::Nein,
        Some(_) => Einbahn::Nein,
        None if tag(tags, "junction") == Some("roundabout") || matches!(highway, "motorway" | "motorway_link") => {
            Einbahn::Vor
        }
        None => Einbahn::Nein,
    }
}

fn oeffentlich(tags: &[(&str, &str)], highway: &str) -> bool {
    if matches!(tag(tags, "access"), Some("private" | "no")) {
        return false;
    }
    !(highway == "service"
        && matches!(
            tag(tags, "service"),
            Some("parking_aisle" | "driveway" | "drive-through")
        ))
}

fn tags_von<'a, I: Iterator<Item = (&'a str, &'a str)>>(i: I) -> Vec<(&'a str, &'a str)> {
    i.collect()
}

struct Knoten {
    ids: Vec<u64>,
    koord: Vec<(i32, i32)>,
}

impl Knoten {
    fn hole(&self, id: i64) -> Option<(f64, f64)> {
        let i = self.ids.binary_search(&(id as u64)).ok()?;
        let (la, lo) = self.koord[i];
        Some((f64::from(la) / 1e7, f64::from(lo) / 1e7))
    }
}

fn sortiert_dedup(v: &mut Vec<u64>) {
    v.sort_unstable();
    v.dedup();
}

pub fn lese_pbf(pfad: &Path) -> Result<Ergebnis> {
    let mut z = Zaehler::default();

    // Durchlauf 1: Grenzrelationen (Mitglieder und Namen)
    let mut rels: Vec<Rel> = Vec::new();
    // Flächen-POI als Relation (Multipolygon): Außenringe, deren Mitte gebraucht wird
    let mut poi_rels: Vec<(RohPoi, Vec<i64>)> = Vec::new();
    ElementReader::from_path(pfad)?.for_each(|e| {
        if let Element::Relation(r) = e {
            let tags = tags_von(r.tags());
            if tag(&tags, "type") == Some("multipolygon") && tag(&tags, "boundary").is_none() {
                if let Some(poi) = poi_aus_tags(&tags) {
                    let aussen: Vec<i64> = r
                        .members()
                        .filter(|m| m.member_type == RelMemberType::Way && m.role().map_or(true, |r| r != "inner"))
                        .map(|m| m.member_id)
                        .collect();
                    if !aussen.is_empty() {
                        poi_rels.push((poi, aussen));
                    }
                }
            }
            if let Some((art, name)) = grenze(&tags) {
                let ways = r
                    .members()
                    .filter(|m| m.member_type == RelMemberType::Way)
                    .map(|m| (m.member_id, m.role().map_or(false, |r| r == "inner")))
                    .collect();
                rels.push(Rel { art, name, ways });
            }
        }
    })?;
    let grenzwege: HashSet<i64> = rels.iter().flat_map(|r| r.ways.iter().map(|w| w.0)).collect();
    let poi_rel_wege: HashSet<i64> = poi_rels.iter().flat_map(|r| r.1.iter().copied()).collect();

    // Durchlauf 2: gebrauchte Knoten
    let mut gebraucht: Vec<u64> = Vec::new();
    ElementReader::from_path(pfad)?.for_each(|e| {
        if let Element::Way(w) = e {
            let tags = tags_von(w.tags());
            if strassenweg(&tags).is_some()
                || adresse_tags(&tags).is_some()
                || grenzwege.contains(&w.id())
                || poi_rel_wege.contains(&w.id())
                || ist_poi(&tags)
            {
                gebraucht.extend(w.refs().map(|r| r as u64));
                if gebraucht.len() > 48_000_000 {
                    sortiert_dedup(&mut gebraucht);
                }
            }
        }
    })?;
    sortiert_dedup(&mut gebraucht);

    // Durchlauf 3: Koordinaten der gebrauchten Knoten (Zusammenführung, Datei sortiert) und Adressknoten
    let mut knoten = Knoten {
        koord: vec![(0, 0); gebraucht.len()],
        ids: gebraucht,
    };
    let mut roh: Vec<RohAdresse> = Vec::new();
    let mut roh_pois: Vec<RohPunkt> = Vec::new();
    let mut orte: Vec<(f64, f64, String, f64)> = Vec::new();
    let (mut zeiger, mut letzte_id, mut unsortiert) = (0usize, i64::MIN, false);
    let mut knoten_ein = |id: i64, lat: f64, lon: f64, tags: &[(&str, &str)]| {
        if id < letzte_id {
            unsortiert = true;
        }
        letzte_id = id;
        while zeiger < knoten.ids.len() && knoten.ids[zeiger] < id as u64 {
            zeiger += 1;
        }
        if zeiger < knoten.ids.len() && knoten.ids[zeiger] == id as u64 {
            knoten.koord[zeiger] = ((lat * 1e7).round() as i32, (lon * 1e7).round() as i32);
        }
        if let Some((s, n)) = adresse_tags(tags) {
            roh.push(RohAdresse {
                strasse: s.into(),
                nummer: n.into(),
                ort: tag(tags, "addr:city").map(Into::into),
                plz: tag(tags, "addr:postcode").map(Into::into),
                lat,
                lon,
            });
        } else if tag(tags, "addr:housenumber").is_some() {
            z.adressen_ohne_strasse += 1;
        }
        if !tags.is_empty() {
            if let Some((name, km)) = ortsknoten(tags) {
                orte.push((lat, lon, name, km));
            }
            if let Some(poi) = poi_aus_tags(tags) {
                roh_pois.push(RohPunkt { poi, lat, lon });
            }
        }
    };
    ElementReader::from_path(pfad)?.for_each(|e| match e {
        Element::Node(n) => knoten_ein(n.id(), n.lat(), n.lon(), &tags_von(n.tags())),
        Element::DenseNode(n) => knoten_ein(n.id(), n.lat(), n.lon(), &tags_von(n.tags())),
        _ => {}
    })?;
    if unsortiert {
        bail!("PBF-Datei ist nicht nach Knotenkennung sortiert (Zusammenführung nicht möglich)");
    }

    // Durchlauf 4: Wege mit Geometrie
    let mut segmente: Vec<Segment> = Vec::new();
    let mut grenzgeometrie: HashMap<i64, Vec<(f64, f64)>> = HashMap::new();
    let mut poi_mitten: HashMap<i64, (f64, f64)> = HashMap::new();
    ElementReader::from_path(pfad)?.for_each(|e| {
        let Element::Way(w) = e else { return };
        let tags = tags_von(w.tags());
        let strasse = strassenweg(&tags);
        let adr = adresse_tags(&tags);
        let ist_grenze = grenzwege.contains(&w.id());
        let way_poi = poi_aus_tags(&tags);
        let in_poi_rel = poi_rel_wege.contains(&w.id());
        if strasse.is_none() && adr.is_none() && !ist_grenze && way_poi.is_none() && !in_poi_rel {
            return;
        }
        let punkte: Vec<(f64, f64)> = w.refs().filter_map(|r| knoten.hole(r)).collect();
        if punkte.is_empty() {
            if strasse.is_some() {
                z.segmente_ohne_geometrie += 1;
            }
            return;
        }
        if ist_grenze {
            grenzgeometrie.insert(w.id(), punkte.clone());
        }
        if way_poi.is_some() || in_poi_rel {
            let k = punkte.len() as f64;
            let mitte = (
                punkte.iter().map(|p| p.0).sum::<f64>() / k,
                punkte.iter().map(|p| p.1).sum::<f64>() / k,
            );
            if in_poi_rel {
                poi_mitten.insert(w.id(), mitte);
            }
            if let Some(poi) = way_poi {
                roh_pois.push(RohPunkt {
                    poi,
                    lat: mitte.0,
                    lon: mitte.1,
                });
            }
        }
        if let Some((s, n)) = adr {
            let k = punkte.len() as f64;
            roh.push(RohAdresse {
                strasse: s.into(),
                nummer: n.into(),
                ort: tag(&tags, "addr:city").map(Into::into),
                plz: tag(&tags, "addr:postcode").map(Into::into),
                lat: punkte.iter().map(|p| p.0).sum::<f64>() / k,
                lon: punkte.iter().map(|p| p.1).sum::<f64>() / k,
            });
        } else if tag(&tags, "addr:housenumber").is_some() {
            z.adressen_ohne_strasse += 1;
        }
        if let Some((name, hw)) = strasse {
            segmente.push(Segment {
                way_id: w.id(),
                name: name.into(),
                highway: hw.into(),
                maxspeed: maxspeed_tags(&tags).0,
                maxspeed_vor: maxspeed_tags(&tags).1,
                maxspeed_zurueck: maxspeed_tags(&tags).2,
                einbahn: einbahn(&tags, hw),
                oeffentlich: oeffentlich(&tags, hw),
                punkte,
                aliase: ["name:en", "name:latin", "int_name"]
                    .iter()
                    .filter_map(|k| tag(&tags, k))
                    .filter(|a| *a != name)
                    .map(String::from)
                    .chain(geo_core::schrift_teile(name))
                    .collect(),
                ort: None,
                plz: None,
                land: None,
                staat: 0,
            });
        }
    })?;
    drop(knoten); // die Koordinaten aller Knoten (bei großen Ländern über 1 GB) braucht ab hier niemand mehr

    // Relationen als Fläche: Mitte der Außenringe (nur die Ringe, deren Lage bekannt ist)
    for (poi, aussen) in poi_rels {
        let m: Vec<(f64, f64)> = aussen.iter().filter_map(|w| poi_mitten.get(w).copied()).collect();
        if !m.is_empty() {
            let k = m.len() as f64;
            roh_pois.push(RohPunkt {
                poi,
                lat: m.iter().map(|p| p.0).sum::<f64>() / k,
                lon: m.iter().map(|p| p.1).sum::<f64>() / k,
            });
        }
    }
    drop(poi_mitten);

    // Flächen aus Relationen
    let mut flaechen: Vec<Flaeche> = Vec::new();
    for r in &rels {
        let geometrie = |innen: bool| -> Vec<Vec<(f64, f64)>> {
            r.ways
                .iter()
                .filter(|(_, i)| *i == innen)
                .filter_map(|(id, _)| grenzgeometrie.get(id).cloned())
                .collect()
        };
        let (aussen, loecher) = (ringe_bauen(geometrie(false)), ringe_bauen(geometrie(true)));
        if let Some(f) = flaeche_aus_ringen(r.art, r.name.clone(), aussen, loecher) {
            match r.art {
                FlaechenArt::Gemeinde => z.gemeinden += 1,
                FlaechenArt::Kreis => z.kreise += 1,
                FlaechenArt::Land => z.laender += 1,
                FlaechenArt::Plz => z.plz_flaechen += 1,
                FlaechenArt::Gemeindeteil | FlaechenArt::Staat => {}
            }
            flaechen.push(f);
        }
    }
    drop(grenzgeometrie);
    let index = FlaechenIndex::neu(flaechen);
    let ortsgitter = Ortsgitter::neu(orte);

    // Ort: Gemeinde (8), Ebene 7, Kreis/Stadtgemeinde (6), bei Stadtstaaten das Land (4) (Reihenfolge der Altlösung 8 > 6 > 4);
    // sonst die nächste Ortschaft und außerhalb Deutschlands zuletzt Landesteil oder Staat (Stadtstaaten wie Monaco)
    let mut staaten_liste: Vec<(String, String)> = Vec::new();
    let mut ort_plz_land = |lat: f64, lon: f64| {
        let flaeche = |art| index.finde(art, lat, lon).map(|f| f.name.clone());
        let staat = flaeche(FlaechenArt::Staat);
        let staat = staat.as_deref().and_then(|s| s.split_once('|'));
        let deutsch = staat.map_or(true, |s| s.0 == "DE");
        let landesteil = flaeche(FlaechenArt::Land);
        let land = landesteil.as_deref().filter(|_| deutsch).and_then(Land::aus_name);
        let stadtstaat = landesteil
            .clone()
            .filter(|_| matches!(land, Some(Land::HH | Land::BE | Land::HB)));
        let ort = flaeche(FlaechenArt::Gemeinde)
            .or_else(|| flaeche(FlaechenArt::Gemeindeteil))
            .or_else(|| flaeche(FlaechenArt::Kreis))
            .or(stadtstaat)
            .or_else(|| ortsgitter.naechster(lat, lon))
            .or_else(|| landesteil.clone().filter(|_| land.is_none()))
            .or_else(|| staat.filter(|s| s.0 != "DE").map(|s| s.1.to_string()));
        let nummer = staat.map_or(0, |(code, name)| {
            let i = staaten_liste.iter().position(|s| s.0 == code).unwrap_or_else(|| {
                staaten_liste.push((code.into(), name.into()));
                staaten_liste.len() - 1
            });
            i as u16 + 1
        });
        (ort, flaeche(FlaechenArt::Plz), land, nummer)
    };

    // Staat des Auszugs: in dem mindestens 90 % der Straßen und Adressen liegen; Bundesländer heißen immer Deutschland
    let mut staaten: HashMap<String, u64> = HashMap::new();
    let mut gezaehlt = 0u64;
    for (lat, lon) in segmente
        .iter()
        .map(|s| s.punkte[s.punkte.len() / 2])
        .chain(roh.iter().map(|a| (a.lat, a.lon)))
    {
        gezaehlt += 1;
        if let Some(f) = index.finde(FlaechenArt::Staat, lat, lon) {
            *staaten.entry(f.name.clone()).or_default() += 1;
        }
    }
    let staat = staaten
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .filter(|(_, n)| n * 10 >= gezaehlt * 9)
        .and_then(|(s, _)| s.split_once('|').map(|(c, n)| (c.to_string(), n.to_string())));

    for s in &mut segmente {
        let m = s.punkte[s.punkte.len() / 2];
        (s.ort, s.plz, s.land, s.staat) = ort_plz_land(m.0, m.1);
    }
    z.segmente = segmente.len() as u64;

    // Straße, Ort und PLZ kommen je Hausnummer wieder: gemeinsam gehalten (Arbeitsspeicher beim Bau)
    let mut pool = Pool::default();
    z.pois_gelesen = roh_pois.len() as u64;
    let mut pois: Vec<Ziel> = Vec::with_capacity(roh_pois.len());
    // andere Namen der Ortschaften als eigene Sätze hinter den ursprünglichen (bei Gleichstand gewinnt `name`)
    let mut schreibweisen: Vec<Ziel> = Vec::new();
    for r in roh_pois {
        let (ort, plz, land, staat_nr) = ort_plz_land(r.lat, r.lon);
        let p = r.poi;
        let adresse = match (p.strasse, p.nummer) {
            (Some(s), Some(n)) => Some(format!("{s} {n}")),
            (Some(s), None) => Some(s),
            _ => None,
        };
        pois.push(Ziel {
            art: ZielArt::Poi,
            name: p.name,
            marke: p.marke,
            kategorie: p.kategorie,
            unterart: pool.kuerze(&p.unterart),
            adresse,
            plz: p.plz.or(plz).map(|x| pool.kuerze(&x)),
            ort: p.ort.or(ort).map(|x| pool.kuerze(&x)),
            lat: r.lat,
            lon: r.lon,
            land,
            stop_id: None,
            staat: staat_nr,
        });
        for name in p.aliase {
            let mut z = pois[pois.len() - 1].clone();
            z.name = name;
            schreibweisen.push(z);
        }
    }
    pois.append(&mut schreibweisen);
    let mut adressen = Vec::with_capacity(roh.len());
    for a in roh {
        z.adressen_gelesen += 1;
        let (ort, plz, land, staat_nr) = ort_plz_land(a.lat, a.lon);
        let Some(ort) = a.ort.or(ort) else {
            z.adressen_ohne_ort += 1;
            continue;
        };
        adressen.push(Kandidat {
            quelle: Quelle::Osm,
            // die Kennung (n123/w456) wird nirgends gebraucht und nicht gehalten
            quelle_id: String::new(),
            strasse: pool.kuerze(&a.strasse),
            hausnummer: a.nummer,
            plz: a.plz.or(plz).map(|p| pool.kuerze(&p)),
            ort: Some(pool.kuerze(&ort)),
            gemeinde_schluessel: None,
            land,
            staat: staat_nr,
            lat: a.lat,
            lon: a.lon,
            qualitaet: None,
        });
    }
    Ok(Ergebnis {
        adressen,
        segmente,
        pois,
        zaehler: z,
        staat,
        staaten: staaten_liste,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maxspeed_nur_eindeutige_werte() {
        let m = |v: &str| maxspeed_wert(v);
        assert_eq!(m("30"), Some(30));
        assert_eq!(m("50 km/h"), Some(50));
        assert_eq!(m("50km/h"), Some(50));
        assert_eq!(m("30 mph"), Some(48), "mph eindeutig umgerechnet");
        assert_eq!(m("DE:urban"), Some(50), "ausdrücklich am Weg: innerorts 50");
        assert_eq!(m("DE:rural"), Some(100), "ausdrücklich am Weg: außerorts 100");
        // alles andere ist nicht eindeutig: kein Limit
        for v in [
            "none",
            "signals",
            "walk",
            "variable",
            "DE:motorway",
            "DE:living_street",
            "DE:bicycle_road",
            "50;30",
            "50 30",
            "schnell",
            "",
            "0",
            "-30",
            "999",
            "1e2",
            "30 knots",
            "50 mph;30",
        ] {
            assert_eq!(m(v), None, "{v}");
        }
    }

    #[test]
    fn maxspeed_je_richtung_aus_den_tags() {
        let t = |tags: &[(&str, &str)]| maxspeed_tags(tags);
        assert_eq!(t(&[("maxspeed", "30")]), (Some(30), None, None));
        assert_eq!(
            t(&[("maxspeed:forward", "30"), ("maxspeed:backward", "50")]),
            (None, Some(30), Some(50))
        );
        assert_eq!(
            t(&[("maxspeed", "50"), ("maxspeed:backward", "30")]),
            (Some(50), None, Some(30))
        );
        assert_eq!(t(&[]), (None, None, None), "kein Tag, kein Limit (nichts geraten)");
        assert_eq!(t(&[("highway", "motorway")]), (None, None, None));
    }

    #[test]
    fn einbahn_aus_oneway_und_folgerungen() {
        use geo_core::Einbahn::*;
        let e = |tags: &[(&str, &str)], hw: &str| einbahn(tags, hw);
        for v in ["yes", "true", "1"] {
            assert_eq!(e(&[("oneway", v)], "residential"), Vor, "{v}");
        }
        for v in ["-1", "reverse"] {
            assert_eq!(
                e(&[("oneway", v)], "residential"),
                Zurueck,
                "oneway={v} heißt gegen die Wegrichtung"
            );
        }
        for v in ["reversible", "alternating"] {
            assert_eq!(e(&[("oneway", v)], "residential"), Wechselnd, "{v}");
        }
        for v in ["no", "false", "0"] {
            assert_eq!(e(&[("oneway", v)], "residential"), Nein, "{v}");
        }
        assert_eq!(e(&[], "residential"), Nein);
        // Folgerungen aus OSM: Kreisverkehr und Autobahn sind Einbahn, außer oneway=no steht ausdrücklich da
        assert_eq!(e(&[("junction", "roundabout")], "residential"), Vor);
        assert_eq!(e(&[("junction", "roundabout"), ("oneway", "no")], "residential"), Nein);
        assert_eq!(e(&[], "motorway"), Vor);
        assert_eq!(e(&[], "motorway_link"), Vor);
        assert_eq!(e(&[("oneway", "no")], "motorway"), Nein);
        assert_eq!(
            e(&[("oneway", "-1")], "motorway"),
            Zurueck,
            "ausdrückliche Angabe gewinnt"
        );
        // unbekannte Werte: nichts erzwingen
        assert_eq!(e(&[("oneway", "yes;no")], "residential"), Nein);
        assert_eq!(e(&[("oneway", "banane")], "motorway"), Nein);
        assert_eq!(e(&[], "trunk"), Nein);
    }

    #[test]
    fn strassen_filter() {
        assert!(strassenweg(&[("highway", "residential"), ("name", "A")]).is_some());
        assert!(strassenweg(&[("highway", "residential")]).is_none());
        assert!(strassenweg(&[("highway", "construction"), ("name", "A")]).is_none());
        assert!(strassenweg(&[("name", "A")]).is_none());
        let n = |t: &[(&'static str, &'static str)]| strassenweg(t).map(|s| s.0);
        assert_eq!(
            n(&[("highway", "motorway"), ("name", "Nordring"), ("ref", "A 7")]),
            Some("A 7")
        );
        assert_eq!(n(&[("highway", "trunk"), ("ref", " B 205 ;B 4")]), Some("B 205"));
        assert_eq!(
            n(&[("highway", "primary"), ("name", "Kieler Straße"), ("ref", "B 4")]),
            Some("Kieler Straße")
        );
        assert_eq!(n(&[("highway", "footway"), ("ref", "7")]), None);
    }

    #[test]
    fn oeffentlich_regeln() {
        assert!(oeffentlich(&[("highway", "residential")], "residential"));
        assert!(!oeffentlich(&[("access", "private")], "residential"));
        assert!(!oeffentlich(&[("service", "parking_aisle")], "service"));
        assert!(oeffentlich(&[("service", "alley")], "service"));
    }

    #[test]
    fn grenzarten() {
        assert_eq!(
            grenze(&[("boundary", "administrative"), ("admin_level", "8"), ("name", "Kiel")])
                .unwrap()
                .0,
            FlaechenArt::Gemeinde
        );
        assert_eq!(
            grenze(&[("boundary", "postal_code"), ("postal_code", "24103")])
                .unwrap()
                .1,
            "24103"
        );
        assert!(grenze(&[("boundary", "administrative"), ("admin_level", "5"), ("name", "X")]).is_none());
    }
}
