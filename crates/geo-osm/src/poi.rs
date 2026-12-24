//! Orte von Interesse (POI) aus OSM-Tags: welche Objekte gelten, welche Kategorie und Unterart sie haben.
//! Reine Tag-Logik. Haltestellen sind absichtlich **nicht** dabei (sie kommen aus der zHV, damit es keine Doppelten gibt).

use geo_core::{haversine_km, normalisiere_kompakt, Kategorie, Ziel};

/// Was aus den Tags eines Objekts für die Suche übrig bleibt.
#[derive(Clone, Debug, PartialEq)]
pub struct RohPoi {
    /// nur Ortschaften: Namen in anderen Sprachen und Schriften
    pub aliase: Vec<String>,
    pub name: String,
    pub marke: Option<String>,
    pub kategorie: Kategorie,
    pub unterart: String,
    pub strasse: Option<String>,
    pub nummer: Option<String>,
    pub ort: Option<String>,
    pub plz: Option<String>,
}

fn tag<'a>(tags: &[(&'a str, &'a str)], k: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(a, _)| *a == k)
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

/// Amenity-Werte, die kein Ziel sind (Straßenmöbel, Entsorgung, Haltestellen usw.).
const AMENITY_OHNE: [&str; 26] = [
    "bench",
    "shelter",
    "waste_basket",
    "waste_disposal",
    "waste_transfer_station",
    "recycling",
    "bicycle_parking",
    "motorcycle_parking",
    "parking_space",
    "parking_entrance",
    "vending_machine",
    "post_box",
    "telephone",
    "hunting_stand",
    "bbq",
    "lounger",
    "grit_bin",
    "drinking_water",
    "watering_place",
    "give_box",
    "clock",
    "bus_station",
    "toilets",
    "fountain",
    "bicycle_repair_station",
    "dog_toilet",
];

const SHOP_OHNE: [&str; 5] = ["vacant", "no", "empty", "disused", "fixme"];

const SHOP_DIENST: [&str; 14] = [
    "hairdresser",
    "beauty",
    "laundry",
    "dry_cleaning",
    "tailor",
    "copyshop",
    "travel_agency",
    "massage",
    "tattoo",
    "locksmith",
    "ticket",
    "pet_grooming",
    "estate_agent",
    "funeral_directors",
];

fn amenity(v: &str) -> Kategorie {
    match v {
        "restaurant" | "fast_food" | "cafe" | "bar" | "pub" | "biergarten" | "ice_cream" | "food_court" => {
            Kategorie::EssenTrinken
        }
        "pharmacy" | "doctors" | "dentist" | "clinic" | "hospital" | "veterinary" | "nursing_home" => {
            Kategorie::Gesundheit
        }
        "school" | "kindergarten" | "university" | "college" | "library" | "music_school" | "language_school"
        | "child_care" | "driving_school" => Kategorie::Bildung,
        "fuel" | "car_rental" | "car_wash" | "car_sharing" | "charging_station" | "parking" | "bicycle_rental"
        | "taxi" | "ferry_terminal" | "boat_rental" => Kategorie::Verkehr,
        "cinema" | "theatre" | "arts_centre" | "nightclub" | "casino" | "community_centre" | "place_of_worship"
        | "social_centre" | "events_venue" | "planetarium" | "stripclub" => Kategorie::Freizeit,
        "marketplace" => Kategorie::Einkaufen,
        _ => Kategorie::Dienstleistung,
    }
}

fn tourismus(v: &str) -> Option<Kategorie> {
    match v {
        "hotel" | "hostel" | "guest_house" | "motel" | "apartment" | "camp_site" | "caravan_site" | "chalet" => {
            Some(Kategorie::Unterkunft)
        }
        "attraction" | "museum" | "gallery" | "zoo" | "theme_park" | "viewpoint" | "aquarium" => {
            Some(Kategorie::Freizeit)
        }
        _ => None,
    }
}

const LEISURE_OHNE: [&str; 6] = [
    "picnic_table",
    "fitness_station",
    "common",
    "bleachers",
    "firepit",
    "slipway",
];

