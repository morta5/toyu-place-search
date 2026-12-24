//! Zweite synthetische Stadt für die einheitliche Suche: "Kiel" und "Neumünster" in Schleswig-Holstein (nachempfundene Lagen, keine
//! echten Daten) mit Straßen, Adressen, Orten von Interesse (Knoten, Fläche, Relation) und passender zHV-CSV.
//!
//! Absichtlich enthalten: gleichnamige Straße in beiden Städten (Holstenstraße), mehrere Penny (zwei in Kiel, eine in Neumünster, eine in
//! Flensburg, in Kiel Knoten **und** Gebäudefläche für dieselbe Filiale), Döner-Imbisse mit und ohne Wort "Döner" im Namen, eine
//! Universität mit Adresse am Westring, ein Bahnhof als OSM-`railway=station` (darf kein POI werden), Bahnsteige in der zHV.

use crate::PbfBauer;

fn rechteck(b: &mut PbfBauer, basis: i64, lat0: f64, lon0: f64, lat1: f64, lon1: f64) -> Vec<i64> {
    let ecken = [(lat0, lon0), (lat0, lon1), (lat1, lon1), (lat1, lon0)];
    for (i, (la, lo)) in ecken.iter().enumerate() {
        b.knoten(basis + i as i64, *la, *lo, &[]);
    }
    vec![basis, basis + 1, basis + 2, basis + 3, basis]
}

