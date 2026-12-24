//! Befehlszeile der Pipeline. Alle Einstellungen über Umgebungsvariablen oder Argumente; keine Geheimnisse in Dateien.
//!
//! geo-pipeline lauf              kompletter Lauf (GEO_ROOT, GEO_OSM_URL oder GEO_OSM_DATEI, ...)
//!
//! Ohne Angabe wird nur OSM verwendet (jeder Geofabrik-Auszug, jedes Land). `GEO_PROFIL=de` schaltet die deutschen Zusätze ein:
//! amtliche Adressen (Esri-Hub, `GEO_LAENDER`), Haltestellen (zHV), Standard-Auszug Deutschland, Bau je Bundesland.
//! geo-pipeline wache             meldet über ntfy, wenn der letzte erfolgreiche Lauf älter als GEO_WACHE_STUNDEN (36) ist
//! geo-pipeline uebernehmen <id>  kopierten Stand <GEO_ROOT>/releases/<id> prüfen, umschalten, Dienst neu laden
//! geo-pipeline wache-dienst      meldet, wenn ein Dienst aus GEO_WACHE_URLS fehlt oder einen alten Stand hat
//! geo-pipeline esri-abruf <LAND> <ziel.csv>   amtliche Adressen eines Landes holen (Standard-CSV)
//! geo-pipeline esri-csv <LAND> <original.csv> <ziel.csv>   Original-Esri-CSV (EPSG:3857) ins Standardformat
//! geo-pipeline bauen-je-land <pbf-dir> <quellen-dir> <ziel> <release>   Bau je Bundesland (Dateien <geofabrik-name>.osm.pbf, <KÜRZEL>.csv)
//! geo-pipeline bauen <osm.pbf> <ziel-index-dir> <release> [amtlich.csv ...]
//! geo-pipeline pruefen <neu-index-dir> [aktiv-index-dir]

use anyhow::{bail, Context, Result};
use geo_core::Land;
use geo_pipeline::{lauf, standard_rauchtests, Alarm, LaufEinstellungen, OsmQuelle, ReloadZiel, Schwellen, ZhvQuelle};
use geo_quellen::esri;
use std::{fs::File, path::PathBuf};

fn env(n: &str) -> Option<String> {
    std::env::var(n).ok().filter(|v| !v.trim().is_empty())
}

/// GEO_ZHV_DATEI: zHV-ZIP oder -CSV für die Haltestellen der Handbefehle `bauen` und `bauen-je-land` (der Lauf holt sie selbst)
fn zhv_datei() -> Option<PathBuf> {
    env("GEO_ZHV_DATEI").map(PathBuf::from)
}

fn land(k: &str) -> Result<Land> {
    Land::aus_kuerzel(k).with_context(|| format!("unbekanntes Land: {k}"))
}

