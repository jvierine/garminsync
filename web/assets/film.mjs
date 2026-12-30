// DOM, map tiles, WebGL and WebCodecs bindings. Rust owns the replay timeline.
import { Muxer, ArrayBufferTarget } from "./mp4-muxer.mjs";
const base = "/tilerun/assets/",
  W = 720,
  H = 1280;
function canvas(w, h) {
  const el = document.createElement("canvas");
  el.width = w;
  el.height = h;
  return el;
}
async function image(url) {
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.src = url;
  await img.decode();
  return img;
}
async function plan(data, opt, w, h) {
  let area;
  const frames = [];
  const view = {
    bounds(x, y, width, height, z) {
      area = { x, y, width, height, z };
    },
    sample(x, y, left, top, km, tiles, minis, sound) {
      frames.push({ x, y, left, top, km, tiles, minis, sound });
    },
  };
  const bytes = await (await fetch(base + "film.wasm?v=51")).arrayBuffer();
  const wasm = (await WebAssembly.instantiate(bytes, { view })).instance
    .exports;
  for (const p of data.points) wasm.point(...p);
  for (const cell of data.cells) wasm.cell(...cell);
  if (
    !wasm.plan(
      opt.trim,
      w,
      h,
      opt.follow,
      data.score,
      data.combo,
      data.metres || 0,
    )
  )
    throw Error("Route too short. Reduce the trim distance.");
  return { area, frames, wasm };
}
async function background(area, topo) {
  // Load one bounded mosaic per export. Camera scale stays independent of route size.
  const { x, y, width, height, z } = area;
  if (topo && (x + width / 2 < 65000 || x > 78000 || y > 40000))
    throw Error("Norgeskart covers Norway. Choose another background.");
  const level = Math.max(
    0,
    Math.min(
      18,
      Math.round(17 + Math.log2(z / 256)),
      Math.floor(17 + Math.log2(7 / Math.max(width, height))),
    ),
  );
  const span = 2 ** (17 - level),
    scale = 256 / span;
  const layer = canvas(Math.ceil(width * scale), Math.ceil(height * scale)),
    ctx = layer.getContext("2d");
  const jobs = [];
  for (let a = Math.floor(x / span); a < Math.ceil((x + width) / span); a++) {
    for (
      let b = Math.floor(y / span);
      b < Math.ceil((y + height) / span);
      b++
    ) {
      const col = (a + 2 ** level) % 2 ** level;
      const url = topo
        ? "https://cache.kartverket.no/v1/wmts/1.0.0/topo/default/webmercator/" +
          level +
          "/" +
          b +
          "/" +
          col +
          ".png"
        : "https://tile.openstreetmap.org/" +
          level +
          "/" +
          col +
          "/" +
          b +
          ".png";
      jobs.push(async () => {
        const img = await image(url);
        ctx.drawImage(
          img,
          Math.round((a * span - x) * scale),
          Math.round((b * span - y) * scale),
          256,
          256,
        );
      });
    }
  }
  try {
    await Promise.all(
      Array.from({ length: 5 }, async () => {
        while (jobs.length) await jobs.shift()();
      }),
    );
  } catch {
    throw Error(
      "Could not load map imagery. Retry or choose a different background.",
    );
  }
  return layer;
}
function renderer(bg, rect, area, theme) {
  const out = canvas(W, H),
    gl = out.getContext("webgl2", { alpha: false, antialias: false });
  if (!gl) throw Error("This browser needs WebGL 2 to export video.");
  const program = gl.createProgram();
  function shader(kind, code) {
    const s = gl.createShader(kind);
    gl.shaderSource(s, code);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS))
      throw Error(gl.getShaderInfoLog(s));
    gl.attachShader(program, s);
  }
  shader(
    gl.VERTEX_SHADER,
    `#version 300 es
 out vec2 uv;
 void main(){vec2 p=vec2((gl_VertexID<<1)&2, gl_VertexID&2);uv=p;gl_Position=vec4(p*2.-1.,0.,1.);}`,
  );
  shader(
    gl.FRAGMENT_SHADER,
    `#version 300 es
 precision highp float;
 in vec2 uv;
 uniform vec4 viewport,cam;
 uniform bool dark;
 uniform sampler2D streets,overlay;
 out vec4 pixel;
 void main(){
 vec2 xy=(uv-viewport.xy)/viewport.zw;
 vec3 map=texture(streets,cam.xy+xy*cam.zw).rgb;
 if(dark){
 float ink=1.-smoothstep(.37,.9,dot(map,vec3(.299,.587,.114)));
 vec3 land=mix(vec3(.046,.123,.15),vec3(.09,.28,.28),smoothstep(.015,.18,map.g-map.r));
 map=map.b-map.r>.10 ? vec3(.06,.26,.43) : mix(land,vec3(.76,.92,.9),max(ink,smoothstep(.972,.999,min(map.r,min(map.g,map.b)))*.62));
 }
 vec4 ui=texture(overlay,uv);
 pixel=vec4(mix(map,ui.rgb,ui.a),1.);
 }`,
  );
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS))
    throw Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  const loc = (name) => gl.getUniformLocation(program, name);
  const [x, y, w, h] = rect;
  gl.uniform4f(loc("viewport"), x / W, y / H, w / W, h / H);
  gl.uniform1i(loc("dark"), theme === "dark");
  for (const [i, name] of ["streets", "overlay"].entries()) {
    gl.activeTexture(gl.TEXTURE0 + i);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    for (const t of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER])
      gl.texParameteri(gl.TEXTURE_2D, t, gl.LINEAR);
    for (const t of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T])
      gl.texParameteri(gl.TEXTURE_2D, t, gl.CLAMP_TO_EDGE);
    gl.uniform1i(loc(name), i);
    if (!i)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bg);
    else gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, W, H);
  }
  const rgba = new Uint8Array(W * H * 4);
  const camera = loc("cam");
  return {
    rgba,
    draw(f, ui) {
      gl.uniform4f(
        camera,
        f.left / area.width,
        f.top / area.height,
        w / area.z / area.width,
        h / area.z / area.height,
      );
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, ui);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      // A synchronous read also fences the GPU before reuse. The shader
      // outputs top row first so the encoder needs no extra vertical flip.
      gl.readPixels(0, 0, W, H, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
      if (gl.isContextLost())
        throw Error("Graphics context lost. Close other tabs and retry.");
    },
    close() {
      gl.getExtension("WEBGL_lose_context")?.loseContext();
    },
  };
}
const key = (x, y) => x * 131072 + y;
function watchShell(cy) {
  const plate = canvas(W, H),
    p = plate.getContext("2d");
  const g = p.createRadialGradient(360, cy, 45, 360, cy, 775);
  g.addColorStop(0, "#104346");
  g.addColorStop(1, "#030c14");
  p.fillStyle = g;
  p.fillRect(0, 0, W, H);
  p.strokeStyle = "#59ddd313";
  for (let j = 0; j < 68; j++) {
    p.beginPath();
    for (let x = 0; x <= W; x += 6)
      p.lineTo(
        x,
        23 * j -
          95 +
          50 * Math.sin(x / 134 + j * 0.14) +
          17 * Math.cos(x / 51 - j * 0.18),
      );
    p.stroke();
  }
  p.translate(360, cy);
  p.fillStyle = "#121719";
  p.fillRect(-167, -340, 334, 680);
  p.fillStyle = "#242a2e";
  for (let y = -335; y < 336; y += 9) p.fillRect(-157, y, 314, 3);
  for (const t of [-0.55, 0.55, Math.PI, Math.PI + 0.55, Math.PI - 0.55]) {
    p.save();
    p.rotate(t);
    p.fillStyle = "#080a0c";
    p.fillRect(300, -36, 26, 72);
    p.fillStyle = t === -0.55 ? "#54ffcc" : "#525962";
    p.fillRect(314, -31, 10, 62);
    p.restore();
  }
  for (const [r, color] of [
    [319, "#060708"],
    [313, "#444b52"],
    [310, "#1d2023"],
    [303, "#090b0d"],
    [281, "#262c31"],
    [278, "black"],
  ]) {
    p.beginPath();
    p.arc(0, 0, r, 0, Math.PI * 2);
    p.fillStyle = color;
    p.fill();
  }
  for (let j = 0; j < 60; j++) {
    p.rotate(Math.PI / 30);
    p.fillStyle = j % 5 ? "#21292c" : "#555b60";
    p.fillRect(287, -1, 10, 3);
  }
  p.beginPath();
  p.arc(0, 0, 277, 0, Math.PI * 2);
  p.clip();
  p.fillStyle = "#003d2a";
  p.fillRect(-280, -280, 560, 120);
  return plate;
}
function vectorMap(area, roads) {
  const { x, y, width, height, z } = area;
  const scale = Math.min(z, 3800 / Math.max(width, height));
  const layer = canvas(Math.ceil(width * scale), Math.ceil(height * scale)),
    ctx = layer.getContext("2d");
  const colors = [
    "#17252c",
    "#124470",
    "#1c3c35",
    "#3c95be",
    "#707887",
    "#a3b5c2",
    "#f6ebc9",
    "#57d4c3",
    "#6bc6ae",
  ];
  ctx.fillStyle = "#12252c";
  ctx.fillRect(0, 0, layer.width, layer.height);
  for (const [a, b, encoded] of roads) {
    const bytes = atob(encoded);
    let j = 0;
    const byte = () => bytes.charCodeAt(j++);
    while (j < bytes.length) {
      const n = byte() * 256 + byte(),
        end = j + n;
      while (j < end) {
        const style = byte(),
          size = byte();
        ctx.beginPath();
        for (let k = 0; k < size; k++)
          ctx.lineTo(
            (a - x + (8 * byte()) / 255) * scale,
            (b - y + (8 * byte()) / 255) * scale,
          );
        if (style <= 2) {
          ctx.fillStyle = colors[style];
          ctx.fill();
        } else {
          ctx.lineWidth = Math.max(
            0.75,
            ([0, 0, 0, 2, 1.2, 2, 4, 2, 1.6][style] * scale) / 60,
          );
          ctx.strokeStyle = colors[style];
          ctx.stroke();
        }
      }
    }
  }
  return layer;
}
// Six by ten lettering. Each badge pixel occupies two output pixels.
function brand() {
  const badge = canvas(360, 36),
    b = badge.getContext("2d");
  const alphabet = {
    p: [0, 0, 62, 51, 33, 51, 62, 48, 48, 48],
    i: [12, 0, 28, 12, 12, 12, 12, 30],
    k: [48, 48, 51, 54, 60, 54, 51, 51],
    o: [0, 0, 30, 51, 51, 51, 51, 30],
    s: [0, 0, 31, 48, 30, 3, 3, 62],
    ".": [0, 0, 0, 0, 0, 0, 12, 12],
    r: [0, 0, 55, 59, 48, 48, 48, 48],
    g: [0, 0, 31, 51, 51, 51, 31, 3, 51, 30],
    "/": [3, 3, 6, 6, 12, 12, 24, 24, 48, 48],
    t: [12, 12, 63, 12, 12, 12, 13, 6],
    l: [28, 12, 12, 12, 12, 12, 12, 30],
    e: [0, 0, 30, 51, 63, 48, 49, 30],
    u: [0, 0, 51, 51, 51, 51, 51, 31],
    n: [0, 0, 62, 51, 51, 51, 51, 51],
  };
  b.fillStyle = "#39857d";
  b.fillRect(31, 0, 298, 32);
  b.fillStyle = "#102933";
  b.fillRect(33, 2, 294, 28);
  b.fillStyle = "white";
  [..."pikos.org/tilerun"].forEach((c, i) =>
    alphabet[c].forEach((bits, y) => {
      for (let j = 0; j < 6; j++)
        if (bits & (32 >> j)) b.fillRect(46 + 16 * i + 2 * j, 6 + 2 * y, 2, 2);
    }),
  );
  return badge;
}