/// Kategorie und Unterart eines Objekts, wenn es ein Ziel ist (ohne Namensprüfung).
fn klasse(tags: &[(&str, &str)]) -> Option<(Kategorie, String)> {
    // Haltestellen und Bahnhöfe gehören der zHV
    if tag(tags, "public_transport").is_some()
        || matches!(tag(tags, "highway"), Some("bus_stop"))
        || matches!(
            tag(tags, "railway"),
            Some("halt" | "station" | "tram_stop" | "subway_entrance")
        )
    {
        return None;
    }
    if tag(tags, "disused").is_some() || tag(tags, "abandoned").is_some() {
        return None;
    }
    if let Some(p) = tag(tags, "place").filter(|p| geo_core::ort_gewicht(p).is_some()) {
        return Some((Kategorie::Freizeit, p.into()));
    }
    if let Some(a) = tag(tags, "amenity") {
        if AMENITY_OHNE.contains(&a) {
            return None;
        }
        if a == "parking" && matches!(tag(tags, "access"), Some("private" | "no")) {
            return None;
        }
        let kebab = matches!(a, "fast_food" | "restaurant")
            && tag(tags, "cuisine").is_some_and(|c| {
                let c = c.to_lowercase();
                c.contains("kebab") || c.contains("doner") || c.contains("döner")
            });
        return Some((amenity(a), if kebab { "kebab".into() } else { a.into() }));
    }
    if let Some(s) = tag(tags, "shop") {
        if SHOP_OHNE.contains(&s) {
            return None;
        }
        let k = if SHOP_DIENST.contains(&s) {
            Kategorie::Dienstleistung
        } else if matches!(s, "optician" | "hearing_aids" | "medical_supply") {
            Kategorie::Gesundheit
        } else {
            Kategorie::Einkaufen
        };
        return Some((k, s.into()));
    }
    if let Some(t) = tag(tags, "tourism").and_then(|t| tourismus(t).map(|k| (k, t))) {
        return Some((t.0, t.1.into()));
    }
    if let Some(l) = tag(tags, "leisure") {
        if LEISURE_OHNE.contains(&l) {
            return None;
        }
        return Some((Kategorie::Freizeit, l.into()));
    }
    if let Some(h) = tag(tags, "healthcare") {
        return Some((Kategorie::Gesundheit, h.into()));
    }
    if let Some(o) = tag(tags, "office") {
        return Some((Kategorie::Dienstleistung, o.into()));
    }
    if let Some(c) = tag(tags, "craft") {
        return Some((Kategorie::Dienstleistung, c.into()));
    }
    if let Some(h) = tag(tags, "historic") {
        if matches!(
            h,
            "castle" | "monument" | "memorial" | "ruins" | "archaeological_site" | "manor" | "fort"
        ) {
            return Some((Kategorie::Freizeit, h.into()));
        }
    }
    if let Some(a) = tag(tags, "aeroway") {
        if matches!(a, "terminal" | "aerodrome") {
            return Some((Kategorie::Verkehr, a.into()));
        }
    }
    None
}

/// Der Ort von Interesse zu den Tags eines Knotens, Weges oder einer Relation. Ohne `name` (oder, ersatzweise, `brand`) gibt es keinen.
/// Weitere Namen einer Ortschaft: bei Städten alle `name:<Sprache>`, sonst nur die lateinischen (`name:en`, `int_name`).
fn ortsnamen(tags: &[(&str, &str)]) -> Vec<String> {
    let Some(art) = tag(tags, "place").filter(|p| geo_core::ort_gewicht(p).is_some()) else {
        return vec![];
    };
    let Some(name) = tag(tags, "name") else { return vec![] };
    let stadt = matches!(art, "city" | "town");
    let sprache = |k: &str| {
        k.strip_prefix("name:")
            .is_some_and(|s| (2..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase()))
    };
    let mut gesehen = std::collections::HashSet::from([geo_core::normalisiere(name)]);
    let weitere = tags
        .iter()
        .filter(|(k, _)| matches!(*k, "name:en" | "name:latin" | "int_name") || (stadt && sprache(k)))
        .map(|(_, v)| v.to_string());
    weitere
        .chain(geo_core::schrift_teile(name))
        .filter(|a| gesehen.insert(geo_core::normalisiere(a)))
        .collect()
}

pub fn poi_aus_tags(tags: &[(&str, &str)]) -> Option<RohPoi> {
    let (kategorie, unterart) = klasse(tags)?;
    let marke = tag(tags, "brand").map(str::to_string);
    let name = tag(tags, "name").map(str::to_string).or_else(|| marke.clone())?;
    if name.chars().count() < 2 || name.chars().count() > 120 {
        return None;
    }
    Some(RohPoi {
        name,
        marke,
        kategorie,
        unterart,
        strasse: tag(tags, "addr:street").map(str::to_string),
        nummer: tag(tags, "addr:housenumber").map(str::to_string),
        ort: tag(tags, "addr:city").map(str::to_string),
        aliase: ortsnamen(tags),
        plz: tag(tags, "addr:postcode").map(str::to_string),
    })
}

