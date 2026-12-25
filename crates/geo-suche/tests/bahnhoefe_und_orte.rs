//! Bahnhöfe und Haltestellen ganz Deutschlands in den Schreibweisen der Zielsuche (voller Name, "Hbf", "Bf", "ZOB", Ort vorn oder
//! hinten) sowie die Anschrift von Orten von Interesse ohne eigene `addr:*`-Angaben. Synthetische Daten in den Namensformen der zHV.

use geo_core::ZielArt;
use geo_suche::{suche, Fund, Gegenstand, SuchAnfrage};
use geo_testkit::PbfBauer;

const KIEL: (f64, f64) = (54.323, 10.135);

/// (DHID-Ende, Name, Ort, Breite, Länge)
const HALTE: [(&str, &str, &str, f64, f64); 29] = [
    (
        "12053:1",
        "Frankfurt (Oder), Bahnhof",
        "Frankfurt (Oder)",
        52.3362,
        14.5468,
    ),
    ("02000:8002553", "Hamburg, Hamburg-Altona", "Hamburg", 53.5532, 9.9354),
    (
        "02000:80057",
        "Hamburg, Kreuzfahrtterminal Altona",
        "Hamburg",
        53.5442,
        9.9364,
    ),
    (
        "08111:6110",
        "Hauptbahnhof (Pariser Platz)",
        "Stuttgart",
        48.7884,
        9.1825,
    ),
    (
        "08111:6112",
        "Hauptbahnhof (A.-Klett-Platz)",
        "Stuttgart",
        48.7831,
        9.1811,
    ),
    ("01002:49076", "Kiel Hauptbahnhof", "Kiel", 54.3155, 10.1307),
    ("01002:49079", "Kiel Hbf", "Kiel", 54.3142, 10.1314),
    ("01002:1", "Kiel Bahnhof (Fähre)", "Kiel", 54.3150, 10.1330),
    ("01002:2", "Kiel ZOB", "Kiel", 54.3169, 10.1335),
    ("11000:900003201", "S+U Berlin Hauptbahnhof", "Berlin", 52.5256, 13.3690),
    (
        "11000:900003200",
        "S+U Berlin Hauptbahnhof [Gleis 1-8]",
        "Berlin",
        52.5250,
        13.3693,
    ),
    (
        "11000:900003205",
        "Berlin, S+U Hauptbahnhof/Washingtonplatz",
        "Berlin",
        52.5233,
        13.3704,
    ),
    ("09162:100", "München Hbf", "München", 48.1402, 11.5583),
    ("09162:6", "Hauptbahnhof (U, Tram)", "München", 48.1400, 11.5610),
    ("01003:57819", "Lübeck Hbf", "Lübeck", 53.8672, 10.6688),
    ("01003:104755", "Lübeck Hbf/Beim Retteich", "Lübeck", 53.8661, 10.6692),
    (
        "06412:10",
        "Frankfurt (Main) Hauptbahnhof",
        "Frankfurt am Main",
        50.1071,
        8.6638,
    ),
    (
        "06412:8",
        "Frankfurt (Main) Hauptbahnhof/Münchener Straße",
        "Frankfurt am Main",
        50.1069,
        8.6662,
    ),
    ("01058:76697", "Rendsburg", "Rendsburg", 54.3020, 9.6713),
    ("01058:76704", "Rendsburg ZOB", "Rendsburg", 54.3033, 9.6688),
    (
        "01058:30641",
        "Rendsburg Herrenstraße/Bahnhof",
        "Rendsburg",
        54.3025,
        9.6693,
    ),
    ("01058:1", "Bokel(b Rendsburg) Alter Bahnhof", "Bokel", 54.2500, 9.7500),
    ("01004:66023", "Neumünster", "Neumünster", 54.0756, 9.9797),
    ("09772:5518", "Neumünster", "Altenmünster", 48.4420, 10.5600),
    ("01054:44772", "Husum(Nordsee) ZOB", "Husum", 54.4743, 9.0568),
    ("01054:10198", "Husum(Nordsee) Nissenhaus ZOB", "Husum", 54.4748, 9.0553),
    ("01054:2", "Husum(Nordsee)", "Husum", 54.4757, 9.0540),
    ("08111:6115", "Hauptbahnhof", "Stuttgart", 48.7847, 9.1832),
    ("02000:10905", "Hamburg, Hauptbahnhof Nord", "Hamburg", 53.5541, 10.0059),
];

