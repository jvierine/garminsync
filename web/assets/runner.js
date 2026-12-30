// Keep the shared alpine controls out of the running dashboard.
if (sport === "run") {
  const dashboard = $("dashboard"),
    setup = dashboard.querySelector(".setup");
  function fold(title, ...items) {
    const box = document.createElement("details"),
      summary = document.createElement("summary");
    items[0].before(box);
    summary.textContent = title;
    box.append(summary, ...items);
    return box;
  }
  const guide = fold(
    "Install Tile Run · screenshots and downloads",
    $("phone"),
    $("download"),
  );
  guide.id = "guide";
  const openGuide = () => {
    if (location.hash === "#kml") {
      $("kml").open = true;
      $("kml").scrollIntoView();
      return;
    }
    if (
      ["#phone", "#connect", "#download", "#guide", "#usb"].includes(
        location.hash,
      )
    ) {
      guide.open = true;
      document.querySelector(location.hash).scrollIntoView();
    }
  };
  window.addEventListener("hashchange", openGuide);
  openGuide();
  document.querySelector(".hero .primary").href = "#download";
  $("see").textContent = "Setup";
  $("see").onclick = () => {
    guide.open = true;
    guide.scrollIntoView();
  };
  const profile = dashboard.firstElementChild;
  $("privacy").querySelector("summary").after(profile);
  profile.querySelector("h2").remove();
  const totals = dashboard.querySelector(".stats");
  totals.prepend(document.createElement("strong"));
  totals.firstChild.textContent = "Your coverage";
  totals.append($("refresh"));
  fold("Import KML, GPX or FIT", $("files").closest("article"));
  const desk = document.createElement("div");
  desk.className = "runDesk";
  const left = document.createElement("div"),
    right = document.createElement("aside");
  right.className = "watchSide";
  const status = document.createElement("div");
  status.setAttribute("role", "status");
  status.id = "delivery";
  const title = document.createElement("h3");
  title.textContent = "Your watch";
  setup.querySelector("a").remove();
  setup.prepend($("testSync"));
  $("linkWatch").classList.add("primary");
  right.append(title, status, setup, $("testResult"), $("linkPanel"));
  left.append(
    $("planTools"),
    $("planState"),
    $("mapSize"),
    $("map"),
    $("legend"),
    $("fit").parentElement,
    $("mapHelpContours"),
  );
  desk.append(left, right);
  dashboard.prepend(totals, desk);
  $("pick").textContent = "Pick on map";
  $("refresh").textContent = "Refresh";
  $("scale").options[0].textContent = "Auto grid";
  let serial = 0,
    shown = null;
  async function delivery() {
    if (!user || document.hidden) return;
    const seq = ++serial;
    try {
      const { watches, total } = await api("delivery");
      if (seq !== serial) return;
      const panel = document.createDocumentFragment();
      function line(label, value, style = "") {
        const row = document.createElement("div"),
          caption = document.createElement("b"),
          text = document.createElement("span");
        caption.textContent = label;
        text.textContent = value;
        row.className = style;
        row.append(caption, text);
        panel.append(row);
        return text;
      }
      if (!watches.length) {
        line(
          "Get connected",
          $("testSync").hidden
            ? "Open Tile Run on your watch and enter its code here."
            : "Linked. Open Tile Run with Garmin Connect running.",
        );
      }
      if (
        shown &&
        !watches.some(
          (w) =>
            w.id === shown.id &&
            w.area?.x === shown.area.x &&
            w.area?.y === shown.area.y,
        )
      ) {
        watchOutline?.remove();
        shown = null;
      }
      for (const w of watches) {
        const selected = w.fixed && w.matches;
        const state = {
          cached: selected ? "Selected map stored" : "Map stored",
          partial: "Partial map",
          full: "Storage full",
          tiles: "Tiles only",
          pending: "Grid only",
        };
        line(
          w.model.toUpperCase(),
          w.area ? state[w.roads] || "Grid only" : "Waiting for watch",
          w.area && w.roads === "cached" ? "ok" : "",
        );
        if (w.area) {
          const side = w.model === "fr55" ? 32 : 96;
          const button = document.createElement("button");
          button.type = "button";
          button.textContent = "Show on map";
          button.onclick = () => {
            arm(null);
            shown = w;
            watchOutline?.remove();
            watchOutline = L.rectangle(extent(w.area, side), {
              color: "#2464b2",
              weight: 3,
              fill: false,
              interactive: false,
            }).addTo(map);
            watchOutline.bindTooltip(
              w.model.toUpperCase() +
                " · " +
                (selected ? "Selected area" : "Watch area"),
              { permanent: true, direction: "center" },
            );
            map.fitBounds(watchOutline.getBounds(), { padding: [14, 14] });
            $("map").scrollIntoView({ block: "center" });
          };
          line(mapWidth(w.area, side) + " wide", "").append(button);
          if (w.fixed && !w.matches) {
            const notice = document.createElement("div");
            notice.textContent =
              "Your watch has a different map. The selected map will sync next time you open Tile Run with your watch connected to Garmin Connect on your phone.";
            panel.append(notice);
          }
        }
        if (w.world != null)
          line(
            "World history",
            w.world < 0
              ? "Not yet downloaded"
              : w.world === total
                ? total.toLocaleString() + " visits saved"
                : w.world.toLocaleString() +
                  " / " +
                  total.toLocaleString() +
                  " visits",
            w.world === total ? "ok" : "",
          );
      }
      status.replaceChildren(panel);
    } catch {
      status.textContent = "Can’t check the watch right now. Retrying…";
    }
  }
  window.checkDelivery = delivery;
  document.addEventListener("visibilitychange", delivery);
  setInterval(delivery, 10000);
}
