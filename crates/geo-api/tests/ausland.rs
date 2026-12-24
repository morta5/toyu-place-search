//! Andere Länder: fremde Schriften, andere Postleitzahlen, Hausnummer vor der Straße, Orte ohne Gemeindegrenze.
//! Alle Daten sind erfunden (kleine synthetische Auszüge).

mod gemeinsam;

use gemeinsam::{anfrage, Testapp};
use geo_testkit::PbfBauer;

struct Welt {
    b: PbfBauer,
    n: i64,
}

impl Welt {
    /// Staatsfläche (Ebene 2) als Rechteck um (lat, lon).
    fn staat(code: &str, name: &str, lat: f64, lon: f64) -> Self {
        let mut w = Welt {
            b: PbfBauer::default(),
            n: 0,
        };
        let ecken = [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)];
        for (i, (dy, dx)) in ecken.iter().enumerate() {
            w.b.knoten(1 + i as i64, lat + dy, lon + dx, &[]);
        }
        w.b.weg(1, &[1, 2, 3, 4, 1], &[]);
        w.b.relation(
            1,
            &[(1, false)],
            &[
                ("boundary", "administrative"),
                ("admin_level", "2"),
                ("name", name),
                ("ISO3166-1", code),
            ],
        );
        w.n = 100;
        w
    }

    fn knoten(&mut self, lat: f64, lon: f64, t: &[(&str, &str)]) -> i64 {
        self.n += 1;
        self.b.knoten(self.n, lat, lon, t);
        self.n
    }

    /// Straße mit zwei Punkten.
    fn strasse(&mut self, lat: f64, lon: f64, t: &[(&str, &str)]) {
        let a = self.knoten(lat, lon, &[]);
        let z = self.knoten(lat, lon + 0.001, &[]);
        let mut tags = t.to_vec();
        if !tags.iter().any(|(k, _)| *k == "highway") {
            tags.push(("highway", "residential"));
        }
        self.b.weg(1000 + a, &[a, z], &tags);
    }

    fn app(&self) -> Testapp {
        let dir = tempfile::tempdir().unwrap();
        let pbf = dir.path().join("land.osm.pbf");
        std::fs::write(&pbf, self.b.schreibe()).unwrap();
        geo_bau::bauen(&pbf, &[], &dir.path().join("index"), "test").unwrap();
        let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
        let state = geo_api::AppState::neu(index, geo_auth::Auth::aus(), Some(dir.path().join("index")), vec![]);
        Testapp {
            router: geo_api::app(state),
            _dir: dir,
        }
    }
}

