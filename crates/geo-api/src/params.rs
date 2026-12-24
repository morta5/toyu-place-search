//! Eingabeprüfung der Abfrageparameter: Fehler werden als HTTP 422 mit `{"detail":[...]}` gemeldet (wie FastAPI der Altlösung).

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct Params {
    map: HashMap<String, String>,
    liste: Vec<(String, String)>,
    fehler: Vec<Value>,
}

pub struct Ungueltig(pub Vec<Value>);

impl IntoResponse for Ungueltig {
    fn into_response(self) -> Response {
        (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({"detail": self.0}))).into_response()
    }
}

/// Zerlegt die Abfragezeichenfolge (`a=b&c=d`, Prozent-Kodierung, `+` als Leerzeichen). Bei doppelten Namen gilt der letzte.
pub fn parse_abfrage(roh: Option<&str>) -> HashMap<String, String> {
    parse_abfrage_liste(roh).into_iter().collect()
}

/// Wie `parse_abfrage`, behält aber alle Paare in der Reihenfolge (mehrfach vorkommende Namen wie `point`).
pub fn parse_abfrage_liste(roh: Option<&str>) -> Vec<(String, String)> {
    roh.unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|paar| {
            let (k, v) = paar.split_once('=').unwrap_or((paar, ""));
            (dekodiere(k), dekodiere(v))
        })
        .collect()
}

fn dekodiere(s: &str) -> String {
    let b = s.as_bytes();
    let mut aus = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => aus.push(b' '),
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3])
                    .ok()
                    .and_then(|x| u8::from_str_radix(x, 16).ok());
                if let Some(h) = h {
                    aus.push(h);
                    i += 2;
                } else {
                    aus.push(b'%');
                }
            }
            c => aus.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&aus).into_owned()
}

impl Params {
    pub fn aus(roh: Option<&str>) -> Params {
        Params {
            map: parse_abfrage(roh),
            liste: parse_abfrage_liste(roh),
            fehler: vec![],
        }
    }

    pub fn fehler(&mut self, name: &str, msg: &str, typ: &str) {
        self.fehler
            .push(json!({"loc": ["query", name], "msg": msg, "type": typ}));
    }

    pub fn text(&mut self, name: &str, min: usize, max: usize) -> String {
        match self.map.get(name) {
            None => {
                self.fehler(name, "Field required", "missing");
                String::new()
            }
            Some(v) => self.pruefe_text(name, v.clone(), min, max),
        }
    }

    fn pruefe_text(&mut self, name: &str, v: String, min: usize, max: usize) -> String {
        let n = v.chars().count();
        if n < min {
            self.fehler(
                name,
                &format!("String should have at least {min} characters"),
                "string_too_short",
            );
        } else if n > max {
            self.fehler(
                name,
                &format!("String should have at most {max} characters"),
                "string_too_long",
            );
        } else if v.chars().any(char::is_control) {
            self.fehler(name, "Steuerzeichen sind nicht erlaubt", "value_error");
        }
        v
    }

    pub fn text_opt(&mut self, name: &str, max: usize) -> Option<String> {
        let v = self.map.get(name)?.clone();
        if v.trim().is_empty() {
            return None;
        }
        Some(self.pruefe_text(name, v, 1, max))
    }

    pub fn zahl_opt(&mut self, name: &str, min: f64, max: f64) -> Option<f64> {
        let v = self.map.get(name)?.clone();
        match v.trim().parse::<f64>() {
            Ok(z) if z.is_finite() && z >= min && z <= max => Some(z),
            Ok(_) => {
                self.fehler(name, &format!("Input should be between {min} and {max}"), "value_error");
                None
            }
            Err(_) => {
                self.fehler(name, "Input should be a valid number", "float_parsing");
                None
            }
        }
    }

    pub fn zahl(&mut self, name: &str, min: f64, max: f64) -> f64 {
        if !self.map.contains_key(name) {
            self.fehler(name, "Field required", "missing");
            return 0.0;
        }
        self.zahl_opt(name, min, max).unwrap_or(0.0)
    }

    pub fn ganzzahl(&mut self, name: &str, min: i64, max: i64, standard: i64) -> i64 {
        let Some(v) = self.map.get(name).cloned() else {
            return standard;
        };
        match v.trim().parse::<i64>() {
            Ok(z) if (min..=max).contains(&z) => z,
            Ok(_) => {
                self.fehler(name, &format!("Input should be between {min} and {max}"), "value_error");
                standard
            }
            Err(_) => {
                self.fehler(name, "Input should be a valid integer", "int_parsing");
                standard
            }
        }
    }

    /// Alle Werte eines mehrfach vorkommenden Namens.
    pub fn alle(&self, name: &str) -> Vec<String> {
        self.liste
            .iter()
            .filter(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .collect()
    }

    /// Wahrheitswert (`true`, `false`, `1`, `0`); fehlt der Name, gilt `standard`.
    pub fn wahrheit(&mut self, name: &str, standard: bool) -> bool {
        match self.map.get(name).map(|v| v.trim().to_lowercase()).as_deref() {
            None => standard,
            Some("true" | "1") => true,
            Some("false" | "0") => false,
            Some(_) => {
                self.fehler(name, "Input should be a valid boolean", "bool_parsing");
                standard
            }
        }
    }

    pub fn hat(&self, name: &str) -> bool {
        self.map.contains_key(name)
    }

    /// Genau eine der beiden Schreibweisen (`latitude` oder `lat`) nutzen; die lange hat Vorrang.
    pub fn zahl_alias(&mut self, lang: &str, kurz: &str, min: f64, max: f64) -> f64 {
        let name = if self.hat(lang) { lang } else { kurz };
        if !self.hat(name) {
            self.fehler(lang, "Field required", "missing");
            return 0.0;
        }
        self.zahl(name, min, max)
    }

    pub fn fertig(self) -> Result<(), Ungueltig> {
        if self.fehler.is_empty() {
            Ok(())
        } else {
            Err(Ungueltig(self.fehler))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abfrage_dekodieren() {
        let m = parse_abfrage(Some("q=Hauptstra%C3%9Fe+1&x=a%2&leer=&y=%"));
        assert_eq!(m["q"], "Hauptstraße 1");
        assert_eq!(m["x"], "a%2");
        assert_eq!(m["leer"], "");
        assert_eq!(m["y"], "%");
        assert!(parse_abfrage(None).is_empty());
    }

    #[test]
    fn fehler_werden_gesammelt() {
        let mut p = Params::aus(Some("a=x&n=abc&z=300"));
        p.text("fehlt", 1, 5);
        p.text("a", 2, 5);
        p.zahl_opt("n", 0.0, 1.0);
        p.zahl_opt("z", 0.0, 100.0);
        let Err(Ungueltig(f)) = p.fertig() else { panic!() };
        assert_eq!(f.len(), 4);
    }

    #[test]
    fn nan_und_unendlich_sind_ungueltig() {
        let mut p = Params::aus(Some("a=NaN&b=inf"));
        assert!(p.zahl_opt("a", -90.0, 90.0).is_none());
        assert!(p.zahl_opt("b", -90.0, 90.0).is_none());
        assert!(p.fertig().is_err());
    }

    #[test]
    fn steuerzeichen_werden_abgelehnt() {
        let mut p = Params::aus(Some("a=x%00y"));
        p.text("a", 1, 10);
        assert!(p.fertig().is_err());
    }
}