fn zhv() -> String {
    let mut s =
        String::from("\"SeqNo\";\"Type\";\"DHID\";\"Name\";\"Latitude\";\"Longitude\";\"Municipality\";\"SEV\"\n");
    for (id, name, ort, lat, lon) in HALTE {
        let (lat, lon) = (lat.to_string().replace('.', ","), lon.to_string().replace('.', ","));
        s.push_str(&format!(
            "\"1\";\"S\";\"de:{id}\";\"{name}\";\"{lat}\";\"{lon}\";\"{ort}\";\"-\"\n"
        ));
    }
    s
}

fn pbf() -> Vec<u8> {
    let mut b = PbfBauer::default();
    let ecken = [(54.25, 10.05), (54.25, 10.25), (54.40, 10.25), (54.40, 10.05)];
    for (i, (la, lo)) in ecken.iter().enumerate() {
        b.knoten(10 + i as i64, *la, *lo, &[]);
    }
    b.weg(1, &[10, 11, 12, 13, 10], &[]);
    b.relation(
        2,
        &[(1, false)],
        &[("boundary", "administrative"), ("admin_level", "8"), ("name", "Kiel")],
    );
    for (i, (art, name, lat, lon)) in [
        ("city", "Kiel", 54.3227, 10.1356),
        ("city", "Berlin", 52.5170, 13.3889),
        ("city", "München", 48.1371, 11.5754),
        ("city", "Lübeck", 53.8664, 10.6847),
        ("city", "Frankfurt am Main", 50.1106, 8.6821),
        ("town", "Rendsburg", 54.3053, 9.6639),
        ("city", "Neumünster", 54.0735, 9.9840),
        ("town", "Husum", 54.4769, 9.0511),
        ("city", "Stuttgart", 48.7784, 9.1800),
        ("city", "Hamburg", 53.5503, 10.0007),
    ]
    .iter()
    .enumerate()
    {
        b.knoten(100 + i as i64, *lat, *lon, &[("place", art), ("name", name)]);
    }
    // Straßen in Kiel, die näher liegen als die gesuchten Bahnhöfe und ähnlich heißen
    for (i, name) in [
        "Münchenhof",
        "Berliner Platz",
        "Frankfurter Straße",
        "Alte Lübecker Chaussee",
        "Rendsburger Landstraße",
        "Hauptbahnhof",
        "Holstenstraße",
        "Herzog-Friedrich-Straße",
        "Nebenweg",
    ]
    .iter()
    .enumerate()
    {
        let (k, lat) = (200 + 2 * i as i64, 54.330 + 0.004 * i as f64);
        b.knoten(k, lat, 10.1400, &[]);
        b.knoten(k + 1, lat, 10.1440, &[]);
        b.weg(
            300 + i as i64,
            &[k, k + 1],
            &[("highway", "residential"), ("name", name)],
        );
    }
    let holsten = 54.330 + 0.004 * 6.0;
    let herzog = 54.330 + 0.004 * 7.0;
    let nebenweg = 54.330 + 0.004 * 8.0;
    b.knoten(
        400,
        holsten + 0.0001,
        10.1410,
        &[("addr:street", "Holstenstraße"), ("addr:housenumber", "10")],
    );
    b.knoten(
        401,
        herzog + 0.0001,
        10.1420,
        &[("addr:street", "Herzog-Friedrich-Straße"), ("addr:housenumber", "21")],
    );
    // Orte von Interesse ohne eigene Anschrift: am Haus, nur an der Straße, fern von allem
    b.knoten(
        500,
        herzog + 0.0003,
        10.1421,
        &[("shop", "mall"), ("name", "Sophienhof")],
    );
    b.knoten(
        501,
        nebenweg + 0.0001,
        10.1420,
        &[("shop", "bakery"), ("name", "Backstube Nord")],
    );
    b.knoten(
        502,
        54.3900,
        10.2400,
        &[("shop", "bakery"), ("name", "Einsame Bäckerei")],
    );
    // eigene Anschrift bleibt, auch wenn eine andere Nummer näher liegt
    b.knoten(
        503,
        holsten + 0.0001,
        10.1411,
        &[
            ("shop", "kiosk"),
            ("name", "Kiosk Eigen"),
            ("addr:street", "Holstenstraße"),
            ("addr:housenumber", "99"),
        ],
    );
    // Neumünster und Eckernförde: Ketten an benannten Straßen, teils nur über die Lage
    for (basis, name, lat0, lon0, lat1, lon1) in [
        (20, "Neumünster", 54.03, 9.93, 54.12, 10.05),
        (30, "Eckernförde", 54.43, 9.80, 54.49, 9.88),
    ] {
        for (i, (la, lo)) in [(lat0, lon0), (lat0, lon1), (lat1, lon1), (lat1, lon0)]
            .iter()
            .enumerate()
        {
            b.knoten(basis + i as i64, *la, *lo, &[]);
        }
        b.weg(basis, &[basis, basis + 1, basis + 2, basis + 3, basis], &[]);
        b.relation(
            basis + 1,
            &[(basis, false)],
            &[("boundary", "administrative"), ("admin_level", "8"), ("name", name)],
        );
    }
    for (i, (name, lat, lon)) in [
        ("Rendsburger Straße", 54.0815, 9.9800),
        ("Großflecken", 54.0725, 9.9830),
        ("Rendsburger Straße", 54.4550, 9.8350),
    ]
    .iter()
    .enumerate()
    {
        let (k, weg) = (600 + 2 * i as i64, 700 + i as i64);
        b.knoten(k, *lat, *lon, &[]);
        b.knoten(k + 1, *lat, *lon + 0.003, &[]);
        b.weg(weg, &[k, k + 1], &[("highway", "residential"), ("name", name)]);
    }
    b.knoten(
        620,
        54.0816,
        9.9810,
        &[("addr:street", "Rendsburger Straße"), ("addr:housenumber", "38")],
    );
    b.knoten(
        621,
        54.0726,
        9.9840,
        &[("addr:street", "Großflecken"), ("addr:housenumber", "4")],
    );
    let penny = [("shop", "supermarket"), ("name", "Penny"), ("brand", "Penny")];
    b.knoten(630, 54.0817, 9.9811, &penny);
    b.knoten(631, 54.0600, 9.9600, &penny);
    b.knoten(
        632,
        54.4551,
        9.8360,
        &[
            penny[0],
            penny[1],
            penny[2],
            ("addr:street", "Rendsburger Straße"),
            ("addr:housenumber", "109"),
        ],
    );
    b.knoten(
        633,
        54.0727,
        9.9841,
        &[("amenity", "pharmacy"), ("name", "Löwen Apotheke")],
    );
    // Kette mit zusammengesetztem Namen an einer Straße mit Bindestrichen, nur über die Lage
    b.knoten(
        634,
        herzog + 0.0002,
        10.1422,
        &[
            ("shop", "supermarket"),
            ("name", "Netto Marken-Discount"),
            ("brand", "Netto Marken-Discount"),
        ],
    );
    b.knoten(635, 54.0818, 9.9812, &[("shop", "supermarket"), ("name", "Aldi")]);
    // Ein Wort der Straße beginnt auch einen fernen Ortsnamen ("Friedrich" in "Friedrichstadt"), und um diesen Ort gibt es
    // mehr Filialen derselben Kette, als je Anfrage geprüft werden: gesucht wird trotzdem an der Straße
    b.knoten(636, 54.3700, 9.0800, &[("place", "town"), ("name", "Friedrichstadt")]);
    for i in 0..350 {
        let (lat, lon) = (
            54.3700 + f64::from(i % 20) * 0.0005,
            9.0800 + f64::from(i / 20) * 0.0005,
        );
        b.knoten(
            700_000 + i64::from(i),
            lat,
            lon,
            &[("shop", "supermarket"), ("name", "Netto Marken-Discount")],
        );
    }
    b.schreibe()
}

