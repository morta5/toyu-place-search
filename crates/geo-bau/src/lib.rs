//! Bau eines Index aus einer OSM-PBF und amtlichen Standard-CSV-Dateien (ein Durchlauf, Protokoll inklusive).

use anyhow::{Context, Result};
use geo_core::Kandidat;
use geo_index::Meta;
use geo_merge::Protokoll;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuellenInfo {
    pub name: String,
    pub pfad: String,
    pub sha256: String,
    pub groesse: u64,
    pub zeilen: u64,
    pub verworfen: u64,
}

/// Zahlen zu den Zielen (Orte von Interesse aus OSM, Haltestellen aus der zHV) im Bau.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ZielStatistik {
    /// Orte von Interesse in der OSM-Datei (vor Land und Entdopplung)
    pub pois_gelesen: u64,
    /// im Index
    pub pois: u64,
    pub halte: u64,
    pub zhv_zeilen: u64,
    pub zhv_steige_zugaenge: u64,
    pub zhv_sev: u64,
    pub zhv_verworfen: u64,
    pub zhv_zusammengefasst: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BauErgebnis {
    pub meta: Meta,
    pub osm: geo_osm::Zaehler,
    pub merge: Protokoll,
    pub quellen: Vec<QuellenInfo>,
    pub dauer_sekunden: f64,
    /// Spitzenwert des residenten Speichers (VmHWM) des Prozesses in MB, falls lesbar (Linux)
    pub spitzen_ram_mb: Option<u64>,
    /// Spitzenwert (VmHWM, MB) nach jeder Phase: quellen_lesen, osm_lesen, zusammenfuehren, index_schreiben
    pub ram_je_phase_mb: Vec<(String, u64)>,
    /// Bau je Land: (Land, OSM-Adressen im Auszug, davon behalten, davon ohne Landesfläche)
    #[serde(default)]
    pub zuordnung_je_land: Vec<(String, u64, u64, u64)>,
    #[serde(default)]
    pub ziele: ZielStatistik,
}

pub fn sha256_datei(pfad: &Path) -> Result<String> {
    let mut f = File::open(pfad).with_context(|| format!("{} nicht lesbar", pfad.display()))?;
    let mut h = Sha256::new();
    let mut puffer = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut puffer)?;
        if n == 0 {
            break;
        }
        h.update(&puffer[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Höchster Speicherverbrauch (resident) des laufenden Prozesses in MB aus `/proc/self/status`.
pub fn spitzen_ram_mb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let zeile = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    Some(zeile.split_whitespace().nth(1)?.parse::<u64>().ok()? / 1024)
}

/// Aktueller residenter Speicher (VmRSS) des Prozesses in MB.
pub fn rss_mb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    Some(
        s.lines()
            .find(|l| l.starts_with("VmRSS:"))?
            .split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()?
            / 1024,
    )
}

/// Gilt der Speicherstand als Überschreitung der Grenze? (rein, für Tests)
pub fn ueber_grenze(rss_mb: u64, grenze_mb: u64) -> bool {
    grenze_mb > 0 && rss_mb > grenze_mb
}

