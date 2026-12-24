//! Valhalla-Attrappe für Tests: ein winziger HTTP-Server, der auf `POST /route` die mitgelieferte echte OSRM-Antwort
//! (`daten/valhalla-osrm.json`, aufgenommen von einem lokalen Valhalla mit Schleswig-Holstein-Kacheln, Strecke Teststadt
//! West-Ost, 5,8 km) liefert. Besondere Ziele lösen Fehler aus: Breite 54,9999 = "keine Route" (HTTP 400, Fehlercode 442).

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
};

pub const ANTWORT: &str = include_str!("../daten/valhalla-osrm.json");
pub const KEINE_ROUTE_BREITE: &str = "54.9999";

pub struct Attrappe {
    pub url: String,
    /// alle empfangenen Anfragekörper
    pub koerper: Arc<Mutex<Vec<String>>>,
}

pub fn valhalla_attrappe() -> Attrappe {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let koerper = Arc::new(Mutex::new(Vec::new()));
    let k2 = koerper.clone();
    thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let mut roh = Vec::new();
            let mut puffer = [0u8; 8192];
            let kopf_ende = loop {
                let n = s.read(&mut puffer).unwrap_or(0);
                if n == 0 {
                    break None;
                }
                roh.extend_from_slice(&puffer[..n]);
                if let Some(p) = roh.windows(4).position(|w| w == b"\r\n\r\n") {
                    break Some(p + 4);
                }
            };
            let Some(ende) = kopf_ende else { continue };
            let kopf = String::from_utf8_lossy(&roh[..ende]).to_string();
            let laenge: usize = kopf
                .lines()
                .find_map(|z| {
                    z.to_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse().unwrap_or(0))
                })
                .unwrap_or(0);
            while roh.len() < ende + laenge {
                let n = s.read(&mut puffer).unwrap_or(0);
                if n == 0 {
                    break;
                }
                roh.extend_from_slice(&puffer[..n]);
            }
            let body = String::from_utf8_lossy(&roh[ende..]).to_string();
            k2.lock().unwrap().push(body.clone());
            let (status, antwort) = if kopf.starts_with("POST /route") && !body.contains(KEINE_ROUTE_BREITE) {
                (200, ANTWORT.to_string())
            } else if kopf.starts_with("POST /route") {
                (400, r#"{"error_code":442,"error":"No path could be found for input","status_code":400,"status":"Bad Request"}"#.to_string())
            } else {
                (404, "{}".to_string())
            };
            let kopf = format!("HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", antwort.len());
            let _ = s.write_all(kopf.as_bytes());
            let _ = s.write_all(antwort.as_bytes());
        }
    });
    Attrappe { url, koerper }
}
