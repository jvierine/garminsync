"use strict";
const $ = (id) => document.getElementById(id);
let user, map, grid, registering, timeout;
function notify(s) {
  $("notice").hidden = false;
  $("notice").textContent = s;
  clearTimeout(timeout);
  timeout = setTimeout(() => ($("notice").hidden = true), 6000);
}
async function api(action, data = {}) {
  const file = data instanceof File;
  const res = await fetch("/tilerun/api/" + action, {
    method: "POST",
    headers: {
      "Content-Type": file ? "application/octet-stream" : "application/json",
    },
    body: file ? data : JSON.stringify(data),
  });
  if (res.status === 401 && action === "me") return null;
  if (res.status === 413) throw Error("Choose a file smaller than 16 MiB.");
  const result = await res.json();
  if (!res.ok) throw Error(result.error || "Request failed");
  return result;
}
window.addEventListener("unhandledrejection", (e) => notify(e.reason.message));
let googleScript,
  attempt = 0;
async function googleButton(link) {
  const current = ++attempt;
  const target = $("googleButton");
  target.replaceChildren();
  $("googleNote").textContent = link
    ? "Choose a Google account to use with your current coverage and watches."
    : "Already have a username? Sign in with it first, then select Link Google to keep your tiles.";
  try {
    if (!googleScript) {
      googleScript = new Promise((resolve, reject) => {
        const script = document.createElement("script");
        script.src = "https://accounts.google.com/gsi/client";
        script.onload = resolve;
        script.onerror = () => {
          googleScript = null;
          reject(Error("Google unavailable"));
        };
        document.head.append(script);
      });
    }
    const [config] = await Promise.all([
      api("google-start", { link }),
      googleScript,
    ]);
    if (current !== attempt || !$("auth").open) return;
    google.accounts.id.initialize({
      client_id: config.client,
      nonce: config.nonce,
      auto_select: false,
      callback: async ({ credential }) => {
        if (current !== attempt || !$("auth").open) return;
        try {
          await api("google", { credential, link, nonce: config.nonce });
          $("auth").close();
          await refresh();
          if ($("linkPanel").hidden) window.scrollTo(0, 0);
        } catch (err) {
          $("problem").textContent = err.message;
          googleButton(link);
        }
      },
    });
    google.accounts.id.renderButton(target, {
      type: "standard",
      theme: "outline",
      size: "large",
      text: "continue_with",
      width: Math.min(358, target.clientWidth),
    });
  } catch {
    if (current === attempt)
      $("googleNote").textContent = "Google sign-in is currently unavailable.";
  }
}
$("auth").addEventListener("close", () => {
  attempt++;
  $("credentials").reset();
  $("googleButton").replaceChildren();
});
$("linkGoogle").onclick = () => {
  $("custom").hidden = true;
  $("title").textContent = "Link Google";
  $("problem").textContent = "";
  $("auth").showModal();
  googleButton(true);
};
function auth(create) {
  registering = create;
  $("custom").hidden = false;
  $("title").textContent = $("submit").textContent = create
    ? "Create account"
    : "Sign in";
  if (sport === "run" && location.hash === "#link")
    $("title").textContent = create
      ? "Create an account to pair your watch"
      : "Sign in to enter your pairing code";
  $("switch").textContent = create ? "Sign in" : "Create account";
  $("credentials").elements.password.autocomplete = create
    ? "new-password"
    : "current-password";
  $("problem").textContent = "";
  if (!$("auth").open) {
    $("auth").showModal();
    googleButton(false);
  }
}
$("join").onclick = () => auth(false);
$("see").onclick = () => {
  $("home").hidden = !$("home").hidden;
  $("see").textContent = $("home").hidden ? "Demo" : "Hide demo";
};
function openLink() {
  if (!user) {
    location.hash = "link";
    auth(false);
    return;
  }
  window.runMap?.();
  $("linkPanel").hidden = false;
  $("linkPanel").scrollIntoView({ block: "center" });
  $("pair").elements.code.focus({ preventScroll: true });
}
if ($("setupLink"))
  $("setupLink").onclick = (event) => {
    event.preventDefault();
    openLink();
  };
