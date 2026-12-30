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
  $("devices").before($("storage"));
  setup.prepend($("testSync"));
  $("linkWatch").classList.add("primary");
  const areaBox = fold(
    "Change watch area",
    $("planTools"),
    $("planState"),
    $("mapSize"),
  );
  const gps = document.createElement("button");
  gps.textContent = "Follow watch GPS";
  gps.onclick = async () => {
    gps.disabled = true;
    try {
      await api("plan", { sport: "run", terrain: 0 });
      arm(null);
      choose(null);
      $("planState").textContent =
        "Auto GPS saved. Reopen Tile Run outdoors with Garmin Connect running.";
      notify($("planState").textContent);
      await delivery();
    } finally {
      gps.disabled = false;
    }
  };
  gps.hidden = true;
  right.append(
    title,
    status,
    gps,
    setup,
    $("testResult"),
    $("linkPanel"),
    areaBox,
  );
  left.append(
    $("map"),
    $("legend"),
    $("fit").parentElement,
    $("mapHelpContours"),
  );
  desk.append(left, right);
  dashboard.prepend(totals, desk);
  $("savePlan").textContent = "Save area";
  $("pick").textContent = "Pick on map";
  $("auto").textContent = "Use GPS";
  $("refresh").textContent = "Refresh";
  $("scale").options[0].textContent = "Auto grid";
  let serial = 0;
  async function delivery() {
    if (!user || document.hidden) return;
    const seq = ++serial;
    try {
      const { watches, total } = await api("delivery");
      if (seq !== serial) return;
      gps.hidden = !watches.some((w) => w.fixed);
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
      }
      if (!watches.length) {
        line(
          "Get connected",
          $("testSync").hidden
            ? "Open Tile Run on your watch and enter its code here."
            : "Linked. Open Tile Run with Garmin Connect running.",
        );
      }
      for (const w of watches) {
        const matched = w.matches && w.received;
        const current =
          matched && w.big === w.expectedBig && w.mini === w.expectedMini;
        const ready = current && w.roads === "cached";
        const counts = (a, b) =>
          a.toLocaleString() +
          (a === 1 ? " Tile · " : " Tiles · ") +
          b.toLocaleString() +
          (b === 1 ? " Tileinho" : " Tileinhos");
        line(
          w.model.toUpperCase(),
          !w.received
            ? "Waiting for watch"
            : !w.matches
              ? "Different area on watch"
              : !current
                ? "New tiles available"
                : ready
                  ? "Up to date"
                  : "Tiles synced",
          ready ? "ok" : "",
        );
        line(
          w.fixed ? "Saved area" : "GPS area",
          matched
            ? "Received " + new Date(w.received * 1000).toLocaleString()
            : w.fixed
              ? "Saved on Pikos"
              : "Waiting for GPS",
        );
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
        if (w.fixed || w.matches)
          line("Visited in this area", counts(w.expectedBig, w.expectedMini));
        line(
          "On watch",
          w.received
            ? counts(w.big, w.mini) + (matched ? "" : " · other area")
            : "Not confirmed",
          current ? "ok" : "",
        );
        line(
          "Roads",
          !matched
            ? "Not confirmed"
            : {
                cached: "Downloaded",
                partial: "Partial · some detail missing",
                full: "Storage full",
                pending: "Downloading…",
              }[w.roads] || "Waiting",
          ready ? "ok" : "",
        );
        if (!current)
          line(
            "Next step",
            !w.matches && w.received
              ? "Watch followed GPS outside the saved area. Change the area below or use GPS."
              : "Open or reopen Tile Run with Garmin Connect running. Keep the watch app open.",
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
  $("savePlan").addEventListener("click", () => {
    areaBox.open = true;
  });
}
