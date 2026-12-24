# toyu place search

An address search you can run on your own server. It finds streets, house numbers, places such as shops or doctors, and
bus and train stops. While someone types, it suggests matching entries. It can also check whether an address exists and
tell which address is at a map position.

The data comes from [OpenStreetMap](https://www.openstreetmap.org/copyright) and, for Germany, also from the official
address lists of the federal states and the national list of public transport stops.

Try it: <https://geo-search.toyumobility.de> · Deutsch: [README.de.md](README.de.md)

## Fair use of our server

You may use `geo-search.toyumobility.de` for address search, free of charge and without a key, if all of this applies:

* You have only a few users.
* No scraping and no bulk queries (for example geocoding a whole address list).
* Requests come directly from your users' browsers or apps, not through your own server or a proxy.

The limit is 1200 requests per minute per IP address. We give no availability guarantee, and we may limit or block access at any
time. For anything else, run your own server with the image below.

## Quick start: all of Germany

You need [Docker](https://docs.docker.com/get-docker/), **8 GB of free memory** and **30 GB of free disk space**.

```sh
docker run -d --name place-search --restart unless-stopped \
  -p 8001:8001 -v place-search-data:/data \
  ghcr.io/morta5/toyu-place-search
```

That is all. No settings are needed. The service now:

1. downloads the data for Germany (addresses, stops and places),
2. builds its search index – **this first run takes two to three hours (measured: 2 hours 45 minutes on a 12-core PC, most of it spent downloading the official addresses; building itself took 38 minutes)** and nothing answers until it is finished,
3. starts answering on port 8001,
4. downloads fresh data and rebuilds once a day. While it rebuilds, the old data keeps working. If a download or a build
   fails, the old data stays and it tries again later.

Watch the progress:

```sh
docker logs -f place-search
```

When it is ready, open <http://localhost:8001/> in a browser, or ask directly:

```sh
curl "http://localhost:8001/autocomplete?query=Holstenstra%C3%9Fe%20Kiel"
```

The ready-made image is listed under
[Packages](https://github.com/morta5/toyu-place-search/pkgs/container/toyu-place-search).

## Another country instead

Pick a file ending in `.osm.pbf` at [download.geofabrik.de](https://download.geofabrik.de/) and give its address:

```sh
docker run -d --name place-search -p 8001:8001 -v place-search-data:/data \
  -e GEO_OSM_URL=https://download.geofabrik.de/europe/austria-latest.osm.pbf \
  ghcr.io/morta5/toyu-place-search
```

A small country needs about 1 GB of memory and disk space. More about countries: [docs/countries.md](docs/countries.md).

## Settings

Set them with `-e NAME=value`. All of them are optional.

| Name | What it does | If you leave it out | Example |
|---|---|---|---|
| `GEO_OSM_URL` | Which country to load: the download address of an OpenStreetMap file. Several countries: separate them with commas. | Germany | `https://download.geofabrik.de/europe/austria-latest.osm.pbf` |
| `GEO_UPDATE_HOURS` | How old the data may get, in hours, before it is downloaded and built again. `0` means never update. | `24` | `168` (weekly) |
| `GEO_RETRY_SECONDS` | How long to wait after a failed update before trying again. | `3600` | `600` |
| `GEO_OPEN_RATE` | How many requests one visitor may send per minute. | `1200` | `300` |
| `GEO_TRUST_PROXY` | Set to `1` if your own web server (for example nginx or Traefik) stands in front. The service then reads the visitor's internet address from that server. Do not set it otherwise. | off | `1` |
| `GEO_AUTOCOMPLETE_ARTEN` | Set to `street` if suggestions should only contain streets unless the caller asks for more. | everything | `street` |
| `GEO_IP_LOCATION` | The service can guess roughly where a visitor is from their internet address, to list nearby results first. `0` switches this off. | on | `0` |

The complete list is in [docs/settings.md](docs/settings.md).

## Put it on your website

One line loads the search field, one line attaches it to your input:

```html
<input id="address">
<script src="https://YOUR-SERVER/static/address-autocomplete.js"></script>
<script>
  new AddressAutocomplete({ input: "#address", apiUrl: "https://YOUR-SERVER", onComplete: (address) => console.log(address) });
</script>
```

It also works with separate fields for street, house number, postcode and town, and as a web component. All options:
[js/README.md](js/README.md).

## More

- [docs/api.md](docs/api.md): the requests the service answers, including the ones compatible with Photon and Nominatim
- [docs/countries.md](docs/countries.md): several countries, size and speed, known limits
- [docs/development.md](docs/development.md): build from source and run the tests

The former Python address search that lived here is kept on the branch
[legacy-adresssuche](../../tree/legacy-adresssuche).

## Licence and data credits

Program code: [GNU AGPL-3.0](license.txt), Copyright (c) 2025 Farshid Hakimy. The toyu name and logo are trademarks of
toyu connected GbR and are not covered by that licence. The data has its own terms, and you have to name its sources
where you show results: see [ATTRIBUTION.md](ATTRIBUTION.md).
