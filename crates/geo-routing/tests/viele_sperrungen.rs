//! Tausende Sperrungen auf langen Routen: Die Prüfung darf nicht jede Sperrung gegen jeden Punkt rechnen
//! (30.12.2026: 17 000 Sperrungen, Ferngespräche der Route über 15 s, Gateway-Zeitüberschreitung).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use geo_routing::{befaehrt, befahrene, Modus, Sperre, Valhalla};

/// Zufall ohne Abhängigkeit, wiederholbar.
fn zufall(z: &mut u64) -> f64 {
    *z = z
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*z >> 11) as f64 / (1u64 << 53) as f64
}

fn strecke(n: usize) -> Vec<(f64, f64)> {
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            (53.55 - 5.4 * t, 10.0 + 1.56 * t + 0.01 * (t * 40.0).sin())
        })
        .collect()
}

fn sperrungen(linie: &[(f64, f64)], n: usize) -> Vec<Sperre> {
    let mut z = 7;
    (0..n)
        .map(|i| {
            // Jede zehnte liegt nahe an der Strecke, der Rest irgendwo im Land.
            let (lat, lon) = if i % 10 == 0 {
                let p = linie[(zufall(&mut z) * (linie.len() - 1) as f64) as usize];
                (p.0 + (zufall(&mut z) - 0.5) * 4e-4, p.1 + (zufall(&mut z) - 0.5) * 4e-4)
            } else {
                (47.5 + 7.0 * zufall(&mut z), 6.0 + 9.0 * zufall(&mut z))
            };
            let peilung = if i % 3 == 0 { -1.0 } else { 360.0 * zufall(&mut z) };
            Sperre { lat, lon, peilung }
        })
        .collect()
}

#[test]
fn findet_dasselbe_wie_die_pruefung_jeder_einzelnen_sperrung() {
    let linie = strecke(2_000);
    let alle = sperrungen(&linie, 3_000);
    let offen: Vec<&Sperre> = alle.iter().collect();
    let einzeln: Vec<Sperre> = alle.iter().filter(|s| befaehrt(&linie, s)).copied().collect();
    assert!(einzeln.len() > 50);
    assert_eq!(befahrene(&linie, &offen), einzeln);
}

#[test]
fn lange_strecke_mit_vielen_sperrungen_ist_schnell_geprueft() {
    let linie = strecke(30_000);
    let alle = sperrungen(&linie, 20_000);
    let offen: Vec<&Sperre> = alle.iter().collect();
    let start = Instant::now();
    assert!(!befahrene(&linie, &offen).is_empty());
    assert!(start.elapsed().as_secs_f64() < 2.0, "{:?}", start.elapsed());
}

#[test]
fn nicht_umfahrbare_sperrung_wird_nicht_sechsmal_gleich_angefragt() {
    // Valhalla liefert immer dieselbe Strecke, die durch die Sperrung führt.
    let antwort = r#"{"code":"Ok","routes":[{"geometry":"_gjaR_gjaR_ibE_ibE"}]}"#;
    let linie = [(10.0, 10.0), (10.1, 10.1)];
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let anfragen = Arc::new(AtomicUsize::new(0));
    let zahl = anfragen.clone();
    thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            zahl.fetch_add(1, Ordering::SeqCst);
            let mut r = BufReader::new(&mut s);
            let (mut zeile, mut laenge) = (String::new(), 0);
            while r.read_line(&mut zeile).unwrap_or(0) > 2 {
                if let Some(w) = zeile.to_ascii_lowercase().strip_prefix("content-length:") {
                    laenge = w.trim().parse().unwrap_or(0);
                }
                zeile.clear();
            }
            let _ = r.read_exact(&mut vec![0; laenge]);
            let _ = write!(
                s,
                "HTTP/1.1 200 X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{antwort}",
                antwort.len()
            );
        }
    });
    let mitte = Sperre {
        lat: 10.05,
        lon: 10.05,
        peilung: -1.0,
    };
    let v = Valhalla::neu(&url, "taxi", 2_000);
    let route = v.route_um_sperren(&linie, "de", Modus::MitVerkehr, &[mitte]).unwrap();
    assert_eq!(route["warnings"][0], "closure_not_avoidable");
    assert_eq!(anfragen.load(Ordering::SeqCst), 2);
}
