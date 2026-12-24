/** Client for the address endpoints of geo-dienst. No dependencies; uses the platform `fetch`. */
export class GeoError extends Error {
    status;
    constructor(status) {
        super(`geo service answered ${status}`);
        this.status = status;
        this.name = "GeoError";
    }
}
export class GeoClient {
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
export function formatSuggestion(s) {
    return {
        main: s.type !== "address" || !s.house_number
            ? s.name
            : NUMBER_FIRST.has(s.country_code ?? "")
                ? `${s.house_number} ${s.name}`
                : `${s.name} ${s.house_number}`,
        detail: [s.type === "poi" ? s.address : undefined, [s.postal_code, s.city].filter(Boolean).join(" ")].filter(Boolean).join(", "),
    };
}