function display(data, opt, plan, rect) {
  const { frames, area, wasm } = plan,
    { z } = area;
  const [left, top, w, h] = rect,
    watch = opt.style === "watch",
    arcade = opt.style === "arcade";
  const ui = canvas(W, H),
    d = ui.getContext("2d"),
    sprites = canvas(180, 320);
  const priorBig = new Set(),
    prior = new Set(),
    newSmall = new Set(),
    newBig = new Set(),
    times = new Map(),
    parents = new Map();
  const metres = 305.748 * Math.cos((data.points[0][0] * Math.PI) / 180);
  for (const [x, y, big, fresh] of data.cells) {
    if (big) {
      (fresh ? newBig : priorBig).add(key(x, y));
    } else (fresh ? newSmall : prior).add(key(x, y));
  }
  // Snap each credited pickup to its closest visible pass if simplification
  // or the 30 fps sampling skipped the original crossing.
  function schedule(set, target, size) {
    for (const id of set) {
      const x = Math.floor(id / 131072),
        y = id % 131072;
      let best = Infinity,
        when = -1;
      for (const [i, f] of frames.entries()) {
        const dist = Math.hypot(
          Math.max(x - f.x - area.x, 0, f.x + area.x - x - size),
          Math.max(y - f.y - area.y, 0, f.y + area.y - y - size),
        );
        if (dist < best) {
          best = dist;
          when = i;
          if (!dist) break;
        }
      }
      if (!opt.trim || best < 0.4) target.set(id, when);
    }
  }
  schedule(newSmall, times, 1);
  schedule(newBig, parents, 8);
  const credit =
    opt.theme === "topo"
      ? "© Kartverket · Norgeskart"
      : "© OpenStreetMap contributors";
  function text(t, x, y, size, color = "white", stroke = false) {
    d.font = size + "px sans-serif";
    d.textAlign = "center";
    d.textBaseline = "middle";
    if (stroke) {
      d.strokeStyle = "#0c1b28";
      d.lineWidth = 4;
      d.strokeText(t, x, y);
    }
    d.fillStyle = color;
    d.fillText(t, x, y);
  }
  function dot(x, y, r, c) {
    d.beginPath();
    d.arc(x, y, r, 0, Math.PI * 2);
    d.fillStyle = c;
    d.fill();
  }
  const cy = arcade ? 536 : 640,
    framed = watch || arcade;
  const shell = framed ? watchShell(cy) : null,
    badge = arcade ? brand() : null;
  return (i) => {
    const f = frames[i],
      ox = area.x + f.left,
      oy = area.y + f.top;
    d.clearRect(0, 0, W, H);
    if (framed) d.drawImage(shell, 0, 0);
    if (arcade) {
      const addr = wasm.arcade(i);
      const pixels = new Uint8ClampedArray(
        wasm.memory.buffer,
        addr,
        180 * 320 * 4,
      );
      sprites
        .getContext("2d")
        .putImageData(new ImageData(pixels, 180, 320), 0, 0);
      d.imageSmoothingEnabled = false;
      d.drawImage(sprites, 0, 0, W, H);
      d.drawImage(badge, 0, 1208, W, 72);
    }
    d.save();
    if (framed) {
      d.beginPath();
      d.arc(360, cy, 277, 0, Math.PI * 2);
      d.clip();
    }
    d.beginPath();
    d.rect(left, top, w, h);
    d.clip();
    d.translate(left, top);
    d.clearRect(0, 0, w, h);
    const px = (f.x - f.left) * z,
      py = (f.y - f.top) * z;
    let target,
      nearest = Infinity;
    const a = f.x + area.x,
      b = f.y + area.y;
    if (z >= 7) {
      for (let x = Math.floor(ox); x < ox + w / z; x++)
        for (let y = Math.floor(oy); y < oy + h / z; y++) {
          const id = key(x, y),
            sx = (x - ox) * z,
            sy = (y - oy) * z;
          const when = times.get(id),
            picked = when <= i,
            old = prior.has(id);
          if (old || picked) {
            d.fillStyle = picked ? "#ffd4009a" : "#11beaa29";
            d.fillRect(sx, sy, z, z);
          }
          if (opt.grid || picked) {
            d.strokeStyle = picked
              ? "#ffdf22"
              : old
                ? "#5bf5ce55"
                : "#c3dfed88";
            d.lineWidth = picked ? 3 : 1;
            d.strokeRect(sx, sy, z, z);
          }
          if (!old && !picked) {
            if (opt.grid && z > 22)
              dot(sx + z / 2, sy + z / 2, Math.min(5, z / 11), "#ffd332");
            const dist = Math.hypot(
              Math.max(x - a, 0, a - x - 1),
              Math.max(y - b, 0, b - y - 1),
            );
            if (dist < nearest && dist > 0) {
              target = [sx, sy];
              nearest = dist;
            }
          }
          if (picked && i - when < 14) {
            const p = (i - when) / 14;
            d.strokeStyle = "rgba(255,244,93," + (1 - p) + ")";
            d.lineWidth = 6;
            d.strokeRect(sx - p * 15, sy - p * 15, z + p * 30, z + p * 30);
          }
        }
    }
    if (opt.grid && z >= 7) {
      d.strokeStyle = "#ff533c";
      d.lineWidth = 3;
      for (let x = Math.floor(ox / 8) * 8; x < ox + w / z; x += 8)
        for (let y = Math.floor(oy / 8) * 8; y < oy + h / z; y += 8)
          if (!priorBig.has(key(x, y)))
            d.strokeRect((x - ox) * z, (y - oy) * z, z * 8, z * 8);
    }
    for (const [id, start] of parents)
      if (i >= start) {
        d.strokeStyle = "#ff652b";
        d.lineWidth = 5;
        d.strokeRect(
          (Math.floor(id / 131072) - ox) * z,
          ((id % 131072) - oy) * z,
          z * 8,
          z * 8,
        );
      }
    if (target && opt.grid) {
      d.strokeStyle = "#fff338";
      d.lineWidth = 4;
      d.strokeRect(...target, z, z);
    }
    d.beginPath();
    for (let j = 0; j <= i; j++)
      d.lineTo((frames[j].x - f.left) * z, (frames[j].y - f.top) * z);
    d.lineJoin = "round";
    d.strokeStyle = "#092839";
    d.lineWidth = 11;
    d.stroke();
    d.strokeStyle = "#5bffdf";
    d.lineWidth = 5;
    d.stroke();
    const priorFrame = frames[Math.max(0, i - 14)],
      next = frames[Math.min(899, i + 3)];
    d.save();
    d.translate(px, py);
    d.rotate(Math.atan2(next.y - priorFrame.y, next.x - priorFrame.x));
    d.beginPath();
    d.moveTo(50, 0);
    d.lineTo(-4, -15);
    d.lineTo(-4, 15);
    d.closePath();
    d.strokeStyle = "#062037";
    d.lineWidth = 3;
    d.stroke();
    d.fillStyle = "white";
    d.fill();
    d.restore();
    dot(px, py, 17, "#102939");
    dot(px, py, 15, "white");
    dot(px, py, 11, "#0686ff");
    d.restore();
    const counts =
      "+" +
      [...parents.values()].filter((t) => t <= i).length +
      " / +" +
      [...times.values()].filter((t) => t <= i).length;
    const goal = target
      ? "Tileinho " + Math.ceil(nearest * metres) + " m"
      : "Tile Run";
    if (framed) {
      text("RUNNING", 360, cy - 237, 27, "#54ffcc");
      text(f.km.toFixed(2) + " km", 360, cy - 191, 48);
      text(goal, 360, cy + 201, 31, "#54ffcc");
      text(counts, 360, cy + 239, 29, "#95b1b9");
      if (watch) text("T I L E   R U N", 360, 154, 44, "#54ffcc");
    }
    if (!arcade) {
      const cy = watch ? 1120 : 53;
      d.fillStyle = "#10262ef2";
      d.beginPath();
      d.roundRect(205, cy - 29, 310, 58, 18);
      d.fill();
      text("pikos.org/tilerun", 360, cy, 33);
    }
    text(
      credit,
      framed ? 360 : 553,
      watch ? 1026 : arcade ? 907 : 1248,
      20,
      "white",
      true,
    );
    return ui;
  };
}
async function sounds(mux, frames) {
  const bank = new Uint8Array(
      await (await fetch(base + "effects.bin")).arrayBuffer(),
    ),
    clips = [];
  for (let p = 0; p < bank.length; ) {
    const cue = bank[p++];
    clips[cue] = [];
    while (true) {
      const n = bank[p] + 256 * bank[p + 1];
      p += 2;
      if (!n) break;
      clips[cue].push(bank.subarray(p, p + n));
      p += n;
    }
  }
  const packets = new Map();
  for (const [i, f] of frames.entries())
    if (f.sound) packets.set(Math.round((i * 48000) / 30 / 1024), f.sound);
  let current = [],
    meta = {
      decoderConfig: {
        codec: "mp4a.40.2",
        numberOfChannels: 1,
        sampleRate: 48000,
        description: new Uint8Array([0x11, 0x88]),
      },
    };
  for (let i = 0; i < 1407; i++) {
    if (packets.has(i)) current = clips[packets.get(i)].slice();
    else if (!current.length && i % 18 === 0 && i < 1330)
      current = clips[1].slice();
    const t = Math.round((i * 1024e6) / 48000),
      end = Math.min(30000000, Math.round(((i + 1) * 1024e6) / 48000));
    mux.addAudioChunkRaw(
      current.shift() || clips[0][3],
      "key",
      t,
      end - t,
      meta,
    );
    meta = undefined;
  }
}
// A single scene supplies scrubbed stills and the actual export.
export async function prepare(data, opt) {
  const watch = opt.style === "watch",
    arcade = opt.style === "arcade";
  const rect =
    watch || arcade ? [83, (arcade ? 536 : 640) - 160, 554, 337] : [0, 0, W, H];

  const scene = await plan(data, opt, rect[2], rect[3]);
  const vector = opt.theme === "dark" && data.roads?.length;
  const bg = vector
    ? vectorMap(scene.area, data.roads)
    : await background(scene.area, opt.theme === "topo");
  const paint = display(data, opt, scene, rect);
  const graphics = renderer(
    bg,
    rect,
    scene.area,
    vector ? "vector" : opt.theme,
  );

  const image = new ImageData(
    new Uint8ClampedArray(graphics.rgba.buffer),
    W,
    H,
  );
  return {
    scene,
    close: graphics.close,
    draw(i, ctx) {
      graphics.draw(scene.frames[i], paint(i));
      if (ctx) ctx.putImageData(image, 0, 0);
      return graphics.rgba;
    },
  };
}

