//! Abruf der amtlichen Adressen über den Esri Deutschland Open-Data-Hub (öffentliche ArcGIS-FeatureServer,
//! keine Zugangsdaten). Je Bundesland ein eigener Dienst mit eigenen Feldnamen; `kandidat_aus_feature`
//! bildet alle auf `Kandidat` ab. Länder ohne Dienst (BY, NI, HE, RP, SL, HB, MV) gelten als "nur OSM".

use crate::csvdatei::schreibe_standard;
use anyhow::{bail, Context, Result};
use geo_core::{in_deutschland, Kandidat, Land, Quelle};
use serde_json::Value;
use std::{fs::File, io::BufWriter, path::Path, time::Duration};

const BASIS: &str = "https://services2.arcgis.com/jUpNdisbWqRpMo35/arcgis/rest/services";
pub const SEITE: u32 = 2000;

pub struct Dienst {
    pub land: Land,
    /// Dienstname unterhalb von `BASIS` (bereits URL-kodiert)
    pub name: &'static str,
    /// feste Stadt statt Gemeindefeld (Stadtstaaten: Berlin, Hamburg)
    pub stadt: Option<&'static str>,
}

/// Gefunden über die Suche des Hubs (`opendata-esridech.hub.arcgis.com`, Titel "Adressen - <Land>") am 30.11.2026.
pub const DIENSTE: [Dienst; 9] = [
    Dienst {
        land: Land::SH,
        name: "Adressen_Schleswig_Holstein",
        stadt: None,
    },
    Dienst {
        land: Land::HH,
        name: "Adressen_Hamburg",
        stadt: Some("Hamburg"),
    },
    Dienst {
        land: Land::BE,
        name: "Berlin_Adressen",
        stadt: Some("Berlin"),
    },
    Dienst {
        land: Land::BB,
        name: "Adressen_wm_Brandenburg",
        stadt: None,
    },
    Dienst {
        land: Land::SN,
        name: "Adressen_Sachsen",
        stadt: None,
    },
    Dienst {
        land: Land::ST,
        name: "Adressen_Sachsen_Anhalt",
        stadt: None,
    },
    Dienst {
        land: Land::TH,
        name: "Adressen_TH",
        stadt: None,
    },
    Dienst {
        land: Land::NW,
        name: "nrw_adress",
        stadt: None,
    },
    Dienst {
        land: Land::BW,
        name: "Adressen_Baden_W%C3%BCrttemberg",
        stadt: None,
    },
];

impl Dienst {
    pub fn fuer(land: Land) -> Option<&'static Dienst> {
        DIENSTE.iter().find(|d| d.land == land)
    }

    fn url(&self) -> String {
        format!("{BASIS}/{}/FeatureServer/0", self.name)
    }
}

fn feld<'a>(a: &'a Value, namen: &[&str]) -> Option<String> {
    let obj = a.as_object()?;
    for n in namen {
        let wert = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| v);
        let text = match wert {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(z)) => z.to_string(),
            _ => continue,
        };
        if !text.is_empty() {
            return Some(text);
        }
    }
    None
}

/// Bildet ein Feature (`attributes` + `geometry{x=lon,y=lat}` in WGS84) auf einen Kandidaten ab; `None` bei
/// fehlender Straße, Nummer oder Koordinate außerhalb Deutschlands.
pub fn kandidat_aus_feature(dienst: &Dienst, f: &Value) -> Option<Kandidat> {
    let a = f.get("attributes")?;
    let (lon, lat) = (f.pointer("/geometry/x")?.as_f64()?, f.pointer("/geometry/y")?.as_f64()?);
    if !in_deutschland(lat, lon) {
        return None;
    }
    let strasse = feld(a, &["str", "str_name", "strname"])?;
    let nummer = feld(a, &["hnr", "hausnr"])?;
    let zusatz = feld(a, &["adz", "hnr_zusatz", "zusatz", "az"]).unwrap_or_default();
    // Zusatz aus Buchstaben klebt an der Nummer ("12" + "a"); eine Zahl als Zusatz (z. B. BW) wird mit "/" getrennt
    // (Annahme, nicht gegen Dokumentation geprüft, siehe docs/04).
    let hausnummer = if zusatz.chars().all(|c| c.is_ascii_digit()) && !zusatz.is_empty() {
        format!("{nummer}/{zusatz}")
    } else {
        format!("{nummer}{zusatz}")
    };
    let ort = dienst
        .stadt
        .map(str::to_string)
        .or_else(|| feld(a, &["postonm", "gmd"]))
        .map(|o| o.split(',').next().unwrap_or("").trim().to_string())
        .filter(|o| !o.is_empty());
    let qualitaet = feld(a, &["qua", "qualitaet"]).and_then(|q| q.chars().last().filter(char::is_ascii_alphabetic));
    let id = feld(a, &["oid_1", "field2", "hko_id", "adressid"]).unwrap_or_else(|| {
        format!(
            "{}-{}",
            dienst.land.kuerzel(),
            feld(a, &["objectid"]).unwrap_or_default()
        )
    });
    Some(Kandidat {
        quelle: Quelle::Amtlich,
        quelle_id: id,
        strasse: strasse.into(),
        hausnummer,
        plz: feld(a, &["postplz", "plz"])
            .and_then(|p| crate::csvdatei::plz_normal(&p))
            .map(Into::into),
        ort: ort.map(Into::into),
        gemeinde_schluessel: feld(a, &["gmdschl", "gmd_s"]),
        land: Some(dienst.land),
        staat: 0,
        lat,
        lon,
        qualitaet,
    })
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into()
}

