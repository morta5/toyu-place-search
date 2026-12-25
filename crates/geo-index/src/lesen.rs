use crate::bauen::Meta;
use crate::{zelle, zellschluessel, ABSCHNITT_B, ADRESSE_B, FORMAT, GRID_B, STRASSE_B};
use anyhow::{bail, Context, Result};
use fst::{
    automaton::{Levenshtein, Str},
    Automaton, IntoStreamer, Map, Streamer,
};
use geo_core::{Herkunft, Land};
use memmap2::Mmap;
use std::{fs::File, path::Path};

pub(crate) fn mmap(dir: &Path, name: &str) -> Result<Mmap> {
    let f = File::open(dir.join(name)).with_context(|| format!("Indexdatei {name} fehlt"))?;
    // Sicherheit: Dateien eines Releases werden nie verändert, nur ersetzt (neues Verzeichnis).
    Ok(unsafe { Mmap::map(&f)? })
}

pub(crate) fn fst_map(dir: &Path, name: &str) -> Result<Map<Mmap>> {
    Ok(Map::new(mmap(dir, name)?)?)
}

pub(crate) fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

pub(crate) fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

pub struct Index {
    pub meta: Meta,
    pub(crate) strings: Mmap,
    strassen: Mmap,
    adressen: Mmap,
    abschnitte: Mmap,
    punkte: Mmap,
    grid_a: Mmap,
    grid_s: Mmap,
    namen: Map<Mmap>,
    namen_post: Mmap,
    tri: Map<Mmap>,
    tri_post: Mmap,
    pho: Map<Mmap>,
    pho_post: Mmap,
    orte: Map<Mmap>,
    ortsliste: std::sync::OnceLock<Vec<(String, String, String)>>,
    strassen_je_ort: std::sync::OnceLock<std::collections::HashMap<String, Vec<u32>>>,
    pub(crate) ziele: Option<crate::ziele::ZielDaten>,
}

#[derive(Clone, Debug)]
pub struct StrasseRef {
    pub id: u32,
    pub name: String,
    pub ort: String,
    pub plz: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub land: Option<Land>,
    pub adressen_start: u32,
    pub adressen_anzahl: u32,
    pub staat: u16,
}

#[derive(Clone, Debug)]
pub struct AdresseRef {
    pub id: u32,
    pub strasse: u32,
    pub hausnummer: String,
    pub plz: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub herkunft: Herkunft,
    pub land: Option<Land>,
    pub staat: u16,
}

#[derive(Clone, Debug)]
pub struct AbschnittRef {
    pub id: u32,
    pub strasse: u32,
    pub way_id: i64,
    /// nur, wenn am Weg eindeutig angegeben
    pub maxspeed: Option<u16>,
    pub maxspeed_vor: Option<u16>,
    pub maxspeed_zurueck: Option<u16>,
    pub einbahn: geo_core::Einbahn,
    pub oeffentlich: bool,
    pub highway: String,
    pub punkte: Vec<(f64, f64)>,
}

pub(crate) fn land_aus(code: u32) -> Option<Land> {
    (code > 0).then(|| Land::ALLE[(code - 1) as usize % 16])
}

impl Index {
    pub fn open(dir: &Path) -> Result<Index> {
        let meta: Meta = serde_json::from_slice(&std::fs::read(dir.join("meta.json")).context("meta.json fehlt")?)?;
        if meta.format != FORMAT && meta.format != 3 {
            bail!(
                "Indexformat {} nicht unterstützt (erwartet {FORMAT} oder 3)",
                meta.format
            );
        }
        let i = Index {
            strings: mmap(dir, "strings.bin")?,
            strassen: mmap(dir, "strassen.tab")?,
            adressen: mmap(dir, "adressen.tab")?,
            abschnitte: mmap(dir, "abschnitte.tab")?,
            punkte: mmap(dir, "punkte.bin")?,
            grid_a: mmap(dir, "grid_adressen.bin")?,
            grid_s: mmap(dir, "grid_abschnitte.bin")?,
            namen: fst_map(dir, "namen.fst")?,
            namen_post: mmap(dir, "namen.post")?,
            tri: fst_map(dir, "trigramm.fst")?,
            tri_post: mmap(dir, "trigramm.post")?,
            pho: fst_map(dir, "phonetik.fst")?,
            pho_post: mmap(dir, "phonetik.post")?,
            orte: fst_map(dir, "orte.fst")?,
            ortsliste: Default::default(),
            strassen_je_ort: Default::default(),
            ziele: if meta.format >= 4 {
                Some(crate::ziele::ZielDaten::oeffnen(dir)?)
            } else {
                None
            },
            meta,
        };
        i.pruefe()?;
        Ok(i)
    }

