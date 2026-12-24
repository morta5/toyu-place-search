use crate::{snap::Richtung, verarbeite, Antwort, Meldung, Sitzung, Verkehr, ZeilenFehler};
use geo_index::Index;
use std::sync::OnceLock;

fn index() -> &'static Index {
    static I: OnceLock<(tempfile::TempDir, Index)> = OnceLock::new();
    &I.get_or_init(|| {
        let d = tempfile::tempdir().unwrap();
        geo_bau::teststadt_bauen(d.path()).unwrap();
        let i = Index::open(&d.path().join("index")).unwrap();
        (d, i)
    })
    .1
}

const T0: u64 = 1_000_000_000;

#[test]
fn snap_waehlt_die_laengsstrasse_nicht_die_querstrasse() {
    // am Kreuzungspunkt (54.3200, 10.1400) kreuzen Hauptstraße (Ost-West) und Bahnhofstraße (Nord-Süd)
    let nach_osten = crate::snap(index(), 54.32005, 10.1395, Some(90.0), 50.0).unwrap();
    assert_eq!(nach_osten.way_id, 500);
    let nach_norden = crate::snap(index(), 54.32005, 10.1399, Some(0.0), 50.0).unwrap();
    assert_eq!(nach_norden.way_id, 501);
    assert_eq!(nach_norden.tempolimit_kmh, Some(30));
}

#[test]
fn snap_grenzen_und_richtung() {
    assert!(
        crate::snap(index(), 54.326, 10.12, None, 50.0).is_none(),
        "600 m von jeder Straße"
    );
    let s = crate::snap(index(), 54.3200, 10.12, Some(270.0), 50.0).unwrap();
    assert_eq!(s.richtung, Richtung::Zurueck, "nach Westen gegen die Punktfolge");
    assert_eq!(
        crate::snap(index(), 54.3200, 10.12, Some(90.0), 50.0).unwrap().richtung,
        Richtung::Vor
    );
    assert_eq!(
        crate::snap(index(), 54.3200, 10.12, None, 50.0).unwrap().richtung,
        Richtung::Unbekannt
    );
    // Privatweg wird zugeordnet, ist aber nicht öffentlich
    let hof = crate::snap(index(), 54.305, 10.1225, None, 50.0).unwrap();
    assert!(!hof.oeffentlich);
}

#[test]
fn tempolimit_nur_aus_dem_tag_nie_geraten() {
    use crate::Richtung::{Unbekannt, Vor, Zurueck};
    // allgemein, vorwärts, rückwärts
    assert_eq!(crate::tempolimit_kmh(Some(30), None, None, Unbekannt), Some(30));
    assert_eq!(
        crate::tempolimit_kmh(None, None, None, Vor),
        None,
        "kein Tag: kein Limit, egal welche Straßenart"
    );
    assert_eq!(crate::tempolimit_kmh(None, Some(30), Some(50), Vor), Some(30));
    assert_eq!(crate::tempolimit_kmh(None, Some(30), Some(50), Zurueck), Some(50));
    assert_eq!(
        crate::tempolimit_kmh(None, Some(30), Some(50), Unbekannt),
        None,
        "Richtung unbekannt, Limits verschieden: nichts raten"
    );
    assert_eq!(
        crate::tempolimit_kmh(None, Some(30), Some(30), Unbekannt),
        Some(30),
        "beide gleich: eindeutig"
    );
    assert_eq!(
        crate::tempolimit_kmh(Some(50), None, Some(30), Zurueck),
        Some(30),
        "Richtungswert gewinnt vor dem allgemeinen"
    );
    assert_eq!(crate::tempolimit_kmh(Some(50), None, Some(30), Vor), Some(50));
}

#[test]
fn ohne_tag_kommt_kein_tempolimit() {
    let s = crate::snap(index(), 54.3200, 10.1250, Some(90.0), 50.0).unwrap();
    assert_eq!(s.way_id, 500, "Hauptstraße ohne maxspeed");
    assert_eq!(s.tempolimit_kmh, None);
    let k = crate::snap(index(), 54.3105, 10.1205, Some(90.0), 50.0).unwrap();
    assert_eq!((k.way_id, k.tempolimit_kmh), (508, None), "Kreisverkehr ohne maxspeed");
}

