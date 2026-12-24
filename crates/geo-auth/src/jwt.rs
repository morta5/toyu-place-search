//! JWT (HS256) für die Fahrer-Telemetrie. Es gibt **keinen Rückfallschlüssel**: ohne konfigurierten Schlüssel wird nichts
//! akzeptiert. Nur `alg: HS256` gilt (`none` und alles andere wird abgelehnt), `exp` und `nbf` werden geprüft, `sub` ist Pflicht.

use serde_json::Value;
use sha2::{Digest, Sha256};

const BLOCK: usize = 64;
const MAX_LAENGE: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub enum JwtFehler {
    Aufbau,
    Algorithmus,
    Signatur,
    Abgelaufen,
    NochNichtGueltig,
    OhneSubjekt,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Anspruch {
    /// Fahrerkennung
    pub subjekt: String,
    /// Mandant, wenn der Aussteller ihn mit signiert hat (Anspruch `tenant`), sonst leer
    pub mandant: String,
}

pub fn hmac_sha256(schluessel: &[u8], daten: &[u8]) -> [u8; 32] {
    let mut k = [0u8; BLOCK];
    if schluessel.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(schluessel));
    } else {
        k[..schluessel.len()].copy_from_slice(schluessel);
    }
    let (mut innen, mut aussen) = ([0x36u8; BLOCK], [0x5cu8; BLOCK]);
    for i in 0..BLOCK {
        innen[i] ^= k[i];
        aussen[i] ^= k[i];
    }
    let mut h = Sha256::new();
    h.update(innen);
    h.update(daten);
    let ih = h.finalize();
    let mut h = Sha256::new();
    h.update(aussen);
    h.update(ih);
    h.finalize().into()
}

pub fn base64url_dekodieren(s: &str) -> Option<Vec<u8>> {
    let wert = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        } as u32)
    };
    let b = s.trim_end_matches('=').as_bytes();
    let mut aus = Vec::with_capacity(b.len() * 3 / 4);
    for gruppe in b.chunks(4) {
        if gruppe.len() == 1 {
            return None;
        }
        let mut v = 0u32;
        for (i, c) in gruppe.iter().enumerate() {
            v |= wert(*c)? << (18 - 6 * i);
        }
        aus.push((v >> 16) as u8);
        if gruppe.len() > 2 {
            aus.push((v >> 8) as u8);
        }
        if gruppe.len() > 3 {
            aus.push(v as u8);
        }
    }
    Some(aus)
}

