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
        let mut tags = vec![("highway", "residential")];
        tags.extend_from_slice(t);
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
