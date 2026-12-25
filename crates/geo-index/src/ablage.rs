//! Woraus der Index geschrieben wird. Der Bestand eines ganzen Landes (21 Mio. Adressen) passt zwar in den Arbeitsspeicher,
//! macht dort aber den größten Teil der Spitze aus. `Ausgelagert` legt Adressen und Abschnitte je Teilbestand in Dateien ab;
//! der Index wird daraus in derselben Reihenfolge geschrieben wie aus dem Speicher (byte-gleich).

use anyhow::{Context, Result};
use geo_core::{Einbahn, Herkunft, Land, Ziel};
use geo_merge::{Abschnitt, Adresse, Bestand, Strasse};
use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub trait Quelle {
    fn strassen(&self) -> &[Strasse];
    fn ziele(&self) -> &[Ziel];
    /// Adressen in ihrer Reihenfolge (nach Straße sortiert, Vertrag von geo-merge)
    fn je_adresse(&self, f: &mut dyn FnMut(&Adresse)) -> Result<()>;
    fn je_abschnitt(&self, f: &mut dyn FnMut(&Abschnitt)) -> Result<()>;
}

impl Quelle for Bestand {
    fn strassen(&self) -> &[Strasse] {
        &self.strassen
    }
    fn ziele(&self) -> &[Ziel] {
        &self.ziele
    }
    fn je_adresse(&self, f: &mut dyn FnMut(&Adresse)) -> Result<()> {
        self.adressen.iter().for_each(f);
        Ok(())
    }
    fn je_abschnitt(&self, f: &mut dyn FnMut(&Abschnitt)) -> Result<()> {
        self.abschnitte.iter().for_each(f);
        Ok(())
    }
}

/// Bestand mit Adressen und Abschnitten auf der Platte; Straßen und Ziele bleiben im Speicher. Die Dateien verschwinden mit
/// dem Wert.
pub struct Ausgelagert {
    pub strassen: Vec<Strasse>,
    pub ziele: Vec<Ziel>,
    ordner: PathBuf,
    adressen: BufWriter<File>,
    abschnitte: BufWriter<File>,
    anzahl_adressen: u64,
    anzahl_abschnitte: u64,
}

const ADRESSEN: &str = "adressen";
const ABSCHNITTE: &str = "abschnitte";

impl Ausgelagert {
    pub fn neu(ordner: &Path) -> Result<Self> {
        fs::create_dir_all(ordner).with_context(|| format!("Ablage {}", ordner.display()))?;
        Ok(Ausgelagert {
            strassen: vec![],
            ziele: vec![],
            ordner: ordner.into(),
            adressen: BufWriter::new(File::create(ordner.join(ADRESSEN))?),
            abschnitte: BufWriter::new(File::create(ordner.join(ABSCHNITTE))?),
            anzahl_adressen: 0,
            anzahl_abschnitte: 0,
        })
    }

    /// Hängt einen Teilbestand an; seine Straßennummern zählen ab 0 und werden verschoben.
    pub fn anhaengen(&mut self, teil: Bestand) -> Result<()> {
        let versatz = self.strassen.len() as u32;
        self.strassen.extend(teil.strassen);
        self.ziele.extend(teil.ziele);
        for mut a in teil.adressen {
            a.strasse += versatz;
            schreibe_adresse(&mut self.adressen, &a)?;
            self.anzahl_adressen += 1;
        }
        for mut a in teil.abschnitte {
            a.strasse += versatz;
            schreibe_abschnitt(&mut self.abschnitte, &a)?;
            self.anzahl_abschnitte += 1;
        }
        self.adressen.flush()?;
        self.abschnitte.flush()?;
        Ok(())
    }

    fn lesen(&self, name: &str) -> Result<BufReader<File>> {
        Ok(BufReader::with_capacity(1 << 20, File::open(self.ordner.join(name))?))
    }
}

impl Drop for Ausgelagert {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.ordner);
    }
}

impl Quelle for Ausgelagert {
    fn strassen(&self) -> &[Strasse] {
        &self.strassen
    }
    fn ziele(&self) -> &[Ziel] {
        &self.ziele
    }
    fn je_adresse(&self, f: &mut dyn FnMut(&Adresse)) -> Result<()> {
        let mut r = self.lesen(ADRESSEN)?;
        for _ in 0..self.anzahl_adressen {
            f(&lese_adresse(&mut r).context("Ablage: Adressen")?);
        }
        Ok(())
    }
    fn je_abschnitt(&self, f: &mut dyn FnMut(&Abschnitt)) -> Result<()> {
        let mut r = self.lesen(ABSCHNITTE)?;
        for _ in 0..self.anzahl_abschnitte {
            f(&lese_abschnitt(&mut r).context("Ablage: Abschnitte")?);
        }
        Ok(())
    }
}