$("phoneLink").onclick = $("join").onclick = openLink;
$("linkWatch").onclick = () => {
  if ($("linkPanel").hidden) openLink();
  else $("linkPanel").hidden = true;
};
const states = {
  pending: "Connected · waiting for map",
  partial: "Partial map",
  full: "Storage full",
  tiles: "Tiles only",
  cached: "Map cached",
};
$("testSync").onclick = () => testSync();
async function testSync(pairing = false) {
  const result = $("testResult");
  $("testSync").disabled = true;
  result.hidden = false;
  result.textContent = pairing
    ? "Linked. Keep the watch app open. Waiting for its first report…"
    : "Checking connection…";
  result.scrollIntoView({ block: "nearest" });
  try {
    const before = pairing ? user.devices : (await api("watch-status")).devices;
    const seen = new Map(before.map(([id, , r]) => [id, r?.seen || 0]));
    if (!pairing)
      result.textContent =
        "When idle, close and reopen " +
        product +
        " on your watch. Keep Garmin Connect running. Waiting up to two minutes for a new report…";
    let connected = false;
    for (let i = 0; i < 40; i++) {
      await new Promise((resolve) => setTimeout(resolve, 3000));
      const { devices } = await api("watch-status");
      const fresh = devices.find(
        ([id, , r]) =>
          r?.sport === sport &&
          (pairing ? !seen.has(id) : seen.has(id) && r.seen > seen.get(id)),
      );
      if (!fresh) continue;
      connected = true;
      user.devices = devices;
      renderWatches();
      window.checkDelivery?.();
      const r = fresh[2];
      result.textContent =
        r.model.toUpperCase() +
        " reached Pikos at " +
        new Date(r.seen * 1000).toLocaleTimeString() +
        " · " +
        states[r.state] +
        ".";
      if (r.state !== "pending") return;
      result.textContent +=
        " Wait for GPS outdoors or select a map area first.";
    }
    if (!connected)
      result.textContent =
        "No new report. Check the green dot in Garmin Connect, internet access and the activity name (" +
        product +
        "). Then retry.";
  } catch (err) {
    result.textContent = "Test interrupted. " + err.message;
  } finally {
    $("testSync").disabled = false;
  }
}
$("account").onclick = async () => {
  if (!user) return auth(false);
  await api("logout");
  location.reload();
};
$("remove").onclick = async () => {
  if (
    confirm("Permanently delete all coverage, your account and watch links?")
  ) {
    await api("delete");
    location.reload();
  }
};
$("switch").onclick = () => auth(!registering);
document.querySelector(".close").onclick = () => $("auth").close();
$("credentials").onsubmit = async (e) => {
  e.preventDefault();
  $("submit").disabled = true;
  try {
    await api(
      registering ? "register" : "login",
      Object.fromEntries(new FormData(e.target)),
    );
    e.target.reset();
    $("auth").close();
    await refresh();
    if ($("linkPanel").hidden) window.scrollTo(0, 0);
  } catch (err) {
    $("problem").textContent = err.message;
  } finally {
    $("submit").disabled = false;
  }
};
$("model").onchange = () => {
  const model = $("model").value;
  $("downloadPrg").href = "/tilerun/downloads/" + model + "/TILERUN.PRG";
  $("controls").textContent =
    model.startsWith("fr") || model.startsWith("fenix")
      ? "Buttons only. START starts, pauses or resumes. BACK switches target during a run and saves when paused. UP and DOWN zoom."
      : "Experimental touch controls. Tap the upper half to start, pause or resume. Tap the lower half while running to switch targets. Swipe up or down to zoom. Hold while paused to save.";
  if (model === "fr55")
    $("controls").textContent +=
      " The 55 stores nearby roads and local tile history. Worldwide history stays on Pikos.";
  if (model === "fenix6" || model === "fenix6s")
    $("controls").textContent +=
      " Limited storage. Dense maps or large histories may only fit in part.";
};
$("model").onchange();
$("pair").onsubmit = async (e) => {
  e.preventDefault();
  const button = e.target.querySelector("button");
  const error = $("pairError");
  if (button.disabled) return;
  button.disabled = true;
  error.textContent = "";
  try {
    await api("pair", { code: e.target.elements.code.value });
  } catch (err) {
    error.textContent =
      err.message === "Invalid or expired code"
        ? "Invalid or expired code. Reopen " +
          product +
          " on the watch and enter the code shown there."
        : err.message;
    e.target.elements.code.select();
    return;
  } finally {
    button.disabled = false;
  }
  e.target.reset();
  window.runMap?.();
  $("linkPanel").hidden = true;
  testSync(true);
  await refresh();
};
if ($("files"))
  $("files").onchange = async (e) => {
    const list = [...e.target.files].filter(
      (f) => e.target.id !== "folder" || /[.](fit|gpx)([.]gz)?$/i.test(f.name),
    );
    e.target.value = "";
    if (!list.length) {
      $("report").textContent = "No supported activities found.";
      return;
    }
    let added = 0,
      failed = [];
    for (const [i, file] of list.entries()) {
      $("report").textContent = "Importing " + (i + 1) + " of " + list.length;
      try {
        let source = file;
        if (/\.gz$/i.test(file.name)) {
          if (!window.DecompressionStream)
            throw Error("Unzip this file before importing.");
          const reader = file
            .stream()
            .pipeThrough(new DecompressionStream("gzip"))
            .getReader();
          const parts = [];
          let bytes = 0;
          while (true) {
            const { value, done } = await reader.read();
            if (done) break;
            bytes += value.length;
            if (bytes > 16777216) {
              await reader.cancel();
              throw Error("Over 16 MiB");
            }
            parts.push(value);
          }
          source = new File(parts, file.name.slice(0, -3));
        }
        const kind = source.name.split(".").pop().toLowerCase();
        if (!["kml", "fit", "gpx"].includes(kind))
          throw Error("Unsupported format");
        if (file.size > 16777216) throw Error("Over 16 MiB");
        if (i > 0 && i % 120 === 0) {
          $("report").textContent = "Waiting for the next import batch…";
          await new Promise((resolve) => setTimeout(resolve, 60000));
        }
        added += (await api(kind, source)).added;
      } catch (err) {
        failed.push(file.name + " — " + err.message);
      }
    }
    $("report").textContent = added + " new grid cells. " + failed.join(" ");
    await refresh(true);
  };
