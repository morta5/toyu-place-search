//! Hausnummern: Vergleichsform und nächste Nummer (Verhalten von `adressSuche-hn`).

/// "6 A" -> "6a"; "/" und "-" bleiben erhalten.
pub fn normalisiere_hausnummer(h: &str) -> String {
    h.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Führende Zahl: "38a" -> 38, "a38" -> None.
pub fn hausnummer_zahl(h: &str) -> Option<u32> {
    let t = h.trim_start();
    let ziffern: String = t.chars().take_while(char::is_ascii_digit).collect();
    if ziffern.is_empty() || ziffern.len() > 9 {
        return None;
    }
    ziffern.parse().ok()
}

/// Wählt aus `verfuegbar` die passendste Nummer: 1. gleich (exakt, dann normalisiert), 2. gleiche Zahl
/// mit anderem Zusatz, 3. numerisch nächste. Leere Eingabe oder Liste: `None`.
pub fn finde_naechste_hausnummer<'a, S: AsRef<str>>(ziel: &str, verfuegbar: &'a [S]) -> Option<&'a str> {
    if verfuegbar.is_empty() || ziel.trim().is_empty() {
        return None;
    }
    let ziel_strip = ziel.trim();
    if let Some(h) = verfuegbar.iter().find(|h| h.as_ref().trim() == ziel_strip) {
        return Some(h.as_ref());
    }
    let ziel_norm = normalisiere_hausnummer(ziel);
    if let Some(h) = verfuegbar
        .iter()
        .find(|h| normalisiere_hausnummer(h.as_ref()) == ziel_norm)
    {
        return Some(h.as_ref());
    }
    let Some(zahl) = hausnummer_zahl(ziel) else {
        return Some(verfuegbar[0].as_ref());
    };
    let mut beste: Option<((u64, u64), &str)> = None;
    for h in verfuegbar {
        let Some(z) = hausnummer_zahl(h.as_ref()) else { continue };
        let abstand = (i64::from(z) - i64::from(zahl)).unsigned_abs();
        // die andere Straßenseite erst, wenn es auf dieser keine Nummer gibt
        let rang = (abstand % 2, abstand);
        // gleiche Zahl (Abstand 0) gewinnt; bei Gleichstand die erste in der Liste
        if beste.map_or(true, |(a, _)| rang < a) {
            beste = Some((rang, h.as_ref()));
        }
    }
    beste.map(|(_, h)| h).or(Some(verfuegbar[0].as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zahl_parsen() {
        assert_eq!(hausnummer_zahl("38"), Some(38));
        assert_eq!(hausnummer_zahl("  7 "), Some(7));
        assert_eq!(hausnummer_zahl("38a"), Some(38));
        assert_eq!(hausnummer_zahl("38 a"), Some(38));
        assert_eq!(hausnummer_zahl("38-40"), Some(38));
        assert_eq!(hausnummer_zahl(""), None);
        assert_eq!(hausnummer_zahl("a38"), None);
        assert_eq!(hausnummer_zahl("no-number"), None);
        assert_eq!(hausnummer_zahl("99999999999999"), None);
    }

    #[test]
    fn schreibweise() {
        for (e, s) in [
            ("6a", "6a"),
            ("6A", "6a"),
            ("6 a", "6a"),
            (" 6 A ", "6a"),
            ("12-14", "12-14"),
            ("6/1", "6/1"),
            ("", ""),
        ] {
            assert_eq!(normalisiere_hausnummer(e), s);
        }
    }

    /// Unbekannte Nummern bekommen die Lage der nächsten bekannten: zuerst auf derselben Straßenseite (gerade/ungerade).
    #[test]
    fn naechste_bevorzugt_dieselbe_strassenseite() {
        assert_eq!(finde_naechste_hausnummer("8", &["7", "12"]), Some("12"));
        assert_eq!(finde_naechste_hausnummer("12a", &["11", "12", "14"]), Some("12"));
        assert_eq!(finde_naechste_hausnummer("5", &["4", "8"]), Some("4"));
    }

    #[test]
    fn naechste() {
        assert_eq!(finde_naechste_hausnummer("21", &["20", "21", "22"]), Some("21"));
        assert_eq!(finde_naechste_hausnummer("21a", &["21a", "21b"]), Some("21a"));
        assert!(matches!(
            finde_naechste_hausnummer("21c", &["21a", "21b"]),
            Some("21a" | "21b")
        ));
        assert!(matches!(
            finde_naechste_hausnummer("10b", &["10", "10a"]),
            Some("10" | "10a")
        ));
        assert_eq!(finde_naechste_hausnummer("21", &["22", "130"]), Some("22"));
        assert!(matches!(
            finde_naechste_hausnummer("17", &["110", "16", "18"]),
            Some("16" | "18")
        ));
        assert_eq!(finde_naechste_hausnummer::<&str>("10", &[]), None);
        assert_eq!(finde_naechste_hausnummer("", &["1", "2"]), None);
    }

    #[test]
    fn grossklein_und_leerzeichen() {
        assert_eq!(
            finde_naechste_hausnummer("11A", &["10", "11", "11a", "12"]),
            Some("11a")
        );
        assert_eq!(finde_naechste_hausnummer("12a", &["12", "12A", "13"]), Some("12A"));
        assert_eq!(finde_naechste_hausnummer("12a", &["12 a", "13"]), Some("12 a"));
    }
}
