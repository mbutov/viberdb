// The web interface of viberdb (spec 022). Data of the history goes into the page only as text.
const status = document.getElementById("status");
fetch("/api/tools").then((r) => r.json()).then((d) => {
  status.textContent = "viberdb: " + d.tools.length + " tools";
});