fn kodiert(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Eigenschaften des ersten Treffers der Photon-Schnittstelle.
async fn erster(app: &Testapp, q: &str) -> serde_json::Value {
    let (s, _, v) = anfrage(app, "GET", &format!("/photon/api/?q={}", kodiert(q)), None, None).await;
    assert_eq!(s, 200, "{q}");
    v["features"][0]["properties"].clone()
}

fn griechenland() -> Welt {
    let mut w = Welt::staat("GR", "Ελλάς", 35.5, 24.0);
    w.knoten(35.512, 24.018, &[("place", "town"), ("name", "Χανιά")]);
    w.strasse(
        35.51,
        24.02,
        &[("name", "Οδός Χάληδων"), ("name:en", "Chalidon Street")],
    );
    w.knoten(
        35.5101,
        24.0205,
        &[
            ("addr:street", "Οδός Χάληδων"),
            ("addr:housenumber", "12"),
            ("addr:postcode", "731 31"),
        ],
    );
    w
}

#[tokio::test]
async fn nichtlateinische_schrift_ohne_gemeindegrenze() {
    let app = griechenland().app();
    // ohne Akzente und klein getippt
    for q in ["οδος χαληδων", "Χάληδων", "Chalidon"] {
        let p = erster(&app, q).await;
        assert_eq!(p["name"], "Οδός Χάληδων", "{q}: {p}");
        assert_eq!(p["city"], "Χανιά", "{q}");
    }
    let p = erster(&app, "Οδός Χάληδων 12, 731 31 Χανιά").await;
    assert_eq!(p["housenumber"], "12", "{p}");
    assert_eq!(p["postcode"], "731 31");
    assert_eq!(p["countrycode"], "GR");
    assert_eq!(p["country"], "Ελλάς");
}

#[tokio::test]
async fn hausnummer_vor_der_strasse_und_akzente() {
    let mut w = Welt::staat("FR", "France", 43.7, 7.3);
    w.knoten(43.701, 7.301, &[("place", "town"), ("name", "Sainte-Élise")]);
    w.strasse(43.70, 7.30, &[("name", "Rue de l'Église")]);
    w.knoten(
        43.7001,
        7.3005,
        &[
            ("addr:street", "Rue de l'Église"),
            ("addr:housenumber", "7"),
            ("addr:postcode", "06190"),
        ],
    );
    let app = w.app();
    for q in [
        "7 Rue de l'Eglise, 06190 Sainte-Elise",
        "7 rue de l eglise sainte elise",
    ] {
        let p = erster(&app, q).await;
        assert_eq!(p["housenumber"], "7", "{q}: {p}");
        assert_eq!(p["countrycode"], "FR", "{q}");
    }
}

#[tokio::test]
async fn vierstellige_postleitzahl_auch_bei_orten_von_interesse() {
    let mut w = Welt::staat("AT", "Österreich", 48.2, 16.3);
    w.knoten(48.201, 16.301, &[("place", "city"), ("name", "Wien")]);
    w.strasse(48.20, 16.30, &[("name", "Kärntner Straße")]);
    w.knoten(
        48.2001,
        16.3005,
        &[
            ("addr:street", "Kärntner Straße"),
            ("addr:housenumber", "5"),
            ("addr:postcode", "1010"),
        ],
    );
    w.knoten(
        48.2002,
        16.3006,
        &[
            ("shop", "supermarket"),
            ("name", "Greisslerei Muster"),
            ("addr:postcode", "1010"),
        ],
    );
    let app = w.app();
    let p = erster(&app, "Kärntner Straße 5, 1010 Wien").await;
    assert_eq!(
        (p["housenumber"].as_str(), p["postcode"].as_str()),
        (Some("5"), Some("1010")),
        "{p}"
    );
    let p = erster(&app, "Greisslerei Muster").await;
    assert_eq!(p["postcode"], "1010", "{p}");
    assert_eq!(p["country"], "Österreich");
}

#[tokio::test]
async fn postleitzahl_mit_buchstaben() {
    let mut w = Welt::staat("NL", "Nederland", 52.0, 5.0);
    w.knoten(52.001, 5.001, &[("place", "village"), ("name", "Voorbeeld")]);
    w.strasse(52.0, 5.0, &[("name", "Dorpsstraat")]);
    w.knoten(
        52.0001,
        5.0005,
        &[
            ("addr:street", "Dorpsstraat"),
            ("addr:housenumber", "3"),
            ("addr:postcode", "1234 AB"),
        ],
    );
    let app = w.app();
    let p = erster(&app, "Dorpsstraat 3, 1234 AB Voorbeeld").await;
    assert_eq!(
        (p["housenumber"].as_str(), p["city"].as_str()),
        (Some("3"), Some("Voorbeeld")),
        "{p}"
    );
}

#[tokio::test]
async fn schrift_ohne_leerzeichen() {
    let mut w = Welt::staat("JP", "日本", 35.0, 139.0);
    w.knoten(35.001, 139.001, &[("place", "city"), ("name", "見本市")]);
    w.strasse(35.0, 139.0, &[("name", "桜通り")]);
    let app = w.app();
    for q in ["桜", "桜通り", "桜通り 見本市"] {
        let p = erster(&app, q).await;
        assert_eq!(p["name"], "桜通り", "{q}: {p}");
    }
}

/// Ein Index aus mehreren Auszügen: jeder Treffer trägt seinen Staat, `countrycode` schränkt ein, die Postleitzahlformen aller
/// Länder gelten (auch die eines viel kleineren Auszugs), und Abkürzungen ("St", "ул.") finden den ausgeschriebenen Namen.
#[tokio::test]
async fn mehrere_laender_in_einem_index() {
    let mut us = Welt::staat("US", "United States", 40.0, -75.0);
    us.knoten(40.001, -74.999, &[("place", "city"), ("name", "Springfield")]);
    us.strasse(40.0, -75.0, &[("name", "Main Street")]);
    for i in 0..300 {
        let n = (i + 1).to_string();
        us.knoten(
            40.0001,
            -74.9995,
            &[
                ("addr:street", "Main Street"),
                ("addr:housenumber", &n),
                ("addr:postcode", "19103"),
            ],
        );
    }
    let mut ru = Welt::staat("BY", "Беларусь", 53.9, 27.5);
    ru.knoten(53.901, 27.501, &[("place", "city"), ("name", "Минск")]);
    ru.strasse(53.9, 27.5, &[("name", "улица Ленина")]);
    ru.knoten(
        53.9001,
        27.5005,
        &[
            ("addr:street", "улица Ленина"),
            ("addr:housenumber", "7"),
            ("addr:postcode", "220030"),
        ],
    );

    let dir = tempfile::tempdir().unwrap();
    let pbfs: Vec<_> = [&us, &ru]
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let p = dir.path().join(format!("{i}.osm.pbf"));
            std::fs::write(&p, w.b.schreibe()).unwrap();
            (p, None)
        })
        .collect();
    geo_bau::bauen_mehrere(&pbfs, &dir.path().join("index"), "test").unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let state = geo_api::AppState::neu(index, geo_auth::Auth::aus(), Some(dir.path().join("index")), vec![]);
    let app = Testapp {
        router: geo_api::app(state),
        _dir: dir,
    };

    let p = erster(&app, "Main St 7, 19103 Springfield").await;
    assert_eq!(
        (p["housenumber"].as_str(), p["countrycode"].as_str()),
        (Some("7"), Some("US")),
        "{p}"
    );
    let p = erster(&app, "ул. Ленина 7, 220030 Минск").await;
    assert_eq!(
        (p["housenumber"].as_str(), p["countrycode"].as_str()),
        (Some("7"), Some("BY")),
        "{p}"
    );
    assert_eq!(p["country"], "Беларусь");

    let frage = |q: &'static str| {
        let app = &app;
        async move { anfrage(app, "GET", q, None, None).await.2 }
    };
    let v = frage("/autocomplete?query=Main%20Street&types=street").await;
    assert_eq!(v[0]["country_code"], "US", "{v}");
    assert!(frage("/autocomplete?query=Main%20Street&types=street&countrycode=by")
        .await
        .as_array()
        .unwrap()
        .is_empty());
    let v = frage("/autocomplete?query=%D0%9B%D0%B5%D0%BD%D0%B8%D0%BD%D0%B0&countrycode=BY").await;
    assert_eq!(v[0]["country_code"], "BY", "{v}");
    let v = frage("/validate?street_name=Main%20Street&house_number=7&city=Springfield").await;
    assert_eq!(v["country_code"], "US", "{v}");
}

