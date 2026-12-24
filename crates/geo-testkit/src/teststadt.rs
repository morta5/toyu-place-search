//! Die synthetische "Teststadt": zwei Gemeinden, zwei Postleitzahlen, ein Land, einige Straßen, OSM-Adressen und eine
//! passende amtliche Standard-CSV (mit gewollten Abweichungen).
//!
//! Lage (ungefähr Kiel): Teststadt lat 54,30..54,34, lon 10,10..10,16; Nachbarort lat 54,34..54,38.
//! PLZ 24100 = westliche Hälfte, 24101 = östliche Hälfte von Teststadt.

use crate::PbfBauer;

fn rechteck(b: &mut PbfBauer, basis: i64, lat0: f64, lon0: f64, lat1: f64, lon1: f64) -> Vec<i64> {
    let ecken = [(lat0, lon0), (lat0, lon1), (lat1, lon1), (lat1, lon0)];
    for (i, (la, lo)) in ecken.iter().enumerate() {
        b.knoten(basis + i as i64, *la, *lo, &[]);
    }
    vec![basis, basis + 1, basis + 2, basis + 3, basis]
}

pub fn teststadt_pbf() -> Vec<u8> {
    let mut b = PbfBauer::default();
    // Flächen: Stadt (8), Nachbarort (8), Land (4), PLZ
    let flaechen = [
        (
            1000,
            100,
            "Teststadt",
            &[("boundary", "administrative"), ("admin_level", "8")][..],
            (54.30, 10.10, 54.34, 10.16),
        ),
        (
            1100,
            101,
            "Nachbarort",
            &[("boundary", "administrative"), ("admin_level", "8")][..],
            (54.34, 10.10, 54.38, 10.16),
        ),
        (
            1200,
            102,
            "Schleswig-Holstein",
            &[("boundary", "administrative"), ("admin_level", "4")][..],
            (53.5, 8.0, 55.0, 11.0),
        ),
        (
            1300,
            103,
            "24100",
            &[("boundary", "postal_code")][..],
            (54.30, 10.10, 54.34, 10.13),
        ),
        (
            1400,
            104,
            "24101",
            &[("boundary", "postal_code")][..],
            (54.30, 10.13, 54.34, 10.16),
        ),
    ];
    for (knoten, nr, name, art, (la0, lo0, la1, lo1)) in flaechen {
        let ring = rechteck(&mut b, knoten, la0, lo0, la1, lo1);
        b.weg(nr, &ring, &[]);
        let mut t: Vec<(&str, &str)> = art.to_vec();
        t.push(("name", name));
        if art[0].1 == "postal_code" {
            t.push(("postal_code", name));
        }
        b.relation(nr + 1000, &[(nr, false)], &t);
    }
    // Straßen
    let strasse = |b: &mut PbfBauer, wid: i64, k0: i64, name: &str, pts: &[(f64, f64)], extra: &[(&str, &str)]| {
        let mut refs = Vec::new();
        for (i, (la, lo)) in pts.iter().enumerate() {
            b.knoten(k0 + i as i64, *la, *lo, &[]);
            refs.push(k0 + i as i64);
        }
        let mut t = vec![("highway", "residential"), ("name", name)];
        t.extend_from_slice(extra);
        b.weg(wid, &refs, &t);
    };
    strasse(
        &mut b,
        500,
        2000,
        "Hauptstraße",
        &[(54.320, 10.110), (54.320, 10.130), (54.320, 10.150)],
        &[],
    );
    strasse(
        &mut b,
        501,
        2100,
        "Bahnhofstraße",
        &[(54.310, 10.140), (54.320, 10.140), (54.330, 10.140)],
        &[("maxspeed", "30")],
    );
    strasse(
        &mut b,
        502,
        2200,
        "Boostedter Straße",
        &[(54.335, 10.120), (54.335, 10.130)],
        &[],
    );
    strasse(
        &mut b,
        503,
        2300,
        "Hofweg",
        &[(54.305, 10.120), (54.305, 10.125)],
        &[("access", "private")],
    );
    strasse(
        &mut b,
        504,
        2400,
        "Hauptstraße",
        &[(54.360, 10.110), (54.360, 10.130)],
        &[],
    );
    strasse(
        &mut b,
        505,
        2500,
        "Straße ohne Hausnummern",
        &[(54.301, 10.150), (54.301, 10.155)],
        &[],
    );
    strasse(
        &mut b,
        506,
        2600,
        "Einbahnstraße",
        &[(54.330, 10.140), (54.330, 10.150)],
        &[("oneway", "yes")],
    );
    // Einbahn gegen die Wegrichtung (oneway=-1) mit Tempolimit je Richtung; Kreisverkehr ohne oneway-Tag
    strasse(
        &mut b,
        507,
        2700,
        "Gegenrichtung",
        &[(54.315, 10.145), (54.315, 10.150), (54.315, 10.155)],
        &[
            ("oneway", "-1"),
            ("maxspeed:forward", "30"),
            ("maxspeed:backward", "50"),
        ],
    );
    strasse(
        &mut b,
        508,
        2800,
        "Kreisverkehr",
        &[
            (54.3105, 10.1200),
            (54.3105, 10.1210),
            (54.3115, 10.1210),
            (54.3115, 10.1200),
            (54.3105, 10.1200),
        ],
        &[("junction", "roundabout")],
    );
    // OSM-Adressen (Knoten)
    let adr = |b: &mut PbfBauer, id: i64, s: &str, n: &str, la: f64, lo: f64, extra: &[(&str, &str)]| {
        let mut t = vec![("addr:street", s), ("addr:housenumber", n)];
        t.extend_from_slice(extra);
        b.knoten(id, la, lo, &t);
    };
    adr(&mut b, 3000, "Hauptstraße", "1", 54.3201, 10.1100, &[]);
    adr(&mut b, 3001, "Hauptstraße", "2", 54.3199, 10.1110, &[]);
    adr(
        &mut b,
        3002,
        "Hauptstraße",
        "3",
        54.3201,
        10.1200,
        &[("addr:postcode", "24100")],
    );
    adr(&mut b, 3003, "Hauptstraße", "5", 54.3201, 10.1400, &[]);
    adr(&mut b, 3004, "Hauptstraße", "7", 54.3201, 10.1500, &[]);
    adr(&mut b, 3005, "Bahnhofstraße", "10", 54.3100, 10.1405, &[]);
    adr(&mut b, 3006, "Bahnhofstraße", "12", 54.3200, 10.1405, &[]);
    adr(&mut b, 3007, "Boostedter Straße", "12", 54.3351, 10.1200, &[]);
    adr(
        &mut b,
        3008,
        "Hauptstraße",
        "9",
        54.3601,
        10.1100,
        &[("addr:city", "Nachbarort")],
    );
    adr(&mut b, 3009, "Hauptstraße", "11A", 54.3202, 10.1250, &[]);
    adr(&mut b, 3010, "Irgendwo", "1", 52.0, 9.0, &[]); // außerhalb jeder Gemeinde -> "ohne Ort"
    b.schreibe()
}

