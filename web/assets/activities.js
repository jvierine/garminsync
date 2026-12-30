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
  function resetFilm() {
    if (blobUrl) {
      preview.pause();
      preview.removeAttribute("src");
      preview.load();
      URL.revokeObjectURL(blobUrl);
      blobUrl = null;
    }
    output.hidden = true;
    status.textContent = "";
    $("gameRules").hidden = $("fxLabel").hidden =
      $("filmStyle").value !== "arcade";
  }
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
  form.onchange = resetFilm;
  form.onsubmit = async (e) => {
    e.preventDefault();
    if (busy) return;
    resetFilm();
    const controls = $("runCard").querySelectorAll("fieldset,button,select");
    busy = true;
    controls.forEach((el) => (el.disabled = true));
    status.textContent = "Rendering 30 seconds of video…";
    try {
      const { render } = await import("./film.mjs?v=51");
      const route = await api("replay", {
        id: Number(list.value),
        theme: $("filmTheme").value,
      });
      route.metres = runs[list.selectedIndex].metres;
      const movie = await render(
        route,
        {
          style: $("filmStyle").value,
          theme: $("filmTheme").value,
          follow: $("filmCamera").value === "follow",
          grid: $("filmGrid").checked,
          sound: $("filmFx").checked,
          trim: Number($("filmTrim").value),
        },
        (text) => (status.textContent = text),
      );
      blobUrl = URL.createObjectURL(movie);
      preview.src = $("downloadFilm").href = blobUrl;
      output.hidden = false;
      status.textContent = "Ready · " + (movie.size / 1e6).toFixed(1) + " MB";
      if (!$("activityPage").hidden)
        output.scrollIntoView({ block: "nearest" });
    } catch (err) {
      status.textContent = err.message;
    } finally {
      busy = false;
      controls.forEach((el) => (el.disabled = false));
    }
  };
}
