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

## Run the image

`ghcr.io/morta5/toyu-place-search` is public. It builds the index for what you choose, serves it and rebuilds it on a
schedule; a new build is checked and switched atomically, and if download, build or check fail the old data stays.

```sh
docker run -p 8001:8001 -v geo-data:/data \
  -e GEO_OSM_URL=https://download.geofabrik.de/europe/austria-latest.osm.pbf \
  ghcr.io/morta5/toyu-place-search
```

| Setting | Meaning | Default |
|---|---|---|
| `GEO_OSM_URL` | one extract, or a comma separated list; `url=CC:Name` fixes the country of an extract | – |
| `GEO_PROFIL=de` | Germany with official address data and public transport stops (`GEO_BAU_JE_LAND=1`: state by state) | `osm` |
| `GEO_UPDATE_HOURS` | age at which the data is rebuilt | `24` |
| `GEO_RETRY_SECONDS` | wait after a failed build | `3600` |
| `GEO_OPEN_RATE` | requests per minute and client address without a key | `1200` |
| `GEO_TRUST_PROXY=1` | take the client address from `X-Forwarded-For` (only behind your own proxy) | off |
| `GEO_AUTOCOMPLETE_ARTEN=street` | `/autocomplete` without `types` returns streets only, like the former service | all kinds |

Until the first build has finished, nothing answers. The volume `/data` holds downloads and indexes (user 10001).

| Data | Memory needed (build and serving) | Free disk |
|---|---|---|
| A small country (extract below 100 MB) | 1 GB | 1 GB |
| Germany, state by state | 8 GB | 30 GB |
| Europe (not tried) | 50–60 GB | 150 GB |

## Countries

One index can hold one country, several, or a continent. Nothing about a country is configured in the code.

```sh
# several extracts in one index; "=CC:Name" fixes the country of an extract without a complete national border
target/release/geo-pipeline bauen liechtenstein.osm.pbf,monaco.osm.pbf=MC:Monaco,macedonia.osm.pbf index first
```

- **Country** of every record comes from the national boundaries in the data. Results carry `country_code` (Photon:
  `countrycode`, `country`); `countrycode=at` restricts `/autocomplete` and `/photon/api`. Without a boundary the fields are
  left out; set `GEO_STAAT=MC:Monaco` or give the country per extract as above.
- **Postcode formats** are learned from the data per country (`9999`, `99999`, `9999 AA`, `999 99`, ...).
- **Cities** come from municipal boundaries, otherwise from the nearest `place` node. Cities and towns are also found under
  their `name:<language>` names, villages under `name:en` and `int_name`.
- **Scripts:** any script can be searched; accents on Latin and Greek letters are optional. Street names written in two
  scripts ("中文 Português") are found by either part. Common English, French, Spanish and Cyrillic street abbreviations
  are expanded.

Do not combine overlapping extracts: they produce duplicates.

Known limits:

- Writing systems without spaces are matched by prefix and fuzzy match only, not by any substring.
- Addresses need `addr:street`; block addressing (Japan) is left out.
- The city typed after a street must be written like in the data: the other-language names find the city itself, not
  streets in it.
- Sound-alike matching and category words ("Bahnhof") are German. Results are not translated.
- The routing endpoints are an optional front for [Valhalla](https://github.com/valhalla/valhalla); routing and traffic
  endpoints currently accept coordinates in Germany only.

## Size

Serving maps the index from disk, so it needs little memory of its own. Building keeps the whole data set in memory.

| Data | `.osm.pbf` | Index | Peak memory of the build | Build time (12 cores) |
|---|---|---|---|---|
| Liechtenstein, Monaco, Macau, North Macedonia (measured) | 37 MB | 12 MB | 60 MB | 5 s |
| Germany, state by state, with official addresses (measured) | 4.9 GB | 2.2 GB | 6.5 GB | 34 min |
| Europe (extrapolated) | 36 GB | 10–16 GB | 35–50 GB | 3–5 h |
| Planet (extrapolated) | 96 GB | 25–45 GB | 90–140 GB | 9–15 h |

The extrapolations are linear from Germany and were not tried. **A planet does not fit into one index:** references to
names are 32 bit (4 GiB of text; Germany uses 0.27 GB), and the build stops with an error beyond that. Run one instance
per continent, or a smaller selection of countries.

## Germany

`GEO_PROFIL=de geo-pipeline lauf` adds official address data and stops and builds state by state. These sources are **not**
part of this repository; see [ATTRIBUTION.md](ATTRIBUTION.md) for their terms. Building Germany needs about 7 GB of memory.

## Daily updates

`geo-pipeline lauf` (environment: `GEO_ROOT`, `GEO_OSM_URL`; several countries: `GEO_PROFIL=osm` and a comma separated list
`url,url=MC:Monaco`) downloads, builds, checks the new index against the active one,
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
| `/static/address-autocomplete.js`, `/static/examples/` | the former library and its examples |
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