/// Amtliche Standard-CSV zur Teststadt. Abweichungen: Hauptstraße 1 gleich (5 m versetzt), 3 um rund 120 m versetzt (Konflikt),
/// 4 und 6 nur amtlich, 5 mit anderer PLZ nur in OSM, Hauptstraße 11A nur amtlich als "11 A".
pub fn teststadt_csv() -> String {
    let kopf = "quelle_id,strasse,hausnummer,plz,ort,gemeinde_schluessel,land,lat,lon,qualitaet\n";
    let z = [
        "T1,Hauptstraße,1,24100,Teststadt,0,SH,54.3201400,10.1100500,A",
        "T2,Hauptstraße,2,24100,Teststadt,0,SH,54.3199000,10.1110000,A",
        "T3,Hauptstraße,3,24100,Teststadt,0,SH,54.3212000,10.1200000,A",
        "T4,Hauptstraße,4,24100,Teststadt,0,SH,54.3199000,10.1190000,A",
        "T6,Hauptstraße,6,24101,Teststadt,0,SH,54.3199000,10.1450000,A",
        "T11,Hauptstraße,11 A,24100,Teststadt,0,SH,54.3202000,10.1250000,A",
        "T20,Bahnhofstraße,10,24101,Teststadt,0,SH,54.3100000,10.1405000,A",
    ];
    format!("{kopf}{}\n", z.join("\n"))
}
