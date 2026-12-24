//! Zerlegung eines Freitextes wie "Hauptstraße 12a, 24103 Kiel" in Straße, Hausnummer, PLZ und Ort.

use geo_core::{normalisiere_kompakt, postleitzahl::PlzFormen};

#[derive(Debug, PartialEq, Eq, Default, Clone)]
pub struct Anschrift {
    pub strasse: String,
    pub hausnummer: Option<String>,
    pub plz: Option<String>,
    pub ort: Option<String>,
}

/// Wörter eines Abschnitts; mehrteilige Postleitzahlen ("1234 AB", "731 31") bleiben ein Wort.
fn woerter(s: &str, f: &PlzFormen) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for w in s.split_whitespace() {
        if let Some(vor) = v.last_mut() {
            let paar = format!("{vor} {w}");
            if f.passt(&paar) {
                *vor = paar;
                continue;
            }
        }
        v.push(w.to_string());
    }
    v
}

fn beginnt_mit_ziffer(t: &str) -> bool {
    t.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// Ist das Wort an Stelle `i` hinter der Straße eine Postleitzahl? Kurze Formen (bis 4 Zeichen, etwa "1010") sehen wie
/// Hausnummern aus und gelten nur, wenn noch ein Ort folgt oder davor schon eine Zahl steht.
fn ist_plz_in(t: &[String], i: usize, f: &PlzFormen) -> bool {
    f.passt(&t[i]) && (t[i].len() > 4 || i + 1 < t.len() || t[..i].iter().any(|w| beginnt_mit_ziffer(w)))
}

fn hat_hausnummer(t: &[String], f: &PlzFormen) -> bool {
    (1..t.len()).any(|i| beginnt_mit_ziffer(&t[i]) && !ist_plz_in(t, i, f))
}

/// Zerlegt einen Teil ohne Komma. `strasse_teil` darf PLZ und Ort hinter der Straße enthalten ("An den Gärten 29999 Musterwalde");
/// `ort_teil` ist der Abschnitt, der die Ortsangabe trägt ("29999 Musterwalde" bzw. "Musterwalde").
fn zerlege(strasse_teil: &str, ort_teil: &str, f: &PlzFormen) -> Anschrift {
    let mut tokens = woerter(strasse_teil, f);
    let mut a = Anschrift::default();
    let mut ort_tokens: Vec<String> = Vec::new();

    // PLZ ab Position 1 trennt Straße (davor) und Ort (dahinter)
    if let Some(p) = (1..tokens.len()).find(|&i| ist_plz_in(&tokens, i, f)) {
        ort_tokens.extend(tokens.split_off(p + 1));
        a.plz = tokens.pop();
    }
    // Hausnummer: erstes Wort ab Position 1, das mit einer Ziffer beginnt (und keine PLZ ist)
    if let Some(pos) = tokens
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, t)| beginnt_mit_ziffer(t))
        .map(|(i, _)| i)
    {
        let mut hn = tokens[pos].clone();
        let mut ende = pos + 1;
        if let Some(n) = tokens
            .get(ende)
            .filter(|n| n.chars().count() == 1 && n.chars().all(char::is_alphabetic))
        {
            hn.push_str(n);
            ende += 1;
        }
        ort_tokens.splice(0..0, tokens.split_off(ende));
        tokens.truncate(pos);
        a.hausnummer = Some(hn);
    } else if tokens.len() > 1 && beginnt_mit_ziffer(&tokens[0]) && !tokens[0].ends_with('.') && !f.passt(&tokens[0]) {
        // Hausnummer vor der Straße ("7 Rue de l'Église"); "1. Mai Straße" bleibt ein Name
        a.hausnummer = Some(tokens.remove(0));
    }
    a.strasse = tokens.join(" ");
    let mut ort = Vec::new();
    for t in ort_tokens.into_iter().chain(woerter(ort_teil, f)) {
        if f.passt(&t) && a.plz.is_none() {
            a.plz = Some(t);
        } else {
            ort.push(t);
        }
    }
    if !ort.is_empty() {
        a.ort = Some(ort.join(" "));
    }
    a
}

