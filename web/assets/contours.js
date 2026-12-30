// Terrarium stores numeric elevation in metres. Read one overlapping row
// and column so that adjacent tiles share the same interpolation.
function addContours(map, streets) {
  const button = $("contours"),
    cache = new Map();
  let active = true,
    overlay,
    generation = 0;
  try {
    active = localStorage.getItem("pikos-contours") !== "off";
  } catch {}
  const norway = L.tileLayer(
    "https://cache.kartverket.no/v1/wmts/1.0.0/topo/default/webmercator/{z}/{y}/{x}.png",
    { attribution: "© Kartverket", maxNativeZoom: 18, maxZoom: 19 },
  );
  const japan = L.tileLayer(
    "https://cyberjapandata.gsi.go.jp/xyz/std/{z}/{x}/{y}.png",
    {
      attribution:
        '<a href="https://maps.gsi.go.jp/development/ichiran.html">GSI / 地理院タイル</a>',
      maxNativeZoom: 18,
      maxZoom: 19,
    },
  );
  const sources = { streets, norway, japan, regobs: norway };
  const picker = $("basemap");
  picker.value = "streets";
  picker.onchange = () => {
    for (const layer of Object.values(sources)) layer.remove();
    sources[picker.value].setZIndex(0).addTo(map);
    render();
  };
  const pane = map.createPane("contours");
  pane.style.pointerEvents = "none";
  pane.style.zIndex = 405;
  map.attributionControl.addAttribution(
    '<a href="/tilerun/assets/terrain-credits.txt">Mapzen elevation</a>',
  );
  function tile(x, y, z) {
    const count = 2 ** z;
    const url = `https://elevation-tiles-prod.s3.amazonaws.com/terrarium/${z}/${((x % count) + count) % count}/${y}.png`;
    if (!cache.has(url)) {
      const request = (async () => {
        const img = new Image();
        img.crossOrigin = "anonymous";
        img.src = url;
        await img.decode();
        if (img.naturalWidth !== 256 || img.naturalHeight !== 256)
          throw Error("Elevation tile size");
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = 256;
        const ctx = canvas.getContext("2d");
        ctx.drawImage(img, 0, 0);
        const bytes = ctx.getImageData(0, 0, 256, 256).data;
        const heights = new Float32Array(65536);
        for (let i = 0; i < heights.length; i++) {
          const j = i * 4;
          heights[i] =
            bytes[j + 3] === 255
              ? bytes[j] * 256 + bytes[j + 1] + bytes[j + 2] / 256 - 32768
              : NaN;
        }
        return heights;
      })().catch(() => {
        cache.delete(url);
        return null;
      });
      cache.set(url, request);
      if (cache.size > 64) cache.delete(cache.keys().next().value);
    }
    return cache.get(url);
  }
  function svgNode(name, attributes) {
    const el = document.createElementNS("http://www.w3.org/2000/svg", name);
    for (const [k, v] of Object.entries(attributes)) el.setAttribute(k, v);
    return el;
  }
  async function render() {
    const seq = ++generation,
      zoom = map.getZoom();
    overlay?.remove();
    button.disabled = !map.hasLayer(streets);
    if (button.disabled) {
      button.textContent = "Contours · built in";
      button.setAttribute("aria-pressed", "true");
      return;
    }
    button.setAttribute("aria-pressed", String(active));
    button.textContent = active ? "Contours · zoom in" : "Contours off";
    if (!active || zoom < 10) return;
    // Preserve low hills in a regional view without filling steep
    // mountainsides with tightly spaced strokes.
    const interval = zoom === 10 ? 50 : zoom === 11 ? 25 : zoom < 16 ? 20 : 10;
    const highInterval =
      zoom === 10 ? 200 : zoom === 11 ? 100 : zoom === 12 ? 40 : interval;
    const indexInterval = zoom <= 10 ? 100 : zoom === 11 ? 50 : interval * 5;
    const z = Math.min(12, zoom),
      scale = 2 ** (zoom - z);
    const bounds = map.getPixelBounds(),
      size = map.getSize();
    const start = bounds.min.divideBy(scale).subtract([0.5, 0.5]).floor();
    const end = bounds.max.divideBy(scale).ceil();
    const width = end.x - start.x + 1,
      height = end.y - start.y + 1;
    if (width * height > 10e6) {
      button.textContent = "Contours · zoom in";
      return;
    }
    button.textContent = "Contours · loading";
    const data = new Float32Array(width * height).fill(NaN);
    const jobs = [];
    let missing = false;
    for (let y = Math.floor(start.y / 256); y <= Math.floor(end.y / 256); y++) {
      if (y < 0 || y >= 2 ** z) continue;
      for (
        let x = Math.floor(start.x / 256);
        x <= Math.floor(end.x / 256);
        x++
      ) {
        jobs.push(
          tile(x, y, z).then((a) => {
            if (!a) {
              missing = true;
              return;
            }
            const u = x * 256 - start.x,
              v = y * 256 - start.y;
            const l = Math.max(0, -u),
              r = Math.min(256, width - u);
            for (let j = Math.max(0, -v); j < Math.min(256, height - v); j++) {
              data.set(
                a.subarray(j * 256 + l, j * 256 + r),
                (j + v) * width + u + l,
              );
            }
          }),
        );
      }
    }
    await Promise.all(jobs);
    if (seq !== generation) return;
    const svg = svgNode("svg", {
      viewBox: `0 0 ${size.x} ${size.y}`,
      preserveAspectRatio: "none",
      "aria-hidden": true,
    });
    const paths = ["", ""],
      labels = [],
      cell = new Set();
    const ox = (start.x + 0.5) * scale - bounds.min.x,
      oy = (start.y + 0.5) * scale - bounds.min.y;
    for (let y = 0; y < height - 1; y++) {
      for (let x = 0; x < width - 1; x++) {
        const i = y * width + x,
          a = data[i],
          b = data[i + 1],
          c = data[i + width + 1],
          d = data[i + width];
        const low = Math.min(a, b, c, d),
          high = Math.max(a, b, c, d);
        if (!(high > 0 && low < high) || low < -12000) continue;
        for (
          let h = Math.max(interval, Math.ceil(low / interval) * interval);
          h < high;
          h += interval
        ) {
          if (h > 200 && h % highInterval !== 0) continue;
          const points = [];
          const X = ox + x * scale,
            Y = oy + y * scale;
          if (a > h !== b > h)
            points.push([X + (scale * (h - a)) / (b - a), Y]);
          if (b > h !== c > h)
            points.push([X + scale, Y + (scale * (h - b)) / (c - b)]);
          if (c > h !== d > h)
            points.push([X + (scale * (h - d)) / (c - d), Y + scale]);
          if (d > h !== a > h)
            points.push([X, Y + (scale * (h - a)) / (d - a)]);
          if (points.length === 4 && (a + b + c + d) / 4 > h !== a > h)
            points.push(points.shift());
          const major =
            h % (h > 200 && zoom < 13 ? highInterval * 2 : indexInterval) === 0;
          for (let j = 0; j < points.length; j += 2) {
            const [p, q] = points[j],
              [r, s] = points[j + 1];
            const round = (t) => Math.round(t * 10) / 10;
            paths[+major] += `M${round(p)} ${round(q)}L${round(r)} ${round(s)}`;
            if (
              major &&
              p > 38 &&
              p < size.x - 38 &&
              q > 26 &&
              q < size.y - 30 &&
              p % 155 > 40 &&
              p % 155 < 115 &&
              q % 100 > 24 &&
              q % 100 < 75
            ) {
              const key = Math.floor(p / 155) + "/" + Math.floor(q / 100);
              if (!cell.has(key)) {
                cell.add(key);
                const label = svgNode("text", {
                  x: p,
                  y: q,
                  "text-anchor": "middle",
                });
                label.textContent = h + " m";
                labels.push(label);
              }
            }
          }
        }
      }
    }
    if (paths[1])
      svg.append(
        svgNode("path", {
          d: paths[1],
          fill: "none",
          stroke: "#fff7df",
          "stroke-width": 3.4,
          "stroke-linecap": "round",
          opacity: 0.8,
        }),
      );
    for (let i = 0; i < 2; i++)
      if (paths[i])
        svg.append(
          svgNode("path", {
            d: paths[i],
            fill: "none",
            stroke: i ? "#753712" : "#854521",
            "stroke-width": i ? 1.65 : 1.05,
            "stroke-linecap": "round",
            opacity: i ? 0.98 : 0.73,
          }),
        );
    svg.append(...labels);
    overlay = L.svgOverlay(svg, map.getBounds(), {
      pane: "contours",
      interactive: false,
    }).addTo(map);
    button.textContent =
      "Contours · " +
      interval +
      (interval === highInterval ? "" : "–" + highInterval) +
      " m" +
      (missing ? " · incomplete" : "");
  }
  button.onclick = () => {
    active = !active;
    try {
      localStorage.setItem("pikos-contours", active ? "on" : "off");
    } catch {}
    render();
  };
  map.on("moveend", render);
  render();
}
