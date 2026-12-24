//! Haltestellen aus der zentralen Haltestellenliste (zHV) von DELFI (opendata-oepnv.de, `<JJJJMMTT>_zHV_gesamt.zip`, CSV `;`-getrennt).
//!
//! Die Datei enthält drei Ebenen: `S` = Haltestelle (eine Zeile je Haltestelle), `Q` = Steig/Haltepunkt (Bahnsteig, Bussteig),
//! `A` = Zugang. Für die Suche zählt **nur `S`**: Bahnsteige sind keine eigenen Treffer. Zeilen mit `SEV=ja` (Schienenersatzverkehr,
//! zeitweilig) fallen weg. Zwei `S`-Zeilen mit gleichem Namen und Ort in unter 100 m Abstand sind eine Haltestelle (918 von 289.054 im
//! Stand 23.11.2026): es bleibt die mit der kleineren DHID.

use anyhow::{bail, Context, Result};
use geo_core::{haversine_km, normalisiere_kompakt, Kategorie, Land, Ziel, ZielArt};
use std::{collections::HashMap, io::Read, path::Path, sync::Arc};

#[derive(Debug, Default)]
pub struct ZhvErgebnis {
    pub halte: Vec<Ziel>,
    /// Zeilen der Datei insgesamt
    pub zeilen: u64,
    /// `Q`- und `A`-Zeilen (Steige, Zugänge), nicht übernommen
    pub steige_zugaenge: u64,
    pub sev: u64,
    /// ohne Namen oder mit unbrauchbarer Koordinate
    pub verworfen: u64,
    /// als Doppelte derselben Haltestelle zusammengefasst
    pub zusammengefasst: u64,
}

/// Bundesland aus dem Amtlichen Gemeindeschlüssel, wie ihn die DHID führt (`de:01002:49076`: `01` = Schleswig-Holstein).
pub fn land_aus_dhid(dhid: &str) -> Option<Land> {
    let ags = dhid.split(':').nth(1)?;
    Some(match ags.get(..2)? {
        "01" => Land::SH,
        "02" => Land::HH,
        "03" => Land::NI,
        "04" => Land::HB,
        "05" => Land::NW,
        "06" => Land::HE,
        "07" => Land::RP,
        "08" => Land::BW,
        "09" => Land::BY,
        "10" => Land::SL,
        "11" => Land::BE,
        "12" => Land::BB,
        "13" => Land::MV,
        "14" => Land::SN,
        "15" => Land::ST,
        "16" => Land::TH,
        _ => return None,
    })
}

fn zahl(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse().ok()
}

fn feld(r: &csv::StringRecord, i: Option<usize>) -> &str {
    i.and_then(|i| r.get(i)).map_or("", str::trim)
}

fn text_oder_leer(s: &str) -> Option<&str> {
    Some(s).filter(|s| !s.is_empty() && *s != "-")
}

/// Liest die CSV der zHV (UTF-8, auch mit BOM).
pub fn lese_zhv_csv<R: Read>(quelle: R) -> Result<ZhvErgebnis> {
    let mut r = csv::ReaderBuilder::new()
        .delimiter(b';')
        .flexible(true)
        .from_reader(quelle);
    let kopf: Vec<String> = r
        .headers()
        .context("zHV: Kopfzeile fehlt")?
        .iter()
        .map(|h| h.trim_start_matches('\u{feff}').trim().to_string())
        .collect();
    let spalte = |n: &str| kopf.iter().position(|h| h == n);
    let (typ, dhid, name, lat, lon, ort, sev) = (
        spalte("Type"),
        spalte("DHID"),
        spalte("Name"),
        spalte("Latitude"),
        spalte("Longitude"),
        spalte("Municipality"),
        spalte("SEV"),
    );
    if typ.is_none() || dhid.is_none() || name.is_none() || lat.is_none() || lon.is_none() {
        bail!(
            "zHV: Spalten Type, DHID, Name, Latitude, Longitude erwartet, gefunden: {}",
            kopf.join(",")
        );
    }
    let mut e = ZhvErgebnis::default();
    let mut orte: HashMap<String, Arc<str>> = HashMap::new();
    let unterart: Arc<str> = Arc::from("haltestelle");
    for satz in r.records() {
        let satz = satz.context("zHV: Zeile unlesbar")?;
        e.zeilen += 1;
        if feld(&satz, typ) != "S" {
            e.steige_zugaenge += 1;
            continue;
        }
        if feld(&satz, sev) == "ja" {
            e.sev += 1;
            continue;
        }
        let (n, id) = (feld(&satz, name), feld(&satz, dhid));
        let (la, lo) = (zahl(feld(&satz, lat)), zahl(feld(&satz, lon)));
        let (Some(la), Some(lo)) = (la, lo) else {
            e.verworfen += 1;
            continue;
        };
        if text_oder_leer(n).is_none() || id.is_empty() || !geo_core::in_deutschland(la, lo) {
            e.verworfen += 1;
            continue;
        }
        let ort =
            text_oder_leer(feld(&satz, ort)).map(|o| orte.entry(o.to_string()).or_insert_with(|| Arc::from(o)).clone());
        e.halte.push(Ziel {
            art: ZielArt::Halt,
            name: n.to_string(),
            marke: None,
            kategorie: Kategorie::Verkehr,
            unterart: unterart.clone(),
            adresse: None,
            plz: None,
            ort,
            lat: la,
            lon: lo,
            land: land_aus_dhid(id),
            stop_id: Some(id.to_string()),
            staat: 0,
        });
    }
    e.zusammengefasst = zusammenfassen(&mut e.halte);
    Ok(e)
}

