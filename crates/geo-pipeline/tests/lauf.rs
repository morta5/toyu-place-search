//! Lauf von Anfang bis Ende mit Teststadt-Daten, lokalem Dateiserver statt Internet und Fehlerinjektion.
//! Erwartung bei jedem Fehler: alter Stand aktiv, Verweis unverändert, Protokoll "verworfen", Alarm gesendet.

use geo_core::Land;
use geo_pipeline::{lauf, umschalten::aktives_release, Alarm, LaufEinstellungen, OsmQuelle, ReloadZiel, Schwellen};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

/// Winziger HTTP-Server: antwortet auf jeden Pfad aus `antworten` (Pfad -> (Status, Körper)), alles andere 404.
/// Merkt sich alle Anfragen als "METHODE PFAD\nKopfzeilen\n\nKörper".
struct Server {
    adresse: String,
    anfragen: Arc<Mutex<Vec<String>>>,
}

fn server(antworten: Vec<(&'static str, u16, Vec<u8>)>) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let adresse = format!("http://{}", l.local_addr().unwrap());
    let anfragen = Arc::new(Mutex::new(Vec::new()));
    let a2 = anfragen.clone();
    thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let mut puffer = vec![0u8; 65536];
            let n = s.read(&mut puffer).unwrap_or(0);
            let text = String::from_utf8_lossy(&puffer[..n]).to_string();
            let pfad = text.split_whitespace().nth(1).unwrap_or("/").to_string();
            a2.lock().unwrap().push(text);
            let (status, koerper) = antworten
                .iter()
                .find(|(p, _, _)| *p == pfad)
                .map_or((404, b"nicht da".to_vec()), |(_, s, k)| (*s, k.clone()));
            let kopf = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                koerper.len()
            );
            let _ = s.write_all(kopf.as_bytes());
            let _ = s.write_all(&koerper);
        }
    });
    Server { adresse, anfragen }
}

fn md5_hex(b: &[u8]) -> String {
    format!("{:x}", md5::compute(b))
}

struct Umgebung {
    wurzel: tempfile::TempDir,
    pbf: PathBuf,
    csv: PathBuf,
}

fn umgebung() -> Umgebung {
    let wurzel = tempfile::tempdir().unwrap();
    let pbf = wurzel.path().join("teststadt.osm.pbf");
    let csv = wurzel.path().join("amtlich.csv");
    std::fs::write(&pbf, geo_testkit::teststadt_pbf()).unwrap();
    std::fs::write(&csv, geo_testkit::teststadt_csv()).unwrap();
    Umgebung { wurzel, pbf, csv }
}

fn einstellungen(u: &Umgebung) -> LaufEinstellungen {
    LaufEinstellungen {
        wurzel: u.wurzel.path().join("dienst"),
        osm: OsmQuelle::Datei(u.pbf.clone()),
        laender: vec![],
        amtlich_csv: vec![u.csv.clone()],
        zhv: geo_pipeline::ZhvQuelle::Keine,
        // Teststadt hat 1 Konflikt auf 5 gemeinsame Adressen (20 %): für den Test Schwelle anheben
        schwellen: Schwellen {
            erwartete_laender: vec![Land::SH],
            konflikt_fehler: 0.5,
            ..Default::default()
        },
        rauchtests: serde_json::from_str(
            r#"[{"land":"SH","art":"strasse","strasse":"Hauptstraße","stadt":"Teststadt"},
                {"land":"SH","art":"reverse","lat":54.32012,"lon":10.11005,"stadt":"Teststadt"},
                {"land":"BY","art":"strasse","strasse":"Marienplatz","stadt":"München"}]"#,
        )
        .unwrap(),
        reload: None,
        esri_parallel: 3,
        staging_behalten: false,
        release_id: None,
        min_frei_faktor: 2.0,
        min_frei_bytes: 0,
    }
}

fn warte_kurz() {
    thread::sleep(std::time::Duration::from_millis(1100)); // Release-Kennung hat Sekundenauflösung
}

