use geo_core::Land;
use geo_osm::lese_pbf;

fn lesen() -> geo_osm::Ergebnis {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("teststadt.osm.pbf");
    std::fs::write(&p, geo_testkit::teststadt_pbf()).unwrap();
    lese_pbf(&p).unwrap()
}

#[test]
fn adressen_mit_ort_plz_und_land_aus_flaechen() {
    let e = lesen();
    let h1 = e
        .adressen
        .iter()
        .find(|a| &*a.strasse == "Hauptstraße" && a.hausnummer == "1")
        .unwrap();
    assert_eq!(h1.ort.as_deref(), Some("Teststadt"));
    assert_eq!(h1.plz.as_deref(), Some("24100"));
    assert_eq!(h1.land, Some(Land::SH));
    let h5 = e.adressen.iter().find(|a| a.hausnummer == "5").unwrap();
    assert_eq!(h5.plz.as_deref(), Some("24101"));
    // addr:postcode aus dem Tag hat Vorrang vor der PLZ-Fläche
    let h3 = e.adressen.iter().find(|a| a.hausnummer == "3").unwrap();
    assert_eq!(h3.plz.as_deref(), Some("24100"));
    // addr:city vor Fläche
    let n = e.adressen.iter().find(|a| a.hausnummer == "9").unwrap();
    assert_eq!(n.ort.as_deref(), Some("Nachbarort"));
}

#[test]
fn adresse_ausserhalb_jeder_gemeinde_wird_gezaehlt_und_verworfen() {
    let e = lesen();
    assert_eq!(e.zaehler.adressen_ohne_ort, 1);
    assert!(!e.adressen.iter().any(|a| &*a.strasse == "Irgendwo"));
    assert_eq!(e.zaehler.adressen_gelesen, e.adressen.len() as u64 + 1);
}

#[test]
fn flaechen_gezaehlt() {
    let z = lesen().zaehler;
    assert_eq!((z.gemeinden, z.laender, z.plz_flaechen), (2, 1, 2));
}

#[test]
fn segmente_mit_eigenschaften() {
    let e = lesen();
    assert_eq!(e.zaehler.segmente, 9);
    let bahnhof = e.segmente.iter().find(|s| s.name == "Bahnhofstraße").unwrap();
    assert_eq!(bahnhof.maxspeed, Some(30));
    assert_eq!(bahnhof.punkte.len(), 3);
    assert_eq!(bahnhof.ort.as_deref(), Some("Teststadt"));
    assert!(bahnhof.oeffentlich);
    assert!(!e.segmente.iter().find(|s| s.name == "Hofweg").unwrap().oeffentlich);
    // gleicher Name, andere Gemeinde
    let orte: Vec<_> = e
        .segmente
        .iter()
        .filter(|s| s.name == "Hauptstraße")
        .map(|s| s.ort.clone().unwrap())
        .collect();
    assert!(orte.contains(&"Teststadt".to_string()) && orte.contains(&"Nachbarort".to_string()));
}

#[test]
fn abgeschnittene_datei_ist_fehler() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("kaputt.osm.pbf");
    let voll = geo_testkit::teststadt_pbf();
    std::fs::write(&p, &voll[..voll.len() / 2]).unwrap();
    assert!(lese_pbf(&p).is_err());
}

fn pbf_mit_flaeche(ebene: &str, name: &str) -> std::path::PathBuf {
    let mut b = geo_testkit::PbfBauer::default();
    let ecken = [(54.0, 10.0), (54.0, 10.1), (54.1, 10.1), (54.1, 10.0)];
    for (i, (la, lo)) in ecken.iter().enumerate() {
        b.knoten(10 + i as i64, *la, *lo, &[]);
    }
    b.weg(1, &[10, 11, 12, 13, 10], &[]);
    b.relation(
        2,
        &[(1, false)],
        &[("boundary", "administrative"), ("admin_level", ebene), ("name", name)],
    );
    b.knoten(
        100,
        54.05,
        10.05,
        &[("addr:street", "Hafenstraße"), ("addr:housenumber", "3")],
    );
    let d = std::env::temp_dir().join(format!("geo-osm-test-{ebene}-{}.pbf", std::process::id()));
    std::fs::write(&d, b.schreibe()).unwrap();
    d
}

#[test]
fn kreis_ist_rueckfall_fuer_die_stadt() {
    let p = pbf_mit_flaeche("6", "Kreis Beispiel");
    let e = lese_pbf(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    assert_eq!(e.adressen[0].ort.as_deref(), Some("Kreis Beispiel"));
    assert_eq!(e.zaehler.kreise, 1);
}

#[test]
fn bundesland_ist_nur_bei_stadtstaaten_der_ort() {
    let p = pbf_mit_flaeche("4", "Hamburg");
    let e = lese_pbf(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    assert_eq!(
        (e.adressen[0].ort.as_deref(), e.adressen[0].land),
        (Some("Hamburg"), Some(Land::HH))
    );
    let p = pbf_mit_flaeche("4", "Schleswig-Holstein");
    let e = lese_pbf(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    assert!(
        e.adressen.is_empty() && e.zaehler.adressen_ohne_ort == 1,
        "Flächenland ohne Gemeinde: kein Ort, Adresse verworfen"
    );
}