/// Gleicher Name und Ort in unter 100 m: eine Haltestelle (die mit der kleineren DHID bleibt). Reihenfolge danach nach DHID.
fn zusammenfassen(halte: &mut Vec<Ziel>) -> u64 {
    halte.sort_by(|a, b| a.stop_id.cmp(&b.stop_id));
    let vorher = halte.len();
    let mut aus: Vec<Ziel> = Vec::with_capacity(vorher);
    let mut je_schluessel: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for h in halte.drain(..) {
        let k = (
            normalisiere_kompakt(&h.name),
            h.ort.as_deref().map(normalisiere_kompakt).unwrap_or_default(),
        );
        let liste = je_schluessel.entry(k).or_default();
        if liste
            .iter()
            .any(|&i| haversine_km(h.lat, h.lon, aus[i].lat, aus[i].lon) * 1000.0 < 100.0)
        {
            continue;
        }
        liste.push(aus.len());
        aus.push(h);
    }
    *halte = aus;
    (vorher - halte.len()) as u64
}

/// Liest `<...>_zHV_gesamt.zip` (die erste `*.csv` darin) oder eine entpackte CSV.
pub fn lese_zhv_datei(pfad: &Path) -> Result<ZhvErgebnis> {
    let f = std::fs::File::open(pfad).with_context(|| format!("zHV {} nicht lesbar", pfad.display()))?;
    let ist_zip = pfad.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !ist_zip {
        return lese_zhv_csv(f);
    }
    let mut z = zip::ZipArchive::new(f).context("zHV: ZIP unlesbar")?;
    let name = (0..z.len())
        .filter_map(|i| z.by_index(i).ok().map(|f| f.name().to_string()))
        .find(|n| n.to_lowercase().ends_with(".csv"))
        .context("zHV: keine CSV im ZIP")?;
    let e = lese_zhv_csv(z.by_name(&name)?);
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const KOPF: &str = "\u{feff}\"SeqNo\";\"Type\";\"DHID\";\"Parent\";\"Name\";\"Latitude\";\"Longitude\";\"MunicipalityCode\";\"Municipality\";\"DistrictCode\";\"District\";\"Description\";\"Authority\";\"DelfiName\";\"THID\";\"TariffProvider\";\"LastOperationDate\";\"SEV\"\n";

    fn zeile(typ: &str, dhid: &str, name: &str, lat: &str, lon: &str, ort: &str, sev: &str) -> String {
        format!("\"1\";\"{typ}\";\"{dhid}\";\"{dhid}\";\"{name}\";\"{lat}\";\"{lon}\";\"01002000\";\"{ort}\";\"-\";\"-\";\"\";\"X\";\"-\";\"-\";\"-\";\"\";\"{sev}\"\n")
    }

    fn csv(zeilen: &[String]) -> String {
        format!("{KOPF}{}", zeilen.concat())
    }

    #[test]
    fn eine_zeile_je_haltestelle_steige_und_zugaenge_zaehlen_nicht() {
        let c = csv(&[
            zeile(
                "S",
                "de:01002:49076",
                "Kiel Hauptbahnhof",
                "54,3155",
                "10,130686",
                "Kiel",
                "nein",
            ),
            zeile(
                "Q",
                "de:01002:49076::A1",
                "Kiel Hauptbahnhof",
                "54,3156",
                "10,1307",
                "-",
                "nein",
            ),
            zeile(
                "Q",
                "de:01002:49076::B1",
                "Kiel Hauptbahnhof",
                "54,3157",
                "10,1308",
                "-",
                "nein",
            ),
            zeile(
                "A",
                "de:01002:49076:1",
                "Zugang West",
                "54,3154",
                "10,1305",
                "-",
                "nein",
            ),
        ]);
        let e = lese_zhv_csv(c.as_bytes()).unwrap();
        assert_eq!(e.halte.len(), 1);
        assert_eq!(e.steige_zugaenge, 3);
        let h = &e.halte[0];
        assert_eq!(h.stop_id.as_deref(), Some("de:01002:49076"));
        assert_eq!((h.lat, h.lon), (54.3155, 10.130686), "Dezimalkomma gelesen");
        assert_eq!(h.ort.as_deref(), Some("Kiel"));
        assert_eq!(h.land, Some(Land::SH));
        assert_eq!(h.art, ZielArt::Halt);
    }

    #[test]
    fn schienenersatzverkehr_ohne_namen_und_schlechte_koordinaten_fallen_weg() {
        let c = csv(&[
            zeile("S", "de:01002:1", "Ersatz", "54,3", "10,1", "Kiel", "ja"),
            zeile("S", "de:01002:2", "-", "54,3", "10,1", "Kiel", "nein"),
            zeile("S", "de:01002:3", "Nirgendwo", "0", "0", "Kiel", "nein"),
            zeile("S", "de:01002:4", "Gut", "54,3", "10,1", "-", "nein"),
        ]);
        let e = lese_zhv_csv(c.as_bytes()).unwrap();
        assert_eq!((e.sev, e.verworfen, e.halte.len()), (1, 2, 1));
        assert_eq!(e.halte[0].ort, None, "Ort \"-\" heißt unbekannt");
    }

    #[test]
    fn doppelte_derselben_haltestelle_werden_zusammengefasst_aber_nur_nah_und_gleichnamig() {
        let c = csv(&[
            zeile(
                "S",
                "de:01002:20",
                "Holstenstraße",
                "54,3000",
                "10,1000",
                "Kiel",
                "nein",
            ),
            zeile(
                "S",
                "de:01002:10",
                "Holstenstraße",
                "54,3003",
                "10,1000",
                "Kiel",
                "nein",
            ), // 33 m
            zeile(
                "S",
                "de:01002:30",
                "Holstenstraße",
                "54,3100",
                "10,1000",
                "Kiel",
                "nein",
            ), // 1,1 km: andere Haltestelle
            zeile(
                "S",
                "de:01004:40",
                "Holstenstraße",
                "54,3001",
                "10,1000",
                "Neumünster",
                "nein",
            ), // anderer Ort
        ]);
        let e = lese_zhv_csv(c.as_bytes()).unwrap();
        assert_eq!(e.halte.len(), 3);
        assert_eq!(e.zusammengefasst, 1);
        let ids: Vec<_> = e.halte.iter().map(|h| h.stop_id.clone().unwrap()).collect();
        assert_eq!(
            ids,
            ["de:01002:10", "de:01002:30", "de:01004:40"],
            "kleinere DHID bleibt, Reihenfolge nach DHID"
        );
    }

    #[test]
    fn name_mit_semikolon_und_anfuehrungszeichen_im_feld() {
        let c = format!("{KOPF}\"1\";\"S\";\"de:01002:5\";\"de:01002:5\";\"Kiel; \"\"Ost\"\" Ufer\";\"54,3\";\"10,1\";\"0\";\"Kiel\";\"-\";\"-\";\"\";\"X\";\"-\";\"-\";\"-\";\"\";\"nein\"\n");
        let e = lese_zhv_csv(c.as_bytes()).unwrap();
        assert_eq!(e.halte[0].name, "Kiel; \"Ost\" Ufer");
    }

    #[test]
    fn falsche_datei_wird_laut_abgelehnt() {
        assert!(lese_zhv_csv("a;b\n1;2\n".as_bytes()).is_err());
    }

    #[test]
    fn land_aus_der_dhid() {
        assert_eq!(land_aus_dhid("de:01002:49076"), Some(Land::SH));
        assert_eq!(land_aus_dhid("de:11000:900100001"), Some(Land::BE));
        assert_eq!(land_aus_dhid("de:99999:1"), None);
        assert_eq!(land_aus_dhid("kaputt"), None);
    }

    #[test]
    fn zip_wird_gelesen() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("20261123_zHV_gesamt.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        z.start_file("Beschreibung.pdf", zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"%PDF").unwrap();
        z.start_file(
            "zHV_aktuell_csv.2026-11-23.csv",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        z.write_all(csv(&[zeile("S", "de:01002:1", "Eins", "54,3", "10,1", "Kiel", "nein")]).as_bytes())
            .unwrap();
        z.finish().unwrap();
        assert_eq!(lese_zhv_datei(&p).unwrap().halte.len(), 1);
    }
}
