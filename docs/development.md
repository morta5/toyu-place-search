# Build from source and test

You need [Rust](https://rustup.rs) and, for the browser library, [Node.js](https://nodejs.org) 22.

```sh
cargo build --release
curl -LO https://download.geofabrik.de/europe/liechtenstein-latest.osm.pbf
mkdir -p index
target/release/geo-pipeline bauen liechtenstein-latest.osm.pbf index first
GEO_INDEX=index GEO_AUTH_MODE=aus GEO_TELEMETRIE=aus target/release/geo-dienst
curl -G http://127.0.0.1:8001/photon/api --data-urlencode 'q=Städtle 37, Vaduz'
```

`GEO_AUTH_MODE=aus` switches the key check off: only for your own computer.

Tests (no downloads needed): `cargo test --workspace` and `cd js && npm install && npm test`.

The web pages at `/` and `/en` live in `crates/geo-api/web/`. They carry toyu's logo, legal notice and privacy text:
change them if you run your own public page. Comments and messages in the code are German.
