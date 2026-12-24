//! Herunterladen großer Dateien: erst in `<ziel>.tmp`, Längen- und Prüfsummenkontrolle, dann umbenennen.

use anyhow::{bail, Context, Result};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(4 * 3600)))
        .build()
        .into()
}

/// Liest die MD5-Prüfsumme aus `<url>.md5` (Geofabrik: "<hex>  <dateiname>"). `None`, wenn die Datei fehlt.
pub fn hole_md5(url: &str) -> Option<String> {
    let text = agent()
        .get(format!("{url}.md5"))
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    let hex = text.split_whitespace().next()?.to_lowercase();
    (hex.len() == 32 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(hex)
}

/// Lädt `url` nach `ziel`. Prüft die angekündigte Länge und, falls angegeben, die MD5-Summe. Rückgabe: Bytes.
pub fn lade(url: &str, ziel: &Path, md5: Option<&str>) -> Result<u64> {
    let tmp = ziel.with_extension("tmp");
    let mut antwort = agent()
        .get(url)
        .call()
        .with_context(|| format!("Abruf fehlgeschlagen: {}", url.split('?').next().unwrap_or(url)))?;
    let soll = antwort.body().content_length();
    let mut quelle = antwort.body_mut().as_reader();
    let mut datei = File::create(&tmp)?;
    let mut ctx = md5::Context::new();
    let (mut n, mut puffer) = (0u64, vec![0u8; 1 << 16]);
    let rate = std::env::var("GEO_DOWNLOAD_KBPS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok());
    let beginn = std::time::Instant::now();
    loop {
        let k = quelle.read(&mut puffer)?;
        if k == 0 {
            break;
        }
        datei.write_all(&puffer[..k])?;
        ctx.consume(&puffer[..k]);
        n += k as u64;
        if let Some(pause) = drossel_pause(n, beginn.elapsed(), rate) {
            std::thread::sleep(pause);
        }
    }
    datei.flush()?;
    if soll.is_some_and(|s| s != n) {
        bail!("Download abgeschnitten: {n} von {} Bytes", soll.unwrap());
    }
    if let Some(erwartet) = md5 {
        let ist = format!("{:x}", ctx.compute());
        if ist != erwartet.to_lowercase() {
            bail!("Prüfsumme (MD5) stimmt nicht: erwartet {erwartet}, erhalten {ist}");
        }
    }
    std::fs::rename(&tmp, ziel)?;
    Ok(n)
}

/// Wie lange nach `bytes` in `vergangen` gewartet werden muss, um im Mittel unter `kbps` KB/s zu bleiben.
fn drossel_pause(bytes: u64, vergangen: Duration, kbps: Option<u64>) -> Option<Duration> {
    let kbps = kbps.filter(|k| *k > 0)?;
    Duration::from_secs_f64(bytes as f64 / (kbps as f64 * 1000.0)).checked_sub(vergangen)
}

/// Gibt es die Datei hinter `url` (HEAD-Anfrage, Antwort 200)? Rückgabe: angekündigte Länge, falls bekannt. Kurze Zeitgrenze (30 s):
/// bis zu 22 Anfragen hintereinander dürfen einen hängenden Server nicht Stunden kosten.
pub fn laenge_per_kopf(url: &str) -> Option<Option<u64>> {
    let a: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let r = a.head(url).call().ok()?;
    Some(r.body().content_length())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drosselung_haelt_die_mittlere_rate() {
        let s = Duration::from_secs;
        assert_eq!(drossel_pause(500_000, s(0), Some(250)), Some(s(2)));
        assert_eq!(drossel_pause(500_000, s(3), Some(250)), None);
        assert_eq!(drossel_pause(500_000, s(0), None), None);
        assert_eq!(drossel_pause(500_000, s(0), Some(0)), None);
    }
}
