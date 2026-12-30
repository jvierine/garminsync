"use strict";
let lastArea,
  watchOutline,
  skiPoll = 0;
const sizeName = { 32: "Small", 64: "Medium", 96: "Large", 768: "Regional" };
const when = (t) => new Date(t * 1000).toLocaleString();
function mapWidth(a, side) {
  const centre = extent(a, side).getCenter();
  return (
    ((side * 305.748 * Math.cos((centre.lat * Math.PI) / 180)) / 1000).toFixed(
      1,
    ) + " km"
  );
}
function sizes() {
  $("regionalHelp").hidden = widthChoice() !== 768;
  const a = area || lastArea;
  for (const option of $("side").options) {
    option.textContent =
      sizeName[option.value] +
      (a
        ? " · " + mapWidth(a, Number(option.value)) + " wide"
        : option.value === "768"
          ? " · 8× Large"
          : "");
  }
}
function skiControls() {
  $("skiOptions").hidden = $("skiStatus").hidden = false;
  $("side").onchange = () => {
    if (tool === "area") {
      sizes();
      moveDraft();
    } else if ($("trips").value) {
      sizes();
      showTrip(true);
    } else {
      choose(area);
      savePlan();
    }
  };
  window.checkDelivery = watchReport;
  watchReport();
  setInterval(() => {
    if (user && !document.hidden) watchReport();
  }, 12000);
  document.addEventListener("visibilitychange", () => {
    if (user && !document.hidden) watchReport();
  });
}
async function watchReport() {
  const seq = ++skiPoll;
  const target = $("skiStatus");
  try {
    const { watches } = await api("ski-status");
    if (seq !== skiPoll) return;
    const frag = document.createDocumentFragment();
    function item(root, tag, text, cls = "") {
      const el = document.createElement(tag);
      el.textContent = text;
      el.className = cls;
      root.append(el);
      return el;
    }
    item(frag, "strong", "On your watch");
    if (!watches.length)
      item(
        frag,
        "p",
        "No Skimo report yet. Open Skimo on your watch with Garmin Connect running. Link the code once, then wait for GPS outdoors.",
      );
    const before = lastArea;
    lastArea = watches.find((w) => w.area)?.area;
    if (!lastArea) {
      watchOutline?.remove();
    }
    for (const w of watches) {
      const a = w.area,
        card = item(frag, "div", "", "skiCard");
      const incomplete =
        a &&
        Object.values(a.layers).some((l) => ["failed", "partial"].includes(l));
      const pending = a && Object.values(a.layers).includes("pending");
      const ready =
        a && a.matches && !incomplete && !pending && w.state === "cached";
      const title =
        w.state === "full"
          ? "Storage full"
          : !a
            ? "Map unconfirmed"
            : !a.matches
              ? "Saved changes pending"
              : incomplete
                ? "Partial map"
                : pending
                  ? "Downloading map"
                  : ready
                    ? "Map confirmed"
                    : "Awaiting confirmation";
      item(
        card,
        "b",
        w.model.toUpperCase() + " · " + title,
        ready ? "good" : "",
      );
      if (w.state === "full")
        item(
          card,
          "p",
          "Choose a smaller area or turn off the slope layer.",
          "fitAlert",
        ).setAttribute("role", "alert");
      if (a) {
        const label = [
          "No slope layer",
          "NVE slope + runout",
          "Estimated slope",
        ][a.terrain];
        item(
          card,
          "p",
          (a.automatic ? "Watch GPS" : "Selected area") +
            " · " +
            sizeName[a.side] +
            " · " +
            mapWidth(a, a.side) +
            " wide · " +
            (a.route || "No route") +
            " · " +
            a.hazards +
            " danger spots",
        );
        const layers = item(card, "div", "", "skiLayers");
        for (const [key, name] of [
          ["roads", "Roads"],
          ["terrain", label],
          ["contours", "Contours"],
        ]) {
          const state = a.layers[key];
          item(
            layers,
            "span",
            name + " · " + state,
            state === "ready" ? "good" : state === "off" ? "" : "attention",
          );
        }
        item(card, "small", "Map report " + when(w.stamp));
        item(card, "button", "Show on map").onclick = () => {
          watchOutline?.remove();
          watchOutline = L.rectangle(extent(a, a.side), {
            color: "#2464b2",
            weight: 3,
            fill: false,
            interactive: false,
          }).addTo(map);
          map.fitBounds(watchOutline.getBounds(), { padding: [14, 14] });
          $("map").scrollIntoView({ block: "center" });
        };
      } else
        item(
          card,
          "p",
          "Install the latest SKIMO.PRG and open Skimo to confirm the area and layers.",
        );
    }
    if (target.textContent !== frag.textContent) target.replaceChildren(frag);
    sizes();
    if (!area && (lastArea?.x !== before?.x || lastArea?.y !== before?.y))
      estimateMap();
  } catch {
    if (seq === skiPoll)
      target.textContent = "Watch status unavailable. Retrying automatically.";
  }
}

