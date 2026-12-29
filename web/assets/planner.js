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
    "Save your map and reopen the watch app with the phone connected. Check the layer and route before leaving coverage. Pause to see distance, total ascent and peak speed. Save to Garmin.";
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
  estimateMap();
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
$("terrain").onchange = () => {
  preview();
  estimateMap();
};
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
    " reports in " +
    (area ? "the selected area." : "the area around map centre.");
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
        await reportList();
      };
      card.append(b);
    }
    const title = names[k] + (no ? " · disputed" : "");
    L.marker(pos([x, y]), {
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
  const terrain = Number($("terrain").value);
  $("terrainLegend").hidden = !terrain;
  $("terrainLegend").textContent =
    terrain === 1
      ? "NVE · Yellow ≥30°, amber ≥35°, orange ≥40°, red ≥45°, dark red ≥50°. Blue shows modelled avalanche runout. Coverage is limited to mapped parts of Norway."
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
    if (r.paths) {
      const ns = "http://www.w3.org/2000/svg";
      const svg = document.createElementNS(ns, "svg");
      svg.setAttribute("viewBox", "0 0 768 768");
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
  window.checkDelivery?.();
  $("planState").textContent =
    (area ? "Fixed area" : "Auto GPS") +
    " saved. Reopen " +
    product +
    " with your phone connected to sync.";
};
window.planInit = async () => {
  if (!alpine) providerStatus();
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
  map.on("moveend", () => {
    if (!area) reportList();
  });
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
        "Stop importing Strava runs? Your existing tiles will stay on Pikos.",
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
      ? "Allow read access to sync GPS runs from your latest 100 activities and check every two hours for new runs. Only Me activities are excluded. Pikos saves an encrypted authorization, activity IDs and visited tiles. Disconnect here at any time."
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
async function estimateMap() {
  const id = ++estimateId,
    label = $("mapSize");
  label.hidden = !area;
  if (!area) return;
  label.textContent = "Checking selected map size…";
  const size = (n) =>
    n < 1048576
      ? Math.ceil(n / 1024) + " KiB"
      : (n / 1048576).toFixed(2) + " MiB";
  try {
    for (let count = 0; count < 32; count++) {
      const data = await api("map-size", {
        sport,
        ...area,
        terrain: alpine ? Number($("terrain").value) : 0,
      });
      if (id !== estimateId) return;
      if (data.waiting) {
        label.textContent =
          "Preparing map. Size unknown until the map is built.";
        await new Promise((resolve) => setTimeout(resolve, 5000));
        if (id !== estimateId) return;
        continue;
      }
      const lines = [
        "Vector map · " +
          size(data.bytes) +
          (data.partial ? " · limited road detail" : ""),
      ];
      if (!data.watches.length)
        lines.push("Open the linked watch app to check available space.");
      for (const w of data.watches) {
        const verdict =
          data.bytes <= w.free
            ? "Should fit"
            : data.bytes > w.capacity - 131072
              ? "Too large"
              : "May fit after replacing cached data";
        lines.push(
          w.model.toUpperCase() +
            " · " +
            verdict +
            " · " +
            size(w.free) +
            " free at last report",
        );
      }
      lines.push(
        "Phone relays " +
          data.pages +
          " map packets, up to " +
          size(data.maxPage) +
          " each. Phone storage is not reported.",
      );
      label.textContent = lines.join("\n");
      return;
    }
    label.textContent = "Size unavailable. Reopen the page to check again.";
  } catch {
    if (id === estimateId)
      label.textContent = "Could not estimate map size. Fit is unknown.";
  }
}