/// Ein Auszug über mehrere Staaten (Kontinent, Planet): jeder Treffer behält seinen Staat.
#[tokio::test]
async fn ein_auszug_mit_zwei_staaten() {
    let mut w = Welt::staat("AA", "Aland", 10.0, 10.0);
    let ecken = [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)];
    for (i, (dy, dx)) in ecken.iter().enumerate() {
        w.b.knoten(11 + i as i64, 20.0 + dy, 20.0 + dx, &[]);
    }
    w.b.weg(2, &[11, 12, 13, 14, 11], &[]);
    w.b.relation(
        2,
        &[(2, false)],
        &[
            ("boundary", "administrative"),
            ("admin_level", "2"),
            ("name", "Beland"),
            ("ISO3166-1", "BB"),
        ],
    );
    for (lat, lon, ort, strasse) in [(10.0, 10.0, "Adorf", "Alphaweg"), (20.0, 20.0, "Bedorf", "Betaweg")] {
        w.knoten(lat + 0.001, lon, &[("place", "town"), ("name", ort)]);
        w.strasse(lat, lon, &[("name", strasse)]);
    }
    let app = w.app();
    for (q, code) in [("Alphaweg", "AA"), ("Betaweg", "BB")] {
        let p = erster(&app, q).await;
        assert_eq!(p["countrycode"], code, "{p}");
    }
}

