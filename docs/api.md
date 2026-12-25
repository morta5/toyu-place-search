# Requests

All are `GET` requests on the service, the search ones need no key.

| Path | What you get |
|---|---|
| `/autocomplete?query=Holstenstr&city=Kiel` | Suggestions while typing. Also: `postcode`, `latitude` and `longitude` (list nearby results first), `limit`, `types`, `countrycode`. |
| `/validate?street_name=…&house_number=…&city=…` | Whether an address exists, with its position. A house number that is not recorded is answered with the position of the nearest recorded one and `approximate: true`. |
| `/validate_voice` | The same for spoken (misheard) input. |
| `/house_numbers?street_id=…&street=…` | All house numbers of a street found by `/autocomplete`. |
| `/strassen?ort=Neumünster` | All street names of a town, once each, sorted: `{"ort", "anzahl", "abgeschnitten", "strassen": [..]}`. Optional `plz` (beginning of a postcode) and `limit` (1–5000, default 5000). Unknown town: empty list. Cacheable for a day; 60 requests per minute and address. |
| `/places?query=2453` | Towns with postcodes, by the beginning of a name or postcode. |
| `/reverse?latitude=…&longitude=…` | The address at a position. |
| `/locate` | The visitor's rough place, guessed from the internet address; `{"source": null}` if unknown. |
| `/api`, `/api/reverse` | Answers like [Photon](https://github.com/komoot/photon), for programs that expect a Photon server. Photon's own `/reverse` address is taken: point such programs at `/api/reverse` (for example with a rewrite rule in your proxy). |
| `/photon/api`, `/photon/reverse` | The GeoJSON answers of the old address search (`name` and `street` on every hit). |
| `/nominatim/search` | Answers like [Nominatim](https://nominatim.org) (simple form). |
| `/health`, `/health/ready`, `/metrics` | For monitoring. |

## Places and stations

With `types=street,address,poi,stop` one ranked list holds streets, addresses, places of interest and stops.

- `Hbf`, `Bf`, `Bhf`, `Str.` and `ZOB` / `Busbahnhof` are understood, and the town may stand before or after the name (`Kiel Hbf`, `Hauptbahnhof Kiel`). The main station of a town is found even if it is only listed under the town's name, and two entries of the same stop appear once.
- A place without its own address in OpenStreetMap gets street and house number of the building at its position, within 100 m; where only a street is near, just the street.