/// Ist das Objekt (unabhängig vom Namen) ein Ziel? Entscheidet, ob die Knoten eines Weges gebraucht werden.
pub fn ist_poi(tags: &[(&str, &str)]) -> bool {
    poi_aus_tags(tags).is_some()
}

/// Doppelte entfernen, die OSM oft selbst erzeugt (Knoten und Gebäudefläche für dasselbe Geschäft): gleicher Name, gleiche Unterart
/// und weniger als 15 m Abstand. Gleiche Marken **weiter** auseinander (zwei Penny im selben Viertel) bleiben getrennte Ziele.
/// Es bleibt der Eintrag mit mehr Angaben (Adresse, Marke); die Reihenfolge der Ausgabe ist deterministisch.
pub fn entdoppeln(mut v: Vec<Ziel>) -> Vec<Ziel> {
    v.sort_by(|a, b| {
        (normalisiere_kompakt(&a.name), &a.unterart)
            .cmp(&(normalisiere_kompakt(&b.name), &b.unterart))
            .then(a.lat.total_cmp(&b.lat))
            .then(a.lon.total_cmp(&b.lon))
    });
    let reich = |z: &Ziel| usize::from(z.adresse.is_some()) + usize::from(z.marke.is_some());
    let mut aus: Vec<Ziel> = Vec::with_capacity(v.len());
    let mut gruppe_start = 0usize;
    let mut gruppe_schluessel = String::new();
    for z in v {
        let sk = format!("{}\u{1}{}", normalisiere_kompakt(&z.name), z.unterart);
        if sk != gruppe_schluessel {
            gruppe_schluessel = sk;
            gruppe_start = aus.len();
        }
        let mut doppelt = None;
        for i in (gruppe_start..aus.len()).rev() {
            // nach Breite sortiert: ab hier nur noch weiter entfernte Einträge
            if z.lat - aus[i].lat > 0.0002 {
                break;
            }
            if haversine_km(z.lat, z.lon, aus[i].lat, aus[i].lon) * 1000.0 < 15.0 {
                doppelt = Some(i);
                break;
            }
        }
        match doppelt {
            Some(i) if reich(&z) > reich(&aus[i]) => aus[i] = z,
            Some(_) => {}
            None => aus.push(z),
        }
    }
    aus
}

#[cfg(test)]
mod tests_entdoppeln {
    use super::*;
    use geo_core::ZielArt;

    fn z(name: &str, lat: f64, lon: f64, adresse: Option<&str>) -> Ziel {
        Ziel {
            art: ZielArt::Poi,
            name: name.into(),
            marke: None,
            kategorie: Kategorie::Einkaufen,
            unterart: "supermarket".into(),
            adresse: adresse.map(Into::into),
            plz: None,
            ort: None,
            lat,
            lon,
            land: None,
            stop_id: None,
            staat: 0,
        }
    }

    #[test]
    fn staedte_und_doerfer_sind_ziele_weil_photon_sie_liefert() {
        for art in ["city", "town", "village", "suburb"] {
            let p = poi_aus_tags(&[("place", art), ("name", "Flensburg")]).unwrap_or_else(|| panic!("{art}"));
            assert_eq!(p.unterart, art);
        }
        assert!(poi_aus_tags(&[("place", "hamlet"), ("name", "Ort")]).is_none());
        assert!(poi_aus_tags(&[("place", "city")]).is_none(), "ohne Namen nicht");
    }

    #[test]
    fn knoten_und_flaeche_desselben_geschaefts_werden_eins() {
        let v = entdoppeln(vec![
            z("Penny", 54.3, 10.1, None),
            z("Penny", 54.30005, 10.10005, Some("Weg 1")),
        ]);
        assert_eq!(v.len(), 1);
        assert_eq!(
            v[0].adresse.as_deref(),
            Some("Weg 1"),
            "der Eintrag mit mehr Angaben bleibt"
        );
    }

