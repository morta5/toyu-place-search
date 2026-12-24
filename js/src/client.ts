/** Client for the address endpoints of geo-dienst. No dependencies; uses the platform `fetch`. */

export type SuggestionType = "street" | "address" | "poi" | "stop";

export interface Suggestion {
  type: SuggestionType;
  name: string;
  city?: string | null;
  postal_code?: string | null;
  house_number?: string;
  latitude: number;
  longitude: number;
  distance_km?: number | null;
  match_score?: number;
  street_id?: number;
  address_id?: number;
  poi_id?: number;
  stop_id?: string;
  category?: string;
  /** POIs: finer kind, e.g. `supermarket`, and street plus number. */
  subtype?: string;
  /** The house number is not known: it is the typed one, the position is that of the nearest known number. */
  approximate?: boolean;
  brand?: string;
  address?: string | null;
  /** ISO 3166-1 alpha-2 */
  country_code?: string;
}

export interface HouseNumber {
  house_number: string;
  address_id: number;
  latitude: number;
  longitude: number;
  postal_code?: string | null;
}

export interface Address {
  exists: boolean;
  address_id?: number;
  street_name?: string;
  house_number?: string;
  postal_code?: string;
  city?: string;
  latitude?: number;
  longitude?: number;
  match_type?: string;
  confidence?: number;
  approximate?: boolean;
  country_code?: string;
}

export interface ClientOptions {
  /** Base URL of the service, e.g. `https://geo.example.org`. */
  apiUrl: string;
  /** Optional public browser key (restricted to your origin and rate limited). Sent as `X-API-Key`, never in the URL. */
  apiKey?: string;
}

export interface SearchOptions {
  city?: string;
  /** Rank results near this point first. */
  near?: { lat: number; lon: number };
  limit?: number;
  types?: SuggestionType[];
  /** Only results of this country (ISO 3166-1 alpha-2). */
  countryCode?: string;
  signal?: AbortSignal;
}

export class GeoError extends Error {
  constructor(readonly status: number) {
    super(`geo service answered ${status}`);
    this.name = "GeoError";
  }
}

export class GeoClient {
  constructor(private readonly options: ClientOptions) {}

  autocomplete(query: string, o: SearchOptions = {}): Promise<Suggestion[]> {
    return this.get<Suggestion[]>(
      "/autocomplete",
      { query, city: o.city, latitude: o.near?.lat, longitude: o.near?.lon, limit: o.limit, types: o.types?.join(","), countrycode: o.countryCode },
      o.signal,
    );
  }

  validate(a: { street: string; houseNumber: string; city?: string }, signal?: AbortSignal): Promise<Address> {
    return this.get<Address>("/validate", { street_name: a.street, house_number: a.houseNumber, city: a.city }, signal);
  }

  reverse(lat: number, lon: number, signal?: AbortSignal): Promise<Address> {
    return this.get<Address>("/reverse", { latitude: lat, longitude: lon }, signal);
  }

  /** All house numbers of a street returned by `autocomplete`, naturally sorted. */
  houseNumbers(street: { street_id: number; name: string }, signal?: AbortSignal): Promise<HouseNumber[]> {
    return this.get<HouseNumber[]>("/house_numbers", { street_id: street.street_id, street: street.name }, signal);
  }

  private async get<T>(path: string, params: Record<string, string | number | undefined>, signal?: AbortSignal): Promise<T> {
    const query = new URLSearchParams();
    for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== "") query.set(k, String(v));
    const headers: Record<string, string> = this.options.apiKey ? { "X-API-Key": this.options.apiKey } : {};
    const response = await fetch(`${this.options.apiUrl.replace(/\/+$/, "")}${path}?${query}`, { headers, signal });
    if (!response.ok) throw new GeoError(response.status);
    return (await response.json()) as T;
  }
}

/** Countries that write the house number before the street. */
const NUMBER_FIRST = new Set(["AU", "CA", "FR", "GB", "IE", "IN", "LU", "MC", "NZ", "US"]);

export function formatSuggestion(s: Suggestion): { main: string; detail: string } {
  return {
    main:
      s.type !== "address" || !s.house_number
        ? s.name
        : NUMBER_FIRST.has(s.country_code ?? "")
          ? `${s.house_number} ${s.name}`
          : `${s.name} ${s.house_number}`,
    detail: [s.type === "poi" ? s.address : undefined, [s.postal_code, s.city].filter(Boolean).join(" ")].filter(Boolean).join(", "),
  };
}
