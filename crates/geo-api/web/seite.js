// Reiter, Proben und Karte der Startseite. Antworten werden nur als Text eingesetzt, nie als HTML.
import { GeoClient, findPosition, formatSuggestion } from "./index.js";

const en = document.documentElement.lang === "en";
const T = en
  ? { coords: "Coordinates", found: "Address found", none: "No address found", invalid: "Address does not exist", response: "Response", error: "Address search unavailable", nolocation: "Location not available", near: "Nearby results first:", nearIp: (city) => `near ${city || "you"} (approximate, from your IP address)`, nearGps: "near your device location (GPS)", precise: "Use my exact location", off: "Turn off", isOff: "Results are not sorted by your position.", on: "Turn on", estimated: "House number not recorded, position estimated", distance: "Distance", osm: "OpenStreetMap contributors" }
  : { coords: "Koordinaten", found: "Adresse gefunden", none: "Keine Adresse gefunden", invalid: "Adresse gibt es nicht", response: "Antwort", error: "Adresssuche nicht erreichbar", nolocation: "Standort nicht verfügbar", near: "Zuerst Treffer", nearIp: (city) => `in der Nähe von ${city || "Ihnen"} (ungefähr, aus der IP)`, nearGps: "in der Nähe Ihres Standorts (GPS)", precise: "Genauen Standort verwenden", off: "Aus", isOff: "Die Treffer werden nicht nach Ihrem Standort sortiert.", on: "Einschalten", estimated: "Hausnummer nicht erfasst, Lage geschätzt", distance: "Entfernung", osm: "OpenStreetMap-Mitwirkende" };
const $ = (id) => document.getElementById(id);
const geo = new GeoClient({ apiUrl: "" });

function element(tag, text, className) {
  const e = document.createElement(tag);
  if (text) e.textContent = text;
  if (className) e.className = className;
  return e;
}

/** Ergebniskarte: Überschrift, Zeilen und die vollständige Antwort zum Aufklappen. */
function show(id, title, lines, data) {
  const parts = [element("strong", title)];
  for (const line of lines.filter(Boolean)) parts.push(element("p", line));
  if (data) {
    const details = element("details");
    details.append(element("summary", T.response), element("pre", JSON.stringify(data, null, 2)));
    parts.push(details);
  }
  $(id).replaceChildren(...parts);
}

const position = (d) => (d.latitude != null ? `${T.coords}: ${d.latitude.toFixed(6)}, ${d.longitude.toFixed(6)}` : "");
const address = (d) => [`${d.street_name ?? ""} ${d.house_number ?? ""}`.trim(), `${d.postal_code ?? ""} ${d.city ?? ""}`.trim()].filter(Boolean).join(", ");

document.querySelector("geo-address-search").addEventListener("geo-select", (e) => {
  const { main, detail } = formatSuggestion(e.detail);
  show("e-suche", main, [detail, position(e.detail)], e.detail);
});

const tabs = [...document.querySelectorAll('[role="tab"]')];
function choose(tab) {
  for (const t of tabs) {
    t.setAttribute("aria-selected", String(t === tab));
    t.tabIndex = t === tab ? 0 : -1;
    $(t.getAttribute("aria-controls")).hidden = t !== tab;
  }
  map?.invalidateSize();
}
tabs.forEach((tab, i) => {
  tab.addEventListener("click", () => choose(tab));
  tab.addEventListener("keydown", (e) => {
    const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    const next = tabs[(i + step + tabs.length) % tabs.length];
    choose(next);
    next.focus();
  });
});

async function request(id, path, values, done) {
  const query = new URLSearchParams([...values].filter(([, v]) => v !== ""));
  try {
    const response = await fetch(`${path}?${query}`);
    if (!response.ok) throw new Error(String(response.status));
    done(await response.json());
  } catch {
    show(id, T.error, []);
  }
}

// Treffer in der Nähe zuerst: GPS, falls schon erlaubt (oder auf Klick), sonst grob aus der IP, sonst gar nicht.
const search = document.querySelector("geo-address-search");
let visitor = null;

function setting(value) {
  try {
    if (value === undefined) return localStorage.getItem("geo-bias");
    localStorage.setItem("geo-bias", value);
  } catch {
    // gesperrter Speicher: die Wahl gilt bis zum Neuladen
  }
}