#[test]
fn guter_lauf_schaltet_um_und_schreibt_protokoll() {
    let u = umgebung();
    let cfg = einstellungen(&u);
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    assert_eq!(aktives_release(&cfg.wurzel).as_deref(), Some(p.release.as_str()));
    assert!(cfg.wurzel.join("aktiv/index/meta.json").is_file());
    assert!(cfg.wurzel.join("aktiv/protokoll.json").is_file());
    assert!(cfg.wurzel.join(format!("protokolle/{}.json", p.release)).is_file());
    let namen: Vec<_> = p.phasen.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(
        namen,
        [
            "platz",
            "osm_holen",
            "amtlich_holen",
            "bauen",
            "pruefen",
            "umschalten",
            "aufraeumen"
        ]
    );
    let r = p.pruefung.unwrap();
    assert!(r.ok && r.pruefungen.iter().any(|x| x.name == "land_nicht_leer_SH"));
    // Quellen mit Prüfsumme im Protokoll
    assert!(p.bau.unwrap().quellen.iter().all(|q| q.sha256.len() == 64));
}

fn schlechter_lauf_laesst_alten_stand(aendere: impl FnOnce(&Umgebung, &mut LaufEinstellungen), erwarte_in_grund: &str) {
    let u = umgebung();
    let mut cfg = einstellungen(&u);
    let ntfy = server(vec![("/geo-alarme", 200, b"ok".to_vec())]);
    let alarm = Alarm::neu(
        Some(format!("{}/geo-alarme", ntfy.adresse)),
        Some("geheim-token-123".into()),
    );
    let gut = lauf(&cfg, &alarm);
    assert_eq!(gut.ergebnis, "aktiv", "{:?}", gut.begruendung);
    let vorher = aktives_release(&cfg.wurzel);
    assert_eq!(ntfy.anfragen.lock().unwrap().len(), 0, "kein Alarm bei Erfolg");
    warte_kurz();
    aendere(&u, &mut cfg);
    let schlecht = lauf(&cfg, &alarm);
    assert_eq!(schlecht.ergebnis, "verworfen");
    assert!(
        schlecht.begruendung.as_deref().unwrap().contains(erwarte_in_grund),
        "Grund: {:?}",
        schlecht.begruendung
    );
    assert_eq!(aktives_release(&cfg.wurzel), vorher, "Verweis unverändert");
    assert!(cfg.wurzel.join("aktiv/index/meta.json").is_file(), "alter Index lesbar");
    assert!(
        !cfg.wurzel.join("releases").join(&schlecht.release).exists(),
        "kein Release des verworfenen Laufs"
    );
    assert!(cfg
        .wurzel
        .join("protokolle")
        .join(format!("{}.json", schlecht.release))
        .is_file());
    let alarme = ntfy.anfragen.lock().unwrap().clone();
    assert_eq!(alarme.len(), 1, "genau ein Alarm");
    let a = &alarme[0];
    assert!(a.starts_with("POST /geo-alarme"), "{a}");
    assert!(
        a.to_lowercase().contains("authorization: bearer geheim-token-123"),
        "Token geht als Kopfzeile"
    );
    assert!(a.to_lowercase().contains("priority: urgent"));
    assert!(
        !schlecht.begruendung.unwrap().contains("geheim-token-123"),
        "kein Geheimnis im Protokoll"
    );
}

#[test]
fn abgeschnittene_pbf() {
    schlechter_lauf_laesst_alten_stand(
        |u, _| {
            let voll = geo_testkit::teststadt_pbf();
            std::fs::write(&u.pbf, &voll[..voll.len() / 3]).unwrap();
        },
        "bauen",
    );
}

#[test]
fn csv_mit_umbenannter_spalte() {
    schlechter_lauf_laesst_alten_stand(
        |u, _| {
            std::fs::write(&u.csv, geo_testkit::teststadt_csv().replacen("hausnummer", "nummer", 1)).unwrap();
        },
        "Standardformat",
    );
}

