use crate::{abstand_zu, autocomplete::stadt_im_text, lade, stadt_passt};
use geo_core::{
    aehnlichkeit, finde_naechste_hausnummer, haversine_km, normalisiere_hausnummer, normalisiere_kompakt,
    normalisiere_strasse, stamm,
};
use geo_index::{AdresseRef, Index, StrasseRef};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Validierung {
    pub exists: bool,
    pub address_id: Option<u32>,
    pub street_name: Option<String>,
    pub city: Option<String>,
    pub postal_code: Option<String>,
    pub house_number: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub distance_km: Option<f64>,
    pub match_type: Option<&'static str>,
    pub confidence: Option<f64>,
    /// Die Nummer ist nicht bekannt: Sie steht so wie eingegeben da, die Lage ist die der nächsten bekannten Nummer der Straße.
    pub approximate: bool,
    pub staat: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Art {
    Exakt,
    Aehnlich,
    Phonetisch,
}

fn finde_strassen(idx: &Index, name: &str, stadt: Option<&str>) -> (Vec<StrasseRef>, Art) {
    let norm = normalisiere_strasse(name);
    let qk = norm.replace(' ', "");
    let filter = |v: Vec<StrasseRef>| -> Vec<StrasseRef> {
        match stadt {
            Some(st) => v.into_iter().filter(|s| stadt_passt(s, st)).collect(),
            None => v,
        }
    };
    if qk.is_empty() {
        return (vec![], Art::Exakt);
    }
    let v = filter(lade(idx, idx.namen_exakt(&qk)));
    if !v.is_empty() {
        return (v, Art::Exakt);
    }
    let v = filter(lade(
        idx,
        idx.namen_aehnlich(&qk, if qk.chars().count() >= 8 { 2 } else { 1 }, 500),
    ));
    if !v.is_empty() {
        return (v, Art::Aehnlich);
    }
    let mut ids = Vec::new();
    for k in geo_index::phonetik_schluessel(&norm)
        .into_iter()
        .filter(|k| !k.starts_with("s:"))
    {
        ids.extend(idx.phonetik(&k));
    }
    (filter(lade(idx, ids)), Art::Phonetisch)
}

fn hat_nummer(idx: &Index, s: &StrasseRef, hn_norm: &str) -> bool {
    idx.adressen_der_strasse(s)
        .any(|a| normalisiere_hausnummer(&a.hausnummer) == hn_norm)
}

fn waehle<'a>(
    idx: &Index,
    kandidaten: &'a [StrasseRef],
    hn_norm: &str,
    lat: Option<f64>,
    lon: Option<f64>,
) -> Option<&'a StrasseRef> {
    kandidaten.iter().min_by(|a, b| {
        let (ha, hb) = (hat_nummer(idx, a, hn_norm), hat_nummer(idx, b, hn_norm));
        hb.cmp(&ha) // Straße mit der Nummer zuerst
            .then_with(|| match lat.zip(lon) {
                Some((la, lo)) => abstand_zu(a, la, lo).total_cmp(&abstand_zu(b, la, lo)),
                None => b.adressen_anzahl.cmp(&a.adressen_anzahl),
            })
            .then_with(|| a.id.cmp(&b.id))
    })
}

fn ergebnis(
    idx: &Index,
    s: &StrasseRef,
    hn: &str,
    art: &'static str,
    konfidenz: f64,
    lat: Option<f64>,
    lon: Option<f64>,
) -> Validierung {
    let nummern: Vec<AdresseRef> = idx.adressen_der_strasse(s).collect();
    let mut v = Validierung {
        exists: true,
        staat: s.staat,
        street_name: Some(s.name.clone()),
        city: Some(s.ort.clone()),
        postal_code: s.plz.clone(),
        match_type: Some(art),
        confidence: Some((konfidenz * 100.0).round() / 100.0),
        ..Default::default()
    };
    let (zielpunkt_lat, zielpunkt_lon);
    // nur was wie eine Hausnummer aussieht, wird übernommen
    let echt = hn != "0" && hn.starts_with(|c: char| c.is_ascii_digit());
    if hn == "0" || nummern.is_empty() {
        v.house_number = Some(if echt { hn.into() } else { "0".into() });
        v.approximate = echt;
        v.match_type = Some(if art == "exact" || art == "phonetic_voice" {
            art
        } else {
            art
        });
        if hn != "0" && art == "exact" {
            v.match_type = Some("street_only");
        }
        (zielpunkt_lat, zielpunkt_lon) = (s.lat, s.lon);
    } else {
        let namen: Vec<&str> = nummern.iter().map(|a| a.hausnummer.as_str()).collect();
        let gewaehlt = finde_naechste_hausnummer(hn, &namen).unwrap_or(namen[0]);
        let a = nummern.iter().find(|a| a.hausnummer == gewaehlt).unwrap();
        v.address_id = Some(a.id);
        v.house_number = Some(a.hausnummer.clone());
        v.postal_code = a.plz.clone().or(v.postal_code);
        if normalisiere_hausnummer(&a.hausnummer) != normalisiere_hausnummer(hn) {
            v.match_type = Some("nearest_house_number");
            v.confidence = v.confidence.map(|c| (c * 0.9 * 100.0).round() / 100.0);
            if echt {
                v.address_id = None;
                v.house_number = Some(hn.into());
                v.approximate = true;
            }
        }
        (zielpunkt_lat, zielpunkt_lon) = (a.lat, a.lon);
    }
    v.latitude = Some(zielpunkt_lat);
    v.longitude = Some(zielpunkt_lon);
    v.distance_km = lat
        .zip(lon)
        .map(|(la, lo)| (haversine_km(la, lo, zielpunkt_lat, zielpunkt_lon) * 100.0).round() / 100.0);
    v
}

