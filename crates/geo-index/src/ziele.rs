//! Ziele der einheitlichen Suche (Orte von Interesse und Haltestellen) im Index.
//!
//! Dateien: `ziele.tab` (56 Byte je Ziel, **nach Gitterzelle sortiert**: Breite zuerst, dadurch liegen Kennungen derselben Breite
//! nebeneinander), `ziele_namen.fst` + `.post` (Wortanfangs-Schlüssel, Abschnitt "Schlüssel"), `ziele_tri.fst` + `.post` (Trigramme
//! der kompakten Namen für Teilstring und unscharfe Treffer). Texte liegen in `strings.bin`.
//!
//! Satz (14 × u32, little-endian): Name(off,len) Ort(off,len) lat lon Zusatz(off,len) Unterart(off,len) Adresse(off,len) PLZ Meta.
//! Zusatz = Marke (POI) oder DHID (Haltestelle). Meta: Bit 0 Art, Bit 1-3 Kategorie, Bit 4-5 Kettengröße, Bit 8-15 Land+1.

use crate::{
    bauen::Zeichenkette,
    e7,
    lesen::{fst_map, i32_at, land_aus, mmap, u32_at},
    zelle, zellschluessel, Index,
};
use anyhow::Result;
use fst::{automaton::Str, Automaton, IntoStreamer, Map, Streamer};
use geo_core::{art_begriffe, normalisiere_kompakt, such_woerter, Kategorie, Land, Ziel, ZielArt};
use memmap2::Mmap;
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

pub(crate) const ZIEL_B: usize = 56;

pub(crate) struct ZielDaten {
    pub(crate) tab: Mmap,
    namen: Map<Mmap>,
    namen_post: Mmap,
    tri: Map<Mmap>,
    tri_post: Mmap,
}

impl ZielDaten {
    pub(crate) fn oeffnen(dir: &Path) -> Result<ZielDaten> {
        Ok(ZielDaten {
            tab: mmap(dir, "ziele.tab")?,
            namen: fst_map(dir, "ziele_namen.fst")?,
            namen_post: mmap(dir, "ziele_namen.post")?,
            tri: fst_map(dir, "ziele_tri.fst")?,
            tri_post: mmap(dir, "ziele_tri.post")?,
        })
    }
}

#[derive(Clone, Debug)]
pub struct ZielRef {
    pub id: u32,
    pub art: ZielArt,
    pub name: String,
    pub marke: Option<String>,
    pub stop_id: Option<String>,
    pub kategorie: Kategorie,
    pub unterart: String,
    pub adresse: Option<String>,
    pub plz: Option<String>,
    pub ort: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub land: Option<Land>,
    pub staat: u16,
    /// Größe der Kette (Anzahl Ziele gleicher Marke oder gleichen Namens in Deutschland): 0 unter 10, 1 unter 100, 2 unter 1000, 3 darüber
    pub kette: u8,
}

/// Stufe der Kettengröße (gemessen, nicht geschätzt: Anzahl Ziele mit gleichem kompaktem Namen oder gleicher Marke).
pub fn kette_stufe(anzahl: usize) -> u8 {
    match anzahl {
        0..=9 => 0,
        10..=99 => 1,
        100..=999 => 2,
        _ => 3,
    }
}

fn woerter_ohne_zahl(s: &str) -> Vec<String> {
    such_woerter(s)
        .into_iter()
        .filter(|w| !w.starts_with(|c: char| c.is_ascii_digit()))
        .collect()
}

fn schluessel_aus_woertern(w: &[String], aus: &mut Vec<String>) {
    // Namen ab dem n-ten Wort, bis zu sechs Anfänge: "penny markt kiel" -> pennymarktkiel, marktkiel, kiel
    for i in 0..w.len().min(6) {
        aus.push(w[i..].concat());
    }
}