#[test]
fn leere_amtliche_csv_ist_mengeneinbruch_nicht_fehlerfrei() {
    // Nur Kopfzeile: OSM-Adressen bleiben, aber SH fällt unter die Vergleichsschwelle? Mit Minimaldaten wird nicht verglichen;
    // deshalb erzwingen wir den Fehler über die Mindestmenge.
    schlechter_lauf_laesst_alten_stand(|_, c| c.schwellen.min_adressen = 1_000_000, "mindestmenge_adressen");
}

#[test]
fn fehlende_osm_datei() {
    schlechter_lauf_laesst_alten_stand(|u, _| std::fs::remove_file(&u.pbf).unwrap(), "OSM-Datei");
}

#[test]
fn platte_voll() {
    schlechter_lauf_laesst_alten_stand(|_, c| c.min_frei_bytes = u64::MAX / 2, "zu wenig freier Platz");
}

#[test]
fn rauchtest_rot() {
    schlechter_lauf_laesst_alten_stand(
        |_, c| {
            c.rauchtests = serde_json::from_str(
                r#"[{"land":"SH","art":"strasse","strasse":"Straße die es nicht gibt","stadt":"Teststadt"}]"#,
            )
            .unwrap();
        },
        "rauch_strasse",
    );
}

#[test]
fn erwartetes_land_ohne_adressen() {
    schlechter_lauf_laesst_alten_stand(
        |_, c| c.schwellen.erwartete_laender = vec![Land::BY],
        "land_nicht_leer_BY",
    );
}

#[test]
fn mengeneinbruch_gegenueber_aktivem_stand() {
    schlechter_lauf_laesst_alten_stand(
        |u, c| {
            // alter Stand zählt als "groß genug zum Vergleichen", neuer enthält weniger amtliche Adressen
            c.schwellen.min_alt_fuer_vergleich = 1;
            std::fs::write(
                &u.csv,
                "quelle_id,strasse,hausnummer,plz,ort,gemeinde_schluessel,land,lat,lon,qualitaet\n",
            )
            .unwrap();
        },
        "menge_SH",
    );
}

#[test]
fn reload_meldet_falsches_release_dann_ruecksetzen() {
    let u = umgebung();
    let mut cfg = einstellungen(&u);
    // erster Lauf ohne Dienst
    let gut = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(gut.ergebnis, "aktiv");
    warte_kurz();
    let dienst = server(vec![(
        "/admin/reload",
        200,
        br#"{"release":"gar-nicht-das-neue"}"#.to_vec(),
    )]);
    cfg.reload = Some(ReloadZiel {
        url: format!("{}/admin/reload", dienst.adresse),
        schluessel: Some("adm-key".into()),
    });
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "verworfen");
    assert!(p.begruendung.unwrap().contains("zurückgesetzt"));
    assert_eq!(
        aktives_release(&cfg.wurzel).as_deref(),
        Some(gut.release.as_str()),
        "Rückfall auf alten Stand"
    );
    let a = dienst.anfragen.lock().unwrap().clone();
    assert!(a[0].to_lowercase().contains("authorization: bearer adm-key"));
}

