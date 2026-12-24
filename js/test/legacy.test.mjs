// The drop-in replacement of the old library: same class, default requests unchanged, POIs and stops only on request.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { Window } from "happy-dom";

const here = new URL(".", import.meta.url);
const file = ["../legacy/address-autocomplete.js", "../../crates/geo-api/web/alt/address-autocomplete.js"]
  .map((p) => new URL(p, here))
  .find(existsSync);

async function search(options) {
  const window = new Window();
  window.document.body.innerHTML = '<input id="a">';
  const urls = [];
  const done = [];
  const answers = [{ type: "stop", stop_id: "x", name: "Kiel Hbf", city: "Kiel", latitude: 1, longitude: 2 }];
  const fetch = async (url) => {
    urls.push(new URL(url));
    return { ok: true, status: 200, json: async () => answers };
  };
  const Library = new Function("window", "document", "fetch", "console", "AbortController", "URLSearchParams",
    `${readFileSync(file, "utf8")}; return window.AddressAutocomplete;`)(
    window, window.document, fetch, { log() {}, error() {} }, AbortController, URLSearchParams);
  const widget = new Library({ input: "#a", apiUrl: "https://geo.example/", debounceMs: 1, onComplete: (a) => done.push(a), ...options });
  const input = window.document.querySelector("#a");
  input.value = "Kiel";
  input.dispatchEvent(new window.Event("input"));
  await new Promise((r) => setTimeout(r, 20));
  return { urls, done, widget, input };
}

test("without options the request is the old one", async () => {
  const { urls } = await search({});
  assert.deepEqual(Object.fromEntries(urls[0].searchParams), { query: "Kiel", limit: "10" });
});

test("includeStops and includePois ask for them; a stop is complete when chosen", async () => {
  assert.equal((await search({ includePois: true })).urls[0].searchParams.get("types"), "street,address,poi");
  const { urls, done, widget, input } = await search({ includeStops: true });
  assert.equal(urls[0].searchParams.get("types"), "street,address,stop");
  widget.selectSuggestion(0);
  assert.equal(input.value, "Kiel Hbf, Kiel");
  assert.equal(done[0].latitude, 1);
  assert.equal(urls.length, 1, "no validation request for a stop");
});
