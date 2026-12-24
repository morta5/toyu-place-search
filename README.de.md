# toyu place search

Eine Adresssuche zum Selbstbetreiben. Sie findet Straßen, Hausnummern, Orte wie Geschäfte oder Arztpraxen sowie Bus- und
Bahnhaltestellen und macht schon beim Tippen Vorschläge. Außerdem prüft sie, ob es eine Adresse gibt, und nennt die
Adresse zu einem Punkt auf der Karte.

Die Daten stammen aus [OpenStreetMap](https://www.openstreetmap.org/copyright), für Deutschland zusätzlich aus den
amtlichen Adresslisten der Bundesländer und dem bundesweiten Haltestellenverzeichnis.

Ausprobieren: <https://geo-search.toyumobility.de> · English: [README.md](README.md)

## Fair Use unseres Servers

Sie dürfen `geo-search.toyumobility.de` kostenlos und ohne Schlüssel für die Adresssuche nutzen, wenn alles davon zutrifft:

* Sie haben nur wenige Nutzer.
* Kein Scraping und keine Massenabfragen (zum Beispiel eine ganze Adressliste geokodieren).
* Die Anfragen kommen direkt aus dem Browser oder der App Ihrer Nutzer, nicht über Ihren Server oder einen Proxy.

Die Grenze liegt bei 1200 Anfragen pro Minute je IP-Adresse. Wir sagen keine Verfügbarkeit zu und können den Zugriff jederzeit
begrenzen oder sperren. Für alles andere betreiben Sie bitte einen eigenen Server mit dem Image unten.

## Schnellstart: ganz Deutschland

Sie brauchen [Docker](https://docs.docker.com/get-docker/), **8 GB freien Arbeitsspeicher** und **30 GB freien
Plattenplatz**.

```sh
docker run -d --name place-search --restart unless-stopped \
  -p 8001:8001 -v place-search-data:/data \
  ghcr.io/morta5/toyu-place-search
```

Mehr ist nicht nötig, es braucht keine Einstellungen. Der Dienst

1. lädt die Daten für Deutschland (Adressen, Haltestellen und Orte),
2. baut daraus den Suchindex – **dieser erste Lauf dauert zwei bis drei Stunden (gemessen: 2 Stunden 45 Minuten auf einem Rechner mit 12 Kernen, das meiste davon Herunterladen der amtlichen Adressen; das Bauen selbst 38 Minuten)**, bis dahin antwortet nichts,
3. antwortet danach auf Port 8001,
4. holt einmal am Tag neue Daten und baut den Index neu. Währenddessen sucht er mit den alten weiter. Schlägt ein
   Herunterladen oder Bauen fehl, bleiben die alten Daten und er versucht es später erneut.

Fortschritt ansehen:

```sh
docker logs -f place-search
```

Wenn er fertig ist: <http://localhost:8001/> im Browser öffnen oder direkt fragen:

```sh
curl "http://localhost:8001/autocomplete?query=Holstenstra%C3%9Fe%20Kiel"
```

Das fertige Image steht unter
[Packages](https://github.com/morta5/toyu-place-search/pkgs/container/toyu-place-search).

## Ein anderes Land

Suchen Sie auf [download.geofabrik.de](https://download.geofabrik.de/) eine Datei mit der Endung `.osm.pbf` aus und geben
Sie deren Adresse an:

```sh
docker run -d --name place-search -p 8001:8001 -v place-search-data:/data \
  -e GEO_OSM_URL=https://download.geofabrik.de/europe/austria-latest.osm.pbf \
  ghcr.io/morta5/toyu-place-search
```

Ein kleines Land braucht etwa 1 GB Arbeitsspeicher und Plattenplatz. Mehr dazu (englisch):
[docs/countries.md](docs/countries.md).

## Einstellungen

Gesetzt wird mit `-e NAME=Wert`. Alle sind freiwillig.

| Name | Wirkung | Ohne Angabe | Beispiel |
|---|---|---|---|
| `GEO_OSM_URL` | Welches Land geladen wird: die Download-Adresse einer OpenStreetMap-Datei. Mehrere Länder mit Komma trennen. | Deutschland | `https://download.geofabrik.de/europe/austria-latest.osm.pbf` |
| `GEO_UPDATE_HOURS` | Wie alt die Daten werden dürfen (in Stunden), bevor sie neu geholt werden. `0`: nie aktualisieren. | `24` | `168` (wöchentlich) |
| `GEO_RETRY_SECONDS` | Wartezeit nach einem fehlgeschlagenen Lauf. | `3600` | `600` |
| `GEO_OPEN_RATE` | Wie viele Anfragen ein Besucher pro Minute stellen darf. | `1200` | `300` |
| `GEO_TRUST_PROXY` | Auf `1` setzen, wenn ein eigener Webserver (etwa nginx oder Traefik) davorsteht. Dann liest der Dienst die Internetadresse des Besuchers von diesem. Sonst nicht setzen. | aus | `1` |
| `GEO_AUTOCOMPLETE_ARTEN` | Auf `street` setzen, wenn Vorschläge ohne ausdrücklichen Wunsch nur Straßen enthalten sollen. | alles | `street` |
| `GEO_IP_LOCATION` | Der Dienst kann aus der Internetadresse grob schätzen, wo ein Besucher ist, und Nahes zuerst zeigen. `0` schaltet das ab. | an | `0` |

Die vollständige Liste: [docs/settings.md](docs/settings.md) (englisch).

## Auf der eigenen Website

```html
<input id="adresse">
<script src="https://IHR-SERVER/static/address-autocomplete.js"></script>
<script>
  new AddressAutocomplete({ input: "#adresse", apiUrl: "https://IHR-SERVER", onComplete: (adresse) => console.log(adresse) });
</script>
```

Das geht auch mit getrennten Feldern für Straße, Hausnummer, PLZ und Ort sowie als Web Component. Alle Möglichkeiten:
[js/README.md](js/README.md).

## Lizenz und Datenquellen

Programmcode: [GNU AGPL-3.0](license.txt), Copyright (c) 2025 Farshid Hakimy. Name und Logo „toyu“ sind Marken der
toyu connected GbR und nicht von dieser Lizenz erfasst. Die Daten haben eigene Bedingungen; wo Sie Treffer zeigen, müssen
Sie die Quellen nennen: [ATTRIBUTION.md](ATTRIBUTION.md).
