# All settings

Settings are environment variables: with Docker `-e NAME=value`. All are optional for the Docker image.

## Which data

| Name | What it does | Default | Example |
|---|---|---|---|
| `GEO_OSM_URL` | Download address of an OpenStreetMap file, or several separated by commas. `=CC:Name` behind an address names its country, needed only if the file does not contain the country border. | Germany | `https://download.geofabrik.de/europe/monaco-latest.osm.pbf=MC:Monaco` |
| `GEO_OSM_DATEI` | A file that is already on the disk, instead of a download. | none | `/data/austria.osm.pbf` |
| `GEO_PROFIL` | `de` adds the official German address lists and stops. `osm` uses OpenStreetMap only. | `de` if no file is named, else `osm` | `de` |
| `GEO_BAU_JE_LAND` | With `GEO_PROFIL=de`: `1` builds one federal state after the other, which needs less memory. | `1` in the image | `0` |
| `GEO_ZHV` | `keine` leaves out the German stop list. | stops are loaded | `keine` |
| `GEO_LAENDER` | Federal states (two-letter codes, comma separated) whose official addresses are used; `keine` for none. | all | `SH,HH` |

## Updates

| Name | What it does | Default | Example |
|---|---|---|---|
| `GEO_UPDATE_HOURS` | Maximum age of the data in hours. `0`: never build, only serve what is in the data folder. | `24` | `168` |
| `GEO_RETRY_SECONDS` | Pause after a failed update. | `3600` | `600` |
| `GEO_DOWNLOAD_KBPS` | Limits the download speed (kilobytes per second). | no limit | `5000` |
| `GEO_MIN_FREI_GB` | Refuses to build if less disk space than this is free. | off | `20` |
| `GEO_ROOT` | Folder for downloads and indexes. | `/data` | `/srv/search` |
| `GEO_NTFY_URL`, `GEO_NTFY_TOKEN` | Sends a message to an [ntfy](https://ntfy.sh) address when an update fails. | off | `https://ntfy.example.org/search` |

## Serving

| Name | What it does | Default | Example |
|---|---|---|---|
| `GEO_BIND` | Address and port to listen on. | `0.0.0.0:8001` in the image | `127.0.0.1:9000` |
| `GEO_GH_DISTANZ` | 0 to 1: how much distance counts against time for answers in GraphHopper form. | `0` | `0.6` |
| `GEO_MELDEN_OFFEN` | `1`: traffic reports and confirmations are accepted without a key (30 per minute and address). | off | `1` |
| `GEO_OPEN_RATE` | Requests per minute one visitor may send without a key. | `1200` | `300` |
| `GEO_TRUST_PROXY` | `1`: take the visitor's internet address from your web server in front (header `X-Forwarded-For`). | off | `1` |
| `GEO_CORS_ORIGINS` | Websites (comma separated) whose pages may use the protected requests from a browser. Search requests are open to all. | none | `https://www.example.org` |
| `GEO_AUTOCOMPLETE_ARTEN` | Kinds of result `/autocomplete` returns if the caller names none: `street`, `address`, `poi` (places), `stop`. | all | `street` |
| `GEO_IP_LOCATION` | `0`: do not download the database that estimates a visitor's place from the internet address. | `1` | `0` |
| `GEO_IP_DB` | Your own location database file in MMDB format, instead of the downloaded one. | downloaded DB-IP Lite | `/data/GeoLite2-City.mmdb` |
| `GEO_VALHALLA_URL` | Address of a [Valhalla](https://github.com/valhalla/valhalla) route planner, if you want route requests. | off | `http://valhalla:8002` |
| `GEO_MELDUNGEN_URL` | A GeoJSON FeatureCollection of further traffic reports, fetched every minute and shown in `GET /traffic/incidents` within the radius (`lat`, `lon`, `radius`; at most 1500), or all of them with `quellen=alle`. Each feature needs `properties.id` and a `Point` or `LineString`. | off | `http://traffic:8096/reports.json` |

## Keys for protected requests

Searching needs no key. Changing things (reloading, traffic reports) does.

| Name | What it does |
|---|---|
| `GEO_KEYS_FILE` | File with the allowed keys (only their fingerprints are stored). |
| `GEO_KEY_PEPPER` | Secret text of at least 16 characters used to fingerprint keys. |

Create a key with `geo-dienst key-erzeugen <name> <customer> geocode:read [website]`.
