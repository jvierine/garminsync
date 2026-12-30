// Rebuild film.wasm first. No network or browser needed.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
const bytes = await readFile(new URL("../assets/film.wasm", import.meta.url));
async function run(length, trim = 0) {
  const samples = [];
  let z;
  const { instance } = await WebAssembly.instantiate(bytes, {
    view: {
      bounds(x, y, width, height, scale) {
        z = scale;
      },
      sample(x, y, left, top, km, tiles, minis, sound) {
        samples.push({ x, y, left, top, km, tiles, minis, sound });
      },
    },
  });
  const wasm = instance.exports;
  for (let i = 0; i < length; i++) wasm.point(0, i / 300);
  wasm.cell(65536, 65536, 0, 1);
  wasm.cell(65536, 65536, 1, 1);
  const valid = wasm.plan(trim, 554, 337, true, 4737, 5, 22825);
  if (!valid) return null;
  assert.equal(samples.length, 900);
  assert.equal(samples.at(-1).km, (22825 - 2 * trim) / 1000);
  assert.equal(samples.at(-1).tiles, 1);
  assert.ok(samples.some((s) => s.sound === 7));
  assert.ok(
    samples.every((s) => Math.abs((s.x - s.left) * z - 277) < z * 0.36),
  );
  for (let i = 0; i < 900; i += 17) {
    const addr = wasm.arcade(i);
    assert.ok(
      addr > 0 && addr + 180 * 320 * 4 <= wasm.memory.buffer.byteLength,
    );
  }
  return z;
}
assert.equal(await run(6), await run(500));
assert.equal(await run(2, 500), null);
console.log(
  "Follow zoom, camera bounds, activity distance, Tile bonus, sprite buffer and trim passed",
);