#[test]
fn einbahn_richtungsregeln_rein() {
    use crate::{
        richtung_und_verbot as r,
        Richtung::{Unbekannt as U, Vor as V, Zurueck as Z},
    };
    use geo_core::Einbahn as E;
    // Kante zeigt nach Norden (0 Grad)
    assert_eq!(r(E::Nein, Some(10.0), 0.0), (V, false));
    assert_eq!(r(E::Nein, Some(170.0), 0.0), (Z, false));
    assert_eq!(r(E::Nein, None, 0.0), (U, false));
    assert_eq!(r(E::Vor, Some(10.0), 0.0), (V, false));
    assert_eq!(r(E::Vor, Some(170.0), 0.0), (V, true), "gegen die Einbahn");
    assert_eq!(r(E::Vor, None, 0.0), (V, false));
    assert_eq!(
        r(E::Zurueck, Some(170.0), 0.0),
        (Z, false),
        "oneway=-1: gegen die Wegrichtung ist erlaubt"
    );
    assert_eq!(
        r(E::Zurueck, Some(10.0), 0.0),
        (Z, true),
        "oneway=-1: entlang der Wegrichtung ist verboten"
    );
    assert_eq!(r(E::Zurueck, None, 0.0), (Z, false));
    // wechselnde Richtung: nichts erzwingen
    assert_eq!(r(E::Wechselnd, Some(10.0), 0.0), (V, false));
    assert_eq!(r(E::Wechselnd, Some(170.0), 0.0), (Z, false));
    assert_eq!(r(E::Wechselnd, None, 0.0), (U, false));
}

fn pos(s: &mut Sitzung, v: &Verkehr, zeile: &str, ms: u64) -> Option<Antwort> {
    verarbeite(index(), v, s, zeile, ms).unwrap()
}

#[test]
fn tempolimit_antwort_und_keine_antwort_abseits() {
    let v = Verkehr::default();
    let mut s = Sitzung::neu("m", "f1");
    assert_eq!(
        pos(&mut s, &v, "54.3150,10.1400,40.0,0,1717203600", T0)
            .unwrap()
            .tempolimit_kmh,
        Some(30)
    );
    let ohne = pos(&mut s, &v, "54.3200,10.1250,40.0,90,1717203601", T0).unwrap();
    assert_eq!(
        ohne.tempolimit_kmh, None,
        "Hauptstraße hat kein maxspeed-Tag: kein Limit"
    );
    assert_eq!(pos(&mut s, &v, "54.3260,10.1200,40.0,90,1717203602", T0), None);
}

#[test]
fn oneway_minus_eins_gegenrichtung_mit_limit_je_richtung() {
    // Weg 507 "Gegenrichtung": Punktfolge nach Osten, oneway=-1 = erlaubt nur nach Westen; maxspeed:forward 30, :backward 50
    let ost = crate::snap(index(), 54.3150, 10.1500, Some(90.0), 50.0).unwrap();
    assert_eq!(ost.way_id, 507);
    assert!(ost.gegen_einbahn, "nach Osten fahren ist verboten");
    assert_eq!(ost.erlaubte_peilung.map(|p| p.round()), Some(270.0));
    let west = crate::snap(index(), 54.3150, 10.1500, Some(270.0), 50.0).unwrap();
    assert!(!west.gegen_einbahn);
    assert_eq!(
        (west.richtung, west.tempolimit_kmh),
        (Richtung::Zurueck, Some(50)),
        "in Fahrtrichtung rückwärts gilt maxspeed:backward"
    );
    // ohne Peilung: erlaubte Richtung angenommen
    assert_eq!(
        crate::snap(index(), 54.3150, 10.1500, None, 50.0).unwrap().richtung,
        Richtung::Zurueck
    );
    // Telemetrie: gegen die Richtung keine Antwort und kein Eintrag, mit der Richtung Antwort mit dem Limit der Richtung
    let v = Verkehr::default();
    let mut s = Sitzung::neu("m", "f1");
    assert_eq!(pos(&mut s, &v, "54.3150,10.1500,30.0,90,1", T0), None);
    assert_eq!(
        pos(&mut s, &v, "54.3150,10.1500,30.0,270,2", T0)
            .unwrap()
            .tempolimit_kmh,
        Some(50)
    );
}

#[test]
fn kreisverkehr_ist_einbahn_ohne_oneway_tag() {
    let mit = crate::snap(index(), 54.3105, 10.1205, Some(90.0), 50.0).unwrap();
    assert_eq!((mit.einbahn, mit.gegen_einbahn), (geo_core::Einbahn::Vor, false));
    let gegen = crate::snap(index(), 54.3105, 10.1205, Some(270.0), 50.0).unwrap();
    assert!(gegen.gegen_einbahn);
}

#[test]
fn kein_stau_ohne_bekanntes_tempolimit() {
    let v = Verkehr::default();
    for f in ["f1", "f2", "f3"] {
        let mut s = Sitzung::neu("m", f);
        pos(&mut s, &v, "54.3200,10.1250,5.0,90,1", T0); // Hauptstraße ohne Tag, im Schritttempo
    }
    assert!(
        v.staus(T0).is_empty(),
        "ohne Limit gibt es keinen Maßstab für einen Stau"
    );
}

