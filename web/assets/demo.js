// The MP4 and screenshots are captures from the Connect IQ simulator.
(() => {
  const video = document.getElementById("replay");
  const button = document.getElementById("play");
  const home = document.getElementById("home");
  let playing = !matchMedia("(prefers-reduced-motion: reduce)").matches;
  const label = () => {
    button.textContent = video.paused ? "Play demo" : "Pause demo";
  };
  function update() {
    if (!playing || home.hidden || document.hidden) video.pause();
    else video.play().catch(label);
  }
  video.addEventListener("play", label);
  video.addEventListener("pause", label);
  button.onclick = () => {
    playing = video.paused;
    update();
  };
  new MutationObserver(update).observe(home, {
    attributes: true,
    attributeFilter: ["hidden"],
  });
  document.addEventListener("visibilitychange", update);
  update();
})();
