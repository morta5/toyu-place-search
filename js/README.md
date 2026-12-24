# Address search for your website

Two ways to use [toyu place search](../README.md) in a web page. Both need the address of your search server. Neither
needs other libraries.

## 1. Attach it to your own input fields

```html
<input id="address">
<script src="https://YOUR-SERVER/static/address-autocomplete.js"></script>
<script>
  new AddressAutocomplete({
    input: "#address",
    apiUrl: "https://YOUR-SERVER",
    onComplete: (address) => console.log(address.street, address.housenumber, address.postcode, address.city),
  });
</script>
```

The visitor picks a street, types the house number and gets exactly one result. A house number that is not recorded is no
error: it is accepted with the position of the nearest recorded one (`approximate: true`).

### Separate fields for street, house number, postcode and town

```js
new AddressAutocomplete({
  inputs: { street: "#street", housenumber: "#number", postcode: "#zip", city: "#town" },
  apiUrl: "https://YOUR-SERVER",
});
```

Every field suggests on its own and takes the others into account: with a postcode entered, only streets there are
suggested; postcode and town suggest each other. Picking an entry fills the other fields. What the visitor typed is only
replaced when they pick a suggestion. `housenumber` and `postcode` may be left out; without a house number field the
number is typed behind the street.

### Options

| Option | What it does | If left out |
|---|---|---|
| `input` or `inputs` | The field, or the separate fields (selector or element). | required |
| `apiUrl` | Address of your search server. | required |
| `onComplete` | Called with the finished address. | nothing |
| `onValidate`, `onVerificationSuccess` | Also called with the checked address. | nothing |
| `proximity` | A fixed position `{ lat, lon }` (or a function returning one): results near it come first. | none |
| `bias` | Use the visitor's position: `"gps"`, `"ip"` or `"auto"` (both), see below. | off |
| `includePois`, `includeStops` | Also suggest places (shops, doctors …) and bus or train stops. | `false` |
| `appendHousenumber` | Ask for the house number after a street. | `true` |
| `validateOnComplete` | Check the finished address with the server. | `true` |
| `defaultCity` | Only search in this town. | all |
| `theme` | `"light"` or `"dark"`. | `"light"` |
| `minChars`, `debounceMs`, `maxSuggestions` | When to start searching, waiting time, number of entries. | 2, 300, 10 |

Methods: `complete()` reports what is in the fields now, `destroy()` removes everything again.

## 2. The web component

```html
<script type="module">
  import "toyu-place-search";
  document.querySelector("geo-address-search").addEventListener("geo-select", (e) => console.log(e.detail));
</script>

<geo-address-search api-url="https://YOUR-SERVER" label="Pickup address" lang="en" bias="auto"></geo-address-search>
```

| Attribute | What it does | If left out |
|---|---|---|
| `api-url` | Address of your search server. | required |
| `label`, `placeholder`, `lang` | Visible texts; `lang` is `de` or `en`. | `Adresse`, empty, `de` |
| `lat`, `lon` | A fixed position: results near it come first. | none |
| `bias` | `gps`, `ip` or `auto`, see below. | off |
| `types` | Which results: `street,address,poi,stop`. | all four |
| `countrycode`, `city` | Only this country (for example `at`) or town. | all |
| `limit`, `min-chars`, `debounce` | Number of entries, when to start, waiting time in milliseconds. | 10, 2, 250 |
| `no-house-number` | Take a street as it is, do not ask for the number. | asks |
| `target-street`, `target-house-number`, `target-postcode`, `target-city` | Your form fields to fill in. | none |

Events: `geo-select` (the chosen entry), `geo-error`. Method: `clear()`. Colours follow the CSS variables
`--geo-background`, `--geo-color`, `--geo-accent`, `--geo-border`, `--geo-radius`.

## Results near the visitor

Switched off unless you ask for it (`bias`). You choose the sources; a fixed position always wins.

1. **GPS** (`gps`): the device position, but only if the visitor has already allowed your page to use it. The library
   never opens the permission question by itself. To offer it, add a button that calls
   `findPosition({ apiUrl, gps: true, ask: true })` from this package and pass the result on as `lat`/`lon` or `proximity`.
2. **Internet address** (`ip`): your server guesses the town from the visitor's internet address, with no other company
   involved.
3. Otherwise results are not sorted by position.

Positions are rounded to about 1 km before they are sent and are not stored. Say in your privacy text that you do this.

## Attribution

Every suggestion list shows "powered by toyu, with data from …". Keep it, and name the data sources where you show
results elsewhere.

## Licence and development

GNU AGPL-3.0 (see `LICENSE`). `npm install && npm test`.