fn index() -> &'static geo_index::Index {
    static I: std::sync::OnceLock<(tempfile::TempDir, geo_index::Index)> = std::sync::OnceLock::new();
    &I.get_or_init(|| {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("t.pbf"), pbf()).unwrap();
        std::fs::write(d.path().join("zhv.csv"), zhv()).unwrap();
        geo_bau::bauen_mit_haltestellen(
            &d.path().join("t.pbf"),
            &[],
            Some(&d.path().join("zhv.csv")),
            &d.path().join("index"),
            "test",
        )
        .unwrap();
        let i = geo_index::Index::open(&d.path().join("index")).unwrap();
        (d, i)
    })
    .1
}

fn frage(q: &str) -> Vec<Fund> {
    suche(
        index(),
        &SuchAnfrage {
            query: q.into(),
            lat: Some(KIEL.0),
            lon: Some(KIEL.1),
            limit: 10,
            ..Default::default()
        },
    )
}

fn kurz(f: &Fund) -> String {
    match &f.gegenstand {
        Gegenstand::Strasse(s) => format!("strasse {} ({:.2})", s.strasse.name, f.score),
        Gegenstand::Adresse(v) => format!("adresse {:?} {:?}", v.street_name, v.house_number),
        Gegenstand::Ziel(z) => format!("{:?} {} [{:?}] ({:.2})", z.art, z.name, z.stop_id, f.score),
    }
}

