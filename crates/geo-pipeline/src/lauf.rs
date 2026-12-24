//! Der tägliche Lauf als Ganzes. Ein Lauf endet immer als "aktiv" (neuer Stand umgeschaltet) oder "verworfen"
//! (alter Stand bleibt unverändert aktiv). Jeder Lauf hinterlässt ein Protokoll unter `<wurzel>/protokolle/<id>.json`.

use crate::{
    alarm::{Alarm, Stufe},
    holen,
    pruefen::{pruefe, Bericht, Rauchtest, Schwellen},
    umschalten::{
        aktives_release, aufraeumen, aufraeumen_auf, freier_platz, releases_dir, setze_aktiv, verzeichnis_groesse,
    },
};
use anyhow::{bail, Context, Result};
use geo_bau::BauErgebnis;
use geo_core::Land;
use geo_quellen::esri;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub enum OsmQuelle {
    /// lokale Datei (Entwicklung, Tests, manuell abgelegt)
    Datei(PathBuf),
    /// Geofabrik-URL o. ä.; `<url>.md5` wird, wenn vorhanden, geprüft
    Url(String),
    /// **Bau je Bundesland:** Verzeichnis-URL (z. B. `https://download.geofabrik.de/europe/germany`); je Land wird
    /// `<basis>/<name>-latest.osm.pbf` geladen (und `.md5` geprüft) und das Land einzeln gebaut (kleinere Speicherspitze).
    JeLand {
        basis: String,
        laender: Vec<geo_core::Land>,
    },
    /// Mehrere Auszüge (beliebige Länder) in einen Index, je mit Staat als Vorgabe (ISO-Kennung, Name) oder ohne. Ohne amtliche
    /// Quellen und Haltestellenverzeichnis (beide gibt es nur für Deutschland).
    Mehrere(Vec<(String, Option<(String, String)>)>),
}

/// Quelle der Haltestellen (zHV der DELFI, `<JJJJMMTT>_zHV_gesamt.zip`).
#[derive(Clone, Debug, Default)]
pub enum ZhvQuelle {
    /// keine Haltestellen im Index
    #[default]
    Keine,
    /// lokale Datei (ZIP oder CSV): Entwicklung, Tests, manuell abgelegt
    Datei(PathBuf),
    /// Verzeichnis-URL (z. B. `https://www.opendata-oepnv.de/fileadmin/datasets/delfi`): die Datei trägt das Datum im Namen, gesucht wird die
    /// neueste der letzten `rueckblick_tage` Tage (HEAD-Anfragen); unverändert seit dem letzten Lauf wird nicht erneut geladen
    Url { basis: String, rueckblick_tage: u32 },
}

#[derive(Clone, Debug)]
pub struct ReloadZiel {
    /// z. B. `http://127.0.0.1:8001/admin/reload`
    pub url: String,
    /// Schlüssel mit Recht `admin:*`, nur aus der Umgebung
    pub schluessel: Option<String>,
}

