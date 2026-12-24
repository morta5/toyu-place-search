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

// --- behaviour: house number and separate fields -------------------------------------------------------------------

const street = { type: "street", street_id: 1, name: "Holstenstraße", city: "Bordesholm", postal_code: "24582", latitude: 54.17, longitude: 10.03 };

async function form(options = {}, fields = ["street", "housenumber", "postcode", "city"]) {
  const window = new Window();
  window.document.body.innerHTML = fields.map((f) => `<input id="${f}">`).join("");
  const urls = [];
  const done = [];
  const fetch = async (url) => {
    const u = new URL(url);
    urls.push(u);
    const number = u.searchParams.get("house_number");
    const body =
      u.pathname === "/validate"
        ? number === "999"
          ? { exists: false }
          : { exists: true, street_name: "Holstenstraße", city: "Bordesholm", postal_code: "24582", house_number: number, latitude: 54.171, longitude: 10.031 }
        : u.pathname === "/places"
          ? [{ city: "Bordesholm", postal_code: "24582" }, { city: "Borgstedt", postal_code: "24794" }]
          : [street, { ...street, street_id: 2, city: "Kiel", postal_code: "24103" }];
    return { ok: true, status: 200, json: async () => body };
  };
  const Library = new Function("window", "document", "fetch", "console", "AbortController", "URLSearchParams", "Event",
    `${readFileSync(file, "utf8")}; return window.AddressAutocomplete;`)(
    window, window.document, fetch, { log: () => assert.fail("nothing is logged"), error() {} }, AbortController, URLSearchParams, window.Event);
  const inputs = Object.fromEntries(fields.map((f) => [f, window.document.getElementById(f)]));
  const widget = new Library({ inputs, apiUrl: "https://geo.example", debounceMs: 1, onComplete: (a) => done.push(a), ...options });
  const type = async (field, text) => {
    inputs[field].focus();
    inputs[field].value = text;
    inputs[field].dispatchEvent(new window.Event("input"));
    await new Promise((r) => setTimeout(r, 25));
  };
  const items = () => [...window.document.querySelectorAll(".address-autocomplete-item")];
  const key = (field, k) => inputs[field].dispatchEvent(new window.KeyboardEvent("keydown", { key: k, cancelable: true }));
  const values = () => Object.fromEntries(fields.map((f) => [f, inputs[f].value]));
  return { window, widget, inputs, type, items, urls, done, key, values };
}

test("separate fields: street, then house number gives one row, unknown numbers too", async () => {
  const f = await form();
  await f.type("street", "Holsten");
  assert.equal(f.items().length, 2);
  f.items()[0].click();
  assert.deepEqual(f.values(), { street: "Holstenstraße", housenumber: "", postcode: "24582", city: "Bordesholm" });
  await f.type("housenumber", "10");
  assert.equal(f.items().length, 1);
  assert.ok(f.items()[0].classList.contains("address-autocomplete-validated"));
  assert.equal(f.done.length, 1);
  assert.equal(f.done[0].housenumber, "10");
  await f.type("housenumber", "999");
  assert.equal(f.items().length, 1);
  assert.equal(f.done[1].approximate, true);
  assert.equal(f.done[1].valid, true);
  assert.equal(f.done[1].latitude, 54.17, "the position of the street");
  assert.equal(f.values().housenumber, "999", "what was typed stays");
});

test("separate fields: house number typed first and a street typed by hand", async () => {
  const f = await form();
  f.inputs.street.value = "Holstenstraße";
  await f.type("housenumber", "4");
  assert.equal(f.items().length, 1);
  assert.deepEqual([f.values().postcode, f.values().city], ["24582", "Bordesholm"], "empty fields are completed");
  const g = await form();
  g.inputs.housenumber.value = "7";
  await g.type("street", "Holsten");
  g.items()[0].click();
  await new Promise((r) => setTimeout(r, 25));
  assert.equal(g.values().housenumber, "7");
  assert.equal(g.done[0].housenumber, "7");
});

test("postcode and city suggest towns and narrow the street search", async () => {
  const f = await form();
  await f.type("city", "Bor");
  assert.equal(f.urls.at(-1).pathname, "/places");
  assert.equal(f.items().length, 2);
  f.key("city", "Enter");
  assert.equal(f.values().city, "Bor", "Enter alone does not replace the text");
  f.key("city", "ArrowDown");
  f.key("city", "Enter");
  assert.deepEqual([f.values().postcode, f.values().city], ["24582", "Bordesholm"]);
  await f.type("street", "Holsten");
  assert.equal(f.urls.at(-1).searchParams.get("city"), "Bordesholm");
  assert.equal(f.urls.at(-1).searchParams.get("postcode"), "24582");
});