#[test]
fn reload_erfolg_bei_passender_kennung() {
    let u = umgebung();
    let mut cfg = einstellungen(&u);
    cfg.release_id = Some("fest-1".into());
    let dienst = server(vec![("/admin/reload", 200, br#"{"release":"fest-1"}"#.to_vec())]);
    cfg.reload = Some(ReloadZiel {
        url: format!("{}/admin/reload", dienst.adresse),
        schluessel: None,
    });
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    assert_eq!(aktives_release(&cfg.wurzel).as_deref(), Some("fest-1"));
}

#[test]
fn reload_unerreichbar_ohne_vorgaenger_hinterlaesst_keinen_verweis() {
    let u = umgebung();
    let mut cfg = einstellungen(&u);
    let dienst = server(vec![]); // antwortet 404
    cfg.reload = Some(ReloadZiel {
        url: format!("{}/admin/reload", dienst.adresse),
        schluessel: None,
    });
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "verworfen");
    assert_eq!(aktives_release(&cfg.wurzel), None);
    assert!(
        !cfg.wurzel.join("aktiv").exists() && cfg.wurzel.join("aktiv").symlink_metadata().is_err(),
        "kein hängender Verweis"
    );
}

#[test]
fn download_pruefsumme_und_laenge() {
    let inhalt = geo_testkit::teststadt_pbf();
    let s = server(vec![
        ("/gut.pbf", 200, inhalt.clone()),
        (
            "/gut.pbf.md5",
            200,
            format!("{}  gut.pbf\n", md5_hex(&inhalt)).into_bytes(),
        ),
        ("/schlecht.pbf", 200, inhalt.clone()),
        (
            "/schlecht.pbf.md5",
            200,
            b"00000000000000000000000000000000  schlecht.pbf\n".to_vec(),
        ),
    ]);
    let d = tempfile::tempdir().unwrap();
    let ziel = d.path().join("x.pbf");
    let md5 = geo_pipeline::holen::hole_md5(&format!("{}/gut.pbf", s.adresse));
    assert_eq!(
        geo_pipeline::holen::lade(&format!("{}/gut.pbf", s.adresse), &ziel, md5.as_deref()).unwrap(),
        inhalt.len() as u64
    );
    assert!(ziel.is_file());
    let ziel2 = d.path().join("y.pbf");
    let md5 = geo_pipeline::holen::hole_md5(&format!("{}/schlecht.pbf", s.adresse));
    let e = geo_pipeline::holen::lade(&format!("{}/schlecht.pbf", s.adresse), &ziel2, md5.as_deref()).unwrap_err();
    assert!(format!("{e}").contains("Prüfsumme"));
    assert!(!ziel2.exists(), "keine halbe Datei am Zielpfad");
    assert_eq!(
        geo_pipeline::holen::hole_md5(&format!("{}/gibtsnicht.pbf", s.adresse)),
        None
    );
}

#[test]
fn ntfy_nicht_erreichbar_ist_nicht_fatal_und_ohne_url_nur_journal() {
    assert!(!Alarm::neu(None, None).melde(geo_pipeline::Stufe::Fehler, "t", "x"));
    assert!(
        !Alarm::neu(Some("http://127.0.0.1:1/x".into()), Some("tok".into())).melde(
            geo_pipeline::Stufe::Fehler,
            "t",
            "x"
        )
    );
}

#[test]
fn standard_rauchtests_sind_lesbar_und_bezeichnen_laender() {
    let t = geo_pipeline::standard_rauchtests();
    assert!(
        t.len() >= 6
            && t.iter()
                .all(|x| x.land.is_some() && geo_core::Land::aus_kuerzel(x.land.as_deref().unwrap()).is_some())
    );
}

#[test]
fn waechter_meldet_ausbleibenden_lauf_ueber_ntfy_und_schweigt_bei_frischem() {
    let u = umgebung();
    let cfg = einstellungen(&u);
    let ntfy = server(vec![("/thema", 200, b"ok".to_vec())]);
    let alarm = Alarm::neu(Some(format!("{}/thema", ntfy.adresse)), None);
    // noch nie ein Lauf: Alarm
    assert!(!geo_pipeline::wache::wache(
        &cfg.wurzel,
        geo_pipeline::lauf::jetzt_unix(),
        36 * 3600,
        &alarm
    ));
    assert_eq!(ntfy.anfragen.lock().unwrap().len(), 1);
    // erfolgreicher Lauf: frisch, kein weiterer Alarm
    assert_eq!(lauf(&cfg, &Alarm::neu(None, None)).ergebnis, "aktiv");
    assert!(geo_pipeline::wache::wache(
        &cfg.wurzel,
        geo_pipeline::lauf::jetzt_unix(),
        36 * 3600,
        &alarm
    ));
    assert_eq!(ntfy.anfragen.lock().unwrap().len(), 1);
    // 37 Stunden später: Alarm mit Priorität urgent
    let spaeter = geo_pipeline::lauf::jetzt_unix() + 37 * 3600;
    assert!(!geo_pipeline::wache::wache(&cfg.wurzel, spaeter, 36 * 3600, &alarm));
    let a = ntfy.anfragen.lock().unwrap().clone();
    assert_eq!(a.len(), 2);
    assert!(a[1].to_lowercase().contains("priority: urgent") && a[1].contains("kein erfolgreicher Lauf"));
}

#[test]
fn bau_je_land_laedt_je_land_eine_datei_und_baut_zusammen() {
    let u = umgebung();
    let pbf = geo_testkit::teststadt_pbf();
    let md5 = md5_hex(&pbf);
    let s = server(vec![
        ("/schleswig-holstein-latest.osm.pbf", 200, pbf),
        (
            "/schleswig-holstein-latest.osm.pbf.md5",
            200,
            format!("{md5}  x\n").into_bytes(),
        ),
    ]);
    let mut cfg = einstellungen(&u);
    cfg.amtlich_csv = vec![];
    cfg.osm = OsmQuelle::JeLand {
        basis: s.adresse.clone(),
        laender: vec![Land::SH],
    };
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    let namen: Vec<_> = p.phasen.iter().map(|x| x.name.as_str()).collect();
    assert!(namen.contains(&"osm_holen") && namen.contains(&"bauen"));
    let bau = p.bau.unwrap();
    assert!(bau.meta.adressen > 0 && bau.ram_je_phase_mb.iter().any(|(n, _)| n == "land_SH"));
    // falsche Prüfsumme bei einem Land: Lauf verworfen, alter Stand bleibt
    let s2 = server(vec![
        ("/schleswig-holstein-latest.osm.pbf", 200, geo_testkit::teststadt_pbf()),
        (
            "/schleswig-holstein-latest.osm.pbf.md5",
            200,
            b"00000000000000000000000000000000  x\n".to_vec(),
        ),
    ]);
    cfg.osm = OsmQuelle::JeLand {
        basis: s2.adresse,
        laender: vec![Land::SH],
    };
    warte_kurz();
    let vorher = aktives_release(&cfg.wurzel);
    let q = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(q.ergebnis, "verworfen");
    assert!(q.begruendung.unwrap().contains("Prüfsumme"));
    assert_eq!(aktives_release(&cfg.wurzel), vorher);
}

// ---------- Haltestellen (zHV) und Orte von Interesse ----------

fn zhv_zip() -> Vec<u8> {
    let mut puffer = std::io::Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(&mut puffer);
    z.start_file(
        "zHV_aktuell_csv.2026-11-23.csv",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    z.write_all(geo_testkit::kiel_zhv_csv().as_bytes()).unwrap();
    z.finish().unwrap();
    puffer.into_inner()
}

fn kiel_umgebung() -> Umgebung {
    let u = umgebung();
    std::fs::write(&u.pbf, geo_testkit::kiel_pbf()).unwrap();
    u
}

fn kiel_einstellungen(u: &Umgebung) -> LaufEinstellungen {
    let mut cfg = einstellungen(u);
    cfg.amtlich_csv = vec![];
    cfg.schwellen = Schwellen {
        min_halte: 5,
        min_pois: 10,
        ..Default::default()
    };
    cfg.rauchtests = serde_json::from_str(
        r#"[{"land":"SH","art":"halt","strasse":"Kiel Hbf","stadt":"Kiel","lat":54.3155,"lon":10.1307},
            {"land":"SH","art":"poi","strasse":"Penny","stadt":"Kiel","lat":54.3155,"lon":10.1307}]"#,
    )
    .unwrap();
    cfg
}

#[test]
fn lauf_mit_zhv_datei_baut_haltestellen_und_pois_und_prueft_sie() {
    let u = kiel_umgebung();
    let zhv = u.wurzel.path().join("zHV.zip");
    std::fs::write(&zhv, zhv_zip()).unwrap();
    let mut cfg = kiel_einstellungen(&u);
    cfg.zhv = geo_pipeline::ZhvQuelle::Datei(zhv);
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    let namen: Vec<_> = p.phasen.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(
        namen,
        [
            "platz",
            "osm_holen",
            "amtlich_holen",
            "zhv_holen",
            "bauen",
            "pruefen",
            "umschalten",
            "aufraeumen"
        ]
    );
    let bau = p.bau.unwrap();
    assert_eq!((bau.ziele.halte, bau.ziele.pois), (8, 14));
    assert!(bau
        .quellen
        .iter()
        .any(|q| q.name.starts_with("zhv:") && q.sha256.len() == 64));
    let r = p.pruefung.unwrap();
    for n in [
        "mindestmenge_halte",
        "mindestmenge_pois",
        "rauch_halt_SH_kielhbf",
        "rauch_poi_SH_penny",
    ] {
        assert!(
            r.pruefungen.iter().any(|x| x.name == n && x.ok),
            "{n} fehlt oder rot: {:?}",
            r.pruefungen
        );
    }
}

#[test]
fn zhv_per_url_neueste_datei_nur_bei_aenderung_und_rueckfall_auf_letzte_fassung() {
    let u = kiel_umgebung();
    let vor_drei_tagen = &geo_pipeline::lauf::zeit_kennung(geo_pipeline::lauf::jetzt_unix() - 3 * 86_400)[..8];
    let pfad: &'static str = Box::leak(format!("/{vor_drei_tagen}_zHV_gesamt.zip").into_boxed_str());
    let s = server(vec![(pfad, 200, zhv_zip())]);
    let mut cfg = kiel_einstellungen(&u);
    cfg.zhv = geo_pipeline::ZhvQuelle::Url {
        basis: s.adresse.clone(),
        rueckblick_tage: 7,
    };
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    assert_eq!(p.bau.as_ref().unwrap().ziele.halte, 8);
    let gets = |s: &Server| {
        s.anfragen
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.starts_with("GET"))
            .count()
    };
    assert_eq!(gets(&s), 1, "eine Datei geladen");
    // zweiter Lauf: Datei unverändert (gleicher Name und gleiche Länge) -> nur HEAD-Anfragen, kein erneuter Abruf
    warte_kurz();
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    assert_eq!(gets(&s), 1, "unverändert: nicht erneut geladen");
    // Quelle nicht erreichbar: letzte gültige Fassung wird benutzt, Teilausfall im Protokoll
    warte_kurz();
    cfg.zhv = geo_pipeline::ZhvQuelle::Url {
        basis: "http://127.0.0.1:1".into(),
        rueckblick_tage: 2,
    };
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    assert!(
        p.teilausfaelle.iter().any(|t| t.contains("letzte gültige Fassung")),
        "{:?}",
        p.teilausfaelle
    );
    assert_eq!(p.bau.unwrap().ziele.halte, 8);
}

#[test]
fn zhv_nicht_abrufbar_und_keine_fruehere_fassung_verwirft_den_lauf_wegen_der_mindestmenge() {
    let u = kiel_umgebung();
    let mut cfg = kiel_einstellungen(&u);
    cfg.zhv = geo_pipeline::ZhvQuelle::Url {
        basis: "http://127.0.0.1:1".into(),
        rueckblick_tage: 1,
    };
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "verworfen");
    assert!(
        p.begruendung.as_deref().unwrap().contains("mindestmenge_halte"),
        "{:?}",
        p.begruendung
    );
    assert!(p.teilausfaelle.iter().any(|t| t.contains("keine Haltestellen")));
}