#[test]
fn zeilenfehler() {
    let v = Verkehr::default();
    let mut s = Sitzung::neu("m", "f1");
    for (z, f) in [
        ("1,2,3,4", ZeilenFehler::Felder),
        ("a,10.1,40,0,1", ZeilenFehler::Zahl),
        ("54.3,10.1,NaN,0,1", ZeilenFehler::Zahl),
        ("48.8,2.3,40,0,1", ZeilenFehler::Bereich),
        ("54.3,10.1,900,0,1", ZeilenFehler::Bereich),
        ("54.3,10.1,40,0,zeit", ZeilenFehler::Zahl),
    ] {
        assert_eq!(verarbeite(index(), &v, &mut s, z, T0).unwrap_err(), f, "{z}");
    }
    assert_eq!(
        verarbeite(index(), &v, &mut s, &"9".repeat(300), T0).unwrap_err(),
        ZeilenFehler::ZuLang
    );
    assert!(
        verarbeite(index(), &v, &mut s, "54.3150,10.1400,40,null,1", T0).is_ok(),
        "Peilung null ist erlaubt"
    );
}

fn fahre(v: &Verkehr, mandant: &str, fahrer: &str, kmh: f64, ms: u64) {
    let mut s = Sitzung::neu(mandant, fahrer);
    pos(&mut s, v, &format!("54.3150,10.1400,{kmh},0,1"), ms);
}

#[test]
fn stau_braucht_zwei_fahrer_und_zaehlt_mandanten_zusammen() {
    let v = Verkehr::default();
    fahre(&v, "mandant-a", "f1", 8.0, T0);
    assert!(v.staus(T0).is_empty(), "ein Fahrer ist kein Stau");
    fahre(&v, "mandant-a", "f1", 8.0, T0 + 1000);
    assert!(v.staus(T0 + 1000).is_empty(), "derselbe Fahrer zählt einmal");
    fahre(&v, "mandant-b", "f1", 10.0, T0 + 2000);
    let s = v.staus(T0 + 2000);
    assert_eq!(
        s.len(),
        1,
        "gleiche Fahrerkennung in anderem Mandanten ist ein anderer Fahrer"
    );
    assert_eq!(s[0].way_id, 501);
    assert!((s[0].basis_mps - 30.0 / 3.6).abs() < 1e-9);
    assert!(s[0].verhaeltnis < 0.6);
}

#[test]
fn stau_verfaellt_nach_acht_minuten_und_schnelle_fahrer_sind_kein_stau() {
    let v = Verkehr::default();
    fahre(&v, "a", "f1", 8.0, T0);
    fahre(&v, "a", "f2", 8.0, T0);
    assert_eq!(v.staus(T0 + 60_000).len(), 1);
    assert!(v.staus(T0 + 8 * 60_000 + 1).is_empty());
    let w = Verkehr::default();
    fahre(&w, "a", "f1", 28.0, T0);
    fahre(&w, "a", "f2", 8.0, T0);
    assert!(w.staus(T0).is_empty(), "nur einer von zwei ist langsam");
}

#[test]
fn keine_verkehrslage_von_privatwegen_und_im_stand_an_der_kreuzung() {
    let v = Verkehr::default();
    for f in ["f1", "f2"] {
        let mut s = Sitzung::neu("m", f);
        pos(&mut s, &v, "54.3050,10.1225,5.0,90,1", T0); // Privatweg
        pos(&mut s, &v, "54.3101,10.1400,2.0,0,1", T0); // 11 m vom Wegende der Bahnhofstraße, stehend
    }
    assert!(v.staus(T0).is_empty());
    assert_eq!(v.schnappschuss()["kanten"].as_array().unwrap().len(), 0);
}

fn melde(v: &Verkehr, art: &str, ms: u64) -> Meldung {
    v.melden(500, "Hauptstraße", 54.3200, 10.1350, art, 90.0, ms)
}

