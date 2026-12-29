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


def nve(x, y, scale=1):
    def m(i):
        return (i / 65536 - 1) * 20037508.342789244

    a = image(
        NVE,
        768,
        f="image",
        bbox=f"{m(x)},{-m(y + 96 * scale)},{m(x + 96 * scale)},{-m(y)}",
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


def slope(z, y, scale=1):
    # A one-pixel halo keeps derivatives continuous across Terrarium boundaries.
    dy, dx = np.gradient(z)
    lat = np.arctan(
        np.sinh(
            math.pi * (1 - 2 * (y * 8 / scale + np.arange(768) + 0.5) * scale / 1048576)
        )
    )
    metres = 40075016.68557849 * scale / 1048576 * np.cos(lat)
    degrees = np.degrees(
        np.arctan(np.hypot(dx[1:-1, 1:-1], dy[1:-1, 1:-1]) / metres[:, None])
    )
    return np.digitize(degrees, [25, 30, 35, 40, 45]).astype("uint8")


def elevation(x, y, scale=1):
    limit = 4096 // scale
    url = TERRARIUM if scale == 1 else TERRARIUM.rsplit("/", 1)[0] + "/9"
    x, y = x // scale, y // scale
    x0 = x * 8 - 1
    y0 = y * 8 - 1
    z = np.full((770, 770), np.nan)
    for j in range(y0 // 256, (y0 + 769) // 256 + 1):
        for i in range(x0 // 256, (x0 + 769) // 256 + 1):
            if j < 0 or j >= limit:
                raise ValueError()
            tile = image(f"{url}/{i % limit}/{j}.png", 256)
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
    return z


def dem(x, y, scale=1):
    return slope(elevation(x, y, scale), y, scale)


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


def rectangles(a):
    """Losslessly partition each class into non-overlapping vector rectangles."""
    active = {}
    for y, row in enumerate(a):
        start = 0
        current = {}
        for end in [*list(np.flatnonzero(np.diff(row)) + 1), len(row)]:
            c = int(row[start])
            if c:
                edge = (start, int(end), c)
                current[edge] = active.pop(edge, y)
            start = int(end)
        for (left, right, c), top in active.items():
            yield left, top, right - left, y - top, c
        active = current
    for (left, right, c), top in active.items():
        yield left, top, right - left, len(a) - top, c


def pack_vectors(a):
    # Each 32x32 quadrant fits a storage key even for a checkerboard.
    assert a.shape == (32, 32)
    out = bytearray()
    for x, y, w, h, c in rectangles(a):
        v = x | (y << 5) | ((w - 1) << 10) | ((h - 1) << 15) | (c << 20)
        out.extend(v.to_bytes(3, "little"))
    return base64.b64encode(out).decode()


def vector_preview(a):
    paths = [[] for _ in COLORS]
    for x, y, w, h, c in rectangles(a):
        paths[c].append(f"M{x} {y}h{w}v{h}h-{w}Z")
    return dict(
        paths=[
            [f"#{color:06x}", "".join(path)]
            for color, path in zip(COLORS, paths)
            if path
        ]
    )


def generate(kind, x, y):
    root = Path("cache")
    dest = root / f"{kind}-{x}-{y}"
    stamp = root / (kind + ".last")
    if dest.exists() or (stamp.exists() and time.time() - stamp.stat().st_mtime < 12):
        return
    stamp.touch()
    scale = 8 if kind.startswith("region-") else 1
    if scale == 8:
        kind = kind.removeprefix("region-")
        x, y = x - 336, y - 336
    if kind == "contours":
        return contour_pages(x, y, dest, scale)
    vector = kind in ("vterrain", "vdem")
    a = nve(x, y, scale) if kind in ("terrain", "vterrain") else dem(x, y, scale)
    pages = [[]]
    size = 0
    side = 32 if vector else 64
    n = 768 // side
    mid = (n - 1) / 2
    for i in sorted(
        range(n * n), key=lambda i: (i % n - mid) ** 2 + (i // n - mid) ** 2
    ):
        l = i % n * side
        t = i // n * side
        part = a[t : t + side, l : l + side]
        if not part.any():
            continue
        row = pack_vectors(part) if vector else pack(part)
        if size + len(row) > 11000:
            pages.append([])
            size = 0
        pages[-1].append([i, row])
        size += len(row)
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        p = Path(tmp) / "output"
        p.mkdir()
        if vector:
            (p / "preview.json").write_text(json.dumps(vector_preview(a)))
        for i, rows in enumerate(pages):
            (p / f"{i}.json").write_text(
                json.dumps(dict(status="terrain", rows=rows, more=i < len(pages) - 1))
            )
        p.rename(dest)


def contours(z):
    """One byte per axis, elevation in multiples of 50 m, per road tile."""
    import contourpy
    from shapely.geometry import LineString

    # Interpolate pixel centres onto common edges. Adjacent regions share endpoints.
    corners = (z[:-1, :-1] + z[1:, :-1] + z[:-1, 1:] + z[1:, 1:]) * 0.25
    for tile in range(144):
        x, y = tile % 12 * 64, tile // 12 * 64
        part = corners[y : y + 65, x : x + 65]
        generator = contourpy.contour_generator(z=part)
        out = bytearray()
        lo = max(1, math.ceil(part.min() / 50))
        hi = math.floor(part.max() / 50)
        for level in range(lo, hi + 1):
            for path in generator.lines(level * 50):
                if len(path) < 2:
                    continue
                line = LineString(path).simplify(0.36, preserve_topology=False)
                if line.length < 1:
                    continue
                pts = np.rint(np.asarray(line.coords) * 255 / 64).astype("uint8")
                for i in range(0, len(pts) - 1, 254):
                    chunk = pts[i : i + 255]
                    out.extend((level, len(chunk)))
                    out.extend(chunk.tobytes())
        yield tile, bytes(out)


def contour_pages(x, y, dest, scale=1):
    # Thin dense tiles without cutting a feature. Prioritize index lines.
    pages = [[]]
    size = 0
    partial = False
    for tile, data in contours(elevation(x, y, scale)):
        if len(data) > 5100:
            parts = []
            pos = 0
            while pos < len(data):
                end = pos + 2 + 2 * data[pos + 1]
                parts.append(data[pos:end])
                pos = end
            data = b"".join(p for p in parts if p[0] % 2 == 0)
            if len(data) > 5100:
                data = b"".join(p for p in parts if p[0] % 4 == 0)
            if len(data) > 5100:
                data = b""
            partial = True
        if not data:
            continue
        row = base64.b64encode(data).decode()
        if size + len(row) + 16 > 11000:
            pages.append([])
            size = 0
        pages[-1].append([tile, row])
        size += len(row) + 16
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        folder = Path(tmp) / "output"
        folder.mkdir()
        for i, rows in enumerate(pages):
            (folder / f"{i}.json").write_text(
                json.dumps(
                    dict(
                        status="contours",
                        rows=rows,
                        partial=partial,
                        more=i + 1 < len(pages),
                    )
                )
            )
        folder.rename(dest)
