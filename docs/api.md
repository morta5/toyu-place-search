# Requests

All are `GET` requests on the service, the search ones need no key.

| Path | What you get |
|---|---|
| `/autocomplete?query=Holstenstr&city=Kiel` | Suggestions while typing. Also: `postcode`, `latitude` and `longitude` (list nearby results first), `limit`, `types`, `countrycode`. |
| `/validate?street_name=…&house_number=…&city=…` | Whether an address exists, with its position. A house number that is not recorded is answered with the position of the nearest recorded one and `approximate: true`. |
| `/validate_voice` | The same for spoken (misheard) input. |
| `/house_numbers?street_id=…&street=…` | All house numbers of a street found by `/autocomplete`. |
| `/places?query=2453` | Towns with postcodes, by the beginning of a name or postcode. |
| `/reverse?latitude=…&longitude=…` | The address at a position. |
| `/locate` | The visitor's rough place, guessed from the internet address; `{"source": null}` if unknown. |
| `/api`, `/photon/api`, `/photon/reverse` | Answers like [Photon](https://github.com/komoot/photon): point a program that expects a Photon server at this address, or at this address plus `/photon` (then `reverse` works too). |
| `/nominatim/search` | Answers like [Nominatim](https://nominatim.org) (simple form). |
| `/health`, `/health/ready`, `/metrics` | For monitoring. |