/// Index mit nur Haltestellen (n Stück) und ohne Straßen: genug für den Mengenvergleich der Prüfung.
fn index_mit_haltestellen(dir: &std::path::Path, n: usize) -> PathBuf {
    let halte = (0..n)
        .map(|i| geo_core::Ziel {
            art: geo_core::ZielArt::Halt,
            name: format!("Halt {i:05}"),
            marke: None,
            kategorie: geo_core::Kategorie::Verkehr,
            unterart: "haltestelle".into(),
            adresse: None,
            plz: None,
            ort: Some("Kiel".into()),
            lat: 54.0 + i as f64 * 0.0001,
            lon: 10.0,
            land: Some(Land::SH),
            stop_id: Some(format!("de:01002:{i}")),
            staat: 0,
        })
        .collect();
    let b = geo_merge::Bestand {
        strassen: vec![],
        adressen: vec![],
        abschnitte: vec![],
        ziele: halte,
        protokoll: Default::default(),
    };
    geo_index::schreibe(&b, dir, Default::default()).unwrap();
    dir.to_path_buf()
}

#[test]
fn einbruch_der_haltestellen_gegenueber_dem_aktiven_stand_ist_rot_kleine_schwankung_nicht() {
    let d = tempfile::tempdir().unwrap();
    let alt = index_mit_haltestellen(&d.path().join("alt"), 150);
    let pruefe = |n: usize| {
        let neu = index_mit_haltestellen(&d.path().join(format!("neu{n}")), n);
        let b = geo_pipeline::pruefe(&neu, Some(&alt), &Schwellen::default(), &[], None);
        b.pruefungen.into_iter().find(|p| p.name == "menge_halte").unwrap()
    };
    assert!(pruefe(145).ok, "3 % weniger ist in Ordnung");
    assert!(pruefe(160).ok);
    let schlecht = pruefe(100);
    assert!(!schlecht.ok, "ein Drittel weniger Haltestellen: {schlecht:?}");
    assert!(schlecht.ist.contains("-33"), "{}", schlecht.ist);
}

