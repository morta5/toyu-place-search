use crate::{abstand_zu, lade, stadt_passt};
use geo_core::{aehnlichkeit, normalisiere_kompakt, normalisiere_strasse};
use geo_index::{phonetik_schluessel, trigramme, Index, StrasseRef};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct AutoAnfrage {
    pub query: String,
    pub city: Option<String>,
    /// ISO-Kennung: nur Straßen dieses Staats
    pub land: Option<String>,
    /// PLZ als Filter (nur wenn Ort- und PLZ-Filter greifen; sonst entfällt er wie der Ort)
    pub plz: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub limit: usize,
}

#[derive(Clone, Debug)]
pub struct StrassenTreffer {
    pub strasse: StrasseRef,
    pub score: f64,
    pub abstand_km: Option<f64>,
}

const MAX_NAMEN: usize = 2000;
const MAX_TRIGRAMM_LISTE: usize = 300_000;

/// Trennt eine Stadt am Textende ab ("Hauptstraße Berlin"), wenn sie im Index bekannt ist.
/// Rückgabe: (Rest, Stadt kompakt). Die längste passende Stadt gewinnt, der Rest darf nicht leer sein.
pub(crate) fn stadt_im_text(idx: &Index, norm: &str) -> Option<(String, String)> {
    let tokens: Vec<&str> = norm.split(' ').collect();
    for n in (1..=3.min(tokens.len().saturating_sub(1))).rev() {
        let (vorn, hinten) = tokens.split_at(tokens.len() - n);
        let kompakt: String = hinten.concat();
        if idx.ort_bekannt(&kompakt).is_some() {
            return Some((vorn.join(" "), kompakt));
        }
    }
    None
}

/// Ortsnamen als Filterkandidaten: ganz ("Neumünster-Gadeland"), dazu jeder Teil am Bindestrich ("neumuenster", "gadeland").
pub(crate) fn stadt_kandidaten(ort: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for k in std::iter::once(ort).chain(ort.split('-')).map(normalisiere_kompakt) {
        if !k.is_empty() && !v.contains(&k) {
            v.push(k);
        }
    }
    v
}

/// Stufe 1: Ort und PLZ filtern. Stufe 2: ohne diese Filter (Straße aus dem Text, Ort nur als Bonus-losen Fallback).
/// Stufe 3: der ganze Text als Straßenname ("Neuer Wall", "Unter den Linden"), falls die Trennung nichts ergibt.
///
/// Eine PLZ, zu der nichts passt, fällt zuerst allein weg: der genannte Ort gilt weiter.
pub fn autocomplete(idx: &Index, a: &AutoAnfrage) -> Vec<StrassenTreffer> {
    if a.plz.is_some() {
        let treffer = suche(idx, a, true, true);
        if !treffer.is_empty() {
            return treffer;
        }
        return autocomplete(idx, &AutoAnfrage { plz: None, ..a.clone() });
    }
    let erste = suche(idx, a, true, true);
    if erste.first().is_none_or(|t| t.score < 0.85) {
        if let Some(treffer) = mit_angefangenem_ort(idx, a) {
            return treffer;
        }
    }
    if !erste.is_empty() {
        return erste;
    }
    for (trennen, filtern) in [(true, false), (false, false)] {
        let treffer = suche(idx, a, trennen, filtern);
        if !treffer.is_empty() {
            return treffer;
        }
    }
    vec![]
}

/// „Kampstraße Neum“: Das letzte Wort ist der Anfang eines Ortsnamens. Gilt nur, wenn davor dann eine Straße gut passt.
fn mit_angefangenem_ort(idx: &Index, a: &AutoAnfrage) -> Option<Vec<StrassenTreffer>> {
    if a.city.is_some() {
        return None;
    }
    let norm = normalisiere_strasse(&a.query);
    let (rest, anfang) = norm.rsplit_once(' ')?;
    let anfang = normalisiere_kompakt(anfang);
    if anfang.len() < 3 {
        return None;
    }
    let orte = idx.ortsliste();
    let ab = orte.partition_point(|(k, _, _)| *k < anfang);
    let mut staedte: Vec<String> = orte[ab..]
        .iter()
        .take_while(|(k, _, _)| k.starts_with(&anfang))
        .map(|(k, _, _)| k.clone())
        .collect();
    staedte.dedup();
    if staedte.is_empty() {
        return None;
    }
    let treffer = suche_in(idx, a, rest.to_string(), staedte, true);
    treffer.first().is_some_and(|t| t.score >= 0.85).then_some(treffer)
}

