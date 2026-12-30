"use strict";
if (sport === "run") {
  const list = $("runList"),
    form = $("film"),
    preview = $("filmPreview"),
    output = $("filmOutput"),
    status = $("filmMessage");
  let offset = 0,
    runs = [],
    blobUrl,
    request = 0,
    busy = false;
  const canvas = $("filmStill"),
    ctx = canvas.getContext("2d"),
    seek = $("filmSeek"),
    progress = $("filmProgress"),
    make = $("makeFilm");
  let serial = 0,
    timer,
    player,
    routePromise,
    routeId,
    raf;
  const module = () => import("./film.mjs?v=52");
  function resetFilm() {
    ++serial;
    clearTimeout(timer);
    cancelAnimationFrame(raf);
    player?.close();
    player = null;
    preview.hidden = true;
    canvas.hidden = false;
    progress.hidden = true;
    $("filmTimeline").hidden = false;
    make.hidden = false;
    make.textContent = "Create MP4";
    make.disabled = true;
    seek.disabled = true;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (blobUrl) {
      preview.pause();
      preview.removeAttribute("src");
      preview.load();
      URL.revokeObjectURL(blobUrl);
      $("downloadFilm").removeAttribute("href");
      blobUrl = null;
    }
    output.hidden = true;
    status.textContent = "";
    $("gameRules").hidden = $("fxLabel").hidden =
      $("filmStyle").value !== "arcade";
  }
  function scrub() {
    const i = Number(seek.value);
    $("filmTime").textContent =
      "0:" + String(Math.round(i / 30)).padStart(2, "0");
    seek.setAttribute("aria-valuetext", $("filmTime").textContent);
    player.draw(i, ctx);
  }
  seek.oninput = () => {
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(scrub);
  };
  function updatePreview() {
    resetFilm();
    const seq = serial,
      run = runs[list.selectedIndex];
    const options = {
      style: $("filmStyle").value,
      theme: $("filmTheme").value,
      follow: $("filmCamera").value === "follow",
      grid: $("filmGrid").checked,
      trim: Number($("filmTrim").value),
    };
    status.textContent = "Loading preview…";
    timer = setTimeout(async () => {
      try {
        if (!routePromise || routeId !== run.id) {
          routeId = run.id;
          routePromise = api("replay", { id: run.id, theme: "dark" });
        }
        const [{ prepare }, route] = await Promise.all([
          module(),
          routePromise,
        ]);
        if (seq !== serial) return;
        route.metres = run.metres;
        const next = await prepare(route, options);
        if (seq !== serial) {
          next.close();
          return;
        }
        player = next;
        scrub();
        status.textContent = "";
        make.disabled = seek.disabled = false;
      } catch (error) {
        if (seq !== serial) return;
        routePromise = null;
        status.textContent = error.message;
        make.disabled = false;
        make.textContent = "Retry preview";
      }
    }, 150);
  }
  window.leaveActivities = () => {
    ++request;
    if (!busy) {
      resetFilm();
      routePromise = null;
    }
  };
  function select() {
    resetFilm();
    const run = runs[list.selectedIndex];
    $("runStats").textContent =
      run.points.toLocaleString() +
      " pts · " +
      run.tiles +
      " Tiles · " +
      run.minis +
      " Tileinhos · " +
      run.source;
    $("noTrack").hidden = run.replay;
    form.hidden = !run.replay;
    seek.value = 450;
    if (run.replay) updatePreview();
  }
  window.loadActivities = async (start = 0) => {
    if (busy) return;
    const seq = ++request;
    const msg = $("runMessage");
    msg.textContent = "Loading runs…";
    $("runCard").hidden = true;
    resetFilm();
    try {
      const result = await api("activities", { offset: start });
      if (seq !== request) return;
      runs = result.runs;
      if (!runs.length && start) return loadActivities(start - 25);
      offset = start;
      if (!runs.length) {
        msg.textContent =
          "No runs yet. Sync a run with the updated Tile Run app or import FIT or GPX files. KML contains coverage only.";
        return;
      }
      msg.textContent = "";
      list.replaceChildren(
        ...runs.map((r) => {
          const date = r.started
            ? new Date(r.started * 1000).toLocaleString(undefined, {
                dateStyle: "medium",
                timeStyle: "short",
              })
            : "Undated";
          return new Option(
            date +
              (r.metres ? " · " + (r.metres / 1000).toFixed(2) + " km" : ""),
            r.id,
          );
        }),
      );
      $("older").hidden = !result.more;
      $("newer").hidden = !offset;
      $("runCard").hidden = false;
      select();
    } catch (e) {
      msg.textContent = e.message;
    }
  };
  list.onchange = select;
  $("older").onclick = () => loadActivities(offset + 25);
  $("newer").onclick = () => loadActivities(offset - 25);
  $("forgetRun").onclick = async () => {
    if (
      !confirm(
        "Remove this run and its route from history? Coverage and high scores will stay.",
      )
    )
      return;
    await api("activity-remove", { id: Number(list.value) });
    loadActivities(offset);
  };
  form.onchange = (e) => {
    if (e.target !== seek && !busy) updatePreview();
  };
  form.onsubmit = async (e) => {
    e.preventDefault();
    if (busy) return;
    if (!player) {
      updatePreview();
      return;
    }
    cancelAnimationFrame(raf);
    const controls = $("runCard").querySelectorAll("fieldset,button,select");
    busy = true;
    make.textContent = "Rendering…";
    controls.forEach((el) => (el.disabled = true));
    progress.hidden = false;
    progress.value = 0;
    $("filmTimeline").hidden = true;
    status.textContent = "Preparing export…";
    $("filmStage").scrollIntoView({ block: "nearest" });
    try {
      const { encode } = await module();
      const movie = await encode(
        player,
        $("filmStyle").value === "arcade" && $("filmFx").checked,
        ctx,
        (n) => {
          progress.value = n;
          if (n % 9 === 0)
            status.textContent =
              n === 900
                ? "Finishing MP4…"
                : "Rendering · " + Math.floor(n / 9) + "%";
        },
      );
      blobUrl = URL.createObjectURL(movie);
      preview.src = $("downloadFilm").href = blobUrl;
      preview.hidden = output.hidden = false;
      canvas.hidden = make.hidden = true;
      progress.value = 900;
      status.textContent = "100% · " + (movie.size / 1e6).toFixed(1) + " MB";
      player.close();
      player = null;
      if (!$("activityPage").hidden)
        output.scrollIntoView({ block: "nearest" });
    } catch (err) {
      status.textContent = err.message;
      progress.hidden = true;
      $("filmTimeline").hidden = false;
    } finally {
      busy = false;
      make.textContent = "Create MP4";
      controls.forEach((el) => (el.disabled = false));
      if ($("activityPage").hidden) window.leaveActivities();
    }
  };
}
