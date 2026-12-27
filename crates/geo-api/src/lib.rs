//! HTTP-Schicht des Geo-Dienstes. Die Verträge der Altdienste liegen in `kompat_*`-Modulen (docs/01),
//! Betrieb (Gesundheit, Metriken, Verwaltung) in `betrieb`, Anmeldung und Schutz in `schutz`.

mod alt;
mod betrieb;
mod kompat_adresssuche;
mod kompat_nominatim;
mod kompat_photon;
mod params;
mod route;
mod schutz;
mod standort;
mod suche_json;
mod telemetrie;
mod verkehr_api;
mod web;

use arc_swap_ersatz::Tauschbar;
use axum::{
    http::StatusCode,
    middleware,
    routing::{get, post},
    Json, Router,
};
use geo_auth::Auth;
use geo_index::Index;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{atomic::AtomicU64, Arc},
    time::Instant,
};

/// Austauschbarer Verweis auf den aktiven Index (laufende Anfragen behalten ihren Stand, neue sehen den neuen).
mod arc_swap_ersatz {
    use std::sync::{Arc, RwLock};

    pub struct Tauschbar<T>(RwLock<Arc<T>>);

    impl<T> Tauschbar<T> {
        pub fn neu(t: T) -> Self {
            Tauschbar(RwLock::new(Arc::new(t)))
        }
        pub fn hole(&self) -> Arc<T> {
            self.0.read().unwrap().clone()
        }
        pub fn tausche(&self, t: T) {
            *self.0.write().unwrap() = Arc::new(t);
        }
    }
}

pub struct AppState {
    pub(crate) index: Tauschbar<Index>,
    pub(crate) auth: Auth,
    pub(crate) index_pfad: Option<PathBuf>,
    pub(crate) cors: Vec<String>,
    pub(crate) vertraut_proxy: bool,
    /// Anfragen je Minute und Adresse auf den offenen Pfaden (Missbrauchsschutz, großzügig)
    pub(crate) offene_rate: u32,
    /// Arten von `/autocomplete`, wenn die Anfrage kein `types` nennt
    pub(crate) standard_arten: u8,
    pub(crate) routing: Option<geo_routing::Valhalla>,
    /// alter Rechnername -> neue Adresse (ohne Schrägstrich am Ende)
    pub(crate) umleitung: Option<(String, String)>,
    pub(crate) ip_datenbank: Option<standort::IpDatenbank>,
    pub(crate) verkehr: geo_verkehr::Verkehr,
    pub(crate) jwt_schluessel: Option<Vec<u8>>,
    /// Meldungen und Bestätigungen ohne Schlüssel (`GEO_MELDEN_OFFEN`)
    pub(crate) melden_offen: bool,
    pub(crate) start: Instant,
    pub(crate) anfragen: AtomicU64,
    pub(crate) antworten_2xx: AtomicU64,
    pub(crate) antworten_4xx: AtomicU64,
    pub(crate) antworten_5xx: AtomicU64,
    pub(crate) neu_geladen: AtomicU64,
}

impl AppState {
    /// `index_pfad`: Verzeichnis des aktiven Index (für `POST /admin/reload`); `cors`: erlaubte Herkunft, `"*"` für alle.
    pub fn neu(index: Index, auth: Auth, index_pfad: Option<PathBuf>, cors: Vec<String>) -> Arc<AppState> {
        Arc::new(AppState {
            index: Tauschbar::neu(index),
            auth,
            index_pfad,
            cors,
            vertraut_proxy: false,
            offene_rate: 1200,
            standard_arten: geo_suche::ART_ALLE,
            routing: None,
            umleitung: None,
            ip_datenbank: None,
            verkehr: geo_verkehr::Verkehr::default(),
            jwt_schluessel: None,
            melden_offen: false,
            start: Instant::now(),
            anfragen: AtomicU64::new(0),
            antworten_2xx: AtomicU64::new(0),
            antworten_4xx: AtomicU64::new(0),
            antworten_5xx: AtomicU64::new(0),
            neu_geladen: AtomicU64::new(0),
        })
    }