    /// Strukturprüfung: Größen passen zu den Zählern der `meta.json`, Verweise liegen im Bereich.
    pub fn pruefe(&self) -> Result<()> {
        let m = &self.meta;
        for (name, laenge, satz, soll) in [
            ("strassen.tab", self.strassen.len(), STRASSE_B, m.strassen),
            ("adressen.tab", self.adressen.len(), ADRESSE_B, m.adressen),
            ("abschnitte.tab", self.abschnitte.len(), ABSCHNITT_B, m.abschnitte),
        ] {
            if laenge != satz * soll as usize {
                bail!("{name}: Größe {laenge} passt nicht zu {soll} Datensätzen");
            }
        }
        if self.grid_a.len() % GRID_B != 0 || self.grid_s.len() % GRID_B != 0 || self.punkte.len() % 8 != 0 {
            bail!("Gitter- oder Punktdatei hat unpassende Größe");
        }
        if let Some(z) = &self.ziele {
            if z.tab.len() as u64 != crate::ziele::ZIEL_B as u64 * m.ziele {
                bail!("ziele.tab: Größe {} passt nicht zu {} Zielen", z.tab.len(), m.ziele);
            }
        }
        if self.orte.len() as u64 != m.orte {
            bail!("Orte: {} statt {}", self.orte.len(), m.orte);
        }
        if m.adressen > 0 {
            let letzte = self.adresse(m.adressen as u32 - 1);
            if u64::from(letzte.strasse) >= m.strassen {
                bail!("Adresse verweist auf unbekannte Straße");
            }
        }
        Ok(())
    }

    pub fn anzahl_strassen(&self) -> u32 {
        self.meta.strassen as u32
    }

    pub fn anzahl_adressen(&self) -> u32 {
        self.meta.adressen as u32
    }

    pub(crate) fn text(&self, off: u32, len: u32) -> &str {
        std::str::from_utf8(&self.strings[off as usize..(off + len) as usize]).unwrap_or("")
    }

    /// ISO-Kennung und Name des Staats eines Satzes; `None`, wenn der Bestand keinen kennt.
    pub fn staat(&self, nummer: u16) -> Option<(&str, &str)> {
        match nummer {
            0 => Some((self.meta.staat_code.as_str(), self.meta.staat_name.as_str())).filter(|s| !s.0.is_empty()),
            n => self
                .meta
                .staaten
                .get(usize::from(n) - 1)
                .map(|s| (s.0.as_str(), s.1.as_str())),
        }
    }

    pub fn strasse(&self, id: u32) -> StrasseRef {
        let b = &self.strassen[id as usize * STRASSE_B..(id as usize + 1) * STRASSE_B];
        let f = |i: usize| u32_at(b, i * 4);
        StrasseRef {
            id,
            name: self.text(f(0), f(1)).into(),
            ort: self.text(f(2), f(3)).into(),
            plz: (f(5) > 0).then(|| self.text(f(4), f(5)).into()),
            lat: f64::from(i32_at(b, 24)) / 1e7,
            lon: f64::from(i32_at(b, 28)) / 1e7,
            adressen_start: f(8),
            adressen_anzahl: f(9),
            land: land_aus(f(10) & 0xff),
            staat: (f(10) >> 8) as u16,
        }
    }

