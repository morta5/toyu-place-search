import "./index.js";

document.querySelector("geo-address-search").addEventListener("geo-select", (e) => {
  document.getElementById("treffer").textContent = JSON.stringify(e.detail, null, 2);
});