export async function encode(player, audio, ctx, report) {
  const { scene } = player;
  const cfg = {
    codec: "avc1.42001f",
    width: W,
    height: H,
    bitrate: 4600000,
    framerate: 30,
    hardwareAcceleration: "prefer-software",
    latencyMode: "realtime",
    avc: { format: "avc" },
  };
  if (
    !window.VideoEncoder ||
    !(await VideoEncoder.isConfigSupported(cfg)).supported
  )
    throw Error(
      "This browser cannot encode H.264. Try current Chrome or Safari.",
    );
  const target = new ArrayBufferTarget();
  const mux = new Muxer({
    target,
    video: { codec: "avc", width: W, height: H },
    ...(audio
      ? { audio: { codec: "aac", sampleRate: 48000, numberOfChannels: 1 } }
      : {}),
    fastStart: "in-memory",
  });
  if (audio) await sounds(mux, scene.frames);
  let error,
    completed = 0;
  const enc = new VideoEncoder({
    output: (chunk, meta) => {
      mux.addVideoChunk(chunk, meta);
      report(++completed);
    },
    error: (e) => (error = e),
  });
  try {
    enc.configure(cfg);
    const tick = (i) => Math.round((i * 1e6) / 30);
    for (let i = 0; i < 900; i++) {
      while (enc.encodeQueueSize >= 2 && !error)
        await new Promise((resolve) => setTimeout(resolve, 6));
      if (error) throw error;
      const pixels = player.draw(i, i % 12 === 0 || i === 899 ? ctx : null);
      const frame = new VideoFrame(pixels, {
        format: "RGBA",
        codedWidth: W,
        codedHeight: H,
        timestamp: tick(i),
        duration: tick(i + 1) - tick(i),
      });
      try {
        enc.encode(frame, { keyFrame: i % 60 === 0 });
      } finally {
        frame.close();
      }
      if (i % 30 === 0) {
        await new Promise((resolve) => setTimeout(resolve, 0));
      }
    }
    await enc.flush();
    if (error) throw error;
    mux.finalize();
    return new Blob([target.buffer], { type: "video/mp4" });
  } finally {
    if (enc.state !== "closed") enc.close();
  }
}
