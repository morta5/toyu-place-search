//! Textnormalisierung (Umlaute, ß, Akzente, Sonderzeichen, "str." -> "strasse").

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

fn ist_lateinisch_oder_griechisch(c: char) -> bool {
    matches!(u32::from(c), 0x0041..=0x024F | 0x0370..=0x03FF | 0x1E00..=0x1FFF)
}

/// Wie `normalize_string` der Altlösung: klein, ä->ae, ö->oe, ü->ue, ß->ss, Sonderzeichen weg,
/// Leerraum und Bindestriche werden zu einem Leerzeichen. Akzente lateinischer und griechischer Buchstaben fallen weg
/// ("Église" -> "eglise", "Χάληδων" -> "χαληδων"); Zeichen anderer Schriften samt ihren Vokalzeichen bleiben.
pub fn normalisiere(s: &str) -> String {
    let mut roh = String::with_capacity(s.len());
    // steht der letzte Grundbuchstabe in einer Schrift, deren Akzente wegfallen?
    let mut faltbar = false;
    for c in s.nfkc().flat_map(char::to_lowercase) {
        let ersatz = match c {
            'ä' => "ae",
            'ö' => "oe",
            'ü' => "ue",
            'ß' => "ss",
            'æ' => "ae",
            'œ' => "oe",
            'ø' => "o",
            'ł' => "l",
            'đ' | 'ð' => "d",
            'þ' => "th",
            'ı' => "i",
            'ς' => "σ",
            _ => "",
        };
        if !ersatz.is_empty() {
            roh.push_str(ersatz);
            faltbar = true;
        } else if is_combining_mark(c) {
            if !faltbar {
                roh.push(c);
            }
        } else if c.is_alphanumeric() || c == '_' || c == '-' || c.is_whitespace() {
            faltbar = ist_lateinisch_oder_griechisch(c);
            if faltbar {
                roh.extend(std::iter::once(c).nfd().filter(|d| !is_combining_mark(*d)));
            } else {
                roh.push(c);
            }
        }
    }
    let mut aus = String::with_capacity(roh.len());
    let mut zuletzt_trenner = false;
    for c in roh.chars() {
        if c.is_whitespace() || c == '-' {
            zuletzt_trenner = true;
        } else {
            if zuletzt_trenner && !aus.is_empty() {
                aus.push(' ');
            }
            zuletzt_trenner = false;
            aus.push(c);
        }
    }
    aus
}

/// Normalisiert ohne Leerzeichen und Bindestriche (Schlüssel für Index und Vergleich).
pub fn normalisiere_kompakt(s: &str) -> String {
    normalisiere(s).replace(' ', "")
}

/// Straßenname für Vergleiche: wie `normalisiere`, zusätzlich "str" / "str." am Wortende -> "strasse".
pub fn normalisiere_strasse(s: &str) -> String {
    let mut n = normalisiere(s);
    if let Some(rest) = n.strip_suffix(" str") {
        n = format!("{rest} strasse");
    } else if n.ends_with("str") && n.len() > 3 && !n.ends_with("strasse") {
        let k = n.len() - 3;
        n.truncate(k);
        n.push_str("strasse");
    }
    n
}

/// Gängige Abkürzungen von Straßenarten außerhalb des Deutschen. Sie gelten nur als zweiter Versuch ("St" heißt auch "Sankt").
const ABKUERZUNGEN: [(&str, &str); 16] = [
    ("st", "street"),
    ("rd", "road"),
    ("ave", "avenue"),
    ("av", "avenue"),
    ("blvd", "boulevard"),
    ("bd", "boulevard"),
    ("dr", "drive"),
    ("ln", "lane"),
    ("ct", "court"),
    ("avda", "avenida"),
    ("ул", "улица"),
    ("пр", "проспект"),
    ("пер", "переулок"),
    ("бул", "булевар"),
    // zweite Lesart derselben Kürzel
    ("av", "avenida"),
    ("st", "saint"),
];