/// Alle Schlüssel eines Ziels für die Wortanfangssuche (sortiert, ohne Doppelte): Namen und Marke ab jedem Wortanfang, Wörter von Ort,
/// Straße und Art-Begriffen, die Postleitzahl.
pub fn ziel_schluessel(z: &Ziel) -> Vec<String> {
    let mut k = Vec::new();
    schluessel_aus_woertern(&such_woerter(&z.name), &mut k);
    if let Some(m) = &z.marke {
        schluessel_aus_woertern(&such_woerter(m), &mut k);
    }
    if let Some(o) = &z.ort {
        let w = such_woerter(o);
        k.extend(w.iter().cloned());
        if w.len() > 1 {
            k.push(w.concat());
        }
    }
    if let Some(a) = &z.adresse {
        k.extend(woerter_ohne_zahl(a));
    }
    if let Some(p) = &z.plz {
        k.push(p.to_string());
    }
    k.extend(such_woerter(art_begriffe(&z.unterart)));
    if geo_core::ist_hauptstation(z.art, &z.name, z.ort.as_deref()) {
        k.extend(["bahnhof".to_string(), "hauptbahnhof".to_string()]);
    }
    // Ortschaften zusätzlich unter einem eigenen Schlüssel ("=kiel"): sonst verschwänden sie unter den vielen Zielen, die
    // den Ort nur im Namen oder in der Anschrift tragen (Kandidatengrenze der Suche)
    if geo_core::ort_gewicht(&z.unterart).is_some() {
        k.push(format!("={}", such_woerter(&z.name).concat()));
    }
    k.retain(|s| !s.is_empty());
    k.sort();
    k.dedup();
    k
}

fn trigramme_von(z: &Ziel) -> Vec<String> {
    let mut t = crate::trigramme(&such_woerter(&z.name).concat());
    if let Some(m) = &z.marke {
        t.extend(crate::trigramme(&such_woerter(m).concat()));
    }
    t.sort();
    t.dedup();
    t
}

fn schreibe_postings(dir: &Path, basis: &str, map: BTreeMap<String, Vec<u32>>) -> Result<()> {
    let mut fst = fst::MapBuilder::new(BufWriter::new(File::create(dir.join(format!("{basis}.fst")))?))?;
    let mut post = BufWriter::new(File::create(dir.join(format!("{basis}.post")))?);
    let mut offset = 0u64;
    for (k, ids) in map {
        // die Kennungen kommen in aufsteigender Reihenfolge an
        fst.insert(k.as_bytes(), offset)?;
        post.write_all(&(ids.len() as u32).to_le_bytes())?;
        for i in &ids {
            post.write_all(&i.to_le_bytes())?;
        }
        offset += 4 + 4 * ids.len() as u64;
    }
    fst.finish()?;
    post.flush()?;
    Ok(())
}

