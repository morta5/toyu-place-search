/** Parts shared by `<geo-address-search>` and the `AddressAutocomplete` class of the old library. */
import { type HouseNumber, type Suggestion } from "./client.js";
import { ICONS } from "./icons.js";
import { LOGO, LOGO_DARK } from "./logo.js";

/** What a house number may look like while it is typed: `12`, `12a`, `12 a`, `12-14`, `12/1`. */
export const NUMBER = /^\d{0,5}\s?[a-zA-Z]?(\s?[-/]\s?\d{0,5}[a-zA-Z]?)?$/;

export function svg(name: keyof typeof ICONS): SVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const element = document.createElementNS(ns, "svg") as SVGElement;
  element.setAttribute("viewBox", "0 -960 960 960");
  element.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", ICONS[name]);
  element.append(path);
  return element;
}

export function el(tag: string, className: string, ...children: (Node | string)[]): HTMLElement {
  const e = document.createElement(tag);
  if (className) e.className = className;
  e.append(...children);
  return e;
}

/** `text` with every typed word marked where a word of the text starts with it. Text stays text, never HTML. */
export function marked(text: string, query: string): (Node | string)[] {
  const words = query.toLowerCase().split(/[\s,]+/).filter(Boolean);
  const lower = text.toLowerCase();
  const out: (Node | string)[] = [];
  let done = 0;
  for (let i = 0; i < text.length; i++) {
    if (i < done || (i > 0 && /[\p{L}\p{N}]/u.test(text[i - 1]))) continue;
    const length = Math.max(0, ...words.filter((w) => lower.startsWith(w, i)).map((w) => w.length));
    if (!length) continue;
    if (i > done) out.push(text.slice(done, i));
    out.push(el("mark", "", text.slice(i, i + length)));
    done = i + length;
  }
  if (done < text.length) out.push(text.slice(done));
  return out;
}

export const CATEGORY_ICON: Record<string, keyof typeof ICONS> = {
  essen_trinken: "restaurant", einkaufen: "shopping_basket", unterkunft: "luggage", verkehr: "directions_bus",
};

/** A house number to show: known ones carry their `address_id`, others are marked `approximate`. */
export type TypedNumber = Omit<HouseNumber, "address_id"> & { address_id?: number; approximate?: boolean };

/** The known number, or the typed one at the position of the nearest known number (same side of the street first). */
export function place(typed: string, numbers: HouseNumber[], street: Suggestion): TypedNumber {
  const plain = (n: string) => n.replace(/\s+/g, "").toLowerCase();
  const known = numbers.find((n) => plain(n.house_number) === plain(typed));
  if (known) return known;
  const wanted = parseInt(typed, 10);
  let near: HouseNumber | undefined;
  let best = Infinity;
  for (const n of numbers) {
    const distance = Math.abs(parseInt(n.house_number, 10) - wanted);
    // every number of the other side ranks behind every number of this side
    const rank = (distance % 2) * 1e6 + distance;
    if (rank < best) [best, near] = [rank, n];
  }
  const { latitude, longitude, postal_code } = near ?? street;
  return { house_number: typed, latitude, longitude, postal_code, approximate: true };
}

const SITE = "https://geo-search.toyumobility.de";
const SOURCES: [string, string][] = [
  ["OpenStreetMap", "https://www.openstreetmap.org/copyright"],
  ["Esri Deutschland (CC BY 4.0)", "https://arcg.is/0nXTyK"],
  ["DELFI e.V.", "https://www.opendata-oepnv.de"],
];

function link(href: string, ...children: (Node | string)[]): HTMLAnchorElement {
  const a = document.createElement("a");
  a.href = href;
  a.target = "_blank";
  a.rel = "noopener";
  a.append(...children);
  return a;
}

/** "powered by <toyu logo>, with data from …"; the logo leads to the page of the service. */
export function attribution(dark: boolean | "auto"): HTMLElement {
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

function source(src: string): HTMLElement {
  const e = document.createElement("source");
  e.media = "(prefers-color-scheme: dark)";
  e.srcset = src;
  return e;
}