function fit() {
  if (!user.cells.length) {
    map.setView([25, 5], 2);
    return;
  }
  const bounds = L.latLngBounds();
  for (const [big, x, y] of user.cells) {
    const step = big ? 8 : 1;
    bounds.extend(map.unproject([x, y], 9));
    bounds.extend(map.unproject([x + step, y + step], 9));
  }
  map.fitBounds(bounds, { padding: [26, 26], maxZoom: 16 });
}
function draw() {
  const step =
    $("scale").value === "auto"
      ? map.getZoom() >= 14
        ? 1
        : 8
      : Number($("scale").value);
  $("legend").textContent =
    (step === 1 ? "Tileinhos" : "Tiles") +
    " · Teal shows visited cells. Clear cells are unexplored. Zoom in to see boundaries.";
  grid.redraw();
}
function init() {
  map = L.map("map", { minZoom: 2, maxZoom: 19 }).setView([25, 5], 2);
  const streets = L.tileLayer(
    "https://tile.openstreetmap.org/{z}/{x}/{y}.png",
    {
      maxZoom: 19,
      attribution:
        '© <a href="https://www.openstreetmap.org/copyright">OpenStreetMap contributors</a>',
    },
  ).addTo(map);
  grid = L.gridLayer({ noWrap: true });
  grid.createTile = ({ x, y, z }) => {
    const el = document.createElement("canvas");
    el.width = el.height = 256;
    const c = el.getContext("2d");
    const step =
      $("scale").value === "auto"
        ? z >= 14
          ? 1
          : 8
        : Number($("scale").value);
    const f = 2 ** (z - 9),
      w = f * step;
    c.strokeStyle = "rgba(12,49,43,.34)";
    if (w >= 10) {
      for (let i = 0; i < 256; i += w) {
        c.strokeRect(i + 0.5, 0, 0, 256);
        c.strokeRect(0, i + 0.5, 256, 0);
      }
    }
    c.fillStyle = "rgba(0,159,126,.34)";
    for (const [big, a, b] of user.cells) {
      if (big !== (step === 8 ? 1 : 0)) continue;
      const u = a * f - 256 * x,
        v = b * f - 256 * y;
      if (u >= 256 || v >= 256 || u + w <= 0 || v + w <= 0) continue;
      c.fillRect(u, v, Math.max(w, 3), Math.max(w, 3));
    }
    return el;
  };
  grid.addTo(map);
  addContours(map, streets);
  map.on("zoomend", draw);
  $("scale").onchange = draw;
  $("fit").onclick = fit;
  $("locate").onclick = () => map.locate({ setView: true, maxZoom: 16 });
  map.on("locationerror", () =>
    notify("Location unavailable. Pan and zoom instead."),
  );
}
async function refresh(recenter = false) {
  user = await api("me");
  if (!user) {
    if (location.hash === "#link") auth(false);
    if (map) location.reload();
    return;
  }
  $("dashboard").hidden = $("remove").hidden = false;
  $("see").hidden = false;
  $("join").hidden = $("home").hidden = true;
  $("account").textContent = "Sign out";
  $("who").textContent = user.name;
  $("linkGoogle").hidden = user.google;
  $("linkedGoogle").hidden = !user.google;
  const big = user.cells.reduce((n, c) => n + c[0], 0);
  $("big").textContent = big.toLocaleString();
  $("mini").textContent = (user.cells.length - big).toLocaleString();
  renderWatches();
  window.checkDelivery?.();
  if (!map) {
    init();
    fit();
  } else if (recenter) fit();
  draw();
  window.runRefresh?.();
  if (location.hash === "#link") {
    history.replaceState(null, "", location.pathname);
    openLink();
  }

  await window.planInit();
}
$("refresh").onclick = () => refresh(true);
if (location.hash === "#privacy") $("privacy").open = true;
window.addEventListener("DOMContentLoaded", () => refresh());

function renderWatches() {
  $("devices").replaceChildren();
  const watches = user.devices.filter(([, , r]) => !r || r.sport === sport);
  $("testSync").hidden = !watches.length;
  if (initial) estimateMap();
  $("linkWatch").textContent = watches.length ? "Manage watches" : "Link watch";
  watches
    .sort((a, b) => (b[2]?.seen || 0) - (a[2]?.seen || 0))
    .forEach(([id, stamp, r], i) => {
      const row = document.createElement("p"),
        remove = document.createElement("button");
      const name = r ? r.model.toUpperCase() : "Watch " + (i + 1);
      row.textContent =
        name +
        (watches.length > 1 && (stamp || r?.seen)
          ? " · " + new Date((r?.seen || stamp) * 1000).toLocaleString()
          : "");
      remove.textContent = "Unlink";
      remove.onclick = async () => {
        if (
          confirm("Unlink watch? Unsynced tiles on this device may be lost.")
        ) {
          await api("revoke", { id });
          await refresh();
        }
      };
      row.append(remove);
      $("devices").append(row);
    });
}
