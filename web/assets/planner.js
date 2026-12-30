"use strict";
const slug = location.pathname.split("/")[1];
const sport =
  slug === "skimo" ? "ski" : slug === "mountainrun" ? "mountain" : "run";
const alpine = sport !== "run";
const [product, binary] = {
  ski: ["Skimo", "SKIMO"],
  mountain: ["Mountain Run", "MTNRUN"],
  run: ["Tile Run", "TILERUN"],
}[sport];
if ($("folder")) $("folder").onchange = $("files").onchange;
function downloads() {
  const url = "/tilerun/downloads/" + $("model").value + "/";
  $("downloadPrg").href = url + binary + ".PRG";
  $("downloadPrg").download = binary + ".PRG";
  $("downloadPrg").textContent = "Download " + binary + ".PRG ↓";
  if (sport === "ski")
    $("controls").textContent = $("model").value.startsWith("fr")
      ? "START records, pauses or resumes. UP and DOWN zoom the map. Press BACK while paused to save."
      : "Tap the top to record, pause or resume. Swipe vertically to zoom. Hold while paused to save.";
  else if (alpine)
    $("controls").textContent = $("model").value.startsWith("fr")
      ? "START records, pauses or resumes. BACK changes pages during recording and saves when paused. UP and DOWN zoom the map."
      : "Tap top to record, pause or resume. Tap below to change pages while recording. Swipe vertically to zoom. Hold while paused to save.";
}
for (const name of ["model"]) $(name).addEventListener("change", downloads);
downloads();
if (alpine) {
  document.body.classList.add("alpine");
  document.querySelector("#dashboard h2").textContent = product + " planner";
  document.querySelector(".stats").hidden = true;
  $("scale").hidden = $("fit").hidden = $("legend").hidden = true;
  $("terrain").hidden = $("tours").hidden = false;
  if (sport === "ski")
    $("mapHelpContours").textContent +=
      " Skimo downloads vector contours automatically. Zoom in for 50 m spacing, with heavier lines every 100 m.";
  const steps = document.querySelectorAll("#download li");
  steps[0].querySelector("strong").textContent = binary + ".PRG";
  steps[1].querySelector("strong").textContent = product;
  steps[2].textContent =
    "Reopen the watch app with the phone connected. Check the layer and route before leaving coverage. Pause to see distance, total ascent and peak speed. Save to Garmin.";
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
function constrainArea(a) {
  const margin = widthChoice() === 768 ? 336 : 0;
  const clamp = (n) => Math.max(margin, Math.min(130976 - margin, n));
  return { x: clamp(a.x), y: clamp(a.y) };
}
function square(ll) {
  const [x, y] = point(ll);
  return constrainArea({
    x: Math.floor(x / 2048) * 8 - 48,
    y: Math.floor(y / 2048) * 8 - 48,
  });
}
function widthChoice() {
  if (sport === "ski") return Number($("side").value);
  if (sport === "run") {
    const runners = user?.devices.filter(([, , w]) => w?.sport === "run");
    if (runners?.length && runners.every(([, , w]) => w.model === "fr55"))
      return 32;
  }
  return 96;
}
const extent = ({ x, y }, side = widthChoice()) => {
  const m = (96 - side) / 2;
  return L.latLngBounds(
    map.unproject([x + m, y + m], 9),
    map.unproject([x + 96 - m, y + 96 - m], 9),
  );
};
function choose(next, move = true) {
  area = next && constrainArea(next);
  if (sport === "ski") {
    sizes();
    watchOutline?.remove();
  }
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
  $("auto").hidden = !area;
  $("planState").textContent = "";
  preview();
  estimateMap();
}
// Preview only. Fetch terrain and size once the user settles on an area.
let draftBox, draftArea, pointer, useArea, previousSide;
function moveDraft() {
  if (tool !== "area") return;
  const ll = pointer ? map.containerPointToLatLng(pointer) : map.getCenter();
  draftArea = square(ll);
  const bounds = extent(draftArea);
  const turns = Math.round((ll.lng - bounds.getCenter().lng) / 360);
  if (turns) {
    bounds.getSouthWest().lng += turns * 360;
    bounds.getNorthEast().lng += turns * 360;
  }
  if (draftBox) draftBox.setBounds(bounds);
  else
    draftBox = L.rectangle(bounds, {
      color: "#007767",
      weight: 3,
      fillOpacity: 0.14,
      interactive: false,
    }).addTo(map);
}
function pickArea(candidate) {
  previousSide = null;
  arm(null);
  choose(candidate);
  savePlan();
}
function setupPicker() {
  useArea = L.control({ position: "bottomleft" });
  useArea.onAdd = () => {
    const button = L.DomUtil.create("button", "primary");
    button.type = "button";
    button.textContent = "Use this area";
    L.DomEvent.disableClickPropagation(button);
    button.onclick = () => pickArea(draftArea);
    return button;
  };
  map.on("mousemove", (e) => {
    if (
      tool !== "area" ||
      e.originalEvent?.sourceCapabilities?.firesTouchEvents
    )
      return;
    pointer = e.containerPoint;
    moveDraft();
  });
  map.on("move", moveDraft);
  map.getContainer().addEventListener(
    "touchstart",
    () => {
      pointer = null;
    },
    { passive: true },
  );
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && tool) arm(null);
  });
}
function arm(mode) {
  if (tool === "draw" && mode !== "draw") endRouteDrawing();
  if (tool === "area") {
    draftBox?.remove();
    draftBox = draftArea = pointer = null;
    useArea.remove();
    if (previousSide) {
      $("side").value = previousSide;
      sizes();
    }
    if (area) box.addTo(map);
  }
  tool = mode;
  if (mode === "area") {
    watchOutline?.remove();
    previousSide = sport === "ski" ? $("side").value : null;
    box?.remove();
    moveDraft();
    if (navigator.maxTouchPoints) useArea.addTo(map);
  }
  map.getContainer().style.cursor = mode ? "crosshair" : "";
  $("pick").textContent =
    mode === "area"
      ? "Cancel selection"
      : alpine
        ? "Select watch area"
        : "Pick on map";
  $("reportSpot").textContent =
    mode === "spot"
      ? "Cancel report"
      : sport === "ski"
        ? "Share danger spot"
        : "Mark on map";
  if (!mode) $("planState").textContent = "";
  if (mode && mode !== "draw") {
    $("planState").textContent =
      mode === "area"
        ? navigator.maxTouchPoints
          ? "Pan the map, then tap Use this area."
          : "Move the pointer to preview coverage. Click to select."
        : "Tap anywhere on the map, including outside the watch area.";
    $("map").scrollIntoView({ block: "center" });
  }
}
$("pick").onclick = () => arm(tool === "area" ? null : "area");
$("reportSpot").onclick = () => arm(tool === "spot" ? null : "spot");
$("auto").onclick = () => {
  arm(null);
  $("trips").value = "";
  showTrip(false);
  choose(null);
  savePlan();
};
$("terrain").onchange = () => {
  preview();
  estimateMap();
  savePlan();
};
const names = ["", "Cornice", "Crevasse", "Rockfall", "Other hazard"];
let spotRequest = 0,
  spotPopup = false;
