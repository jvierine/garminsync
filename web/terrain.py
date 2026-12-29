"""Generate one watch-sized Web Mercator layer and a matching web preview."""

import base64
import io
import json
import math
import tempfile
import time
from pathlib import Path
import numpy as np
import requests
from PIL import Image

COLORS = [
    0,
    0xFFFF00,
    0xFFAA00,
    0xFF5500,
    0xFF0000,
    0x730000,
    0x004DA8,
    0x4C9BFF,
    0x9AB1E6,
]
NVE = "https://gis3.nve.no/arcgis/rest/services/wmts/Bratthet_med_utlop_2024/MapServer/export"
TERRARIUM = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/12"


def image(url, side, **params):
    r = requests.get(
        url,
        params=params,
        timeout=13,
        headers={"User-Agent": "Pikos-Garmin/1.0 (https://pikos.org/tilerun/)"},
    )
    r.raise_for_status()
    with Image.open(io.BytesIO(r.content)) as im:
        if im.size != (side, side):
            raise ValueError("Unexpected tile geometry")
        return np.asarray(im.convert("RGBA"), dtype=np.int32)


def nve(x, y):
    def m(i):
        return (i / 65536 - 1) * 20037508.342789244

    a = image(
        NVE,
        768,
        f="image",
        bbox=f"{m(x)},{-m(y + 96)},{m(x + 96)},{-m(y)}",
        bboxSR=3857,
        imageSR=3857,
        size="768,768",
        format="png32",
        transparent="true",
    )
    rgb = a[:, :, 0] * 65536 + a[:, :, 1] * 256 + a[:, :, 2]
    out = np.zeros(rgb.shape, dtype="uint8")
    for i, color in enumerate(COLORS[1:], 1):
        out[(rgb == color) & (a[:, :, 3] > 0)] = i
    if not out.any() or ((a[:, :, 3] > 0) & (out == 0)).any():
        raise ValueError("No recognized NVE coverage")
    return out


def slope(z, y):
    # A one-pixel halo keeps derivatives continuous across Terrarium boundaries.
    dy, dx = np.gradient(z)
    lat = np.arctan(
        np.sinh(math.pi * (1 - 2 * (y * 8 + np.arange(768) + 0.5) / 1048576))
    )
    metres = 40075016.68557849 / 1048576 * np.cos(lat)
    degrees = np.degrees(
        np.arctan(np.hypot(dx[1:-1, 1:-1], dy[1:-1, 1:-1]) / metres[:, None])
    )
    return np.digitize(degrees, [25, 30, 35, 40, 45]).astype("uint8")


def dem(x, y):
    x0 = x * 8 - 1
    y0 = y * 8 - 1
    z = np.full((770, 770), np.nan)
    for j in range(y0 // 256, (y0 + 769) // 256 + 1):
        for i in range(x0 // 256, (x0 + 769) // 256 + 1):
            if j < 0 or j >= 4096:
                raise ValueError()
            tile = image(f"{TERRARIUM}/{i % 4096}/{j}.png", 256)
            if np.any(tile[:, :, 3] != 255):
                raise ValueError("Elevation gap")
            height = tile[:, :, 0] * 256 + tile[:, :, 1] + tile[:, :, 2] / 256.0 - 32768
            a = i * 256 - x0
            b = j * 256 - y0
            l = max(0, a)
            t = max(0, b)
            r = min(770, a + 256)
            d = min(770, b + 256)
            z[t:d, l:r] = height[t - b : d - b, l - a : r - a]
    if not np.isfinite(z).all() or np.min(z) < -12000:
        raise ValueError()
    return slope(z, y)


def pack(a):
    # 4-bit class plus run length minus one. Split runs at row boundaries.
    out = bytearray()
    for row in a:
        start = 0
        for end in [*list(np.flatnonzero(np.diff(row)) + 1), 64]:
            while start < end:
                n = min(16, end - start)
                out.append(int(row[start]) * 16 + n - 1)
                start += n
    return base64.b64encode(out).decode()


def generate(kind, x, y):
    root = Path("cache")
    dest = root / f"{kind}-{x}-{y}"
    stamp = root / (kind + ".last")
    if dest.exists() or (stamp.exists() and time.time() - stamp.stat().st_mtime < 12):
        return
    stamp.touch()
    a = nve(x, y) if kind == "terrain" else dem(x, y)
    preview = Image.fromarray(a)
    preview.putpalette([v >> s & 255 for v in COLORS for s in (16, 8, 0)])
    img = io.BytesIO()
    preview.save(img, format="PNG", transparency=0)
    pages = [[]]
    size = 0
    for i in sorted(
        range(144), key=lambda i: (i % 12 - 5.5) ** 2 + (i // 12 - 5.5) ** 2
    ):
        l = i % 12 * 64
        t = i // 12 * 64
        part = a[t : t + 64, l : l + 64]
        if not part.any():
            continue
        row = pack(part)
        if size + len(row) > 11000:
            pages.append([])
            size = 0
        pages[-1].append([i, row])
        size += len(row)
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        p = Path(tmp) / "output"
        p.mkdir()
        (p / "preview.json").write_text(
            json.dumps(dict(image=base64.b64encode(img.getvalue()).decode()))
        )
        for i, rows in enumerate(pages):
            (p / f"{i}.json").write_text(
                json.dumps(dict(status="terrain", rows=rows, more=i < len(pages) - 1))
            )
        p.rename(dest)