pub fn kiel_pbf() -> Vec<u8> {
    let mut b = PbfBauer::default();
    let flaechen = [
        (
            1000,
            100,
            "Kiel",
            &[("boundary", "administrative"), ("admin_level", "8")][..],
            (54.25, 10.05, 54.40, 10.25),
        ),
        (
            1100,
            101,
            "Neumünster",
            &[("boundary", "administrative"), ("admin_level", "8")][..],
            (54.03, 9.93, 54.12, 10.03),
        ),
        (
            1200,
            102,
            "Flensburg",
            &[("boundary", "administrative"), ("admin_level", "8")][..],
            (54.75, 9.38, 54.82, 9.50),
        ),
        (
            1300,
            103,
            "Schleswig-Holstein",
            &[("boundary", "administrative"), ("admin_level", "4")][..],
            (53.5, 8.0, 55.0, 11.0),
        ),
    ];
    for (knoten, nr, name, art, (la0, lo0, la1, lo1)) in flaechen {
        let ring = rechteck(&mut b, knoten, la0, lo0, la1, lo1);
        b.weg(nr, &ring, &[]);
        let mut t: Vec<(&str, &str)> = art.to_vec();
        t.push(("name", name));
        b.relation(nr + 1000, &[(nr, false)], &t);
    }
    let strasse = |b: &mut PbfBauer, wid: i64, k0: i64, name: &str, pts: &[(f64, f64)]| {
        let mut refs = Vec::new();
        for (i, (la, lo)) in pts.iter().enumerate() {
            b.knoten(k0 + i as i64, *la, *lo, &[]);
            refs.push(k0 + i as i64);
        }
        b.weg(wid, &refs, &[("highway", "residential"), ("name", name)]);
    };
    strasse(
        &mut b,
        500,
        2000,
        "Holstenstraße",
        &[(54.3230, 10.1380), (54.3236, 10.1400)],
    );
    strasse(
        &mut b,
        501,
        2100,
        "Holstenstraße",
        &[(54.0730, 9.9780), (54.0735, 9.9800)],
    );
    strasse(&mut b, 502, 2200, "Westring", &[(54.3440, 10.1200), (54.3480, 10.1250)]);
    strasse(
        &mut b,
        503,
        2300,
        "Kieler Straße",
        &[(54.0700, 9.9900), (54.0710, 9.9950)],
    );
    let adr = |b: &mut PbfBauer, id: i64, s: &str, n: &str, la: f64, lo: f64| {
        b.knoten(id, la, lo, &[("addr:street", s), ("addr:housenumber", n)]);
    };
    adr(&mut b, 3000, "Holstenstraße", "8", 54.3232, 10.1388);
    adr(&mut b, 3001, "Holstenstraße", "10", 54.3233, 10.1390);
    adr(&mut b, 3002, "Holstenstraße", "12", 54.3234, 10.1393);
    adr(&mut b, 3003, "Holstenstraße", "10", 54.0732, 9.9790);
    adr(&mut b, 3004, "Westring", "431", 54.3470, 10.1230);

    // Orte von Interesse
    let poi = |b: &mut PbfBauer, id: i64, la: f64, lo: f64, t: &[(&str, &str)]| {
        b.knoten(id, la, lo, t);
    };
    let penny = [("shop", "supermarket"), ("name", "Penny"), ("brand", "Penny")];
    poi(
        &mut b,
        4000,
        54.3238,
        10.1395,
        &[
            penny[0],
            penny[1],
            penny[2],
            ("addr:street", "Holstenstraße"),
            ("addr:housenumber", "15"),
        ],
    );
    poi(&mut b, 4001, 54.3050, 10.1250, &penny);
    poi(&mut b, 4002, 54.0725, 9.9795, &penny);
    poi(
        &mut b,
        4003,
        54.7800,
        9.4400,
        &[penny[0], penny[1], penny[2], ("addr:city", "Flensburg")],
    );
    // dieselbe Kieler Filiale noch einmal als Gebäudefläche (OSM-Dublette)
    for (i, (la, lo)) in [
        (54.32378, 10.13948),
        (54.32378, 10.13952),
        (54.32382, 10.13952),
        (54.32382, 10.13948),
    ]
    .iter()
    .enumerate()
    {
        b.knoten(5000 + i as i64, *la, *lo, &[]);
    }
    b.weg(6000, &[5000, 5001, 5002, 5003, 5000], &[penny[0], penny[1], penny[2]]);
    poi(
        &mut b,
        4010,
        54.3300,
        10.1300,
        &[("shop", "supermarket"), ("name", "Aldi Nord"), ("brand", "Aldi Nord")],
    );
    // Döner
    poi(
        &mut b,
        4020,
        54.0740,
        9.9810,
        &[
            ("amenity", "fast_food"),
            ("name", "Mevlana Döner"),
            ("cuisine", "kebab"),
        ],
    );
    poi(
        &mut b,
        4021,
        54.0750,
        9.9830,
        &[
            ("amenity", "fast_food"),
            ("name", "Antalya Imbiss"),
            ("cuisine", "kebab;turkish"),
        ],
    );
    poi(
        &mut b,
        4022,
        54.3225,
        10.1385,
        &[
            ("amenity", "fast_food"),
            ("name", "Dönerladen Holsten"),
            ("cuisine", "kebab"),
        ],
    );
    poi(
        &mut b,
        4023,
        54.0745,
        9.9800,
        &[
            ("amenity", "fast_food"),
            ("name", "Burger Hütte"),
            ("cuisine", "burger"),
        ],
    );
    // Marke mit Apostroph, im Alltag getrennt geschrieben ("Mc Donalds")
    poi(
        &mut b,
        4024,
        54.3240,
        10.1370,
        &[
            ("amenity", "fast_food"),
            ("name", "McDonald's"),
            ("brand", "McDonald's"),
            ("cuisine", "burger"),
        ],
    );
    // Universität am Westring, Apotheke an der Holstenstraße, Einkaufszentrum als Relation
    poi(
        &mut b,
        4030,
        54.3471,
        10.1231,
        &[
            ("amenity", "university"),
            ("name", "Universität Kiel Rechenzentrum"),
            ("addr:street", "Westring"),
            ("addr:housenumber", "431"),
        ],
    );
    poi(
        &mut b,
        4031,
        54.0960,
        9.9500,
        &[
            ("amenity", "university"),
            ("name", "Universität Neumünster Außenstelle"),
        ],
    );
    poi(
        &mut b,
        4032,
        54.3234,
        10.1391,
        &[
            ("amenity", "pharmacy"),
            ("name", "Holstenstraße Apotheke"),
            ("addr:street", "Holstenstraße"),
            ("addr:housenumber", "3"),
        ],
    );
    for (i, (la, lo)) in [
        (54.3135, 10.1325),
        (54.3135, 10.1335),
        (54.3145, 10.1335),
        (54.3145, 10.1325),
    ]
    .iter()
    .enumerate()
    {
        b.knoten(5100 + i as i64, *la, *lo, &[]);
    }
    b.weg(6100, &[5100, 5101, 5102, 5103, 5100], &[]);
    b.relation(
        7000,
        &[(6100, false)],
        &[("type", "multipolygon"), ("shop", "mall"), ("name", "Sophienhof")],
    );
    // kein POI: Bahnhof als OSM-Station, Bank ohne Namen, Parkbank
    poi(
        &mut b,
        4040,
        54.3155,
        10.1307,
        &[("railway", "station"), ("name", "Kiel Hbf")],
    );
    poi(&mut b, 4041, 54.3200, 10.1300, &[("amenity", "bank")]);
    poi(
        &mut b,
        4042,
        54.3201,
        10.1301,
        &[("amenity", "bench"), ("name", "Aussichtsbank")],
    );
    b.schreibe()
}