/// Wie `parse_anschrift` mit den Postleitzahlformen des Bestands; zusätzlich: "Ort, Straße" ohne Hausnummer, wobei der Abschnitt
/// vor dem Komma ein bekannter Ort ist und der dahinter keiner; und bei Hausnummer vor der Straße ohne Komma wird ein bekannter
/// Ort am Ende abgetrennt. `ort_bekannt` bekommt den kompakten Namen.
pub fn parse_anschrift_mit(q: &str, ort_bekannt: &dyn Fn(&str) -> bool, f: &PlzFormen) -> Anschrift {
    if let Some((links, rechts)) = q.split_once(',') {
        let (links, rechts) = (links.trim(), rechts.trim());
        let (l, r) = (woerter(links, f), woerter(rechts, f));
        if !l.iter().any(|t| f.passt(t))
            && !hat_hausnummer(&l, f)
            && !hat_hausnummer(&r, f)
            && ort_bekannt(&normalisiere_kompakt(links))
            && !ort_bekannt(&normalisiere_kompakt(rechts))
        {
            return zerlege(rechts, links, f);
        }
    }
    let mut a = zerlege_abschnitte(q, f);
    let nummer_vorn = q.split_whitespace().next().is_some_and(beginnt_mit_ziffer);
    if a.ort.is_none() && a.hausnummer.is_some() && nummer_vorn {
        let t: Vec<&str> = a.strasse.split(' ').collect();
        if let Some(n) = (1..=3.min(t.len().saturating_sub(1)))
            .rev()
            .find(|n| ort_bekannt(&normalisiere_kompakt(&t[t.len() - n..].join(" "))))
        {
            a.ort = Some(t[t.len() - n..].join(" "));
            a.strasse = t[..t.len() - n].join(" ");
        }
    }
    a
}

fn zerlege_abschnitte(q: &str, f: &PlzFormen) -> Anschrift {
    let Some((links, rechts)) = q.split_once(',') else {
        return zerlege(q.trim(), "", f);
    };
    let (links, rechts) = (links.trim(), rechts.trim());
    let l = woerter(links, f);
    let r = woerter(rechts, f);
    let l_plz = l.iter().any(|t| f.passt(t)) && !hat_hausnummer(&l, f);
    if l_plz || (!hat_hausnummer(&l, f) && !l.first().is_some_and(|t| beginnt_mit_ziffer(t)) && hat_hausnummer(&r, f)) {
        zerlege(rechts, links, f)
    } else {
        zerlege(links, rechts, f)
    }
}

/// Zerlegt eine Eingabe wie "Hauptstraße 12a, 24103 Kiel" oder "An den Gärten, 29999 Musterwalde" in Straße, Hausnummer, PLZ, Ort.
/// Auch ohne Komma ("An den Gärten 29999 Musterwalde") und mit vertauschtem Abschnitt ("29999 Musterwalde, An den Gärten 27",
/// "Musterwalde, An den Gärten 27"): steht vor dem Komma eine PLZ, oder fehlt dort eine Hausnummer, die hinter dem Komma steht,
/// ist der hintere Abschnitt die Straße. Deutsche Postleitzahlen.
pub fn parse_anschrift(q: &str) -> Anschrift {
    zerlege_abschnitte(q, &PlzFormen::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &str, h: Option<&str>, p: Option<&str>, o: Option<&str>) -> Anschrift {
        Anschrift {
            strasse: s.into(),
            hausnummer: h.map(Into::into),
            plz: p.map(Into::into),
            ort: o.map(Into::into),
        }
    }

    #[test]
    fn varianten() {
        assert_eq!(
            parse_anschrift("Hauptstraße 12a, 24103 Kiel"),
            a("Hauptstraße", Some("12a"), Some("24103"), Some("Kiel"))
        );
        assert_eq!(
            parse_anschrift("Hauptstraße 12 a Kiel"),
            a("Hauptstraße", Some("12a"), None, Some("Kiel"))
        );
        assert_eq!(parse_anschrift("Bahnhofstraße"), a("Bahnhofstraße", None, None, None));
        assert_eq!(
            parse_anschrift("Am Markt 3, Henstedt-Ulzburg"),
            a("Am Markt", Some("3"), None, Some("Henstedt-Ulzburg"))
        );
        assert_eq!(
            parse_anschrift("1. Mai Straße 4"),
            a("1. Mai Straße", Some("4"), None, None)
        );
        assert_eq!(parse_anschrift("  "), Anschrift::default());
    }

    #[test]
    fn strasse_mit_plz_und_ort_ohne_hausnummer() {
        assert_eq!(
            parse_anschrift("An den Gärten, 29999 Musterwalde"),
            a("An den Gärten", None, Some("29999"), Some("Musterwalde"))
        );
        assert_eq!(
            parse_anschrift("An den Gärten 29999 Musterwalde"),
            a("An den Gärten", None, Some("29999"), Some("Musterwalde"))
        );
    }

    #[test]
    fn plz_und_ort_vor_der_strasse() {
        assert_eq!(
            parse_anschrift("29999 Musterwalde, An den Gärten 27"),
            a("An den Gärten", Some("27"), Some("29999"), Some("Musterwalde"))
        );
        assert_eq!(
            parse_anschrift("Musterwalde, An den Gärten 27"),
            a("An den Gärten", Some("27"), None, Some("Musterwalde"))
        );
    }

    #[test]
    fn hausnummer_vor_plz_ohne_komma() {
        assert_eq!(
            parse_anschrift("An den Gärten 27 29999 Musterwalde"),
            a("An den Gärten", Some("27"), Some("29999"), Some("Musterwalde"))
        );
        assert_eq!(
            parse_anschrift("An den Gärten 27, 29999 Musterwalde"),
            a("An den Gärten", Some("27"), Some("29999"), Some("Musterwalde"))
        );
    }
}
