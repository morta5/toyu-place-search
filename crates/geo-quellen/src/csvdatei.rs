//! Zwei CSV-Formate: (1) das eigene Standardformat (Ausgabe von `esri::abruf`), (2) die Original-Esri-CSV
//! der Altlösung (`Adressen_Schleswig_Holstein_*.csv`, Koordinaten EPSG:3857).

use anyhow::{bail, Context, Result};
use geo_core::{in_deutschland, Kandidat, Land, Pool, Quelle};
use std::io::{Read, Write};

const KOPF: [&str; 10] = [
    "quelle_id",
    "strasse",
    "hausnummer",
    "plz",
    "ort",
    "gemeinde_schluessel",
    "land",
    "lat",
    "lon",
    "qualitaet",
];

pub fn schreibe_standard<W: Write>(w: W, zeilen: impl IntoIterator<Item = Kandidat>) -> Result<u64> {
    let mut csv = csv::Writer::from_writer(w);
    csv.write_record(KOPF)?;
    let mut n = 0;
    for k in zeilen {
        csv.write_record([
            k.quelle_id.as_str(),
            &&k.strasse,
            &k.hausnummer,
            k.plz.as_deref().unwrap_or(""),
            k.ort.as_deref().unwrap_or(""),
            k.gemeinde_schluessel.as_deref().unwrap_or(""),
            k.land.map(|l| l.kuerzel()).unwrap_or(""),
            &format!("{:.7}", k.lat),
            &format!("{:.7}", k.lon),
            &k.qualitaet.map(String::from).unwrap_or_default(),
        ])?;
        n += 1;
    }
    csv.flush()?;
    Ok(n)
}

/// Postleitzahl aus einer Zahlenspalte: führende Nullen gehen verloren ("9111" statt "09111", Sachsen), deutsche PLZ haben 5 Stellen.
pub fn plz_normal(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    Some(if t.len() < 5 && t.bytes().all(|b| b.is_ascii_digit()) {
        format!("{t:0>5}")
    } else {
        t.to_string()
    })
}