/// Städte findet man auch unter ihrem Namen in anderer Schrift; gemischte Namen ("中文 Português") unter jedem Teil.
#[tokio::test]
async fn andere_schreibweisen_von_orten_und_gemischte_strassennamen() {
    let mut w = Welt::staat("MO", "澳門", 22.2, 113.5);
    w.knoten(
        22.201,
        113.501,
        &[
            ("place", "city"),
            ("name", "Скопје"),
            ("name:en", "Skopje"),
            ("name:de", "Skopje"),
            ("name:fr", "Scopie"),
        ],
    );
    w.strasse(
        22.2,
        113.5,
        &[("name", "亞美打利庇盧大馬路 Avenida de Almeida Ribeiro")],
    );
    let app = w.app();
    let p = erster(&app, "Skopje").await;
    assert_eq!(p["name"], "Skopje", "{p}");
    assert_eq!(erster(&app, "Скопје").await["name"], "Скопје");
    assert_eq!(erster(&app, "Scopie").await["name"], "Scopie");
    for q in ["Avenida de Almeida", "Av de Almeida Ribeiro", "亞美打利庇盧大馬路"] {
        let p = erster(&app, q).await;
        assert_eq!(p["name"], "亞美打利庇盧大馬路 Avenida de Almeida Ribeiro", "{q}: {p}");
    }
    let (_, _, v) = anfrage(&app, "GET", "/autocomplete?query=Sko&types=poi", None, None).await;
    assert_eq!(v.as_array().unwrap().len(), 1, "ein Ort, eine Zeile: {v}");
}

/// „Rathaus Neumünster“ meint das Rathaus in Neumünster, nicht eine Straße „Rathaus“ anderswo.
#[tokio::test]
async fn genannter_ort_schlaegt_gleichnamige_strasse_anderswo() {
    let mut w = Welt::staat("DE", "Deutschland", 50.0, 9.0);
    w.knoten(54.07, 9.98, &[("place", "city"), ("name", "Neumünster")]);
    w.knoten(48.68, 8.90, &[("place", "town"), ("name", "Aidlingen")]);
    w.strasse(48.68, 8.90, &[("name", "Rathaus"), ("addr:city", "Aidlingen")]);
    w.strasse(54.07, 9.988, &[("name", "Großflecken"), ("addr:city", "Neumünster")]);
    w.knoten(
        54.0701,
        9.9885,
        &[
            ("amenity", "townhall"),
            ("name", "Altes Rathaus"),
            ("addr:city", "Neumünster"),
        ],
    );
    let app = w.app();
    let p = erster(&app, "Rathaus Neumünster").await;
    assert_eq!(p["name"], "Altes Rathaus", "{p}");
    // ohne Treffer im genannten Ort bleibt die Straße anderswo auffindbar
    let p = erster(&app, "Rathaus Aidlingen").await;
    assert_eq!(p["name"], "Rathaus", "{p}");
}

/// Auf einer Straße ohne Hausnummern darf die Antwort nicht die Anschrift einer Nachbarstraße sein.
#[tokio::test]
async fn reverse_auf_einer_strasse_ohne_hausnummern_nennt_diese_strasse() {
    let mut w = Welt::staat("DE", "Deutschland", 50.0, 9.0);
    w.knoten(54.0705, 9.981, &[("place", "town"), ("name", "Neumünster")]);
    w.strasse(54.0700, 9.9800, &[("name", "Feldweg"), ("addr:city", "Neumünster")]);
    w.strasse(54.0710, 9.9800, &[("name", "Hauptstraße"), ("addr:city", "Neumünster")]);
    // Haus an der Hauptstraße, rund 90 m nördlich des Feldwegs
    w.knoten(
        54.07082,
        9.9805,
        &[
            ("addr:street", "Hauptstraße"),
            ("addr:housenumber", "7"),
            ("addr:city", "Neumünster"),
        ],
    );
    // Haus an der Hauptstraße, weit zurückgesetzt: rund 5 m neben dem Feldweg
    w.knoten(
        54.07005,
        9.9808,
        &[
            ("addr:street", "Hauptstraße"),
            ("addr:housenumber", "9"),
            ("addr:city", "Neumünster"),
        ],
    );
    let app = w.app();
    let alt = |lat: f64, lon: f64| format!("/reverse?latitude={lat}&longitude={lon}");

    // auf dem Feldweg: die Straße, ohne Nummer
    let (_, _, v) = anfrage(&app, "GET", &alt(54.07001, 9.9802), None, None).await;
    assert_eq!(
        (v["street_name"].as_str(), v["house_number"].as_str()),
        (Some("Feldweg"), None),
        "{v}"
    );
    assert_eq!(v["exists"], true, "{v}");
    let (_, _, v) = anfrage(&app, "GET", "/api/reverse?lat=54.07001&lon=9.9802", None, None).await;
    let p = &v["features"][0]["properties"];
    assert_eq!(
        (
            p["type"].as_str(),
            p["name"].as_str(),
            p["street"].as_str(),
            p["housenumber"].as_str()
        ),
        (Some("street"), Some("Feldweg"), None, None),
        "{v}"
    );
    // wer am Haus selbst steht, bekommt das Haus, auch wenn die andere Straße näher als die eigene ist
    let (_, _, v) = anfrage(&app, "GET", &alt(54.07006, 9.98081), None, None).await;
    assert_eq!(
        (v["street_name"].as_str(), v["house_number"].as_str()),
        (Some("Hauptstraße"), Some("9")),
        "{v}"
    );
    // auf der Straße vor dem Haus bleibt es bei der Nummer
    let (_, _, v) = anfrage(&app, "GET", &alt(54.0710, 9.9805), None, None).await;
    assert_eq!(
        (v["street_name"].as_str(), v["house_number"].as_str()),
        (Some("Hauptstraße"), Some("7")),
        "{v}"
    );
}

