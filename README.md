# toyu-place-search

Self-hosted search for addresses, streets, places of interest and public transport stops, built from
[OpenStreetMap](https://www.openstreetmap.org/copyright). One Rust service with a memory-mapped index, no database.
[Deutsche Fassung](README.de.md)

The former Python address search of this repository is kept on the branch
[`legacy-adresssuche`](../../tree/legacy-adresssuche).

## Quick start (any country)

Take any extract from [download.geofabrik.de](https://download.geofabrik.de/):

```sh
curl -LO https://download.geofabrik.de/europe/liechtenstein-latest.osm.pbf
cargo build --release
mkdir -p index
target/release/geo-pipeline bauen liechtenstein-latest.osm.pbf index first
GEO_INDEX=index GEO_AUTH_MODE=aus GEO_TELEMETRIE=aus target/release/geo-dienst
curl -G http://127.0.0.1:8001/photon/api --data-urlencode 'q=Städtle 37, Vaduz'
```

`GEO_AUTH_MODE=aus` switches authentication off: for local use only.

## Countries

The country is taken from the data, not from the code:

- **Country name and code** come from the national boundary in the extract. If an extract has none, or more than 10 % of it
  lies outside (some small extracts include their neighbours), the fields are left out; set `GEO_STAAT=MC:Monaco`.
- **Postcode formats** are learned from the data (`9999`, `99999`, `9999 AA`, `999 99`, ...).
- **Cities** come from municipal boundaries, otherwise from the nearest `place` node.
- **Scripts:** any script can be searched; accents on Latin and Greek letters are optional; `name:en`, `name:latin` and
  `int_name` of streets are searchable too. House numbers may stand before or after the street.

Limits: street type abbreviations, phonetic (sound-alike) matching and category words such as "Bahnhof" are German.
Writing systems without spaces are matched by prefix and substring only. The routing endpoints are an optional front for
[Valhalla](https://github.com/valhalla/valhalla), and routing and traffic endpoints currently accept coordinates in Germany only.

## Germany

`GEO_PROFIL=de geo-pipeline lauf` adds official address data and stops and builds state by state. These sources are **not**
part of this repository; see [ATTRIBUTION.md](ATTRIBUTION.md) for their terms. Building Germany needs about 7 GB of memory.

## Daily updates

`geo-pipeline lauf` (environment: `GEO_ROOT`, `GEO_OSM_URL`) downloads, builds, checks the new index against the active one,
switches atomically and tells the service to reload (`GEO_RELOAD_URL`). A rejected build leaves the old index in place.
Schedule it with cron, systemd or a Kubernetes CronJob. `geo-pipeline wache-dienst` alerts when a service serves old data.

## Start page

Browsers opening `/` (German) or `/en` get a page to try address search, address validation and reverse geocoding, with the
JavaScript library served from `/web/`. It carries the branding, imprint and privacy text of the toyu instance: change
`crates/geo-api/web/` if you run your own. Its privacy text assumes that your front server does not log query strings.

**The toyu name and logo** (`crates/geo-api/web/logo*.png`, `favicon*.png`) are not covered by the code licence. They are
trademarks of toyu connected GbR: replace them in your own installation.

## API

| Path | Contract |
|---|---|
| `/autocomplete`, `/validate`, `/validate_voice`, `/reverse` | address search |
| `/house_numbers?street_id=&street=` | all house numbers of a street found by `/autocomplete` |
| `/photon/api`, `/photon/reverse` | compatible with Photon (GeoJSON) |
| `/nominatim/search` | compatible with Nominatim (basic form) |
| `/route`, `/gh/route` | routing through Valhalla (`GEO_VALHALLA_URL`) |
| `/health`, `/health/ready`, `/metrics` | operations |

API keys: `GEO_KEY_PEPPER=... geo-dienst key-erzeugen <name> <tenant> geocode:read [origin]` and `GEO_KEYS_FILE`.
A browser component and typed client are in [js/](js/README.md).

Code comments, messages and the names of commands are German.

## Tests

`cargo test --workspace` and `cd js && npm install && npm test`. Both run without network access to map data.

## Licence

[GNU AGPL-3.0](license.txt), Copyright (c) 2025 Farshid Hakimy. The licence does not cover the toyu name and logo, see
"Start page".