#[derive(Clone, Debug)]
pub struct LaufEinstellungen {
    pub wurzel: PathBuf,
    pub osm: OsmQuelle,
    /// Länder, deren amtliche Adressen über den Esri-Hub geholt werden (leer = keine)
    pub laender: Vec<Land>,
    /// zusätzliche amtliche Standard-CSV-Dateien (z. B. manuell abgelegt)
    pub amtlich_csv: Vec<PathBuf>,
    /// Haltestellen (zHV)
    pub zhv: ZhvQuelle,
    pub schwellen: Schwellen,
    pub rauchtests: Vec<Rauchtest>,
    pub reload: Option<ReloadZiel>,
    /// verlangter freier Platz als Vielfaches des letzten Releases (docs/02: das Doppelte)
    pub min_frei_faktor: f64,
    /// fester Mindestplatz, wenn es noch kein Release gibt
    pub min_frei_bytes: u64,
    /// gleichzeitige Esri-Abrufe (1 bis 8)
    pub esri_parallel: usize,
    /// bei einem verworfenen Lauf das Staging-Verzeichnis zur Fehlersuche behalten (nie im Tagesbetrieb)
    pub staging_behalten: bool,
    /// feste Release-Kennung (Tests, manuelle Läufe); sonst die Zeit des Starts
    pub release_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Phase {
    pub name: String,
    pub dauer_s: f64,
    pub hinweis: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LaufProtokoll {
    pub release: String,
    pub start: u64,
    pub ende: u64,
    /// "aktiv" oder "verworfen"
    pub ergebnis: String,
    pub begruendung: Option<String>,
    pub alter_stand: Option<String>,
    pub phasen: Vec<Phase>,
    pub teilausfaelle: Vec<String>,
    pub bau: Option<BauErgebnis>,
    pub pruefung: Option<Bericht>,
}

pub fn jetzt_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `YYYYMMDDTHHMMSSZ` aus Unixzeit (UTC, ohne externe Abhängigkeit).
pub fn zeit_kennung(unix: u64) -> String {
    let (tage, rest) = ((unix / 86400) as i64, unix % 86400);
    let z = tage + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let tag = doy - (153 * mp + 2) / 5 + 1;
    let monat = if mp < 10 { mp + 3 } else { mp - 9 };
    let jahr = yoe + era * 400 + i64::from(monat <= 2);
    format!(
        "{jahr:04}{monat:02}{tag:02}T{:02}{:02}{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct ZhvStand {
    name: String,
    groesse: u64,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct QuellenStand {
    anzahl: u64,
    geaendert: Option<u64>,
}

struct Lauf<'a> {
    cfg: &'a LaufEinstellungen,
    id: String,
    staging: PathBuf,
    phasen: Vec<Phase>,
    teil: Vec<String>,
}

impl Lauf<'_> {
    fn phase<T>(&mut self, name: &str, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let t = Instant::now();
        let r = f(self);
        self.phasen.push(Phase {
            name: name.into(),
            dauer_s: (t.elapsed().as_secs_f64() * 100.0).round() / 100.0,
            hinweis: r.as_ref().err().map(|e| format!("{e:#}")),
        });
        r.with_context(|| format!("Phase {name}"))
    }

    fn amtliche_csvs(&mut self, alarm: &Alarm) -> Result<Vec<PathBuf>> {
        let quellen = self.cfg.wurzel.join("quellen");
        fs::create_dir_all(&quellen)?;
        let mut csvs = self.cfg.amtlich_csv.clone();
        // Länder mit Dienst; die Abrufe laufen nebenläufig (der Hub verträgt wenige gleichzeitige Anfragen, Standard 3)
        let mut aufgaben: Vec<(geo_core::Land, &'static esri::Dienst)> = Vec::new();
        for land in &self.cfg.laender {
            match esri::Dienst::fuer(*land) {
                Some(d) => aufgaben.push((*land, d)),
                None => self
                    .teil
                    .push(format!("{}: kein amtlicher Dienst bekannt, nur OSM", land.kuerzel())),
            }
        }
        let staging = self.staging.clone();
        let naechste = std::sync::atomic::AtomicUsize::new(0);
        let ergebnisse: std::sync::Mutex<Vec<(usize, Result<()>)>> = std::sync::Mutex::new(Vec::new());
        let arbeiter = self.cfg.esri_parallel.clamp(1, 8).min(aufgaben.len().max(1));
        std::thread::scope(|sc| {
            for _ in 0..arbeiter {
                sc.spawn(|| loop {
                    let i = naechste.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some((land, dienst)) = aufgaben.get(i) else { break };
                    let r = hole_land(&quellen, &staging, *land, dienst);
                    ergebnisse.lock().unwrap().push((i, r));
                });
            }
        });
        let mut ergebnisse = ergebnisse.into_inner().unwrap();
        ergebnisse.sort_by_key(|(i, _)| *i);
        for (i, r) in ergebnisse {
            let k = aufgaben[i].0.kuerzel();
            let csv = quellen.join(format!("{k}.csv"));
            match r {
                Ok(()) => csvs.push(csv),
                Err(e) if csv.exists() => {
                    let text = format!("{k}: Abruf fehlgeschlagen ({e:#}), letzte gültige Fassung wird verwendet");
                    alarm.melde(Stufe::Warnung, "geo: Teilausfall einer Quelle", &text);
                    self.teil.push(text);
                    csvs.push(csv);
                }
                Err(e) => {
                    let text = format!("{k}: Abruf fehlgeschlagen ({e:#}), keine frühere Fassung, nur OSM");
                    alarm.melde(Stufe::Warnung, "geo: Quelle fehlt", &text);
                    self.teil.push(text);
                }
            }
        }
        Ok(csvs)
    }

    /// zHV holen (oder die letzte gültige Fassung weiterverwenden). `Ok(None)`: keine Haltestellen in diesem Lauf.
    fn zhv_holen(&mut self, alarm: &Alarm) -> Result<Option<PathBuf>> {
        let (basis, tage) = match &self.cfg.zhv {
            ZhvQuelle::Keine => return Ok(None),
            ZhvQuelle::Datei(p) => {
                if !p.is_file() {
                    bail!("zHV-Datei {} fehlt", p.display());
                }
                return Ok(Some(p.clone()));
            }
            ZhvQuelle::Url { basis, rueckblick_tage } => (basis.trim_end_matches('/').to_string(), *rueckblick_tage),
        };
        let quellen = self.cfg.wurzel.join("quellen");
        fs::create_dir_all(&quellen)?;
        let (datei, stand_datei) = (quellen.join("zHV_gesamt.zip"), quellen.join("zHV_gesamt.json"));
        let alt: Option<ZhvStand> = fs::read(&stand_datei)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let geholt: Result<()> = (|| {
            let heute = jetzt_unix();
            let (name, laenge) = (0..=u64::from(tage))
                .find_map(|d| {
                    let name = format!(
                        "{}_zHV_gesamt.zip",
                        &zeit_kennung(heute.saturating_sub(d * 86_400))[..8]
                    );
                    holen::laenge_per_kopf(&format!("{basis}/{name}")).map(|l| (name, l))
                })
                .with_context(|| format!("keine zHV-Datei der letzten {tage} Tage unter {basis}"))?;
            // unverändert: gleicher Name (das Datum steht darin) und, wenn der Server eine Länge nennt, dieselbe Länge
            if datei.is_file()
                && alt
                    .as_ref()
                    .is_some_and(|a| a.name == name && laenge.is_none_or(|l| l == a.groesse))
            {
                return Ok(());
            }
            let tmp = self.staging.join("zHV_gesamt.zip");
            let n = holen::lade(&format!("{basis}/{name}"), &tmp, None)?;
            fs::rename(&tmp, &datei).or_else(|_| fs::copy(&tmp, &datei).map(|_| ()))?;
            fs::write(&stand_datei, serde_json::to_vec(&ZhvStand { name, groesse: n })?)?;
            Ok(())
        })();
        match geholt {
            Ok(()) => Ok(Some(datei)),
            Err(e) if datei.is_file() => {
                let text = format!("zHV: Abruf fehlgeschlagen ({e:#}), letzte gültige Fassung wird verwendet");
                alarm.melde(Stufe::Warnung, "geo: Teilausfall einer Quelle", &text);
                self.teil.push(text);
                Ok(Some(datei))
            }
            Err(e) => {
                let text = format!("zHV: Abruf fehlgeschlagen ({e:#}), keine frühere Fassung, keine Haltestellen");
                alarm.melde(Stufe::Warnung, "geo: Quelle fehlt", &text);
                self.teil.push(text);
                Ok(None)
            }
        }
    }

    fn osm_holen(&self) -> Result<PathBuf> {
        match &self.cfg.osm {
            OsmQuelle::Datei(p) => {
                if !p.is_file() {
                    bail!("OSM-Datei {} fehlt", p.display());
                }
                Ok(p.clone())
            }
            OsmQuelle::Url(u) => {
                let ziel = self.staging.join("osm.pbf");
                let md5 = holen::hole_md5(u);
                holen::lade(u, &ziel, md5.as_deref())?;
                Ok(ziel)
            }
            // ein Verzeichnis statt einer Adresse: die Auszüge stellt jemand anderes bereit (ein gemeinsamer OSM-Stand mit
            // Routing und Fahrplan), hier wird nichts geladen
            OsmQuelle::JeLand { basis, laender } if Path::new(basis).is_absolute() => {
                for l in laender {
                    let name = l
                        .geofabrik()
                        .with_context(|| format!("{}: kein Geofabrik-Name", l.kuerzel()))?;
                    let datei = Path::new(basis).join(format!("{name}.osm.pbf"));
                    if !datei.is_file() {
                        bail!("OSM-Datei {} fehlt", datei.display());
                    }
                }
                Ok(PathBuf::from(basis))
            }
            OsmQuelle::JeLand { basis, laender } => {
                let dir = self.staging.join("osm-laender");
                fs::create_dir_all(&dir)?;
                for l in laender {
                    let name = l
                        .geofabrik()
                        .with_context(|| format!("{}: kein Geofabrik-Name", l.kuerzel()))?;
                    let url = format!("{}/{name}-latest.osm.pbf", basis.trim_end_matches('/'));
                    let md5 = holen::hole_md5(&url);
                    holen::lade(&url, &dir.join(format!("{name}.osm.pbf")), md5.as_deref())
                        .with_context(|| format!("Land {}", l.kuerzel()))?;
                }
                Ok(dir)
            }
            OsmQuelle::Mehrere(auszuege) => {
                let dir = self.staging.join("osm-mehrere");
                fs::create_dir_all(&dir)?;
                for (i, (url, _)) in auszuege.iter().enumerate() {
                    let md5 = holen::hole_md5(url);
                    holen::lade(url, &dir.join(format!("{i}.osm.pbf")), md5.as_deref())
                        .with_context(|| format!("Auszug {url}"))?;
                }
                Ok(dir)
            }
        }
    }
}

/// Holt ein Land (oder überspringt es, wenn Zählung und Änderungsdatum des Dienstes seit dem letzten Lauf gleich sind).
fn hole_land(quellen: &Path, staging: &Path, land: geo_core::Land, dienst: &esri::Dienst) -> Result<()> {
    let k = land.kuerzel();
    let (csv, stand_datei) = (quellen.join(format!("{k}.csv")), quellen.join(format!("{k}.json")));
    let alt: Option<QuellenStand> = fs::read(&stand_datei)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let (anzahl, geaendert) = esri::stand(dienst)?;
    let neu = QuellenStand { anzahl, geaendert };
    if alt.as_ref() == Some(&neu) && csv.exists() {
        return Ok(()); // unverändert seit dem letzten Lauf: übersprungen
    }
    if let Some(a) = &alt {
        let (lo, hi) = (a.anzahl as f64 * 0.8, a.anzahl as f64 * 1.3);
        if (anzahl as f64) < lo || (anzahl as f64) > hi {
            bail!("Datensatzzahl {anzahl} liegt außerhalb 80-130 % von {}", a.anzahl);
        }
    }
    let tmp = staging.join(format!("{k}.csv"));
    esri::abruf(dienst, &tmp)?;
    fs::rename(&tmp, &csv).or_else(|_| fs::copy(&tmp, &csv).map(|_| ()))?;
    fs::write(&stand_datei, serde_json::to_vec(&neu)?)?;
    Ok(())
}

fn reload(ziel: &crate::lauf::ReloadZiel) -> Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut a = agent.post(&ziel.url);
    if let Some(k) = &ziel.schluessel {
        a = a.header("Authorization", &format!("Bearer {k}"));
    }
    let v: serde_json::Value = a
        .send_empty()
        .context("Neuladen nicht erreichbar")?
        .body_mut()
        .read_json()?;
    v["release"]
        .as_str()
        .map(str::to_string)
        .context("Antwort ohne Release")
}

/// Stände, die ein Dienst behält, dem die Releases von außen zugeliefert werden (aktiver und Vorgänger).
const BEHALTEN_IM_DIENST: usize = 2;

/// Übernimmt einen nach `<wurzel>/releases/<id>` kopierten Stand: öffnen (prüft die Dateien), umschalten, Dienst neu laden.
/// Bei jedem Fehler bleibt (oder wird wieder) der alte Stand aktiv und der neue wird gelöscht.
pub fn uebernehmen(wurzel: &Path, id: &str, ziel: Option<&ReloadZiel>) -> Result<()> {
    let alt = aktives_release(wurzel);
    let dir = releases_dir(wurzel).join(id);
    let ergebnis = (|| {
        let release = geo_index::Index::open(&dir.join("index"))
            .context("Stand ist nicht ladbar")?
            .meta
            .release
            .clone();
        setze_aktiv(wurzel, id)?;
        let Some(ziel) = ziel else { return Ok(()) };
        let gemeldet = reload(ziel)?;
        if gemeldet != release {
            bail!("Dienst meldet Release {gemeldet}, erwartet {release}");
        }
        Ok(())
    })();
    if let Err(e) = ergebnis {
        if alt.as_deref() != Some(id) {
            match &alt {
                Some(a) => setze_aktiv(wurzel, a)?,
                None => {
                    let _ = fs::remove_file(wurzel.join("aktiv"));
                }
            }
            if let Some(ziel) = ziel {
                let _ = reload(ziel);
            }
            let _ = fs::remove_dir_all(&dir);
        }
        return Err(e);
    }
    aufraeumen_auf(wurzel, BEHALTEN_IM_DIENST)?;
    Ok(())
}

fn schreibe_protokoll(wurzel: &Path, p: &LaufProtokoll) {
    let dir = wurzel.join("protokolle");
    let _ = fs::create_dir_all(&dir);
    if let Ok(b) = serde_json::to_vec_pretty(p) {
        let _ = fs::write(dir.join(format!("{}.json", p.release)), b);
    }
}

/// Führt einen Lauf aus. Die Rückgabe ist immer ein Protokoll; `ergebnis == "verworfen"` heißt: alter Stand ist aktiv.
pub fn lauf(cfg: &LaufEinstellungen, alarm: &Alarm) -> LaufProtokoll {
    let start = jetzt_unix();
    let id = cfg.release_id.clone().unwrap_or_else(|| zeit_kennung(start));
    let alter_stand = aktives_release(&cfg.wurzel);
    let staging = cfg.wurzel.join("staging").join(&id);
    let mut l = Lauf {
        cfg,
        id: id.clone(),
        staging: staging.clone(),
        phasen: vec![],
        teil: vec![],
    };
    let mut bau: Option<BauErgebnis> = None;
    let mut bericht: Option<Bericht> = None;

    let ergebnis: Result<()> = (|| {
        fs::create_dir_all(&staging)?;
        l.phase("platz", |l| {
            let frei = freier_platz(&l.cfg.wurzel)?;
            let letzte = alter_stand
                .as_ref()
                .map_or(0, |a| verzeichnis_groesse(&releases_dir(&l.cfg.wurzel).join(a)));
            let noetig = ((letzte as f64) * l.cfg.min_frei_faktor) as u64;
            let noetig = noetig.max(l.cfg.min_frei_bytes);
            if frei < noetig {
                bail!("zu wenig freier Platz: {frei} Bytes frei, {noetig} nötig");
            }
            Ok(())
        })?;
        let pbf = l.phase("osm_holen", |l| l.osm_holen())?;
        let csvs = l.phase("amtlich_holen", |l| l.amtliche_csvs(alarm))?;
        let zhv = if matches!(l.cfg.zhv, ZhvQuelle::Keine) {
            None
        } else {
            l.phase("zhv_holen", |l| l.zhv_holen(alarm))?
        };
        let index_dir = staging.join("index");
        let b = l.phase("bauen", |l| match &l.cfg.osm {
            OsmQuelle::JeLand { laender, .. } => {
                let eingaben: Vec<geo_bau::LandEingabe> = laender
                    .iter()
                    .map(|land| geo_bau::LandEingabe {
                        land: *land,
                        pbf: pbf.join(format!("{}.osm.pbf", land.geofabrik().unwrap_or_default())),
                        csv: csvs
                            .iter()
                            .find(|c| c.file_stem().is_some_and(|n| n.to_string_lossy() == land.kuerzel()))
                            .cloned(),
                    })
                    .collect();
                geo_bau::bauen_je_land(&eingaben, zhv.as_deref(), &index_dir, &l.id)
            }
            OsmQuelle::Mehrere(auszuege) => {
                let eingaben: Vec<_> = auszuege
                    .iter()
                    .enumerate()
                    .map(|(i, (_, staat))| (pbf.join(format!("{i}.osm.pbf")), staat.clone()))
                    .collect();
                geo_bau::bauen_mehrere(&eingaben, &index_dir, &l.id)
            }
            _ => geo_bau::bauen_mit_haltestellen(&pbf, &csvs, zhv.as_deref(), &index_dir, &l.id),
        })?;
        let merge = b.merge.clone();
        bau = Some(b);
        let aktiv_index = alter_stand
            .as_ref()
            .map(|a| releases_dir(&cfg.wurzel).join(a).join("index"));
        let r = l.phase("pruefen", |_| {
            let r = pruefe(
                &index_dir,
                aktiv_index.as_deref(),
                &cfg.schwellen,
                &cfg.rauchtests,
                Some(&merge),
            );
            let ok = r.ok;
            let fehl: Vec<String> = r
                .pruefungen
                .iter()
                .filter(|p| !p.ok)
                .map(|p| format!("{} (soll {}, ist {})", p.name, p.soll, p.ist))
                .collect();
            bericht = Some(r);
            if ok {
                Ok(())
            } else {
                Err(anyhow::anyhow!("Prüfung nicht bestanden: {}", fehl.join("; ")))
            }
        });
        r?;
        // die Auszüge (mehrere GB) sind nach dem Bau wertlos und würden sonst mit jedem behaltenen Stand liegen bleiben
        let _ = fs::remove_dir_all(l.staging.join("osm-laender"));
        let _ = fs::remove_file(l.staging.join("osm.pbf"));
        l.phase("umschalten", |l| {
            fs::create_dir_all(releases_dir(&l.cfg.wurzel))?;
            fs::rename(&l.staging, releases_dir(&l.cfg.wurzel).join(&l.id))?;
            setze_aktiv(&l.cfg.wurzel, &l.id)?;
            if let Some(ziel) = &l.cfg.reload {
                let ist = reload(ziel).and_then(|r| {
                    if r == l.id {
                        Ok(())
                    } else {
                        bail!("Dienst meldet Release {r}, erwartet {}", l.id)
                    }
                });
                if let Err(e) = ist {
                    // Rückfall: Verweis zurücksetzen, Dienst auf den alten Stand bringen
                    match &alter_stand {
                        Some(alt) => {
                            let _ = setze_aktiv(&l.cfg.wurzel, alt);
                            let _ = reload(ziel);
                        }
                        // kein Vorgänger: der Verweis darf nicht auf das zurückgenommene Release zeigen
                        None => {
                            let _ = fs::remove_file(l.cfg.wurzel.join("aktiv"));
                        }
                    }
                    let _ = fs::rename(releases_dir(&l.cfg.wurzel).join(&l.id), &l.staging);
                    return Err(e.context("Neuladen im Dienst fehlgeschlagen, auf alten Stand zurückgesetzt"));
                }
            }
            Ok(())
        })?;
        l.phase("aufraeumen", |l| aufraeumen(&l.cfg.wurzel).map(|_| ()))?;
        Ok(())
    })();

    let (erg, grund) = match &ergebnis {
        Ok(()) => ("aktiv", None),
        Err(e) => ("verworfen", Some(format!("{e:#}"))),
    };
    let p = LaufProtokoll {
        release: id,
        start,
        ende: jetzt_unix(),
        ergebnis: erg.into(),
        begruendung: grund,
        alter_stand,
        phasen: l.phasen,
        teilausfaelle: l.teil,
        bau,
        pruefung: bericht,
    };
    if ergebnis.is_err() {
        if !cfg.staging_behalten {
            let _ = fs::remove_dir_all(&staging);
        }
        alarm.melde(
            Stufe::Fehler,
            "geo: Lauf verworfen, alter Stand bleibt aktiv",
            &format!("Release {}: {}", p.release, p.begruendung.as_deref().unwrap_or("")),
        );
    } else if let Some(dir) = Some(releases_dir(&cfg.wurzel).join(&p.release)).filter(|d| d.is_dir()) {
        if let Ok(b) = serde_json::to_vec_pretty(&p) {
            let _ = fs::write(dir.join("protokoll.json"), b);
        }
    }
    schreibe_protokoll(&cfg.wurzel, &p);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeitkennung_bekannte_werte() {
        assert_eq!(zeit_kennung(0), "19700101T000000Z");
        assert_eq!(zeit_kennung(1_000_000_000), "20010909T014640Z");
        assert_eq!(zeit_kennung(1_785_000_000), "20260725T172000Z");
        assert_eq!(zeit_kennung(951_782_400), "20000229T000000Z");
    }
}