test("a town filled by an earlier choice does not narrow the next street search", async () => {
  const f = await form();
  await f.type("street", "Holsten");
  f.items()[0].click();
  await f.type("street", "Bahnhof");
  assert.equal(f.urls.at(-1).searchParams.get("city"), null);
  assert.equal(f.urls.at(-1).searchParams.get("postcode"), null);
});

test("towns of the typed street come first", async () => {
  const f = await form();
  f.inputs.street.value = "Holstenstraße";
  await f.type("city", "Ki");
  assert.deepEqual(f.items().map((i) => i.textContent), ["Kiel24103"]);
});

test("without a house number field the number stands behind the street (medical frontend)", async () => {
  const f = await form({ apiUrl: "https://geo.example/" }, ["street", "postcode", "city"]);
  await f.type("street", "Holstenstraße");
  f.items()[0].click();
  assert.equal(f.values().street, "Holstenstraße ");
  await f.type("street", "Holstenstraße 10");
  assert.equal(f.items().length, 1);
  f.items()[0].click();
  assert.equal(f.values().street, "Holstenstraße 10");
  assert.equal(f.values().postcode, "24582");
  assert.equal(f.done.length, 1, "reported once");
});

test("destroy removes the list and the listeners; the footer names the sources", async () => {
  const f = await form();
  await f.type("street", "Holsten");
  const footer = f.window.document.querySelector(".address-autocomplete-attribution");
  assert.match(footer.textContent, /^powered by , with data from OpenStreetMap, Esri/);
  assert.equal(footer.querySelector("a").getAttribute("href"), "https://geo-search.toyumobility.de");
  f.widget.destroy();
  const before = f.urls.length;
  await f.type("street", "Holstenx");
  assert.equal(f.urls.length, before);
  assert.equal(f.window.document.querySelector(".address-autocomplete-suggestions"), null);
});

// --- bias by position --------------------------------------------------------------------------------------------

async function biased(options, { permission = "denied", ip = true } = {}) {
  const window = new Window();
  window.document.body.innerHTML = '<input id="a">';
  const urls = [];
  let asked = 0;
  const navigator = {
    permissions: { query: async () => ({ state: permission }) },
    geolocation: { getCurrentPosition: (ok) => (asked++, ok({ coords: { latitude: 54.123456, longitude: 9.987654 } })) },
  };
  const fetch = async (url) => {
    const u = new URL(url);
    urls.push(u);
    const body = u.pathname === "/locate" ? (ip ? { source: "ip", latitude: 53.55, longitude: 9.99, city: "Hamburg" } : { source: null }) : [];
    return { ok: true, status: 200, json: async () => body };
  };
  const Library = new Function("window", "document", "fetch", "console", "AbortController", "URLSearchParams", "Event", "navigator", "globalThis",
    `${readFileSync(file, "utf8")}; return window.AddressAutocomplete;`)(
    window, window.document, fetch, { log() {}, error() {} }, AbortController, URLSearchParams, window.Event, navigator, { navigator, window });
  new Library({ input: "#a", apiUrl: "https://geo.example", debounceMs: 1, ...options });
  const input = window.document.querySelector("#a");
  input.value = "Kiel";
  input.dispatchEvent(new window.Event("input"));
  await new Promise((r) => setTimeout(r, 40));
  const search = urls.find((u) => u.pathname === "/autocomplete").searchParams;
  return { asked, paths: urls.map((u) => u.pathname), near: [search.get("latitude"), search.get("longitude")] };
}

test("no bias unless asked for", async () => {
  assert.deepEqual(await biased({}, { permission: "granted" }), { asked: 0, paths: ["/autocomplete"], near: [null, null] });
});

test("gps only if already allowed, rounded; otherwise the IP position; otherwise none", async () => {
  assert.deepEqual(await biased({ bias: "auto" }, { permission: "granted" }), { asked: 1, paths: ["/autocomplete"], near: ["54.12", "9.99"] });
  assert.deepEqual(await biased({ bias: "gps ip" }, { permission: "prompt" }), { asked: 0, paths: ["/locate", "/autocomplete"], near: ["53.55", "9.99"] });
  assert.deepEqual(await biased({ bias: "gps" }, { permission: "prompt" }), { asked: 0, paths: ["/autocomplete"], near: [null, null] });
  assert.deepEqual((await biased({ bias: "ip" }, { permission: "granted", ip: false })).near, [null, null]);
});

test("a fixed position wins", async () => {
  const r = await biased({ bias: "auto", proximity: { lat: 1, lon: 2 } }, { permission: "granted" });
  assert.deepEqual(r, { asked: 0, paths: ["/autocomplete"], near: ["1", "2"] });
});