#[test]
fn geladene_auszuege_bleiben_nicht_im_release_liegen() {
    let u = umgebung();
    let inhalt = geo_testkit::teststadt_pbf();
    let md5 = format!("{}  x.pbf\n", md5_hex(&inhalt));
    let s = server(vec![("/x.pbf", 200, inhalt), ("/x.pbf.md5", 200, md5.into_bytes())]);
    let mut c = einstellungen(&u);
    c.osm = OsmQuelle::Url(format!("{}/x.pbf", s.adresse));
    let p = lauf(&c, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    let release = c.wurzel.join("releases").join(&p.release);
    assert!(release.join("index").is_dir() && release.join("protokoll.json").is_file());
    assert!(
        !release.join("osm.pbf").exists(),
        "Downloads gehören nicht in den behaltenen Stand"
    );
}

/// Ein fertiger Stand, wie er von außen nach `releases/<id>` kopiert wird.
fn kopierter_stand(wurzel: &std::path::Path, id: &str) {
    geo_bau::teststadt_bauen(&wurzel.join("releases").join(id)).unwrap();
}

#[test]
fn uebernehmen_prueft_den_kopierten_stand_und_schaltet_um() {
    let d = tempfile::tempdir().unwrap();
    for id in ["20261201T000000Z", "20261202T000000Z", "20261203T000000Z"] {
        kopierter_stand(d.path(), id);
        geo_pipeline::uebernehmen(d.path(), id, None).unwrap();
    }
    assert_eq!(aktives_release(d.path()).as_deref(), Some("20261203T000000Z"));
    assert_eq!(
        geo_pipeline::umschalten::alle_releases(d.path()),
        ["20261202T000000Z", "20261203T000000Z"],
        "im Dienst bleiben zwei Stände"
    );
}

#[test]
fn uebernehmen_eines_kaputten_standes_laesst_den_alten_aktiv() {
    let d = tempfile::tempdir().unwrap();
    kopierter_stand(d.path(), "20261201T000000Z");
    geo_pipeline::uebernehmen(d.path(), "20261201T000000Z", None).unwrap();
    kopierter_stand(d.path(), "20261202T000000Z");
    let tab = d.path().join("releases/20261202T000000Z/index/adressen.tab");
    std::fs::write(&tab, b"abgeschnitten").unwrap();
    assert!(geo_pipeline::uebernehmen(d.path(), "20261202T000000Z", None).is_err());
    assert_eq!(aktives_release(d.path()).as_deref(), Some("20261201T000000Z"));
    assert!(
        !d.path().join("releases/20261202T000000Z").exists(),
        "kaputter Stand wird gelöscht"
    );
}

#[test]
fn uebernehmen_setzt_zurueck_wenn_der_dienst_den_stand_nicht_meldet() {
    let d = tempfile::tempdir().unwrap();
    kopierter_stand(d.path(), "20261201T000000Z");
    geo_pipeline::uebernehmen(d.path(), "20261201T000000Z", None).unwrap();
    kopierter_stand(d.path(), "20261202T000000Z");
    let s = server(vec![("/admin/reload", 200, br#"{"release":"anderer"}"#.to_vec())]);
    let ziel = ReloadZiel {
        url: format!("{}/admin/reload", s.adresse),
        schluessel: None,
    };
    assert!(geo_pipeline::uebernehmen(d.path(), "20261202T000000Z", Some(&ziel)).is_err());
    assert_eq!(aktives_release(d.path()).as_deref(), Some("20261201T000000Z"));
}

#[test]
fn waechter_am_dienst_meldet_veralteten_und_unerreichbaren_stand() {
    let alarm = Alarm::neu(None, None);
    let antwort = |alter: u64| format!(r#"{{"status":"bereit","alter_sekunden":{alter},"release":"r"}}"#).into_bytes();
    let frisch = server(vec![("/health/ready", 200, antwort(3600))]);
    assert!(geo_pipeline::wache::wache_dienst(
        &[format!("{}/health/ready", frisch.adresse)],
        36 * 3600,
        &alarm
    ));
    let alt = server(vec![("/health/ready", 200, antwort(40 * 3600))]);
    assert!(!geo_pipeline::wache::wache_dienst(
        &[format!("{}/health/ready", alt.adresse)],
        36 * 3600,
        &alarm
    ));
    assert!(!geo_pipeline::wache::wache_dienst(
        &["http://127.0.0.1:1/health/ready".into()],
        36 * 3600,
        &alarm
    ));
}

#[test]
fn laenderauszuege_aus_einem_verzeichnis_statt_eines_zweiten_downloads() {
    let u = umgebung();
    let spiegel = tempfile::tempdir().unwrap();
    let datei = spiegel.path().join("schleswig-holstein.osm.pbf");
    std::fs::write(&datei, geo_testkit::teststadt_pbf()).unwrap();
    let mut c = einstellungen(&u);
    c.osm = OsmQuelle::JeLand {
        basis: spiegel.path().to_string_lossy().into_owned(),
        laender: vec![Land::SH],
    };
    let p = lauf(&c, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    assert!(datei.is_file(), "der Spiegel bleibt unangetastet");
}

#[test]
fn mehrere_auszuege_werden_geladen_und_in_einen_index_gebaut() {
    let u = umgebung();
    let pbf = std::fs::read(&u.pbf).unwrap();
    let s = server(vec![("/a.osm.pbf", 200, pbf.clone()), ("/b.osm.pbf", 200, pbf)]);
    let mut cfg = einstellungen(&u);
    cfg.osm = OsmQuelle::Mehrere(vec![
        (format!("{}/a.osm.pbf", s.adresse), None),
        (
            format!("{}/b.osm.pbf", s.adresse),
            Some(("XX".into(), "Testland".into())),
        ),
    ]);
    cfg.amtlich_csv = vec![];
    cfg.schwellen = Schwellen::default();
    cfg.schwellen.erwartete_laender = vec![];
    cfg.rauchtests = vec![];
    let p = lauf(&cfg, &Alarm::neu(None, None));
    assert_eq!(p.ergebnis, "aktiv", "{:?}", p.begruendung);
    let index = geo_index::Index::open(&cfg.wurzel.join("aktiv/index")).unwrap();
    assert!(
        index.meta.staaten.iter().any(|s| s.0 == "XX"),
        "{:?}",
        index.meta.staaten
    );
}