#[test]
fn meldungen_sind_global_bestaetigen_ablehnen_ablaufen() {
    let v = Verkehr::default();
    let m = melde(&v, "accident", T0);
    assert_eq!((m.bestaetigungen, m.ablehnungen, m.id.len()), (1, 0, 36));
    assert_eq!(v.meldungen(T0).len(), 1);
    let m2 = melde(&v, "ACCIDENT", T0 + 1);
    assert_eq!(
        (m2.id.clone(), m2.bestaetigungen),
        (m.id.clone(), 2),
        "gleiche Art, ohne Groß-/Kleinschreibung"
    );
    // andere Art am selben Abschnitt ist eine eigene Meldung
    melde(&v, "hazard", T0 + 2);
    assert_eq!(v.meldungen(T0 + 2).len(), 2);
    // Ablehnen: dreimal entfernt die Meldung, unbekannte Kennungen sind wirkungslos
    for _ in 0..3 {
        v.bestaetigen(&m.id, false, T0 + 3);
    }
    assert_eq!(v.meldungen(T0 + 3).len(), 1);
    v.bestaetigen("gibt-es-nicht", false, T0);
    // Ablauf nach 2 Stunden ohne Bestätigung, Bestätigung verlängert
    let h = v.meldungen(T0 + 3)[0].id.clone();
    assert_eq!(v.meldungen(T0 + 2 + 2 * 3600_000).len(), 1);
    assert_eq!(v.meldungen(T0 + 2 + 2 * 3600_000 + 1).len(), 0);
    v.bestaetigen(&h, true, T0 + 3600_000);
    assert_eq!(v.meldungen(T0 + 2 + 2 * 3600_000 + 1).len(), 1);
}

#[test]
fn warnung_einmal_in_fahrtrichtung_und_erneut_nach_neuer_meldung() {
    let v = Verkehr::default();
    let m = melde(&v, "accident", T0);
    let mut s = Sitzung::neu("a", "f1");
    // 300 m vor der Meldung, nach Osten
    let a = pos(&mut s, &v, "54.3200,10.1305,30.0,90,1", T0).unwrap();
    assert_eq!(a.warnungen.len(), 1);
    assert_eq!(a.warnungen[0].id, m.id);
    assert_eq!(
        pos(&mut s, &v, "54.3200,10.1310,30.0,90,2", T0)
            .unwrap()
            .warnungen
            .len(),
        0,
        "nur einmal je Sitzung"
    );
    melde(&v, "accident", T0 + 10);
    assert_eq!(
        pos(&mut s, &v, "54.3200,10.1315,30.0,90,3", T0)
            .unwrap()
            .warnungen
            .len(),
        1,
        "neue Bestätigung: erneut warnen"
    );
}

#[test]
fn keine_warnung_gegen_richtung_oder_zu_weit_aber_mandantenunabhaengig() {
    let v = Verkehr::default();
    melde(&v, "accident", T0);
    let mut s = Sitzung::neu("a", "f1");
    assert!(
        pos(&mut s, &v, "54.3200,10.1305,30.0,270,1", T0)
            .unwrap()
            .warnungen
            .is_empty(),
        "fährt davon weg (270 Grad)"
    );
    let mut s2 = Sitzung::neu("a", "f2");
    assert!(
        pos(&mut s2, &v, "54.3200,10.1230,30.0,90,1", T0)
            .unwrap()
            .warnungen
            .is_empty(),
        "über 300 m entfernt"
    );
    let mut fremd = Sitzung::neu("b", "f3");
    assert_eq!(
        pos(&mut fremd, &v, "54.3200,10.1305,30.0,90,1", T0)
            .unwrap()
            .warnungen
            .len(),
        1,
        "Meldungen sind global: auch Fahrer anderer Mandanten werden gewarnt"
    );
    // Meldung mit Peilung 90, Fahrer fährt (auf der Querstraße ausgerichtet) 0 Grad: anderer Weg, keine Warnung
    let mut quer = Sitzung::neu("a", "f4");
    assert!(pos(&mut quer, &v, "54.3150,10.1400,30.0,0,1", T0)
        .unwrap()
        .warnungen
        .is_empty());
}

#[test]
fn schnappschuss_ueberlebt_neustart() {
    let v = Verkehr::default();
    fahre(&v, "a", "f1", 8.0, T0);
    fahre(&v, "a", "f2", 8.0, T0);
    let m = melde(&v, "accident", T0);
    let text = serde_json::to_string(&v.schnappschuss()).unwrap();
    let w = Verkehr::default();
    let (nm, nk) = w.laden(&serde_json::from_str(&text).unwrap(), T0 + 1000);
    assert_eq!((nm, nk), (1, 1));
    assert_eq!(w.staus(T0 + 1000).len(), 1);
    assert_eq!(w.meldungen(T0 + 1000)[0].id, m.id);
    // zu alte Messungen werden beim Laden verworfen, Müll wird übersprungen
    let x = Verkehr::default();
    assert_eq!(x.laden(&serde_json::from_str(&text).unwrap(), T0 + 31 * 60_000).1, 0);
    assert_eq!(
        x.laden(
            &serde_json::json!({"meldungen": [1, "x"], "kanten": [{"way": "a"}]}),
            T0
        ),
        (0, 0)
    );
}
