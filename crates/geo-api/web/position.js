/** `"gps,ip"`, `"auto"` (both), `"gps"` or `"ip"`, as used by the `bias` attribute and option. */
export function biasSources(value) {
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
export async function findPosition(o) {
    if (o.gps) {
        const gps = await fromGps(o.ask === true);
        if (gps)
            return gps;
    }
    return o.ip ? fromIp(o.apiUrl, o.lang ?? "de") : null;
}
