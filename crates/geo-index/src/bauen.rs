use crate::{e7, phonetik_schluessel, trigramme, zelle, zellschluessel, FORMAT};
use anyhow::Result;
use geo_core::{normalisiere_kompakt, normalisiere_strasse};
use geo_merge::Bestand;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Meta {
    pub format: u32,
    pub release: String,
    pub gebaut_am: u64,
    pub strassen: u64,
    pub adressen: u64,
    pub abschnitte: u64,
    pub orte: u64,
    /// Ziele der einheitlichen Suche (Orte von Interesse und Haltestellen), ab Format 4
    #[serde(default)]
    pub ziele: u64,
    #[serde(default)]
    pub pois: u64,
    #[serde(default)]
    pub halte: u64,
    /// Adressen je Bundesland (Kürzel, "?" = unbekannt)
    pub adressen_je_land: BTreeMap<String, u64>,
    /// Staat des Bestands (ISO 3166-1, Name in Landessprache); leer, wenn nicht eindeutig
    #[serde(default)]
    pub staat_code: String,
    #[serde(default)]
    pub staat_name: String,
    /// Staaten eines Bestands aus mehreren Auszügen (ISO-Kennung, Name); die Sätze verweisen mit ihrer Nummer ab 1 darauf
    #[serde(default)]
    pub staaten: Vec<(String, String)>,
    /// Formen der Postleitzahlen im Bestand (`geo_core::postleitzahl`)
    #[serde(default)]
    pub plz_formen: Vec<String>,
    /// Beschreibung der Quellen (Name, Stand, Prüfsumme), vom Aufrufer gefüllt
    pub quellen: Vec<serde_json::Value>,
}

pub(crate) struct Zeichenkette {
    pub(crate) daten: Vec<u8>,
}

impl Zeichenkette {
    pub(crate) fn add(&mut self, s: &str) -> (u32, u32) {
        let o = self.daten.len() as u32;
        self.daten.extend_from_slice(s.as_bytes());
        (o, s.len() as u32)
    }
}

fn u32s(v: &mut Vec<u8>, felder: &[u32]) {
    for f in felder {
        v.extend_from_slice(&f.to_le_bytes());
    }
}

fn i32s(v: &mut Vec<u8>, f: i32) {
    v.extend_from_slice(&f.to_le_bytes());
}

fn schreibe_datei(dir: &Path, name: &str, daten: &[u8]) -> Result<()> {
    let mut f = BufWriter::new(File::create(dir.join(name))?);
    f.write_all(daten)?;
    f.flush()?;
    Ok(())
}

/// Schreibt FST und Postings: Schlüssel -> Kennungsliste (sortiert, ohne Doppelte).
fn schreibe_postings(dir: &Path, basis: &str, mut map: BTreeMap<String, Vec<u32>>) -> Result<()> {
    let mut fst = fst::MapBuilder::new(BufWriter::new(File::create(dir.join(format!("{basis}.fst")))?))?;
    let mut post = BufWriter::new(File::create(dir.join(format!("{basis}.post")))?);
    let mut offset = 0u64;
    for (k, ids) in &mut map {
        ids.sort_unstable();
        ids.dedup();
        fst.insert(k.as_bytes(), offset)?;
        post.write_all(&(ids.len() as u32).to_le_bytes())?;
        for i in ids.iter() {
            post.write_all(&i.to_le_bytes())?;
        }
        offset += 4 + 4 * ids.len() as u64;
    }
    fst.finish()?;
    post.flush()?;
    Ok(())
}

fn schreibe_gitter(dir: &Path, name: &str, mut eintraege: Vec<(u64, u32)>) -> Result<()> {
    eintraege.sort_unstable();
    eintraege.dedup();
    let mut b = Vec::with_capacity(eintraege.len() * 12);
    for (z, id) in eintraege {
        b.extend_from_slice(&z.to_le_bytes());
        b.extend_from_slice(&id.to_le_bytes());
    }
    schreibe_datei(dir, name, &b)
}