    pub fn adresse(&self, id: u32) -> AdresseRef {
        let b = &self.adressen[id as usize * ADRESSE_B..(id as usize + 1) * ADRESSE_B];
        let f = |i: usize| u32_at(b, i * 4);
        AdresseRef {
            id,
            strasse: f(7),
            hausnummer: self.text(f(0), f(1)).into(),
            plz: (f(3) > 0).then(|| self.text(f(2), f(3)).into()),
            lat: f64::from(i32_at(b, 16)) / 1e7,
            lon: f64::from(i32_at(b, 20)) / 1e7,
            herkunft: Herkunft((f(6) & 0xff) as u8),
            land: land_aus(f(6) >> 8 & 0xff),
            staat: (f(6) >> 16) as u16,
        }
    }

    pub fn adressen_der_strasse(&self, s: &StrasseRef) -> impl Iterator<Item = AdresseRef> + '_ {
        (s.adressen_start..s.adressen_start + s.adressen_anzahl).map(move |i| self.adresse(i))
    }

    pub fn abschnitt(&self, id: u32) -> AbschnittRef {
        let b = &self.abschnitte[id as usize * ABSCHNITT_B..(id as usize + 1) * ABSCHNITT_B];
        let f = |i: usize| u32_at(b, i * 4);
        let (start, n) = (f(3) as usize, f(4) as usize);
        let punkte = (start..start + n)
            .map(|p| {
                (
                    f64::from(i32_at(&self.punkte, p * 8)) / 1e7,
                    f64::from(i32_at(&self.punkte, p * 8 + 4)) / 1e7,
                )
            })
            .collect();
        AbschnittRef {
            id,
            strasse: f(0),
            way_id: i64::from(f(1)) | i64::from(f(2)) << 32,
            maxspeed: (f(5) & 0xffff > 0).then(|| (f(5) & 0xffff) as u16),
            maxspeed_vor: (f(8) & 0xffff > 0).then(|| (f(8) & 0xffff) as u16),
            maxspeed_zurueck: (f(8) >> 16 > 0).then(|| (f(8) >> 16) as u16),
            einbahn: geo_core::Einbahn::aus_code(f(5) >> 16 & 3),
            oeffentlich: f(5) >> 16 & 4 == 4,
            highway: self.text(f(6), f(7)).into(),
            punkte,
        }
    }

    fn post(&self, post: &Mmap, off: u64) -> Vec<u32> {
        let o = off as usize;
        let n = u32_at(post, o) as usize;
        (0..n).map(|i| u32_at(post, o + 4 + 4 * i)).collect()
    }

    /// Straßen mit genau diesem kompakten Namen (Alias eingeschlossen).
    pub fn namen_exakt(&self, kompakt: &str) -> Vec<u32> {
        self.namen
            .get(kompakt)
            .map(|o| self.post(&self.namen_post, o))
            .unwrap_or_default()
    }

    /// Kennungen aller Namen, die mit `praefix` beginnen; bricht nach `max_namen` Schlüsseln ab.
    pub fn namen_praefix(&self, praefix: &str, max_namen: usize) -> Vec<u32> {
        let mut s = self.namen.search(Str::new(praefix).starts_with()).into_stream();
        let mut aus = Vec::new();
        let mut n = 0;
        while let Some((_, off)) = s.next() {
            aus.extend(self.post(&self.namen_post, off));
            n += 1;
            if n >= max_namen {
                break;
            }
        }
        aus
    }

    /// Namen mit Editierabstand höchstens `abstand` (Levenshtein-Automat über dem FST).
    pub fn namen_aehnlich(&self, kompakt: &str, abstand: u32, max_namen: usize) -> Vec<u32> {
        let Ok(l) = Levenshtein::new(kompakt, abstand) else {
            return vec![];
        };
        let mut s = self.namen.search(l).into_stream();
        let mut aus = Vec::new();
        let mut n = 0;
        while let Some((_, off)) = s.next() {
            aus.extend(self.post(&self.namen_post, off));
            n += 1;
            if n >= max_namen {
                break;
            }
        }
        aus
    }

    pub fn trigramm(&self, t: &str) -> Vec<u32> {
        self.tri
            .get(t)
            .map(|o| self.post(&self.tri_post, o))
            .unwrap_or_default()
    }

    pub fn phonetik(&self, schluessel: &str) -> Vec<u32> {
        self.pho
            .get(schluessel)
            .map(|o| self.post(&self.pho_post, o))
            .unwrap_or_default()
    }

    /// Straßen, deren Phonetik-Schlüssel höchstens `abstand` Editierschritte vom Schlüssel entfernt ist (z. B. "s:18527").
    pub fn phonetik_aehnlich(&self, schluessel: &str, abstand: u32, max_schluessel: usize) -> Vec<u32> {
        let Ok(l) = Levenshtein::new(schluessel, abstand) else {
            return vec![];
        };
        let mut s = self.pho.search(l).into_stream();
        let (mut aus, mut n) = (Vec::new(), 0);
        while let Some((_, off)) = s.next() {
            aus.extend(self.post(&self.pho_post, off));
            n += 1;
            if n >= max_schluessel {
                break;
            }
        }
        aus
    }

    /// Anzahl Straßen eines Ortes (Name kompakt normalisiert), `None` wenn unbekannt.
    pub fn ort_bekannt(&self, kompakt: &str) -> Option<u64> {
        self.orte.get(kompakt)
    }

    /// Alle (Ort kompakt normalisiert, Ort, PLZ) der Straßen, sortiert; beim ersten Zugriff aufgebaut.
    pub fn ortsliste(&self) -> &[(String, String, String)] {
        self.ortsliste.get_or_init(|| {
            let mut paare = std::collections::HashSet::new();
            for id in 0..self.anzahl_strassen() {
                let s = self.strasse(id);
                if !s.ort.is_empty() {
                    paare.insert((s.ort, s.plz.unwrap_or_default()));
                }
            }
            let mut v: Vec<_> = paare
                .into_iter()
                .map(|(ort, plz)| (geo_core::normalisiere_kompakt(&ort), ort, plz))
                .collect();
            v.sort();
            v
        })
    }

    /// Kennungen aller Straßen eines Ortes (Name kompakt normalisiert); beim ersten Zugriff für alle Orte aufgebaut.
    pub fn strassen_im_ort(&self, kompakt: &str) -> &[u32] {
        let je_ort = self.strassen_je_ort.get_or_init(|| {
            let mut m: std::collections::HashMap<String, Vec<u32>> = Default::default();
            for id in 0..self.anzahl_strassen() {
                let ort = self.strasse(id).ort;
                if !ort.is_empty() {
                    m.entry(geo_core::normalisiere_kompakt(&ort)).or_default().push(id);
                }
            }
            m
        });
        je_ort.get(kompakt).map_or(&[], Vec::as_slice)
    }

    fn gitter_suche(grid: &Mmap, lat: f64, lon: f64, ringe: i64) -> Vec<u32> {
        let (la0, lo0) = zelle(crate::e7(lat), crate::e7(lon));
        let n = grid.len() / GRID_B;
        let mut aus = Vec::new();
        for la in la0 - ringe..=la0 + ringe {
            let von = zellschluessel(la, lo0 - ringe);
            let bis = zellschluessel(la, lo0 + ringe);
            let (mut lo, mut hi) = (0usize, n);
            while lo < hi {
                let mid = (lo + hi) / 2;
                let k = u64::from_le_bytes(grid[mid * GRID_B..mid * GRID_B + 8].try_into().unwrap());
                if k < von {
                    lo = mid + 1
                } else {
                    hi = mid
                }
            }
            let mut i = lo;
            while i < n {
                let k = u64::from_le_bytes(grid[i * GRID_B..i * GRID_B + 8].try_into().unwrap());
                if k > bis {
                    break;
                }
                aus.push(u32_at(grid, i * GRID_B + 8));
                i += 1;
            }
        }
        aus
    }

    /// Adresskennungen in den Zellen im Umkreis von `ringe` Zellen um den Punkt (Quadrat, kein Kreis).
    pub fn adressen_nahe(&self, lat: f64, lon: f64, ringe: i64) -> Vec<u32> {
        Self::gitter_suche(&self.grid_a, lat, lon, ringe)
    }

    pub fn abschnitte_nahe(&self, lat: f64, lon: f64, ringe: i64) -> Vec<u32> {
        Self::gitter_suche(&self.grid_s, lat, lon, ringe)
    }
}
