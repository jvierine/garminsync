"use strict";
const slug = location.pathname.split("/")[1];
const sport =
  slug === "skimo" ? "ski" : slug === "mountainrun" ? "mountain" : "run";
const alpine = sport !== "run",
  catalog = slug === "garmin";
const [product, binary] = {
  ski: ["Skimo", "SKIMO"],
  mountain: ["Mountain Run", "MTNRUN"],
  run: ["Tile Run Sync", "TRSYNC"],
}[sport];
document.title = (catalog ? "Garmin apps" : product) + " · Pikos";
for (const a of $("apps").children)
  if (a.pathname.split("/")[1] === slug && !a.hash) a.className = "selected";
$("folder").onchange = $("files").onchange;
$("catalog").hidden = $("extras").hidden = !catalog;
$("home").hidden = catalog;
$("downloadPrg").hidden = catalog;
$("controls").hidden = catalog;
document.querySelector("#download ol").hidden = catalog;
if (catalog)
  document.querySelector("#download h2").textContent =
    "Watch faces & data fields";
function downloads() {
  const url = "/tilerun/downloads/" + $("model").value + "/";
  for (const [dest, setting] of [
    ["face", "clockFormat"],
    ["field", "windowSize"],
  ]) {
    const name = $(setting).value + ".PRG";
    $(dest).href = url + name;
    $(dest).download = name;
    $(dest).textContent = "Download " + name + " ↓";
  }
  $("downloadPrg").href = url + binary + ".PRG";
  $("downloadPrg").download = binary + ".PRG";
  $("downloadPrg").textContent = "Download " + binary + ".PRG ↓";
  if (alpine)
    $("controls").textContent = $("model").value.startsWith("fr")
      ? "START records, pauses or resumes. BACK changes pages during recording and saves when paused. UP and DOWN zoom the map."
      : "Tap top to record, pause or resume. Tap below to change pages while recording. Swipe vertically to zoom. Hold while paused to save.";
}
for (const name of ["model", "clockFormat", "windowSize"])
  $(name).addEventListener("change", downloads);
downloads();
if (alpine) {
  const ski = sport === "ski";
  document.body.classList.add("alpine");
  document.querySelector("#home small").textContent =
    "CONNECT IQ / EXPERIMENTAL";
  document.querySelector("#home h1").textContent = product;
  document.querySelector("#home p").textContent =
    (ski ? "Track ski tours" : "Track trail runs") +
    " with vertical metres, climb and descent rates, GPX routes and terrain shading. Plan here, then sync with your Garmin.";
  document.querySelector(".preview").innerHTML =
    '<svg viewBox="0 0 420 350" aria-hidden="true"><path fill="#89baae" d="M0 280L95 165 141 192 254 48 420 279V350H0Z"/><path fill="#245656" d="M45 350L176 218 195 235 254 48 313 206 347 170 420 257V350Z"/><path fill="white" d="M199 118L254 48 311 128 266 100 250 122 239 96Z"/><path stroke="#d2ff6c" stroke-linecap="round" fill="none" stroke-width="5" d="M90 350L190 278 160 263 228 235 207 223 245 188 230 172 254 141"/><circle cx="254" cy="141" r="8" fill="#d2ff6c"/></svg>';
  document.querySelector("#dashboard h2").textContent = product + " planner";
  document.querySelector(".stats").hidden = true;
  $("scale").hidden = $("fit").hidden = $("legend").hidden = true;
  $("terrain").hidden = $("tours").hidden = false;
  const steps = document.querySelectorAll("#download li");
  steps[0].querySelector("strong").textContent = binary + ".PRG";
  steps[1].querySelector("strong").textContent = product;
  steps[2].textContent =
    "Save your map and reopen the watch app with the phone connected. Check the layer and route before leaving coverage. Activities save to Garmin.";
}
let area = null,
  box,
  route,
  overlay,
  markers,
  tool,
  serial = 0,
  initial = false;
const pos = (p) => map.unproject(L.point(p[0] / 256, p[1] / 256), 9);
function point(ll) {
  const p = map.project(ll.wrap(), 9);
  return [Math.floor(p.x * 256), Math.floor(p.y * 256)];
}
const square = (ll) =>
  Object.fromEntries(
    point(ll).map((v, i) => [
      i ? "y" : "x",
      Math.min(130976, Math.max(0, Math.floor(v / 2048) * 8 - 48)),
    ]),
  );
const extent = ({ x, y }) =>
  L.latLngBounds(map.unproject([x, y], 9), map.unproject([x + 96, y + 96], 9));