pub fn validate(
    idx: &Index,
    street_name: &str,
    house_number: &str,
    city: Option<&str>,
    lat: Option<f64>,
    lon: Option<f64>,
) -> Validierung {
    let mut name = street_name.to_string();
    let mut stadt = city.map(normalisiere_kompakt).filter(|s| !s.is_empty());
    if stadt.is_none() {
        if let Some((rest, st)) = stadt_im_text(idx, &normalisiere_strasse(&name)) {
            name = rest;
            stadt = Some(st);
        }
    }
    let (kandidaten, art) = finde_strassen(idx, &name, stadt.as_deref());
    let hn = house_number.trim();
    let Some(s) = waehle(idx, &kandidaten, &normalisiere_hausnummer(hn), lat, lon) else {
        return Validierung::default();
    };
    let (typ, konf) = match art {
        Art::Exakt => ("exact", 1.0),
        Art::Aehnlich => (
            "fuzzy",
            aehnlichkeit(
                &normalisiere_strasse(&name).replace(' ', ""),
                &normalisiere_strasse(&s.name).replace(' ', ""),
            ),
        ),
        Art::Phonetisch => ("phonetic", 0.6),
    };
    ergebnis(idx, s, hn, typ, konf, lat, lon)
}

/// Schwelle der Altlösung (`validate_voice`).
pub const SPRACH_SCHWELLE: f64 = 0.65;
const SPRACH_RADIUS_KM: f64 = 50.0;