async function bias({ ask = false, off = setting() === "off" } = {}) {
  const found = off ? null : await findPosition({ apiUrl: location.origin, gps: true, ip: true, ask, lang: document.documentElement.lang });
  visitor = found;
  for (const [name, value] of [["lat", found?.lat], ["lon", found?.lon]]) {
    if (value === undefined) search.removeAttribute(name);
    else search.setAttribute(name, value);
  }
  const button = (text, action) => {
    const b = element("button", text, "textknopf");
    b.type = "button";
    b.addEventListener("click", action);
    return b;
  };
  const parts = [];
  if (off) {
    parts.push(T.isOff, " ", button(T.on, () => (setting("on"), bias({ off: false }))));
  } else {
    if (found) parts.push(`${T.near} ${found.source === "gps" ? T.nearGps : T.nearIp(found.city)}. `);
    if (found?.source !== "gps" && navigator.geolocation) parts.push(button(T.precise, () => bias({ ask: true, off: false })), " ");
    if (found) parts.push(button(T.off, () => (setting("off"), bias({ off: true }))));
  }
  $("naehe").replaceChildren(...parts);
}
bias();

const check = $("pruefen");
function validate() {
  const values = new FormData(check);
  values.delete("postcode"); // die Prüfung kennt keine PLZ; sie grenzt nur die Vorschläge ein
  request("e-pruefen", "/validate", values, (d) =>
    show("e-pruefen", d.exists ? `✓ ${T.found}` : `✗ ${T.invalid}`, d.exists ? [address(d), d.approximate ? T.estimated : "", position(d)] : [], d));
}
check.addEventListener("submit", (e) => {
  e.preventDefault();
  validate();
});
// Jedes Feld schlägt für sich vor, eingegrenzt durch die anderen.
new globalThis.AddressAutocomplete({
  inputs: { street: check.street_name, housenumber: check.house_number, postcode: check.postcode, city: check.city },
  apiUrl: location.origin,
  proximity: () => visitor,
  theme: matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light",
  onComplete: validate,
});

const form = $("rueck");
let map, mark;

/** Markiert die Stelle auf der Karte, sobald es eine gibt. */
function pin(at) {
  if (!map) return;
  mark?.remove();
  mark = globalThis.L.circleMarker(at, { radius: 9, color: "#b00", fillOpacity: 0.7 }).addTo(map);
  map.panTo(at);
}

function reverse() {
  const values = new FormData(form);
  const at = [Number(values.get("latitude")), Number(values.get("longitude"))];
  pin(at);
  request("e-rueck", "/reverse", values, async (d) => {
    const found = d.exists || d.street_name;
    const distance = d.distance_km != null ? `${T.distance}: ${Math.round(d.distance_km * 1000)} m` : "";
    show("e-rueck", found ? address(d) : T.none, found ? [distance, position(d)] : [], d);
  });
}
form.addEventListener("submit", (e) => {
  e.preventDefault();
  reverse();
});

function fill(lat, lon) {
  form.elements.latitude.value = lat.toFixed(6);
  form.elements.longitude.value = lon.toFixed(6);
  reverse();
}

$("standort").addEventListener("click", () => {
  if (!navigator.geolocation) return show("e-rueck", T.nolocation, []);
  navigator.geolocation.getCurrentPosition((p) => fill(p.coords.latitude, p.coords.longitude), () => show("e-rueck", T.nolocation, []));
});

// Die Karte erst auf Wunsch laden: die Kacheln kommen von openstreetmap.org
$("karte-laden").addEventListener("click", () => {
  const style = element("link");
  Object.assign(style, { rel: "stylesheet", href: "/web/leaflet.css" });
  const script = element("script");
  script.src = "/web/leaflet.js";
  script.addEventListener("load", () => {
    const box = element("div", "", "karte");
    $("karte").replaceChildren(box);
    const lat = Number(form.elements.latitude.value) || 54.32;
    const lon = Number(form.elements.longitude.value) || 10.13;
    map = globalThis.L.map(box).setView([lat, lon], 13);
    globalThis.L.tileLayer("https://tile.openstreetmap.org/{z}/{x}/{y}.png", {
      maxZoom: 19,
      referrerPolicy: "origin",
      attribution: `© <a href="https://www.openstreetmap.org/copyright">${T.osm}</a>`,
    }).addTo(map);
    if (form.elements.latitude.value && form.elements.longitude.value) pin([lat, lon]);
    map.on("click", (e) => fill(e.latlng.lat, e.latlng.wrap().lng));
  });
  document.head.append(style, script);
});