pub fn base64url_kodieren(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut aus = String::new();
    for g in b.chunks(3) {
        let v =
            (u32::from(g[0]) << 16) | (u32::from(*g.get(1).unwrap_or(&0)) << 8) | u32::from(*g.get(2).unwrap_or(&0));
        for i in 0..=g.len() {
            aus.push(T[(v >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    aus
}

fn gleich(a: &[u8], b: &[u8]) -> bool {
    let mut d = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().min(b.len()) {
        d |= a[i] ^ b[i];
    }
    d == 0
}

/// Prüft Token und liefert den Anspruch. `schluessel` muss mindestens 16 Byte lang sein (Aufrufer prüft beim Start).
pub fn pruefe_jwt(token: &str, schluessel: &[u8], jetzt_unix: u64) -> Result<Anspruch, JwtFehler> {
    if token.len() > MAX_LAENGE || schluessel.is_empty() {
        return Err(JwtFehler::Aufbau);
    }
    let teile: Vec<&str> = token.split('.').collect();
    let [kopf, nutzlast, signatur] = teile[..] else {
        return Err(JwtFehler::Aufbau);
    };
    let kopf_json: Value = base64url_dekodieren(kopf)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or(JwtFehler::Aufbau)?;
    if kopf_json["alg"] != "HS256" {
        return Err(JwtFehler::Algorithmus);
    }
    let soll = hmac_sha256(schluessel, format!("{kopf}.{nutzlast}").as_bytes());
    let ist = base64url_dekodieren(signatur).ok_or(JwtFehler::Aufbau)?;
    if !gleich(&soll, &ist) {
        return Err(JwtFehler::Signatur);
    }
    let n: Value = base64url_dekodieren(nutzlast)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or(JwtFehler::Aufbau)?;
    if n["exp"].as_u64().is_some_and(|e| e <= jetzt_unix) {
        return Err(JwtFehler::Abgelaufen);
    }
    if n["nbf"].as_u64().is_some_and(|t| t > jetzt_unix + 60) {
        return Err(JwtFehler::NochNichtGueltig);
    }
    let sub = n["sub"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .ok_or(JwtFehler::OhneSubjekt)?;
    Ok(Anspruch {
        subjekt: sub.to_string(),
        mandant: n["tenant"].as_str().unwrap_or("").chars().take(64).collect(),
    })
}

/// Stellt ein Token aus (nur für Tests und Werkzeuge; der Aussteller im Betrieb ist das Backend).
pub fn stelle_jwt_aus(nutzlast: &Value, schluessel: &[u8]) -> String {
    let kopf = base64url_kodieren(br#"{"alg":"HS256","typ":"JWT"}"#);
    let n = base64url_kodieren(nutzlast.to_string().as_bytes());
    let sig = base64url_kodieren(&hmac_sha256(schluessel, format!("{kopf}.{n}").as_bytes()));
    format!("{kopf}.{n}.{sig}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const K: &[u8] = b"geheimer-testschluessel-0123456789";

    #[test]
    fn hmac_rfc4231_fall_2() {
        let h = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn bekanntes_token_von_jwt_io() {
        let t = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiaWF0IjoxNTE2MjM5MDIyfQ.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
        let a = pruefe_jwt(t, b"your-256-bit-secret", 1_700_000_000).unwrap();
        assert_eq!(a.subjekt, "1234567890");
        assert_eq!(pruefe_jwt(t, b"anderer-schluessel", 0), Err(JwtFehler::Signatur));
    }

    #[test]
    fn base64url_rundreise() {
        for n in 0..10 {
            let b: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
            assert_eq!(base64url_dekodieren(&base64url_kodieren(&b)).unwrap(), b);
        }
        assert!(base64url_dekodieren("a$b").is_none());
    }

    #[test]
    fn eigene_tokens_und_mandant() {
        let t = stelle_jwt_aus(&json!({"sub": "fahrer-7", "tenant": "mandant-a", "exp": 2000}), K);
        let a = pruefe_jwt(&t, K, 1000).unwrap();
        assert_eq!((a.subjekt.as_str(), a.mandant.as_str()), ("fahrer-7", "mandant-a"));
        assert_eq!(pruefe_jwt(&t, K, 2000), Err(JwtFehler::Abgelaufen));
    }

    #[test]
    fn ablehnungen() {
        let ok = stelle_jwt_aus(&json!({"sub": "x"}), K);
        assert!(pruefe_jwt(&ok, K, 0).is_ok());
        // alg none, andere Algorithmen, fehlende Teile, Müll, ohne Subjekt, nbf in der Zukunft, Signatur verändert
        let none = format!(
            "{}.{}.",
            base64url_kodieren(br#"{"alg":"none"}"#),
            base64url_kodieren(br#"{"sub":"x"}"#)
        );
        assert_eq!(pruefe_jwt(&none, K, 0), Err(JwtFehler::Algorithmus));
        let hs512 = format!(
            "{}.{}.abc",
            base64url_kodieren(br#"{"alg":"HS512"}"#),
            base64url_kodieren(br#"{"sub":"x"}"#)
        );
        assert_eq!(pruefe_jwt(&hs512, K, 0), Err(JwtFehler::Algorithmus));
        for m in ["", "a.b", "a.b.c.d", "....", "ä.ö.ü"] {
            assert!(pruefe_jwt(m, K, 0).is_err(), "{m}");
        }
        assert_eq!(
            pruefe_jwt(&stelle_jwt_aus(&json!({"name": "x"}), K), K, 0),
            Err(JwtFehler::OhneSubjekt)
        );
        assert_eq!(
            pruefe_jwt(&stelle_jwt_aus(&json!({"sub": "x", "nbf": 10_000}), K), K, 0),
            Err(JwtFehler::NochNichtGueltig)
        );
        let mut k = ok.clone();
        k.push('A');
        assert!(pruefe_jwt(&k, K, 0).is_err());
        assert!(pruefe_jwt(&ok, b"", 0).is_err(), "leerer Schlüssel nimmt nichts an");
        assert!(pruefe_jwt(&"x".repeat(5000), K, 0).is_err());
    }
}
