"use strict";
let lastArea,
  watchOutline,
  skiPoll = 0;
const sizeName = { 32: "Small", 64: "Medium", 96: "Large", 768: "Regional" };
const when = (t) => new Date(t * 1000).toLocaleString();
const memory = (n) => (n / 1048576).toFixed(2) + " MiB";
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
  $("auto").hidden = $("storage").hidden = true;
  $("skiOptions").hidden = $("skiStatus").hidden = false;
  $("pick").textContent = "Choose fixed area";
  $("follow").onchange = () => {
    arm(null);
    if ($("follow").checked) {
      if (
        $("trips").value &&
        !confirm(
          "Follow watch GPS instead of the fixed route? The GPX will stay in your library.",
        )
      ) {
        $("follow").checked = false;
        return;
      }
      $("auto").click();
    } else if (lastArea) {
      choose({ x: lastArea.x, y: lastArea.y });
    } else {
      choose(square(map.getCenter()), false);
      arm("area");
    }
  };
  $("side").onchange = () => choose(area);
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
    const { watches, plan } = await api("ski-status");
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
          "Map won’t fit. Choose a smaller area, save and reopen Skimo. If already on Small, turn off the slope layer.",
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
          (a.automatic ? "Watch GPS" : "Fixed area") +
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
      item(
        card,
        "p",
        "Last contact " +
          when(w.seen) +
          " · " +
          memory(w.free) +
          " free of " +
          memory(w.capacity) +
          " app storage (estimated)",
      );
    }
    item(
      frag,
      "p",
      "Saved on Pikos · " +
        (plan.x == null ? "Follow watch GPS" : "Fixed area") +
        " · " +
        sizeName[plan.side || 96] +
        ". Open Skimo near your phone to sync.",
    );
    if (target.textContent !== frag.textContent) target.replaceChildren(frag);
    sizes();
    if (!area && (lastArea?.x !== before?.x || lastArea?.y !== before?.y))
      estimateMap();
  } catch {
    if (seq === skiPoll)
      target.textContent = "Watch status unavailable. Retrying automatically.";
  }
}
