//! K11 Telemetrie-WebSocket `/telemetry/ws?token=<JWT>` gegen einen echten, lokal gestarteten Dienst.

mod gemeinsam;
use futures_util::{SinkExt, StreamExt};
use geo_auth::jwt::stelle_jwt_aus;
use serde_json::{json, Value};
use std::time::Duration;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{protocol::frame::coding::CloseCode, Message},
};

const GEHEIM: &str = "telemetrie-testschluessel-0123456789";

struct Lauf {
    adresse: String,
    state: std::sync::Arc<geo_api::AppState>,
    _dir: tempfile::TempDir,
}

async fn starte(mit_schluessel: bool) -> Lauf {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::teststadt_bauen(dir.path()).unwrap();
    let index = geo_index::Index::open(&dir.path().join("index")).unwrap();
    let mut state = geo_api::AppState::neu(index, geo_auth::Auth::aus(), None, vec![]);
    if mit_schluessel {
        state = state.mit_jwt(GEHEIM);
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let adresse = l.local_addr().unwrap().to_string();
    let app = geo_api::app(state.clone());
    tokio::spawn(async move {
        axum::serve(l, app.into_make_service_with_connect_info::<std::net::SocketAddr>())
            .await
            .unwrap()
    });
    Lauf {
        adresse,
        state,
        _dir: dir,
    }
}

fn token(sub: &str, tenant: &str) -> String {
    stelle_jwt_aus(&json!({"sub": sub, "tenant": tenant}), GEHEIM.as_bytes())
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn verbinde(l: &Lauf, token: &str) -> Ws {
    connect_async(format!("ws://{}/telemetry/ws?token={token}", l.adresse))
        .await
        .unwrap()
        .0
}

async fn lies(ws: &mut Ws) -> Option<Value> {
    match tokio::time::timeout(Duration::from_millis(400), ws.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str(t.as_str()).ok(),
        _ => None,
    }
}

async fn schliessgrund(ws: &mut Ws) -> Option<CloseCode> {
    loop {
        match tokio::time::timeout(Duration::from_secs(2), ws.next()).await {
            Ok(Some(Ok(Message::Close(Some(f))))) => return Some(f.code),
            Ok(Some(Ok(_))) => continue,
            _ => return None,
        }
    }
}

#[tokio::test]
async fn k11_gueltiges_token_liefert_nur_eindeutige_tempolimits() {
    let l = starte(true).await;
    let mut ws = verbinde(&l, &token("fahrer-1", "m")).await;
    ws.send(Message::text("54.3150,10.1400,40.0,0,1717203600"))
        .await
        .unwrap();
    assert_eq!(
        lies(&mut ws).await.unwrap(),
        json!({"speed_limit": 30}),
        "Bahnhofstraße hat maxspeed 30"
    );
    // Hauptstraße ohne maxspeed-Tag: kein Limit geraten; die App soll das alte aber nicht weiter anzeigen (einmal 0)
    ws.send(Message::text("54.3200,10.1250,40.0,90,1717203601"))
        .await
        .unwrap();
    assert_eq!(lies(&mut ws).await.unwrap(), json!({"speed_limit": 0}));
    ws.send(Message::text("54.3200,10.1251,40.0,90,1717203601"))
        .await
        .unwrap();
    assert!(lies(&mut ws).await.is_none());
    // oneway=-1 mit maxspeed:forward 30 / :backward 50: in erlaubter Richtung (nach Westen) 50, gegen die Einbahn keine Antwort
    ws.send(Message::text("54.3150,10.1500,30.0,270,1717203602"))
        .await
        .unwrap();
    assert_eq!(lies(&mut ws).await.unwrap(), json!({"speed_limit": 50}));
    ws.send(Message::text("54.3150,10.1500,30.0,90,1717203603"))
        .await
        .unwrap();
    assert!(lies(&mut ws).await.is_none(), "gegen die Einbahn");
}

#[tokio::test]
async fn k11_ungueltige_token_werden_mit_policy_violation_geschlossen() {
    let l = starte(true).await;
    let abgelaufen = stelle_jwt_aus(&json!({"sub": "x", "exp": 5}), GEHEIM.as_bytes());
    let falscher_schluessel = stelle_jwt_aus(&json!({"sub": "x"}), b"ein-ganz-anderer-schluessel-99");
    let ohne_subjekt = stelle_jwt_aus(&json!({"name": "x"}), GEHEIM.as_bytes());
    let alg_none = format!(
        "{}.{}.",
        geo_auth::jwt::base64url_kodieren(br#"{"alg":"none"}"#),
        geo_auth::jwt::base64url_kodieren(br#"{"sub":"x"}"#)
    );
    for t in [
        abgelaufen,
        falscher_schluessel,
        ohne_subjekt,
        alg_none,
        "muell".into(),
        String::new(),
    ] {
        let mut ws = verbinde(&l, &t).await;
        assert_eq!(schliessgrund(&mut ws).await, Some(CloseCode::Policy), "Token {t:?}");
    }
    // ganz ohne Token
    let (mut ws, _) = connect_async(format!("ws://{}/telemetry/ws", l.adresse)).await.unwrap();
    assert_eq!(schliessgrund(&mut ws).await, Some(CloseCode::Policy));
}

#[tokio::test]
async fn k11_ohne_konfigurierten_schluessel_gibt_es_keinen_rueckfall() {
    let l = starte(false).await;
    // das Token des Altdienstes mit dem Standardschlüssel "default_secret_key" darf nichts öffnen
    let t = stelle_jwt_aus(&json!({"sub": "x"}), b"default_secret_key");
    let fehler = connect_async(format!("ws://{}/telemetry/ws?token={t}", l.adresse))
        .await
        .unwrap_err();
    assert!(format!("{fehler}").contains("503"), "{fehler}");
}

#[tokio::test]
async fn k11_warnung_vor_meldung_einmal_nur_in_fahrtrichtung() {
    let l = starte(true).await;
    let m = l.state.verkehr().melden(
        500,
        "Hauptstraße",
        54.3200,
        10.1350,
        "accident",
        90.0,
        geo_api::jetzt_ms(),
    );
    let mut ws = verbinde(&l, &token("fahrer-1", "m")).await;
    ws.send(Message::text("54.3200,10.1320,30.0,90,1")).await.unwrap();
    // Hauptstraße ohne Tempolimit-Tag: nur die Warnung, kein speed_limit
    let w = lies(&mut ws).await.unwrap();
    assert_eq!(w["type"], "incident_warning");
    let i = &w["incident"];
    assert_eq!(
        (
            i["id"].as_str(),
            i["edge_id"].clone(),
            i["type"].clone(),
            i["bearing"].clone()
        ),
        (Some(m.id.as_str()), 500.into(), "accident".into(), 90.0.into())
    );
    for feld in ["latitude", "longitude", "reported_at"] {
        assert!(i.get(feld).is_some(), "{feld}");
    }
    ws.send(Message::text("54.3200,10.1325,30.0,90,2")).await.unwrap();
    assert!(lies(&mut ws).await.is_none(), "nur einmal je Meldung");
    // Gegenrichtung und anderer Mandant: keine Warnung
    let mut weg = verbinde(&l, &token("fahrer-2", "m")).await;
    weg.send(Message::text("54.3200,10.1320,30.0,270,1")).await.unwrap();
    assert!(lies(&mut weg).await.is_none());
    let mut fremd = verbinde(&l, &token("fahrer-3", "anderer-mandant")).await;
    fremd.send(Message::text("54.3200,10.1320,30.0,90,1")).await.unwrap();
    // Meldungen sind global: auch ein Fahrer eines anderen Mandanten wird gewarnt
    assert_eq!(lies(&mut fremd).await.unwrap()["type"], "incident_warning");
}

#[tokio::test]
async fn k11_zwei_fahrer_zweier_mandanten_ergeben_einen_stau_den_alle_sehen() {
    let l = starte(true).await;
    for (fahrer, mandant) in [("f1", "mandant-a"), ("f2", "mandant-b")] {
        let mut ws = verbinde(&l, &token(fahrer, mandant)).await;
        ws.send(Message::text("54.3150,10.1400,8.0,0,1")).await.unwrap();
        assert_eq!(lies(&mut ws).await.unwrap()["speed_limit"], 30);
    }
    let r = reqwest_los(&l, "/traffic/incidents").await;
    let f = r["features"].as_array().unwrap();
    assert_eq!(f.len(), 1, "{r}");
    assert_eq!(f[0]["geometry"]["type"], "LineString");
    let p = &f[0]["properties"];
    assert_eq!(
        (p["edge_id"].clone(), p["severity"].clone(), p["direction"].clone()),
        (501.into(), "heavy".into(), "fwd".into())
    );
    assert!(
        p["congestion_ratio"].as_f64().unwrap() < 0.4 && (p["base_speed"].as_f64().unwrap() - 30.0 / 3.6).abs() < 1e-6,
        "m/s: {p}"
    );
    assert_eq!(p["directed_id"], "501:fwd");
}

/// GET ohne HTTP-Client-Bibliothek (nur Standard-TCP), damit die Tests keine weitere Abhängigkeit brauchen.
async fn reqwest_los(l: &Lauf, pfad: &str) -> Value {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(&l.adresse).await.unwrap();
    s.write_all(format!("GET {pfad} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut roh = String::new();
    s.read_to_string(&mut roh).await.unwrap();
    serde_json::from_str(roh.split("\r\n\r\n").nth(1).unwrap().trim()).unwrap()
}

#[tokio::test]
async fn k11_zu_viele_nachrichten_werden_begrenzt() {
    let l = starte(true).await;
    let mut ws = verbinde(&l, &token("fahrer-1", "m")).await;
    for i in 0..200 {
        ws.send(Message::text(format!("54.3150,10.1400,40.0,0,{i}")))
            .await
            .unwrap();
    }
    let mut antworten = 0;
    while lies(&mut ws).await.is_some() {
        antworten += 1;
    }
    assert!(
        antworten < 100,
        "{antworten} Antworten auf 200 Nachrichten in einem Stoß"
    );
    assert!(antworten >= 10, "{antworten}: der Anfang wird noch bedient");
}
