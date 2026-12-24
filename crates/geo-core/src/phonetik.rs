//! Phonetik: Kölner Phonetik und die eigene deutsche Kurzkodierung der Altlösung.

/// Kölner Phonetik; Ziffernfolge, ohne Leerzeichen. Nur Buchstaben zählen.
pub fn koelner(s: &str) -> String {
    let mut z: Vec<char> = Vec::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => z.push('a'),
            'ö' => z.push('o'),
            'ü' => z.push('u'),
            'ß' => z.extend(['s', 's']),
            c if c.is_ascii_alphabetic() => z.push(c),
            _ => {}
        }
    }
    let mut code = String::new();
    for (i, &c) in z.iter().enumerate() {
        let vor = if i > 0 { Some(z[i - 1]) } else { None };
        let nach = z.get(i + 1).copied();
        let ziffer = match c {
            'a' | 'e' | 'i' | 'j' | 'o' | 'u' | 'y' => '0',
            'h' => continue,
            'b' => '1',
            'p' => {
                if nach == Some('h') {
                    '3'
                } else {
                    '1'
                }
            }
            'd' | 't' => {
                if matches!(nach, Some('c' | 's' | 'z')) {
                    '8'
                } else {
                    '2'
                }
            }
            'f' | 'v' | 'w' => '3',
            'g' | 'k' | 'q' => '4',
            'c' => {
                let anlaut_ok = matches!(nach, Some('a' | 'h' | 'k' | 'l' | 'o' | 'q' | 'r' | 'u' | 'x'));
                let sonst_ok = matches!(nach, Some('a' | 'h' | 'k' | 'o' | 'q' | 'u' | 'x'));
                if i == 0 {
                    if anlaut_ok {
                        '4'
                    } else {
                        '8'
                    }
                } else if matches!(vor, Some('s' | 'z')) {
                    '8'
                } else if sonst_ok {
                    '4'
                } else {
                    '8'
                }
            }
            'x' => {
                if matches!(vor, Some('c' | 'k' | 'q')) {
                    '8'
                } else {
                    code.push('4');
                    '8'
                }
            }
            'l' => '5',
            'm' | 'n' => '6',
            'r' => '7',
            's' | 'z' => '8',
            _ => continue,
        };
        code.push(ziffer);
    }
    let mut aus = String::new();
    let mut letzte = None;
    for c in code.chars() {
        if Some(c) != letzte {
            aus.push(c);
        }
        letzte = Some(c);
    }
    let mut ergebnis: String = aus.chars().take(1).collect();
    ergebnis.extend(aus.chars().skip(1).filter(|&c| c != '0'));
    ergebnis
}

/// Eigene deutsche Kodierung (wie `GermanPhonetic.encode`): Ersetzungen, Vokale außer dem ersten weg, Doppelte weg.
pub fn deutsch(wort: &str) -> String {
    const ERSETZUNGEN: &[(&str, &str)] = &[
        ("ä", "ae"),
        ("ö", "oe"),
        ("ü", "ue"),
        ("ß", "ss"),
        ("bb", "b"),
        ("cc", "c"),
        ("dd", "d"),
        ("ff", "f"),
        ("gg", "g"),
        ("hh", "h"),
        ("kk", "k"),
        ("ll", "l"),
        ("mm", "m"),
        ("nn", "n"),
        ("pp", "p"),
        ("rr", "r"),
        ("ss", "s"),
        ("tt", "t"),
        ("zz", "z"),
        ("ph", "f"),
        ("th", "t"),
        ("ch", "x"),
        ("sch", "x"),
        ("ck", "k"),
        ("qu", "kw"),
        ("chs", "ks"),
        ("dt", "t"),
        ("ts", "z"),
        ("tz", "z"),
        ("pf", "f"),
        ("ah", "a"),
        ("eh", "e"),
        ("ih", "i"),
        ("oh", "o"),
        ("uh", "u"),
        ("ei", "ai"),
        ("ey", "ai"),
        ("ay", "ai"),
        ("eu", "oi"),
        ("äu", "oi"),
        ("ie", "i"),
        ("v", "f"),
        ("c", "k"),
    ];
    let mut w: String = wort
        .trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| matches!(c, 'a'..='z' | 'ä' | 'ö' | 'ü' | 'ß' | ' ' | '-'))
        .collect();
    for (alt, neu) in ERSETZUNGEN {
        w = w.replace(alt, neu);
    }
    let mut zeichen = w.chars();
    let Some(erstes) = zeichen.next() else {
        return String::new();
    };
    let rest: String = zeichen.filter(|c| !matches!(c, 'a' | 'e' | 'i' | 'o' | 'u')).collect();
    let mut aus = String::new();
    let mut letztes = None;
    for c in std::iter::once(erstes).chain(rest.chars()) {
        if Some(c) != letztes {
            aus.push(c);
        }
        letztes = Some(c);
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn koelner_bekannte_beispiele() {
        assert_eq!(koelner("Müller-Lüdenscheidt"), "65752682");
        assert_eq!(koelner("Wikipedia"), "3412");
        assert_eq!(koelner("Breschnew"), "17863");
    }

    #[test]
    fn koelner_schreibvarianten_gleich() {
        assert_eq!(koelner("Meier"), koelner("Maier"));
        assert_eq!(koelner("Bahnhofstraße"), koelner("Banhofstrasse"));
    }

    #[test]
    fn deutsch_varianten() {
        assert_eq!(deutsch("Schmidt"), deutsch("Schmitt"));
        assert_eq!(deutsch(""), "");
        assert_eq!(deutsch("Philipp"), deutsch("Filip"));
    }
}
