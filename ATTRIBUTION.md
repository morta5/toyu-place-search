# Data attribution

This repository contains **no map or address data**. Test data is synthetic or a handful of well-known example addresses.

An index you build contains data with its own terms; show the attribution wherever you show results.

| Source | Used | Terms | Attribution |
|---|---|---|---|
| OpenStreetMap | always | [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/) | © OpenStreetMap contributors |
| Official German addresses (Esri Deutschland Open Data hub, data of the federal states) | only `GEO_PROFIL=de` | licence stated per dataset (e.g. CC BY 4.0, dl-de/by-2-0); check each | the publishing state and Esri Deutschland |
| zHV, the German central stop register (DELFI e.V.) | only `GEO_PROFIL=de` | terms of the download at opendata-oepnv.de (CC BY) | DELFI e.V. |
| DB-IP Lite, rough place of a visitor from the internet address | only with `GEO_IP_LOCATION` on (default in the image) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | [IP Geolocation by DB-IP](https://db-ip.com) |

Esri and zHV data are **not included** here and are fetched from their publishers by your own build.
An ODbL database you publish or serve carries the ODbL share-alike duties.

## Parts of the start page and the JavaScript library

- [Leaflet](https://leafletjs.com) 1.9.4, BSD-2-Clause, see `crates/geo-api/web/leaflet-LICENSE.txt`.
- Icons: [Material Symbols](https://github.com/google/material-design-icons) (Google), Apache-2.0.
- The toyu name and logo are trademarks of toyu connected GbR and not covered by the code licence.