/// Sprachvariante: sucht ähnlich *klingende* Straßen (Kölner Phonetik des Namensstamms) im Umkreis von 50 km um den Standort.
/// Die Sicherheit ergibt sich aus der Ähnlichkeit der Phonetik-Codes und des Stamms (höherer Wert gewinnt).
pub fn validate_voice(
    idx: &Index,
    street_name: &str,
    house_number: &str,
    city: Option<&str>,
    lat: Option<f64>,
    lon: Option<f64>,
) -> Validierung {
    let stadt = city.map(normalisiere_kompakt).filter(|s| !s.is_empty());
    let st = stamm(street_name);
    let code = geo_core::phonetik::koelner(&st);
    if code.is_empty() {
        return Validierung::default();
    }
    // wie die Altlösung zuerst die gewöhnlichen Stufen: nur was dort fern oder unsicher ist, sucht nach dem Klang
    let gewoehnlich = validate(idx, street_name, house_number, city, lat, lon);
    if gewoehnlich.exists
        && gewoehnlich.confidence.is_some_and(|k| k >= 0.89)
        && gewoehnlich.distance_km.map_or(true, |d| d <= SPRACH_RADIUS_KM)
    {
        return gewoehnlich;
    }
    let voll = geo_core::phonetik::koelner(street_name);
    let mut ids = idx.namen_exakt(&normalisiere_strasse(street_name).replace(' ', ""));
    ids.extend(idx.phonetik_aehnlich(&format!("s:{code}"), if code.len() >= 5 { 1 } else { 0 }, 2000));
    // auch der ganze Name klingt ähnlich (Endung falsch gesprochen: "Holstenstrase")
    ids.extend(idx.phonetik_aehnlich(&format!("k:{voll}"), if voll.len() >= 7 { 1 } else { 0 }, 2000));
    // bei gleichem Klang gewinnt die ähnlichere Schreibweise, dann die nähere Straße
    let mut bester: Option<(f64, (f64, f64), StrasseRef)> = None;
    let gehoert = normalisiere_strasse(street_name);
    for s in lade(idx, ids) {
        if stadt.as_deref().is_some_and(|c| !stadt_passt(&s, c)) {
            continue;
        }
        if lat
            .zip(lon)
            .is_some_and(|(la, lo)| abstand_zu(&s, la, lo) > SPRACH_RADIUS_KM)
        {
            continue;
        }
        let eigener_stamm = stamm(&s.name);
        let konf = aehnlichkeit(&code, &geo_core::phonetik::koelner(&eigener_stamm))
            .max(aehnlichkeit(&st, &eigener_stamm))
            .max(aehnlichkeit(&voll, &geo_core::phonetik::koelner(&s.name)));
        if konf >= SPRACH_SCHWELLE {
            let gleichstand = (
                aehnlichkeit(&gehoert, &normalisiere_strasse(&s.name)),
                lat.zip(lon).map_or(0.0, |(la, lo)| -abstand_zu(&s, la, lo)),
            );
            if bester.as_ref().map_or(true, |(k, g, _)| (konf, gleichstand) > (*k, *g)) {
                bester = Some((konf, gleichstand, s));
            }
        }
    }
    match bester {
        Some((k, _, s)) => ergebnis(idx, &s, house_number.trim(), "phonetic_voice", k, lat, lon),
        None => Validierung::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdaten::index;

    #[test]
    fn exakt_weich_null_unbekannt() {
        let i = index();
        let v = validate(i, "Hauptstraße", "1", Some("Teststadt"), None, None);
        assert_eq!(
            (v.exists, v.match_type, v.house_number.as_deref()),
            (true, Some("exact"), Some("1"))
        );
        let v = validate(i, "Hauptstraße", "8", Some("Teststadt"), None, None);
        assert_eq!(
            (v.match_type, v.house_number.as_deref()),
            (Some("nearest_house_number"), Some("8"))
        );
        // eine unbekannte Nummer bleibt die eingegebene, mit der Lage der nächsten bekannten und als ungefähr markiert
        let sieben = validate(i, "Hauptstraße", "7", Some("Teststadt"), None, None);
        let neun = validate(i, "Hauptstraße", "9", Some("Teststadt"), None, None);
        assert_eq!(neun.house_number.as_deref(), Some("9"));
        assert!(neun.approximate && !sieben.approximate);
        assert!(neun.latitude.is_some() && neun.address_id.is_none());
        let ohne = validate(i, "Straße ohne Hausnummern", "4", Some("Teststadt"), None, None);
        assert_eq!(
            (ohne.house_number.as_deref(), ohne.approximate, ohne.latitude.is_some()),
            (Some("4"), true, true)
        );
        let v = validate(i, "Straße ohne Hausnummern", "0", Some("Teststadt"), None, None);
        assert_eq!(v.house_number.as_deref(), Some("0"));
        assert!(!validate(i, "Gibtesnicht", "1", None, None, None).exists);
        assert!(!validate(i, "", "1", None, None, None).exists);
    }

    #[test]
    fn falsche_stadt_ist_kein_treffer() {
        assert!(!validate(index(), "Bahnhofstraße", "10", Some("Nachbarort"), None, None).exists);
    }

    #[test]
    fn amtliche_anzeige_der_nummer_gewinnt() {
        let v = validate(index(), "Hauptstraße", "11a", Some("Teststadt"), None, None);
        assert_eq!(v.house_number.as_deref(), Some("11 A"));
        assert_eq!(v.match_type, Some("exact"));
    }

    #[test]
    fn stadt_im_strassentext() {
        let v = validate(index(), "Hauptstraße Nachbarort", "9", None, None, None);
        assert_eq!(v.city.as_deref(), Some("Nachbarort"));
    }

    #[test]
    fn voice_schwelle_und_radius() {
        let i = index();
        let v = validate_voice(i, "Buschlederstraße", "12", None, Some(54.335), Some(10.12));
        assert_eq!(v.street_name.as_deref(), Some("Boostedter Straße"));
        assert!(v.confidence.unwrap() >= SPRACH_SCHWELLE, "{v:?}");
        assert!(!validate_voice(i, "Zzzzzzzzweg", "1", None, Some(54.335), Some(10.12)).exists);
        assert!(!validate_voice(i, "Buschlederstraße", "12", None, Some(53.55), Some(9.99)).exists);
    }

    #[test]
    fn voice_falsch_gesprochene_endung() {
        let v = validate_voice(index(), "Bahnhofstrase", "10", None, Some(54.32), Some(10.14));
        assert_eq!(v.street_name.as_deref(), Some("Bahnhofstraße"));
    }

    #[test]
    fn voice_exakter_name_hat_konfidenz_eins() {
        let v = validate_voice(index(), "Bahnhofstraße", "10", None, Some(54.32), Some(10.14));
        assert_eq!(v.confidence, Some(1.0));
    }
}
