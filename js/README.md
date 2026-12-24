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
| `types` | comma separated: `street,address,poi,stop` | `street,address` |
| `city` | restrict to one city | none |
| `lat`, `lon` | rank results near this point first | none |
| `limit`, `min-chars`, `debounce` | results, minimum input, delay in ms | 8, 2, 250 |

Events: `geo-select` (detail: the suggestion), `geo-error`. Choosing a street keeps the cursor behind the street name so that
the house number can be typed. Keyboard: arrows, Enter, Escape. Colours: CSS variables `--geo-background`, `--geo-color`,
`--geo-highlight`, `--geo-highlight-color`.

```ts
import { GeoClient } from "toyu-place-search";
const geo = new GeoClient({ apiUrl: "https://geo.example.org" });
await geo.autocomplete("Holstenstr", { city: "Kiel", types: ["street"] });
await geo.validate({ street: "Holstenstraße", houseNumber: "1", city: "Kiel" });
await geo.reverse(54.3233, 10.1228);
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
