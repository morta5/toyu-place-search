//! Releases und der atomare Umschalter: `<wurzel>/releases/<id>/{index,protokoll.json}` und der Verweis `<wurzel>/aktiv`.

use anyhow::{bail, Context, Result};
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

pub const BEHALTEN: usize = 3;

pub fn releases_dir(wurzel: &Path) -> PathBuf {
    wurzel.join("releases")
}

/// Setzt `aktiv` atomar auf `releases/<id>` (relativer Verweis; `rename(2)` über den alten Verweis).
pub fn setze_aktiv(wurzel: &Path, id: &str) -> Result<()> {
    if id.is_empty() || id.contains('/') || id.starts_with('.') {
        bail!("ungültige Release-Kennung");
    }
    if !releases_dir(wurzel).join(id).is_dir() {
        bail!("Release {id} existiert nicht");
    }
    let tmp = wurzel.join(format!(".aktiv.neu.{}", std::process::id()));
    let _ = fs::remove_file(&tmp);
    symlink(Path::new("releases").join(id), &tmp)?;
    fs::rename(&tmp, wurzel.join("aktiv")).context("Umschalten fehlgeschlagen")?;
    Ok(())
}

/// Kennung des aktiven Releases (Ziel des Verweises), `None` wenn es keinen gibt.
pub fn aktives_release(wurzel: &Path) -> Option<String> {
    let ziel = fs::read_link(wurzel.join("aktiv")).ok()?;
    ziel.file_name().map(|n| n.to_string_lossy().into_owned())
}

pub fn alle_releases(wurzel: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(releases_dir(wurzel))
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Löscht ältere Releases, behält die neuesten `BEHALTEN` und immer das aktive. Rückgabe: gelöschte Kennungen.
pub fn aufraeumen(wurzel: &Path) -> Result<Vec<String>> {
    aufraeumen_auf(wurzel, BEHALTEN)
}

/// Zeitkennung eines Laufs (`YYYYMMDDTHHMMSSZ`).
fn ist_zeitkennung(id: &str) -> bool {
    id.len() == 16 && id.as_bytes()[8] == b'T' && id.ends_with('Z') && id[..8].bytes().all(|b| b.is_ascii_digit())
}

pub fn aufraeumen_auf(wurzel: &Path, behalten: usize) -> Result<Vec<String>> {
    let aktiv = aktives_release(wurzel);
    let mut alle = alle_releases(wurzel);
    // von Hand benannte Stände gelten als die ältesten, sonst verdrängen sie den letzten guten Stand eines Laufs
    alle.sort_by_key(|id| (ist_zeitkennung(id), id.clone()));
    let mut geloescht = Vec::new();
    for id in alle.iter().take(alle.len().saturating_sub(behalten)) {
        if Some(id) == aktiv.as_ref() {
            continue;
        }
        fs::remove_dir_all(releases_dir(wurzel).join(id))?;
        geloescht.push(id.clone());
    }
    Ok(geloescht)
}

/// Freier Platz (Bytes) des Dateisystems unter `pfad`.
pub fn freier_platz(pfad: &Path) -> Result<u64> {
    let c = std::ffi::CString::new(pfad.as_os_str().as_encoded_bytes())?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        bail!("Plattenplatz von {} nicht lesbar", pfad.display());
    }
    Ok(s.f_bavail as u64 * s.f_frsize as u64)
}

pub fn verzeichnis_groesse(pfad: &Path) -> u64 {
    fs::read_dir(pfad)
        .map(|d| {
            d.flatten()
                .map(|e| match e.metadata() {
                    Ok(m) if m.is_dir() => verzeichnis_groesse(&e.path()),
                    Ok(m) => m.len(),
                    Err(_) => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(w: &Path, id: &str) {
        fs::create_dir_all(releases_dir(w).join(id)).unwrap();
    }

    #[test]
    fn umschalten_ist_ein_verweistausch() {
        let d = tempfile::tempdir().unwrap();
        release(d.path(), "a");
        release(d.path(), "b");
        assert_eq!(aktives_release(d.path()), None);
        setze_aktiv(d.path(), "a").unwrap();
        assert_eq!(aktives_release(d.path()).as_deref(), Some("a"));
        setze_aktiv(d.path(), "b").unwrap();
        assert_eq!(aktives_release(d.path()).as_deref(), Some("b"));
        assert!(d.path().join("aktiv").is_symlink());
    }

    #[test]
    fn ungueltige_kennungen_und_unbekannte_releases() {
        let d = tempfile::tempdir().unwrap();
        release(d.path(), "a");
        for id in ["", "../a", "a/b", ".versteckt", "fehlt"] {
            assert!(setze_aktiv(d.path(), id).is_err(), "{id}");
        }
        assert_eq!(aktives_release(d.path()), None, "kein Verweis bei Fehler");
    }

    #[test]
    fn aufraeumen_behaelt_drei_und_das_aktive() {
        let d = tempfile::tempdir().unwrap();
        for id in ["1", "2", "3", "4", "5"] {
            release(d.path(), id);
        }
        setze_aktiv(d.path(), "1").unwrap();
        let weg = aufraeumen(d.path()).unwrap();
        assert_eq!(weg, vec!["2".to_string()]);
        assert_eq!(alle_releases(d.path()), vec!["1", "3", "4", "5"]);
    }

    #[test]
    fn von_hand_benannte_releases_verdraengen_den_letzten_guten_stand_nicht() {
        let d = tempfile::tempdir().unwrap();
        let ids = [
            "20261201T203000Z",
            "20261202T203000Z",
            "20261203T203000Z",
            "20261204T203000Z",
            "de-je-land-3",
            "de-ziele-1",
        ];
        for id in ids {
            release(d.path(), id);
        }
        setze_aktiv(d.path(), "20261204T203000Z").unwrap();
        aufraeumen(d.path()).unwrap();
        assert_eq!(
            alle_releases(d.path()),
            vec!["20261202T203000Z", "20261203T203000Z", "20261204T203000Z"]
        );
    }

    #[test]
    fn platz_wird_gelesen() {
        assert!(freier_platz(Path::new("/tmp")).unwrap() > 0);
    }
}
