/**
 * `AddressAutocomplete`: the class of the old library (same options, callbacks, form filling and CSS class names) with the
 * behaviour of `<geo-address-search>`. With separate fields (`inputs`) every field has its own suggestions, narrowed by
 * the others. Built into the classic script served as `/static/address-autocomplete.js`.
 * Never writes what a user types to the console.
 */
import { formatSuggestion, type Suggestion } from "./client.js";
import { biasSources, findPosition, type Position } from "./position.js";
import { CATEGORY_ICON, NUMBER, attribution, el, marked, svg } from "./view.js";

type Field = "street" | "housenumber" | "postcode" | "city";
type Point = { lat?: number; lon?: number };

interface Address {
  street: string;
  housenumber?: string;
  postcode?: string;
  city?: string;
  name?: string;
  type?: string;
  id?: number | string | null;
  valid?: boolean;
  exists?: boolean;
  approximate?: boolean;
  latitude?: number | null;
  longitude?: number | null;
  distanceKm?: number | null;
  raw?: any;
}

type Callback = ((address: any) => void) | null;

export interface Options {
  input?: string | HTMLInputElement;
  inputs?: Partial<Record<Field, string | HTMLInputElement | null>>;
  apiUrl?: string;
  validateOnComplete?: boolean;
  onComplete?: Callback;
  onValidate?: Callback;
  onVerificationSuccess?: Callback;
  debounceMs?: number;
  minChars?: number;
  maxSuggestions?: number;
  /** `{ lat, lon }` or a function returning it, asked before every request. */
  proximity?: Point | (() => Point | null | undefined) | null;
  /** Rank results near the visitor first: `"gps"`, `"ip"`, `"auto"` (both). Off by default; `proximity` wins. */
  bias?: string | null;
  defaultCity?: string | null;
  theme?: string;
  appendHousenumber?: boolean;
  includePois?: boolean;
  includeStops?: boolean;
}

/** One entry of the list: a street or place, the checked address, the request to type the number, or a town. */
type Row = Address & { row: "suggestion" | "checked" | "hint" | "town" };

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

export class AddressAutocomplete {
  apiUrl: string;
  validateOnComplete: boolean;
  onComplete: Callback;
  onValidate: Callback;
  onVerificationSuccess: Callback;
  debounceMs: number;
  minChars: number;
  maxSuggestions: number;
  proximity: Options["proximity"];
  bias: string | null;
  private lookup: Promise<Position | null> | undefined;
  private found: Position | null = null;
  defaultCity: string | null;
  theme: string;
  appendHousenumber: boolean;
  includePois: boolean;
  includeStops: boolean;
  mode: "single" | "multi";
  input: HTMLInputElement | null = null;
  inputs: Record<Field, HTMLInputElement | null> = { street: null, housenumber: null, postcode: null, city: null };
  suggestions: Row[] = [];
  selectedIndex = -1;
  isOpen = false;
  /** Set while the house number of a street is typed. */
  verificationMode = false;
  pendingVerificationAddress: Address | null = null;
  lastSelectedAddress: Address | null = null;
  suggestionBox: HTMLElement;

  private timer: ReturnType<typeof setTimeout> | undefined;
  private request: AbortController | undefined;
  private validationRequest: AbortController | undefined;
  /** Address already reported to the callbacks; it is not reported twice. */
  private reported = "";
  /** What we wrote into postcode and city: it must not narrow the search for another street. */
  private filled: Partial<Record<Field, string>> = {};
  /** The field the list belongs to. */
  private active: HTMLInputElement | null = null;
  private pointerInBox = false;
  private readonly unbind: (() => void)[] = [];

  constructor(options: Options = {}) {
    if (!options.input && !options.inputs) throw new Error('Either "input" or "inputs" must be provided');
    if (!options.apiUrl) throw new Error("API URL is required");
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

    const find = (e: string | HTMLInputElement | null | undefined) =>
      (typeof e === "string" ? document.querySelector<HTMLInputElement>(e) : e) || null;
    if (this.mode === "single") {
      this.input = find(options.input);
      if (!this.input) throw new Error("Input element not found");
    } else {
      for (const field of Object.keys(this.inputs) as Field[]) this.inputs[field] = find(options.inputs![field]);
    }

    this.suggestionBox = el("div", "");
    this.setTheme();
    this.suggestionBox.style.display = "none";
    this.suggestionBox.setAttribute("role", "listbox");
    document.body.appendChild(this.suggestionBox);
    this.attach();
    this.injectStyles();
  }

