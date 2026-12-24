//! Handgeschriebener Protobuf-Schreiber für das OSM-PBF-Format (nur was die Tests brauchen: Knoten, Wege, Relationen,
//! Blob ohne Kompression).

use std::collections::HashMap;

fn varint(v: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        v.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    v.push(n as u8);
}

fn zigzag(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

fn feld_zahl(v: &mut Vec<u8>, nr: u32, n: u64) {
    varint(v, u64::from(nr) << 3);
    varint(v, n);
}

fn feld_bytes(v: &mut Vec<u8>, nr: u32, b: &[u8]) {
    varint(v, u64::from(nr) << 3 | 2);
    varint(v, b.len() as u64);
    v.extend_from_slice(b);
}

fn gepackt(v: &mut Vec<u8>, nr: u32, werte: impl IntoIterator<Item = u64>) {
    let mut b = Vec::new();
    for w in werte {
        varint(&mut b, w);
    }
    feld_bytes(v, nr, &b);
}

struct Tabelle {
    eintraege: Vec<Vec<u8>>,
    index: HashMap<String, u64>,
}

impl Default for Tabelle {
    fn default() -> Self {
        Tabelle {
            eintraege: vec![Vec::new()],
            index: HashMap::new(),
        }
    }
}

impl Tabelle {
    fn sid(&mut self, s: &str) -> u64 {
        if let Some(&i) = self.index.get(s) {
            return i;
        }
        self.eintraege.push(s.as_bytes().to_vec());
        let i = (self.eintraege.len() - 1) as u64;
        self.index.insert(s.to_string(), i);
        i
    }

    fn kv(&mut self, t: &Tags) -> (Vec<u64>, Vec<u64>) {
        (
            t.iter().map(|(k, _)| self.sid(k)).collect(),
            t.iter().map(|(_, v)| self.sid(v)).collect(),
        )
    }
}

type Tags = Vec<(String, String)>;

#[derive(Default)]
pub struct PbfBauer {
    knoten: Vec<(i64, f64, f64, Tags)>,
    wege: Vec<(i64, Vec<i64>, Tags)>,
    relationen: Vec<(i64, Vec<(i64, bool)>, Tags)>,
}

fn tags(t: &[(&str, &str)]) -> Tags {
    t.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

impl PbfBauer {
    pub fn knoten(&mut self, id: i64, lat: f64, lon: f64, t: &[(&str, &str)]) -> &mut Self {
        self.knoten.push((id, lat, lon, tags(t)));
        self
    }

    pub fn weg(&mut self, id: i64, refs: &[i64], t: &[(&str, &str)]) -> &mut Self {
        self.wege.push((id, refs.to_vec(), tags(t)));
        self
    }

    /// Relation mit Wegmitgliedern `(Weg-Kennung, innen)`.
    pub fn relation(&mut self, id: i64, ways: &[(i64, bool)], t: &[(&str, &str)]) -> &mut Self {
        self.relationen.push((id, ways.to_vec(), tags(t)));
        self
    }

    fn block(&self, art: u8) -> Vec<u8> {
        let mut st = Tabelle::default();
        let mut gruppe = Vec::new();
        match art {
            0 => {
                let mut k = self.knoten.clone();
                k.sort_by_key(|n| n.0);
                for (id, lat, lon, t) in &k {
                    let (ks, vs) = st.kv(t);
                    let mut n = Vec::new();
                    feld_zahl(&mut n, 1, zigzag(*id));
                    gepackt(&mut n, 2, ks);
                    gepackt(&mut n, 3, vs);
                    feld_zahl(&mut n, 8, zigzag((lat * 1e7).round() as i64));
                    feld_zahl(&mut n, 9, zigzag((lon * 1e7).round() as i64));
                    feld_bytes(&mut gruppe, 1, &n);
                }
            }
            1 => {
                let mut w = self.wege.clone();
                w.sort_by_key(|x| x.0);
                for (id, refs, t) in &w {
                    let (ks, vs) = st.kv(t);
                    let mut b = Vec::new();
                    feld_zahl(&mut b, 1, *id as u64);
                    gepackt(&mut b, 2, ks);
                    gepackt(&mut b, 3, vs);
                    let mut vor = 0;
                    gepackt(
                        &mut b,
                        8,
                        refs.iter().map(|r| {
                            let d = zigzag(r - vor);
                            vor = *r;
                            d
                        }),
                    );
                    feld_bytes(&mut gruppe, 3, &b);
                }
            }
            _ => {
                let mut r = self.relationen.clone();
                r.sort_by_key(|x| x.0);
                for (id, mitglieder, t) in &r {
                    let (ks, vs) = st.kv(t);
                    let aussen = st.sid("outer");
                    let innen = st.sid("inner");
                    let mut b = Vec::new();
                    feld_zahl(&mut b, 1, *id as u64);
                    gepackt(&mut b, 2, ks);
                    gepackt(&mut b, 3, vs);
                    gepackt(
                        &mut b,
                        8,
                        mitglieder.iter().map(|(_, i)| if *i { innen } else { aussen }),
                    );
                    let mut vor = 0;
                    gepackt(
                        &mut b,
                        9,
                        mitglieder.iter().map(|(m, _)| {
                            let d = zigzag(m - vor);
                            vor = *m;
                            d
                        }),
                    );
                    gepackt(&mut b, 10, mitglieder.iter().map(|_| 1));
                    feld_bytes(&mut gruppe, 4, &b);
                }
            }
        }
        let mut tabelle = Vec::new();
        for s in &st.eintraege {
            feld_bytes(&mut tabelle, 1, s);
        }
        let mut block = Vec::new();
        feld_bytes(&mut block, 1, &tabelle);
        feld_bytes(&mut block, 2, &gruppe);
        block
    }

    fn blob(art: &str, inhalt: &[u8], aus: &mut Vec<u8>) {
        let mut blob = Vec::new();
        feld_bytes(&mut blob, 1, inhalt);
        feld_zahl(&mut blob, 2, inhalt.len() as u64);
        let mut kopf = Vec::new();
        feld_bytes(&mut kopf, 1, art.as_bytes());
        feld_zahl(&mut kopf, 3, blob.len() as u64);
        aus.extend_from_slice(&(kopf.len() as u32).to_be_bytes());
        aus.extend_from_slice(&kopf);
        aus.extend_from_slice(&blob);
    }

    /// Vollständige PBF-Datei (Kopf, Knotenblock, Wegblock, Relationsblock; jeweils nur wenn nicht leer).
    pub fn schreibe(&self) -> Vec<u8> {
        let mut aus = Vec::new();
        let mut kopf = Vec::new();
        feld_bytes(&mut kopf, 4, b"OsmSchema-V0.6");
        feld_bytes(&mut kopf, 4, b"DenseNodes");
        Self::blob("OSMHeader", &kopf, &mut aus);
        for (art, leer) in [
            (0u8, self.knoten.is_empty()),
            (1, self.wege.is_empty()),
            (2, self.relationen.is_empty()),
        ] {
            if !leer {
                Self::blob("OSMData", &self.block(art), &mut aus);
            }
        }
        aus
    }
}