fn zahl<const N: usize>(r: &mut impl Read) -> Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

fn schreibe_text(w: &mut impl Write, s: &str) -> Result<()> {
    w.write_all(&u32::try_from(s.len())?.to_le_bytes())?;
    w.write_all(s.as_bytes())?;
    Ok(())
}

fn lese_text(r: &mut impl Read) -> Result<String> {
    let mut b = vec![0; u32::from_le_bytes(zahl(r)?) as usize];
    r.read_exact(&mut b)?;
    Ok(String::from_utf8(b)?)
}

fn schreibe_adresse(w: &mut impl Write, a: &Adresse) -> Result<()> {
    let land = a
        .land
        .and_then(|l| Land::ALLE.iter().position(|x| *x == l))
        .map_or(0, |i| i as u8 + 1);
    w.write_all(&a.strasse.to_le_bytes())?;
    w.write_all(&a.staat.to_le_bytes())?;
    w.write_all(&[a.herkunft.0, land, u8::from(a.plz.is_some())])?;
    w.write_all(&a.lat.to_le_bytes())?;
    w.write_all(&a.lon.to_le_bytes())?;
    schreibe_text(w, &a.hausnummer)?;
    if let Some(p) = &a.plz {
        schreibe_text(w, p)?;
    }
    Ok(())
}

fn lese_adresse(r: &mut impl Read) -> Result<Adresse> {
    let strasse = u32::from_le_bytes(zahl(r)?);
    let staat = u16::from_le_bytes(zahl(r)?);
    let [herkunft, land, mit_plz] = zahl(r)?;
    let lat = f64::from_le_bytes(zahl(r)?);
    let lon = f64::from_le_bytes(zahl(r)?);
    let hausnummer = lese_text(r)?;
    let plz = if mit_plz == 1 {
        Some(Arc::from(lese_text(r)?))
    } else {
        None
    };
    Ok(Adresse {
        strasse,
        hausnummer,
        plz,
        lat,
        lon,
        herkunft: Herkunft(herkunft),
        land: (land > 0).then(|| Land::ALLE[usize::from(land) - 1]),
        staat,
    })
}

fn schreibe_abschnitt(w: &mut impl Write, a: &Abschnitt) -> Result<()> {
    w.write_all(&a.strasse.to_le_bytes())?;
    w.write_all(&a.way_id.to_le_bytes())?;
    for m in [a.maxspeed, a.maxspeed_vor, a.maxspeed_zurueck] {
        w.write_all(&[u8::from(m.is_some())])?;
        w.write_all(&m.unwrap_or(0).to_le_bytes())?;
    }
    w.write_all(&[a.einbahn.code() as u8, u8::from(a.oeffentlich)])?;
    schreibe_text(w, &a.highway)?;
    w.write_all(&u32::try_from(a.punkte.len())?.to_le_bytes())?;
    for &(la, lo) in &a.punkte {
        w.write_all(&la.to_le_bytes())?;
        w.write_all(&lo.to_le_bytes())?;
    }
    Ok(())
}

fn lese_abschnitt(r: &mut impl Read) -> Result<Abschnitt> {
    let strasse = u32::from_le_bytes(zahl(r)?);
    let way_id = i64::from_le_bytes(zahl(r)?);
    let mut tempo = [None; 3];
    for t in &mut tempo {
        let [da] = zahl(r)?;
        let wert = u16::from_le_bytes(zahl(r)?);
        *t = (da == 1).then_some(wert);
    }
    let [maxspeed, maxspeed_vor, maxspeed_zurueck] = tempo;
    let [einbahn, oeffentlich] = zahl(r)?;
    let highway = lese_text(r)?;
    let n = u32::from_le_bytes(zahl(r)?);
    let mut punkte = Vec::with_capacity(n as usize);
    for _ in 0..n {
        punkte.push((f64::from_le_bytes(zahl(r)?), f64::from_le_bytes(zahl(r)?)));
    }
    Ok(Abschnitt {
        strasse,
        way_id,
        highway,
        maxspeed,
        maxspeed_vor,
        maxspeed_zurueck,
        einbahn: Einbahn::aus_code(u32::from(einbahn)),
        oeffentlich: oeffentlich == 1,
        punkte,
    })
}