#[test]
fn bahnhoefe_und_busbahnhoefe_stehen_in_jeder_schreibweise_zuerst() {
    let faelle: &[(&str, &str)] = &[
        ("Kiel Hauptbahnhof", "01002:49076"),
        ("Kiel Hbf", "01002:49076"),
        ("Hauptbahnhof Kiel", "01002:49076"),
        ("Hbf Kiel", "01002:49076"),
        ("kiel hbf.", "01002:49076"),
        ("Kiel Bahnhof", "01002:49076"),
        ("Kiel Bf", "01002:49076"),
        ("Hauptbahnhof", "01002:49076"),
        ("Kiel ZOB", "01002:2"),
        ("ZOB Kiel", "01002:2"),
        ("Kiel Busbahnhof", "01002:2"),
        ("Berlin Hbf", "11000:900003201"),
        ("Hauptbahnhof Berlin", "11000:900003201"),
        ("München Hbf", "09162:100"),
        ("München Hauptbahnhof", "09162:100"),
        ("Lübeck Bf", "01003:57819"),
        ("Lübeck Hbf", "01003:57819"),
        ("Bahnhof Lübeck", "01003:57819"),
        ("Frankfurt Hbf", "06412:10"),
        ("Frankfurt Main Hauptbahnhof", "06412:10"),
        ("Rendsburg Bahnhof", "01058:76697"),
        ("Rendsburg Bf", "01058:76697"),
        ("Bahnhof Rendsburg", "01058:76697"),
        ("Rendsburg Hbf", "01058:76697"),
        ("Neumünster Hbf", "01004:66023"),
        ("Neumünster Bahnhof", "01004:66023"),
        ("Rendsburg ZOB", "01058:76704"),
        ("Rendsburg Busbahnhof", "01058:76704"),
        ("Husum ZOB", "01054:44772"),
        ("ZOB Husum", "01054:44772"),
        ("Husum Bahnhof", "01054:2"),
        ("Stuttgart Hbf", "08111:6115"),
        ("Hamburg Altona Bahnhof", "02000:8002553"),
        ("Bahnhof Hamburg Altona", "02000:8002553"),
    ];
    let mut fehler = Vec::new();
    for (q, id) in faelle {
        let r = frage(q);
        let gut = matches!(r.first().map(|f| &f.gegenstand),
            Some(Gegenstand::Ziel(z)) if z.art == ZielArt::Halt && z.stop_id.as_deref() == Some(&format!("de:{id}")));
        if !gut {
            fehler.push(format!("{q}: {:?}", r.iter().take(4).map(kurz).collect::<Vec<_>>()));
        }
    }
    assert!(
        fehler.is_empty(),
        "{} Fälle falsch:\n{}",
        fehler.len(),
        fehler.join("\n")
    );
}

