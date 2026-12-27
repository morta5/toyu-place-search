//! `/locate`: ungefährer Standort aus einer IP-Datenbank auf dem eigenen Rechner.

mod gemeinsam;

use gemeinsam::{anfrage_ueber, anfrage_von, testapp, testapp_mit_standort};

/// Kleinste gültige MMDB: ein Knoten, beide Zweige zeigen auf denselben Eintrag (jede Adresse passt).
fn mmdb() -> Vec<u8> {
    fn text(aus: &mut Vec<u8>, t: &str) {
        aus.push((2 << 5) | t.len() as u8);
        aus.extend(t.bytes());
    }
    fn karte(aus: &mut Vec<u8>, n: u8) {
        aus.push((7 << 5) | n);
    }
    fn zahl(aus: &mut Vec<u8>, typ: u8, wert: u16) {
        // 5 = uint16, 6 = uint32
        aus.push((typ << 5) | 2);
        aus.extend(wert.to_be_bytes());
    }
    let mut d = Vec::new();
    karte(&mut d, 2);
    text(&mut d, "city");
    karte(&mut d, 1);
    text(&mut d, "names");
    karte(&mut d, 2);
    text(&mut d, "de");
    text(&mut d, "Neumünster");
    text(&mut d, "en");
    text(&mut d, "Neumuenster");
    text(&mut d, "location");
    karte(&mut d, 2);
    for (name, wert) in [("latitude", 54.07395_f64), ("longitude", 9.98449)] {
        text(&mut d, name);
        d.push((3 << 5) | 8);
        d.extend(wert.to_be_bytes());
    }
    // Baum: 1 Knoten, 24 Bit je Zweig; Datenverweis = Knotenzahl + 16 + Versatz
    let mut aus = vec![0, 0, 17, 0, 0, 17];
    aus.extend([0u8; 16]);
    aus.extend(d);
    aus.extend(b"\xab\xcd\xefMaxMind.com");
    karte(&mut aus, 9);
    text(&mut aus, "node_count");
    zahl(&mut aus, 6, 1);
    text(&mut aus, "record_size");
    zahl(&mut aus, 5, 24);
    text(&mut aus, "ip_version");
    zahl(&mut aus, 5, 6);
    text(&mut aus, "database_type");
    text(&mut aus, "DBIP-City-Lite");
    text(&mut aus, "binary_format_major_version");
    zahl(&mut aus, 5, 2);
    text(&mut aus, "binary_format_minor_version");
    zahl(&mut aus, 5, 0);
    text(&mut aus, "build_epoch");
    aus.extend([0x02, 0x02, 0x00, 0x01]); // uint64 (erweiterter Typ)
    text(&mut aus, "languages");
    aus.extend([0x00, 0x04]); // leeres Feld
    text(&mut aus, "description");
    karte(&mut aus, 0);
    aus
}

#[tokio::test]
async fn standort_aus_der_ip_gerundet_und_nicht_gespeichert() {
    let ordner = tempfile::tempdir().unwrap();
    let datei = ordner.path().join("ip.mmdb");
    std::fs::write(&datei, mmdb()).unwrap();
    let app = testapp_mit_standort(datei);
    let (s, kopf, v) = anfrage_von(&app, "/locate", "203.0.113.7").await;
    assert_eq!(s, 200);
    assert_eq!(kopf.get("cache-control").unwrap(), "no-store");
    assert_eq!(
        v,
        serde_json::json!({"source": "ip", "latitude": 54.07, "longitude": 9.98, "city": "Neumünster"})
    );
    let (_, _, v) = anfrage_von(&app, "/locate?lang=en", "2001:db8::1").await;
    assert_eq!(v["city"], "Neumuenster");
}

#[tokio::test]
async fn ohne_datenbank_oder_mit_unbrauchbarer_adresse_kein_standort() {
    let (s, _, v) = anfrage_von(&testapp(), "/locate", "203.0.113.7").await;
    assert_eq!((s.as_u16(), v), (200, serde_json::json!({"source": null})));
    let app = testapp_mit_standort("/gibt/es/nicht.mmdb".into());
    let (_, _, v) = anfrage_von(&app, "/locate", "203.0.113.7").await;
    assert_eq!(v["source"], serde_json::Value::Null);
}

#[tokio::test]
async fn kopfzeile_gilt_nur_vom_eigenen_proxy() {
    let ordner = tempfile::tempdir().unwrap();
    let datei = ordner.path().join("ip.mmdb");
    std::fs::write(&datei, mmdb()).unwrap();
    let app = testapp_mit_standort(datei);
    // Öffentliche Gegenstelle: Ihr Kopf wird ignoriert, sonst gäbe es zu „keine-ip“ keinen Standort.
    let (_, _, direkt) = anfrage_ueber(&app, "/locate?lang=en", "203.0.113.9", "keine-ip").await;
    assert_eq!(direkt["city"], "Neumuenster");
    // Vom eigenen Proxy zählt der Kopf.
    let (_, _, proxy) = anfrage_ueber(&app, "/locate", "10.244.0.5", "keine-ip").await;
    assert_eq!(proxy["source"], serde_json::Value::Null);
}
