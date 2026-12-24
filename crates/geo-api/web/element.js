/** `<geo-address-search>`: accessible combobox (WAI-ARIA pattern) on top of `GeoClient`. Fires `geo-select`. */
import { GeoClient, formatSuggestion } from "./client.js";
import { ICONS } from "./icons.js";
const TEXT = {
    de: {
        none: "Keine Treffer", down: "Adresssuche nicht erreichbar", retry: "Erneut versuchen", loading: "Suche …",
        count: (n) => `${n} Vorschläge`, clear: "Eingabe löschen", number: "Hausnummer eingeben", tapStreet: "antippen: ohne Hausnummer",
        stop: "Haltestelle", street: "Straße",
        addNumber: "Hausnummer",
        kind: { essen_trinken: "Essen & Trinken", einkaufen: "Einkaufen", gesundheit: "Gesundheit", dienstleistung: "Dienstleistung",
            freizeit: "Freizeit", verkehr: "Verkehr", unterkunft: "Unterkunft", bildung: "Bildung", ort: "Ort" },
    },
    en: {
        none: "No results", down: "Address search unavailable", retry: "Try again", loading: "Searching …",
        count: (n) => `${n} suggestions`, clear: "Clear input", number: "Enter the house number", tapStreet: "tap to use without number",
        stop: "Stop", street: "Street",
        addNumber: "house no.",
        kind: { essen_trinken: "Food & drink", einkaufen: "Shopping", gesundheit: "Health", dienstleistung: "Services",
            freizeit: "Leisure", verkehr: "Transport", unterkunft: "Accommodation", bildung: "Education", ort: "Place" },
    },
};
/** Postcode and city stay on one line. */
const keep = (detail) => detail.replace(/(\d{4,6}) /g, "$1\u00a0");
/** What a house number may look like while it is typed: `12`, `12a`, `12 a`, `12-14`, `12/1`. */
const NUMBER = /^\d{0,5}\s?[a-zA-Z]?(\s?[-/]\s?\d{0,5}[a-zA-Z]?)?$/;
const STYLE = `
:host{display:block;position:relative;font:inherit;text-align:start;
  --_bg:var(--geo-background,Canvas);--_fg:var(--geo-color,CanvasText);--_accent:var(--geo-accent,#D17F7F);
  --_muted:var(--geo-muted,color-mix(in srgb,var(--_fg) 65%,var(--_bg)));
  --_line:var(--geo-border,color-mix(in srgb,var(--_fg) 18%,var(--_bg)));
  --_hover:var(--geo-highlight,color-mix(in srgb,var(--_accent) 22%,var(--_bg)));--_hfg:var(--geo-highlight-color,var(--_fg));
  --_radius:var(--geo-radius,14px)}
label{display:block;margin-bottom:.35rem}
.field{display:flex;align-items:center;gap:.25rem;border:2px solid var(--_accent);border-radius:var(--_radius);background:var(--_bg);
  color:var(--_fg);padding:0 .25rem 0 .75rem}
.field:focus-within{box-shadow:0 0 0 3px color-mix(in srgb,var(--_accent) 40%,transparent)}
input{flex:1;min-width:0;border:0;outline:0;background:transparent;color:inherit;font:inherit;font-size:max(16px,1em);
  padding:.75rem .25rem}
svg{width:1.35rem;height:1.35rem;flex:none;fill:currentColor}
button{font:inherit;color:inherit;background:none;border:0;cursor:pointer}
.clear{width:2.75rem;height:2.75rem;display:flex;align-items:center;justify-content:center;border-radius:50%}
.clear[hidden]{display:none}
.spin{width:1rem;height:1rem;border:2px solid var(--_line);border-top-color:var(--_accent);border-radius:50%;
  animation:spin .7s linear infinite;flex:none;margin:0 .25rem}
.spin[hidden]{display:none}
@keyframes spin{to{transform:rotate(1turn)}}
@media (prefers-reduced-motion:reduce){.spin{animation:none}}
.panel{position:absolute;left:0;right:0;z-index:1000;margin-top:.35rem;background:var(--_bg);color:var(--_fg);
  border:1px solid var(--_line);border-radius:var(--_radius);box-shadow:0 10px 30px rgb(0 0 0/.22);overflow:hidden}
.panel[hidden]{display:none}
.message[hidden]{display:none}
ul{margin:0;padding:0;list-style:none;max-height:24rem;overflow-y:auto;
  overscroll-behavior:contain;-webkit-overflow-scrolling:touch;touch-action:pan-y}
li{display:flex;align-items:center;gap:.75rem;min-height:3rem;padding:.45rem .75rem;cursor:pointer;box-sizing:border-box;
  -webkit-tap-highlight-color:transparent;user-select:none}
li+li{border-top:1px solid var(--_line)}
li:hover,li[aria-selected="true"]{background:var(--_hover);color:var(--_hfg)}
.icon{width:2.5rem;height:2.5rem;border-radius:50%;background:color-mix(in srgb,var(--_fg) 12%,transparent);flex:none;
  display:flex;align-items:center;justify-content:center;font-weight:800}
.icon.stop{background:#FFE600;color:#006B3C;border:2px solid #006B3C;box-sizing:border-box}
.texts{flex:1;min-width:0;line-height:1.3}
.title{display:block;font-weight:600;overflow-wrap:anywhere}
.title mark{background:none;color:inherit;font-weight:800;text-decoration:underline;text-decoration-color:var(--_accent);
  text-decoration-thickness:2px;text-underline-offset:2px}
.sub{display:block;font-size:.85em;color:var(--_muted);overflow-wrap:anywhere}
.side{flex:none;font-size:.75em;color:var(--_muted);white-space:nowrap}
.pill{border:1px solid var(--_accent);border-radius:2rem;padding:.2rem .6rem;color:var(--_fg)}
.message{padding:.8rem .9rem;color:var(--_muted)}
.message button{text-decoration:underline;color:var(--_fg);min-height:2.5rem;padding:0 .5rem}
.status{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap}
`;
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
let counter = 0;
export function createElementClass() {
    return class GeoAddressSearch extends HTMLElement {
        input;
        panel;
        list;
        message;
        status;
        clearButton;
        spinner;
        rows = [];
        active = -1;
        timer;
        request;
        /** Set while the house number of a chosen street is asked for. */
        street;
        numbers;
        outside = (e) => {
            if (!e.composedPath().includes(this))
                this.hide();
        };
        connectedCallback() {
            document.addEventListener("pointerdown", this.outside);
            window.visualViewport?.addEventListener("resize", this.fit);
            if (this.shadowRoot)
                return;
            const root = this.attachShadow({ mode: "open" });
            const id = `geo-address-${++counter}`;
            const style = document.createElement("style");
            style.textContent = STYLE;
            const label = document.createElement("label");
            label.setAttribute("for", id);
            label.textContent = this.getAttribute("label") ?? "Adresse";
            this.input = document.createElement("input");
            const attributes = {
                id,
                part: "input",
                type: "text",
                role: "combobox",
                autocomplete: "off",
                autocorrect: "off",
                spellcheck: "false",
                enterkeyhint: "search",
                "aria-autocomplete": "list",
                "aria-expanded": "false",
                "aria-controls": `${id}-list`,
                placeholder: this.getAttribute("placeholder") ?? "",
            };
            for (const [k, v] of Object.entries(attributes))
                this.input.setAttribute(k, v);
            this.spinner = el("span", "spin");
            this.spinner.hidden = true;
            this.clearButton = el("button", "clear", svg("close"));
            this.clearButton.type = "button";
            this.clearButton.setAttribute("aria-label", this.text.clear);
            this.clearButton.hidden = true;
            const field = el("div", "field", svg("search"), this.input, this.spinner, this.clearButton);
            field.setAttribute("part", "field");
            this.list = document.createElement("ul");
            this.list.id = `${id}-list`;
            this.list.setAttribute("role", "listbox");
            this.list.setAttribute("aria-label", label.textContent);
            this.message = el("div", "message");
            this.panel = el("div", "panel", this.list, this.message);
            this.panel.setAttribute("part", "panel");
            this.panel.hidden = true;
            this.status = el("div", "status");
            this.status.setAttribute("role", "status");
            this.status.setAttribute("aria-live", "polite");
            root.append(style, label, field, this.panel, this.status);
            this.input.addEventListener("input", () => this.typed());
            this.input.addEventListener("keydown", (e) => this.key(e));
            this.input.addEventListener("focus", () => this.focused());
            // Leaving with Tab closes the list. A blur without a new target does not: on phones it happens when the keyboard is
            // put away to scroll the list. Taps outside are handled by `outside`.
            this.input.addEventListener("blur", (e) => {
                const next = e.relatedTarget;
                if (next && !this.contains(next) && !this.shadowRoot.contains(next))
                    this.hide();
            });
            // Keep the focus (and the keyboard) in the input while the list or its scroll bar is used with a mouse
            this.panel.addEventListener("mousedown", (e) => e.preventDefault());
            this.clearButton.addEventListener("mousedown", (e) => e.preventDefault());
            this.clearButton.addEventListener("click", () => this.clear());
        }
        disconnectedCallback() {
            document.removeEventListener("pointerdown", this.outside);
            window.visualViewport?.removeEventListener("resize", this.fit);
            this.cancel();
        }
        get value() {
            return this.input?.value ?? "";
        }
        set value(v) {
            if (!this.input)
                return;
            this.input.value = v;
            this.clearButton.hidden = !v;
        }
        /** Empties the field and forgets the chosen street. */
        clear() {
            this.cancel();
            this.value = "";
            this.street = this.numbers = undefined;
            this.render([]);
            this.input.focus();
        }
        get text() {
            return TEXT[(this.getAttribute("lang") || document.documentElement.lang).startsWith("en") ? "en" : "de"];
        }
        number(name, fallback) {
            const v = Number(this.getAttribute(name) ?? "");
            return this.hasAttribute(name) && Number.isFinite(v) ? v : fallback;
        }
        client() {
            return new GeoClient({ apiUrl: this.getAttribute("api-url") ?? "", apiKey: this.getAttribute("api-key") ?? undefined });
        }
        focused() {
            // on small screens the field moves to the top so that the list has room above the keyboard
            if (globalThis.matchMedia?.("(max-width: 40rem)").matches)
                this.scrollIntoView?.({ block: "start", behavior: "smooth" });
            if (this.rows.length)
                this.open();
        }
        cancel() {
            clearTimeout(this.timer);
            this.request?.abort();
            this.request = undefined;
            if (this.spinner)
                this.spinner.hidden = true;
        }
        typed() {
            this.clearButton.hidden = !this.input.value;
            if (this.street) {
                if (this.typedNumber() !== null)
                    return this.showNumber();
                this.street = this.numbers = undefined;
                this.cancel();
            }
            this.schedule();
        }
        schedule() {
            this.cancel();
            const query = this.input.value.trim();
            if (query.length < this.number("min-chars", 2))
                return this.render([]);
            this.timer = setTimeout(() => void this.search(query), this.number("debounce", 250));
        }
        /** Runs a request; answers that arrive after a newer request or a change of the input are dropped. */
        async load(job, done, again) {
            const request = (this.request = new AbortController());
            this.spinner.hidden = false;
            try {
                const value = await job(this.client(), request.signal);
                if (request !== this.request)
                    return;
                this.spinner.hidden = true;
                done(value);
            }
            catch (error) {
                if (request !== this.request)
                    return;
                this.spinner.hidden = true;
                this.fail(again);
                this.dispatchEvent(new CustomEvent("geo-error", { detail: error, bubbles: true, composed: true }));
            }
        }
        search(query) {
            const lat = this.number("lat", NaN);
            const lon = this.number("lon", NaN);
            if (!this.rows.length) {
                this.note(this.text.loading);
                this.open();
            }
            return this.load((client, signal) => client.autocomplete(query, {
                city: this.getAttribute("city") ?? undefined,
                near: Number.isNaN(lat) || Number.isNaN(lon) ? undefined : { lat, lon },
                limit: this.number("limit", 10),
                types: (this.getAttribute("types") ?? "street,address,poi,stop").split(","),
                countryCode: this.getAttribute("countrycode") ?? undefined,
                signal,
            }), (results) => {
                // the same place may be mapped more than once
                const seen = new Set();
                const rows = [];
                for (const suggestion of results) {
                    const { main, detail } = formatSuggestion(suggestion);
                    const key = `${suggestion.type}|${main}|${detail}`;
                    if (seen.has(key))
                        continue;
                    seen.add(key);
                    rows.push({ kind: "suggestion", suggestion });
                }
                this.render(rows);
                if (!rows.length)
                    this.note(this.text.none);
                this.open();
                this.status.textContent = rows.length ? this.text.count(rows.length) : this.text.none;
            }, () => void this.search(query));
        }
        /** "Street 12, 12345 City": the number goes between street and city, where the cursor is put. */
        askNumber(street) {
            this.cancel();
            this.street = street;
            this.numbers = undefined;
            this.writeNumber("");
            this.input.focus();
            this.showNumber();
            this.status.textContent = this.text.number;
            this.loadNumbers();
        }
        writeNumber(number) {
            const { detail } = formatSuggestion(this.street);
            this.value = `${this.street.name} ${number}${detail ? `, ${detail}` : ""}`;
            const cursor = this.street.name.length + 1 + number.length;
            this.input.setSelectionRange(cursor, cursor);
        }
        /** The number in the input, or `null` if the input is no longer the chosen street with a number. */
        typedNumber() {
            const { name } = this.street;
            const { detail } = formatSuggestion(this.street);
            const value = this.input.value;
            if (!value.startsWith(name))
                return null;
            let rest = value.slice(name.length);
            const tail = detail ? `, ${detail}` : "";
            if (tail && rest.endsWith(tail))
                rest = rest.slice(0, -tail.length);
            else if (tail && rest.startsWith(` ${tail}`) && NUMBER.test(rest.slice(tail.length + 1).trim())) {
                // the cursor was at the end: move the number to its place
                rest = rest.slice(tail.length + 1);
                this.writeNumber(rest.trim());
            }
            return NUMBER.test(rest.trim()) ? rest.trim() : null;
        }
        loadNumbers() {
            const street = this.street;
            void this.load((client, signal) => client.houseNumbers({ street_id: street.street_id, name: street.name }, signal), (numbers) => {
                this.numbers = numbers;
                this.showNumber();
            }, () => this.loadNumbers());
        }
        /** Exactly one row: the hint, or the full address with the number as typed. */
        showNumber() {
            const typed = this.typedNumber();
            if (!/\d/.test(typed))
                this.render([{ kind: "hint" }]);
            else if (this.numbers) {
                this.render([{ kind: "number", number: place(typed, this.numbers, this.street) }]);
                this.highlight(0);
            }
            else {
                this.render([]);
                this.note(this.text.loading);
            }
            this.open();
        }
        fail(again) {
            if (!this.street)
                this.render([]);
            const retry = el("button", "", this.text.retry);
            retry.type = "button";
            retry.addEventListener("click", again);
            this.note(this.text.down);
            this.message.append(" ", retry);
            this.open();
            this.status.textContent = this.text.down;
        }
        note(text) {
            this.message.textContent = text;
            this.message.hidden = false;
        }
        row(row, query) {
            const item = el("li", "");
            if (row.kind !== "suggestion") {
                const { name } = this.street;
                const street = formatSuggestion(this.street).detail;
                const detail = row.kind === "number" && row.number.postal_code ? formatSuggestion({ ...this.street, ...row.number, postal_code: row.number.postal_code }).detail : street;
                const [title, sub] = row.kind === "number"
                    ? [formatSuggestion({ ...this.street, type: "address", house_number: row.number.house_number }).main, detail]
                    : [this.text.number, `${[name, street].filter(Boolean).join(", ")} · ${this.text.tapStreet}`];
                item.append(el("span", "icon", svg(row.kind === "number" ? "location_on" : "route")), el("span", "texts", el("span", "title", title), el("span", "sub", keep(sub))));
                return item;
            }
            const s = row.suggestion;
            const { main, detail } = formatSuggestion(s);
            const icon = s.type === "stop" ? "stop" : s.type === "street" ? "route" : s.type === "poi" ? (CATEGORY_ICON[s.category ?? ""] ?? "location_on") : "location_on";
            const symbol = el("span", icon === "stop" ? "icon stop" : "icon", icon === "stop" ? "H" : svg(icon));
            symbol.dataset.icon = icon;
            symbol.setAttribute("aria-hidden", "true");
            const kind = s.type === "stop" ? this.text.stop : s.type === "poi" ? this.text.kind[s.category ?? ""] : s.type === "street" ? this.text.street : "";
            item.append(symbol, el("span", "texts", el("span", "title", ...marked(main, query)), el("span", "sub", keep([kind, detail].filter(Boolean).join(" · ")))));
            if (s.distance_km != null) {
                const km = s.distance_km < 1 ? `${Math.round(s.distance_km * 1000)} m` : `${s.distance_km.toFixed(1)} km`;
                item.append(el("span", "side", this.text === TEXT.de ? km.replace(".", ",") : km));
            }
            if (s.type === "street" && this.asksNumbers(s))
                item.append(el("span", "side pill", `+ ${this.text.addNumber}`));
            return item;
        }
        asksNumbers(s) {
            return s.street_id !== undefined && !this.hasAttribute("no-house-number") && (this.getAttribute("types") ?? "address").includes("address");
        }
        render(rows) {
            this.rows = rows;
            this.active = -1;
            this.input.removeAttribute("aria-activedescendant");
            this.message.hidden = true;
            const query = this.input.value;
            this.list.replaceChildren(...rows.map((row, i) => {
                const item = this.row(row, query);
                item.id = `${this.list.id}-${i}`;
                item.setAttribute("role", "option");
                item.setAttribute("aria-selected", "false");
                // `click`, not `pointerdown`: a finger that scrolls the list must not choose anything
                item.addEventListener("click", () => this.choose(i));
                return item;
            }));
            this.list.scrollTop = 0;
            if (!rows.length)
                this.hide();
        }
        open() {
            this.panel.hidden = false;
            this.input.setAttribute("aria-expanded", "true");
            this.fit();
        }
        /** The list ends above the lower edge of what is visible (phone keyboard included); otherwise its end is out of reach. */
        fit = () => {
            if (this.panel.hidden)
                return;
            const view = window.visualViewport;
            const bottom = view?.height ? view.height + view.offsetTop : window.innerHeight;
            const room = bottom - this.list.getBoundingClientRect().top - 8;
            this.list.style.maxHeight = `${Math.round(Math.min(384, Math.max(168, room)))}px`;
        };
        hide() {
            if (!this.panel)
                return;
            this.panel.hidden = true;
            this.input.setAttribute("aria-expanded", "false");
        }
        highlight(i) {
            this.active = i;
            [...this.list.children].forEach((item, n) => item.setAttribute("aria-selected", String(n === i)));
            this.input.setAttribute("aria-activedescendant", `${this.list.id}-${i}`);
            // scrolls the list only, never the page
            const item = this.list.children[i];
            if (!item)
                return;
            const top = item.offsetTop - this.list.offsetTop;
            if (top < this.list.scrollTop)
                this.list.scrollTop = top;
            else if (top + item.offsetHeight > this.list.scrollTop + this.list.clientHeight)
                this.list.scrollTop = top + item.offsetHeight - this.list.clientHeight;
        }
        key(e) {
            if (e.key === "Escape") {
                e.preventDefault();
                if (this.panel.hidden)
                    return this.clear();
                this.cancel();
                return this.hide();
            }
            if (e.key === "Tab")
                return this.hide();
            const n = this.rows.length;
            if (!n)
                return;
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                if (this.panel.hidden)
                    this.open();
                else if (e.key === "ArrowDown")
                    this.highlight((this.active + 1) % n);
                else
                    this.highlight((this.active <= 0 ? n : this.active) - 1);
            }
            else if (e.key === "Enter" && !this.panel.hidden && this.active >= 0)
                this.choose(this.active);
            else
                return;
            e.preventDefault();
        }
        choose(i) {
            const row = this.rows[i];
            if (!row)
                return;
            if (row.kind === "number") {
                const { street_id, name, city, postal_code } = this.street;
                const { postal_code: own, ...number } = row.number;
                return this.finish({ type: "address", street_id, name, city, postal_code: own ?? postal_code, ...number });
            }
            if (row.kind !== "suggestion")
                return this.finish(this.street);
            if (row.suggestion.type === "street" && this.asksNumbers(row.suggestion))
                return this.askNumber(row.suggestion);
            this.finish(row.suggestion);
        }
        finish(suggestion) {
            this.cancel();
            const { main, detail } = formatSuggestion(suggestion);
            this.value = detail ? `${main}, ${detail}` : main;
            this.street = this.numbers = undefined;
            this.render([]);
            this.fill(suggestion);
            this.dispatchEvent(new CustomEvent("geo-select", { detail: suggestion, bubbles: true, composed: true }));
        }
        /** Separate form fields, named by CSS selectors in `target-*` attributes. */
        fill(s) {
            const values = {
                "target-street": s.type === "poi" ? s.address : s.name,
                "target-house-number": s.house_number,
                "target-postcode": s.postal_code,
                "target-city": s.city,
            };
            for (const [attribute, value] of Object.entries(values)) {
                const selector = this.getAttribute(attribute);
                const field = selector ? document.querySelector(selector) : null;
                if (!field)
                    continue;
                field.value = value ?? "";
                for (const type of ["input", "change"])
                    field.dispatchEvent(new Event(type, { bubbles: true }));
            }
        }
    };
}