pub(crate) fn schreibe_ziele(dir: &Path, ziele: &[Ziel], text: &mut Zeichenkette) -> Result<()> {
    // Ketten: wie viele Ziele tragen dieselbe Marke bzw. denselben Namen (nur POI)
    let mut ketten: HashMap<String, usize> = HashMap::new();
    let kettenname = |z: &Ziel| normalisiere_kompakt(z.marke.as_deref().unwrap_or(&z.name));
    for z in ziele.iter().filter(|z| z.art == ZielArt::Poi) {
        *ketten.entry(kettenname(z)).or_default() += 1;
    }
    // Reihenfolge: Gitterzelle (Breite zuerst), dann Name und Adresse; so ist der Index bei gleicher Eingabe byte-gleich
    let mut ordnung: Vec<usize> = (0..ziele.len()).collect();
    let zellen: Vec<u64> = ziele
        .iter()
        .map(|z| {
            let (la, lo) = zelle(e7(z.lat), e7(z.lon));
            zellschluessel(la, lo)
        })
        .collect();
    ordnung.sort_by(|&a, &b| {
        zellen[a]
            .cmp(&zellen[b])
            .then_with(|| ziele[a].name.cmp(&ziele[b].name))
            .then_with(|| ziele[a].adresse.cmp(&ziele[b].adresse))
            .then_with(|| ziele[a].stop_id.cmp(&ziele[b].stop_id))
            .then_with(|| ziele[a].lat.total_cmp(&ziele[b].lat))
            .then_with(|| ziele[a].lon.total_cmp(&ziele[b].lon))
    });
    drop(zellen);

    let mut tab = Vec::with_capacity(ziele.len() * ZIEL_B);
    let mut namen: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut tri: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut gleiche: HashMap<String, (u32, u32)> = HashMap::new();
    let mut gleich =
        |t: &mut Zeichenkette, s: &str| -> (u32, u32) { *gleiche.entry(s.to_string()).or_insert_with(|| t.add(s)) };
    for (neu_id, &alt) in ordnung.iter().enumerate() {
        let z = &ziele[alt];
        let id = neu_id as u32;
        let (no, nl) = text.add(&z.name);
        let (oo, ol) = z.ort.as_deref().map_or((0, 0), |o| gleich(text, o));
        let (zo, zl) = z
            .stop_id
            .as_deref()
            .or(z.marke.as_deref())
            .map_or((0, 0), |s| text.add(s));
        let (ao, al) = gleich(text, &z.unterart);
        let (ro, rl) = z.adresse.as_deref().map_or((0, 0), |s| text.add(s));
        // fünfstellig als Zahl; andere Formen als Verweis in die Zeichenketten (oberstes Bit, davor ein Längenbyte)
        let plz = match z.plz.as_deref() {
            Some(p) if p.len() == 5 && p.bytes().all(|b| b.is_ascii_digit()) && p != "00000" => {
                p.parse::<u32>().unwrap_or(0)
            }
            Some(p) if geo_core::postleitzahl::plz_form(p).is_some() => {
                let (o, _) = text.add(&format!("{}{p}", char::from(p.len() as u8)));
                if o < PLZ_TEXT {
                    PLZ_TEXT | o
                } else {
                    0
                }
            }
            _ => 0,
        };
        let land = z.land.map_or(0u32, |l| {
            1 + geo_core::Land::ALLE.iter().position(|x| *x == l).unwrap_or(0) as u32
        });
        let kette = if z.art == ZielArt::Poi {
            kette_stufe(ketten.get(&kettenname(z)).copied().unwrap_or(0))
        } else {
            0
        };
        let meta =
            z.art.code() | z.kategorie.code() << 1 | u32::from(kette) << 4 | land << 8 | u32::from(z.staat) << 16;
        for w in [
            no,
            nl,
            oo,
            ol,
            e7(z.lat) as u32,
            e7(z.lon) as u32,
            zo,
            zl,
            ao,
            al,
            ro,
            rl,
            plz,
            meta,
        ] {
            tab.extend_from_slice(&w.to_le_bytes());
        }
        for k in ziel_schluessel(z) {
            namen.entry(k).or_default().push(id);
        }
        for t in trigramme_von(z) {
            tri.entry(t).or_default().push(id);
        }
    }
    let mut f = BufWriter::new(File::create(dir.join("ziele.tab"))?);
    f.write_all(&tab)?;
    f.flush()?;
    drop(tab);
    schreibe_postings(dir, "ziele_namen", namen)?;
    schreibe_postings(dir, "ziele_tri", tri)?;
    Ok(())
}

const PLZ_TEXT: u32 = 0x8000_0000;

impl Index {
    fn zd(&self) -> Option<&ZielDaten> {
        self.ziele.as_ref()
    }

    pub fn anzahl_ziele(&self) -> u32 {
        self.meta.ziele as u32
    }

    pub fn hat_ziele(&self) -> bool {
        self.ziele.is_some()
    }

