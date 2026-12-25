//! Postleitzahlen sehen je Land anders aus. Statt Länderlisten zu pflegen, merkt sich der Index die Formen der in seinen Daten
//! vorkommenden Postleitzahlen ("99999" Deutschland, "9999" Österreich, "9999 AA" Niederlande, "999 99" Griechenland):
//! Ziffern werden zu `9`, Buchstaben zu `A`, Leerzeichen und Bindestriche bleiben.

use std::collections::BTreeMap;

/// Form einer Zeichenfolge, falls sie eine Postleitzahl sein könnte (3 bis 10 Zeichen, mindestens eine Ziffer).
pub fn plz_form(s: &str) -> Option<String> {
    let s = s.trim();
    let n = s.chars().count();
    if !(3..=10).contains(&n) || !s.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    s.chars()
        .map(|c| match c {
            '0'..='9' => Some('9'),
            ' ' | '-' => Some(c),
            c if c.is_ascii_alphabetic() => Some('A'),
            _ => None,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlzFormen(Vec<String>);

impl Default for PlzFormen {
    /// Deutsche Postleitzahlen (auch für Indizes ohne Angabe).
    fn default() -> Self {
        PlzFormen(vec!["99999".into()])
    }
}

impl PlzFormen {
    /// Aus gespeicherten Formen; ohne Angabe gilt die deutsche.
    pub fn aus(formen: &[String]) -> Self {
        if formen.is_empty() {
            Self::default()
        } else {
            PlzFormen(formen.to_vec())
        }
    }

    pub fn passt(&self, s: &str) -> bool {
        plz_form(s).is_some_and(|f| self.0.contains(&f))
    }

    /// Alle Formen, die mindestens 1 % der Postleitzahlen ausmachen (Tippfehler in den Daten zählen so nicht).
    pub fn aus_daten<'a>(plz: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut n = PlzZaehler::default();
        plz.for_each(|p| n.zaehle(p));
        n.formen()
    }
}

/// Zählt die Formen nebenbei, während die Postleitzahlen ohnehin durchlaufen werden.
#[derive(Default)]
pub struct PlzZaehler(BTreeMap<String, u64>);

impl PlzZaehler {
    pub fn zaehle(&mut self, plz: &str) {
        if let Some(f) = plz_form(plz) {
            *self.0.entry(f).or_default() += 1;
        }
    }

    /// Siehe `PlzFormen::aus_daten`.
    pub fn formen(self) -> Vec<String> {
        let gesamt: u64 = self.0.values().sum();
        self.0
            .into_iter()
            .filter(|(_, k)| *k * 100 >= gesamt)
            .map(|(f, _)| f)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formen_aus_daten_ohne_ausreisser() {
        let mut v = vec!["24103"; 300];
        v.push("2410");
        assert_eq!(PlzFormen::aus_daten(v.into_iter()), vec!["99999".to_string()]);
        assert!(PlzFormen::aus(&["9999 AA".into()]).passt("1234 ab"));
        assert!(PlzFormen::default().passt("24103"));
        assert!(!PlzFormen::default().passt("12a"));
    }
}
