//! Die 16 Bundesländer, Kürzel und Namen (für Mengenvergleiche je Land und Quellenzuordnung).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Land {
    BW,
    BY,
    BE,
    BB,
    HB,
    HH,
    HE,
    MV,
    NI,
    NW,
    RP,
    SL,
    SN,
    ST,
    SH,
    TH,
}

impl Land {
    pub const ALLE: [Land; 16] = [
        Land::BW,
        Land::BY,
        Land::BE,
        Land::BB,
        Land::HB,
        Land::HH,
        Land::HE,
        Land::MV,
        Land::NI,
        Land::NW,
        Land::RP,
        Land::SL,
        Land::SN,
        Land::ST,
        Land::SH,
        Land::TH,
    ];

    pub fn kuerzel(self) -> &'static str {
        match self {
            Land::BW => "BW",
            Land::BY => "BY",
            Land::BE => "BE",
            Land::BB => "BB",
            Land::HB => "HB",
            Land::HH => "HH",
            Land::HE => "HE",
            Land::MV => "MV",
            Land::NI => "NI",
            Land::NW => "NW",
            Land::RP => "RP",
            Land::SL => "SL",
            Land::SN => "SN",
            Land::ST => "ST",
            Land::SH => "SH",
            Land::TH => "TH",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Land::BW => "Baden-Württemberg",
            Land::BY => "Bayern",
            Land::BE => "Berlin",
            Land::BB => "Brandenburg",
            Land::HB => "Bremen",
            Land::HH => "Hamburg",
            Land::HE => "Hessen",
            Land::MV => "Mecklenburg-Vorpommern",
            Land::NI => "Niedersachsen",
            Land::NW => "Nordrhein-Westfalen",
            Land::RP => "Rheinland-Pfalz",
            Land::SL => "Saarland",
            Land::SN => "Sachsen",
            Land::ST => "Sachsen-Anhalt",
            Land::SH => "Schleswig-Holstein",
            Land::TH => "Thüringen",
        }
    }

    pub fn aus_kuerzel(k: &str) -> Option<Land> {
        Land::ALLE
            .into_iter()
            .find(|l| l.kuerzel().eq_ignore_ascii_case(k.trim()))
    }

    pub fn aus_name(n: &str) -> Option<Land> {
        let n = n.trim();
        Land::ALLE.into_iter().find(|l| l.name().eq_ignore_ascii_case(n))
    }

    /// Name des Auszugs bei Geofabrik (`<name>-latest.osm.pbf`), Länder ohne eigenen Auszug sind `None`.
    pub fn geofabrik(self) -> Option<&'static str> {
        Some(match self {
            Land::BW => "baden-wuerttemberg",
            Land::BY => "bayern",
            Land::BE => "berlin",
            Land::BB => "brandenburg",
            Land::HB => "bremen",
            Land::HH => "hamburg",
            Land::HE => "hessen",
            Land::MV => "mecklenburg-vorpommern",
            Land::NI => "niedersachsen",
            Land::NW => "nordrhein-westfalen",
            Land::RP => "rheinland-pfalz",
            Land::SL => "saarland",
            Land::SN => "sachsen",
            Land::ST => "sachsen-anhalt",
            Land::SH => "schleswig-holstein",
            Land::TH => "thueringen",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sechzehn_laender_eindeutig() {
        let mut k: Vec<_> = Land::ALLE.iter().map(|l| l.kuerzel()).collect();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), 16);
    }

    #[test]
    fn suche_nach_name_und_kuerzel() {
        assert_eq!(Land::aus_name("thüringen"), Some(Land::TH));
        assert_eq!(Land::aus_kuerzel("sh"), Some(Land::SH));
        assert_eq!(Land::aus_name("Atlantis"), None);
    }
}