fn json_holen(agent: &ureq::Agent, url: &str, query: &[(&str, &str)]) -> Result<Value> {
    let mut letzter_fehler = None;
    for versuch in 0..4u64 {
        let mut anfrage = agent.get(url);
        for (k, v) in query {
            anfrage = anfrage.query(k, v);
        }
        match anfrage.call().and_then(|mut a| a.body_mut().read_json::<Value>()) {
            Ok(v) if v.get("error").is_none() => return Ok(v),
            Ok(v) => letzter_fehler = Some(anyhow::anyhow!("Dienstfehler: {}", v["error"]["message"])),
            Err(e) => letzter_fehler = Some(e.into()),
        }
        std::thread::sleep(Duration::from_secs(2 << versuch));
    }
    Err(letzter_fehler.unwrap()).with_context(|| format!("Abruf von {url} fehlgeschlagen"))
}

/// Anzahl der Datensätze und letzte Datenänderung (ms seit 1970) des Dienstes; für "unverändert, überspringen".
pub fn stand(dienst: &Dienst) -> Result<(u64, Option<u64>)> {
    let agent = agent();
    let n = json_holen(
        &agent,
        &format!("{}/query", dienst.url()),
        &[("where", "1=1"), ("returnCountOnly", "true"), ("f", "json")],
    )?;
    let meta = json_holen(&agent, &dienst.url(), &[("f", "json")])?;
    Ok((
        n["count"].as_u64().context("Anzahl fehlt")?,
        meta.pointer("/editingInfo/dataLastEditDate").and_then(Value::as_u64),
    ))
}