// Die folgenden Fälle stammen aus den Prüfungen der alten Adresssuche (test_api_cases.py, test_performance_strict.py).

fn namen(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| format!("{}, {}", e["name"].as_str().unwrap(), e["city"].as_str().unwrap()))
        .collect()
}

async fn vorschlaege(app: &Testapp, q: &str, rest: &str) -> Vec<String> {
    let (s, _, v) = anfrage(
        app,
        "GET",
        &format!("/autocomplete?query={}{rest}", kodiert(q)),
        None,
        None,
    )
    .await;
    assert_eq!(s, 200, "{q}");
    namen(&v)
}

/// „Kampstraße Neum“: ein angefangener Ortsname grenzt ein, statt nichts zu finden.
#[tokio::test]
async fn angefangener_ortsname_am_ende() {
    let mut w = Welt::staat("DE", "Deutschland", 50.0, 9.0);
    w.strasse(54.07, 9.98, &[("name", "Kampstraße"), ("addr:city", "Neumünster")]);
    w.strasse(54.32, 10.13, &[("name", "Kampstraße"), ("addr:city", "Kiel")]);
    w.knoten(54.07, 9.98, &[("place", "town"), ("name", "Neumünster")]);
    w.knoten(54.32, 10.13, &[("place", "city"), ("name", "Kiel")]);
    let app = w.app();
    assert_eq!(
        vorschlaege(&app, "Kampstraße Neum", "").await,
        ["Kampstraße, Neumünster"]
    );
    assert_eq!(
        vorschlaege(&app, "kampstraße neumuen", "").await,
        ["Kampstraße, Neumünster"]
    );
}

/// Ein Tippfehler (ein Buchstabe) wird auch gefunden, wenn schon genug schwächere Treffer da sind.
#[tokio::test]
async fn tippfehler_neben_vielen_aehnlichen_namen() {
    let mut w = Welt::staat("DE", "Deutschland", 50.0, 9.0);
    w.knoten(50.1, 8.6, &[("place", "city"), ("name", "Frankfurt")]);
    for (i, name) in ["Petenweg", "Beetenweg", "Grethenweg"].iter().enumerate() {
        w.strasse(50.1 + i as f64 * 0.001, 8.6, &[("name", name)]);
    }
    let app = w.app();
    let v = vorschlaege(&app, "gretenweg", "&limit=2").await;
    assert!(v.contains(&"Grethenweg, Frankfurt".to_string()), "{v:?}");
}

/// Sehr kleine Werte für `max_distance_km` nahm der alte Dienst an.
#[tokio::test]
async fn reverse_mit_winzigem_umkreis() {
    let app = griechenland().app();
    let (s, _, v) = anfrage(
        &app,
        "GET",
        "/reverse?latitude=53.5511&longitude=9.9937&max_distance_km=0.0001",
        None,
        None,
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["exists"], false);
}

/// Der am besten geschriebene Treffer bleibt in der Liste, auch wenn er weit weg liegt und Schlechteres näher ist.
#[tokio::test]
async fn bester_name_faellt_nicht_wegen_der_entfernung_heraus() {
    let mut w = Welt::staat("DE", "Deutschland", 50.0, 9.0);
    w.knoten(53.59, 10.21, &[("place", "city"), ("name", "Hamburg")]);
    w.knoten(48.0, 11.0, &[("place", "town"), ("name", "Fernstadt")]);
    for (i, name) in ["Geibelstraße", "Goebelstraße", "Waibelstraße"].iter().enumerate() {
        w.strasse(53.59 + i as f64 * 0.001, 10.21, &[("name", name)]);
    }
    w.strasse(48.0, 11.0, &[("name", "Gabelstraße")]);
    let app = w.app();
    let v = vorschlaege(&app, "galbelstraße", "&limit=3&latitude=53.59&longitude=10.21").await;
    assert_eq!(v.len(), 3, "{v:?}");
    assert!(v.contains(&"Gabelstraße, Fernstadt".to_string()), "{v:?}");
}

