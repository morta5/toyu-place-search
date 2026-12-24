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
  assert.equal(formatSuggestion({ ...address, country_code: "DE" }).main, "Holstenstraße 10");
  assert.equal(formatSuggestion({ ...address, country_code: "US", name: "Main Street" }).main, "10 Main Street");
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

async function chooseStreet() {
  const m = mount();
  answer = withNumbers;
  m.picked = [];
  m.el.addEventListener("geo-select", (e) => m.picked.push(e.detail));
  m.type("Holsten");
  await wait();
  calls.length = 0;
  click(m.options()[0]);
  await wait();
  // what a browser does when a key is pressed at the cursor
  m.number = (n) => m.type(`Holstenstraße ${n}, 24103 Kiel`);
  m.rows = () => m.options().map((o) => [o.querySelector(".title").textContent, o.querySelector(".sub").textContent.replace(/\u00a0/g, " ")]);
  return m;
}

test("after a street the same input waits for the number", async () => {
  const m = await chooseStreet();
  assert.equal(m.picked.length, 0, "not finished yet");
  assert.equal(m.input.value, "Holstenstraße , 24103 Kiel");
  assert.equal(m.input.selectionStart, "Holstenstraße ".length);
  assert.deepEqual(m.rows(), [["Hausnummer eingeben", "Holstenstraße, 24103 Kiel · antippen: ohne Hausnummer"]]);
  click(m.options()[0]);
  assert.equal(m.picked[0].type, "street");
  assert.equal(m.input.value, "Holstenstraße, 24103 Kiel");
});

test("a typed number shows exactly one full address, taken with Enter", async () => {
  const m = await chooseStreet();
  m.number("10a");
  assert.deepEqual(m.rows(), [["Holstenstraße 10a", "24103 Kiel"]]);
  m.number("10 A");
  assert.deepEqual(m.rows(), [["Holstenstraße 10a", "24103 Kiel"]]);
  m.number("10");
  assert.deepEqual(m.rows(), [["Holstenstraße 10", "24103 Kiel"]]);
  m.key("Enter");
  assert.equal(m.picked[0].type, "address");
  assert.equal(m.picked[0].address_id, 12);
  assert.equal(m.input.value, "Holstenstraße 10, 24103 Kiel");
  assert.equal(panel(m.el).hidden, true);
  assert.equal(calls.length, 1, "the numbers of the street are loaded once");
});

test("the postcode of the address wins over the one of the street", async () => {
  const m = await chooseStreet();
  numbers[0].postal_code = "24105";
  const n = await chooseStreet();
  n.number("1");
  assert.deepEqual(n.rows(), [["Holstenstraße 1", "24105 Kiel"]]);
  n.key("Enter");
  assert.equal(n.picked[0].postal_code, "24105");
  assert.equal(n.input.value, "Holstenstraße 1, 24105 Kiel");
  delete numbers[0].postal_code;
});

test("an unknown number is a normal result at the nearest known one, same side first", async () => {
  numbers.forEach((n, i) => { n.latitude = 54 + i; });
  const m = await chooseStreet();
  m.number("8");
  assert.deepEqual(m.rows(), [["Holstenstraße 8", "24103 Kiel"]]);
  m.key("Enter");
  assert.equal(m.picked[0].house_number, "8");
  assert.equal(m.picked[0].approximate, true);
  assert.equal(m.picked[0].address_id, undefined);
  assert.equal(m.picked[0].latitude, 55, "number 10 is on the same side, 1 and 2 are not equally near");
  assert.equal(m.input.value, "Holstenstraße 8, 24103 Kiel");
  const n = await chooseStreet();
  n.type("Holstenstraße , 24103 Kiel2b");
  assert.equal(n.input.value, "Holstenstraße 2b, 24103 Kiel");
  n.key("Enter");
  assert.equal(n.picked[0].latitude, 57, "2b lies at 2");
});

test("a street without any known number gives the street position", async () => {
  const m = await chooseStreet();
  answer = (url) => ({ status: 200, body: new URL(url).pathname === "/house_numbers" ? [] : [street, address] });
  m.type("Holst");
  await wait();
  click(m.options()[0]);
  await wait();
  m.number("4");
  m.key("Enter");
  assert.deepEqual([m.picked[0].house_number, m.picked[0].latitude, m.picked[0].approximate], ["4", 54.3, true]);
  answer = withNumbers;
});

test("other text leaves the number entry", async () => {
  const m = await chooseStreet();
  calls.length = 0;
  m.type("Holstenstraße Lübeck");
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
  assert.equal(rows[2].querySelector(".sub").textContent.replace(/\u00a0/g, " "), "Essen & Trinken · Kieler Straße 5, 24536 Neumünster");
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

test("the countrycode attribute restricts the search", async () => {
  calls.length = 0;
  const { type } = mount({ countrycode: "at" });
  type("Holst");
  await wait();
  assert.equal(calls[0].url.searchParams.get("countrycode"), "at");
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