  private get fields(): HTMLInputElement[] {
    return (this.mode === "single" ? [this.input] : Object.values(this.inputs)).filter(Boolean) as HTMLInputElement[];
  }

  private get streetInput(): HTMLInputElement | null {
    return this.mode === "single" ? this.input : this.inputs.street;
  }

  private on(target: EventTarget | null | undefined, type: string, listener: (e: any) => void, capture = false): void {
    if (!target) return;
    target.addEventListener(type, listener, capture);
    this.unbind.push(() => target.removeEventListener(type, listener, capture));
  }

  private attach(): void {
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
      if (!this.pointerInBox && !this.fields.includes(e.target)) this.close();
    });
    // Keep the focus (and the keyboard) in the input while the list or its scroll bar is used with a mouse
    this.on(this.suggestionBox, "mousedown", (e) => e.preventDefault());
    // `click`, not `touchstart`: a finger that scrolls the list must not choose anything
    this.on(this.suggestionBox, "click", (e) => {
      const item = (e.target as Element).closest<HTMLElement>(".address-autocomplete-item");
      if (item) this.selectSuggestion(Number(item.dataset.index));
    });
    const place = () => this.isOpen && this.position();
    this.on(globalThis.window, "scroll", place, true);
    this.on(globalThis.window, "resize", place);
    this.on(globalThis.window?.visualViewport, "resize", place);
  }

  private focused(input: HTMLInputElement): void {
    // a list belongs to the field it was made for
    if (this.mode === "multi" && this.active && this.active !== input) return this.close();
    this.open();
  }

  private near(): Point | null {
    const value = typeof this.proximity === "function" ? this.proximity() : this.proximity;
    return value && typeof value === "object" ? value : this.found;
  }

  private async locate(): Promise<void> {
    if (!this.bias || this.proximity) return;
    this.lookup ??= findPosition({ apiUrl: this.apiUrl, ...biasSources(this.bias) });
    this.found = await this.lookup;
  }

  private url(path: string, params: Record<string, string>): string {
    const query = new URLSearchParams(params);
    const near = this.near();
    if (near?.lat) query.append("latitude", String(near.lat));
    if (near?.lon) query.append("longitude", String(near.lon));
    return `${this.apiUrl}${path}?${query}`;
  }

  private value(field: Field): string {
    return this.inputs[field]?.value.trim() || "";
  }

  /** A field the user filled: values we wrote ourselves do not count. */
  private own(field: Field): string {
    const value = this.value(field);
    return value && value !== this.filled[field] ? value : "";
  }

  // --- typing ---

  private cancel(): void {
    clearTimeout(this.timer);
    this.request?.abort();
    this.request = undefined;
  }

  private later(job: () => void): void {
    this.cancel();
    this.timer = setTimeout(job, this.debounceMs);
  }

  private typed(input: HTMLInputElement): void {
    if (this.verificationMode) {
      if (input === this.active && this.typedNumber() !== null) return this.showNumber();
      this.exitVerification();
    }
    this.active = input;
    if (this.mode === "multi") {
      if (input === this.inputs.housenumber) return this.typedInNumberField();
      if (input !== this.inputs.street) return this.typedTown(input);
    }
    this.cancel();
    const query = this.query();
    if (query.length < this.minChars) return this.close();
    this.later(() => void this.search(query));
  }

  private query(): string {
    if (this.mode === "single") return this.input!.value.trim();
    return this.value("street");
  }

  /** A number typed into its own field belongs to whatever street stands in the street field. */
  private typedInNumberField(): void {
    const street = this.value("street");
    if (!street || !/\d/.test(this.value("housenumber"))) return this.close();
    this.verificationMode = true;
    this.pendingVerificationAddress = { street, postcode: this.value("postcode"), city: this.value("city") };
    this.showNumber();
  }

  /** Suggestions for the fields "postcode" and "city": the towns of the typed street, otherwise all towns. */
  private typedTown(input: HTMLInputElement): void {
    this.cancel();
    const typed = input.value.trim();
    if (typed.length < 2) return this.close();
    this.later(() => void this.searchTowns(input, typed));
  }

  private async searchTowns(input: HTMLInputElement, typed: string): Promise<void> {
    const request = (this.request = new AbortController());
    const byCode = input === this.inputs.postcode;
    const starts = (town: Address) =>
      (byCode ? town.postcode || "" : (town.city || "").toLowerCase()).startsWith(typed.toLowerCase());
    try {
      let towns: Address[] = [];
      const street = this.value("street").replace(/\s+\d+\s?[a-zA-Z]?$/, "");
      if (street) {
        const found = await this.get<any[]>("/autocomplete", { query: street, limit: "50" }, request.signal);
        towns = found
          .filter((s) => (s.name || "").toLowerCase() === street.toLowerCase())
          .map((s) => ({ street: "", city: s.city || "", postcode: s.postal_code || "" }))
          .filter(starts);
      }
      if (!towns.length) {
        const found = await this.get<any[]>("/places", { query: typed, limit: String(this.maxSuggestions) }, request.signal);
        towns = found.map((t) => ({ street: "", city: t.city || "", postcode: t.postal_code || "" }));
      }
      if (request !== this.request) return;
      const unique = new Map(towns.map((t) => [`${t.postcode} ${t.city}`, t]));
      if (!unique.size) return this.close();
      this.render([...unique.values()].slice(0, this.maxSuggestions).map((t) => ({ ...t, row: "town" as const })));
    } catch {
      // without this list the field stays an ordinary text field
      if (request === this.request) this.close();
    }
  }

  private async get<T>(path: string, params: Record<string, string>, signal: AbortSignal): Promise<T> {
    const response = await fetch(this.url(path, params), { signal });
    if (!response.ok) throw new Error(`API error: ${response.status}`);
    const data = await response.json();
    return (Array.isArray(data) ? data : []) as T;
  }

  private async search(query: string): Promise<void> {
    this.cancel();
    const request = (this.request = new AbortController());
    this.note("loading", LOADING);
    try {
      await this.locate();
      if (request !== this.request) return;
      const parsed = this._parseInput(query);
      if (parsed.housenumber && parsed.street) {
        const typed =
          this.mode === "multi" ? { ...parsed, postcode: this.value("postcode"), city: this.value("city") } : parsed;
        try {
          const address = await this.validateAddress(typed as Address, { signal: request.signal });
          if (request !== this.request) return;
          if (address.valid) return this.render([{ ...address, row: "checked" }]);
        } catch {
          // a newer input counts; any other failure leads to the normal search
          if (request !== this.request) return;
        }
      }
      const params: Record<string, string> = { query, limit: String(this.maxSuggestions) };
      const city = (this.mode === "multi" ? this.own("city") : "") || this.defaultCity;
      if (city) params.city = city;
      if (this.mode === "multi" && /^\d{4,6}$/.test(this.own("postcode"))) params.postcode = this.own("postcode");
      if (this.includePois || this.includeStops) {
        const types = ["street", "address"];
        if (this.includePois) types.push("poi");
        if (this.includeStops) types.push("stop");
        params.types = types.join(",");
      }
      const found = await this.get<any[]>("/autocomplete", params, request.signal);
      if (request !== this.request) return;
      const rows = new Map<string, Row>();
      for (const s of found) {
        // the same place may be mapped more than once
        const key = [s.type, s.name, s.house_number, s.postal_code, s.city, s.address].join("|");
        if (!rows.has(key)) rows.set(key, { ...this.map(s), row: "suggestion" });
      }
      this.render([...rows.values()]);
    } catch (error: any) {
      if (request !== this.request || error?.name === "AbortError") return;
      console.error(FAILED, error?.message);
      this.suggestions = [];
      this.note("error", FAILED);
    }
  }

  private map(s: any): Address {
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

  private enterVerification(base: Address): void {
    this.cancel();
    this.verificationMode = true;
    this.pendingVerificationAddress = base;
    this.active = this.inputs.housenumber ?? this.streetInput;
    this.render([{ ...base, housenumber: "", row: "hint" }]);
  }

  private exitVerification(): void {
    this.cancel();
    this.verificationMode = false;
    this.pendingVerificationAddress = null;
  }

  /** The number typed for the street, `""` while there is none, `null` if the street was changed. */
  private typedNumber(): string | null {
    const base = this.pendingVerificationAddress!;
    const street = this.streetInput?.value ?? "";
    if (this.mode === "multi" && this.inputs.housenumber) {
      return street.trim() === base.street ? this.value("housenumber") : null;
    }
    if (!street.startsWith(base.street)) return null;
    let rest = street.slice(base.street.length);
    if (this.mode === "single") {
      const tail = this.area(base);
      const suffix = tail ? `, ${tail}` : "";
      if (suffix && rest.endsWith(suffix)) rest = rest.slice(0, -suffix.length);
      else if (suffix && rest.startsWith(` ${suffix}`) && NUMBER.test(rest.slice(suffix.length + 1).trim())) {
        // the cursor was at the end: move the number to its place
        rest = rest.slice(suffix.length + 1);
        this.writeSingle(base.street, rest.trim(), tail);
      }
    }
    return NUMBER.test(rest.trim()) ? rest.trim() : null;
  }

  private writeSingle(street: string, number: string, area: string): void {
    this.input!.value = `${street} ${number}${area ? `, ${area}` : ""}`;
    const cursor = street.length + 1 + number.length;
    this.input!.setSelectionRange(cursor, cursor);
  }

  private showNumber(): void {
    const number = this.typedNumber()!;
    this.cancel();
    const base = this.pendingVerificationAddress!;
    if (!/\d/.test(number)) return this.render([{ ...base, housenumber: "", row: "hint" }]);
    this.later(() => void this.check(number));
  }

  /** Looks the typed number up and shows exactly one row. A number we do not know is no error. */
  private async check(number: string): Promise<void> {
    this.cancel();
    const request = (this.request = new AbortController());
    const base = this.pendingVerificationAddress!;
    if (!this.validateOnComplete) return this.showChecked({ ...base, housenumber: number, valid: true });
    this.note("loading", LOADING);
    try {
      const found = await this.validateAddress({ ...base, housenumber: number }, { signal: request.signal });
      if (request !== this.request) return;
      const address = found.valid
        ? found
        : { ...base, latitude: base.latitude ?? null, longitude: base.longitude ?? null, valid: true, exists: false, approximate: true, raw: found.raw };
      this.showChecked({ ...address, housenumber: number });
    } catch (error: any) {
      if (request !== this.request || error?.name === "AbortError") return;
      this.note("error", FAILED);
    }
  }

  private showChecked(address: Address): void {
    this.render([{ ...address, row: "checked" }]);
    this.highlight(0);
    // empty fields and those we filled are completed at once, typed ones stay as they are until the row is chosen
    if (this.mode === "multi") {
      for (const field of ["postcode", "city"] as const) if (!this.own(field) && address[field]) this.set(field, address[field]!);
    }
    this.report(address);
  }

  /** Callbacks for a complete address, once per address. */
  private report(address: Address): void {
    const signature = [address.type, address.name, address.street, address.housenumber, address.postcode, address.city].join("|");
    if (signature === this.reported) return;
    this.reported = signature;
    this.onValidate?.(address);
    this.onComplete?.(address);
    this.onVerificationSuccess?.(address);
  }

  // --- choosing ---

  private area(a: Address): string {
    return [a.postcode, a.city].filter(Boolean).join(" ");
  }

  private set(field: Field, value: string): void {
    const input = this.inputs[field];
    if (!input || input.value === value) return;
    input.value = value;
    this.filled[field] = value;
    // forms (and frameworks bound to them) learn about the value; our own listeners are not concerned
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }

  private fill(a: Address): void {
    const number = a.housenumber || "";
    if (this.mode === "single") {
      this.input!.value = [a.name, [a.street, number].filter(Boolean).join(" "), this.area(a)].filter(Boolean).join(", ");
      return;
    }
    // without a field of its own the house number stands in the street field; the server separates it there
    this.set("street", this.inputs.housenumber ? a.street : [a.street, number].filter(Boolean).join(" "));
    if (number || a.type) this.set("housenumber", number);
    for (const field of ["postcode", "city"] as const) if (a[field]) this.set(field, a[field]!);
  }

  selectSuggestion(index: number): void {
    const row = this.suggestions[index];
    if (!row) return;
    const { row: kind, ...chosen } = row;
    if (kind === "town") {
      // chosen by the user: it narrows the street search, unlike values we complete ourselves
      for (const field of ["postcode", "city"] as const) {
        const input = this.inputs[field];
        if (!input || !chosen[field]) continue;
        input.value = chosen[field]!;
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
      if (this.input) this.input.value = [chosen.name, chosen.raw?.address, this.area(chosen)].filter(Boolean).join(", ");
      else this.fill(chosen);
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
      if (kind === "checked" || kind === "hint") this.report(chosen);
      else void this.completeAddress(chosen);
      return;
    }
    if (this.mode === "single") {
      this.writeSingle(chosen.street, "", this.area(chosen));
      this.input!.focus();
    } else {
      const number = this.value("housenumber");
      this.set("street", this.inputs.housenumber ? chosen.street : `${chosen.street} `);
      for (const field of ["postcode", "city"] as const) if (chosen[field]) this.set(field, chosen[field]!);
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

  private async completeAddress(address: Address): Promise<void> {
    let result = { ...address };
    if (this.value("housenumber")) result.housenumber = this.value("housenumber");
    if (this.validateOnComplete) {
      try {
        result = await this.validateAddress(result);
        this.onValidate?.(result);
      } catch (error: any) {
        console.error("Validation error:", error?.message);
      }
    }
    this.onComplete?.(result);
  }

  /** Leaving a single field with a typed address checks it and writes it out in full. */
  private left(input: HTMLInputElement): void {
    this.pointerInBox = false;
    setTimeout(() => {
      const next = document.activeElement as HTMLInputElement;
      if (this.pointerInBox || next === input) return;
      // the list of the next field is not closed by leaving the previous one
      if (this.active && next === this.active) return;
      const open = this.verificationMode;
      if (this.fields.includes(next)) {
        if (this.active === input) this.close();
        return;
      }
      this.close();
      if (this.mode !== "single" || !this.validateOnComplete || open) return;
      const typed = this._parseInput(input.value);
      if (!typed.street || !typed.housenumber) return;
      void this.validateAddress(typed as Address).then(
        (found) => {
          if (!found.valid || this._parseInput(input.value).street !== typed.street) return;
          const address = { ...found, housenumber: typed.housenumber };
          this.fill(address);
          this.report(address);
        },
        () => {},
      );
    }, 200);
  }

  async validateAddress(address: Address, { signal }: { signal?: AbortSignal } = {}): Promise<Address> {
    if (!address.street) throw new Error("Street name is required for validation");
    // the service wants a number; without one the street is checked with "1" and the number stays empty
    const params: Record<string, string> = { street_name: address.street, house_number: address.housenumber || "1" };
    if (address.city) params.city = address.city;
    if (!signal) {
      this.validationRequest?.abort();
      signal = (this.validationRequest = new AbortController()).signal;
    }
    const response = await fetch(this.url("/validate", params), { method: "GET", signal });
    if (!response.ok) throw new Error(`Validation API error: ${response.status}`);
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
  async complete(): Promise<void> {
    const address =
      this.mode === "single"
        ? this._parseInput(this.input!.value)
        : { street: this.value("street"), housenumber: this.value("housenumber"), postcode: this.value("postcode"), city: this.value("city") };
    if (address.street) await this.completeAddress(address as Address);
  }

  /** "Street 12, 12345 City" split into its parts. */
  _parseInput(input: string): Partial<Address> {
    const value = input.trim();
    if (!value) return {};
    let streetPart = value;
    let cityPart = "";
    const comma = value.indexOf(",");
    if (comma !== -1) {
      streetPart = value.slice(0, comma).trim();
      cityPart = value.slice(comma + 1).trim();
    } else {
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

  private key(e: KeyboardEvent): void {
    // Tab moves on to the next field as usual
    if (e.key === "Tab") return this.close();
    if (this.verificationMode && e.key === "Enter") {
      e.preventDefault();
      if (this.suggestions[0]?.row === "checked") return this.selectSuggestion(0);
      const number = this.typedNumber();
      if (number) void this.check(number);
      return;
    }
    if (e.key === "Escape" && this.verificationMode) this.exitVerification();
    if (!this.isOpen) return;
    const last = this.suggestions.length - 1;
    if (e.key === "ArrowDown") this.highlight(Math.min(this.selectedIndex + 1, last));
    else if (e.key === "ArrowUp") this.highlight(Math.max(this.selectedIndex - 1, -1));
    // in "postcode" and "city" Enter must not replace what was typed by a suggestion nobody pointed at
    else if (e.key === "Enter" && (this.selectedIndex >= 0 || this.suggestions[0]?.row !== "town"))
      this.selectSuggestion(Math.max(this.selectedIndex, 0));
    else if (e.key === "Escape") this.close();
    else return;
    e.preventDefault();
  }

  private highlight(index: number): void {
    this.selectedIndex = index;
    const items = this.suggestionBox.querySelectorAll<HTMLElement>(".address-autocomplete-item");
    items.forEach((item, i) => {
      item.classList.toggle("selected", i === index);
      item.setAttribute("aria-selected", String(i === index));
    });
    items[index]?.scrollIntoView?.({ block: "nearest" });
  }

  private item(row: Row, index: number, query: string): HTMLElement {
    const area = this.area(row);
    let icon: Parameters<typeof svg>[0] | "stop" = "location_on";
    let title: (Node | string)[];
    let sub = area;
    if (row.row === "town") {
      title = marked(row.city || "", this.active?.value ?? "");
      sub = row.postcode || "";
    } else if (row.row === "hint") {
      icon = "route";
      title = ["Hausnummer eingeben"];
      sub = `${[row.street, area].filter(Boolean).join(", ")} · antippen: ohne Hausnummer`;
    } else if (row.type) {
      icon = row.type === "stop" ? "stop" : (CATEGORY_ICON[row.raw?.category ?? ""] ?? "location_on");
      title = marked(row.name || row.street, query);
      sub = [row.type === "stop" ? "Haltestelle" : row.raw?.address, area].filter(Boolean).join(", ");
    } else {
      if (!row.housenumber) icon = "route";
      const s = { type: row.housenumber ? "address" : "street", name: row.street, house_number: row.housenumber, country_code: row.raw?.country_code };
      title = marked(formatSuggestion(s as Suggestion).main, query);
    }
    const symbol = el("div", `address-autocomplete-icon${icon === "stop" ? " address-autocomplete-icon-stop" : ""}`, icon === "stop" ? "H" : svg(icon));
    symbol.setAttribute("aria-hidden", "true");
    const item = el(
      "div",
      `address-autocomplete-item${row.row === "checked" ? " address-autocomplete-validated" : ""}`,
      symbol,
      el("div", "address-autocomplete-texts", el("div", "address-autocomplete-primary", ...title), el("div", "address-autocomplete-secondary", sub)),
    );
    if (row.row === "suggestion") {
      if (typeof row.distanceKm === "number" && Number.isFinite(row.distanceKm)) {
        item.append(el("span", "address-autocomplete-meta", `${row.distanceKm.toFixed(1).replace(".", ",")} km`));
      }
      if (this.appendHousenumber && !row.type && !row.housenumber) item.append(el("span", "address-autocomplete-hint", "+ Hausnummer"));
    }
    item.dataset.index = String(index);
    item.setAttribute("role", "option");
    item.setAttribute("aria-selected", "false");
    return item;
  }

  private render(rows: Row[]): void {
    this.suggestions = rows;
    this.selectedIndex = -1;
    const query = this.streetInput?.value ?? "";
    this.show(...(rows.length ? rows.map((row, i) => this.item(row, i, query)) : [el("div", "address-autocomplete-empty", "Keine Adressen gefunden")]));
  }

  private note(kind: "loading" | "error", text: string): void {
    this.show(el("div", `address-autocomplete-${kind}`, text));
  }

  private show(...content: HTMLElement[]): void {
    this.suggestionBox.replaceChildren(...content, attribution(this.theme === "dark"));
    this.suggestionBox.scrollTop = 0;
    // a late answer must not open a list over a field the user has left for another one
    const focused = document.activeElement as HTMLInputElement;
    if (this.mode === "multi" && this.active && focused !== this.active && this.fields.includes(focused)) return;
    this.suggestionBox.style.display = "block";
    this.isOpen = true;
    this.position();
  }

  open(): void {
    if (this.suggestions.length === 0) return;
    this.suggestionBox.style.display = "block";
    this.isOpen = true;
    this.position();
  }

  close(): void {
    this.suggestionBox.style.display = "none";
    this.isOpen = false;
    this.selectedIndex = -1;
  }

  private position(): void {
    const reference = this.input ?? this.active ?? this.fields[0];
    if (!reference) return;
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

  private setTheme(): void {
    this.suggestionBox.className = `address-autocomplete-suggestions address-autocomplete-theme-${this.theme}`;
  }

  private injectStyles(): void {
    if (document.getElementById("address-autocomplete-styles")) return;
    const style = document.createElement("style");
    style.id = "address-autocomplete-styles";
    style.textContent = STYLE;
    document.head.appendChild(style);
  }

  destroy(): void {
    this.cancel();
    this.validationRequest?.abort();
    this.unbind.splice(0).forEach((off) => off());
    this.suggestionBox.remove();
  }

  updateConfig(options: Options): void {
    const keys = ["validateOnComplete", "onComplete", "onValidate", "onVerificationSuccess", "debounceMs", "minChars",
      "maxSuggestions", "proximity", "bias", "defaultCity", "theme"] as const;
    for (const key of keys) if (options[key] !== undefined) (this as any)[key] = options[key];
    if (options.apiUrl !== undefined) this.apiUrl = options.apiUrl.replace(/\/$/, "");
    this.lookup = undefined;
    this.found = null;
    this.setTheme();
  }
}