fn nicht_leer(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Liest das Standardformat. Prüft den Kopf; Zeilen mit unbrauchbarer Koordinate werden gezählt und übersprungen.
/// Rückgabe: (Kandidaten, verworfene Zeilen).
pub fn lese_standard<R: Read>(r: R) -> Result<(Vec<Kandidat>, u64)> {
    let mut csv = csv::ReaderBuilder::new().flexible(false).from_reader(r);
    let kopf = csv.headers()?.clone();
    if kopf.iter().collect::<Vec<_>>() != KOPF {
        bail!("Spaltenkopf der Quelle entspricht nicht dem Standardformat: {:?}", kopf);
    }
    let mut pool = Pool::default();
    let (mut aus, mut verworfen) = (Vec::new(), 0);
    for z in csv.records() {
        let z = z.context("CSV-Zeile unlesbar")?;
        let (Ok(lat), Ok(lon)) = (z[7].parse::<f64>(), z[8].parse::<f64>()) else {
            verworfen += 1;
            continue;
        };
        if !in_deutschland(lat, lon) || z[1].trim().is_empty() || z[2].trim().is_empty() {
            verworfen += 1;
            continue;
        }
        aus.push(Kandidat {
            quelle: Quelle::Amtlich,
            // Kennung und Gemeindeschlüssel werden beim Zusammenführen nicht gebraucht und nicht gehalten (Arbeitsspeicher)
            quelle_id: String::new(),
            strasse: pool.kuerze(z[1].trim()),
            hausnummer: z[2].trim().to_string(),
            plz: plz_normal(&z[3]).map(|p| pool.kuerze(&p)),
            ort: nicht_leer(&z[4]).map(|o| pool.kuerze(&o)),
            gemeinde_schluessel: None,
            land: Land::aus_kuerzel(&z[6]),
            staat: 0,
            lat,
            lon,
            qualitaet: z[9].chars().next(),
        });
    }
    Ok((aus, verworfen))
}

/// EPSG:3857 -> WGS84.
pub fn mercator_nach_wgs84(x: f64, y: f64) -> (f64, f64) {
    const R: f64 = 6_378_137.0;
    let lon = (x / R).to_degrees();
    let lat = (2.0 * (y / R).exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees();
    (lat, lon)
}

/// Liest die Original-Esri-CSV (UTF-8, evtl. mit BOM): `Qualität, Gemeindename, Straßenname, Hausnummer,
/// Adressierungszusatz, PLZ, x, y`. Gemeinde = Text vor dem ersten Komma. Der Zusatz wird (anders als in der
/// Altlösung) an die Hausnummer gehängt.
pub fn lese_esri_original<R: Read>(r: R, land: Land) -> Result<(Vec<Kandidat>, u64)> {
    let mut csv = csv::ReaderBuilder::new().from_reader(r);
    let kopf = csv.headers()?.clone();
    let idx = |n: &str| -> Result<usize> {
        kopf.iter()
            .position(|h| h.trim_start_matches('\u{feff}') == n)
            .with_context(|| format!("Spalte {n} fehlt in der Esri-CSV"))
    };
    let (i_q, i_g, i_s, i_h, i_z, i_p, i_x, i_y) = (
        idx("Qualität")?,
        idx("Gemeindename")?,
        idx("Straßenname")?,
        idx("Hausnummer")?,
        idx("Adressierungszusatz")?,
        idx("PLZ")?,
        idx("x")?,
        idx("y")?,
    );
    let mut pool = Pool::default();
    let (mut aus, mut verworfen) = (Vec::new(), 0);
    for z in csv.records() {
        let z = z?;
        let (Ok(x), Ok(y)) = (z[i_x].parse::<f64>(), z[i_y].parse::<f64>()) else {
            verworfen += 1;
            continue;
        };
        let (lat, lon) = mercator_nach_wgs84(x, y);
        let nummer = format!("{}{}", z[i_h].trim(), z[i_z].trim());
        if !in_deutschland(lat, lon) || z[i_s].trim().is_empty() || nummer.is_empty() {
            verworfen += 1;
            continue;
        }
        aus.push(Kandidat {
            quelle: Quelle::Amtlich,
            quelle_id: String::new(),
            strasse: pool.kuerze(z[i_s].trim()),
            hausnummer: nummer,
            plz: plz_normal(&z[i_p]).map(|p| pool.kuerze(&p)),
            ort: nicht_leer(z[i_g].split(',').next().unwrap_or("")).map(|o| pool.kuerze(&o)),
            gemeinde_schluessel: None,
            land: Some(land),
            staat: 0,
            lat,
            lon,
            qualitaet: z[i_q].chars().next(),
        });
    }
    Ok((aus, verworfen))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k() -> Kandidat {
        Kandidat {
            quelle: Quelle::Amtlich,
            quelle_id: "X1".into(),
            strasse: "Hauptstraße, Nord".into(),
            hausnummer: "12a".into(),
            plz: Some("24103".into()),
            ort: Some("Kiel".into()),
            gemeinde_schluessel: None,
            land: Some(Land::SH),
            staat: 0,
            lat: 54.32,
            lon: 10.13,
            qualitaet: Some('A'),
        }
    }

    #[test]
    fn standard_rundreise_mit_komma_im_namen() {
        let mut puffer = Vec::new();
        assert_eq!(schreibe_standard(&mut puffer, [k()]).unwrap(), 1);
        let (gelesen, verw) = lese_standard(&puffer[..]).unwrap();
        assert_eq!(verw, 0);
        // Kennung wird beim Lesen bewusst nicht gehalten (Arbeitsspeicher beim Bau)
        assert_eq!(
            gelesen,
            vec![Kandidat {
                quelle_id: String::new(),
                ..k()
            }]
        );
    }

    #[test]
    fn plz_fuehrende_null_wird_wiederhergestellt() {
        assert_eq!(plz_normal("9111").as_deref(), Some("09111"));
        assert_eq!(plz_normal("1067").as_deref(), Some("01067"));
        assert_eq!(plz_normal("24103").as_deref(), Some("24103"));
        assert_eq!(plz_normal(" 06108 ").as_deref(), Some("06108"));
        assert_eq!(plz_normal("").as_deref(), None);
        assert_eq!(
            plz_normal("A1").as_deref(),
            Some("A1"),
            "Nichtzahlen bleiben unverändert"
        );
        let csv = "quelle_id,strasse,hausnummer,plz,ort,gemeinde_schluessel,land,lat,lon,qualitaet\nSN-1,Mühlenstraße,29,9111,Chemnitz,0,SN,50.84,12.92,A\n";
        assert_eq!(
            lese_standard(csv.as_bytes()).unwrap().0[0].plz.as_deref(),
            Some("09111")
        );
    }

    #[test]
    fn standard_falscher_kopf_ist_fehler() {
        assert!(lese_standard("a,b\n1,2\n".as_bytes()).is_err());
    }

    #[test]
    fn standard_verwirft_koordinate_ausserhalb_und_leere_nummer() {
        let mut p = Vec::new();
        let mut aussen = k();
        aussen.lat = 0.0;
        let mut ohne = k();
        ohne.hausnummer.clear();
        schreibe_standard(&mut p, [aussen, ohne, k()]).unwrap();
        let (g, v) = lese_standard(&p[..]).unwrap();
        assert_eq!((g.len(), v), (1, 2));
    }

    #[test]
    fn mercator_flensburg() {
        let (lat, lon) = mercator_nach_wgs84(1051756.8109, 7321403.4253);
        assert!((lat - 54.78).abs() < 0.05 && (lon - 9.44).abs() < 0.05, "{lat} {lon}");
    }

    #[test]
    fn esri_original_zeile() {
        let csv = "\u{feff}OBJECTID,OID,Qualität,Landschlüssel,Land,Kreisschlüssel,Kreisname,Gemeindeschlüssel,Gemeindename,Ortsschlüssel,Ortsname,Straßenschlüssel,Straßenname,Hausnummer,Adressierungszusatz,PLZ,x,y\n\
1,DESH1,A,1,Schleswig-Holstein,1,\"Flensburg, Stadt\",0,\"Flensburg, Stadt\",900,Jürgensby,1,Adelbyer Kirchenweg,10,a,24943,1051756.8109,7321403.4253\n";
        let (g, v) = lese_esri_original(csv.as_bytes(), Land::SH).unwrap();
        assert_eq!(v, 0);
        assert_eq!(g[0].ort.as_deref(), Some("Flensburg"));
        assert_eq!(g[0].hausnummer, "10a");
        assert_eq!(g[0].plz.as_deref(), Some("24943"));
        assert_eq!(g[0].qualitaet, Some('A'));
    }
}
