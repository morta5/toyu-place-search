use super::*;
use geo_core::Quelle;

fn k(q: Quelle, s: &str, n: &str, ort: &str, plz: Option<&str>, lat: f64, lon: f64) -> Kandidat {
    Kandidat {
        quelle: q,
        quelle_id: format!("{s}{n}"),
        strasse: s.into(),
        hausnummer: n.into(),
        plz: plz.map(Into::into),
        ort: Some(ort.into()),
        gemeinde_schluessel: None,
        land: Some(Land::SH),
        staat: 0,
        lat,
        lon,
        qualitaet: Some('A'),
    }
}
fn am(s: &str, n: &str, plz: Option<&str>, lat: f64, lon: f64) -> Kandidat {
    k(Quelle::Amtlich, s, n, "Kiel", plz, lat, lon)
}
fn os(s: &str, n: &str, plz: Option<&str>, lat: f64, lon: f64) -> Kandidat {
    k(Quelle::Osm, s, n, "Kiel", plz, lat, lon)
}
/// Breitengrad-Versatz in Metern
fn nord(m: f64) -> f64 {
    54.0 + m / 111_195.0
}

#[test]
fn vereinigung_der_hausnummern() {
    let b = zusammenfuehren(
        vec![am("Hauptstraße", "1", None, 54.0, 10.0)],
        vec![os("Hauptstraße", "2", None, 54.0, 10.0)],
        vec![],
    );
    assert_eq!(b.adressen.len(), 2);
    let h: Vec<_> = b
        .adressen
        .iter()
        .map(|a| (a.hausnummer.as_str(), a.herkunft.0))
        .collect();
    assert_eq!(h, vec![("1", Herkunft::AMTLICH), ("2", Herkunft::OSM)]);
}

#[test]
fn koordinate_amtlich_vor_osm_und_beide_quellen_vermerkt() {
    let b = zusammenfuehren(
        vec![am("Hauptstraße", "1", Some("24103"), nord(0.0), 10.0)],
        vec![os("Hauptstraße", "1", None, nord(10.0), 10.0)],
        vec![],
    );
    assert_eq!(b.adressen.len(), 1);
    let a = &b.adressen[0];
    assert_eq!(a.lat, nord(0.0));
    assert!(a.herkunft.hat(Herkunft::AMTLICH) && a.herkunft.hat(Herkunft::OSM) && !a.herkunft.hat(Herkunft::KONFLIKT));
}

#[test]
fn konfliktschwelle_49_und_51_meter() {
    for (m, konflikt) in [(49.0, false), (51.0, true)] {
        let b = zusammenfuehren(
            vec![am("Hauptstraße", "1", None, nord(0.0), 10.0)],
            vec![os("Hauptstraße", "1", None, nord(m), 10.0)],
            vec![],
        );
        assert_eq!(b.adressen[0].herkunft.hat(Herkunft::KONFLIKT), konflikt, "{m} m");
        assert_eq!(b.protokoll.konflikte.len(), usize::from(konflikt));
        assert_eq!(b.adressen[0].lat, nord(0.0), "bleibt amtlich");
    }
}

#[test]
fn verschiedene_plz_ist_konflikt_amtlich_gewinnt() {
    let b = zusammenfuehren(
        vec![am("Hauptstraße", "1", Some("24103"), 54.0, 10.0)],
        vec![os("Hauptstraße", "1", Some("24105"), 54.0, 10.0)],
        vec![],
    );
    assert_eq!(b.adressen[0].plz.as_deref(), Some("24103"));
    assert!(b.adressen[0].herkunft.hat(Herkunft::KONFLIKT));
    assert_eq!(b.protokoll.konflikte[0].art, "plz");
}

#[test]
fn plz_fehlt_amtlich_dann_osm() {
    let b = zusammenfuehren(
        vec![am("Hauptstraße", "1", None, 54.0, 10.0)],
        vec![os("Hauptstraße", "1", Some("24105"), 54.0, 10.0)],
        vec![],
    );
    assert_eq!(b.adressen[0].plz.as_deref(), Some("24105"));
    assert!(!b.adressen[0].herkunft.hat(Herkunft::PLZ_ABGELEITET));
}

#[test]
fn plz_aus_nachbaradresse_ist_gekennzeichnet() {
    let b = zusammenfuehren(
        vec![
            am("Hauptstraße", "1", Some("24103"), 54.0, 10.0),
            am("Hauptstraße", "3", Some("24103"), 54.0, 10.0),
            am("Hauptstraße", "5", None, 54.0, 10.0),
        ],
        vec![],
        vec![],
    );
    let a5 = b.adressen.iter().find(|a| a.hausnummer == "5").unwrap();
    assert_eq!(a5.plz.as_deref(), Some("24103"));
    assert!(a5.herkunft.hat(Herkunft::PLZ_ABGELEITET));
    assert_eq!(b.protokoll.plz_abgeleitet, 1);
}

#[test]
fn schreibweise_hausnummer_gleich_gematcht_anzeige_amtlich() {
    let b = zusammenfuehren(
        vec![am("Hauptstraße", "11 A", None, 54.0, 10.0)],
        vec![os("Hauptstraße", "11a", None, 54.0, 10.0)],
        vec![],
    );
    assert_eq!(b.adressen.len(), 1);
    assert_eq!(b.adressen[0].hausnummer, "11 A");
}

