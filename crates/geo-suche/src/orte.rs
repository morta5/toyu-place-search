//! Orte und Postleitzahlen für einzelne Formularfelder.

use geo_core::normalisiere_kompakt;
use geo_index::Index;

/// (Ort, PLZ), deren PLZ (bei Ziffern) oder Ortsname so beginnt wie `query`; höchstens `limit`.
pub fn orte(idx: &Index, query: &str, limit: usize) -> Vec<(String, String)> {
    let text = query.trim();
    let ziffern = text.starts_with(|c: char| c.is_ascii_digit());
    let praefix = if ziffern {
        text.to_string()
    } else {
        normalisiere_kompakt(text)
    };
    if praefix.is_empty() {
        return vec![];
    }
    let liste = idx.ortsliste();
    let mut treffer: Vec<&(String, String, String)> = if ziffern {
        liste.iter().filter(|(_, _, plz)| plz.starts_with(&praefix)).collect()
    } else {
        let von = liste.partition_point(|(k, _, _)| k.as_str() < praefix.as_str());
        liste[von..]
            .iter()
            .take_while(|(k, _, _)| k.starts_with(&praefix))
            .collect()
    };
    if ziffern {
        treffer.sort_by_key(|(_, ort, plz)| (plz, ort));
    } else {
        // der kürzere Name zuerst: „Kiel“ vor „Kielkamp“
        treffer.sort_by_key(|(k, _, plz)| (k.len(), k, plz));
    }
    treffer
        .into_iter()
        .take(limit)
        .map(|(_, ort, plz)| (ort.clone(), plz.clone()))
        .collect()
}

/// Alle Straßennamen eines Ortes, jeder einmal, nach Schreibweise ohne Zeichen sortiert; `plz` grenzt auf einen Anfang ein.
pub fn strassennamen(idx: &Index, ort: &str, plz: Option<&str>) -> Vec<String> {
    let mut namen = std::collections::BTreeSet::new();
    for &id in idx.strassen_im_ort(&normalisiere_kompakt(ort.trim())) {
        let s = idx.strasse(id);
        if plz.is_none_or(|p| s.plz.as_deref().is_some_and(|x| x.starts_with(p))) && !s.name.is_empty() {
            namen.insert((normalisiere_kompakt(&s.name), s.name));
        }
    }
    namen.into_iter().map(|(_, n)| n).collect()
}