/// zHV-CSV im Format der DELFI (Kopf, `;`, Dezimalkomma): Haltestellen (`S`), Bahnsteige (`Q`) und ein Zugang (`A`).
pub fn kiel_zhv_csv() -> String {
    let kopf = "\"SeqNo\";\"Type\";\"DHID\";\"Parent\";\"Name\";\"Latitude\";\"Longitude\";\"MunicipalityCode\";\"Municipality\";\"DistrictCode\";\"District\";\"Description\";\"Authority\";\"DelfiName\";\"THID\";\"TariffProvider\";\"LastOperationDate\";\"SEV\"\n";
    let z = |t: &str, dhid: &str, name: &str, la: &str, lo: &str, ort: &str| {
        format!("\"1\";\"{t}\";\"{dhid}\";\"{dhid}\";\"{name}\";\"{la}\";\"{lo}\";\"01002000\";\"{ort}\";\"-\";\"-\";\"\";\"NAH.SH\";\"-\";\"-\";\"-\";\"\";\"nein\"\n")
    };
    let zeilen = [
        z(
            "S",
            "de:01002:49076",
            "Kiel Hauptbahnhof",
            "54,3155",
            "10,130686",
            "Kiel",
        ),
        z(
            "Q",
            "de:01002:49076::A1",
            "Kiel Hauptbahnhof",
            "54,3156",
            "10,1307",
            "-",
        ),
        z(
            "Q",
            "de:01002:49076::B1",
            "Kiel Hauptbahnhof",
            "54,3157",
            "10,1308",
            "-",
        ),
        z("A", "de:01002:49076:1", "Zugang West", "54,3154", "10,1305", "-"),
        z("S", "de:01002:49311", "Kiel ZOB", "54,316909", "10,133538", "Kiel"),
        z("S", "de:01002:50001", "Holstenstraße", "54,3236", "10,1395", "Kiel"),
        z("S", "de:01002:50002", "Westring", "54,3450", "10,1210", "Kiel"),
        z(
            "S",
            "de:01004:20001",
            "Neumünster Hauptbahnhof",
            "54,0745",
            "9,9805",
            "Neumünster",
        ),
        z(
            "S",
            "de:01004:20002",
            "Neumünster Holstenstraße",
            "54,0733",
            "9,9792",
            "Neumünster",
        ),
        z("S", "de:01059:30001", "Flensburg ZOB", "54,7810", "9,4350", "Flensburg"),
        // wie die Gemeinde benannt: in der zHV die Hauptstation des Ortes (heißt dort nicht "Hbf")
        z("S", "de:01059:30000", "Flensburg", "54,7745", "9,4370", "Flensburg"),
    ];
    format!("{kopf}{}", zeilen.concat())
}