/// Teststraße mit Hausnummern.
fn mit_nummern(strasse: &str, nummern: &[&str]) -> Testapp {
    let mut w = Welt::staat("DE", "Deutschland", 50.0, 9.0);
    w.knoten(54.0, 10.0, &[("place", "town"), ("name", "Teststadt")]);
    w.strasse(54.0, 10.0, &[("name", strasse)]);
    for (i, n) in nummern.iter().enumerate() {
        w.knoten(
            54.0,
            10.0 + i as f64 * 0.0001,
            &[
                ("addr:street", strasse),
                ("addr:housenumber", n),
                ("addr:postcode", "00000"),
            ],
        );
    }
    w.app()
}

async fn nummer(app: &Testapp, strasse: &str, hn: &str) -> String {
    let pfad = format!(
        "/validate?street_name={}&house_number={}&city=Teststadt",
        kodiert(strasse),
        kodiert(hn)
    );
    let (s, _, v) = anfrage(app, "GET", &pfad, None, None).await;
    assert_eq!(s, 200, "{hn}");
    v["house_number"].as_str().unwrap_or("").to_string()
}

/// test_validate_schreibweise.py: Groß-/Kleinschreibung und Leerzeichen in Hausnummern sind egal.
#[tokio::test]
async fn hausnummer_schreibweise_ist_egal() {
    let app = mit_nummern("Achtern Knick", &["10", "11", "11a", "12", "12A", "13 b"]);
    for (ein, erwartet) in [
        ("11a", "11a"),
        ("11A", "11a"),
        ("11 a", "11a"),
        (" 11 A ", "11a"),
        ("12A", "12A"),
        ("12a", "12A"),
        ("12 a", "12A"),
        ("13b", "13 b"),
        ("13B", "13 b"),
        ("13 b", "13 b"),
        ("11", "11"),
        ("12", "12"),
    ] {
        assert_eq!(nummer(&app, "Achtern Knick", ein).await, erwartet, "{ein}");
    }
}

/// scripts/image-smoke.py und test_photon_compat.py: die Form, die `/photon/...` bei der alten Adresssuche hatte.
#[tokio::test]
async fn photon_pfade_wie_bei_der_alten_adresssuche() {
    let app = mit_nummern("Stagingallee", &["1"]);
    let (_, _, v) = anfrage(&app, "GET", "/autocomplete?query=Stagingallee&limit=5", None, None).await;
    assert_eq!(v[0]["name"], "Stagingallee", "{v}");
    for pfad in ["/photon/api/?q=Stagingallee&limit=5", "/photon/reverse?lat=54&lon=10"] {
        let (_, _, v) = anfrage(&app, "GET", pfad, None, None).await;
        let p = &v["features"][0]["properties"];
        for (feld, wert) in [
            ("name", "Stagingallee"),
            ("street", "Stagingallee"),
            ("city", "Teststadt"),
            ("postcode", "00000"),
        ] {
            assert_eq!(p[feld], wert, "{pfad} {feld}: {v}");
        }
        assert!(
            v["features"][0]["geometry"]["coordinates"][0].as_f64().unwrap() > 9.9,
            "Länge zuerst: {v}"
        );
    }
}

/// test_nominatim_compat.py: eine Anschrift, die es nicht gibt, ergibt eine leere Liste; eine Straße nennt ihren Namen.
#[tokio::test]
async fn nominatim_wie_bei_der_alten_adresssuche() {
    let app = mit_nummern("Stagingallee", &["1"]);
    let hole = |q: &'static str| {
        let app = &app;
        async move {
            let (s, _, v) = anfrage(
                app,
                "GET",
                &format!("/nominatim/search?q={}&format=json", kodiert(q)),
                None,
                None,
            )
            .await;
            assert_eq!(s, 200, "{q}");
            v
        }
    };
    let v = hole("Stagingallee 1, 00000 Teststadt").await;
    assert_eq!(
        (v[0]["lat"].as_str(), v[0]["lon"].as_str()),
        (Some("54.0000000"), Some("10.0000000")),
        "{v}"
    );
    assert_eq!(hole("Unbekanntweg 5, Teststadt").await, serde_json::json!([]));
    let v = hole("Stagingallee, Teststadt").await;
    assert!(
        v[0]["display_name"].as_str().unwrap().starts_with("Stagingallee"),
        "{v}"
    );
}

