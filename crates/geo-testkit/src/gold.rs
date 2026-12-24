//! Gold-Adressen aus ganz Deutschland (synthetisch angelegt, nur Straße, Nummer, PLZ, Ort und ungefähre Lage) für den
//! Schreibvarianten-Test der Suche. Dazu kommt die Teststadt-CSV, siehe `geo_bau::gold_bauen`.

/// (Straße, Hausnummer, PLZ, Ort, Land, Breite, Länge)
pub const GOLD: [(&str, &str, &str, &str, &str, f64, f64); 20] = [
    ("Unter den Linden", "10", "10117", "Berlin", "BE", 52.5170, 13.3888),
    ("Neuer Wall", "1", "20354", "Hamburg", "HH", 53.5507, 9.9955),
    ("Sendlinger Straße", "5", "80331", "München", "BY", 48.1369, 11.5715),
    ("Schildergasse", "12", "50667", "Köln", "NW", 50.9396, 6.9540),
    ("Zeil", "20", "60313", "Frankfurt am Main", "HE", 50.1134, 8.6796),
    ("Königstraße", "3", "70173", "Stuttgart", "BW", 48.7758, 9.1829),
    ("Königsallee", "7", "40212", "Düsseldorf", "NW", 51.2249, 6.7790),
    ("Grimmaische Straße", "9", "04109", "Leipzig", "SN", 51.3375, 12.3773),
    ("Prager Straße", "4", "01069", "Dresden", "SN", 51.0427, 13.7360),
    ("Georgstraße", "15", "30159", "Hannover", "NI", 52.3762, 9.7355),
    ("Obernstraße", "8", "28195", "Bremen", "HB", 53.0777, 8.8097),
    ("Holtenauer Straße", "2", "24103", "Kiel", "SH", 54.3260, 10.1400),
    ("Kieler Straße", "30", "24534", "Neumünster", "SH", 54.0735, 9.9800),
    (
        "Albert-Schweitzer-Straße",
        "5",
        "24534",
        "Neumünster",
        "SH",
        54.0712,
        9.9770,
    ),
    ("Königstraße", "11", "90402", "Nürnberg", "BY", 49.4505, 11.0770),
    ("Große Bleiche", "6", "55116", "Mainz", "RP", 49.9985, 8.2711),
    ("Anger", "14", "99084", "Erfurt", "TH", 50.9787, 11.0328),
    ("Kröpeliner Straße", "21", "18055", "Rostock", "MV", 54.0860, 12.1317),
    ("Bahnhofstraße", "40", "66111", "Saarbrücken", "SL", 49.2370, 6.9960),
    ("Brandenburger Straße", "17", "14467", "Potsdam", "BB", 52.3989, 13.0657),
];

/// Zweiter Ort in Niedersachsen (ohne OSM-Gemeinde): die Anschrift aus den Suchbeispielen "An den Gärten, 29999 Musterwalde".
pub const MUSTERWALDE: [(&str, &str, &str, &str, &str, f64, f64); 2] = [
    ("An den Gärten", "1", "29999", "Musterwalde", "NI", 52.5001, 9.5001),
    ("An den Gärten", "5", "29999", "Musterwalde", "NI", 52.5008, 9.5010),
];

/// Amtliche CSV zu `GOLD` und `MUSTERWALDE` im selben Format wie die Teststadt-CSV.
pub fn gold_csv() -> String {
    let mut s = String::from("quelle_id,strasse,hausnummer,plz,ort,gemeinde_schluessel,land,lat,lon,qualitaet\n");
    for (i, (strasse, hn, plz, ort, land, lat, lon)) in GOLD.iter().chain(MUSTERWALDE.iter()).enumerate() {
        s.push_str(&format!(
            "G{i},{strasse},{hn},{plz},{ort},0,{land},{lat:.7},{lon:.7},A\n"
        ));
    }
    s
}
