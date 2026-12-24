//! Gold-Test: 20 Adressen aus ganz Deutschland in den üblichen Schreibvarianten gegen den Gold-Index (Teststadt plus `GOLD`).
//! Jede Variante muss als erster Treffer die Straße und den Ort liefern (ohne Standort).

use geo_suche::{suche, Gegenstand, SuchAnfrage};

fn erster_treffer(idx: &geo_index::Index, q: &str) -> Option<(String, String)> {
    let f = suche(
        idx,
        &SuchAnfrage {
            query: q.into(),
            limit: 10,
            ..Default::default()
        },
    );
    f.first().and_then(|f| match &f.gegenstand {
        Gegenstand::Strasse(s) => Some((s.strasse.name.clone(), s.strasse.ort.clone())),
        Gegenstand::Adresse(v) => Some((v.street_name.clone()?, v.city.clone()?)),
        Gegenstand::Ziel(_) => None,
    })
}

#[test]
fn gold_schreibvarianten_finden_strasse_und_ort() {
    let dir = tempfile::tempdir().unwrap();
    geo_bau::gold_bauen(dir.path()).unwrap();
    let idx = geo_index::Index::open(&dir.path().join("index")).unwrap();
    // (Eingabe, erwartete Straße, erwarteter Ort)
    let faelle = [
        ("Unter den Linden 10, 10117 Berlin", "Unter den Linden", "Berlin"),
        ("unter den linden, berlin", "Unter den Linden", "Berlin"),
        ("Neuer Wall 1, 20354 Hamburg", "Neuer Wall", "Hamburg"),
        ("neuer wall hamburg", "Neuer Wall", "Hamburg"),
        ("Sendlinger Str. 5, 80331 München", "Sendlinger Straße", "München"),
        ("Sendlinger Strasse 5 80331 Muenchen", "Sendlinger Straße", "München"),
        ("Schildergasse 12, 50667 Köln", "Schildergasse", "Köln"),
        ("Schildergasse, Koeln", "Schildergasse", "Köln"),
        ("60313 Frankfurt am Main, Zeil 20", "Zeil", "Frankfurt am Main"),
        ("Zeil 20, 60313 Frankfurt", "Zeil", "Frankfurt am Main"),
        ("Königstr. 3, 70173 Stuttgart", "Königstraße", "Stuttgart"),
        ("Koenigsallee 7, 40212 Duesseldorf", "Königsallee", "Düsseldorf"),
        ("Grimmaische Straße 9 04109 Leipzig", "Grimmaische Straße", "Leipzig"),
        ("Prager Strasse, 01069 Dresden", "Prager Straße", "Dresden"),
        ("Georgstr. 15, Hannover", "Georgstraße", "Hannover"),
        ("Obernstraße 8, 28195 Bremen", "Obernstraße", "Bremen"),
        ("Holtenauer Straße 2, 24103 Kiel", "Holtenauer Straße", "Kiel"),
        (
            "Albert-Schweitzer-Straße 5, Neumünster",
            "Albert-Schweitzer-Straße",
            "Neumünster",
        ),
        (
            "Albert Schweitzer Str 5 24534 Neumuenster",
            "Albert-Schweitzer-Straße",
            "Neumünster",
        ),
        (
            "Brandenburger Str. 17, 14467 Potsdam",
            "Brandenburger Straße",
            "Potsdam",
        ),
    ];
    let mut fehler = Vec::new();
    for (q, strasse, ort) in faelle {
        let (s, o) = erster_treffer(&idx, q).unwrap_or_default();
        let ok = s.replace('-', " ") == strasse.replace('-', " ")
            && o.to_lowercase().replace('ß', "ss") == ort.to_lowercase().replace('ß', "ss");
        if !ok {
            fehler.push(format!("{q:?} -> {s:?} / {o:?}, erwartet {strasse:?} / {ort:?}"));
        }
    }
    assert!(
        fehler.is_empty(),
        "{} von {} Varianten falsch:\n{}",
        fehler.len(),
        faelle.len(),
        fehler.join("\n")
    );
}