    /// Schlüssel für die Fahrer-Token der Telemetrie (HS256, mindestens 16 Byte). Ohne ihn ist `/telemetry/ws` aus (503).
    ///
    /// # Panics
    /// Bei einem Schlüssel unter 16 Byte (zu schwach; der Dienst startet dann nicht).
    pub fn mit_jwt(mut self: Arc<Self>, schluessel: &str) -> Arc<Self> {
        assert!(
            schluessel.len() >= 16,
            "JWT-Schlüssel muss mindestens 16 Zeichen lang sein"
        );
        Arc::get_mut(&mut self)
            .expect("vor dem Start noch allein")
            .jwt_schluessel = Some(schluessel.as_bytes().to_vec());
        self
    }

    /// Verkehrsmeldungen und Bestätigungen ohne Schlüssel annehmen (Apps, die keinen haben); eng begrenzt je Adresse.
    pub fn mit_offenen_meldungen(mut self: Arc<Self>) -> Arc<Self> {
        Arc::get_mut(&mut self).expect("vor dem Start noch allein").melden_offen = true;
        self
    }

    /// Schreibt Meldungen und frische Messungen atomar in eine Datei (Neustart-Schutz).
    pub fn zustand_speichern(&self, pfad: &std::path::Path) -> std::io::Result<()> {
        let tmp = pfad.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(&self.verkehr.schnappschuss())?)?;
        std::fs::rename(&tmp, pfad)
    }

    /// Lädt den Zustand; eine fehlende oder kaputte Datei ist kein Fehler (leerer Start). Rückgabe: (Meldungen, Kanten).
    pub fn zustand_laden(&self, pfad: &std::path::Path) -> (usize, usize) {
        std::fs::read(pfad)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .map_or((0, 0), |v| self.verkehr.laden(&v, jetzt_ms()))
    }

    /// Routenmotor (Valhalla). Ohne ihn antwortet `/route` mit 503.
    pub fn mit_routing(mut self: Arc<Self>, v: geo_routing::Valhalla) -> Arc<Self> {
        Arc::get_mut(&mut self).expect("vor dem Start noch allein").routing = Some(v);
        self
    }

    /// Grenze für die offenen Pfade (Adresssuche, Geocoding): Anfragen je Minute und Adresse, Standard 1200.
    pub fn mit_offene_rate(mut self: Arc<Self>, je_minute: u32) -> Arc<Self> {
        Arc::get_mut(&mut self).expect("vor dem Start noch allein").offene_rate = je_minute.max(1);
        self
    }

    /// Voreinstellung für `types` bei `/autocomplete` (`street` für den Ersatz der alten Adresssuche); `None` bei unbekannter Art.
    pub fn mit_standard_arten(mut self: Arc<Self>, arten: &str) -> Option<Arc<Self>> {
        let bits = suche_json::arten_aus_text(arten)?;
        Arc::get_mut(&mut self)
            .expect("vor dem Start noch allein")
            .standard_arten = bits;
        Some(self)
    }

    /// Alter Name des Dienstes, `"alter.host=https://neuer.host"` (siehe `alt`); `None` bei falscher Form.
    pub fn mit_umleitung(mut self: Arc<Self>, regel: &str) -> Option<Arc<Self>> {
        let (host, ziel) = regel.split_once('=')?;
        let (host, ziel) = (host.trim(), ziel.trim().trim_end_matches('/'));
        if host.is_empty() || !ziel.starts_with("https://") {
            return None;
        }
        Arc::get_mut(&mut self).expect("vor dem Start noch allein").umleitung = Some((host.into(), ziel.into()));
        Some(self)
    }

    /// `X-Forwarded-For` nur auswerten, wenn der Dienst hinter einem vertrauenswürdigen Proxy läuft.
    /// Ungefährer Standort für `/locate` aus einer MMDB-Datei (DB-IP Lite, GeoLite2).
    pub fn mit_ip_datenbank(mut self: Arc<Self>, datei: std::path::PathBuf) -> Arc<Self> {
        Arc::get_mut(&mut self).expect("vor dem Start noch allein").ip_datenbank =
            Some(standort::IpDatenbank::neu(datei));
        self
    }

    pub fn mit_proxy(mut self: Arc<Self>, vertraut: bool) -> Arc<Self> {
        Arc::get_mut(&mut self)
            .expect("vor dem Start noch allein")
            .vertraut_proxy = vertraut;
        self
    }

    pub fn verkehr(&self) -> &geo_verkehr::Verkehr {
        &self.verkehr
    }

    /// Lädt den Index aus dem konfigurierten Pfad neu; bei Fehler bleibt der alte Stand aktiv.
    pub fn neu_laden(&self) -> anyhow::Result<String> {
        let pfad = self
            .index_pfad
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("kein Indexpfad konfiguriert"))?;
        let neu = Index::open(pfad)?;
        let release = neu.meta.release.clone();
        self.index.tausche(neu);
        self.neu_geladen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(release)
    }
}

