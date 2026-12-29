//! Eine hängende oder abbrechende Valhalla-Kopie darf keine 503 erzeugen, solange eine andere antwortet.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use geo_routing::{Modus, RouteFehler, Valhalla};

const PUNKTE: [(f64, f64); 2] = [(54.32, 10.13), (54.07, 9.98)];

/// Liest die Anfrage ganz: ungelesene Reste ließen das Schließen sonst als Abbruch beim Aufrufer ankommen.
fn anfrage_lesen(s: &mut TcpStream) {
    let mut r = BufReader::new(s);
    let (mut zeile, mut laenge) = (String::new(), 0);
    while r.read_line(&mut zeile).unwrap_or(0) > 2 {
        if let Some(w) = zeile.to_ascii_lowercase().strip_prefix("content-length:") {
            laenge = w.trim().parse().unwrap_or(0);
        }
        zeile.clear();
    }
    let _ = r.read_exact(&mut vec![0; laenge]);
}

/// Nimmt Verbindungen der Reihe nach an: `None` lässt sie bis zum Zeitablauf hängen, sonst antwortet sie.
fn server(antworten: Vec<Option<(u16, &'static str)>>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    thread::spawn(move || {
        for antwort in antworten {
            let (mut s, _) = l.accept().unwrap();
            thread::spawn(move || {
                anfrage_lesen(&mut s);
                match antwort {
                    None => thread::sleep(Duration::from_secs(5)),
                    Some((status, koerper)) => {
                        let _ = write!(
                            s,
                            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{koerper}",
                            koerper.len()
                        );
                    }
                }
            });
        }
    });
    url
}

const OK: &str = r#"{"code":"Ok","routes":[{"geometry":""}]}"#;

#[test]
fn haengende_kopie_wird_einmal_neu_versucht() {
    let v = Valhalla::neu(&server(vec![None, Some((200, OK))]), "taxi", 300);
    assert!(v.route(&PUNKTE, "de", Modus::MitVerkehr).is_ok());
}

#[test]
fn fehler_des_servers_wird_einmal_neu_versucht() {
    let v = Valhalla::neu(&server(vec![Some((503, "{}")), Some((200, OK))]), "taxi", 300);
    assert!(v.route(&PUNKTE, "de", Modus::MitVerkehr).is_ok());
}

#[test]
fn nach_zwei_fehlschlaegen_bleibt_es_bei_nicht_erreichbar() {
    let v = Valhalla::neu(&server(vec![None, None, Some((200, OK))]), "taxi", 300);
    assert!(matches!(
        v.route(&PUNKTE, "de", Modus::MitVerkehr),
        Err(RouteFehler::NichtErreichbar)
    ));
}

#[test]
fn keine_route_wird_nicht_wiederholt() {
    let v = Valhalla::neu(
        &server(vec![Some((400, r#"{"error":"No path"}"#)), Some((200, OK))]),
        "taxi",
        300,
    );
    assert!(matches!(
        v.route(&PUNKTE, "de", Modus::MitVerkehr),
        Err(RouteFehler::KeineRoute(_))
    ));
}