/// Lesarten der Eingabe mit ausgeschriebenen Straßenarten; leer, wenn keine Abkürzung darin steht.
pub fn ausgeschrieben(s: &str) -> Vec<String> {
    let lesart = |letzte: bool| {
        let mut ersetzt = false;
        let woerter: Vec<&str> = s
            .split_whitespace()
            .map(|w| {
                let kurz = w.trim_end_matches('.').to_lowercase();
                let mut passend = ABKUERZUNGEN.iter().filter(|a| a.0 == kurz);
                let treffer = if letzte { passend.next_back() } else { passend.next() };
                match treffer {
                    Some(a) => {
                        ersetzt = true;
                        a.1
                    }
                    None => w,
                }
            })
            .collect();
        ersetzt.then(|| woerter.join(" "))
    };
    let mut aus: Vec<String> = [lesart(false), lesart(true)].into_iter().flatten().collect();
    aus.dedup();
    aus
}

/// Namen aus zwei Schriften ("中文 Português", "شارع - Avenue") in ihre Teile; leer, wenn alles in einer Schrift steht.
pub fn schrift_teile(name: &str) -> Vec<String> {
    let lateinisch = |w: &str| w.chars().find(|c| c.is_alphabetic()).map(|c| (c as u32) < 0x250);
    let woerter: Vec<&str> = name
        .split_whitespace()
        .map(|w| w.trim_matches(|c| matches!(c, '(' | ')' | '/' | '-' | ',' | ';')))
        .filter(|w| !w.is_empty())
        .collect();
    let teil = |l: bool| {
        woerter
            .iter()
            .filter(|w| lateinisch(w) == Some(l))
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (a, b) = (teil(true), teil(false));
    // ein einzelner Buchstabe ("Straße B", "A 7 路") ist kein eigener Name
    if a.chars().count() < 3 || b.chars().count() < 2 {
        return vec![];
    }
    vec![b, a]
}

const STRASSEN_ENDUNGEN: [&str; 12] = [
    "strasse", "weg", "allee", "platz", "ring", "damm", "gasse", "pfad", "ufer", "chaussee", "steig", "stieg",
];

/// Namensstamm ohne Straßenart-Endung (kompakt): "buschlederstrasse" -> "buschleder". Ohne Endung bleibt der Name.
pub fn stamm(name: &str) -> String {
    let k = normalisiere_strasse(name).replace(' ', "");
    for e in STRASSEN_ENDUNGEN {
        if let Some(s) = k.strip_suffix(e) {
            if s.chars().count() >= 3 {
                return s.to_string();
            }
        }
    }
    k
}

/// Editierabstand (Levenshtein) zweier Zeichenfolgen.
pub fn editierabstand(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut vor: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut aktuell = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let kosten = usize::from(a[i - 1] != b[j - 1]);
            aktuell[j] = (vor[j] + 1).min(aktuell[j - 1] + 1).min(vor[j - 1] + kosten);
        }
        vor = aktuell;
    }
    vor[b.len()]
}

/// Ähnlichkeit 0..1 aus dem Editierabstand.
pub fn aehnlichkeit(a: &str, b: &str) -> f64 {
    let n = a.chars().count().max(b.chars().count());
    if n == 0 {
        1.0
    } else {
        1.0 - editierabstand(a, b) as f64 / n as f64
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn stamm_und_abstand() {
        assert_eq!(super::stamm("Buschlederstraße"), "buschleder");
        assert_eq!(super::stamm("Am Markt"), "ammarkt");
        assert_eq!(super::stamm("Weg"), "weg");
        assert_eq!(super::editierabstand("kitten", "sitting"), 3);
        assert!((super::aehnlichkeit("18527", "18227") - 0.8).abs() < 1e-9);
    }

    use super::*;

    #[test]
    fn umlaute_und_sonderzeichen() {
        assert_eq!(normalisiere("Große Straße"), "grosse strasse");
        assert_eq!(normalisiere("Müllerstr."), "muellerstr");
        assert_eq!(normalisiere("  Henstedt-Ulzburg "), "henstedt ulzburg");
        assert_eq!(normalisiere("Am  Markt (Nord)"), "am markt nord");
        assert_eq!(normalisiere(""), "");
    }

    #[test]
    fn kompakt_ohne_leerzeichen() {
        assert_eq!(normalisiere_kompakt("Henstedt-Ulzburg"), "henstedtulzburg");
    }

    #[test]
    fn strasse_abkuerzung() {
        assert_eq!(normalisiere_strasse("Hauptstr."), "hauptstrasse");
        assert_eq!(normalisiere_strasse("Haupt Str"), "haupt strasse");
        assert_eq!(normalisiere_strasse("Hauptstraße"), "hauptstrasse");
        assert_eq!(normalisiere_strasse("Str"), "str");
    }
}