function choose(next, move = true) {
  area = next;
  box?.remove();
  if (area) {
    box = L.rectangle(extent(area), {
      color: "#007767",
      weight: 3,
      fill: false,
      dashArray: "7 5",
      interactive: false,
    }).addTo(map);
    if (move) map.fitBounds(box.getBounds(), { padding: [16, 16] });
  }
  $("planState").textContent = area
    ? "Dashed outline · 96 × 96 minis. Save to replace this mode’s previous watch area."
    : "Auto GPS · The watch requests nearby roads and paths when connected. Tap Select watch area to prepare a fixed region.";
  preview();
}
function arm(mode) {
  tool = mode;
  map.getContainer().style.cursor = mode ? "crosshair" : "";
  $("pick").textContent =
    mode === "area" ? "Cancel selection" : "Select watch area";
  $("reportSpot").textContent =
    mode === "spot" ? "Cancel report" : "Mark on map";
  if (!mode) {
    $("planState").textContent = area
      ? "Fixed area. Save to update your watch."
      : "Auto GPS · Sync near your phone.";
  }
  if (mode) {
    $("planState").textContent =
      mode === "area"
        ? "Tap the map to select the centre of the watch area."
        : "Tap a location to review the report before sharing.";
    $("map").scrollIntoView({ block: "center" });
  }
}
$("pick").onclick = () => arm(tool === "area" ? null : "area");
$("reportSpot").onclick = () => arm(tool === "spot" ? null : "spot");
$("auto").onclick = () => {
  arm(null);
  $("trips").value = "";
  route?.remove();
  choose(null);
};
$("terrain").onchange = () => preview();
const names = ["", "Cornice", "Crevasse", "Rockfall", "Other hazard"];
async function reportList() {
  if (!alpine) return;
  const a = area || square(map.getCenter());
  const answer = await api("spots", a);
  if (JSON.stringify(a) !== JSON.stringify(area || square(map.getCenter())))
    return;
  markers.clearLayers();
  $("spotState").textContent =
    answer.spots.length +
    " recent reports in " +
    (area ? "the selected area." : "the area around map centre.");
  for (const [id, x, y, k, time, own, yes, no, vote] of answer.spots) {
    const card = document.createElement("div");
    card.textContent =
      names[k] +
      " · " +
      new Date(time * 1000).toLocaleDateString() +
      " · " +
      yes +
      " confirmations, " +
      no +
      " disputes. ";
    for (const [text, n] of own
      ? [["Withdraw", 0]]
      : [
          ["Confirm", 1],
          ["Dispute", -1],
        ]) {
      const b = document.createElement("button");
      b.textContent = text;
      b.disabled = !own && vote === n;
      b.onclick = async () => {
        await api(own ? "spot-remove" : "vote", { id, vote: n });
        map.closePopup();
        await reportList();
      };
      card.append(b);
    }
    L.circleMarker(pos([x, y]), {
      color: "#450326",
      fillColor: "#ff70bc",
      fillOpacity: 1,
      radius: 9,
    })
      .bindTooltip(names[k] + (no ? " · disputed" : ""))
      .bindPopup(card)
      .addTo(markers);
  }
}
async function preview() {
  if (!alpine) return;
  const ticket = ++serial;
  overlay?.remove();
  $("layerStatus").textContent = "";
  const terrain = Number($("terrain").value);
  $("terrainLegend").hidden = !terrain;
  $("terrainLegend").textContent =
    terrain === 1
      ? "NVE · Yellow through dark red shows progressively steeper slopes. Blue shows modelled avalanche runout. Coverage is limited to mapped parts of Norway."
      : "Estimated slope · Yellow ≥25°, amber ≥30°, orange ≥35°, red ≥40°, dark red ≥45°. Derived from Mapzen elevation at zoom 12. Sampling is about 38 m × cosine of latitude. Source detail varies. No runout layer.";
  if (!terrain) return;
  if (!area) {
    $("layerStatus").textContent =
      "Pick a fixed area for a terrain preview. Auto GPS fetches the layer on the watch.";
    return;
  }
  $("layerStatus").textContent = "Preparing terrain…";
  for (let i = 0; i < 18; i++) {
    if (ticket !== serial) return;
    const r = await api("preview", { ...area, terrain });
    if (ticket !== serial) return;
    if (r.image) {
      overlay = L.imageOverlay(
        "data:image/png;base64," + r.image,
        extent(area),
        { opacity: 0.65, interactive: false },
      ).addTo(map);
      $("layerStatus").textContent =
        "Terrain preview · simplified for watch display";
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 4000));
  }
  $("layerStatus").textContent =
    "Terrain unavailable or still loading. No conclusions can be drawn from missing shading.";
}
async function tripList(id) {
  const r = await api("planner");
  $("trips").replaceChildren(
    new Option("No GPX selected", ""),
    ...r.trips.map(([key, title]) => new Option(title, key)),
  );
  $("trips").value = id || "";
  return r[sport];
}
async function showTrip(center) {
  route?.remove();
  const id = Number($("trips").value);
  $("deleteTrip").disabled = !id;
  if (!id) return;
  const r = await api("trip", { id });
  if (!r.points || Number($("trips").value) !== id) return;
  route = L.polyline(r.points.map(pos), {
    color: "#008777",
    weight: 5,
    interactive: false,
  }).addTo(map);
  if (center) {
    const b = route.getBounds();
    const a = square(b.getCenter());
    for (const [index, key] of ["x", "y"].entries()) {
      const vals = r.points.map((p) => p[index] / 256);
      const low = Math.floor((Math.max(...vals) - 96) / 8) * 8 + 8,
        high = Math.floor(Math.min(...vals) / 8) * 8;
      if (low <= high) a[key] = Math.max(low, Math.min(high, a[key]));
    }
    choose(a);
    if (!extent(a).contains(b))
      notify("Route exceeds the watch area. Choose a shorter GPX segment.");
  }
}
$("trips").onchange = () => showTrip(true);
$("deleteTrip").onclick = async () => {
  const id = Number($("trips").value);
  if (
    id &&
    confirm(
      "Delete this trip from your private library and remove it from saved plans?",
    )
  ) {
    await api("trip-remove", { id });
    await tripList();
    await showTrip(false);
  }
};
$("gpx").onchange = async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  if (file.size > 16777216) throw Error("GPX file exceeds 16 MiB");
  const doc = new DOMParser().parseFromString(
    await file.text(),
    "application/xml",
  );
  const parts = Array.from(doc.querySelectorAll("trkseg,rte"));
  if (doc.querySelector("parsererror") || parts.length !== 1)
    throw Error("Select a GPX with one continuous track segment or route.");
  const pts = Array.from(parts[0].querySelectorAll("trkpt,rtept"), (p) => {
    const lat = Number(p.getAttribute("lat")),
      lon = Number(p.getAttribute("lon"));
    if (
      !p.hasAttribute("lat") ||
      !p.hasAttribute("lon") ||
      !(Math.abs(lat) < 85.0511 && Math.abs(lon) < 180)
    )
      throw Error("Invalid GPX coordinates.");
    return map.project(L.latLng(lat, lon), 9).multiplyBy(256).round();
  });
  if (pts.length < 2) throw Error("No track points");
  let simplified = pts;
  for (let tol = 1; simplified.length > 240; tol *= 1.4)
    simplified = L.LineUtil.simplify(pts, tol);
  const r = await api("trip-add", {
    title: file.name.replace(/\.gpx$/i, "").slice(0, 80),
    points: simplified.map((p) => [p.x, p.y]),
  });
  await tripList(r.id);
  await showTrip(true);
};
$("savePlan").onclick = async () => {
  const terrain = alpine ? Number($("terrain").value) : 0;
  await api("plan", {
    sport,
    ...area,
    terrain,
    trip: Number($("trips").value) || null,
  });
  $("planState").textContent =
    (area ? "Fixed area" : "Auto GPS") +
    " saved. Reopen " +
    product +
    " with your phone connected to sync.";
};
window.planInit = async () => {
  if (initial) {
    if (alpine) {
      $("legend").hidden = true;
      if (area) map.fitBounds(extent(area));
    }
    return;
  }
  initial = true;
  await providerSetup();
  if (alpine) {
    grid.remove();
    map.setView([64, 14], 5);
  }
  markers = L.layerGroup().addTo(map);
  const config = await tripList();
  $("trips").value = config.trip || "";
  $("terrain").value = String(config.terrain ?? (alpine ? 2 : 0));
  choose(config.x == null ? null : { x: config.x, y: config.y });
  await showTrip(false);
  map.on("click", async (e) => {
    const prev = tool;
    if (!prev) return;
    arm(null);
    if (prev === "area") {
      choose(square(e.latlng));
      await reportList();
    }
    if (prev === "spot") {
      const [x, y] = point(e.latlng),
        kind = Number($("kind").value);
      if (area && !extent(area).contains(e.latlng)) {
        notify("Choose a location inside the area.");
        return;
      }
      if (
        confirm(
          "Share an unverified " +
            names[kind].toLowerCase() +
            " report at " +
            e.latlng.lat.toFixed(5) +
            ", " +
            e.latlng.lng.toFixed(5) +
            " for 30 days?",
        )
      ) {
        await api("spot-add", { x, y, kind });
        await reportList();
      }
    }
  });
  map.on("moveend", () => {
    if (!area) reportList();
  });
  await reportList();
};

const callback = new URLSearchParams(location.search);
if (callback.has("state") && (callback.has("code") || callback.has("error")))
  history.replaceState(null, "", location.pathname);
$("strava").onclick = async () => {
  if (
    confirm(
      "Import up to 10 recent runs with GPS data from your last 100 activities? Only visited tiles are retained.",
    )
  ) {
    const r = await api("strava-start");
    location.assign(r.url);
  }
};
async function providerSetup() {
  if (!user.strava) return;
  $("strava").hidden = false;
  $("cloudInfo").textContent =
    "Strava imports up to 10 recent GPS runs per connection. Garmin cloud access requires developer approval.";
  if (callback.has("state")) {
    const args = Object.fromEntries(callback);
    callback.delete("state");
    $("report").textContent = "Reading Strava runs…";
    try {
      const r = await api("strava-import", args);
      $("report").textContent = r.runs + " runs · " + r.added + " new cells";
      await refresh(true);
    } catch (err) {
      $("report").textContent = err.message;
    }
  }
}