/// Schreibt den Index nach `dir` (muss existieren). Der Aufrufer baut in ein Staging-Verzeichnis und benennt um.
pub fn schreibe(bestand: &Bestand, dir: &Path, mut meta: Meta) -> Result<Meta> {
    fs::create_dir_all(dir)?;
    anyhow::ensure!(meta.staaten.len() < 0xffff, "zu viele Staaten");
    let mut text = Zeichenkette { daten: Vec::new() };
    let mut st = Vec::with_capacity(bestand.strassen.len() * crate::STRASSE_B);
    let mut ad = Vec::with_capacity(bestand.adressen.len() * crate::ADRESSE_B);
    let mut je_land: BTreeMap<String, u64> = BTreeMap::new();
    // Ziele zuerst: ihre Hilfstabellen werden vor den großen Straßentabellen wieder freigegeben (Spitze im Arbeitsspeicher)
    crate::ziele::schreibe_ziele(dir, &bestand.ziele, &mut text)?;

    // Adressen sind nach Straße sortiert (Vertrag von geo-merge)
    let mut start = vec![0u32; bestand.strassen.len() + 1];
    for a in &bestand.adressen {
        start[a.strasse as usize + 1] += 1;
    }
    for i in 0..bestand.strassen.len() {
        start[i + 1] += start[i];
    }
    let mut adr_gitter = Vec::with_capacity(bestand.adressen.len());
    for (i, a) in bestand.adressen.iter().enumerate() {
        let (ho, hl) = text.add(&a.hausnummer);
        let (po, pl) = a.plz.as_deref().map_or((0, 0), |p| text.add(p));
        let (lat, lon) = (e7(a.lat), e7(a.lon));
        let land = a.land.map_or(0u32, |l| {
            1 + geo_core::Land::ALLE.iter().position(|x| *x == l).unwrap() as u32
        });
        u32s(&mut ad, &[ho, hl, po, pl]);
        i32s(&mut ad, lat);
        i32s(&mut ad, lon);
        u32s(
            &mut ad,
            &[
                u32::from(a.herkunft.0) | land << 8 | u32::from(a.staat) << 16,
                a.strasse,
            ],
        );
        let (la, lo) = zelle(lat, lon);
        adr_gitter.push((zellschluessel(la, lo), i as u32));
        *je_land
            .entry(a.land.map_or("?", |l| l.kuerzel()).to_string())
            .or_default() += 1;
    }

    let mut namen: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut tri: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut pho: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut orte: BTreeMap<String, u64> = BTreeMap::new();
    for (i, s) in bestand.strassen.iter().enumerate() {
        let id = i as u32;
        let (no, nl) = text.add(&s.name);
        let (oo, ol) = text.add(&s.ort);
        let (po, pl) = s.plz.as_deref().map_or((0, 0), |p| text.add(p));
        let land = s.land.map_or(0u32, |l| {
            1 + geo_core::Land::ALLE.iter().position(|x| *x == l).unwrap() as u32
        });
        u32s(&mut st, &[no, nl, oo, ol, po, pl]);
        i32s(&mut st, e7(s.lat));
        i32s(&mut st, e7(s.lon));
        u32s(
            &mut st,
            &[start[i], start[i + 1] - start[i], land | u32::from(s.staat) << 8],
        );
        for n in std::iter::once(&s.name).chain(s.aliase.iter()) {
            let kompakt = normalisiere_strasse(n).replace(' ', "");
            namen.entry(kompakt.clone()).or_default().push(id);
            for t in trigramme(&kompakt) {
                tri.entry(t).or_default().push(id);
            }
            for k in phonetik_schluessel(n) {
                pho.entry(k).or_default().push(id);
            }
        }
        *orte.entry(normalisiere_kompakt(&s.ort)).or_default() += 1;
    }

    let mut ab = Vec::with_capacity(bestand.abschnitte.len() * crate::ABSCHNITT_B);
    let mut punkte = Vec::new();
    let mut seg_gitter = Vec::new();
    let mut n_punkte = 0u32;
    for (i, a) in bestand.abschnitte.iter().enumerate() {
        let (ho, hl) = text.add(&a.highway);
        // Bits 0-1: Einbahn (0 nein, 1 vor, 2 zurück, 3 wechselnd), Bit 2: öffentlich
        let flags = a.einbahn.code() | u32::from(a.oeffentlich) << 2;
        u32s(
            &mut ab,
            &[
                a.strasse,
                a.way_id as u32,
                (a.way_id >> 32) as u32,
                n_punkte,
                a.punkte.len() as u32,
                u32::from(a.maxspeed.unwrap_or(0)) | flags << 16,
                ho,
                hl,
                u32::from(a.maxspeed_vor.unwrap_or(0)) | u32::from(a.maxspeed_zurueck.unwrap_or(0)) << 16,
                0,
            ],
        );
        let mut zellen = Vec::new();
        for &(la, lo) in &a.punkte {
            let (lat, lon) = (e7(la), e7(lo));
            i32s(&mut punkte, lat);
            i32s(&mut punkte, lon);
            zellen.push(zelle(lat, lon));
        }
        // Zellen zwischen aufeinanderfolgenden Punkten ausfüllen (Stützstellen alle ~50 m)
        for w in a.punkte.windows(2) {
            let schritte = ((geo_core::haversine_km(w[0].0, w[0].1, w[1].0, w[1].1) * 1000.0) / 50.0)
                .ceil()
                .max(1.0) as u32;
            for k in 1..schritte {
                let t = f64::from(k) / f64::from(schritte);
                zellen.push(zelle(
                    e7(w[0].0 + (w[1].0 - w[0].0) * t),
                    e7(w[0].1 + (w[1].1 - w[0].1) * t),
                ));
            }
        }
        zellen.sort_unstable();
        zellen.dedup();
        seg_gitter.extend(zellen.into_iter().map(|(la, lo)| (zellschluessel(la, lo), i as u32)));
        n_punkte += a.punkte.len() as u32;
    }

    // Verweise haben 32 Bit: darüber hinaus wäre der Index still kaputt
    anyhow::ensure!(
        u32::try_from(text.daten.len()).is_ok(),
        "Zeichenketten über 4 GiB: Bestand in mehrere Indizes teilen"
    );
    schreibe_datei(dir, "strings.bin", &text.daten)?;
    schreibe_datei(dir, "strassen.tab", &st)?;
    schreibe_datei(dir, "adressen.tab", &ad)?;
    schreibe_datei(dir, "abschnitte.tab", &ab)?;
    schreibe_datei(dir, "punkte.bin", &punkte)?;
    schreibe_gitter(dir, "grid_adressen.bin", adr_gitter)?;
    schreibe_gitter(dir, "grid_abschnitte.bin", seg_gitter)?;
    schreibe_postings(dir, "namen", namen)?;
    schreibe_postings(dir, "trigramm", tri)?;
    schreibe_postings(dir, "phonetik", pho)?;
    let mut orte_fst = fst::MapBuilder::new(BufWriter::new(File::create(dir.join("orte.fst"))?))?;
    for (k, n) in &orte {
        orte_fst.insert(k.as_bytes(), *n)?;
    }
    orte_fst.finish()?;

    meta.format = FORMAT;
    // je Staat ermittelt: die Form eines kleinen Landes ginge sonst neben den großen unter (Schwelle 1 %)
    let mut formen = std::collections::BTreeSet::new();
    for staat in bestand
        .adressen
        .iter()
        .map(|a| a.staat)
        .collect::<std::collections::BTreeSet<_>>()
    {
        let plz = bestand
            .adressen
            .iter()
            .filter(|a| a.staat == staat)
            .filter_map(|a| a.plz.as_deref());
        formen.extend(geo_core::postleitzahl::PlzFormen::aus_daten(plz));
    }
    meta.plz_formen = formen.into_iter().collect();
    meta.strassen = bestand.strassen.len() as u64;
    meta.adressen = bestand.adressen.len() as u64;
    meta.abschnitte = bestand.abschnitte.len() as u64;
    meta.orte = orte.len() as u64;
    meta.ziele = bestand.ziele.len() as u64;
    meta.halte = bestand
        .ziele
        .iter()
        .filter(|z| z.art == geo_core::ZielArt::Halt)
        .count() as u64;
    meta.pois = meta.ziele - meta.halte;
    meta.adressen_je_land = je_land;
    schreibe_datei(dir, "meta.json", &serde_json::to_vec_pretty(&meta)?)?;
    Ok(meta)
}