async function reportList() {
  if (!alpine) return;
  const ticket = ++spotRequest;
  const bounds = map.getBounds(),
    world = 131072 * 256;
  const nw = map.project(bounds.getNorthWest(), 9).multiplyBy(256).floor(),
    se = map.project(bounds.getSouthEast(), 9).multiplyBy(256).ceil();
  const wrap = (x) => ((x % world) + world) % world,
    all = se.x - nw.x >= world;
  const view = [
    all ? 0 : wrap(nw.x),
    Math.max(0, nw.y),
    all ? world : wrap(se.x),
    Math.min(world, se.y),
  ];
  const answer = await api("spots", { view });
  if (ticket !== spotRequest || spotPopup) return;
  markers.clearLayers();
  $("spotState").textContent =
    answer.spots.length === 500
      ? "Showing the latest 500 reports. Zoom in for more detail."
      : answer.spots.length + " reports in view.";
  for (const [
    id,
    x,
    y,
    k,
    time,
    own,
    yes,
    no,
    vote,
    permanent,
  ] of answer.spots) {
    const card = document.createElement("div");
    card.textContent =
      names[k] +
      " · " +
      new Date(time * 1000).toLocaleDateString() +
      " · " +
      yes +
      " confirmations, " +
      no +
      " disputes. " +
      (permanent ? "No expiry. " : "Expires after 30 days. ");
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
      };
      card.append(b);
    }
    const title = names[k] + (no ? " · disputed" : "");
    const location = pos([x, y]);
    location.lng +=
      360 * Math.round((map.getCenter().lng - location.lng) / 360);
    L.marker(location, {
      title,
      icon: L.divIcon({
        className: "hazard-marker",
        iconSize: [36, 36],
        iconAnchor: [18, 18],
        popupAnchor: [0, -16],
      }),
    })
      .bindTooltip(title)
      .bindPopup(card)
      .addTo(markers);
  }
}
async function preview() {
  if (!alpine) return;
  const ticket = ++serial;
  overlay?.remove();
  $("layerStatus").textContent = "";
  if (sport === "ski" && $("basemap").value === "regobs") {
    $("terrainLegend").hidden = true;
    return;
  }
  const terrain = Number($("terrain").value);
  $("terrainLegend").hidden = !terrain;
  $("terrainLegend").textContent =
    terrain === 1
      ? "NVE · Yellow ≥30°, amber ≥35°, orange ≥40°, red ≥45°, dark red ≥50°. Blue shows modelled avalanche runout. Coverage is limited to mapped parts of Norway."
      : "Estimated slope · Yellow ≥25°, amber ≥30°, orange ≥35°, red ≥40°, dark red ≥45°. Derived from Mapzen elevation at zoom 12. Sampling is about 38 m × cosine of latitude. Source detail varies. No runout layer.";
  if (!terrain) return;
  const regional = widthChoice() === 768;
  if (regional)
    $("terrainLegend").textContent =
      terrain === 1
        ? "Regional NVE overview · Coarse sampling can omit hazards."
        : "Regional slope overview · Mapzen zoom 9. Coarse sampling can omit steep terrain.";
  if (!area) {
    $("layerStatus").textContent = "Select an area to preview terrain.";
    return;
  }
  $("layerStatus").textContent = "Preparing terrain…";
  for (let i = 0; i < 18; i++) {
    if (ticket !== serial) return;
    const r = await api("preview", { ...area, terrain, side: widthChoice() });
    if (ticket !== serial) return;
    if (r.paths) {
      const ns = "http://www.w3.org/2000/svg";
      const svg = document.createElementNS(ns, "svg");
      const width = Math.min(96, widthChoice());
      const m = (96 - width) * 4;
      svg.setAttribute("viewBox", [m, m, width * 8, width * 8].join(" "));
      svg.setAttribute("preserveAspectRatio", "none");
      for (const [fill, d] of r.paths) {
        const shape = document.createElementNS(ns, "path");
        shape.setAttribute("d", d);
        shape.setAttribute("fill", fill);
        svg.append(shape);
      }
      overlay = L.svgOverlay(svg, extent(area), {
        opacity: 0.65,
        interactive: false,
      }).addTo(map);
      $("layerStatus").textContent =
        "Terrain preview · same slope classes as the watch";
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 4000));
  }
  $("layerStatus").textContent =
    "Terrain unavailable or still loading. No conclusions can be drawn from missing shading.";
}
async function tripList(id) {
  const r = await api("planner", { sport });
  $("trips").replaceChildren(
    new Option("No GPX selected", ""),
    ...r.trips.map(([key, title]) => new Option(title, key)),
  );
  if (sport === "ski") skiLibrary(r);
  $("trips").value = id || "";
  return r[sport];
}
async function showTrip(center) {
  route?.remove();
  const id = Number($("trips").value);
  $("deleteTrip").disabled = !id;
  if (sport === "ski") routeButtons(id);
  if (!id) {
    if (center) savePlan();
    return;
  }
  const r = await api("trip", { id, sport });
  if (!r.points && Number($("trips").value) === id) {
    await tripList();
    if (sport === "ski") routeButtons(0);
    notify("This route is no longer available.");
    return;
  }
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
      const m = (96 - widthChoice()) / 2;
      const low = Math.floor((Math.max(...vals) - 96 + m) / 8) * 8 + 8,
        high = Math.floor((Math.min(...vals) - m) / 8) * 8;
      if (low <= high) a[key] = Math.max(low, Math.min(high, a[key]));
    }
    if (sport === "ski" && !extent(a).contains(b)) {
      map.fitBounds(b, { padding: [20, 20], maxZoom: 15 });
      $("planState").textContent =
        "This route does not fit. Choose a larger watch area or a shorter route.";
      notify($("planState").textContent);
      return;
    }
    pickArea(a);
  }
}
$("trips").onchange = () => showTrip(true);
$("deleteTrip").onclick = async () => {
  const id = Number($("trips").value);
  if (id && confirm("Delete this route and remove it from all saved plans?")) {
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
// Only user actions write a plan. Keep rapid changes in selection order.
let saving = Promise.resolve();
function savePlan() {
  const plan = {
    sport,
    ...area,
    side: widthChoice(),
    terrain: alpine ? Number($("terrain").value) : 0,
    trip: Number($("trips").value) || null,
  };
  const status = $("planState");
  if (!tool) status.textContent = "Saving…";
  const request = saving.then(() => api("plan", plan));
  const current = request.then(
    () => {
      if (saving !== current) return;
      window.checkDelivery?.();
      if (!tool) status.textContent = "Saved.";
    },
    (err) => {
      if (saving !== current) return;
      status.textContent = "Not saved. " + err.message;
      notify(status.textContent);
    },
  );
  saving = current;
  return current;
}
window.planInit = async () => {
  if (!alpine) providerStatus();
  if (sport === "ski" && initial) watchReport();
  if (initial) {
    if (alpine) {
      $("legend").hidden = true;
      if (area) map.fitBounds(extent(area));
    }
    return;
  }
  initial = true;
  if (!alpine) await providerSetup();
  if (alpine) {
    grid.remove();
    map.setView([64, 14], 5, { animate: false });
  }
  markers = L.layerGroup().addTo(map);
  setupPicker();
  if (sport === "ski") initSkiPlanner();
  const config = await tripList();
  if (sport === "ski") {
    $("side").value = String(config.side || 96);
    skiControls();
  }
  $("trips").value = config.trip || "";
  $("terrain").value = String(config.terrain ?? (alpine ? 2 : 0));
  choose(config.x == null ? null : { x: config.x, y: config.y });
  await showTrip(false);
  map.on("click", async (e) => {
    const prev = tool;
    if (!prev) return;
    if (prev === "draw") return addRoutePoint(e.latlng);
    if (prev === "area") return pickArea(square(e.latlng));
    arm(null);
    if (prev === "spot") {
      const [x, y] = point(e.latlng),
        kind = Number($("kind").value);
      if (
        confirm(
          "Share an unverified " +
            names[kind].toLowerCase() +
            " report at " +
            e.latlng.lat.toFixed(5) +
            ", " +
            e.latlng.wrap().lng.toFixed(5) +
            (sport === "ski"
              ? " indefinitely with signed-in users of both mountain apps? You can withdraw it later."
              : " for 30 days?"),
        )
      ) {
        await api("spot-add", { x, y, kind, sport });
        await reportList();
      }
    }
  });
  // Leaflet pans to fit a popup. Rebuilding the markers while it moves
  // would dismiss the vote and withdrawal controls.
  if (alpine) {
    map.on("popupopen", () => {
      spotPopup = true;
    });
    map.on("popupclose", () => {
      spotPopup = false;
      reportList();
    });
    map.on("moveend", () => {
      if (!spotPopup) reportList();
    });
  }
  await reportList();
};

const callback = new URLSearchParams(location.search);
if (callback.has("state") && (callback.has("code") || callback.has("error")))
  history.replaceState(null, "", location.pathname);
if ($("strava")) {
  $("strava").onclick = async () => {
    const r = await api("strava-start");
    location.assign(r.url);
  };
  $("stravaStop").onclick = async () => {
    if (
      !confirm(
        "Stop importing and remove Strava routes from your history? Your tiles will stay on Pikos.",
      )
    )
      return;
    await api("strava-disconnect");
    $("stravaReport").textContent =
      "Disconnected. To revoke access on Strava too, go to My Apps in Strava settings.";
    await refresh();
  };
}
function providerStatus() {
  const link = user.stravaLink;
  $("stravaStop").hidden = !link;
  $("strava").hidden = !user.strava || (!!link && !link.error);
  $("strava").textContent = link
    ? "Reconnect with Strava"
    : "Connect with Strava";
  $("cloudInfo").textContent = !user.strava
    ? "Direct connection is unavailable. Import an exported Strava activities folder below."
    : !link
      ? "Allow read access to sync GPS runs from your latest 100 activities and check every two hours for new runs. Only Me activities are excluded. Pikos saves an encrypted authorization, activity IDs, simplified routes and visited tiles. Disconnect here at any time."
      : link.error ||
        (link.synced
          ? "Connected · " +
            link.runs +
            " runs · " +
            link.added +
            " new tiles · Last checked " +
            new Date(link.synced * 1000).toLocaleString()
          : "Connected · First import queued. Refresh in a minute to check progress.");
}
async function providerSetup() {
  if (!callback.has("state")) return;
  const args = Object.fromEntries(callback);
  callback.delete("state");
  window.runImport?.();
  $("stravaPanel").scrollIntoView();
  $("stravaReport").textContent = "Connecting to Strava…";
  try {
    await api("strava-import", args);
    $("stravaReport").textContent = "";
    await refresh();
  } catch (err) {
    $("stravaReport").textContent = err.message;
  }
}
let estimateId = 0;
function showMapSize(bytes, watches, compactBytes) {
  const label = $("mapSize");
  const lines = [];
  let warn = false;
  for (const w of watches.length ? watches : [null]) {
    const compact = w?.model === "fr55";
    const n = (compact ? compactBytes : bytes) ?? bytes ?? w?.used;
    const prefix = watches.length > 1 ? w.model.toUpperCase() + " · " : "";
    const size = n < 5243 ? "<0.01 MiB" : (n / 1048576).toFixed(2) + " MiB";
    const change =
      sport === "ski"
        ? widthChoice() > 32
          ? "Choose a smaller area."
          : "Turn off the slope layer."
        : sport === "run" && w?.capacity <= 262144
          ? "Tile Run can still show the nearest target without roads."
          : "Choose another area.";
    if (bytes == null && w?.state === "full") {
      if (sport !== "ski") lines.push(prefix + "Map won’t fit. " + change);
      warn = true;
    } else if (n > 0) {
      const subject = prefix + "The map takes up " + size;
      if (!w) lines.push(subject + ". Open the watch app to check fit.");
      else if (
        n >
        w.capacity - (compact ? 32768 : w.capacity <= 262144 ? 49152 : 131072)
      ) {
        lines.push(subject + " and won’t fit. " + change);
        warn = true;
      } else if (bytes != null && n > w.free) {
        lines.push(subject + " and may not fit. " + change);
        warn = true;
      } else lines.push(subject + " and will probably fit on your device.");
    }
  }
  label.textContent = lines.join("\n");
  label.hidden = !lines.length;
  label.classList.toggle("fitAlert", warn);
}
async function estimateMap() {
  const id = ++estimateId,
    label = $("mapSize");
  const selected = area || (sport === "ski" ? lastArea : null);
  if (!selected) {
    if (sport === "run") {
      label.hidden = true;
      return;
    }
    const reports = user.devices
      .map(([, , r]) => r)
      .filter((r) => r?.sport === sport);
    showMapSize(null, reports);
    return;
  }
  label.hidden = false;
  label.classList.remove("fitAlert");
  label.textContent = "Checking map size…";
  try {
    for (let count = 0; count < 32; count++) {
      const data = await api("map-size", {
        sport,
        x: selected.x,
        y: selected.y,
        side: widthChoice(),
        terrain: alpine ? Number($("terrain").value) : 0,
      });
      if (id !== estimateId) return;
      if (data.waiting) {
        label.textContent = "Preparing map…";
        await new Promise((resolve) => setTimeout(resolve, 5000));
        if (id !== estimateId) return;
        continue;
      }
      showMapSize(data.bytes, data.watches, data.compactBytes);
      return;
    }
    label.textContent = "Size unavailable. Reopen the page to check again.";
  } catch {
    if (id === estimateId) label.textContent = "Map size unavailable.";
  }
}