/// Speicherwächter: prüft alle 250 ms den residenten Speicher und beendet den Prozess mit Code 3, sobald `grenze_mb` überschritten
/// ist (der Rechner hat sonst Speicherdruck für andere Dienste). `grenze_mb == 0`: kein Wächter. Gibt vor dem Abbruch eine Zeile aus.
pub fn speicherwaechter(grenze_mb: u64) {
    if grenze_mb == 0 {
        return;
    }
    std::thread::spawn(move || loop {
        if let Some(r) = rss_mb() {
            if ueber_grenze(r, grenze_mb) {
                eprintln!("geo-bau: Speicherwächter: {r} MB resident, Grenze {grenze_mb} MB, Abbruch");
                std::process::exit(3);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    });
}

/// Quelle eines Bundeslandes für den Bau je Bundesland: Geofabrik-Auszug und (falls vorhanden) die amtliche Standard-CSV.
#[derive(Clone, Debug)]
pub struct LandEingabe {
    pub land: geo_core::Land,
    pub pbf: PathBuf,
    pub csv: Option<PathBuf>,
}

fn lese_csv(p: &Path, quellen: &mut Vec<QuellenInfo>) -> Result<Vec<Kandidat>> {
    let (liste, verworfen) = geo_quellen::lese_standard(File::open(p).with_context(|| p.display().to_string())?)
        .with_context(|| format!("Quelle {} unbrauchbar", p.display()))?;
    quellen.push(QuellenInfo {
        name: p
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
        pfad: p.display().to_string(),
        sha256: sha256_datei(p)?,
        groesse: std::fs::metadata(p)?.len(),
        zeilen: liste.len() as u64,
        verworfen,
    });
    Ok(liste)
}

fn pbf_info(pbf: &Path) -> Result<QuellenInfo> {
    Ok(QuellenInfo {
        name: format!(
            "osm:{}",
            pbf.file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        ),
        pfad: pbf.display().to_string(),
        sha256: sha256_datei(pbf)?,
        groesse: std::fs::metadata(pbf)?.len(),
        zeilen: 0,
        verworfen: 0,
    })
}

fn meta_neu(release: &str, quellen: &[QuellenInfo]) -> Result<Meta> {
    Ok(geo_index::Meta {
        release: release.into(),
        gebaut_am: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        quellen: quellen.iter().map(serde_json::to_value).collect::<Result<_, _>>()?,
        ..Default::default()
    })
}

/// Staat in die Angaben des Index: `GEO_STAAT` ("AT:Österreich", für Teilauszüge ohne Staatsgrenze) vor der erkannten Grenze;
/// Daten mit Bundesländern sind Deutschland.
/// `GEO_STAAT="CC:Name"` überschreibt den erkannten Staat.
fn staat_vorgabe() -> Option<(String, String)> {
    std::env::var("GEO_STAAT").ok().and_then(|v| {
        v.split_once(':')
            .map(|(c, n)| (c.trim().to_string(), n.trim().to_string()))
    })
}

fn setze_staat(
    meta: &mut Meta,
    bestand: &mut geo_merge::Bestand,
    erkannt: Option<(String, String)>,
    staaten: Vec<(String, String)>,
    bundeslaender: bool,
) {
    let vorgabe = staat_vorgabe();
    // ein Auszug mit mehreren Staaten (Kontinent, Planet): jeder Satz behält seinen
    if vorgabe.is_none() && erkannt.is_none() && staaten.len() > 1 {
        meta.staaten = staaten;
        return;
    }
    bestand.strassen.iter_mut().for_each(|x| x.staat = 0);
    bestand.adressen.iter_mut().for_each(|x| x.staat = 0);
    bestand.ziele.iter_mut().for_each(|x| x.staat = 0);
    if let Some((code, name)) = vorgabe
        .or(erkannt)
        .or_else(|| bundeslaender.then(|| ("DE".into(), "Deutschland".into())))
    {
        meta.staat_code = code;
        meta.staat_name = name;
    }
}

/// Haltestellen aus der zHV (ZIP oder CSV) lesen; Quelle und Zahlen werden vermerkt.
fn lese_haltestellen(
    zhv: Option<&Path>,
    quellen: &mut Vec<QuellenInfo>,
    stat: &mut ZielStatistik,
) -> Result<Vec<geo_core::Ziel>> {
    let Some(p) = zhv else { return Ok(vec![]) };
    let e = geo_quellen::lese_zhv_datei(p)?;
    quellen.push(QuellenInfo {
        name: format!(
            "zhv:{}",
            p.file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        ),
        pfad: p.display().to_string(),
        sha256: sha256_datei(p)?,
        groesse: std::fs::metadata(p)?.len(),
        zeilen: e.zeilen,
        verworfen: e.verworfen,
    });
    stat.zhv_zeilen = e.zeilen;
    stat.zhv_steige_zugaenge = e.steige_zugaenge;
    stat.zhv_sev = e.sev;
    stat.zhv_verworfen = e.verworfen;
    stat.zhv_zusammengefasst = e.zusammengefasst;
    stat.halte = e.halte.len() as u64;
    Ok(e.halte)
}

/// Baut den Index in `ziel` (ein Durchlauf über die ganze PBF). `amtlich` sind Standard-CSV-Dateien (Ausgabe von `esri::abruf`).
pub fn bauen(pbf: &Path, amtlich: &[PathBuf], ziel: &Path, release: &str) -> Result<BauErgebnis> {
    bauen_mit_haltestellen(pbf, amtlich, None, ziel, release)
}

/// Wie `bauen`, mit Haltestellen aus der zHV (`zhv`: ZIP der DELFI oder entpackte CSV).
pub fn bauen_mit_haltestellen(
    pbf: &Path,
    amtlich: &[PathBuf],
    zhv: Option<&Path>,
    ziel: &Path,
    release: &str,
) -> Result<BauErgebnis> {
    let start = Instant::now();
    let mut stat = ZielStatistik::default();
    let mut ram: Vec<(String, u64)> = Vec::new();
    let mut ram_marke = |name: &str| ram.push((name.into(), spitzen_ram_mb().unwrap_or(0)));
    let mut quellen = Vec::new();
    let mut a: Vec<Kandidat> = Vec::new();
    for p in amtlich {
        a.extend(lese_csv(p, &mut quellen)?);
    }
    quellen.push(pbf_info(pbf)?);
    let halte = lese_haltestellen(zhv, &mut quellen, &mut stat)?;
    ram_marke("quellen_lesen");
    let osm = geo_osm::lese_pbf(pbf)?;
    ram_marke("osm_lesen");
    let osm_zaehler = osm.zaehler.clone();
    stat.pois_gelesen = osm.zaehler.pois_gelesen;
    let mut ziele = geo_osm::entdoppeln(osm.pois);
    stat.pois = ziele.len() as u64;
    ziele.extend(halte);
    let mut bestand = geo_merge::zusammenfuehren(a, osm.adressen, osm.segmente);
    bestand.ziele = ziele;
    ram_marke("zusammenfuehren");
    let mut meta = meta_neu(release, &quellen)?;
    let de = bestand.adressen.iter().any(|a| a.land.is_some());
    setze_staat(&mut meta, &mut bestand, osm.staat, osm.staaten, de);
    let meta = geo_index::schreibe(&bestand, ziel, meta)?;
    ram_marke("index_schreiben");
    Ok(BauErgebnis {
        meta,
        osm: osm_zaehler,
        merge: bestand.protokoll,
        quellen,
        dauer_sekunden: start.elapsed().as_secs_f64(),
        spitzen_ram_mb: spitzen_ram_mb(),
        ram_je_phase_mb: ram,
        zuordnung_je_land: vec![],
        ziele: stat,
    })
}

/// Bau je Bundesland: jedes Land einzeln einlesen und zusammenführen, nur Objekte des **eigenen** Landes behalten (Land aus der
/// Landesfläche in OSM; Objekte des Nachbarlandes im Auszug und Adressen ohne Landesfläche fallen weg, sie stehen im Auszug des
/// Nachbarn), dann die Teilbestände aneinanderhängen und einmal als Index schreiben. Die Spitze im Speicher ist die des größten
/// Landes plus der bisher angesammelte Bestand, nicht die des ganzen Landes auf einmal.
pub fn bauen_je_land(eingaben: &[LandEingabe], zhv: Option<&Path>, ziel: &Path, release: &str) -> Result<BauErgebnis> {
    let start = Instant::now();
    let mut stat = ZielStatistik::default();
    let mut ram: Vec<(String, u64)> = Vec::new();
    let mut quellen = Vec::new();
    // Adressen und Abschnitte der fertigen Länder liegen auf der Platte, nicht im Arbeitsspeicher
    let mut gesamt = geo_index::Ausgelagert::neu(&ziel.with_extension("ablage"))?;
    let mut protokoll = geo_merge::Protokoll::default();
    let mut osm_summe = geo_osm::Zaehler::default();
    let mut zuordnung: Vec<(String, u64, u64, u64)> = Vec::new();
    let halte = lese_haltestellen(zhv, &mut quellen, &mut stat)?;
    for e in eingaben {
        let mut a = Vec::new();
        if let Some(c) = &e.csv {
            a = lese_csv(c, &mut quellen)?;
        }
        quellen.push(pbf_info(&e.pbf)?);
        let mut osm = geo_osm::lese_pbf(&e.pbf).with_context(|| format!("Land {}", e.land.kuerzel()))?;
        osm_summe.addiere(&osm.zaehler);
        // Landeszuordnung prüfen: Objekte ohne Landesfläche oder aus dem Nachbarland fallen weg, aber nie unbemerkt alle
        let gelesen = osm.adressen.len() as u64;
        let ohne_land = osm.adressen.iter().filter(|k| k.land.is_none()).count() as u64;
        osm.adressen.retain(|k| k.land == Some(e.land));
        if gelesen > 1000 && osm.adressen.is_empty() {
            anyhow::bail!("Land {}: keine einzige OSM-Adresse liegt in der Landesfläche (Fläche nicht zusammensetzbar?), {gelesen} gelesen, {ohne_land} ohne Land", e.land.kuerzel());
        }
        zuordnung.push((
            e.land.kuerzel().to_string(),
            gelesen,
            osm.adressen.len() as u64,
            ohne_land,
        ));
        osm.segmente.retain(|s| s.land == Some(e.land));
        // Orte von Interesse wie Adressen: nur die des eigenen Landes (Land aus der Landesfläche), dann Doppelte entfernen
        stat.pois_gelesen += osm.zaehler.pois_gelesen;
        osm.pois.retain(|p| p.land == Some(e.land));
        let pois = geo_osm::entdoppeln(std::mem::take(&mut osm.pois));
        stat.pois += pois.len() as u64;
        gesamt.ziele.extend(pois);
        a.retain(|k| k.land.map_or(true, |l| l == e.land));
        let mut teil = geo_merge::zusammenfuehren(a, osm.adressen, osm.segmente);
        // ein Staat (Deutschland): keine Staatsnummern je Satz
        teil.strassen.iter_mut().for_each(|x| x.staat = 0);
        teil.adressen.iter_mut().for_each(|x| x.staat = 0);
        protokoll.addiere(std::mem::take(&mut teil.protokoll));
        gesamt.anhaengen(teil)?;
        ram.push((format!("land_{}", e.land.kuerzel()), spitzen_ram_mb().unwrap_or(0)));
    }
    gesamt.ziele.extend(halte);
    gesamt.ziele.iter_mut().for_each(|x| x.staat = 0);
    let mut meta = meta_neu(release, &quellen)?;
    let (code, name) = staat_vorgabe().unwrap_or_else(|| ("DE".into(), "Deutschland".into()));
    (meta.staat_code, meta.staat_name) = (code, name);
    let meta = geo_index::schreibe(&gesamt, ziel, meta)?;
    ram.push(("index_schreiben".into(), spitzen_ram_mb().unwrap_or(0)));
    Ok(BauErgebnis {
        meta,
        osm: osm_summe,
        merge: protokoll,
        quellen,
        dauer_sekunden: start.elapsed().as_secs_f64(),
        spitzen_ram_mb: spitzen_ram_mb(),
        ram_je_phase_mb: ram,
        zuordnung_je_land: zuordnung,
        ziele: stat,
    })
}

/// Mehrere OSM-Auszüge in einem Index: jeder wird für sich gelesen und zusammengeführt, jeder Satz merkt sich seinen Staat.
/// Ohne Vorgabe gilt der Staat, in dem mindestens 90 % des Auszugs liegen.
/// Die Spitze im Speicher ist die des größten Auszugs plus der angesammelte Bestand. Überlappende Auszüge ergeben Doppelte.
pub fn bauen_mehrere(
    auszuege: &[(PathBuf, Option<(String, String)>)],
    ziel: &Path,
    release: &str,
) -> Result<BauErgebnis> {
    let start = Instant::now();
    let mut stat = ZielStatistik::default();
    let mut ram: Vec<(String, u64)> = Vec::new();
    let mut quellen = Vec::new();
    let mut gesamt = geo_merge::Bestand {
        strassen: vec![],
        adressen: vec![],
        abschnitte: vec![],
        ziele: vec![],
        protokoll: Default::default(),
    };
    let mut osm_summe = geo_osm::Zaehler::default();
    let mut staaten: Vec<(String, String)> = Vec::new();
    for (pbf, vorgabe) in auszuege {
        quellen.push(pbf_info(pbf)?);
        let mut osm = geo_osm::lese_pbf(pbf).with_context(|| format!("Auszug {}", pbf.display()))?;
        osm_summe.addiere(&osm.zaehler);
        // viele Auszüge haben keine vollständige Staatsgrenze oder reichen ins Nachbarland: dann gilt die Vorgabe
        let erkannt = vorgabe.clone().or_else(|| osm.staat.clone());
        let mut nummer = |(code, name): &(String, String)| {
            let i = staaten.iter().position(|s| &s.0 == code).unwrap_or_else(|| {
                staaten.push((code.clone(), name.clone()));
                staaten.len() - 1
            });
            i as u16 + 1
        };
        // Nummern des Auszugs -> Nummern des Index; mit Vorgabe (oder einem klaren Staat) gilt dieser für alles
        let ein_staat = erkannt.as_ref().map(&mut nummer);
        let tabelle: Vec<u16> = osm.staaten.iter().map(&mut nummer).collect();
        let staat = |lokal: u16| match vorgabe {
            Some(_) => ein_staat.unwrap_or(0),
            None => match lokal {
                0 => ein_staat.unwrap_or(0),
                n => tabelle[usize::from(n) - 1],
            },
        };
        stat.pois_gelesen += osm.zaehler.pois_gelesen;
        let mut ziele = geo_osm::entdoppeln(std::mem::take(&mut osm.pois));
        stat.pois += ziele.len() as u64;
        ziele.iter_mut().for_each(|z| z.staat = staat(z.staat));
        gesamt.ziele.extend(ziele);
        let teil = geo_merge::zusammenfuehren(vec![], osm.adressen, osm.segmente);
        let versatz = gesamt.strassen.len() as u32;
        gesamt.strassen.extend(teil.strassen.into_iter().map(|mut x| {
            x.staat = staat(x.staat);
            x
        }));
        gesamt.adressen.extend(teil.adressen.into_iter().map(|mut x| {
            x.strasse += versatz;
            x.staat = staat(x.staat);
            x
        }));
        gesamt.abschnitte.extend(teil.abschnitte.into_iter().map(|mut x| {
            x.strasse += versatz;
            x
        }));
        gesamt.protokoll.addiere(teil.protokoll);
        ram.push((
            pbf.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            spitzen_ram_mb().unwrap_or(0),
        ));
    }
    let mut meta = meta_neu(release, &quellen)?;
    if let [(code, name)] = staaten.as_slice() {
        (meta.staat_code, meta.staat_name) = (code.clone(), name.clone());
    }
    meta.staaten = staaten;
    let meta = geo_index::schreibe(&gesamt, ziel, meta)?;
    ram.push(("index_schreiben".into(), spitzen_ram_mb().unwrap_or(0)));
    Ok(BauErgebnis {
        meta,
        osm: osm_summe,
        merge: gesamt.protokoll,
        quellen,
        dauer_sekunden: start.elapsed().as_secs_f64(),
        spitzen_ram_mb: spitzen_ram_mb(),
        ram_je_phase_mb: ram,
        zuordnung_je_land: vec![],
        ziele: stat,
    })
}

/// Baut die synthetische Teststadt (nur für Tests): Index in `ziel`.
pub fn teststadt_bauen(ziel: &Path) -> Result<BauErgebnis> {
    let d = ziel.join("quellen");
    std::fs::create_dir_all(&d)?;
    let pbf = d.join("teststadt.osm.pbf");
    let csv = d.join("amtlich.csv");
    std::fs::write(&pbf, geo_testkit_daten::pbf())?;
    std::fs::write(&csv, geo_testkit_daten::csv())?;
    bauen(&pbf, &[csv], &ziel.join("index"), "test")
}

/// Baut den Gold-Index (nur für Tests): Teststadt-Straßen plus die Gold-Adressen aus ganz Deutschland (`geo_testkit::GOLD`).
pub fn gold_bauen(ziel: &Path) -> Result<BauErgebnis> {
    let d = ziel.join("quellen");
    std::fs::create_dir_all(&d)?;
    let (pbf, csv, gold) = (d.join("teststadt.osm.pbf"), d.join("amtlich.csv"), d.join("gold.csv"));
    std::fs::write(&pbf, geo_testkit::teststadt_pbf())?;
    std::fs::write(&csv, geo_testkit::teststadt_csv())?;
    std::fs::write(&gold, geo_testkit::gold_csv())?;
    bauen(&pbf, &[csv, gold], &ziel.join("index"), "test-gold")
}

/// Baut die synthetische Kieler Fixture (nur für Tests): Straßen, Adressen, Orte von Interesse aus OSM und Haltestellen aus einer zHV-CSV.
pub fn kiel_bauen(ziel: &Path) -> Result<BauErgebnis> {
    let d = ziel.join("quellen");
    std::fs::create_dir_all(&d)?;
    let (pbf, zhv) = (d.join("kiel.osm.pbf"), d.join("zHV_kiel.csv"));
    std::fs::write(&pbf, geo_testkit::kiel_pbf())?;
    std::fs::write(&zhv, geo_testkit::kiel_zhv_csv())?;
    bauen_mit_haltestellen(&pbf, &[], Some(&zhv), &ziel.join("index"), "test-kiel")
}

mod geo_testkit_daten {
    pub fn pbf() -> Vec<u8> {
        geo_testkit::teststadt_pbf()
    }
    pub fn csv() -> String {
        geo_testkit::teststadt_csv()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn teststadt_dateien(d: &Path) -> (PathBuf, PathBuf) {
        let (pbf, csv) = (d.join("t.osm.pbf"), d.join("t.csv"));
        std::fs::write(&pbf, geo_testkit::teststadt_pbf()).unwrap();
        std::fs::write(&csv, geo_testkit::teststadt_csv()).unwrap();
        (pbf, csv)
    }

    /// Hamburg (Stadtstaat, Fläche Ebene 4 ohne Gemeinde) mit zwei Adressen und einer Straße.
    fn hamburg_pbf(d: &Path) -> PathBuf {
        let mut b = geo_testkit::PbfBauer::default();
        for (i, (la, lo)) in [(53.5, 9.9), (53.5, 10.1), (53.7, 10.1), (53.7, 9.9)]
            .iter()
            .enumerate()
        {
            b.knoten(10 + i as i64, *la, *lo, &[]);
        }
        b.weg(1, &[10, 11, 12, 13, 10], &[]);
        b.relation(
            2,
            &[(1, false)],
            &[
                ("boundary", "administrative"),
                ("admin_level", "4"),
                ("name", "Hamburg"),
            ],
        );
        b.knoten(20, 53.55, 10.0, &[]).knoten(21, 53.55, 10.002, &[]);
        b.weg(3, &[20, 21], &[("highway", "residential"), ("name", "Hafenstraße")]);
        b.knoten(
            30,
            53.5501,
            10.001,
            &[("addr:street", "Hafenstraße"), ("addr:housenumber", "1")],
        );
        b.knoten(
            31,
            53.5501,
            10.0015,
            &[("addr:street", "Hafenstraße"), ("addr:housenumber", "2")],
        );
        let p = d.join("hh.osm.pbf");
        std::fs::write(&p, b.schreibe()).unwrap();
        p
    }

    #[test]
    fn kiel_fixture_ziele_pois_und_haltestellen_im_index() {
        let d = tempfile::tempdir().unwrap();
        let e = kiel_bauen(d.path()).unwrap();
        let (st, m) = (&e.ziele, &e.meta);
        // 5 Penny gelesen (4 Filialen, eine als Knoten und als Fläche), Entdopplung: 14 POI; 8 Haltestellen aus 11 zHV-Zeilen
        assert_eq!((st.pois, st.halte), (14, 8), "{st:?}");
        assert_eq!((st.zhv_zeilen, st.zhv_steige_zugaenge), (11, 3));
        assert_eq!((m.pois, m.halte, m.ziele), (14, 8, 22));
        let i = geo_index::Index::open(&d.path().join("index")).unwrap();
        let alle: Vec<_> = (0..i.anzahl_ziele()).map(|k| i.ziel(k)).collect();
        let penny: Vec<_> = alle.iter().filter(|z| z.name == "Penny").collect();
        assert_eq!(
            penny.len(),
            4,
            "Knoten und Fläche der Kieler Filiale sind eins, die anderen drei bleiben"
        );
        assert!(penny
            .iter()
            .all(|z| z.marke.as_deref() == Some("Penny") && z.kette == 0));
        assert!(
            !alle.iter().any(|z| z.name == "Kiel Hbf"),
            "OSM-Bahnhof ist kein POI, Haltestellen kommen aus der zHV"
        );
        assert!(!alle.iter().any(|z| z.name == "Aussichtsbank"));
        let mall = alle.iter().find(|z| z.name == "Sophienhof").unwrap();
        assert!(
            (mall.lat - 54.314).abs() < 0.001 && (mall.lon - 10.133).abs() < 0.001,
            "Mitte der Relation"
        );
        assert_eq!(mall.ort.as_deref(), Some("Kiel"));
        let hbf: Vec<_> = alle
            .iter()
            .filter(|z| z.stop_id.as_deref() == Some("de:01002:49076"))
            .collect();
        assert_eq!(hbf.len(), 1, "eine Zeile je Haltestelle, Bahnsteige sind keine Ziele");
        assert_eq!(hbf[0].name, "Kiel Hauptbahnhof");
        assert_eq!(hbf[0].land, Some(geo_core::Land::SH));
        let uni = alle
            .iter()
            .find(|z| z.name == "Universität Kiel Rechenzentrum")
            .unwrap();
        assert_eq!(uni.adresse.as_deref(), Some("Westring 431"));
        assert_eq!(uni.kategorie, geo_core::Kategorie::Bildung);
    }

    #[test]
    fn je_land_bau_behaelt_nur_pois_des_eigenen_landes_und_haengt_haltestellen_an() {
        let d = tempfile::tempdir().unwrap();
        let (pbf, zhv) = (d.path().join("k.osm.pbf"), d.path().join("z.csv"));
        std::fs::write(&pbf, geo_testkit::kiel_pbf()).unwrap();
        std::fs::write(&zhv, geo_testkit::kiel_zhv_csv()).unwrap();
        // dieselbe Datei als SH und als HH: die POI liegen alle in SH und dürfen nicht doppelt zählen
        let e = bauen_je_land(
            &[
                LandEingabe {
                    land: geo_core::Land::SH,
                    pbf: pbf.clone(),
                    csv: None,
                },
                LandEingabe {
                    land: geo_core::Land::HH,
                    pbf,
                    csv: None,
                },
            ],
            Some(&zhv),
            &d.path().join("i"),
            "x",
        )
        .unwrap();
        assert_eq!((e.ziele.pois, e.ziele.halte), (14, 8));
    }

    #[test]
    fn je_land_bau_ist_gleich_dem_gesamtbau_wenn_ein_land_alles_enthaelt() {
        let d = tempfile::tempdir().unwrap();
        let (pbf, csv) = teststadt_dateien(d.path());
        let gesamt = bauen(&pbf, &[csv.clone()], &d.path().join("a"), "x").unwrap();
        let je = bauen_je_land(
            &[LandEingabe {
                land: geo_core::Land::SH,
                pbf,
                csv: Some(csv),
            }],
            None,
            &d.path().join("b"),
            "x",
        )
        .unwrap();
        assert_eq!(
            (gesamt.meta.strassen, gesamt.meta.adressen, gesamt.meta.abschnitte),
            (je.meta.strassen, je.meta.adressen, je.meta.abschnitte)
        );
        assert_eq!(
            std::fs::read(d.path().join("a/adressen.tab")).unwrap(),
            std::fs::read(d.path().join("b/adressen.tab")).unwrap(),
            "byte-identisch"
        );
        assert_eq!(
            std::fs::read(d.path().join("a/namen.fst")).unwrap(),
            std::fs::read(d.path().join("b/namen.fst")).unwrap()
        );
    }

    #[test]
    fn je_land_bau_fuegt_laender_zusammen_und_behaelt_nur_eigene_objekte() {
        let d = tempfile::tempdir().unwrap();
        let (pbf, csv) = teststadt_dateien(d.path());
        let hh = hamburg_pbf(d.path());
        let nur_sh = bauen_je_land(
            &[LandEingabe {
                land: geo_core::Land::SH,
                pbf: pbf.clone(),
                csv: Some(csv.clone()),
            }],
            None,
            &d.path().join("a"),
            "x",
        )
        .unwrap();
        // Berlin bekommt dieselbe Datei wie SH: alle Objekte liegen in SH (Land aus der Fläche) und dürfen NICHT doppelt zählen
        let drei = bauen_je_land(
            &[
                LandEingabe {
                    land: geo_core::Land::SH,
                    pbf: pbf.clone(),
                    csv: Some(csv),
                },
                LandEingabe {
                    land: geo_core::Land::HH,
                    pbf: hh,
                    csv: None,
                },
                LandEingabe {
                    land: geo_core::Land::BE,
                    pbf,
                    csv: None,
                },
            ],
            None,
            &d.path().join("b"),
            "x",
        )
        .unwrap();
        assert_eq!(
            drei.meta.adressen,
            nur_sh.meta.adressen + 2,
            "zwei Hamburger Adressen, keine Doppelten aus der Berliner Fassung"
        );
        assert_eq!(drei.meta.strassen, nur_sh.meta.strassen + 1);
        assert_eq!(drei.meta.abschnitte, nur_sh.meta.abschnitte + 1);
        assert_eq!(drei.meta.adressen_je_land.get("HH"), Some(&2));
        let i = geo_index::Index::open(&d.path().join("b")).unwrap();
        assert!(geo_suche_frei_pruefung(&i));
    }

    /// Jede Straße verweist auf gültige Adressen, jede Adresse auf eine Straße (Versatz der Kennungen stimmt).
    fn geo_suche_frei_pruefung(i: &geo_index::Index) -> bool {
        (0..i.anzahl_adressen()).all(|a| i.adresse(a).strasse < i.anzahl_strassen())
            && (0..i.anzahl_strassen()).all(|s| {
                let st = i.strasse(s);
                i.adressen_der_strasse(&st).all(|a| a.strasse == s)
            })
    }

    #[test]
    fn teststadt_ende_zu_ende() {
        let d = tempfile::tempdir().unwrap();
        let r = teststadt_bauen(d.path()).unwrap();
        assert_eq!(r.meta.strassen, 9);
        // amtlich: T1 T2 T3 T4 T6 T11 T20 (7); OSM: 10 gültige; verschmolzen: 1,2,3,10(Bahnhof),11A -> 5 gemeinsame
        assert_eq!(r.merge.amtlich_gelesen, 7);
        assert_eq!(r.osm.adressen_ohne_ort, 1);
        let i = geo_index::Index::open(&d.path().join("index")).unwrap();
        assert_eq!(i.anzahl_adressen() as u64, r.meta.adressen);
        assert_eq!(r.merge.konflikte.len(), 1, "Hauptstraße 3 um ~120 m versetzt");
        assert!(r.merge.konflikte[0].anschrift.starts_with("Hauptstraße 3"));
    }

    #[test]
    fn waechter_grenze() {
        assert!(ueber_grenze(13_001, 13_000));
        assert!(!ueber_grenze(13_000, 13_000));
        assert!(!ueber_grenze(99_999, 0), "0 = kein Wächter");
        assert!(rss_mb().unwrap() > 0);
    }

    #[test]
    fn pruefsumme_stimmt() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a");
        std::fs::write(&p, "abc").unwrap();
        assert_eq!(
            sha256_datei(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
