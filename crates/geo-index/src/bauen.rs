use crate::{e7, phonetik_schluessel, trigramme, zelle, zellschluessel, Quelle, FORMAT};
use anyhow::Result;
use geo_core::{normalisiere_kompakt, normalisiere_strasse, postleitzahl::PlzZaehler};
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

/// Datei, die beim Entstehen geschrieben wird (nichts davon wird gesammelt); ein Schreibfehler zeigt sich bei `fertig`.
struct Ausgabe {
    datei: BufWriter<File>,
    laenge: u64,
    fehler: Option<std::io::Error>,
}

impl Ausgabe {
    fn neu(dir: &Path, name: &str) -> Result<Self> {
        Ok(Ausgabe {
            datei: BufWriter::new(File::create(dir.join(name))?),
            laenge: 0,
            fehler: None,
        })
    }

    fn schreibe(&mut self, b: &[u8]) {
        self.laenge += b.len() as u64;
        if let Err(e) = self.datei.write_all(b) {
            self.fehler.get_or_insert(e);
        }
    }

    fn fertig(mut self) -> Result<()> {
        if let Some(e) = self.fehler {
            return Err(e.into());
        }
        self.datei.flush()?;
        Ok(())
    }
}

/// `strings.bin`: jede Zeichenkette wird angehängt und als (Anfang, Länge) verwiesen.
pub(crate) struct Zeichenkette(Ausgabe);

impl Zeichenkette {
    pub(crate) fn add(&mut self, s: &str) -> (u32, u32) {
        let o = self.0.laenge as u32;
        self.0.schreibe(s.as_bytes());
        (o, s.len() as u32)
    }
}

fn u32s(v: &mut Ausgabe, felder: &[u32]) {
    for f in felder {
        v.schreibe(&f.to_le_bytes());
    }
}

fn i32s(v: &mut Ausgabe, f: i32) {
    v.schreibe(&f.to_le_bytes());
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
    let mut b = Ausgabe::neu(dir, name)?;
    for (z, id) in eintraege {
        b.schreibe(&z.to_le_bytes());
        b.schreibe(&id.to_le_bytes());
    }
    b.fertig()
}

/// Schreibt den Index nach `dir` (muss existieren). Der Aufrufer baut in ein Staging-Verzeichnis und benennt um.
pub fn schreibe<Q: Quelle>(bestand: &Q, dir: &Path, mut meta: Meta) -> Result<Meta> {
    fs::create_dir_all(dir)?;
    anyhow::ensure!(meta.staaten.len() < 0xffff, "zu viele Staaten");
    let strassen = bestand.strassen();
    let ziele = bestand.ziele();
    let mut text = Zeichenkette(Ausgabe::neu(dir, "strings.bin")?);
    let mut je_land: BTreeMap<String, u64> = BTreeMap::new();
    // Ziele zuerst: ihre Hilfstabellen werden vor den großen Straßentabellen wieder freigegeben (Spitze im Arbeitsspeicher)
    crate::ziele::schreibe_ziele(dir, ziele, &mut text)?;

    // Adressen sind nach Straße sortiert (Vertrag von geo-merge)
    let mut ad = Ausgabe::neu(dir, "adressen.tab")?;
    let mut start = vec![0u32; strassen.len() + 1];
    let mut adr_gitter: Vec<(u64, u32)> = Vec::new();
    // je Staat ermittelt: die Form eines kleinen Landes ginge sonst neben den großen unter (Schwelle 1 %)
    let mut plz_je_staat: BTreeMap<u16, PlzZaehler> = BTreeMap::new();
    let mut n_adressen = 0u32;
    bestand.je_adresse(&mut |a| {
        start[a.strasse as usize + 1] += 1;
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
        adr_gitter.push((zellschluessel(la, lo), n_adressen));
        n_adressen += 1;
        *je_land
            .entry(a.land.map_or("?", |l| l.kuerzel()).to_string())
            .or_default() += 1;
        let zaehler = plz_je_staat.entry(a.staat).or_default();
        if let Some(p) = a.plz.as_deref() {
            zaehler.zaehle(p);
        }
    })?;
    ad.fertig()?;
    for i in 0..strassen.len() {
        start[i + 1] += start[i];
    }
    schreibe_gitter(dir, "grid_adressen.bin", adr_gitter)?;

    let mut namen: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut tri: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut pho: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut orte: BTreeMap<String, u64> = BTreeMap::new();
    let mut st = Ausgabe::neu(dir, "strassen.tab")?;
    for (i, s) in strassen.iter().enumerate() {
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
    st.fertig()?;
    drop(start);

    let mut ab = Ausgabe::neu(dir, "abschnitte.tab")?;
    let mut punkte = Ausgabe::neu(dir, "punkte.bin")?;
    let mut seg_gitter = Vec::new();
    let mut n_punkte = 0u32;
    let mut n_abschnitte = 0u32;
    bestand.je_abschnitt(&mut |a| {
        let i = n_abschnitte;
        n_abschnitte += 1;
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
        seg_gitter.extend(zellen.into_iter().map(|(la, lo)| (zellschluessel(la, lo), i)));
        n_punkte += a.punkte.len() as u32;
    })?;
    ab.fertig()?;
    punkte.fertig()?;
    schreibe_gitter(dir, "grid_abschnitte.bin", seg_gitter)?;

    // Verweise haben 32 Bit: darüber hinaus wäre der Index still kaputt
    anyhow::ensure!(
        u32::try_from(text.0.laenge).is_ok(),
        "Zeichenketten über 4 GiB: Bestand in mehrere Indizes teilen"
    );
    text.0.fertig()?;
    schreibe_postings(dir, "namen", namen)?;
    schreibe_postings(dir, "trigramm", tri)?;
    schreibe_postings(dir, "phonetik", pho)?;
    let mut orte_fst = fst::MapBuilder::new(BufWriter::new(File::create(dir.join("orte.fst"))?))?;
    for (k, n) in &orte {
        orte_fst.insert(k.as_bytes(), *n)?;
    }
    orte_fst.finish()?;

    meta.format = FORMAT;
    let formen: std::collections::BTreeSet<String> = plz_je_staat.into_values().flat_map(PlzZaehler::formen).collect();
    meta.plz_formen = formen.into_iter().collect();
    meta.strassen = strassen.len() as u64;
    meta.adressen = u64::from(n_adressen);
    meta.abschnitte = u64::from(n_abschnitte);
    meta.orte = orte.len() as u64;
    meta.ziele = ziele.len() as u64;
    meta.halte = ziele.iter().filter(|z| z.art == geo_core::ZielArt::Halt).count() as u64;
    meta.pois = meta.ziele - meta.halte;
    meta.adressen_je_land = je_land;
    schreibe_datei(dir, "meta.json", &serde_json::to_vec_pretty(&meta)?)?;
    Ok(meta)
}
