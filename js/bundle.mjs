// Puts the compiled modules of the old-API class into one classic script (`<script src>` and `new Function` work).
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

const parts = ["icons", "logo", "client", "position", "view", "legacy"].map((name) =>
  readFileSync(new URL(`dist/${name}.js`, import.meta.url), "utf8")
    .replace(/^import [^;]*;\n/gm, "")
    .replace(/^export (?=(const|let|function|class|async) )/gm, ""),
);
const script = `/**
 * Address Autocomplete Library (toyu place search) - https://github.com/morta5/toyu-place-search
 * Generated from js/src: do not edit.
 * @author Farshid Hakimy
 * @license AGPL-3.0-only
 */
var AddressAutocomplete = (function () {
"use strict";
${parts.join("")}return AddressAutocomplete;
})();
if (typeof module !== "undefined" && module.exports) module.exports = AddressAutocomplete;
if (typeof define === "function" && define.amd) define([], function () { return AddressAutocomplete; });
if (typeof window !== "undefined") window.AddressAutocomplete = AddressAutocomplete;
`;
mkdirSync(new URL("legacy/", import.meta.url), { recursive: true });
writeFileSync(new URL("legacy/address-autocomplete.js", import.meta.url), script);
writeFileSync(new URL("../crates/geo-api/web/alt/address-autocomplete.js", import.meta.url), script);
