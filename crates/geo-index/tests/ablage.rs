//! Ausgelagerter Bestand (Adressen und Abschnitte auf der Platte) ergibt denselben Index wie der Bestand im Arbeitsspeicher.

use geo_core::{Einbahn, Herkunft, Land};
use geo_index::{schreibe, Ausgelagert, Meta};
use geo_merge::{Abschnitt, Adresse, Bestand, Strasse};
use std::{fs, path::Path};

fn teil(name: &str, ort: &str, land: Land, lat: f64, plz: &str) -> Bestand {
    let adresse = |nr: &str, plz: Option<&str>, herkunft, land| Adresse {
        strasse: 0,
        hausnummer: nr.into(),
        plz: plz.map(Into::into),
        lat,
        lon: 10.0,
        herkunft: Herkunft(herkunft),
        land,
        staat: 0,
    };
    Bestand {
        strassen: vec![Strasse {
            name: name.into(),
            ort: ort.into(),
            plz: Some(plz.into()),
            aliase: vec![format!("{name} alt")],
            lat,
            lon: 10.0,
            land: Some(land),
            staat: 0,
        }],
        adressen: vec![
            adresse("1a", Some(plz), Herkunft::AMTLICH, Some(land)),
            adresse("3", None, Herkunft::OSM, None),
        ],
        abschnitte: vec![Abschnitt {
            strasse: 0,
            way_id: (1 << 40) + 7,
            highway: "residential".into(),
            maxspeed: Some(30),
            maxspeed_vor: None,
            maxspeed_zurueck: Some(50),
            einbahn: Einbahn::Zurueck,
            oeffentlich: true,
            punkte: vec![(lat, 10.0), (lat + 0.002, 10.003)],
        }],
        ziele: vec![],
        protokoll: Default::default(),
    }
}

fn dateien(d: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = fs::read_dir(d)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                fs::read(&p).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

#[test]
fn ausgelagerter_bestand_ergibt_byte_gleichen_index() {
    let t = tempfile::tempdir().unwrap();
    let kiel = || teil("Holstenstraße", "Kiel", Land::SH, 54.32, "24103");
    let hamburg = || teil("Mönckebergstraße", "Hamburg", Land::HH, 53.55, "20095");
    let mut ganz = kiel();
    let mut zweiter = hamburg();
    zweiter.adressen.iter_mut().for_each(|a| a.strasse += 1);
    zweiter.abschnitte.iter_mut().for_each(|a| a.strasse += 1);
    ganz.strassen.extend(zweiter.strassen);
    ganz.adressen.extend(zweiter.adressen);
    ganz.abschnitte.extend(zweiter.abschnitte);
    let im_speicher = schreibe(&ganz, &t.path().join("a"), Meta::default()).unwrap();

    let mut ablage = Ausgelagert::neu(&t.path().join("ablage")).unwrap();
    ablage.anhaengen(kiel()).unwrap();
    ablage.anhaengen(hamburg()).unwrap();
    let ausgelagert = schreibe(&ablage, &t.path().join("b"), Meta::default()).unwrap();

    assert_eq!(im_speicher, ausgelagert);
    assert_eq!((ausgelagert.adressen, ausgelagert.abschnitte), (4, 2));
    assert_eq!(dateien(&t.path().join("a")), dateien(&t.path().join("b")));
    drop(ablage);
    assert!(!t.path().join("ablage").exists(), "Ablage wird wieder gelöscht");
}
