import { test } from "node:test";
import assert from "node:assert/strict";
import { Window } from "happy-dom";

const window = new Window({ url: "https://kunde.example/" });
for (const k of ["window", "document", "HTMLElement", "customElements", "Event", "CustomEvent", "KeyboardEvent", "MouseEvent", "FocusEvent"]) {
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

const numbers = [{ house_number: "1", address_id: 11, latitude: 54, longitude: 10 }, { house_number: "10", address_id: 12, latitude: 54, longitude: 10 }, { house_number: "10a", address_id: 13, latitude: 54, longitude: 10 }, { house_number: "2", address_id: 14, latitude: 54, longitude: 10 }];
const withNumbers = (url) => ({ status: 200, body: new URL(url).pathname === "/house_numbers" ? numbers : [street, address] });
const click = (e) => e.dispatchEvent(new window.MouseEvent("click", { bubbles: true, cancelable: true }));
const panel = (el) => el.shadowRoot.querySelector(".panel");

test("choosing a street offers its house numbers, filtered while typing", async () => {
  const { el, type, key, options, input } = mount();
  answer = withNumbers;
  let picked;
  el.addEventListener("geo-select", (e) => (picked = e.detail));
  calls.length = 0;
  type("Holsten");
  await wait();
  click(options()[0]);
  await wait();
  assert.equal(picked, undefined, "not finished yet");
  assert.equal(input.value, "Holstenstraße ");
  assert.equal(calls[1].url.pathname, "/house_numbers");
  assert.deepEqual(Object.fromEntries(calls[1].url.searchParams), { street_id: "1", street: "Holstenstraße" });
  assert.equal(options().length, 5, "without number + four numbers");
  type("Holstenstraße 10");
  assert.deepEqual(options().slice(1).map((o) => o.textContent), ["10", "10a"]);
  assert.equal(calls.length, 2, "filtering needs no request");
  key("Enter");
  assert.equal(picked.type, "address");
  assert.equal(picked.address_id, 12);
  assert.equal(picked.house_number, "10");
  assert.equal(input.value, "Holstenstraße 10, 24103 Kiel");
  assert.equal(panel(el).hidden, true);
});

test("a street can be taken without number; other text leaves the number step", async () => {
  const { el, type, options } = mount();
  answer = withNumbers;
  let picked;
  el.addEventListener("geo-select", (e) => (picked = e.detail));
  type("Holsten");
  await wait();
  click(options()[0]);
  await wait();
  click(options()[0]);
  assert.equal(picked.type, "street");
  type("Holsten");
  await wait();
  click(options()[0]);
  await wait();
  calls.length = 0;
  type("Holstenstraße Kiel");
  await wait();
  assert.equal(calls[0].url.pathname, "/autocomplete");
});

test("scrolling the list neither chooses nor closes it", async () => {
  const { el, type, options, input } = mount();
  answer = () => ({ status: 200, body: [street, address] });
  let picked;
  el.addEventListener("geo-select", (e) => (picked = e.detail));
  type("Holsten");
  await wait();
  // a finger that starts to drag
  options()[1].dispatchEvent(new window.Event("pointerdown", { bubbles: true, composed: true, cancelable: true }));
  options()[1].dispatchEvent(new window.Event("touchstart", { bubbles: true }));
  assert.equal(picked, undefined);
  // mouse on the scroll bar: the input keeps the focus
  const down = new window.MouseEvent("mousedown", { bubbles: true, cancelable: true });
  panel(el).dispatchEvent(down);
  assert.equal(down.defaultPrevented, true);
  // the phone keyboard is put away
  input.dispatchEvent(new window.FocusEvent("blur"));
  assert.equal(panel(el).hidden, false);
  // a tap elsewhere closes it, focus shows it again
  document.body.dispatchEvent(new window.Event("pointerdown", { bubbles: true, composed: true }));
  assert.equal(panel(el).hidden, true);
  input.dispatchEvent(new window.FocusEvent("focus"));
  assert.equal(panel(el).hidden, false);
});

test("rows show an icon by kind, a subtitle and the typed words marked; duplicates once", async () => {
  const { type, options } = mount();
  const stop = { type: "stop", stop_id: "1", name: "Kieler Straße", city: "Neumünster", latitude: 54, longitude: 10, distance_km: 0.25 };
  const poi = { type: "poi", poi_id: 3, name: "Kieler Eck", category: "essen_trinken", address: "Kieler Straße 5", city: "Neumünster", postal_code: "24536", latitude: 54, longitude: 10 };
  answer = () => ({ status: 200, body: [street, stop, poi, { ...poi, poi_id: 4 }] });
  type("Kiel");
  await wait();
  const rows = options();
  assert.equal(rows.length, 3);
  assert.deepEqual(rows.map((r) => r.querySelector("[data-icon]").dataset.icon), ["route", "stop", "restaurant"]);
  assert.equal(rows[1].querySelector(".sub").textContent, "Haltestelle · Neumünster");
  assert.equal(rows[1].querySelector(".side").textContent, "250 m");
  assert.equal(rows[2].querySelector(".sub").textContent, "Essen & Trinken · Kieler Straße 5, 24536 Neumünster");
  assert.deepEqual([...rows[1].querySelectorAll("mark")].map((m) => m.textContent), ["Kiel"]);
  answer = () => ({ status: 200, body: [street, address] });
});

test("clear button, loading, empty and error with retry", async () => {
  const { el, type, input } = mount();
  const clear = el.shadowRoot.querySelector(".clear");
  const message = () => el.shadowRoot.querySelector(".message");
  assert.equal(clear.hidden, true);
  answer = async () => { await wait(40); return { status: 200, body: [] }; };
  type("Holsten");
  await wait(20);
  assert.equal(message().textContent, "Suche …");
  await wait(60);
  assert.equal(message().textContent, "Keine Treffer");
  assert.equal(panel(el).hidden, false);
  answer = () => ({ status: 503, body: {} });
  type("Holstens");
  await wait();
  assert.match(message().textContent, /nicht erreichbar/);
  answer = () => ({ status: 200, body: [street] });
  click(message().querySelector("button"));
  await wait();
  assert.equal(el.shadowRoot.querySelectorAll('[role="option"]').length, 1);
  click(clear);
  assert.equal(input.value, "");
  assert.equal(panel(el).hidden, true);
  answer = () => ({ status: 200, body: [street, address] });
});

test("separate form fields are filled", async () => {
  const { el, type, options } = mount({ "target-street": "#s", "target-house-number": "#h", "target-postcode": "#p", "target-city": "#c" });
  for (const id of ["s", "h", "p", "c"]) { const i = document.createElement("input"); i.id = id; document.body.append(i); }
  type("Holsten");
  await wait();
  click(options()[1]);
  assert.deepEqual(["s", "h", "p", "c"].map((id) => document.getElementById(id).value), ["Holstenstraße", "10", "24103", "Kiel"]);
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
  assert.match(el.shadowRoot.querySelector(".message").textContent, /unavailable/i);
  answer = () => ({ status: 200, body: [] });
  type("Holstenx");
  await wait();
  assert.match(el.shadowRoot.querySelector('[role="status"]').textContent, /no results/i);
});

test("the list is no taller than the room below it, so its end can be scrolled to", async () => {
  const { el, type } = mount();
  const list = el.shadowRoot.querySelector("ul");
  list.getBoundingClientRect = () => ({ top: 500 });
  window.innerHeight = 800;
  type("Holsten");
  await wait();
  assert.equal(list.style.maxHeight, "292px");
  list.getBoundingClientRect = () => ({ top: 790 });
  type("Holstens");
  await wait();
  assert.equal(list.style.maxHeight, "168px", "never unusably small");
});
