# toyu-place-search (JavaScript)

Address autocomplete on top of the [toyu-place-search](../README.md) service: a web component `<geo-address-search>`
and a small typed client. No runtime dependencies.

```html
<script type="module">
  import "toyu-place-search";
  document.querySelector("geo-address-search").addEventListener("geo-select", (e) => {
    const { type, name, house_number, postal_code, city, latitude, longitude } = e.detail;
  });
</script>

<geo-address-search api-url="https://geo.example.org" label="Pickup address" lang="en" lat="54.32" lon="10.13">
</geo-address-search>
```

| Attribute | Meaning | Default |
|---|---|---|
| `api-url` | base URL of the service | (required) |
| `api-key` | public browser key | none |
| `label`, `placeholder` | visible texts | `Adresse`, empty |
| `lang` | `de` or `en` (status messages) | `de` |
| `types` | comma separated: `street,address,poi,stop` | all four |
| `countrycode` | only results of this country (ISO 3166-1 alpha-2), e.g. `at` | all |
| `city` | restrict to one city | none |
| `lat`, `lon` | rank results near this point first | none |
| `limit`, `min-chars`, `debounce` | results, minimum input, delay in ms | 10, 2, 250 |
| `no-house-number` | take a street as it is, do not ask for the house number | not set |
| `target-street`, `target-house-number`, `target-postcode`, `target-city` | CSS selectors of your own form fields to fill on selection | none |

Events: `geo-select` (detail: the chosen suggestion; for a house number `type: "address"`), `geo-error`. Method: `clear()`.

What it does:

- One list for streets, addresses, places and stops, with an icon per kind, a subtitle, distance and the typed words marked.
- After choosing a street the cursor stays where the house number goes; a typed number shows the one full address.
- A number that is not in the data is taken as typed, at the position of the nearest known one, with `approximate: true`
  (the same in `/validate` and `/autocomplete`).
- Keyboard (arrows, Enter, Escape closes, second Escape clears), mouse and touch; the list scrolls without selecting.
- Clear button, loading, empty and error state with retry; late answers never overwrite newer ones.

Colours and shape: CSS variables `--geo-background`, `--geo-color`, `--geo-muted`, `--geo-border`, `--geo-accent`,
`--geo-highlight`, `--geo-highlight-color`, `--geo-radius`; parts `field`, `input`, `panel`.

```ts
import { GeoClient } from "toyu-place-search";
const geo = new GeoClient({ apiUrl: "https://geo.example.org" });
await geo.autocomplete("Holstenstr", { city: "Kiel", types: ["street"] });
await geo.validate({ street: "Holstenstraße", houseNumber: "1", city: "Kiel" });
await geo.reverse(54.3233, 10.1228);
const [street] = await geo.autocomplete("Holstenstr", { types: ["street"] });
await geo.houseNumbers({ street_id: street.street_id!, name: street.name });
```

## Browser keys

A key in a web page is public. Issue one that only works from your origins, only reads, and has its own rate limit:

```sh
GEO_KEY_PEPPER=... geo-dienst key-erzeugen website my-tenant geocode:read https://www.example.org
```

The `Origin` check stops other websites from using your key; it does not stop scripts that forge the header, so keep the rate
limit (`rate_pro_minute` in the key file) sensible.

## Attribution

Show the data attribution next to the search field or on your imprint/credits page:
"© OpenStreetMap contributors (ODbL)". If you add official address or stop data to your index, name their publishers too
(see [ATTRIBUTION.md](../ATTRIBUTION.md)).

## Licence

AGPL-3.0-only, see [license.txt](../license.txt).

## Develop

`npm install && npm test`

## Drop-in replacement for the old library

`legacy/address-autocomplete.js` (served as `/static/address-autocomplete.js`, class `AddressAutocomplete`) keeps the options,
callbacks, CSS classes and requests of the former adressSuche library. Points of interest and public transport stops are off
by default, as before:

```js
new AddressAutocomplete({ input: "#address", apiUrl: "https://geo.example.org", includePois: true, includeStops: true,
  onComplete: (address) => {} }); // a stop or POI has `type`, `name`, `latitude`, `longitude`
```

The web component and `GeoClient` choose with `types` (`street,address,poi,stop`).