fn einstellungen() -> Result<LaufEinstellungen> {
    let wurzel = PathBuf::from(env("GEO_ROOT").context("GEO_ROOT fehlt (Arbeitsverzeichnis des Dienstes)")?);
    let de = match env("GEO_PROFIL").as_deref() {
        Some("de") => true,
        None | Some("osm") => false,
        Some(p) => bail!("unbekanntes GEO_PROFIL: {p} (de oder osm)"),
    };
    let osm = match (env("GEO_OSM_DATEI"), env("GEO_OSM_URL")) {
        (Some(d), _) => OsmQuelle::Datei(d.into()),
        // "url,url=MC:Monaco": mehrere Länder in einen Index
        (None, Some(u)) if u.contains(',') => OsmQuelle::Mehrere(auszuege(&u)),
        (None, Some(u)) => OsmQuelle::Url(u),
        // Standard: Deutschland in einer Datei; mit GEO_BAU_JE_LAND=1 je Bundesland einzeln (kleinere Speicherspitze)
        (None, None) if de && env("GEO_BAU_JE_LAND").as_deref() == Some("1") => OsmQuelle::JeLand {
            basis: env("GEO_OSM_BASIS").unwrap_or_else(|| "https://download.geofabrik.de/europe/germany".into()),
            laender: Land::ALLE.to_vec(),
        },
        (None, None) if de => OsmQuelle::Url("https://download.geofabrik.de/europe/germany-latest.osm.pbf".into()),
        (None, None) => bail!("GEO_OSM_URL oder GEO_OSM_DATEI fehlt (Auszug von download.geofabrik.de)"),
    };
    // GEO_LAENDER: "alle" (Standard), "keine" oder Kürzel mit Komma. Länder ohne Esri-Dienst werden übersprungen (nur OSM).
    let laender = match env("GEO_LAENDER").as_deref() {
        None if !de => vec![],
        None | Some("alle") => esri::DIENSTE.iter().map(|d| d.land).collect(),
        Some("keine") => vec![],
        Some(l) => l.split(',').map(land).collect::<Result<_>>()?,
    };
    let erwartet = match env("GEO_ERWARTETE_LAENDER").as_deref() {
        Some("alle") => Land::ALLE.to_vec(),
        Some(l) if l != "keine" => l.split(',').map(land).collect::<Result<_>>()?,
        _ => vec![],
    };
    let deutschland = erwartet.len() == Land::ALLE.len();
    // GEO_ZHV_DATEI (lokale zHV) oder GEO_ZHV_URL (Verzeichnis, Standard der DELFI) oder GEO_ZHV=keine
    let zhv = match (env("GEO_ZHV_DATEI"), env("GEO_ZHV").as_deref()) {
        (Some(d), _) => ZhvQuelle::Datei(d.into()),
        (None, Some("keine")) => ZhvQuelle::Keine,
        (None, _) if !de => ZhvQuelle::Keine,
        (None, _) => ZhvQuelle::Url {
            basis: env("GEO_ZHV_URL")
                .unwrap_or_else(|| "https://www.opendata-oepnv.de/fileadmin/datasets/delfi".into()),
            rueckblick_tage: env("GEO_ZHV_TAGE")
                .map_or(Ok(21), |v| v.parse())
                .context("GEO_ZHV_TAGE keine Zahl")?,
        },
    };
    let schwellen = Schwellen {
        erwartete_laender: erwartet,
        gebiet: de.then_some((47.0, 55.2, 5.5, 15.2)),
        // Deutschlandlauf (alle 16 Länder erwartet): Untergrenzen für Haltestellen (zHV: rund 290.000) und Orte von Interesse;
        // bei Teil- und Probeläufen keine Untergrenze (GEO_MIN_HALTE, GEO_MIN_POIS überschreiben)
        min_halte: if deutschland && !matches!(zhv, ZhvQuelle::Keine) {
            env("GEO_MIN_HALTE").map_or(Ok(100_000), |v| v.parse())?
        } else {
            env("GEO_MIN_HALTE").map_or(Ok(0), |v| v.parse())?
        },
        min_pois: env("GEO_MIN_POIS").map_or(Ok(if deutschland { 500_000 } else { 0 }), |v| v.parse())?,
        ..Default::default()
    };
    Ok(LaufEinstellungen {
        wurzel,
        osm,
        laender,
        zhv,
        amtlich_csv: env("GEO_AMTLICH_CSV")
            .map(|v| v.split(',').map(PathBuf::from).collect())
            .unwrap_or_default(),
        schwellen,
        rauchtests: standard_rauchtests(),
        reload: env("GEO_RELOAD_URL").map(|url| ReloadZiel {
            url,
            schluessel: env("GEO_ADMIN_KEY"),
        }),
        esri_parallel: env("GEO_ESRI_PARALLEL")
            .map_or(Ok(3), |v| v.parse())
            .context("GEO_ESRI_PARALLEL keine Zahl")?,
        staging_behalten: env("GEO_BEHALTE_STAGING").as_deref() == Some("1"),
        release_id: env("GEO_RELEASE_ID"),
        min_frei_faktor: 2.0,
        min_frei_bytes: env("GEO_MIN_FREI_GB").map_or(Ok(0), |g| g.parse::<u64>().map(|g| g << 30))?,
    })
}

