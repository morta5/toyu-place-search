/**
 * Address Autocomplete Library (toyu place search) - https://github.com/morta5/toyu-place-search
 * Generated from js/src: do not edit.
 * @author Farshid Hakimy
 * @license AGPL-3.0-only
 */
var AddressAutocomplete = (function () {
"use strict";
/** Material Symbols Rounded (Google, Apache-2.0), view box 0 -960 960 960. */
const ICONS = {
    location_on: "M480-159q133-121 196.5-219.5T740-552q0-118-75.5-193T480-820q-109 0-184.5 75T220-552q0 75 65 173.5T480-159Zm-21.5 55.5Q448-107 440-115q-42-38-91-87.5T258-309q-42-57-70-119t-28-124q0-150 96.5-239T480-880q127 0 223.5 89T800-552q0 62-28 124t-70 119q-42 57-91 106.5T520-115q-8 8-18.5 11.5T480-100q-11 0-21.5-3.5ZM480-560Zm49.5 49.5Q550-531 550-560t-20.5-49.5Q509-630 480-630t-49.5 20.5Q410-589 410-560t20.5 49.5Q451-490 480-490t49.5-20.5Z",
    directions_bus: "M302-202v39q0 18-12.5 30.5T259-120q-18 0-30.5-12.5T216-163v-68q-29-16-42.5-46T160-341v-397q0-74 76.5-108T481-880q166 0 242.5 34T800-738v397q0 34-13.5 64T744-231v68q0 18-12.5 30.5T701-120q-18 0-30.5-12.5T658-163v-39H302Zm179-562h259-520 261Zm177 293H220h520-82Zm-438-60h520v-173H220v173Zm145 203q16-16 16-39t-16-39q-16-16-39-16t-39 16q-16 16-16 39t16 39q16 16 39 16t39-16Zm308 0q16-16 16-39t-16-39q-16-16-39-16t-39 16q-16 16-16 39t16 39q16 16 39 16t39-16ZM220-764h520q-24-26-92-41t-167-15q-118 0-181 13.5T220-764Zm82 502h356q35 0 58.5-27t23.5-62v-120H220v120q0 35 23.5 62t58.5 27Z",
    restaurant: "M285-600v-250q0-12.75 8.68-21.38 8.67-8.62 21.5-8.62 12.82 0 21.32 8.62 8.5 8.63 8.5 21.38v250h65v-250q0-12.75 8.68-21.38 8.67-8.62 21.5-8.62 12.82 0 21.32 8.62 8.5 8.63 8.5 21.38v249.73q0 58.27-36.5 99.77Q397-459 345-448v338q0 12.75-8.68 21.37-8.67 8.63-21.5 8.63-12.82 0-21.32-8.63Q285-97.25 285-110v-338q-52-11-88.5-52.5T160-600.27V-850q0-12.75 8.68-21.38 8.67-8.62 21.5-8.62 12.82 0 21.32 8.62 8.5 8.63 8.5 21.38v250h65Zm415 200h-85q-12.75 0-21.37-8.63Q585-417.25 585-430v-275q0-69 42.5-122t98.5-53q14 0 24 10.13T760-846v736q0 12.75-8.68 21.37-8.67 8.63-21.5 8.63-12.82 0-21.32-8.63Q700-97.25 700-110v-290Z",
    shopping_basket: "M206-120q-20 0-36.5-12T148-164L38-562q-4-14 5-26t24-12h202l185-270q5-6 11-9.5t14-3.5q8 0 14 3.5t11 9.5l184 270h206q15 0 24 12t5 26L812-164q-5 20-21.5 32T754-120H206Zm0-60h548l101-360H106l100 360Zm316.5-137.5Q540-335 540-360t-17.5-42.5Q505-420 480-420t-42.5 17.5Q420-385 420-360t17.5 42.5Q455-300 480-300t42.5-17.5ZM342-600h273L479-800 342-600Zm139 240Z",
    luggage: "M260-120q-24.75 0-42.37-17.63Q200-155.25 200-180v-480q0-24.75 17.63-42.38Q235.25-720 260-720h105v-100q0-24.75 17.63-42.38Q400.25-880 425-880h110q24.75 0 42.38 17.62Q595-844.75 595-820v100h105q24.75 0 42.38 17.62Q760-684.75 760-660v480q0 24.75-17.62 42.37Q724.75-120 700-120q0 17-11.5 28.5T660-80q-17 0-28.5-11.5T620-120H340q0 17-11.5 28.5T300-80q-17 0-28.5-11.5T260-120Zm0-60h440v-480H260v480Zm113.5-411.38Q365-582.75 365-570v300q0 12.75 8.68 21.37 8.67 8.63 21.5 8.63 12.82 0 21.32-8.63 8.5-8.62 8.5-21.37v-300q0-12.75-8.68-21.38-8.67-8.62-21.5-8.62-12.82 0-21.32 8.62Zm170 0Q535-582.75 535-570v300q0 12.75 8.68 21.37 8.67 8.63 21.5 8.63 12.82 0 21.32-8.63 8.5-8.62 8.5-21.37v-300q0-12.75-8.68-21.38-8.67-8.62-21.5-8.62-12.82 0-21.32 8.62ZM425-720h110v-100H425v100Zm55 300Z",
    search: "M378-329q-108.16 0-183.08-75Q120-479 120-585t75-181q75-75 181.5-75t181 75Q632-691 632-584.85 632-542 618-502q-14 40-42 75l242 240q9 8.56 9 21.78T818-143q-9 9-22.22 9-13.22 0-21.78-9L533-384q-30 26-69.96 40.5Q423.08-329 378-329Zm-1-60q81.25 0 138.13-57.5Q572-504 572-585t-56.87-138.5Q458.25-781 377-781q-82.08 0-139.54 57.5Q180-666 180-585t57.46 138.5Q294.92-389 377-389Z",
    close: "M480-438 270-228q-9 9-21 9t-21-9q-9-9-9-21t9-21l210-210-210-210q-9-9-9-21t9-21q9-9 21-9t21 9l210 210 210-210q9-9 21-9t21 9q9 9 9 21t-9 21L522-480l210 210q9 9 9 21t-9 21q-9 9-21 9t-21-9L480-438Z",
    route: "M245-165.53Q200-211.06 200-275v-349q-35-13-57.5-41.26-22.5-28.27-22.5-64.41Q120-776 152.5-808t78-32q45.5 0 77.5 32.14t32 78.05q0 35.81-22.5 64.31T260-624v349q0 39.19 27.5 67.09Q315-180 355.5-180t67.5-27.91q27-27.9 27-67.09v-410q0-65 45-110t110-45q65 0 110 45t45 110v349q35 13 57.5 41.36Q840-266.27 840-230q0 45-32.08 77.5Q775.83-120 730-120q-45 0-77.5-32.5T620-230q0-36.3 22.5-65.15Q665-324 700-336v-349q0-40-27.5-67.5T605-780q-40 0-67.5 27.5T510-685v410q0 63.94-45 109.47T355-120q-65 0-110-45.53ZM230.5-680q20.5 0 35-15t14.5-35.5q0-20.5-14.37-35Q251.25-780 230-780q-20 0-35 14.37-15 14.38-15 35.63 0 20 15 35t35.5 15Zm500 500q20.5 0 35-15t14.5-35.5q0-20.5-14.37-35Q751.25-280 730-280q-20 0-35 14.37-15 14.38-15 35.63 0 20 15 35t35.5 15ZM230-730Zm500 500Z",
    train: "M160-340v-380q0-41 19-71.5t58.5-50q39.5-19.5 100-29T480-880q86 0 146.5 9t99 28.5Q764-823 782-793t18 73v380q0 59-40.5 99.5T660-200l26 26q15 15 7 34.5T663-120q-6 0-11.5-2t-10.5-7l-71-71H390l-71 71q-5 5-10.5 7t-11.5 2q-21 0-29.5-19.5T274-174l26-26q-59 0-99.5-40.5T160-340Zm320-480q-120 0-173 15.5T231-760h501q-18-27-76.5-43.5T480-820ZM220-545h234v-155H220v155Zm440 60H220h520-80Zm-146-60h226v-155H514v155ZM374-331q16-16 16-39t-16-39q-16-16-39-16t-39 16q-16 16-16 39t16 39q16 16 39 16t39-16Zm290 0q16-16 16-39t-16-39q-16-16-39-16t-39 16q-16 16-16 39t16 39q16 16 39 16t39-16Zm-364 76h360q34 0 57-25t23-60v-145H220v145q0 35 23 60t57 25Zm180-505h252-501 249Z",
};
/** toyu logo at twice the shown height, as data URI: no request to another host. Generated from web/logo*.png. */
const LOGO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAD8AAAAcCAMAAADhuZd1AAAAYFBMVEUAAAD9AAABAAD//f0AAAACAAADAAABAACTAAADAAACAAD+Fhb/Rkb/6OgpAABIAADQAAD/Ojr+dXWpAAD+Jib/tLT/x8f/VVX/iIj/qalnAAD/ZGT/1dVVAAD/kpIAAACuP3a6AAAAIHRSTlMB/vv/zzFNrftvjv////78/f///P////////z//wP/AOzaOqwAAAGOSURBVHjatVXbloIwDOwduSuCoO76/59pLm2lirvIns0Dth4mnZmkQQgf364wCiLLxZbICdw0+Czsp2gL6Ha3lxDHC5L4LIMDNIE5ds1nGQC+k7Isy5jhCBlW+2AJ3tV1Xc04KGVWUjAIl53WeoaX+xaMXMe+hdfLCfAjK+irAy6O6ygYBdaVXwDXpOCKy/qMGdqHC4XiNRTK8EOIDP4Lx2uOSk5+VffsQhZNwqWjH4/HloHEqF5OJ8AMt/6A2DNtyIUmaKCXiYZL8ETf+3eQcmAbB95BXBAgZkglErxSMuIrWdZan2A3wq6LlXReQCFYRYJvErwnjjKm0EzsgcG7RSR+wZ+X8Yhl+pv4kwDFPfXOvzEa9+ofv66UjbVI6ievWPOhetTvlNaPBdC51Dgmo3y+f6BpqWs6eVvunyCg8Bc2hIgCRpCur7F/+7R/w7H2QSUvCB8IgOlV/+P9yTx9ImOf7u9zvN5fp5aHCs+Pp3iZHza6/2Z+zWNhfhE+3z4/rTGZ+6f5/efvx/bv1x1+hxODNlsS+gAAAABJRU5ErkJggg==";
const LOGO_DARK = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAD8AAAAcCAMAAADhuZd1AAAAYFBMVEX/ra3/QkL/1NT/zs7/qqoAAAD9AQH//v7//v4DAAD//v7/+/v/+vr//PzNAAC0AAD/+/uNAAD/+/tOAAD+ZWX/19cyAAD/W1v+urr/6OhzAAD9Jib/NDT+eHj/GBj/l5fWiaucAAAAIHRSTlP7/Qb+AwD++wX/zzFNrf//b/+O//z+//v8/v/9/fv+/HwWfD8AAAHMSURBVHjanVUJcsMgDKQHIGPj206cpM3/f1kd4LtTUk0m4ExW2tVlpckAP0XrLJqv6QF0oimBQ03gaRjIRZune1AMzxF97e/GmO+354Qkkj0ogheIfpjZ+o/gIQnP8C+zsQvqwDwkUFBI3tremCbLsmrx8GWtW1MAEGd8hgc6FIDj6Du8uStMJPypQSH7K/3/tuDLqmQRE1EIGmAVc31X785S6saMDT00fO2oFkihlubQraU7kbVOvrT2+JsK4bOIv4VbRhx6LARp4CRZrynVeAQ8tYxq7YXpU9TuVpYcfAwMzGMQDRzYAhCNYoN39s6iGwnZiYguEDDmSQAQAYy0AGu8ncyMr1jHiE8Vnk3oJnbAAlpg+lv8sMcTcZJxi81EEA7qayIB/8JrwjL9GB9e4S8CSEMsIhzztyRunz8tKLQ83GL8UD/GZ1211G9c1Y+HnARQXODGcZ79xf5hxcT5tH9kSUT63EXBYv+KZNIc+rdc969MgBf6kUpNLTHPzzI3p/ND5iVtvO/yHLbzu7f9/AIUMkJh34aveX/sbLc/YvlyvYyzxE/bXwFfH/ZJ4v6kFe18cVxHL+xvONvIv70/Pg/o83Ws0t9fp6v0B9qZN1LXhdrvAAAAAElFTkSuQmCC";
/** Client for the address endpoints of geo-dienst. No dependencies; uses the platform `fetch`. */
class GeoError extends Error {
    status;
    constructor(status) {
        super(`geo service answered ${status}`);
        this.status = status;
        this.name = "GeoError";
    }
}
class GeoClient {
    options;
    constructor(options) {
        this.options = options;
    }
    autocomplete(query, o = {}) {
        return this.get("/autocomplete", { query, city: o.city, latitude: o.near?.lat, longitude: o.near?.lon, limit: o.limit, types: o.types?.join(","), countrycode: o.countryCode }, o.signal);
    }
    validate(a, signal) {
        return this.get("/validate", { street_name: a.street, house_number: a.houseNumber, city: a.city }, signal);
    }
    reverse(lat, lon, signal) {
        return this.get("/reverse", { latitude: lat, longitude: lon }, signal);
    }
    /** All house numbers of a street returned by `autocomplete`, naturally sorted. */
    houseNumbers(street, signal) {
        return this.get("/house_numbers", { street_id: street.street_id, street: street.name }, signal);
    }
    async get(path, params, signal) {
        const query = new URLSearchParams();
        for (const [k, v] of Object.entries(params))
            if (v !== undefined && v !== "")
                query.set(k, String(v));
        const headers = this.options.apiKey ? { "X-API-Key": this.options.apiKey } : {};
        const response = await fetch(`${this.options.apiUrl.replace(/\/+$/, "")}${path}?${query}`, { headers, signal });
        if (!response.ok)
            throw new GeoError(response.status);
        return (await response.json());
    }
}
/** Countries that write the house number before the street. */
const NUMBER_FIRST = new Set(["AU", "CA", "FR", "GB", "IE", "IN", "LU", "MC", "NZ", "US"]);
function formatSuggestion(s) {
    return {
        main: s.type !== "address" || !s.house_number
            ? s.name
            : NUMBER_FIRST.has(s.country_code ?? "")
                ? `${s.house_number} ${s.name}`
                : `${s.name} ${s.house_number}`,
        detail: [s.type === "poi" ? s.address : undefined, [s.postal_code, s.city].filter(Boolean).join(" ")].filter(Boolean).join(", "),
    };
}
/** `"gps,ip"`, `"auto"` (both), `"gps"` or `"ip"`, as used by the `bias` attribute and option. */
function biasSources(value) {
    const words = (value ?? "").toLowerCase().split(/[\s,]+/);
    const auto = words.includes("auto");
    return { gps: auto || words.includes("gps"), ip: auto || words.includes("ip") };
}
const rounded = (v) => Math.round(v * 100) / 100;
async function fromGps(ask) {
    const nav = globalThis.navigator;
    if (!nav?.geolocation)
        return null;
    if (!ask) {
        const state = await nav.permissions?.query({ name: "geolocation" }).then((p) => p.state, () => null);
        if (state !== "granted")
            return null;
    }
    return new Promise((resolve) => nav.geolocation.getCurrentPosition((p) => resolve({ lat: rounded(p.coords.latitude), lon: rounded(p.coords.longitude), source: "gps" }), () => resolve(null), { maximumAge: 600_000, timeout: 8000 }));
}
async function fromIp(apiUrl, lang) {
    try {
        const response = await fetch(`${apiUrl.replace(/\/+$/, "")}/locate?lang=${lang.startsWith("en") ? "en" : "de"}`);
        if (!response.ok)
            return null;
        const found = await response.json();
        if (found?.source !== "ip")
            return null;
        return { lat: rounded(found.latitude), lon: rounded(found.longitude), source: "ip", city: found.city };
    }
    catch {
        return null;
    }
}
async function findPosition(o) {
    if (o.gps) {
        const gps = await fromGps(o.ask === true);
        if (gps)
            return gps;
    }
    return o.ip ? fromIp(o.apiUrl, o.lang ?? "de") : null;
}
/** What a house number may look like while it is typed: `12`, `12a`, `12 a`, `12-14`, `12/1`. */
const NUMBER = /^\d{0,5}\s?[a-zA-Z]?(\s?[-/]\s?\d{0,5}[a-zA-Z]?)?$/;
function svg(name) {
    const ns = "http://www.w3.org/2000/svg";
    const element = document.createElementNS(ns, "svg");
    element.setAttribute("viewBox", "0 -960 960 960");
    element.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(ns, "path");
    path.setAttribute("d", ICONS[name]);
    element.append(path);
    return element;
}
function el(tag, className, ...children) {
    const e = document.createElement(tag);
    if (className)
        e.className = className;
    e.append(...children);
    return e;
}
/** `text` with every typed word marked where a word of the text starts with it. Text stays text, never HTML. */
function marked(text, query) {
    const words = query.toLowerCase().split(/[\s,]+/).filter(Boolean);
    const lower = text.toLowerCase();
    const out = [];
    let done = 0;
    for (let i = 0; i < text.length; i++) {
        if (i < done || (i > 0 && /[\p{L}\p{N}]/u.test(text[i - 1])))
            continue;
        const length = Math.max(0, ...words.filter((w) => lower.startsWith(w, i)).map((w) => w.length));
        if (!length)
            continue;
        if (i > done)
            out.push(text.slice(done, i));
        out.push(el("mark", "", text.slice(i, i + length)));
        done = i + length;
    }
    if (done < text.length)
        out.push(text.slice(done));
    return out;
}
const CATEGORY_ICON = {
    essen_trinken: "restaurant", einkaufen: "shopping_basket", unterkunft: "luggage", verkehr: "directions_bus",
};
/** The known number, or the typed one at the position of the nearest known number (same side of the street first). */
function place(typed, numbers, street) {
    const plain = (n) => n.replace(/\s+/g, "").toLowerCase();
    const known = numbers.find((n) => plain(n.house_number) === plain(typed));
    if (known)
        return known;
    const wanted = parseInt(typed, 10);
    let near;
    let best = Infinity;
    for (const n of numbers) {
        const distance = Math.abs(parseInt(n.house_number, 10) - wanted);
        // every number of the other side ranks behind every number of this side
        const rank = (distance % 2) * 1e6 + distance;
        if (rank < best)
            [best, near] = [rank, n];
    }
    const { latitude, longitude, postal_code } = near ?? street;
    return { house_number: typed, latitude, longitude, postal_code, approximate: true };
}
const SITE = "https://geo-search.toyumobility.de";
const SOURCES = [
    ["OpenStreetMap", "https://www.openstreetmap.org/copyright"],
    ["Esri Deutschland (CC BY 4.0)", "https://arcg.is/0nXTyK"],
    ["DELFI e.V.", "https://www.opendata-oepnv.de"],
];
function link(href, ...children) {
    const a = document.createElement("a");
    a.href = href;
    a.target = "_blank";
    a.rel = "noopener";
    a.append(...children);
    return a;
}
/** "powered by <toyu logo>, with data from …"; the logo leads to the page of the service. */
function attribution(dark) {
    const image = document.createElement("img");
    image.src = dark === true ? LOGO_DARK : LOGO;
    image.alt = "toyu";
    image.height = 14;
    const logo = dark === "auto" ? el("picture", "", source(LOGO_DARK), image) : image;
    const home = link(SITE, logo);
    home.setAttribute("aria-label", "toyu place search");
    const sources = SOURCES.flatMap(([name, href], i) => [i ? ", " : "", link(href, name)]);
    return el("div", "address-autocomplete-attribution", "powered by ", home, ", with data from ", ...sources);
}
function source(src) {
    const e = document.createElement("source");
    e.media = "(prefers-color-scheme: dark)";
    e.srcset = src;
    return e;
}
/**
 * `AddressAutocomplete`: the class of the old library (same options, callbacks, form filling and CSS class names) with the
 * behaviour of `<geo-address-search>`. With separate fields (`inputs`) every field has its own suggestions, narrowed by
 * the others. Built into the classic script served as `/static/address-autocomplete.js`.
 * Never writes what a user types to the console.
 */
const STYLE = `
.address-autocomplete-suggestions{position:absolute;z-index:10000;max-height:400px;overflow-y:auto;overscroll-behavior:contain;
  -webkit-overflow-scrolling:touch;touch-action:pan-y;box-sizing:border-box;border:1px solid #d9d9de;border-radius:14px;background:#fff;
  color:#1f1f24;box-shadow:0 10px 30px rgb(0 0 0/.22);font:14px/1.3 -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Arial,sans-serif;text-align:start}
.address-autocomplete-item{display:flex;align-items:center;gap:.75rem;min-height:3rem;padding:.45rem .75rem;box-sizing:border-box;cursor:pointer;
  -webkit-tap-highlight-color:transparent;user-select:none}
.address-autocomplete-item+.address-autocomplete-item{border-top:1px solid #ececf0}
.address-autocomplete-item:hover,.address-autocomplete-item.selected{background:#f7e6e6}
.address-autocomplete-icon{width:2.5rem;height:2.5rem;border-radius:50%;background:#efeff2;flex:none;display:flex;align-items:center;justify-content:center;font-weight:800}
.address-autocomplete-icon svg{width:1.35rem;height:1.35rem;fill:currentColor}
.address-autocomplete-icon-stop{background:#FFE600;color:#006B3C;border:2px solid #006B3C;box-sizing:border-box}
.address-autocomplete-texts{flex:1;min-width:0}
.address-autocomplete-primary{font-size:15px;font-weight:600;overflow-wrap:anywhere}
.address-autocomplete-primary mark{background:none;color:inherit;font-weight:800;text-decoration:underline 2px #D17F7F;text-underline-offset:2px}
.address-autocomplete-secondary{font-size:13px;color:#66666e;overflow-wrap:anywhere}
.address-autocomplete-meta,.address-autocomplete-hint{flex:none;font-size:12px;color:#66666e;white-space:nowrap}
.address-autocomplete-hint{border:1px solid #D17F7F;border-radius:2rem;padding:.2rem .6rem;color:inherit}
.address-autocomplete-loading,.address-autocomplete-empty,.address-autocomplete-error{padding:14px 16px;color:#66666e}
.address-autocomplete-attribution{position:sticky;bottom:0;padding:6px 12px;font-size:11px;line-height:1.6;color:#66666e;background:#fafafa;border-top:1px solid #ececf0}
.address-autocomplete-attribution a{color:inherit;text-decoration:none}
.address-autocomplete-attribution a:hover{text-decoration:underline}
.address-autocomplete-attribution img{vertical-align:text-bottom;display:inline;margin:0}
.address-autocomplete-theme-dark{background:#2d2d30;color:#eaeaec;border-color:#46464b}
.address-autocomplete-theme-dark .address-autocomplete-item+.address-autocomplete-item{border-top-color:#46464b}
.address-autocomplete-theme-dark .address-autocomplete-item:hover,.address-autocomplete-theme-dark .address-autocomplete-item.selected{background:#4a3838}
.address-autocomplete-theme-dark .address-autocomplete-icon:not(.address-autocomplete-icon-stop){background:#47474d}
.address-autocomplete-theme-dark .address-autocomplete-secondary,.address-autocomplete-theme-dark .address-autocomplete-meta,
.address-autocomplete-theme-dark .address-autocomplete-loading,.address-autocomplete-theme-dark .address-autocomplete-empty{color:#a9a9b0}
.address-autocomplete-theme-dark .address-autocomplete-attribution{background:#27272a;border-top-color:#46464b;color:#a9a9b0}
@media (pointer:coarse){.address-autocomplete-item{min-height:3.25rem}}
`;
const FAILED = "Fehler beim Laden der Vorschläge";
const LOADING = "Lade Vorschläge …";
class AddressAutocomplete {
    apiUrl;
    validateOnComplete;
    onComplete;
    onValidate;
    onVerificationSuccess;
    debounceMs;
    minChars;
    maxSuggestions;
    proximity;
    bias;
    lookup;
    found = null;
    defaultCity;
    theme;
    appendHousenumber;
    includePois;
    includeStops;
    mode;
    input = null;
    inputs = { street: null, housenumber: null, postcode: null, city: null };
    suggestions = [];
    selectedIndex = -1;
    isOpen = false;
    /** Set while the house number of a street is typed. */
    verificationMode = false;
    pendingVerificationAddress = null;
    lastSelectedAddress = null;
    suggestionBox;
    timer;
    request;
    validationRequest;
    /** Address already reported to the callbacks; it is not reported twice. */
    reported = "";
    /** What we wrote into postcode and city: it must not narrow the search for another street. */
    filled = {};
    /** The field the list belongs to. */
    active = null;
    pointerInBox = false;
    unbind = [];
    constructor(options = {}) {
        if (!options.input && !options.inputs)
            throw new Error('Either "input" or "inputs" must be provided');
        if (!options.apiUrl)
            throw new Error("API URL is required");
        this.apiUrl = options.apiUrl.replace(/\/$/, "");
        this.validateOnComplete = options.validateOnComplete !== false;
        this.onComplete = options.onComplete || null;
        this.onValidate = options.onValidate || null;
        this.onVerificationSuccess = options.onVerificationSuccess || null;
        this.debounceMs = options.debounceMs || 300;
        this.minChars = options.minChars || 2;
        this.maxSuggestions = options.maxSuggestions || 10;
        this.proximity = options.proximity || null;
        this.bias = options.bias || null;
        this.defaultCity = options.defaultCity || null;
        this.theme = options.theme || "light";
        this.appendHousenumber = options.appendHousenumber !== false;
        this.includePois = options.includePois === true;
        this.includeStops = options.includeStops === true;
        this.mode = options.input ? "single" : "multi";
        const find = (e) => (typeof e === "string" ? document.querySelector(e) : e) || null;
        if (this.mode === "single") {
            this.input = find(options.input);
            if (!this.input)
                throw new Error("Input element not found");
        }
        else {
            for (const field of Object.keys(this.inputs))
                this.inputs[field] = find(options.inputs[field]);
        }
        this.suggestionBox = el("div", "");
        this.setTheme();
        this.suggestionBox.style.display = "none";
        this.suggestionBox.setAttribute("role", "listbox");
        document.body.appendChild(this.suggestionBox);
        this.attach();
        this.injectStyles();
    }
    get fields() {
        return (this.mode === "single" ? [this.input] : Object.values(this.inputs)).filter(Boolean);
    }
    get streetInput() {
        return this.mode === "single" ? this.input : this.inputs.street;
    }
    on(target, type, listener, capture = false) {
        if (!target)
            return;
        target.addEventListener(type, listener, capture);
        this.unbind.push(() => target.removeEventListener(type, listener, capture));
    }
    attach() {
        for (const input of this.fields) {
            // the browser's own list of earlier entries would cover ours
            input.setAttribute("autocomplete", "off");
            this.on(input, "input", () => this.typed(input));
            this.on(input, "keydown", (e) => this.key(e));
            this.on(input, "focus", () => this.focused(input));
            this.on(input, "blur", () => this.left(input));
        }
        this.on(document, "pointerdown", (e) => {
            this.pointerInBox = this.suggestionBox.contains(e.target);
            if (!this.pointerInBox && !this.fields.includes(e.target))
                this.close();
        });
        // Keep the focus (and the keyboard) in the input while the list or its scroll bar is used with a mouse
        this.on(this.suggestionBox, "mousedown", (e) => e.preventDefault());
        // `click`, not `touchstart`: a finger that scrolls the list must not choose anything
        this.on(this.suggestionBox, "click", (e) => {
            const item = e.target.closest(".address-autocomplete-item");
            if (item)
                this.selectSuggestion(Number(item.dataset.index));
        });
        const place = () => this.isOpen && this.position();
        this.on(globalThis.window, "scroll", place, true);
        this.on(globalThis.window, "resize", place);
        this.on(globalThis.window?.visualViewport, "resize", place);
    }
    focused(input) {
        // a list belongs to the field it was made for
        if (this.mode === "multi" && this.active && this.active !== input)
            return this.close();
        this.open();
    }
    near() {
        const value = typeof this.proximity === "function" ? this.proximity() : this.proximity;
        return value && typeof value === "object" ? value : this.found;
    }
    async locate() {
        if (!this.bias || this.proximity)
            return;
        this.lookup ??= findPosition({ apiUrl: this.apiUrl, ...biasSources(this.bias) });
        this.found = await this.lookup;
    }
    url(path, params) {
        const query = new URLSearchParams(params);
        const near = this.near();
        if (near?.lat)
            query.append("latitude", String(near.lat));
        if (near?.lon)
            query.append("longitude", String(near.lon));
        return `${this.apiUrl}${path}?${query}`;
    }
    value(field) {
        return this.inputs[field]?.value.trim() || "";
    }
    /** A field the user filled: values we wrote ourselves do not count. */
    own(field) {
        const value = this.value(field);
        return value && value !== this.filled[field] ? value : "";
    }
    // --- typing ---
    cancel() {
        clearTimeout(this.timer);
        this.request?.abort();
        this.request = undefined;
    }
    later(job) {
        this.cancel();
        this.timer = setTimeout(job, this.debounceMs);
    }
    typed(input) {
        if (this.verificationMode) {
            if (input === this.active && this.typedNumber() !== null)
                return this.showNumber();
            this.exitVerification();
        }
        this.active = input;
        if (this.mode === "multi") {
            if (input === this.inputs.housenumber)
                return this.typedInNumberField();
            if (input !== this.inputs.street)
                return this.typedTown(input);
        }
        this.cancel();
        const query = this.query();
        if (query.length < this.minChars)
            return this.close();
        this.later(() => void this.search(query));
    }
    query() {
        if (this.mode === "single")
            return this.input.value.trim();
        return this.value("street");
    }
    /** A number typed into its own field belongs to whatever street stands in the street field. */
    typedInNumberField() {
        const street = this.value("street");
        if (!street || !/\d/.test(this.value("housenumber")))
            return this.close();
        this.verificationMode = true;
        this.pendingVerificationAddress = { street, postcode: this.value("postcode"), city: this.value("city") };
        this.showNumber();
    }
    /** Suggestions for the fields "postcode" and "city": the towns of the typed street, otherwise all towns. */
    typedTown(input) {
        this.cancel();
        const typed = input.value.trim();
        if (typed.length < 2)
            return this.close();
        this.later(() => void this.searchTowns(input, typed));
    }
    async searchTowns(input, typed) {
        const request = (this.request = new AbortController());
        const byCode = input === this.inputs.postcode;
        const starts = (town) => (byCode ? town.postcode || "" : (town.city || "").toLowerCase()).startsWith(typed.toLowerCase());
        try {
            let towns = [];
            const street = this.value("street").replace(/\s+\d+\s?[a-zA-Z]?$/, "");
            if (street) {
                const found = await this.get("/autocomplete", { query: street, limit: "50" }, request.signal);
                towns = found
                    .filter((s) => (s.name || "").toLowerCase() === street.toLowerCase())
                    .map((s) => ({ street: "", city: s.city || "", postcode: s.postal_code || "" }))
                    .filter(starts);
            }
            if (!towns.length) {
                const found = await this.get("/places", { query: typed, limit: String(this.maxSuggestions) }, request.signal);
                towns = found.map((t) => ({ street: "", city: t.city || "", postcode: t.postal_code || "" }));
            }
            if (request !== this.request)
                return;
            const unique = new Map(towns.map((t) => [`${t.postcode} ${t.city}`, t]));
            if (!unique.size)
                return this.close();
            this.render([...unique.values()].slice(0, this.maxSuggestions).map((t) => ({ ...t, row: "town" })));
        }
        catch {
            // without this list the field stays an ordinary text field
            if (request === this.request)
                this.close();
        }
    }
    async get(path, params, signal) {
        const response = await fetch(this.url(path, params), { signal });
        if (!response.ok)
            throw new Error(`API error: ${response.status}`);
        const data = await response.json();
        return (Array.isArray(data) ? data : []);
    }
    async search(query) {
        this.cancel();
        const request = (this.request = new AbortController());
        this.note("loading", LOADING);
        try {
            await this.locate();
            if (request !== this.request)
                return;
            const parsed = this._parseInput(query);
            if (parsed.housenumber && parsed.street) {
                const typed = this.mode === "multi" ? { ...parsed, postcode: this.value("postcode"), city: this.value("city") } : parsed;
                try {
                    const address = await this.validateAddress(typed, { signal: request.signal });
                    if (request !== this.request)
                        return;
                    if (address.valid)
                        return this.render([{ ...address, row: "checked" }]);
                }
                catch {
                    // a newer input counts; any other failure leads to the normal search
                    if (request !== this.request)
                        return;
                }
            }
            const params = { query, limit: String(this.maxSuggestions) };
            const city = (this.mode === "multi" ? this.own("city") : "") || this.defaultCity;
            if (city)
                params.city = city;
            if (this.mode === "multi" && /^\d{4,6}$/.test(this.own("postcode")))
                params.postcode = this.own("postcode");
            if (this.includePois || this.includeStops) {
                const types = ["street", "address"];
                if (this.includePois)
                    types.push("poi");
                if (this.includeStops)
                    types.push("stop");
                params.types = types.join(",");
            }
            const found = await this.get("/autocomplete", params, request.signal);
            if (request !== this.request)
                return;
            const rows = new Map();
            for (const s of found) {
                // the same place may be mapped more than once
                const key = [s.type, s.name, s.house_number, s.postal_code, s.city, s.address].join("|");
                if (!rows.has(key))
                    rows.set(key, { ...this.map(s), row: "suggestion" });
            }
            this.render([...rows.values()]);
        }
        catch (error) {
            if (request !== this.request || error?.name === "AbortError")
                return;
            console.error(FAILED, error?.message);
            this.suggestions = [];
            this.note("error", FAILED);
        }
    }
    map(s) {
        const common = {
            city: s.city || "",
            postcode: s.postal_code || "",
            latitude: s.latitude ?? null,
            longitude: s.longitude ?? null,
            distanceKm: s.distance_km ?? null,
            raw: s,
        };
        if (s.type === "poi" || s.type === "stop") {
            // A place is complete: its street and number (if known) fill the address fields, its name stays in `name`.
            const parts = /^(.*?)\s+(\d+[a-zA-Z\/-]*)$/.exec(s.address || "");
            return {
                ...common,
                id: s.poi_id ?? s.stop_id ?? null,
                type: s.type,
                name: s.name || "",
                street: (parts ? parts[1] : s.address) || s.name || "",
                housenumber: parts ? parts[2] : "",
            };
        }
        return { ...common, id: s.street_id ?? null, street: s.name || "", housenumber: s.house_number || "" };
    }
    // --- house number ---
    enterVerification(base) {
        this.cancel();
        this.verificationMode = true;
        this.pendingVerificationAddress = base;
        this.active = this.inputs.housenumber ?? this.streetInput;
        this.render([{ ...base, housenumber: "", row: "hint" }]);
    }
    exitVerification() {
        this.cancel();
        this.verificationMode = false;
        this.pendingVerificationAddress = null;
    }
    /** The number typed for the street, `""` while there is none, `null` if the street was changed. */
    typedNumber() {
        const base = this.pendingVerificationAddress;
        const street = this.streetInput?.value ?? "";
        if (this.mode === "multi" && this.inputs.housenumber) {
            return street.trim() === base.street ? this.value("housenumber") : null;
        }
        if (!street.startsWith(base.street))
            return null;
        let rest = street.slice(base.street.length);
        if (this.mode === "single") {
            const tail = this.area(base);
            const suffix = tail ? `, ${tail}` : "";
            if (suffix && rest.endsWith(suffix))
                rest = rest.slice(0, -suffix.length);
            else if (suffix && rest.startsWith(` ${suffix}`) && NUMBER.test(rest.slice(suffix.length + 1).trim())) {
                // the cursor was at the end: move the number to its place
                rest = rest.slice(suffix.length + 1);
                this.writeSingle(base.street, rest.trim(), tail);
            }
        }
        return NUMBER.test(rest.trim()) ? rest.trim() : null;
    }
    writeSingle(street, number, area) {
        this.input.value = `${street} ${number}${area ? `, ${area}` : ""}`;
        const cursor = street.length + 1 + number.length;
        this.input.setSelectionRange(cursor, cursor);
    }
    showNumber() {
        const number = this.typedNumber();
        this.cancel();
        const base = this.pendingVerificationAddress;
        if (!/\d/.test(number))
            return this.render([{ ...base, housenumber: "", row: "hint" }]);
        this.later(() => void this.check(number));
    }
    /** Looks the typed number up and shows exactly one row. A number we do not know is no error. */
    async check(number) {
        this.cancel();
        const request = (this.request = new AbortController());
        const base = this.pendingVerificationAddress;
        if (!this.validateOnComplete)
            return this.showChecked({ ...base, housenumber: number, valid: true });
        this.note("loading", LOADING);
        try {
            const found = await this.validateAddress({ ...base, housenumber: number }, { signal: request.signal });
            if (request !== this.request)
                return;
            const address = found.valid
                ? found
                : { ...base, latitude: base.latitude ?? null, longitude: base.longitude ?? null, valid: true, exists: false, approximate: true, raw: found.raw };
            this.showChecked({ ...address, housenumber: number });
        }
        catch (error) {
            if (request !== this.request || error?.name === "AbortError")
                return;
            this.note("error", FAILED);
        }
    }
    showChecked(address) {
        this.render([{ ...address, row: "checked" }]);
        this.highlight(0);
        // empty fields and those we filled are completed at once, typed ones stay as they are until the row is chosen
        if (this.mode === "multi") {
            for (const field of ["postcode", "city"])
                if (!this.own(field) && address[field])
                    this.set(field, address[field]);
        }
        this.report(address);
    }
    /** Callbacks for a complete address, once per address. */
    report(address) {
        const signature = [address.type, address.name, address.street, address.housenumber, address.postcode, address.city].join("|");
        if (signature === this.reported)
            return;
        this.reported = signature;
        this.onValidate?.(address);
        this.onComplete?.(address);
        this.onVerificationSuccess?.(address);
    }
    // --- choosing ---
    area(a) {
        return [a.postcode, a.city].filter(Boolean).join(" ");
    }
    set(field, value) {
        const input = this.inputs[field];
        if (!input || input.value === value)
            return;
        input.value = value;
        this.filled[field] = value;
        // forms (and frameworks bound to them) learn about the value; our own listeners are not concerned
        input.dispatchEvent(new Event("change", { bubbles: true }));
    }
    fill(a) {
        const number = a.housenumber || "";
        if (this.mode === "single") {
            this.input.value = [a.name, [a.street, number].filter(Boolean).join(" "), this.area(a)].filter(Boolean).join(", ");
            return;
        }
        // without a field of its own the house number stands in the street field; the server separates it there
        this.set("street", this.inputs.housenumber ? a.street : [a.street, number].filter(Boolean).join(" "));
        if (number || a.type)
            this.set("housenumber", number);
        for (const field of ["postcode", "city"])
            if (a[field])
                this.set(field, a[field]);
    }
    selectSuggestion(index) {
        const row = this.suggestions[index];
        if (!row)
            return;
        const { row: kind, ...chosen } = row;
        if (kind === "town") {
            // chosen by the user: it narrows the street search, unlike values we complete ourselves
            for (const field of ["postcode", "city"]) {
                const input = this.inputs[field];
                if (!input || !chosen[field])
                    continue;
                input.value = chosen[field];
                delete this.filled[field];
                input.dispatchEvent(new Event("change", { bubbles: true }));
            }
            this.suggestions = [];
            return this.close();
        }
        this.lastSelectedAddress = chosen;
        if (chosen.type === "poi" || chosen.type === "stop") {
            // nothing left to type or to check
            this.exitVerification();
            if (this.input)
                this.input.value = [chosen.name, chosen.raw?.address, this.area(chosen)].filter(Boolean).join(", ");
            else
                this.fill(chosen);
            this.close();
            this.input?.blur();
            this.report({ ...chosen, valid: true, exists: true });
            return;
        }
        if (kind === "checked" || kind === "hint" || chosen.housenumber || !this.appendHousenumber) {
            // "hint" chosen: the street without a number was asked for
            this.exitVerification();
            this.fill(chosen);
            this.close();
            if (kind === "checked" || kind === "hint")
                this.report(chosen);
            else
                void this.completeAddress(chosen);
            return;
        }
        if (this.mode === "single") {
            this.writeSingle(chosen.street, "", this.area(chosen));
            this.input.focus();
        }
        else {
            const number = this.value("housenumber");
            this.set("street", this.inputs.housenumber ? chosen.street : `${chosen.street} `);
            for (const field of ["postcode", "city"])
                if (chosen[field])
                    this.set(field, chosen[field]);
            (this.inputs.housenumber ?? this.inputs.street)?.focus();
            if (number) {
                // the number was typed first: check it for the chosen street
                this.verificationMode = true;
                this.pendingVerificationAddress = chosen;
                this.active = this.inputs.housenumber;
                return void this.check(number);
            }
        }
        this.enterVerification(chosen);
    }
    async completeAddress(address) {
        let result = { ...address };
        if (this.value("housenumber"))
            result.housenumber = this.value("housenumber");
        if (this.validateOnComplete) {
            try {
                result = await this.validateAddress(result);
                this.onValidate?.(result);
            }
            catch (error) {
                console.error("Validation error:", error?.message);
            }
        }
        this.onComplete?.(result);
    }
    /** Leaving a single field with a typed address checks it and writes it out in full. */
    left(input) {
        this.pointerInBox = false;
        setTimeout(() => {
            const next = document.activeElement;
            if (this.pointerInBox || next === input)
                return;
            // the list of the next field is not closed by leaving the previous one
            if (this.active && next === this.active)
                return;
            const open = this.verificationMode;
            if (this.fields.includes(next)) {
                if (this.active === input)
                    this.close();
                return;
            }
            this.close();
            if (this.mode !== "single" || !this.validateOnComplete || open)
                return;
            const typed = this._parseInput(input.value);
            if (!typed.street || !typed.housenumber)
                return;
            void this.validateAddress(typed).then((found) => {
                if (!found.valid || this._parseInput(input.value).street !== typed.street)
                    return;
                const address = { ...found, housenumber: typed.housenumber };
                this.fill(address);
                this.report(address);
            }, () => { });
        }, 200);
    }
    async validateAddress(address, { signal } = {}) {
        if (!address.street)
            throw new Error("Street name is required for validation");
        // the service wants a number; without one the street is checked with "1" and the number stays empty
        const params = { street_name: address.street, house_number: address.housenumber || "1" };
        if (address.city)
            params.city = address.city;
        if (!signal) {
            this.validationRequest?.abort();
            signal = (this.validationRequest = new AbortController()).signal;
        }
        const response = await fetch(this.url("/validate", params), { method: "GET", signal });
        if (!response.ok)
            throw new Error(`Validation API error: ${response.status}`);
        const data = await response.json();
        const exists = Boolean(data.exists);
        const approximate = Boolean(data.approximate);
        return {
            valid: exists || approximate,
            exists,
            approximate,
            street: data.street_name || address.street,
            housenumber: address.housenumber ? data.house_number || address.housenumber : "",
            postcode: data.postal_code || address.postcode || "",
            city: data.city || address.city || "",
            latitude: data.latitude ?? address.latitude ?? null,
            longitude: data.longitude ?? address.longitude ?? null,
            distanceKm: data.distance_km ?? null,
            raw: data,
        };
    }
    /** Reports the address that is in the field(s) now. */
    async complete() {
        const address = this.mode === "single"
            ? this._parseInput(this.input.value)
            : { street: this.value("street"), housenumber: this.value("housenumber"), postcode: this.value("postcode"), city: this.value("city") };
        if (address.street)
            await this.completeAddress(address);
    }
    /** "Street 12, 12345 City" split into its parts. */
    _parseInput(input) {
        const value = input.trim();
        if (!value)
            return {};
        let streetPart = value;
        let cityPart = "";
        const comma = value.indexOf(",");
        if (comma !== -1) {
            streetPart = value.slice(0, comma).trim();
            cityPart = value.slice(comma + 1).trim();
        }
        else {
            const match = value.match(/^(.*?)(\s+\d+[a-zA-Z\/-]*)(.*)$/);
            if (match) {
                streetPart = (match[1] + match[2]).trim();
                cityPart = match[3].trim();
            }
        }
        const numbered = streetPart.match(/^(.*?)\s+(\d+[a-zA-Z\/-]*)$/);
        const town = cityPart.match(/^(\d{4,5})\s*(.*)$/);
        return {
            street: (numbered ? numbered[1] : streetPart).trim(),
            housenumber: numbered ? numbered[2] : "",
            postcode: town ? town[1] : "",
            city: (town ? town[2] : cityPart).trim(),
        };
    }
    // --- list ---
    key(e) {
        // Tab moves on to the next field as usual
        if (e.key === "Tab")
            return this.close();
        if (this.verificationMode && e.key === "Enter") {
            e.preventDefault();
            if (this.suggestions[0]?.row === "checked")
                return this.selectSuggestion(0);
            const number = this.typedNumber();
            if (number)
                void this.check(number);
            return;
        }
        if (e.key === "Escape" && this.verificationMode)
            this.exitVerification();
        if (!this.isOpen)
            return;
        const last = this.suggestions.length - 1;
        if (e.key === "ArrowDown")
            this.highlight(Math.min(this.selectedIndex + 1, last));
        else if (e.key === "ArrowUp")
            this.highlight(Math.max(this.selectedIndex - 1, -1));
        // in "postcode" and "city" Enter must not replace what was typed by a suggestion nobody pointed at
        else if (e.key === "Enter" && (this.selectedIndex >= 0 || this.suggestions[0]?.row !== "town"))
            this.selectSuggestion(Math.max(this.selectedIndex, 0));
        else if (e.key === "Escape")
            this.close();
        else
            return;
        e.preventDefault();
    }
    highlight(index) {
        this.selectedIndex = index;
        const items = this.suggestionBox.querySelectorAll(".address-autocomplete-item");
        items.forEach((item, i) => {
            item.classList.toggle("selected", i === index);
            item.setAttribute("aria-selected", String(i === index));
        });
        items[index]?.scrollIntoView?.({ block: "nearest" });
    }
    item(row, index, query) {
        const area = this.area(row);
        let icon = "location_on";
        let title;
        let sub = area;
        if (row.row === "town") {
            title = marked(row.city || "", this.active?.value ?? "");
            sub = row.postcode || "";
        }
        else if (row.row === "hint") {
            icon = "route";
            title = ["Hausnummer eingeben"];
            sub = `${[row.street, area].filter(Boolean).join(", ")} · antippen: ohne Hausnummer`;
        }
        else if (row.type) {
            icon = row.type === "stop" ? "stop" : (CATEGORY_ICON[row.raw?.category ?? ""] ?? "location_on");
            title = marked(row.name || row.street, query);
            sub = [row.type === "stop" ? "Haltestelle" : row.raw?.address, area].filter(Boolean).join(", ");
        }
        else {
            if (!row.housenumber)
                icon = "route";
            const s = { type: row.housenumber ? "address" : "street", name: row.street, house_number: row.housenumber, country_code: row.raw?.country_code };
            title = marked(formatSuggestion(s).main, query);
        }
        const symbol = el("div", `address-autocomplete-icon${icon === "stop" ? " address-autocomplete-icon-stop" : ""}`, icon === "stop" ? "H" : svg(icon));
        symbol.setAttribute("aria-hidden", "true");
        const item = el("div", `address-autocomplete-item${row.row === "checked" ? " address-autocomplete-validated" : ""}`, symbol, el("div", "address-autocomplete-texts", el("div", "address-autocomplete-primary", ...title), el("div", "address-autocomplete-secondary", sub)));
        if (row.row === "suggestion") {
            if (typeof row.distanceKm === "number" && Number.isFinite(row.distanceKm)) {
                item.append(el("span", "address-autocomplete-meta", `${row.distanceKm.toFixed(1).replace(".", ",")} km`));
            }
            if (this.appendHousenumber && !row.type && !row.housenumber)
                item.append(el("span", "address-autocomplete-hint", "+ Hausnummer"));
        }
        item.dataset.index = String(index);
        item.setAttribute("role", "option");
        item.setAttribute("aria-selected", "false");
        return item;
    }
    render(rows) {
        this.suggestions = rows;
        this.selectedIndex = -1;
        const query = this.streetInput?.value ?? "";
        this.show(...(rows.length ? rows.map((row, i) => this.item(row, i, query)) : [el("div", "address-autocomplete-empty", "Keine Adressen gefunden")]));
    }
    note(kind, text) {
        this.show(el("div", `address-autocomplete-${kind}`, text));
    }
    show(...content) {
        this.suggestionBox.replaceChildren(...content, attribution(this.theme === "dark"));
        this.suggestionBox.scrollTop = 0;
        // a late answer must not open a list over a field the user has left for another one
        const focused = document.activeElement;
        if (this.mode === "multi" && this.active && focused !== this.active && this.fields.includes(focused))
            return;
        this.suggestionBox.style.display = "block";
        this.isOpen = true;
        this.position();
    }
    open() {
        if (this.suggestions.length === 0)
            return;
        this.suggestionBox.style.display = "block";
        this.isOpen = true;
        this.position();
    }
    close() {
        this.suggestionBox.style.display = "none";
        this.isOpen = false;
        this.selectedIndex = -1;
    }
    position() {
        const reference = this.input ?? this.active ?? this.fields[0];
        if (!reference)
            return;
        const rect = reference.getBoundingClientRect();
        const page = document.documentElement;
        const scrollTop = window.pageYOffset || page.scrollTop || 0;
        const scrollLeft = window.pageXOffset || page.scrollLeft || 0;
        const width = Math.min(Math.max(rect.width, 300), page.clientWidth || Infinity);
        const left = Math.min(rect.left, (page.clientWidth || Infinity) - width);
        const view = window.visualViewport;
        const bottom = view?.height ? view.height + view.offsetTop : window.innerHeight;
        Object.assign(this.suggestionBox.style, {
            position: "absolute",
            top: `${rect.bottom + scrollTop + 4}px`,
            left: `${Math.max(0, left) + scrollLeft}px`,
            width: `${width}px`,
            // the list ends above the phone keyboard; otherwise its end is out of reach
            maxHeight: `${Math.round(Math.min(400, Math.max(180, bottom - rect.bottom - 8)))}px`,
        });
    }
    setTheme() {
        this.suggestionBox.className = `address-autocomplete-suggestions address-autocomplete-theme-${this.theme}`;
    }
    injectStyles() {
        if (document.getElementById("address-autocomplete-styles"))
            return;
        const style = document.createElement("style");
        style.id = "address-autocomplete-styles";
        style.textContent = STYLE;
        document.head.appendChild(style);
    }
    destroy() {
        this.cancel();
        this.validationRequest?.abort();
        this.unbind.splice(0).forEach((off) => off());
        this.suggestionBox.remove();
    }
    updateConfig(options) {
        const keys = ["validateOnComplete", "onComplete", "onValidate", "onVerificationSuccess", "debounceMs", "minChars",
            "maxSuggestions", "proximity", "bias", "defaultCity", "theme"];
        for (const key of keys)
            if (options[key] !== undefined)
                this[key] = options[key];
        if (options.apiUrl !== undefined)
            this.apiUrl = options.apiUrl.replace(/\/$/, "");
        this.lookup = undefined;
        this.found = null;
        this.setTheme();
    }
}
return AddressAutocomplete;
})();
if (typeof module !== "undefined" && module.exports) module.exports = AddressAutocomplete;
if (typeof define === "function" && define.amd) define([], function () { return AddressAutocomplete; });
if (typeof window !== "undefined") window.AddressAutocomplete = AddressAutocomplete;
