# Countries, size and speed

## Several countries in one search

```sh
docker run -d -p 8001:8001 -v place-search-data:/data \
  -e GEO_OSM_URL="https://download.geofabrik.de/europe/liechtenstein-latest.osm.pbf,https://download.geofabrik.de/europe/monaco-latest.osm.pbf=MC:Monaco" \
  ghcr.io/morta5/toyu-place-search
```

Do not combine files that overlap (for example a country and its continent): entries would appear twice.

- Each result says which country it is in; `countrycode=at` limits a search to one country.
- Postcode formats are learned from the data.
- Every writing system can be searched. Accents on Latin and Greek letters are optional. Cities are also found under
  their names in other languages.

## What does not work well yet

- Chinese, Japanese and other writing without spaces is only found from the beginning of a word.
- Japanese block addresses are left out.
- A town typed behind a street must be written as in the data.
- Finding words that sound alike and category words works for German only.
- Route and traffic requests accept positions in Germany only.

## Size

| Data | Download | Index on disk | Memory while building | Build time (12 processor cores) |
|---|---|---|---|---|
| Liechtenstein, Monaco, Macau, North Macedonia (measured) | 37 MB | 12 MB | 60 MB | 5 seconds |
| Germany with official addresses (measured) | 4.9 GB | 2.2 GB | 6.5 GB | 34 minutes |
| Europe (estimated, not tried) | 36 GB | 10–16 GB | 35–50 GB | 3–5 hours |
| The whole world (estimated) | 96 GB | 25–45 GB | 90–140 GB | does not fit into one index |

For the whole world run one installation per continent.