/// "a,b=CC:Name" -> Auszüge mit der Vorgabe ihres Staats.
fn auszuege(liste: &str) -> Vec<(String, Option<(String, String)>)> {
    liste
        .split(',')
        .map(|e| {
            let (pfad, staat) = e
                .trim()
                .split_once('=')
                .map_or((e.trim(), None), |(p, s)| (p, s.split_once(':')));
            (pfad.to_string(), staat.map(|(c, n)| (c.to_string(), n.to_string())))
        })
        .collect()
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // GEO_MAX_RSS_MB: Speicherwächter, beendet den Prozess (Code 3), wenn der residente Speicher die Grenze überschreitet
    geo_bau::speicherwaechter(
        env("GEO_MAX_RSS_MB")
            .map_or(Ok(0), |v| v.parse::<u64>())
            .context("GEO_MAX_RSS_MB keine Zahl")?,
    );
    match a.first().map(String::as_str) {
        Some("lauf") => {
            let p = lauf(&einstellungen()?, &Alarm::aus_umgebung());
            println!(
                "Release {}: {}{}",
                p.release,
                p.ergebnis,
                p.begruendung.as_deref().map(|b| format!(" ({b})")).unwrap_or_default()
            );
            if p.ergebnis != "aktiv" {
                std::process::exit(1);
            }
        }
        Some("wache") => {
            let wurzel = PathBuf::from(env("GEO_ROOT").context("GEO_ROOT fehlt")?);
            let stunden: u64 = env("GEO_WACHE_STUNDEN")
                .map_or(Ok(36), |v| v.parse())
                .context("GEO_WACHE_STUNDEN keine Zahl")?;
            if !geo_pipeline::wache::wache(
                &wurzel,
                geo_pipeline::lauf::jetzt_unix(),
                stunden * 3600,
                &Alarm::aus_umgebung(),
            ) {
                std::process::exit(2);
            }
        }
        Some("uebernehmen") if a.len() == 2 => {
            let wurzel = PathBuf::from(env("GEO_ROOT").context("GEO_ROOT fehlt")?);
            let ziel = env("GEO_RELOAD_URL").map(|url| ReloadZiel {
                url,
                schluessel: env("GEO_ADMIN_KEY"),
            });
            geo_pipeline::uebernehmen(&wurzel, &a[1], ziel.as_ref())?;
            println!("Release {} aktiv", a[1]);
        }
        Some("wache-dienst") => {
            let urls: Vec<String> = env("GEO_WACHE_URLS")
                .context("GEO_WACHE_URLS fehlt (Liste von /health/ready-Adressen)")?
                .split(',')
                .map(str::to_string)
                .collect();
            let stunden: u64 = env("GEO_WACHE_STUNDEN")
                .map_or(Ok(36), |v| v.parse())
                .context("GEO_WACHE_STUNDEN keine Zahl")?;
            if !geo_pipeline::wache::wache_dienst(&urls, stunden * 3600, &Alarm::aus_umgebung()) {
                std::process::exit(2);
            }
        }
        Some("esri-abruf") if a.len() == 3 => {
            let l = land(&a[1])?;
            let d = esri::Dienst::fuer(l)
                .with_context(|| format!("für {} gibt es keinen amtlichen Dienst im Esri-Hub", l.name()))?;
            let (n, v) = esri::abruf(d, &PathBuf::from(&a[2]))?;
            println!("{}: {n} Adressen geschrieben, {v} verworfen", l.kuerzel());
        }
        Some("esri-csv") if a.len() == 4 => {
            let (liste, verworfen) = geo_quellen::lese_esri_original(File::open(&a[2])?, land(&a[1])?)?;
            let n = geo_quellen::schreibe_standard(File::create(&a[3])?, liste)?;
            println!("{n} Adressen geschrieben, {verworfen} verworfen");
        }
        Some("bauen-je-land") if a.len() == 5 => {
            // <pbf-verzeichnis> mit <geofabrik-name>.osm.pbf je Land, <quellen-verzeichnis> mit <KÜRZEL>.csv, <ziel>, <release>
            let eingaben: Vec<geo_bau::LandEingabe> = Land::ALLE
                .iter()
                .map(|l| geo_bau::LandEingabe {
                    land: *l,
                    pbf: PathBuf::from(&a[1]).join(format!("{}.osm.pbf", l.geofabrik().unwrap_or_default())),
                    csv: Some(PathBuf::from(&a[2]).join(format!("{}.csv", l.kuerzel()))).filter(|p| p.is_file()),
                })
                .filter(|e| e.pbf.is_file())
                .collect();
            if eingaben.is_empty() {
                bail!("keine Land-PBF in {} gefunden (<name>.osm.pbf)", a[1]);
            }
            let r = geo_bau::bauen_je_land(&eingaben, zhv_datei().as_deref(), &PathBuf::from(&a[3]), &a[4])?;
            println!("{}", serde_json::to_string_pretty(&r)?);
        }
        // mehrere Auszüge in einen Index: bauen a.osm.pbf,monaco.osm.pbf=MC:Monaco <ziel> <release>
        Some("bauen") if a.len() == 4 && a[1].contains(',') => {
            let pbfs: Vec<_> = auszuege(&a[1])
                .into_iter()
                .map(|(p, s)| (PathBuf::from(p), s))
                .collect();
            let r = geo_bau::bauen_mehrere(&pbfs, &PathBuf::from(&a[2]), &a[3])?;
            println!("{}", serde_json::to_string_pretty(&r)?);
        }
        Some("bauen") if a.len() >= 4 => {
            let csvs: Vec<PathBuf> = a[4..].iter().map(PathBuf::from).collect();
            let r = geo_bau::bauen_mit_haltestellen(
                &PathBuf::from(&a[1]),
                &csvs,
                zhv_datei().as_deref(),
                &PathBuf::from(&a[2]),
                &a[3],
            )?;
            println!("{}", serde_json::to_string_pretty(&r)?);
        }
        Some("pruefen") if a.len() >= 2 => {
            let b = geo_pipeline::pruefe(
                &PathBuf::from(&a[1]),
                a.get(2).map(PathBuf::from).as_deref(),
                &Schwellen::default(),
                &standard_rauchtests(),
                None,
            );
            println!("{}", serde_json::to_string_pretty(&b)?);
            if !b.ok {
                std::process::exit(1);
            }
        }
        _ => bail!("Aufruf: siehe Kopf von geo-pipeline.rs (lauf | esri-abruf | esri-csv | bauen | pruefen)"),
    }
    Ok(())
}
