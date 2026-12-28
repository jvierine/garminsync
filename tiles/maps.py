"""Build small indexed base maps, with no dependency on Garmin's map engine."""

import io
import json
import sqlite3
import time
from pathlib import Path

import requests
from PIL import Image, ImageDraw
from shapely.geometry import LineString, box
from shapely.ops import polygonize, unary_union
from tracks import degrees, grid

SIDE = 12
SIZE = 256
AGENT = "garminsync/1.0 (https://github.com/jvierine/garminsync)"


def streets(state, left, top):
    for f in sorted(
        state.glob("osm-*.json"), key=lambda f: f.stat().st_mtime, reverse=True
    ):
        if time.time() - f.stat().st_mtime > 30 * 86400:
            break
        a, b = map(int, f.stem.split("-")[1:])
        if a <= left <= a + 4 and b <= top <= b + 4:
            return json.loads(f.read_bytes())["elements"]
    a, b = left - 2, top - 2
    north, west = degrees(a * 8, b * 8)
    south, east = degrees((a + SIDE + 4) * 8, (b + SIDE + 4) * 8)
    query = f"""[out:json][timeout:75][bbox:{south:.6f},{west:.6f},{north:.6f},{east:.6f}];
    (way[highway][highway!~"^(construction|proposed|platform)$"];way[natural~"^(coastline|water|wood)$"];way[landuse=forest];way[waterway~"^(river|stream|canal)$"];way[railway=rail];way[leisure=park];);out tags geom;"""
    r = requests.get(
        "https://overpass-api.de/api/interpreter",
        params={"data": query},
        headers={"User-Agent": AGENT},
        timeout=100,
    )
    r.raise_for_status()
    body = r.json()
    if body.get("remark") or not body.get("elements"):
        raise ValueError("No complete OpenStreetMap response")
    f = state / f"osm-{a}-{b}.json"
    f.with_suffix(".tmp").write_bytes(r.content)
    f.with_suffix(".tmp").replace(f)
    return body["elements"]


def render(state, left, top):
    ways = streets(state, left, top)
    w = SIZE * SIDE
    im = Image.new("RGB", (w, w), "#17252c")
    d = ImageDraw.Draw(im)
    layers = [[] for _ in range(7)]
    coasts = []
    bounds = box(0, 0, w, w)
    for way in ways:
        tags = way["tags"]
        pts = []
        for p in way["geometry"]:
            x, y = grid(p["lat"], p["lon"])
            pts.append(((x / 8 - left) * SIZE, (y / 8 - top) * SIZE))
        if len(pts) < 2:
            continue
        road = tags.get("highway")
        if tags.get("natural") == "coastline":
            coasts.append(LineString(pts))
            layers[1].append((pts, "#3c95be", 2))
        elif road in (
            "footway",
            "path",
            "cycleway",
            "bridleway",
            "steps",
            "track",
            "pedestrian",
        ):
            layers[5].append(
                (
                    pts,
                    "#57d4c3" if road == "cycleway" else "#6bc6ae",
                    3 if road == "cycleway" else 2,
                )
            )
        elif road in ("primary", "secondary", "trunk", "motorway", "tertiary"):
            layers[4].append((pts, "#f6ebc9", 4))
        elif road:
            layers[3].append((pts, "#a3b5c2", 2))
        elif "waterway" in tags:
            layers[2].append((pts, "#3c95be", 2))
        elif "railway" in tags:
            layers[2].append((pts, "#707887", 2))
        elif pts[0] == pts[-1] and len(pts) > 3:
            layers[0].append(
                (pts, "#124470" if tags.get("natural") == "water" else "#1c3c35", 0)
            )
    # OSM coastlines run with water on the right. Screen y increases south.
    if coasts:
        lines = unary_union(coasts).intersection(bounds)
        for poly in polygonize(unary_union([bounds.boundary, lines])):
            point = poly.representative_point()
            line = min(coasts, key=lambda l: l.distance(point))
            t = line.project(point)
            p = line.interpolate(max(0, t - 0.01))
            q = line.interpolate(t + 0.01)
            if (q.x - p.x) * (point.y - p.y) - (q.y - p.y) * (point.x - p.x) > 0:
                d.polygon(list(poly.exterior.coords), fill="#124470")
                for hole in poly.interiors:
                    d.polygon(list(hole.coords), fill="#17252c")
    for layer in layers:
        for pts, color, width in layer:
            if width:
                d.line(pts, color, width)
            else:
                d.polygon(pts, fill=color)
    return im


def cycle(path, left, top):
    # Use an offline-authorized OpenCycleMap raster pack, TMS row order.
    with sqlite3.connect(Path(path).resolve().as_uri() + "?mode=ro", uri=True) as db:
        im = Image.new("RGB", (SIDE * SIZE, SIDE * SIZE))
        for row in range(SIDE):
            for col in range(SIDE):
                tile = db.execute(
                    "select tile_data from tiles where zoom_level=14 and tile_column=? and tile_row=?",
                    (left + col, 16383 - top - row),
                ).fetchone()
                if not tile:
                    raise ValueError(
                        "OpenCycleMap pack does not cover the selected area"
                    )
                im.paste(
                    Image.open(io.BytesIO(tile[0])).convert("RGB").resize((SIZE, SIZE)),
                    (col * SIZE, row * SIZE),
                )
        return im