// The same route library feeds the browser and the watch plan.
let skiShared = new Set(),
  skiOwned = new Set(),
  draftLine,
  draftPoints = [];
function skiLibrary(data) {
  skiShared = new Set(data.shared.map(([id]) => id));
  skiOwned = new Set(data.trips.map(([id]) => id));
  const list = $("trips");
  list.replaceChildren(new Option("No route selected", ""));
  for (const [name, items] of [
    ["My routes", data.trips],
    ["Community routes", data.shared.filter(([, , own]) => !own)],
  ]) {
    if (!items.length) continue;
    const group = document.createElement("optgroup");
    group.label = name;
    for (const [id, title] of items) group.append(new Option(title, id));
    list.append(group);
  }
}
function routeButtons(id) {
  const own = skiOwned.has(id),
    shared = skiShared.has(id);
  $("shareRoute").hidden = $("deleteTrip").hidden = !own;
  $("shareRoute").textContent = shared ? "Stop sharing" : "Share route";
  $("routePrivacy").textContent = !id
    ? "Routes are private until you share them."
    : !own
      ? "Community route · Unverified. The owner can withdraw it."
      : shared
        ? "Shared with signed-in Skimo users."
        : "Private · Only you can see this route.";
}
function initSkiPlanner() {
  const library = $("trips").closest("article");
  library.id = "routeLibrary";
  library.querySelector("small").textContent = "MY ROUTES & COMMUNITY";
  library.querySelector("h3").textContent = "Route library";
  library.querySelector("p").textContent =
    "Select a route to plan your watch map. GPX imports use one continuous track or route, simplified to 240 points.";
  $("trips").setAttribute("aria-label", "Choose route");
  const share = document.createElement("button");
  share.id = "shareRoute";
  const privacy = document.createElement("p");
  privacy.id = "routePrivacy";
  privacy.setAttribute("role", "status");
  $("deleteTrip").before(privacy, share);
  $("deleteTrip").textContent = "Delete route";
  share.onclick = async () => {
    const id = Number($("trips").value),
      publish = !skiShared.has(id);
    if (
      !skiOwned.has(id) ||
      !confirm(
        publish
          ? "Share this route’s name and exact path with all signed-in Skimo users? Check the start and end for private locations. Others can sync the route to a watch."
          : "Remove this route from the community library and other users’ watch plans? Previously downloaded copies may remain offline.",
      )
    )
      return;
    share.disabled = true;
    try {
      await api("trip-share", { sport, id, share: publish });
      if (Number($("trips").value) === id) {
        await tripList(id);
        routeButtons(id);
      }
    } finally {
      share.disabled = false;
    }
  };
  $("startRoute").after($("kind"), $("reportSpot"));
  $("reportSpot").textContent = "Share danger spot";
  $("mapHelpContours").after($("regobsOptions"));
  $("mapHelpContours").textContent =
    "Select Varsom / Regobs for Norwegian slope and avalanche runout layers.";
  $("basemap").add(new Option("Norway · Varsom / Regobs", "regobs"), 1);
  const watchLayer = document.createElement("label");
  watchLayer.append("Watch terrain ", $("terrain"));
  $("skiOptions").append(watchLayer);
  $("basemap").addEventListener("change", () => {
    $("mapHelpContours").hidden = $("basemap").value === "regobs";
    $("regobsOptions").hidden = $("basemap").value !== "regobs";
    preview();
    updateNve();
  });
  $("skiRunout").onchange = $("skiSlope").onchange = updateNve;
  map.on("movestart", clearNve);
  map.on("moveend", updateNve);
  $("startRoute").onclick = () => {
    arm("draw");
    $("drawRoute").hidden = false;
    $("routeActions").hidden = true;
    route?.remove();
    for (const id of [
      "pick",
      "auto",
      "side",
      "trips",
      "gpx",
      "shareRoute",
      "deleteTrip",
    ])
      $(id).disabled = true;
    draftLine = L.polyline([], {
      color: "#074d71",
      weight: 5,
      interactive: false,
    }).addTo(map);
    updateDraft();
    $("drawRoute").scrollIntoView({ block: "start" });
  };
  $("cancelRoute").onclick = () => arm(null);
  $("undoPoint").onclick = () => {
    draftPoints.pop()?.remove();
    updateDraft();
  };
  $("drawRoute").onsubmit = async (e) => {
    e.preventDefault();
    const title = $("routeName").value.trim(),
      points = draftPoints.map((m) => point(m.getLatLng()));
    if (!title || points.length < 2 || new Set(points.map(String)).size < 2)
      return notify(
        "Give the route a name and add at least two distinct points.",
      );
    $("saveRoute").disabled = true;
    const current = draftLine;
    try {
      const result = await api("trip-add", { sport, title, points });
      if (current !== draftLine) return;
      arm(null);
      await tripList(result.id);
      await showTrip(true);
      notify(
        "Saved privately. Use Share route in the route library to share it.",
      );
    } finally {
      $("saveRoute").disabled = false;
    }
  };
}
function updateDraft() {
  const coords = draftPoints.map((m) => m.getLatLng());
  draftLine.setLatLngs(coords);
  const metres = coords
    .slice(1)
    .reduce((sum, pt, i) => sum + pt.distanceTo(coords[i]), 0);
  $("routeLength").textContent =
    coords.length + " / 240 points · " + (metres / 1000).toFixed(2) + " km";
  $("undoPoint").disabled = !coords.length;
  $("saveRoute").disabled = coords.length < 2;
}
function addRoutePoint(ll) {
  if (draftPoints.length >= 240)
    return notify("Route limit reached. Undo a point or save this route.");
  const marker = L.marker(ll, {
    draggable: true,
    icon: L.divIcon({ className: "skiPoint", iconSize: [18, 18] }),
  }).addTo(map);
  marker.on("drag", updateDraft);
  draftPoints.push(marker);
  updateDraft();
}
function endRouteDrawing() {
  draftLine?.remove();
  draftLine = null;
  for (const marker of draftPoints) marker.remove();
  draftPoints = [];
  $("routeActions").hidden = false;
  $("drawRoute").hidden = true;
  $("drawRoute").reset();
  for (const id of [
    "pick",
    "auto",
    "side",
    "trips",
    "gpx",
    "shareRoute",
    "deleteTrip",
  ])
    $(id).disabled = false;
  if (route && $("trips").value) route.addTo(map);
}

