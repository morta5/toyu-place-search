//! Startprogramm des Geo-Dienstes. Konfiguration nur über Umgebungsvariablen (siehe docs/04-betrieb.md);
//! Geheimnisse (Pepper, Schlüsseldatei) nie im Repository.

use anyhow::{bail, Context, Result};
use geo_auth::{Auth, Eintrag, Modus};
use std::{collections::HashMap, io::Read, net::SocketAddr, path::PathBuf};

fn umgebung(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn auth_aus_umgebung() -> Result<Auth> {
    let standard = match umgebung("GEO_AUTH_MODE") {
        Some(m) => {
            Modus::parse(&m).with_context(|| format!("GEO_AUTH_MODE ungültig: {m} (aus|beobachten|erzwingen)"))?
        }
        None => Modus::Erzwingen,
    };
    let mut je_bereich = HashMap::new();
    for paar in umgebung("GEO_AUTH_MODES")
        .unwrap_or_default()
        .split(',')
        .filter(|p| !p.trim().is_empty())
    {
        let (b, m) = paar
            .split_once('=')
            .with_context(|| format!("GEO_AUTH_MODES: '{paar}' ist nicht bereich=modus"))?;
        je_bereich.insert(
            b.trim().to_string(),
            Modus::parse(m).with_context(|| format!("GEO_AUTH_MODES: Modus '{m}' ungültig"))?,
        );
    }
    let eintraege: Vec<Eintrag> = match umgebung("GEO_KEYS_FILE") {
        Some(p) => {
            serde_json::from_slice(&std::fs::read(&p).with_context(|| format!("Schlüsseldatei {p} nicht lesbar"))?)
                .context("Schlüsseldatei ist kein gültiges JSON")?
        }
        None => vec![],
    };
    let anonym = umgebung("GEO_ANON_RATE")
        .map_or(Ok(120), |v| v.parse::<u32>())
        .context("GEO_ANON_RATE keine Zahl")?;
    Auth::neu(
        standard,
        je_bereich,
        umgebung("GEO_KEY_PEPPER").unwrap_or_default(),
        eintraege,
        anonym,
    )
    .map_err(|e| anyhow::anyhow!(e.0))
}

fn zufall_hex() -> Result<String> {
    let mut b = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// `geo-dienst key-erzeugen <kennung> <mandant> <recht,recht,...>`: gibt den Schlüssel EINMAL aus und den Eintrag
/// (nur Hash) für die Schlüsseldatei. Der Pepper kommt aus GEO_KEY_PEPPER.
fn key_erzeugen(args: &[String]) -> Result<()> {
    let (id, mandant, rechte, herkuenfte) = match args {
        [i, m, r] => (i, m, r, None),
        [i, m, r, h] => (i, m, r, Some(h)),
        _ => bail!("Aufruf: geo-dienst key-erzeugen <kennung> <mandant> <recht,recht,...> [herkunft,herkunft,...]"),
    };
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || id.is_empty() {
        bail!("Kennung darf nur Buchstaben, Ziffern und '-' enthalten");
    }
    let pepper = umgebung("GEO_KEY_PEPPER").context("GEO_KEY_PEPPER fehlt")?;
    if pepper.len() < 16 {
        bail!("GEO_KEY_PEPPER ist kürzer als 16 Zeichen");
    }
    let rechte: Vec<&str> = rechte.split(',').collect();
    let (klartext, mut eintrag) = geo_auth::neuer_schluessel(id, mandant, &rechte, &zufall_hex()?, &pepper);
    if let Some(h) = herkuenfte {
        eintrag.herkuenfte = h.split(',').map(str::to_string).collect();
    }
    println!("Schlüssel (wird nur jetzt angezeigt): {klartext}");
    println!(
        "Eintrag für die Schlüsseldatei (JSON-Liste):\n{}",
        serde_json::to_string_pretty(&eintrag)?
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("key-erzeugen") {
        return key_erzeugen(&args[1..]);
    }
    let index_pfad = PathBuf::from(
        umgebung("GEO_INDEX").context("GEO_INDEX fehlt (Pfad des aktiven Index, z. B. /daten/aktiv/index)")?,
    );
    let index = geo_index::Index::open(&index_pfad).context("Index nicht ladbar")?;
    let auth = auth_aus_umgebung()?;
    let cors = umgebung("GEO_CORS_ORIGINS")
        .map(|v| v.split(',').map(|o| o.trim().to_string()).collect())
        .unwrap_or_default();
    let offene_rate = umgebung("GEO_OPEN_RATE")
        .map_or(Ok(1200), |v| v.parse::<u32>())
        .context("GEO_OPEN_RATE keine Zahl")?;
    let proxy = umgebung("GEO_TRUST_PROXY").is_some_and(|v| v == "1");
    let bind: SocketAddr = umgebung("GEO_BIND")
        .unwrap_or_else(|| "127.0.0.1:8001".into())
        .parse()
        .context("GEO_BIND ungültig")?;
    let mut state = geo_api::AppState::neu(index, auth, Some(index_pfad), cors)
        .mit_proxy(proxy)
        .mit_offene_rate(offene_rate);
    // Ersatz der alten Adresssuche: ohne `types` nur Straßen (`GEO_AUTOCOMPLETE_ARTEN=street`)
    if let Some(a) = umgebung("GEO_AUTOCOMPLETE_ARTEN") {
        state = state
            .mit_standard_arten(&a)
            .with_context(|| format!("GEO_AUTOCOMPLETE_ARTEN ungültig: {a}"))?;
    }
    // ungefährer Standort für /locate: MMDB-Datei auf diesem Rechner
    if let Some(d) = umgebung("GEO_IP_DB") {
        state = state.mit_ip_datenbank(d.into());
    }
    // alter Name (adresssuche.…): Browser dauerhaft zum neuen umleiten
    if let Some(r) = umgebung("GEO_UMLEITUNG") {
        state = state
            .mit_umleitung(&r)
            .with_context(|| format!("GEO_UMLEITUNG ungültig (alter.host=https://neuer.host): {r}"))?;
    }
    // Routing: Valhalla läuft gekapselt (nur lokal erreichbar); ohne GEO_VALHALLA_URL antwortet /route mit 503
    if let Some(url) = umgebung("GEO_VALHALLA_URL") {
        let costing = umgebung("GEO_VALHALLA_COSTING").unwrap_or_else(|| "taxi".into());
        let timeout = umgebung("GEO_VALHALLA_TIMEOUT_MS")
            .map_or(Ok(5000), |v| v.parse::<u64>())
            .context("GEO_VALHALLA_TIMEOUT_MS keine Zahl")?;
        let gh_distanz = umgebung("GEO_GH_DISTANZ")
            .map_or(Ok(0.0), |v| v.parse::<f64>())
            .context("GEO_GH_DISTANZ keine Zahl")?;
        state = state.mit_routing(geo_routing::Valhalla::neu(&url, &costing, timeout).mit_gh_distanz(gh_distanz));
    }

    // Vollsperrungen des Verkehrsdienstes: jede Route meidet sie
    if let Some(url) = umgebung("GEO_MELDUNGEN_URL") {
        geo_routing::fremdmeldungen::starte_abruf(url);
    }
    if let Some(url) = umgebung("GEO_SPERREN_URL") {
        geo_routing::fremdsperren::starte_abruf(url);
    }

    if umgebung("GEO_MELDEN_OFFEN").as_deref() == Some("1") {
        state = state.mit_offenen_meldungen();
    }

    // Telemetrie: kein Rückfallschlüssel. Ohne GEO_JWT_SECRET (mindestens 16 Zeichen) startet der Dienst nicht,
    // außer die Telemetrie ist ausdrücklich abgeschaltet (GEO_TELEMETRIE=aus; /telemetry/ws antwortet dann 503).
    match umgebung("GEO_JWT_SECRET") {
        Some(k) if k.len() >= 16 => state = state.mit_jwt(&k),
        Some(_) => bail!("GEO_JWT_SECRET ist kürzer als 16 Zeichen"),
        None if umgebung("GEO_TELEMETRIE").as_deref() == Some("aus") => eprintln!("geo-dienst: Telemetrie ist abgeschaltet (GEO_TELEMETRIE=aus)"),
        None => bail!("GEO_JWT_SECRET fehlt (Schlüssel der Fahrer-Token); zum Abschalten der Telemetrie GEO_TELEMETRIE=aus setzen"),
    }
    // Verkehrslage und Meldungen überstehen einen Neustart: Schnappschuss alle 30 Sekunden in GEO_STATE_DIR
    if let Some(dir) = umgebung("GEO_STATE_DIR") {
        let datei = PathBuf::from(dir).join("verkehr.json");
        let (m, k) = state.zustand_laden(&datei);
        eprintln!("geo-dienst: Zustand geladen ({m} Meldungen, {k} Straßenabschnitte)");
        let s = state.clone();
        tokio::spawn(async move {
            let mut takt = tokio::time::interval(std::time::Duration::from_secs(30));
            loop {
                takt.tick().await;
                s.verkehr().aufraeumen(geo_api::jetzt_ms());
                if let Err(e) = s.zustand_speichern(&datei) {
                    eprintln!("geo-dienst: Zustand nicht gespeichert: {e}");
                }
            }
        });
    }

    // SIGHUP lädt den Index neu (wie POST /admin/reload)
    let s = state.clone();
    tokio::spawn(async move {
        let Ok(mut hup) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()) else {
            return;
        };
        while hup.recv().await.is_some() {
            match s.neu_laden() {
                Ok(r) => eprintln!("geo-dienst: Index neu geladen, Release {r}"),
                Err(e) => eprintln!("geo-dienst: Neuladen fehlgeschlagen, alter Stand bleibt: {e:#}"),
            }
        }
    });

    let app = geo_api::app(state).into_make_service_with_connect_info::<SocketAddr>();
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .with_context(|| format!("Port {bind} nicht bindbar"))?;
    eprintln!("geo-dienst: lauscht auf {bind}");
    axum::serve(listener, app).await?;
    Ok(())
}