pub fn app(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(web::wurzel))
        .route("/en", get(web::englisch))
        .route("/en/", get(|| async { axum::response::Redirect::permanent("/en") }))
        .route("/favicon.ico", get(web::favicon))
        .route("/robots.txt", get(web::robots))
        .route("/sitemap.xml", get(web::sitemap))
        .route("/de", get(web::deutsch))
        .route("/de/", get(|| async { axum::response::Redirect::permanent("/") }))
        .route("/static/{*datei}", get(alt::statisch))
        .route("/docs", get(alt::doku))
        .route("/redoc", get(alt::doku))
        .route("/openapi.json", get(alt::doku))
        .route("/web/{datei}", get(web::datei))
        .route("/health", get(betrieb::health))
        .route("/health/ready", get(betrieb::bereit))
        .route("/metrics", get(betrieb::metriken))
        .route("/admin/reload", post(betrieb::neu_laden))
        .route("/admin/release", get(betrieb::release))
        .route("/admin/runs", get(betrieb::laeufe))
        .route("/autocomplete", get(kompat_adresssuche::autocomplete))
        .route("/validate", get(kompat_adresssuche::validate))
        .route("/validate_voice", get(kompat_adresssuche::validate_voice))
        .route("/reverse", get(kompat_adresssuche::reverse))
        .route("/locate", get(standort::standort))
        .route("/places", get(kompat_adresssuche::orte))
        .route("/strassen", get(kompat_adresssuche::strassen))
        .route("/house_numbers", get(kompat_adresssuche::hausnummern))
        // auch dort, wo Programme einen Photon-Server erwarten
        .route("/api", get(kompat_photon::suche_wie_photon))
        .route("/api/", get(kompat_photon::suche_wie_photon))
        .route("/api/reverse", get(kompat_photon::reverse_wie_photon))
        .route("/photon/api", get(kompat_photon::suche))
        .route("/photon/api/", get(kompat_photon::suche))
        .route("/photon/reverse", get(kompat_photon::reverse))
        .route("/nominatim/search", get(kompat_nominatim::suche))
        // Routing und Verkehr: Verträge stehen (docs/01 K7-K12), Umsetzung in M4/M5
        .route("/route", get(route::get_route).post(route::post_route))
        .route("/gh/route", get(route::get_route_gh))
        .route("/traffic/incidents", get(verkehr_api::liste))
        .route("/traffic/incidents/reports", get(verkehr_api::berichte))
        .route("/traffic/incidents/report", post(verkehr_api::melden))
        .route("/traffic/incidents/{id}/verify", post(verkehr_api::bestaetigen))
        .route("/telemetry/ws", get(telemetrie::ws))
        .fallback(|| async { (StatusCode::NOT_FOUND, Json(json!({"message": "nicht gefunden"}))) })
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), schutz::schutz))
        .layer(middleware::from_fn_with_state(state.clone(), alt::umleiten))
        .with_state(state)
}

/// Aktuelle Zeit in Millisekunden seit 1970.
pub fn jetzt_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
