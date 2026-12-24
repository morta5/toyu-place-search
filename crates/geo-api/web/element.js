/** `<geo-address-search>`: accessible combobox (WAI-ARIA pattern) on top of `GeoClient`. Fires `geo-select`. */
import { GeoClient, formatSuggestion } from "./client.js";
const TEXT = {
    de: { none: "Keine Treffer", down: "Adresssuche nicht erreichbar", count: (n) => `${n} Vorschläge` },
    en: { none: "No results", down: "Address search unavailable", count: (n) => `${n} suggestions` },
};
const STYLE = `
:host{display:block;position:relative;font:inherit}
label{display:block;margin-bottom:.25rem}
input{box-sizing:border-box;width:100%;font:inherit;padding:.5rem}
ul{position:absolute;left:0;right:0;z-index:10;margin:0;padding:0;list-style:none;max-height:20rem;overflow:auto;
  background:var(--geo-background,Canvas);color:var(--geo-color,CanvasText);border:1px solid GrayText}
ul[hidden]{display:none}
li{padding:.5rem;cursor:pointer}
li[aria-selected="true"]{background:var(--geo-highlight,Highlight);color:var(--geo-highlight-color,HighlightText)}
li small{display:block;opacity:.75}
.status{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap}
`;
let counter = 0;
export function createElementClass() {
    return class GeoAddressSearch extends HTMLElement {
        input;
        list;
        status;
        results = [];
        active = -1;
        timer;
        request;
        connectedCallback() {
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
            this.list = document.createElement("ul");
            this.status = document.createElement("div");
            const attributes = {
                id,
                part: "input",
                type: "text",
                role: "combobox",
                autocomplete: "off",
                spellcheck: "false",
                "aria-autocomplete": "list",
                "aria-expanded": "false",
                "aria-controls": `${id}-list`,
                placeholder: this.getAttribute("placeholder") ?? "",
            };
            for (const [k, v] of Object.entries(attributes))
                this.input.setAttribute(k, v);
            this.list.id = `${id}-list`;
            this.list.setAttribute("role", "listbox");
            this.list.setAttribute("aria-label", label.textContent);
            this.list.hidden = true;
            this.status.className = "status";
            this.status.setAttribute("role", "status");
            this.status.setAttribute("aria-live", "polite");
            root.append(style, label, this.input, this.list, this.status);
            this.input.addEventListener("input", () => this.schedule());
            this.input.addEventListener("keydown", (e) => this.key(e));
            this.input.addEventListener("blur", () => this.close());
        }
        disconnectedCallback() {
            this.cancel();
        }
        get value() {
            return this.input?.value ?? "";
        }
        set value(v) {
            if (this.input)
                this.input.value = v;
        }
        get text() {
            return TEXT[this.getAttribute("lang") === "en" ? "en" : "de"];
        }
        number(name, fallback) {
            const v = Number(this.getAttribute(name) ?? "");
            return this.hasAttribute(name) && Number.isFinite(v) ? v : fallback;
        }
        cancel() {
            clearTimeout(this.timer);
            this.request?.abort();
            this.request = undefined;
        }
        schedule() {
            this.cancel();
            const query = this.input.value.trim();
            if (query.length < this.number("min-chars", 2))
                return this.close();
            this.timer = setTimeout(() => void this.search(query), this.number("debounce", 250));
        }
        async search(query) {
            const request = (this.request = new AbortController());
            const client = new GeoClient({ apiUrl: this.getAttribute("api-url") ?? "", apiKey: this.getAttribute("api-key") ?? undefined });
            const lat = this.number("lat", NaN);
            const lon = this.number("lon", NaN);
            try {
                const results = await client.autocomplete(query, {
                    city: this.getAttribute("city") ?? undefined,
                    near: Number.isNaN(lat) || Number.isNaN(lon) ? undefined : { lat, lon },
                    limit: this.number("limit", 8),
                    types: (this.getAttribute("types") ?? "street,address").split(","),
                    signal: request.signal,
                });
                if (request !== this.request)
                    return;
                this.show(results);
                this.status.textContent = results.length ? this.text.count(results.length) : this.text.none;
            }
            catch (error) {
                if (request !== this.request)
                    return;
                this.close();
                this.status.textContent = this.text.down;
                this.dispatchEvent(new CustomEvent("geo-error", { detail: error, bubbles: true, composed: true }));
            }
        }
        show(results) {
            this.results = results;
            this.active = -1;
            this.input.removeAttribute("aria-activedescendant");
            this.list.textContent = "";
            results.forEach((suggestion, i) => {
                const { main, detail } = formatSuggestion(suggestion);
                const item = document.createElement("li");
                item.id = `${this.list.id}-${i}`;
                item.setAttribute("role", "option");
                item.setAttribute("aria-selected", "false");
                const small = document.createElement("small");
                small.textContent = detail;
                item.append(main, small);
                // pointerdown instead of click: it fires before the input loses focus (mouse and touch)
                item.addEventListener("pointerdown", (e) => {
                    e.preventDefault();
                    this.choose(i);
                });
                this.list.append(item);
            });
            this.list.hidden = results.length === 0;
            this.input.setAttribute("aria-expanded", String(results.length > 0));
        }
        close() {
            if (!this.input)
                return;
            this.show([]);
        }
        highlight(i) {
            this.active = i;
            [...this.list.children].forEach((item, n) => item.setAttribute("aria-selected", String(n === i)));
            this.input.setAttribute("aria-activedescendant", `${this.list.id}-${i}`);
            this.list.children[i]?.scrollIntoView?.({ block: "nearest" });
        }
        key(e) {
            if (e.key === "Escape") {
                this.cancel();
                return this.close();
            }
            const n = this.results.length;
            if (!n)
                return;
            if (e.key === "ArrowDown")
                this.highlight((this.active + 1) % n);
            else if (e.key === "ArrowUp")
                this.highlight((this.active <= 0 ? n : this.active) - 1);
            else if (e.key === "Enter" && this.active >= 0)
                this.choose(this.active);
            else
                return;
            e.preventDefault();
        }
        choose(i) {
            const suggestion = this.results[i];
            if (!suggestion)
                return;
            this.cancel();
            const { main, detail } = formatSuggestion(suggestion);
            if (suggestion.type === "street") {
                // leave room for the house number right after the street name
                this.input.value = detail ? `${main} , ${detail}` : `${main} `;
                this.input.setSelectionRange(main.length + 1, main.length + 1);
            }
            else {
                this.input.value = detail ? `${main}, ${detail}` : main;
            }
            this.close();
            this.dispatchEvent(new CustomEvent("geo-select", { detail: suggestion, bubbles: true, composed: true }));
        }
    };
}
