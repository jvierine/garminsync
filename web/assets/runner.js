"use strict";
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
    "Setup · pair or install Tile Run",
    $("phone"),
    $("download"),
  );
  guide.id = "guide";
  const download = $("download");
  const instructions = fold(
    "Show detailed instructions and screenshots",
    $("phone"),
    download.querySelector(".screens"),
    download.querySelector(".provenance"),
  );
  instructions.id = "setupInstructions";
  guide.append(instructions);
  const guestPair = document.createElement("button");
  guestPair.className = "primary";
  guestPair.textContent = "Sign in to enter your pairing code";
  guestPair.onclick = openLink;
  download.before(guestPair);
  download.querySelector("small").remove();
  download.querySelector("h2").textContent = "Install Tile Run";
  const steps = download.querySelector(".instructions");
  steps.remove();
  const hint = document.createElement("p");
  hint.textContent =
    "Copy TILERUN.PRG to GARMIN/APPS by USB, then eject the watch.";
  download.querySelector("h2").after(hint);
  const controls = $("controls");
  instructions.append(controls, controls.nextElementSibling);

  document.querySelector(".hero .primary").href = "#download";
  const totals = dashboard.querySelector(".stats");
  totals.prepend(document.createElement("strong"));
  totals.firstChild.textContent = "Your coverage";
  totals.append($("refresh"));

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
  $("join").textContent = "Enter pairing code";
  const panel = $("linkPanel"),
    formCode = $("pair").elements.code;
  panel.querySelector("h3").textContent = "Enter pairing code";
  panel.querySelector("p").textContent =
    "Open Tile Run on your watch. Type the 8 characters shown there within 10 minutes. Keep Garmin Connect open on your phone.";
  formCode.placeholder = "8 characters";
  formCode.setAttribute("aria-label", "Watch pairing code");
  formCode.setAttribute("autocomplete", "one-time-code");
  formCode.oninput = () => ($("pairError").textContent = "");
  $("pair").querySelector("button").textContent = "Pair watch";
  $("pair").querySelector("button").className = "primary";
  panel.append(panel.querySelector("a"));
  $("linkWatch").onclick = () => {
    $("devices").hidden = !$("devices").hidden;
    $("linkWatch").setAttribute("aria-expanded", String(!$("devices").hidden));
  };
  $("linkWatch").setAttribute("aria-controls", "devices");
  $("linkWatch").setAttribute("aria-expanded", "false");
  $("devices").hidden = true;
  setup.querySelector("a").remove();
  setup.prepend($("testSync"));
  $("linkWatch").classList.add("primary");
  right.append(title, panel, status, setup, $("devices"), $("testResult"));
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
  const nav = $("runNav"),
    imports = $("importPage"),
    scores = $("scoresPage"),
    settings = $("accountPage");
  const overview = document.createElement("div");
  const pages = {
    overview,
    activities: $("activityPage"),
    import: imports,
    scores,
    settings,
    setup: guide,
  };
  overview.append(totals, desk, $("layerStatus"));
  dashboard.prepend($("accountNav"), overview);
  const login = dashboard.querySelector(":scope > .row");
  login.querySelector("h2").remove();
  $("loginCard").append(login);
  imports.append($("stravaPanel"), $("files").closest("article"));
  $("privacy")
    .querySelector("summary")
    .after(
      Object.assign(document.createElement("p"), {
        textContent:
          "High scores show your display name and scores to signed-in runners by default. Change your name or opt out under Account.",
      }),
    );
  const setupLinks = ["phone", "connect", "download", "guide", "usb"];
  let active,
    version = 0;
  function route() {
    const hash = location.hash.slice(1);
    const help = setupLinks.includes(hash);
    if (hash === "kml" || hash === "privacy") $(hash).open = true;
    if (help || hash === "setup") guide.open = true;
    if (["phone", "usb", "connect"].includes(hash)) instructions.open = true;
    else if (hash === "setup") instructions.open = false;
    if (user && nav.parentElement !== dashboard) {
      const page = help
        ? "setup"
        : hash === "kml"
          ? "import"
          : hash === "privacy"
            ? "settings"
            : Object.hasOwn(pages, hash)
              ? hash
              : "overview";
      if (tool && page !== "overview") arm(null);
      for (const [id, node] of Object.entries(pages)) node.hidden = id !== page;
      const account = ["settings", "setup", "import"].includes(page);
      $("accountNav").hidden = !account;
      for (const link of $("accountNav").children) {
        if (link.hash === "#" + page) link.setAttribute("aria-current", "page");
        else link.removeAttribute("aria-current");
      }
      if (active === "activities" && page !== "activities")
        window.leaveActivities();
      if (page === "activities" && active !== page) loadActivities();
      for (const link of nav.children) {
        if (link.hash === "#" + (account ? "settings" : page))
          link.setAttribute("aria-current", "page");
        else link.removeAttribute("aria-current");
      }
      // Keep a single pairing form so typed codes survive navigation.
      if (page === "setup") {
        guide.open = true;
        if (panel.parentNode !== guide) download.before(panel);
        panel.hidden = false;
      } else if (panel.parentNode === guide) {
        title.after(panel);
        panel.hidden = !$("testSync").hidden;
      }
      if (page === "scores") loadScores();
      else version++;
      if (page === "overview") {
        map.invalidateSize({ pan: false });
        if (active && active !== page) delivery();
      }
      if (active !== page || hash === "setup") window.scrollTo(0, 0);
      active = page;
    }
    if (!user && hash === "setup") guide.scrollIntoView();
    if (help || hash === "kml" || hash === "privacy") $(hash)?.scrollIntoView();
  }
  window.addEventListener("hashchange", () => {
    if (location.hash === "#link") openLink();
    else route();
  });
  route();
  window.runRefresh = () => {
    $("see").hidden = true;
    if (nav.parentElement === dashboard) {
      const watchShortcut = document.createElement("button");
      watchShortcut.id = "watchShortcut";
      watchShortcut.textContent = "Enter pairing code";
      watchShortcut.className = "primary";
      watchShortcut.onclick = openLink;
      document.querySelector("header").append(nav, watchShortcut);
      $("loginCard").append($("account"));
      settings.append($("privacy"));
      $("privacy").querySelector("summary").textContent =
        "Privacy and account deletion";
      imports.append($("kml"));
      overview.append($("mapGuide"));
      guestPair.remove();
      guide.classList.add("signedGuide");
      fillProfile();
    }
    const unpaired = $("testSync").hidden;
    $("watchShortcut").hidden = !unpaired;
    right.classList.toggle("unpaired", unpaired);
    title.hidden = setup.hidden = status.hidden = unpaired;
    if (unpaired) {
      panel.hidden = false;
      $("devices").hidden = true;
      $("linkWatch").setAttribute("aria-expanded", "false");
    }
    $("big").nextSibling.textContent =
      $("big").textContent === "1" ? " Tile" : " Tiles";
    $("mini").nextSibling.textContent =
      $("mini").textContent === "1" ? " Tileinho" : " Tileinhos";
    route();
  };
  function show(page) {
    history.replaceState(null, "", "#" + page);
    route();
  }
  window.runMap = () => show("overview");
  window.runImport = () => show("import");

  function fillProfile() {
    $("scoreName").value = user.profile.name;
    $("listed").checked = user.profile.listed;
  }
  const form = $("scoreForm");
  form.oninput = () => ($("savedProfile").textContent = "");
  form.onsubmit = async (e) => {
    e.preventDefault();
    const message = $("savedProfile");
    message.textContent = "Saving…";
    for (const el of form.elements) el.disabled = true;
    try {
      user.profile = await api("profile", {
        name: $("scoreName").value,
        listed: $("listed").checked,
      });
      fillProfile();
      message.textContent = user.profile.listed
        ? "Saved"
        : "Saved. You’re hidden from all lists.";
      if (active === "scores") loadScores();
    } catch (error) {
      message.textContent = error.message;
    } finally {
      for (const el of form.elements) el.disabled = false;
    }
  };

  function board(title, entries, square = false) {
    const card = document.createElement("article");
    card.append(
      Object.assign(document.createElement("h3"), { textContent: title }),
    );
    if (!entries.length) {
      card.append("No visits yet.");
      return card;
    }
    const table = document.createElement("table");
    table.setAttribute("aria-label", title);
    const header = table.createTHead().insertRow();
    for (const label of ["Rank", "Runner", square ? "Square" : title]) {
      const th = document.createElement("th");
      th.textContent = label;
      header.append(th);
    }
    const body = table.createTBody();
    for (const entry of entries) {
      const row = body.insertRow();
      row.insertCell().textContent = entry.rank.toLocaleString();
      row.insertCell().textContent = entry.name;
      row.insertCell().textContent = square
        ? entry.points + " × " + entry.points
        : entry.points.toLocaleString();
      if (entry.me) {
        row.className = "mine";
        row.cells[1].append(
          Object.assign(document.createElement("small"), {
            textContent: "You",
          }),
        );
      }
    }
    card.append(table);
    return card;
  }
  let view = "points",
    rankings;
  const rules = {
    points: "Total points across runs. The week starts Monday at 00:00 UTC.",
    coverage: "Unique visits across all activities and imports.",
    best: "Most distinct cells and largest squares in a single activity, all time.",
    week: "Best single activity since Monday at 00:00 UTC.",
  };
  function showScores() {
    for (const button of $("periods").children) {
      button.setAttribute("aria-pressed", String(button.dataset.view === view));
    }
    $("scoreRule").textContent = rules[view];
    if (!rankings) return;
    const data = view === "coverage" ? rankings : rankings[view];
    if (view === "points") {
      $("boards").replaceChildren(
        board("Lifetime", data.lifetime),
        board("This week", data.week),
      );
      return;
    }
    $("boards").replaceChildren(
      board("Tiles", data.tiles),
      board("Tileinhos", data.minis),
      board("Ubertile", data.ubertile, true),
      board("Ubertileinho", data.uber, true),
    );
  }
  for (const button of $("periods").children)
    button.onclick = () => {
      view = button.dataset.view;
      showScores();
    };
  async function loadScores() {
    rankings = null;
    showScores();
    const seq = ++version;
    const visibility = $("scoreVisibility"),
      status = $("scoreStatus"),
      boards = $("boards");
    visibility.replaceChildren(
      user.profile.listed
        ? "Your display name is " + user.profile.name + ". "
        : "You’re hidden from all lists. ",
      Object.assign(document.createElement("a"), {
        href: "#settings",
        textContent: "Edit in Account",
      }),
    );
    boards.replaceChildren();
    status.textContent = "Loading scores…";
    try {
      const result = await api("scores");
      if (seq !== version) return;
      status.textContent = "";
      rankings = result;
      showScores();
    } catch (error) {
      if (seq === version) status.textContent = error.message;
    }
  }

  $("pick").textContent = "Pick on map";
  $("refresh").textContent = "Refresh";
  $("scale").options[0].textContent = "Auto grid";
  let serial = 0,
    shown = null;
  async function delivery() {
    if (!user || document.hidden || overview.hidden) return;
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
      if (!watches.length && !$("testSync").hidden) {
        line("Linked", "Open Tile Run with Garmin Connect running.");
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