// Request NVE's separate mainland and Svalbard layers for the visible extent.
// An image is valid only at the bounds used to construct its request.
let nveImage, nveDelay;
function clearNve() {
  clearTimeout(nveDelay);
  nveImage?.remove();
  nveImage = null;
  $("nveState").textContent = "";
}
function updateNve() {
  clearNve();
  if ($("basemap").value !== "regobs") return;
  const slope = $("skiSlope").checked,
    runout = $("skiRunout").checked;
  $("nveLegend").textContent = [
    slope ? "Yellow to dark red · slopes from 30° to 50° and steeper." : "",
    runout
      ? "Blue · modelled avalanche runout. Avalanches can travel beyond the shading."
      : "",
  ]
    .filter(Boolean)
    .join(" ");
  if (!slope && !runout) return;
  const state = $("nveState");
  if (map.getZoom() < 9) {
    state.textContent = "Zoom in to see NVE terrain.";
    return;
  }
  state.textContent = "Loading NVE terrain…";
  nveDelay = setTimeout(() => {
    const b = map.getBounds(),
      size = map.getSize(),
      projection = L.CRS.EPSG3857;
    const a = projection.project(b.getSouthWest()),
      c = projection.project(b.getNorthEast());
    const layers = [
      ...(slope ? [1, 6] : []),
      ...(runout ? [2, 3, 4, 7, 8, 9] : []),
    ];
    const params = new URLSearchParams({
      bbox: [a.x, a.y, c.x, c.y].join(","),
      bboxSR: 3857,
      imageSR: 3857,
      size: size.x + "," + size.y,
      layers: "show:" + layers.join(","),
      format: "png32",
      transparent: true,
      f: "image",
    });
    const image = L.imageOverlay(
      "https://gis3.nve.no/arcgis/rest/services/wmts/Bratthet_med_utlop_2024/MapServer/export?" +
        params,
      b,
      {
        pane: "tilePane",
        zIndex: 10,
        opacity: 0.68,
        attribution: "© NVE",
        interactive: false,
      },
    );
    nveImage = image;
    image.on("load", () => {
      if (image === nveImage)
        state.textContent =
          "NVE · Norway and Svalbard. Unshaded areas may lack data.";
    });
    image.on("error", () => {
      if (image === nveImage) {
        image.remove();
        state.textContent = "NVE terrain unavailable. Shading is missing.";
      }
    });
    image.addTo(map);
  }, 220);
}