/// Lädt alle Datensätze seitenweise (stabile Sortierung nach `OBJECTID`) und schreibt sie als Standard-CSV nach `ziel`
/// (zuerst `<ziel>.tmp`, dann umbenannt: nie eine halbe Datei am Zielpfad). Rückgabe: (geschrieben, verworfen).
/// Weicht die Zahl der gelesenen Datensätze von der Zählung ab, ist es ein Fehler (abgeschnittener Abruf).
pub fn abruf(dienst: &Dienst, ziel: &Path) -> Result<(u64, u64)> {
    let agent = agent();
    let (soll, _) = stand(dienst)?;
    let tmp = ziel.with_extension("csv.tmp");
    let mut csv = BufWriter::new(File::create(&tmp)?);
    let (mut geschrieben, mut verworfen, mut gelesen) = (0u64, 0u64, 0u64);
    let mut kopf_fertig = false;
    let mut offset = 0u64;
    loop {
        let (o, s) = (offset.to_string(), SEITE.to_string());
        let seite = json_holen(
            &agent,
            &format!("{}/query", dienst.url()),
            &[
                ("where", "1=1"),
                ("outFields", "*"),
                ("outSR", "4326"),
                ("orderByFields", "OBJECTID"),
                ("resultOffset", &o),
                ("resultRecordCount", &s),
                ("f", "json"),
            ],
        )?;
        let features = seite["features"].as_array().context("Antwort ohne features")?;
        gelesen += features.len() as u64;
        let kandidaten: Vec<Kandidat> = features
            .iter()
            .filter_map(|f| kandidat_aus_feature(dienst, f))
            .collect();
        verworfen += features.len() as u64 - kandidaten.len() as u64;
        if kopf_fertig {
            // Kopfzeile nur einmal: ab der zweiten Seite ohne Kopf anhängen
            let mut puffer = Vec::new();
            schreibe_standard(&mut puffer, kandidaten.clone())?;
            let text = String::from_utf8(puffer)?;
            std::io::Write::write_all(&mut csv, text.split_once('\n').map_or("", |(_, rest)| rest).as_bytes())?;
        } else {
            schreibe_standard(&mut csv, kandidaten.clone())?;
            kopf_fertig = true;
        }
        geschrieben += kandidaten.len() as u64;
        offset += features.len() as u64;
        if features.is_empty() || !seite["exceededTransferLimit"].as_bool().unwrap_or(false) {
            break;
        }
    }
    std::io::Write::flush(&mut csv)?;
    drop(csv);
    if gelesen != soll {
        bail!(
            "{}: {gelesen} Datensätze gelesen, Zählung des Dienstes sagt {soll}",
            dienst.land.kuerzel()
        );
    }
    std::fs::rename(&tmp, ziel)?;
    Ok((geschrieben, verworfen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn f(land: Land, a: Value) -> Option<Kandidat> {
        kandidat_aus_feature(
            Dienst::fuer(land).unwrap(),
            &json!({"attributes": a, "geometry": {"x": 10.1, "y": 54.3}}),
        )
    }

    #[test]
    fn sh_felder_grossgeschrieben_und_zahlen() {
        let k = f(Land::SH, json!({"OBJECTID": 1, "Field2": "DESH1", "QUA": "A", "GMD": "Flensburg, Stadt", "STR": "Fruerlundlücke", "HNR": 14, "ADZ": "a", "POSTPLZ": 24943, "GMDSCHL": 0})).unwrap();
        assert_eq!(
            (k.hausnummer.as_str(), k.ort.as_deref(), k.plz.as_deref()),
            ("14a", Some("Flensburg"), Some("24943"))
        );
        assert_eq!(k.quelle_id, "DESH1");
        assert_eq!(k.qualitaet, Some('A'));
    }

    #[test]
    fn berlin_stadt_fest_und_qualitaet_text() {
        let k = f(Land::BE, json!({"hnr": "52", "hnr_zusatz": "C", "str_name": "Arberstraße", "plz": "10318", "ort_name": "Karlshorst", "qualitaet": "Qualitaet A", "adressid": "104650"})).unwrap();
        assert_eq!(
            (k.ort.as_deref(), k.hausnummer.as_str(), k.qualitaet),
            (Some("Berlin"), "52C", Some('A'))
        );
    }

    #[test]
    fn plz_als_zahl_bekommt_ihre_fuehrende_null_zurueck() {
        let k = f(
            Land::SN,
            json!({"str": "Mühlenstraße", "hnr": "29", "postplz": 9111, "gmd": "Chemnitz"}),
        )
        .unwrap();
        assert_eq!(k.plz.as_deref(), Some("09111"));
    }

    #[test]
    fn hamburg_felder() {
        let k = f(
            Land::HH,
            json!({"OBJECTID": 5, "strname": "Alte Holstenstraße", "hausnr": "59", "zusatz": "", "plz": "21029"}),
        )
        .unwrap();
        assert_eq!(
            (&*k.strasse, k.hausnummer.as_str(), k.ort.as_deref()),
            ("Alte Holstenstraße", "59", Some("Hamburg"))
        );
        assert_eq!(k.quelle_id, "HH-5");
    }

    #[test]
    fn brandenburg_postort_vor_gemeinde() {
        let k = f(Land::BB, json!({"gmd": "Brandenburg an der Havel", "postonm": "Brandenburg", "str": "Große Gartenstraße", "hnr": 50, "adz": " ", "postplz": "14776"})).unwrap();
        assert_eq!(k.ort.as_deref(), Some("Brandenburg"));
        assert_eq!(k.hausnummer, "50");
    }

    #[test]
    fn nrw_und_bw_ohne_plz_zahl_als_zusatz() {
        let k = f(
            Land::NW,
            json!({"STR": "Immenkamp", "HNR": "12", "AZ": null, "plz": "44866", "GMD": "Bochum"}),
        )
        .unwrap();
        assert_eq!(k.hausnummer, "12");
        let bw = f(
            Land::BW,
            json!({"gmd": "Heilbronn", "str": "Renzweg", "hnr": 2, "adz": 3}),
        )
        .unwrap();
        assert_eq!((bw.hausnummer.as_str(), bw.plz), ("2/3", None));
    }

    #[test]
    fn unbrauchbare_zeilen() {
        assert!(f(Land::SH, json!({"STR": "", "HNR": 1})).is_none());
        assert!(f(Land::SH, json!({"STR": "A", "HNR": ""})).is_none());
        let draussen = json!({"attributes": {"STR": "A", "HNR": 1}, "geometry": {"x": 0.0, "y": 0.0}});
        assert!(kandidat_aus_feature(Dienst::fuer(Land::SH).unwrap(), &draussen).is_none());
    }

    #[test]
    fn neun_laender_ohne_doppel() {
        let mut l: Vec<_> = DIENSTE.iter().map(|d| d.land).collect();
        l.sort();
        l.dedup();
        assert_eq!(l.len(), 9);
        assert!(Dienst::fuer(Land::BY).is_none());
    }
}