#[test]
fn strassenabkuerzung_wird_gematcht_und_schreibweise_amtlich() {
    let b = zusammenfuehren(
        vec![am("Hauptstraße", "1", None, 54.0, 10.0)],
        vec![os("Hauptstr.", "1", None, 54.0, 10.0)],
        vec![],
    );
    assert_eq!((b.adressen.len(), b.strassen.len()), (1, 1));
    assert_eq!(b.strassen[0].name, "Hauptstraße");
}

#[test]
fn gleiche_nummer_in_anderer_stadt_nicht_verschmolzen() {
    let mut fern = os("Hauptstraße", "1", None, nord(5000.0), 10.0);
    fern.ort = Some("Plön".into());
    let b = zusammenfuehren(vec![am("Hauptstraße", "1", None, nord(0.0), 10.0)], vec![fern], vec![]);
    assert_eq!(b.adressen.len(), 2, "5 km Abstand und andere Stadt: kein Raten");
    assert_eq!(b.strassen.len(), 2);
}

#[test]
fn andere_stadtschreibweise_nah_dran_wird_gematcht() {
    let mut o = os("Hauptstraße", "1", None, nord(100.0), 10.0);
    o.ort = Some("Kiel-Mitte".into());
    let b = zusammenfuehren(vec![am("Hauptstraße", "1", None, nord(0.0), 10.0)], vec![o], vec![]);
    assert_eq!(b.adressen.len(), 1, "100 m < 150 m");
}

#[test]
fn doppelte_in_einer_quelle_werden_gezaehlt() {
    let b = zusammenfuehren(
        vec![
            am("Hauptstraße", "1", None, 54.0, 10.0),
            am("Hauptstraße", "1", None, 54.1, 10.0),
        ],
        vec![],
        vec![],
    );
    assert_eq!((b.adressen.len(), b.protokoll.amtlich_doppelt), (1, 1));
}

#[test]
fn land_ohne_amtliche_quelle_osm_ohne_konflikt() {
    let mut o = os("Hauptstraße", "1", None, 54.0, 10.0);
    o.land = Some(Land::BY);
    let b = zusammenfuehren(vec![], vec![o], vec![]);
    assert_eq!(
        b.protokoll.je_land["BY"],
        LandZaehler {
            adressen: 1,
            nur_amtlich: 0,
            nur_osm: 1,
            beide: 0,
            konflikte: 0
        }
    );
}

#[test]
fn strasse_nur_im_segment_hat_keine_adressen_aber_mitte() {
    let s = Segment {
        way_id: 1,
        name: "Waldweg".into(),
        highway: "residential".into(),
        maxspeed: None,
        maxspeed_vor: None,
        maxspeed_zurueck: None,
        einbahn: geo_core::Einbahn::Nein,
        oeffentlich: true,
        punkte: vec![(54.0, 10.0), (54.0, 10.002)],
        ort: Some("Kiel".into()),
        plz: Some("24103".into()),
        land: Some(Land::SH),
        staat: 0,
        aliase: vec![],
    };
    let ohne_ort = Segment {
        ort: None,
        name: "Irgendweg".into(),
        ..s.clone()
    };
    let b = zusammenfuehren(vec![], vec![], vec![s, ohne_ort]);
    assert_eq!((b.strassen.len(), b.adressen.len(), b.abschnitte.len()), (1, 0, 1));
    assert_eq!(b.strassen[0].plz.as_deref(), Some("24103"));
    assert_eq!(b.protokoll.strassen_ohne_ort_verworfen, 1);
}

#[test]
fn ergebnis_ist_stabil_sortiert() {
    let a = zusammenfuehren(
        vec![am("B", "2", None, 54.0, 10.0), am("A", "1", None, 54.0, 10.0)],
        vec![],
        vec![],
    );
    let b = zusammenfuehren(
        vec![am("A", "1", None, 54.0, 10.0), am("B", "2", None, 54.0, 10.0)],
        vec![],
        vec![],
    );
    let namen = |x: &Bestand| x.strassen.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    assert_eq!(namen(&a), namen(&b));
}

#[test]
fn gleichnamiger_ort_weit_weg_wird_nicht_verschmolzen() {
    // zwei "Hohenfelde" in Schleswig-Holstein, 80 km auseinander
    let b = zusammenfuehren(
        vec![am("Dorfstraße", "4", None, nord(0.0), 10.0)],
        vec![os("Dorfstraße", "4", None, nord(80_000.0), 10.0)],
        vec![],
    );
    assert_eq!(b.adressen.len(), 2);
    assert!(b.protokoll.konflikte.is_empty());
    assert_eq!(b.strassen.len(), 2, "zwei Straßen, nicht eine mit doppelter Nummer");
    assert_ne!(b.adressen[0].strasse, b.adressen[1].strasse);
}

#[test]
fn gleicher_ort_mit_grobem_koordinatenfehler_bleibt_konflikt() {
    let b = zusammenfuehren(
        vec![am("Dorfstraße", "4", None, nord(0.0), 10.0)],
        vec![os("Dorfstraße", "4", None, nord(1_500.0), 10.0)],
        vec![],
    );
    assert_eq!(b.adressen.len(), 1);
    assert_eq!(b.protokoll.konflikte.len(), 1);
}