/// test_utils_house_number.py (`find_nearest_house_number`), über die Schnittstelle: eine fehlende Nummer findet die nächste.
#[tokio::test]
async fn fehlende_hausnummer_findet_die_naechste() {
    for (vorhanden, gesucht, erlaubt) in [
        (&["20", "21", "22"][..], "21", &["21"][..]),
        (&["21a", "21b"], "21c", &["21a", "21b"]),
        (&["10", "10a"], "10b", &["10", "10a"]),
        (&["22", "130"], "21", &["22"]),
        (&["48", "52"], "50", &["48", "52"]),
        (&["110", "16", "18"], "17", &["16", "18"]),
        (&["10", "11", "11a", "12"], "11A", &["11a"]),
        (&["12 a", "13"], "12a", &["12 a"]),
    ] {
        let app = mit_nummern("Prüfweg", vorhanden);
        let pfad = format!(
            "/validate?street_name={}&house_number={}&city=Teststadt",
            kodiert("Prüfweg"),
            kodiert(gesucht)
        );
        let (_, _, v) = anfrage(&app, "GET", &pfad, None, None).await;
        // unbekannte Nummern werden seit dem 24.12. so zurückgegeben wie eingegeben, mit der Lage der nächsten
        if v["approximate"] == true {
            assert_eq!(v["house_number"], gesucht, "{vorhanden:?}: {v}");
            let lon = v["longitude"].as_f64().unwrap();
            let naechste: Vec<f64> = erlaubt
                .iter()
                .map(|n| 10.0 + vorhanden.iter().position(|x| x == n).unwrap() as f64 * 0.0001)
                .collect();
            assert!(
                naechste.iter().any(|l| (l - lon).abs() < 1e-6),
                "{vorhanden:?} {gesucht}: {v}"
            );
        } else {
            assert!(
                erlaubt.contains(&v["house_number"].as_str().unwrap()),
                "{vorhanden:?} {gesucht}: {v}"
            );
        }
    }
}

/// Autobahnen und Landstraßen haben oft nur eine Nummer (`ref`), keinen Namen: die Antwort ist diese Straße, nie die Anschrift nebenan.
#[tokio::test]
async fn reverse_auf_autobahn_und_landstrasse_nennt_die_strassennummer() {
    let mut w = Welt::staat("DE", "Deutschland", 50.0, 9.0);
    w.knoten(54.0705, 9.981, &[("place", "town"), ("name", "Neumünster")]);
    w.strasse(
        54.0700,
        9.9800,
        &[("highway", "motorway"), ("ref", "A 7"), ("addr:city", "Neumünster")],
    );
    w.strasse(
        54.0720,
        9.9800,
        &[
            ("highway", "secondary"),
            ("ref", "L 328;L 1"),
            ("addr:city", "Neumünster"),
        ],
    );
    w.strasse(
        54.0740,
        9.9800,
        &[
            ("highway", "primary"),
            ("ref", "B 4"),
            ("name", "Kieler Straße"),
            ("addr:city", "Neumünster"),
        ],
    );
    // Häuser an anderen Straßen: 90 m neben der Autobahn, 70 m neben der Landstraße
    for (lat, strasse) in [(54.0708, "Waldweg"), (54.07265, "Gartenweg")] {
        w.knoten(
            lat,
            9.9805,
            &[
                ("addr:street", strasse),
                ("addr:housenumber", "2"),
                ("addr:city", "Neumünster"),
            ],
        );
    }
    let app = w.app();
    // auf der Straße und 40 m daneben
    for (lat, soll) in [
        (54.07001, "A 7"),
        (54.07036, "A 7"),
        (54.07201, "L 328"),
        (54.07401, "Kieler Straße"),
    ] {
        let (_, _, v) = anfrage(
            &app,
            "GET",
            &format!("/reverse?latitude={lat}&longitude=9.9805"),
            None,
            None,
        )
        .await;
        assert_eq!(
            (
                v["street_name"].as_str(),
                v["house_number"].as_str(),
                v["city"].as_str()
            ),
            (Some(soll), None, Some("Neumünster")),
            "{lat} {v}"
        );
    }
}

