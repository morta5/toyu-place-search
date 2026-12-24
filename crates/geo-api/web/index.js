import { createElementClass } from "./element.js";
export * from "./client.js";
export * from "./position.js";
/** Registers `<geo-address-search>`. Called on import in browsers; does nothing where there is no DOM (SSR). */
export function defineGeoAddressSearch(tag = "geo-address-search") {
    if (typeof customElements === "undefined" || customElements.get(tag))
        return;
    customElements.define(tag, createElementClass());
}
defineGeoAddressSearch();