fn suche(idx: &Index, a: &AutoAnfrage, stadt_trennen: bool, filtern: bool) -> Vec<StrassenTreffer> {
    let mut norm = normalisiere_strasse(&a.query);
    let mut stadt = a.city.as_deref().map(stadt_kandidaten).unwrap_or_default();
    if stadt.is_empty() && stadt_trennen {
        if let Some((rest, st)) = stadt_im_text(idx, &norm) {
            norm = normalisiere_strasse(&rest);
            stadt = vec![st];
        }
    }
    if !filtern {
        stadt.clear();
    }
    suche_in(idx, a, norm, stadt, filtern)
}

/// Sucht `norm` als Straßennamen; `stadt` sind die zugelassenen Orte (leer = alle).
fn suche_in(idx: &Index, a: &AutoAnfrage, norm: String, stadt: Vec<String>, filtern: bool) -> Vec<StrassenTreffer> {
    let limit = a.limit.clamp(1, 100);
    let plz = a.plz.as_deref().filter(|_| filtern);
    let qk = norm.replace(' ', "");
    if qk.is_empty() {
        return vec![];
    }

    let mut punkte: HashMap<u32, f64> = HashMap::new();
    let vermerke = |ids: Vec<u32>, f: &dyn Fn(&StrasseRef) -> f64, punkte: &mut HashMap<u32, f64>| {
        for s in lade(idx, ids) {
            if !stadt.is_empty() && !stadt.iter().any(|st| stadt_passt(&s, st)) {
                continue;
            }
            if plz.is_some_and(|p| s.plz.as_deref() != Some(p)) {
                continue;
            }
            if a.land
                .as_deref()
                .is_some_and(|l| !idx.staat(s.staat).is_some_and(|x| x.0.eq_ignore_ascii_case(l)))
            {
                continue;
            }
            let p = f(&s);
            let e = punkte.entry(s.id).or_insert(0.0);
            if p > *e {
                *e = p;
            }
        }
    };

    // Stufe A: Präfix
    let laenge = qk.chars().count() as f64;
    vermerke(
        idx.namen_praefix(&qk, MAX_NAMEN),
        &|s| {
            let n = normalisiere_strasse(&s.name).replace(' ', "");
            0.85 + 0.15 * (laenge / n.chars().count().max(1) as f64).min(1.0)
        },
        &mut punkte,
    );

    // Stufe B: Trigramm (mindestens die Hälfte der Trigramme der Eingabe)
    if punkte.len() < limit && laenge >= 3.0 {
        let tri = trigramme(&qk);
        let mut treffer: HashMap<u32, usize> = HashMap::new();
        for t in &tri {
            let liste = idx.trigramm(t);
            if liste.len() > MAX_TRIGRAMM_LISTE {
                continue;
            }
            for id in liste {
                *treffer.entry(id).or_default() += 1;
            }
        }
        let schwelle = tri.len().div_ceil(2).max(1);
        let kandidaten: Vec<u32> = treffer
            .iter()
            .filter(|(_, n)| **n >= schwelle)
            .map(|(id, _)| *id)
            .collect();
        vermerke(
            kandidaten,
            &|s| {
                let n = normalisiere_strasse(&s.name).replace(' ', "");
                let hits = *treffer.get(&s.id).unwrap_or(&0) as f64;
                let union = tri.len() as f64 + (n.chars().count().saturating_sub(2)) as f64 - hits;
                0.8 * hits / union.max(1.0)
            },
            &mut punkte,
        );
    }

    // Stufe C: Editierabstand im FST
    // auch bei genug Treffern, wenn keiner gut ist: sonst verdrängten viele halbwegs ähnliche Namen den mit nur einem Tippfehler
    if (punkte.len() < limit || punkte.values().all(|p| *p < 0.75)) && laenge >= 4.0 {
        let dist = if laenge >= 8.0 { 2 } else { 1 };
        vermerke(
            idx.namen_aehnlich(&qk, dist, MAX_NAMEN),
            &|s| 0.75 * aehnlichkeit(&qk, &normalisiere_strasse(&s.name).replace(' ', "")),
            &mut punkte,
        );
    }

    // Stufe D: Phonetik
    if punkte.len() < limit {
        for k in phonetik_schluessel(&norm).into_iter().filter(|k| !k.starts_with("s:")) {
            vermerke(idx.phonetik(&k), &|_| 0.6, &mut punkte);
        }
    }

    let mut treffer: Vec<StrassenTreffer> = punkte
        .into_iter()
        .map(|(id, score)| {
            let s = idx.strasse(id);
            let abstand = a.lat.zip(a.lon).map(|(la, lo)| abstand_zu(&s, la, lo));
            StrassenTreffer {
                strasse: s,
                score,
                abstand_km: abstand,
            }
        })
        .collect();
    let bewertung = |t: &StrassenTreffer| t.score / (1.0 + t.abstand_km.unwrap_or(0.0) / 25.0);
    treffer.sort_by(|x, y| {
        bewertung(y)
            .total_cmp(&bewertung(x))
            .then_with(|| x.strasse.name.cmp(&y.strasse.name))
            .then_with(|| x.strasse.id.cmp(&y.strasse.id))
    });
    // Gute Treffer (Präfix, fast gleich) verdrängen schwache unscharfe Nachzügler
    if treffer.first().is_some_and(|t| t.score >= 0.85) {
        treffer.retain(|t| t.score >= 0.5);
    }
    // Die Entfernung darf den am besten geschriebenen Namen nicht aus der Liste drängen: er bekommt sonst den letzten Platz
    let beste = treffer.iter().take(limit).map(|t| t.score).fold(0.0, f64::max);
    if let Some(i) = treffer
        .iter()
        .enumerate()
        .skip(limit)
        .filter(|(_, t)| t.score > beste)
        .max_by(|x, y| x.1.score.total_cmp(&y.1.score).then(y.0.cmp(&x.0)))
        .map(|(i, _)| i)
    {
        treffer.swap(limit - 1, i);
    }
    treffer.truncate(limit);
    treffer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdaten::index;

    fn auto(q: &str) -> AutoAnfrage {
        AutoAnfrage {
            query: q.into(),
            limit: 10,
            ..Default::default()
        }
    }

    #[test]
    fn praefix_gewinnt_vor_fuzzy() {
        let t = autocomplete(index(), &auto("bahnhofs"));
        assert_eq!(t[0].strasse.name, "Bahnhofstraße");
        assert!(t[0].score > 0.85);
    }

    #[test]
    fn stadt_aus_dem_text_und_unbekannter_zusatz_wird_unscharf_gesucht() {
        let t = autocomplete(index(), &auto("Hauptstraße Nachbarort"));
        assert_eq!(t.len(), 1);
        // unbekannte Stadt: bleibt Teil der Eingabe, die Straße wird nur unscharf gefunden (niedrigere Bewertung)
        let exakt = autocomplete(index(), &auto("Hauptstraße"))[0].score;
        let t = autocomplete(index(), &auto("Hauptstraße Nirgendwo"));
        assert!(t.iter().all(|x| x.score < exakt));
    }

    #[test]
    fn ortsname_am_textende_darf_die_strasse_nicht_verbergen() {
        // "Neuer Wall", "Unter den Linden": "Wall" und "Linden" sind auch Orte. Ergibt die Trennung nichts,
        // wird der ganze Text als Straßenname gesucht (Bahnhofstraße gibt es nur in der Teststadt).
        let t = autocomplete(index(), &auto("Bahnhofstraße Nachbarort"));
        assert!(!t.is_empty(), "die Ortstrennung ließ nichts übrig");
        assert_eq!(t[0].strasse.name, "Bahnhofstraße");
    }

    #[test]
    fn unpassende_plz_laesst_den_ort_gelten() {
        let mit_ort = autocomplete(
            index(),
            &AutoAnfrage {
                city: Some("Nachbarort".into()),
                ..auto("Hauptstr")
            },
        );
        let beides = autocomplete(
            index(),
            &AutoAnfrage {
                city: Some("Nachbarort".into()),
                plz: Some("00000".into()),
                ..auto("Hauptstr")
            },
        );
        let namen = |t: &[StrassenTreffer]| t.iter().map(|x| x.strasse.id).collect::<Vec<_>>();
        assert_eq!(namen(&beides), namen(&mit_ort));
    }

    #[test]
    fn typos_stufen() {
        for q in ["bahnhofstrase", "banhofstrasse", "bahnhofstrasse ", "BAHNHOFSTRAßE"] {
            assert_eq!(autocomplete(index(), &auto(q))[0].strasse.name, "Bahnhofstraße", "{q}");
        }
    }

    #[test]
    fn schwache_nachzuegler_werden_bei_gutem_treffer_abgeschnitten() {
        let t = autocomplete(index(), &auto("bahnhofs"));
        assert!(
            t.iter().all(|x| x.score >= 0.5),
            "{:?}",
            t.iter().map(|x| (&x.strasse.name, x.score)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn leere_und_sonderzeichen_eingaben() {
        assert!(autocomplete(index(), &auto("")).is_empty());
        assert!(autocomplete(index(), &auto("%%%")).is_empty());
        assert!(autocomplete(index(), &auto("'; DROP TABLE streets;--")).is_empty());
    }

    #[test]
    fn limit_wird_begrenzt() {
        let mut a = auto("s");
        a.limit = 1000;
        assert!(autocomplete(index(), &a).len() <= 100);
    }
}
