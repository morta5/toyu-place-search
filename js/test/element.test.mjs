import { test } from "node:test";
import assert from "node:assert/strict";
import { Window } from "happy-dom";

const window = new Window({ url: "https://kunde.example/" });
for (const k of ["window", "document", "HTMLElement", "customElements", "Event", "CustomEvent", "KeyboardEvent"]) {
  globalThis[k] = k === "window" ? window : window[k];
}
const { GeoClient, GeoError, formatSuggestion } = await import("../dist/index.js");

const street = { type: "street", street_id: 1, name: "Holstenstraße", city: "Kiel", postal_code: "24103", latitude: 54.3, longitude: 10.1, distance_km: null, match_score: 1 };
const address = { ...street, type: "address", address_id: 7, house_number: "10" };
const calls = [];
let answer = () => ({ status: 200, body: [street, address] });
globalThis.fetch = async (url, init) => {
  calls.push({ url: new URL(url), init });
  const a = await answer(url, init);
  return { ok: a.status < 400, status: a.status, json: async () => a.body };
};
const wait = (ms = 30) => new Promise((r) => setTimeout(r, ms));

function mount(attrs = {}) {
  document.body.innerHTML = "";
  const el = document.createElement("geo-address-search");
  for (const [k, v] of Object.entries({ "api-url": "https://geo.example/", debounce: "5", label: "Adresse", ...attrs })) el.setAttribute(k, v);
  document.body.append(el);
  const input = el.shadowRoot.querySelector("input");
  const type = (text) => { input.value = text; input.dispatchEvent(new window.Event("input")); };
  const key = (k) => input.dispatchEvent(new window.KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
  const options = () => [...el.shadowRoot.querySelectorAll('[role="option"]')];
  return { el, input, type, key, options };
}

test("client builds the request and sends the key as header, never in the URL", async () => {
  calls.length = 0;
  const c = new GeoClient({ apiUrl: "https://geo.example/", apiKey: "geo_web_x" });
  await c.autocomplete("Holst", { city: "Kiel", near: { lat: 54.3, lon: 10.1 }, limit: 5, types: ["street", "address"] });
  const { url, init } = calls[0];
  assert.equal(url.pathname, "/autocomplete");
  assert.deepEqual(Object.fromEntries(url.searchParams), { query: "Holst", city: "Kiel", latitude: "54.3", longitude: "10.1", limit: "5", types: "street,address" });
  assert.equal(init.headers["X-API-Key"], "geo_web_x");
  assert.ok(!url.href.includes("geo_web_x"));
});

test("client validate and reverse; errors carry the status", async () => {
  calls.length = 0;
  answer = () => ({ status: 200, body: { exists: false } });
  const c = new GeoClient({ apiUrl: "https://geo.example" });
  assert.equal((await c.validate({ street: "A", houseNumber: "1", city: "Kiel" })).exists, false);
  await c.reverse(54.3, 10.1);
  assert.equal(calls[0].url.search, "?street_name=A&house_number=1&city=Kiel");
  assert.equal(calls[1].url.search, "?latitude=54.3&longitude=10.1");
  answer = () => ({ status: 429, body: {} });
  await assert.rejects(c.reverse(1, 2), (e) => e instanceof GeoError && e.status === 429);
  answer = () => ({ status: 200, body: [street, address] });
});

test("formatting", () => {
  assert.deepEqual(formatSuggestion(address), { main: "Holstenstraße 10", detail: "24103 Kiel" });
  assert.deepEqual(formatSuggestion({ type: "stop", name: "Kiel Hbf", city: "Kiel" }), { main: "Kiel Hbf", detail: "Kiel" });
});

test("is an accessible combobox", () => {
  const { el, input } = mount();
  const list = el.shadowRoot.querySelector('[role="listbox"]');
  assert.equal(input.getAttribute("role"), "combobox");
  assert.equal(input.getAttribute("aria-expanded"), "false");
  assert.equal(input.getAttribute("aria-controls"), list.id);
  assert.equal(input.getAttribute("aria-autocomplete"), "list");
  assert.equal(el.shadowRoot.querySelector("label").getAttribute("for"), input.id);
  assert.equal(el.shadowRoot.querySelector('[role="status"]').getAttribute("aria-live"), "polite");
});

test("debounces and ignores short input", async () => {
  calls.length = 0;
  const { type, options, input } = mount();
  type("H");
  await wait();
  assert.equal(calls.length, 0);
  type("Ho"); type("Hol"); type("Hols");
  await wait();
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url.searchParams.get("query"), "Hols");
  assert.equal(options().length, 2);
  assert.equal(input.getAttribute("aria-expanded"), "true");
});

test("keyboard selects, fires geo-select, Escape closes", async () => {
  const { el, type, key, input, options } = mount();
  let picked;
  el.addEventListener("geo-select", (e) => (picked = e.detail));
  type("Holsten");
  await wait();
  key("ArrowDown"); key("ArrowDown");
  assert.equal(input.getAttribute("aria-activedescendant"), options()[1].id);
  assert.equal(options()[1].getAttribute("aria-selected"), "true");
  key("Enter");
  assert.equal(picked.address_id, 7);
  assert.equal(input.value, "Holstenstraße 10, 24103 Kiel");
  assert.equal(input.getAttribute("aria-expanded"), "false");
  type("Holste");
  await wait();
  key("Escape");
  assert.equal(input.getAttribute("aria-expanded"), "false");
});

test("choosing a street asks for the house number", async () => {
  const { el, type, options, input } = mount();
  let picked;
  el.addEventListener("geo-select", (e) => (picked = e.detail));
  type("Holsten");
  await wait();
  options()[0].dispatchEvent(new window.Event("pointerdown", { cancelable: true }));
  assert.equal(picked.type, "street");
  assert.equal(input.value, "Holstenstraße , 24103 Kiel");
  assert.equal(input.selectionStart, "Holstenstraße ".length);
});

test("a late answer never overwrites a newer one; names are text, not HTML", async () => {
  const { type, options } = mount();
  answer = async (url) => {
    const q = new URL(url).searchParams.get("query");
    if (q === "alt") await wait(60);
    return { status: 200, body: [{ ...street, name: q === "alt" ? "Altstraße" : "<img src=x onerror=1>" }] };
  };
  type("alt");
  await wait(20);
  type("neu");
  await wait(90);
  assert.equal(options().length, 1);
  assert.match(options()[0].textContent, /<img src=x/);
  assert.equal(options()[0].querySelector("img"), null);
  answer = () => ({ status: 200, body: [street, address] });
});

test("errors are announced and nothing breaks", async () => {
  const { el, type, options } = mount({ lang: "en" });
  answer = () => ({ status: 503, body: {} });
  type("Holsten");
  await wait();
  assert.equal(options().length, 0);
  assert.match(el.shadowRoot.querySelector('[role="status"]').textContent, /unavailable/i);
  answer = () => ({ status: 200, body: [] });
  type("Holstenx");
  await wait();
  assert.match(el.shadowRoot.querySelector('[role="status"]').textContent, /no results/i);
});