/// Wer „Frankfurt“ schreibt, meint auch „Frankfurt am Main“: die genau geschriebene Straße dort geht vor einer ähnlich klingenden
/// in einer Stadt, die nur „Frankfurt“ heißt.
#[tokio::test]
async fn ortsname_ohne_zusatz_findet_die_strasse_in_der_stadt_mit_zusatz() {
    let mut w = Welt::staat("DE", "Deutschland", 52.0, 10.0);
    for (lat, ort, strasse) in [(51.7, "Frankfurt am Main", "Zeil"), (52.3, "Frankfurt", "Zeisigweg")] {
        w.knoten(lat, 10.0, &[("place", "city"), ("name", ort)]);
        w.strasse(lat, 10.001, &[("name", strasse), ("addr:city", ort)]);
        w.knoten(
            lat + 0.0001,
            10.0012,
            &[
                ("addr:street", strasse),
                ("addr:housenumber", "100"),
                ("addr:city", ort),
            ],
        );
    }
    let app = w.app();
    for q in ["Zeil 100 Frankfurt", "Zeil Frankfurt"] {
        let p = erster(&app, q).await;
        assert_eq!(p["city"], "Frankfurt am Main", "{q}: {p}");
    }
}

/// Ein Flughafen heißt in OSM oft anders, als man ihn nennt („Hamburg Airport“): „Flughafen Hamburg“ meint ihn trotzdem.
#[tokio::test]
async fn flughafen_mit_ort_meint_den_flughafen() {
    let mut w = Welt::staat("DE", "Deutschland", 52.0, 10.0);
    w.knoten(52.0, 10.0, &[("place", "city"), ("name", "Hamburg")]);
    w.strasse(52.01, 10.0, &[("name", "Flughafenblick"), ("addr:city", "Hamburg")]);
    w.knoten(
        52.02,
        10.0,
        &[
            ("office", "company"),
            ("name", "Flughafen Hamburg GmbH"),
            ("addr:city", "Hamburg"),
        ],
    );
    w.knoten(
        52.03,
        10.0,
        &[
            ("aeroway", "aerodrome"),
            ("name", "Hamburg Airport Helmut Schmidt"),
            ("addr:city", "Hamburg"),
        ],
    );
    let app = w.app();
    for q in ["Flughafen Hamburg", "Hamburg Flughafen"] {
        let p = erster(&app, q).await;
        assert_eq!(p["name"], "Hamburg Airport Helmut Schmidt", "{q}: {p}");
    }
}

/// Der genannte Ort zählt auch dann, wenn rund um den Standort schon mehr Kandidaten liegen, als bewertet werden.
#[tokio::test]
async fn genannter_ort_weit_weg_trotz_standort_und_vieler_naher_kandidaten() {
    let mut w = Welt::staat("DE", "Deutschland", 52.0, 10.0);
    w.knoten(51.6, 10.0, &[("place", "city"), ("name", "Hamburg")]);
    w.strasse(51.61, 10.0, &[("name", "Am Bahnhof"), ("addr:city", "Hamburg")]);
    w.knoten(
        51.6,
        10.001,
        &[("amenity", "taxi"), ("name", "Hauptbahnhof"), ("addr:city", "Hamburg")],
    );
    for i in 0..1600 {
        w.knoten(
            52.4 + f64::from(i) * 0.00001,
            10.0,
            &[
                ("shop", "kiosk"),
                ("name", &format!("Hauptbahnhof Kiosk {i}")),
                ("addr:city", "Neustadt"),
            ],
        );
    }
    // und der Ortsname kommt noch öfter vor: er taugt nicht als Quelle der Kandidaten
    for i in 0..1700 {
        w.knoten(
            52.3 + f64::from(i) * 0.00001,
            10.0,
            &[
                ("shop", "kiosk"),
                ("name", &format!("Hamburg Imbiss {i}")),
                ("addr:city", "Neustadt"),
            ],
        );
    }
    let app = w.app();
    let (_, _, v) = anfrage(
        &app,
        "GET",
        "/api/?q=Hauptbahnhof%20Hamburg&lat=52.4&lon=10.0",
        None,
        None,
    )
    .await;
    let p = &v["features"][0]["properties"];
    assert_eq!(
        (p["name"].as_str(), p["city"].as_str()),
        (Some("Hauptbahnhof"), Some("Hamburg")),
        "{v}"
    );
}
