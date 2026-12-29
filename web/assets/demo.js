// Synthetic routes only. Draw in a 390 px watch coordinate system.
(() => {
  const canvas = document.querySelector(".preview canvas"),
    ctx = canvas.getContext("2d"),
    button = $("play");
  const ski = sport === "ski",
    accent = ski ? "#91e8ff" : alpine ? "#ffbc70" : "#62ffcb";
  const { sin, cos, PI } = Math;
  function circle(x, y, r, color) {
    ctx.beginPath();
    ctx.arc(x, y, r, 0, 2 * PI);
    ctx.fillStyle = color;
    ctx.fill();
  }
  function line(points, color, width) {
    ctx.beginPath();
    for (const [x, y] of points) ctx.lineTo(x, y);
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.stroke();
  }
  function rect(x, y, w, h, k) {
    ctx.fillStyle = k;
    ctx.fillRect(x, y, w, h);
  }
  function text(value, y, size, color = "white") {
    ctx.fillStyle = color;
    ctx.font = "500 " + size + "px system-ui";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(value, 0, y);
  }
  function pointer(x, y, theta) {
    ctx.save();
    ctx.translate(x, y);
    ctx.rotate(theta);
    ctx.beginPath();
    ctx.moveTo(25, 0);
    ctx.lineTo(3, 8);
    ctx.lineTo(3, -8);
    ctx.fillStyle = "white";
    ctx.fill();
    circle(0, 0, 10, "white");
    circle(0, 0, 7, "#168bff");
    ctx.restore();
  }
  function tiles(t) {
    const x = 185 * t,
      y = -148 * t,
      n = Math.floor(t * 4);
    ctx.save();
    ctx.beginPath();
    ctx.rect(-200, -112, 400, 235);
    ctx.clip();
    rect(-200, -112, 400, 235, "#12282f");
    ctx.translate(-x, -y);
    line(
      [
        [-260, 68],
        [0, 110],
        [160, 60],
        [220, -100],
        [450, -160],
      ],
      "#124670",
      110,
    );
    for (let j = -8; j < 12; j++) {
      line(
        [
          [38 * j - 20, -315],
          [38 * j - 84, -95],
          [38 * j, 39],
          [38 * j + 12, 160],
        ],
        j % 3 ? "#879da5" : "#5dcab1",
        1.6,
      );
      line(
        [
          [-240, 41 * j],
          [70, 41 * j + 20],
          [200, 41 * j - 40],
          [430, 41 * j - 80],
        ],
        "#8fb8bf",
        1.2,
      );
    }
    line(
      [
        [-220, 93],
        [0, 0],
        [100, -80],
        [207, -111],
        [405, -300],
      ],
      "#f7ecbf",
      4,
    );
    ctx.strokeStyle = "#ff6045";
    ctx.lineWidth = 3;
    ctx.strokeRect(230, -288, 288, 288);
    for (let i = -6; i <= 12; i++)
      for (let j = -9; j < 5; j++) {
        const hit = i >= 0 && i < 4 && j === -i;
        if (j < 1 - i && i < 6 && !hit) continue;
        const a = 46.25 * i,
          b = 37 * j;
        const target = hit && i === n;
        ctx.strokeStyle = target ? "#fff128" : "#a7b9c066";
        ctx.lineWidth = target ? 3 : 1;
        ctx.strokeRect(a, b - 37, 46.25, 37);
        circle(a + 23, b - 18, 3, hit && i < n ? accent : "#ffc43e");
      }
    ctx.restore();
    pointer(0, 0, -0.675);
    rect(-200, -195, 400, 83, "#043d2d");
    text("RUNNING", -167, 19, accent);
    text((2.18 + t * 0.54).toFixed(2) + " km", -138, 37);
    text(
      "Mini " + Math.round((1 - ((t * 4) % 1)) * 106) + " m",
      143,
      24,
      accent,
    );
    text("+0 / +" + (7 + n), 170, 19, "#bfced8");
  }
  function trail(t) {
    const point = (u) => [
      110 * sin(3.8 * u - 2) + 35 * sin(u * 17),
      100 - 205 * u,
    ];
    const descend = ski && t > 0.58;
    const u = ski ? (descend ? (1 - t) / 0.42 : t / 0.58) : t;
    ctx.save();
    ctx.beginPath();
    ctx.rect(-200, -130, 400, 220);
    ctx.clip();
    rect(-200, -130, 400, 220, ski ? "#1c3449" : "#20342d");
    for (let j = -17; j < 16; j++) {
      const points = Array.from({ length: 101 }, (_, i) => [
        4 * i - 200,
        j * 13 + 32 * sin(0.08 * j + i * 0.079) + 18 * sin(i * 0.19 + j * 0.12),
      ]);
      line(points, j % 5 === 0 ? accent : "#698987", j % 5 === 0 ? 1.4 : 0.85);
    }
    const route = Array.from({ length: 131 }, (_, i) => point(i / 130));
    line(route, "#0b2024", 9);
    line(route, "#f6df5e", 5);
    line(route.slice(0, Math.ceil(131 * u)), accent, 5);
    const [x, y] = point(u),
      [x2, y2] = point(u + (descend ? -0.01 : 0.01));
    pointer(x, y, Math.atan2(y2 - y, x2 - x));
    ctx.restore();
    text("RECORDING", -156, 19, "#6affb6");
    text(
      descend
        ? (31 + 5 * sin(30 * t)).toFixed(1) + " km/h"
        : "+" + Math.round(700 * u) + " m",
      116,
      29,
      accent,
    );
    text(
      (ski
        ? descend
          ? "DESCENT"
          : "ASCENT"
        : (4.1 + 3.2 * t).toFixed(2) + " km") +
        "   ·   " +
        Math.round(430 + 700 * u) +
        " m",
      152,
      17,
    );
  }
  function frame(t) {
    ctx.resetTransform();
    ctx.clearRect(0, 0, 800, 880);
    ctx.translate(400, 440);
    ctx.scale(1.56, 1.56);
    rect(-126, -300, 252, 600, "#1a2226");
    for (let i = -45; i < 46; i++) rect(-119, 7 * i, 238, 2, "#30373b");
    for (const angle of [-0.56, 0.56, PI, PI - 0.56, PI + 0.56]) {
      ctx.save();
      ctx.rotate(angle);
      rect(209, -23, 28, 46, "#151d21");
      rect(229, -20, 6, 40, angle === -0.56 ? accent : "#62676e");
      ctx.restore();
    }
    circle(0, 0, 229, "#171e22");
    circle(0, 0, 225, "#474e52");
    circle(0, 0, 222, "#0a1012");
    for (let i = 0; i < 60; i++) {
      ctx.rotate(PI / 30);
      rect(203, -1, 8, 2, i % 5 ? "#323c40" : "#748589");
    }
    circle(0, 0, 195, "#041317");
    ctx.save();
    ctx.clip();
    if (alpine) trail(t);
    else tiles(t);
    ctx.restore();
  }
  let playing = !matchMedia("(prefers-reduced-motion: reduce)").matches,
    elapsed = 1200,
    last = 0,
    id;
  function tick(now) {
    if (last) elapsed += Math.min(80, now - last);
    last = now;
    frame((elapsed % 12000) / 12000);
    id = requestAnimationFrame(tick);
  }
  function update() {
    cancelAnimationFrame(id);
    last = 0;
    button.textContent = playing ? "Pause demo" : "Play demo";
    frame((elapsed % 12000) / 12000);
    if (playing && !document.hidden && !$("home").hidden)
      id = requestAnimationFrame(tick);
  }
  button.onclick = () => {
    playing = !playing;
    update();
  };
  new MutationObserver(update).observe($("home"), {
    attributes: true,
    attributeFilter: ["hidden"],
  });
  document.addEventListener("visibilitychange", update);
  update();
})();
