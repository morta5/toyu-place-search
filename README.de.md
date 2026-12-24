# toyu-place-search

Selbst betriebene Suche nach Adressen, Straßen, Orten von Interesse und Haltestellen aus
[OpenStreetMap](https://www.openstreetmap.org/copyright). Ein Dienst in Rust mit eingeblendetem Index, ohne Datenbank.
[English](README.md)

Die frühere Adresssuche in Python liegt auf dem Zweig [`legacy-adresssuche`](../../tree/legacy-adresssuche).

## Schnellstart (jedes Land)

Einen Auszug von [download.geofabrik.de](https://download.geofabrik.de/) holen, dann:

```sh
cargo build --release
mkdir -p index
target/release/geo-pipeline bauen <auszug>.osm.pbf index erster
GEO_INDEX=index GEO_AUTH_MODE=aus GEO_TELEMETRIE=aus target/release/geo-dienst
```

`GEO_AUTH_MODE=aus` schaltet die Anmeldung ab: nur für den eigenen Rechner.

## Länder

Staat und Kennung kommen aus der Staatsgrenze im Auszug (liegen mehr als 10 % außerhalb, fehlen die Felder;
`GEO_STAAT=MC:Monaco` setzt sie). Die Formen der Postleitzahlen lernt der Index aus den Daten, Orte kommen aus
Gemeindegrenzen oder der nächsten Ortschaft, Akzente lateinischer und griechischer Buchstaben sind beim Suchen freiwillig.
Grenzen: Abkürzungen, Klangähnlichkeit und Art-Begriffe sind deutsch; Routing und Verkehr nehmen derzeit nur Koordinaten
in Deutschland an.

## Deutschland und täglicher Stand

`GEO_PROFIL=de geo-pipeline lauf` ergänzt amtliche Adressen und Haltestellen (nicht Teil dieses Repositories, Bedingungen in
[ATTRIBUTION.md](ATTRIBUTION.md)); der Bau braucht rund 7 GB Arbeitsspeicher. Der Lauf holt, baut, prüft gegen den aktiven
Stand, schaltet atomar um und lässt den Dienst neu laden; ein verworfener Bau ändert nichts.

## Tests und Lizenz

`cargo test --workspace`, `cd js && npm install && npm test`. [GNU AGPL-3.0](license.txt), Copyright (c) 2025 Farshid Hakimy.

## Name und Logo

Name und Logo „toyu“ (`crates/geo-api/web/logo*.png`, `favicon*.png`) fallen nicht unter die Lizenz des Codes. Sie sind Kennzeichen
der toyu connected GbR: Ersetzen Sie sie in einer eigenen Installation.