    #[test]
    fn gleiche_marke_nebeneinander_bleibt_getrennt() {
        // 100 m auseinander: zwei Filialen, nicht zusammenwerfen
        let v = entdoppeln(vec![z("Penny", 54.3, 10.1, None), z("PENNY", 54.3009, 10.1, None)]);
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn andere_unterart_oder_name_wird_nicht_vermischt() {
        let mut b = z("Penny", 54.3, 10.1, None);
        b.unterart = "bakery".into();
        assert_eq!(
            entdoppeln(vec![z("Penny", 54.3, 10.1, None), b, z("Aldi", 54.3, 10.1, None)]).len(),
            3
        );
    }

    #[test]
    fn reihenfolge_ist_stabil() {
        let a = entdoppeln(vec![z("B", 1.0, 1.0, None), z("A", 2.0, 2.0, None)]);
        let b = entdoppeln(vec![z("A", 2.0, 2.0, None), z("B", 1.0, 1.0, None)]);
        assert_eq!(a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(t: &[(&str, &str)]) -> Option<RohPoi> {
        poi_aus_tags(t)
    }

    #[test]
    fn supermarkt_mit_marke_und_adresse() {
        let r = p(&[
            ("shop", "supermarket"),
            ("name", "Penny"),
            ("brand", "Penny"),
            ("addr:street", "Holstenstraße"),
            ("addr:housenumber", "10"),
            ("addr:city", "Kiel"),
        ])
        .unwrap();
        assert_eq!(r.kategorie, Kategorie::Einkaufen);
        assert_eq!(r.unterart, "supermarket");
        assert_eq!(r.marke.as_deref(), Some("Penny"));
        assert_eq!(r.strasse.as_deref(), Some("Holstenstraße"));
    }

    #[test]
    fn marke_ersetzt_fehlenden_namen_nichts_ohne_beides() {
        assert_eq!(p(&[("shop", "supermarket"), ("brand", "Aldi")]).unwrap().name, "Aldi");
        assert!(
            p(&[("shop", "supermarket")]).is_none(),
            "ohne Namen und Marke kein Ziel"
        );
    }

    #[test]
    fn kategorien() {
        let k = |t: &[(&str, &str)]| p(t).unwrap().kategorie;
        assert_eq!(k(&[("amenity", "restaurant"), ("name", "Xa")]), Kategorie::EssenTrinken);
        assert_eq!(k(&[("amenity", "pharmacy"), ("name", "Xa")]), Kategorie::Gesundheit);
        assert_eq!(
            k(&[("healthcare", "physiotherapist"), ("name", "Xa")]),
            Kategorie::Gesundheit
        );
        assert_eq!(k(&[("amenity", "bank"), ("name", "Xa")]), Kategorie::Dienstleistung);
        assert_eq!(k(&[("office", "lawyer"), ("name", "Xa")]), Kategorie::Dienstleistung);
        assert_eq!(k(&[("craft", "carpenter"), ("name", "Xa")]), Kategorie::Dienstleistung);
        assert_eq!(k(&[("shop", "hairdresser"), ("name", "Xa")]), Kategorie::Dienstleistung);
        assert_eq!(k(&[("shop", "optician"), ("name", "Xa")]), Kategorie::Gesundheit);
        assert_eq!(k(&[("leisure", "park"), ("name", "Xa")]), Kategorie::Freizeit);
        assert_eq!(k(&[("tourism", "museum"), ("name", "Xa")]), Kategorie::Freizeit);
        assert_eq!(k(&[("tourism", "hotel"), ("name", "Xa")]), Kategorie::Unterkunft);
        assert_eq!(k(&[("amenity", "fuel"), ("name", "Xa")]), Kategorie::Verkehr);
        assert_eq!(k(&[("amenity", "university"), ("name", "Xa")]), Kategorie::Bildung);
    }

    #[test]
    fn doener_wird_aus_cuisine_belegt_nicht_geraten() {
        let r = p(&[
            ("amenity", "fast_food"),
            ("name", "Mevlana"),
            ("cuisine", "kebab;turkish"),
        ])
        .unwrap();
        assert_eq!(r.unterart, "kebab");
        let r = p(&[
            ("amenity", "fast_food"),
            ("name", "Burger Hütte"),
            ("cuisine", "burger"),
        ])
        .unwrap();
        assert_eq!(r.unterart, "fast_food");
    }

    #[test]
    fn haltestellen_und_strassenmoebel_sind_keine_ziele() {
        assert!(p(&[("highway", "bus_stop"), ("name", "Kiel Hbf")]).is_none());
        assert!(p(&[("public_transport", "platform"), ("name", "A"), ("amenity", "shelter")]).is_none());
        assert!(p(&[("railway", "station"), ("name", "Kiel Hbf")]).is_none());
        assert!(p(&[("amenity", "bench"), ("name", "Aussicht")]).is_none());
        assert!(p(&[("shop", "vacant"), ("name", "Leer")]).is_none());
        assert!(p(&[("amenity", "restaurant"), ("name", "Alt"), ("disused", "yes")]).is_none());
        assert!(p(&[("amenity", "parking"), ("name", "Hof"), ("access", "private")]).is_none());
    }

    #[test]
    fn unsinnige_namen_fliegen_raus() {
        assert!(p(&[("shop", "bakery"), ("name", "x")]).is_none());
        assert!(p(&[("shop", "bakery"), ("name", &"a".repeat(121))]).is_none());
    }
}