    pub fn ziel(&self, id: u32) -> ZielRef {
        let z = self.zd().expect("Index ohne Ziele");
        let b = &z.tab[id as usize * ZIEL_B..(id as usize + 1) * ZIEL_B];
        let f = |i: usize| u32_at(b, i * 4);
        let (art, meta) = (ZielArt::aus_code(f(13) & 1), f(13));
        let optional = |o: u32, l: u32| (l > 0).then(|| self.text(o, l).to_string());
        ZielRef {
            id,
            art,
            name: self.text(f(0), f(1)).into(),
            ort: optional(f(2), f(3)),
            lat: f64::from(i32_at(b, 16)) / 1e7,
            lon: f64::from(i32_at(b, 20)) / 1e7,
            marke: if art == ZielArt::Poi {
                optional(f(6), f(7))
            } else {
                None
            },
            stop_id: if art == ZielArt::Halt {
                optional(f(6), f(7))
            } else {
                None
            },
            unterart: self.text(f(8), f(9)).into(),
            adresse: optional(f(10), f(11)),
            plz: match f(12) {
                0 => None,
                v if v & PLZ_TEXT != 0 => {
                    let o = v & !PLZ_TEXT;
                    let n = self.text(o, 1).bytes().next().map_or(0, u32::from);
                    Some(self.text(o + 1, n).to_string())
                }
                v => Some(format!("{v:05}")),
            },
            kategorie: Kategorie::aus_code(meta >> 1 & 7),
            kette: (meta >> 4 & 3) as u8,
            land: land_aus(meta >> 8 & 0xff),
            staat: (meta >> 16) as u16,
        }
    }

    /// Breite des Ziels in 1e-7 Grad (ohne den ganzen Satz zu lesen); nach Kennung aufsteigend nicht abfallend (Zellen, Breite zuerst).
    pub fn ziel_breite_e7(&self, id: u32) -> i32 {
        let z = self.zd().expect("Index ohne Ziele");
        i32_at(&z.tab, id as usize * ZIEL_B + 16)
    }

    /// Lage des Ziels (Breite, Länge) ohne den ganzen Satz zu lesen.
    pub fn ziel_lage(&self, id: u32) -> (f64, f64) {
        let z = self.zd().expect("Index ohne Ziele");
        let o = id as usize * ZIEL_B;
        (
            f64::from(i32_at(&z.tab, o + 16)) / 1e7,
            f64::from(i32_at(&z.tab, o + 20)) / 1e7,
        )
    }

    fn post_laenge(post: &Mmap, off: u64) -> u64 {
        u64::from(u32_at(post, off as usize))
    }

    fn post_lesen(post: &Mmap, off: u64) -> impl Iterator<Item = u32> + '_ {
        let o = off as usize;
        let n = u32_at(post, o) as usize;
        (0..n).map(move |i| u32_at(post, o + 4 + 4 * i))
    }

    /// Summe der Kennungslisten aller Schlüssel mit diesem Anfang (Doppelte mitgezählt); `None`, wenn mehr als `max_schluessel`
    /// Schlüssel passen (der Anfang ist dann zu unspezifisch, um damit Kandidaten zu sammeln).
    pub fn ziele_praefix_groesse(&self, praefix: &str, max_schluessel: usize) -> Option<u64> {
        let z = self.zd()?;
        let mut s = z.namen.search(Str::new(praefix).starts_with()).into_stream();
        let (mut n, mut summe) = (0usize, 0u64);
        while let Some((_, off)) = s.next() {
            n += 1;
            if n > max_schluessel {
                return None;
            }
            summe += Self::post_laenge(&z.namen_post, off);
        }
        Some(summe)
    }

    /// Kennungen (sortiert, ohne Doppelte) aller Schlüssel mit diesem Anfang.
    pub fn ziele_praefix(&self, praefix: &str, max_schluessel: usize) -> Vec<u32> {
        let Some(z) = self.zd() else { return vec![] };
        let mut s = z.namen.search(Str::new(praefix).starts_with()).into_stream();
        let (mut n, mut aus) = (0usize, Vec::new());
        while let Some((_, off)) = s.next() {
            n += 1;
            if n > max_schluessel {
                break;
            }
            aus.extend(Self::post_lesen(&z.namen_post, off));
        }
        aus.sort_unstable();
        aus.dedup();
        aus
    }

    pub fn ziele_trigramm_groesse(&self, t: &str) -> u64 {
        self.zd()
            .and_then(|z| z.tri.get(t).map(|o| Self::post_laenge(&z.tri_post, o)))
            .unwrap_or(0)
    }

    pub fn ziele_trigramm(&self, t: &str) -> Vec<u32> {
        self.zd()
            .and_then(|z| z.tri.get(t).map(|o| Self::post_lesen(&z.tri_post, o).collect()))
            .unwrap_or_default()
    }
}
