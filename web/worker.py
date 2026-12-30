"""Bounded helpers for the existing Garmin file and vector codecs."""

import base64
import io
import json
import resource
import sys
import time
from pathlib import Path
from datetime import datetime

resource.setrlimit(resource.RLIMIT_AS, (900 << 20, 900 << 20))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tiles"))
from tracks import grid, decode, N
from history import snapshot, parents, FIT_EPOCH
from defusedxml import ElementTree as ET


class File(io.BytesIO):
    def open(self, *args):
        self.seek(0)
        return self

    def __exit__(self, *args):
        self.seek(0)  # Rewind after the header check for FitReader.


def pack(minis, big, started=0, track=None):
    return dict(started=started, track=track, cells=[f"{x}/{y}" for x, y in minis]
                + [f"p{8*x}/{8*y}" for x, y in big])


def read(kind, raw):
    if kind == "fit":
        trace = []
        first, hits = decode(File(raw), first_fix=True, trace=trace)
        cells = {divmod(k, N) for k in hits}
        return [pack(cells, parents(cells), first[0] + FIT_EPOCH, trace)]
    tree = ET.fromstring(raw, forbid_dtd=True)
    if kind == "kml":
        return [pack(*snapshot(io.BytesIO(raw)))]
    activities = []
    for track in tree.iterfind(".//{*}trk"):
        trace = []
        cells = set()
        started = 0
        for p in track.iterfind(".//{*}trkpt"):
            lat, lon = float(p.attrib["lat"]), float(p.attrib["lon"])
            if abs(lat) < 85.0511 and abs(lon) < 180:
                x, y = grid(lat, lon)
                cells.add((int(x), int(y)))
                trace.extend((round(lat*1e5),round(lon*1e5)))
                stamp = p.findtext("{*}time")
                if stamp and not started:
                    try:
                        dt = datetime.fromisoformat(stamp.strip().replace("Z", "+00:00"))
                        if dt.tzinfo:
                            started = int(dt.timestamp())
                    except ValueError:
                        pass
        if cells:
            activities.append(pack(cells, parents(cells), started, trace))
    if not activities:
        raise ValueError()
    return activities


def regional_tiles(x, y):
    import requests
    from maps import vector_tiles, AGENT
    from tracks import grid, degrees

    # Keep the usual 12 x 12 watch grid, at eight times the ground scale.
    left, top = x - 336, y - 336
    north, west = degrees(left, top)
    south, east = degrees(left + 768, top + 768)
    query = f"""[out:json][timeout:75][bbox:{south:.6f},{west:.6f},{north:.6f},{east:.6f}];
(way[highway~"^(trunk|primary|secondary|tertiary|unclassified|path|track|bridleway|cycleway|motorway)$"];way[natural=coastline];);out tags geom qt;"""
    response = requests.get(
        "https://overpass-api.de/api/interpreter",
        params={"data": query},
        headers={"User-Agent": AGENT},
        timeout=100,
    )
    response.raise_for_status()
    raw = response.json()
    if raw.get("remark") or not raw.get("elements"):
        raise ValueError("Incomplete regional OSM response")
    layers = [[], [], []]
    for way in raw["elements"]:
        points = [
            ((a - left) * 4, (b - top) * 4)
            for a, b in (grid(p["lat"], p["lon"]) for p in way["geometry"])
        ]
        if len(points) < 2:
            continue
        road = way["tags"].get("highway")
        if not road:
            layers[0].append((points, "#3c95be", 2))
        elif road in ("path", "track", "bridleway", "cycleway"):
            layers[2].append((points, "#6bc6ae", 2))
        else:
            layers[1].append((points, "#f6ebc9", 4))
    # Stitch adjacent ways before quantizing. Tiny standalone segments
    # disappear at this scale and otherwise crowd out longer trails.
    from shapely import MultiLineString, line_merge, get_parts

    merged = []
    for layer in layers:
        if layer:
            lines = line_merge(MultiLineString([pts for pts, _, _ in layer]))
            merged.append(
                [
                    (list(line.coords), *layer[0][1:])
                    for line in get_parts(lines)
                    if line.length >= 1.5
                ]
            )
    return vector_tiles(merged)


def roads(x, y, regional=False):
    from maps import render
    import shutil

    root = Path("cache")
    dest = root / (("region-roads-" if regional else "") + f"{x}-{y}")
    now = time.time()
    stamp = root / ("region.last" if regional else "last")
    if stamp.exists() and now - stamp.stat().st_mtime < 65:
        return
    stamp.touch()
    for f in root.iterdir():
        if f.is_dir() and now - f.stat().st_mtime > 30 * 86400:
            shutil.rmtree(f)
    if dest.exists():
        return
    import tempfile

    with tempfile.TemporaryDirectory(dir=root) as tmp:
        tiles = list(
            regional_tiles(x, y) if regional else render(Path(tmp), x // 8, y // 8)
        )
    pages = [[]]
    size = total = 0
    partial = False
    # Deliver nearby roads first. Keep complete vector features and respect
    # the per-key storage limit by dropping detail groups on dense tiles.
    for i in sorted(
        range(144), key=lambda i: (i % 12 - 5.5) ** 2 + (i // 12 - 5.5) ** 2
    ):
        tile = tiles[i]
        end = 0
        while end < len(tile):
            nxt = end + 2 + int.from_bytes(tile[end : end + 2], "big")
            if nxt > (5500 if regional else 4500):
                partial = True
                break
            end = nxt
        if not end:
            continue
        s = base64.b64encode(tile[:end]).decode()
        if total + len(s) > 420000:
            partial = True
            break
        if size + len(s) > 11500:
            pages.append([])
            size = 0
        pages[-1].append([i, s])
        size += len(s)
        total += len(s)
    dest.mkdir()
    for i in reversed(range(len(pages))):
        (dest / f"{i}.json").write_text(
            json.dumps(
                dict(
                    status="roads",
                    partial=partial,
                    rows=pages[i],
                    more=i + 1 < len(pages),
                )
            )
        )


if __name__ == "__main__":
    if sys.argv[1].removeprefix("region-") in (
        "terrain",
        "dem",
        "vterrain",
        "vdem",
        "contours",
    ):
        from terrain import generate

        generate(sys.argv[1], int(sys.argv[2]), int(sys.argv[3]))
    elif sys.argv[1] in ("roads", "region-roads"):
        roads(int(sys.argv[2]), int(sys.argv[3]), sys.argv[1] == "region-roads")
    else:
        print(json.dumps(read(sys.argv[1], sys.stdin.buffer.read())))