#[test]
fn zwei_eintraege_derselben_station_erscheinen_einmal() {
    for q in ["Kiel Hbf", "Kiel Hauptbahnhof", "Berlin Hbf"] {
        let namen: Vec<String> = frage(q)
            .iter()
            .filter_map(|f| match &f.gegenstand {
                Gegenstand::Ziel(z) if z.art == ZielArt::Halt => Some(geo_core::such_woerter(&z.name).concat()),
                _ => None,
            })
            .collect();
        let mut einmal = namen.clone();
        einmal.sort();
        einmal.dedup();
        assert_eq!(einmal.len(), namen.len(), "{q}: {namen:?}");
    }
}

#[test]
fn anschrift_mit_ort_vorn_oder_hinten_und_abkuerzung() {
    for q in [
        "Holstenstraße 10 Kiel",
        "Kiel Holstenstraße 10",
        "Kiel Holstenstr. 10",
        "Holstenstr 10, Kiel",
    ] {
        let r = frage(q);
        match r.first().map(|f| &f.gegenstand) {
            Some(Gegenstand::Adresse(v)) => assert_eq!(v.house_number.as_deref(), Some("10"), "{q}"),
            _ => panic!("{q}: {:?}", r.iter().take(4).map(kurz).collect::<Vec<_>>()),
        }
    }
}

fn anschrift(q: &str) -> Option<String> {
    match &frage(q).first().expect(q).gegenstand {
        Gegenstand::Ziel(z) => z.adresse.clone(),
        _ => panic!("{q}: kein Ziel"),
    }
}

#[test]
fn ort_ohne_eigene_anschrift_bekommt_die_der_lage() {
    assert_eq!(anschrift("Sophienhof").as_deref(), Some("Herzog-Friedrich-Straße 21"));
    assert_eq!(
        anschrift("Backstube Nord").as_deref(),
        Some("Nebenweg"),
        "nur die Straße, keine geratene Nummer"
    );
    assert_eq!(anschrift("Einsame Bäckerei"), None);
    assert_eq!(
        anschrift("Kiosk Eigen").as_deref(),
        Some("Holstenstraße 99"),
        "eigene Angabe geht vor"
    );
}

#[test]
fn kette_mit_strasse_findet_die_filiale_auch_wenn_die_strasse_nur_aus_der_lage_folgt() {
    let neumuenster = (54.0735, 9.9840);
    let mut fehler = Vec::new();
    for (q, lage, soll) in [
        ("Penny Rendsburger Straße", Some(neumuenster), "Rendsburger Straße 38"),
        ("Rendsburger Straße Penny", Some(neumuenster), "Rendsburger Straße 38"),
        ("Penny Rendsburger Str.", Some(neumuenster), "Rendsburger Straße 38"),
        (
            "Penny Rendsburger Straße Neumünster",
            Some(KIEL),
            "Rendsburger Straße 38",
        ),
        ("Penny Rendsburger Straße Neumünster", None, "Rendsburger Straße 38"),
        (
            "Penny Rendsburger Straße Eckernförde",
            Some(neumuenster),
            "Rendsburger Straße 109",
        ),
        ("Löwen Apotheke Großflecken", Some(neumuenster), "Großflecken 4"),
        ("Apotheke Großflecken", Some(neumuenster), "Großflecken 4"),
        (
            "Netto Herzog-Friedrich-Straße",
            Some(KIEL),
            "Herzog-Friedrich-Straße 21",
        ),
        (
            "Netto Herzog Friedrich Straße",
            Some(KIEL),
            "Herzog-Friedrich-Straße 21",
        ),
        (
            "Netto Marken-Discount Herzog-Friedrich-Straße",
            Some(KIEL),
            "Herzog-Friedrich-Straße 21",
        ),
        ("Aldi Rendsburger Straße", Some(neumuenster), "Rendsburger Straße 38"),
    ] {
        let r = suche(
            index(),
            &SuchAnfrage {
                query: q.into(),
                lat: lage.map(|l: (f64, f64)| l.0),
                lon: lage.map(|l| l.1),
                limit: 10,
                ..Default::default()
            },
        );
        match r.first().map(|f| &f.gegenstand) {
            Some(Gegenstand::Ziel(z)) if z.adresse.as_deref() == Some(soll) => {}
            _ => fehler.push(format!("{q}: {:?}", r.iter().take(3).map(kurz).collect::<Vec<_>>())),
        }
    }
    assert!(fehler.is_empty(), "{}", fehler.join("\n"));
}
