//! Täglicher Lauf: abrufen, bauen, prüfen, atomar umschalten, aufräumen; bei Fehlschlag bleibt der alte Stand aktiv
//! und es geht ein Alarm über ntfy hinaus (docs/02, Abschnitte 2.5 bis 2.7).

pub mod alarm;
pub mod holen;
pub mod lauf;
pub mod pruefen;
pub mod umschalten;
pub mod wache;

pub use alarm::{Alarm, Stufe};
pub use lauf::{lauf, uebernehmen, LaufEinstellungen, LaufProtokoll, OsmQuelle, ReloadZiel, ZhvQuelle};
pub use pruefen::{pruefe, standard_rauchtests, Bericht, Rauchtest, Schwellen};
