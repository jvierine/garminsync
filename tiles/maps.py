"""Build small indexed base maps, with no dependency on Garmin's map engine."""

import io
import json
import sqlite3
import time
from pathlib import Path

import requests
from PIL import Image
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
    sea = []
    if coasts:
        lines = unary_union(coasts).intersection(bounds)
        for poly in polygonize(unary_union([bounds.boundary, lines])):
            point = poly.representative_point()
            line = min(coasts, key=lambda l: l.distance(point))
            t = line.project(point)
            p = line.interpolate(max(0, t - 0.01))
            q = line.interpolate(t + 0.01)
            if (q.x - p.x) * (point.y - p.y) - (q.y - p.y) * (point.x - p.x) > 0:
                sea.append((list(poly.exterior.coords), "#124470", 0))
                for hole in poly.interiors:
                    sea.append((list(hole.coords), "#17252c", 0))
    layers.insert(0, sea)
    return vector_tiles(layers)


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


def vector_tiles(layers):
    """One clipped geometry stream per z14 cell, shared across detail zooms."""
    from shapely import STRtree
    from shapely.geometry import Polygon

    styles = [
        "#17252c",
        "#124470",
        "#1c3c35",
        "#3c95be",
        "#707887",
        "#a3b5c2",
        "#f6ebc9",
        "#57d4c3",
        "#6bc6ae",
    ]
    features = []
    for layer in layers:
        for pts, color, width in layer:
            if width:
                shape = LineString(pts)
            else:
                shape = Polygon(pts)
                if not shape.is_valid:
                    shape = shape.buffer(0)
            shape = shape.simplify(1.15)
            if not shape.is_empty and (width or shape.area > 16):
                features.append((shape, styles.index(color)))
    tree = STRtree([item[0] for item in features])
    for j in range(SIDE):
        for i in range(SIDE):
            x, y = i * SIZE, j * SIZE
            bounds = box(x, y, x + SIZE, y + SIZE)
            # A road is stored once. A two-byte length lets a zoomed-out
            # view skip a whole detail group without decoding its points.
            groups = [bytearray() for _ in range(4)]

            def emit(shape, style, x=x, y=y, groups=groups):
                if shape.is_empty:
                    return
                if hasattr(shape, "geoms"):
                    for part in shape.geoms:
                        emit(part, style)
                    return
                if shape.geom_type == "Polygon":
                    outline = shape.exterior
                    if len(outline.coords) > 63 or shape.interiors:
                        l, t, r, b = shape.bounds
                        if r - l > b - t:
                            pair = (
                                box(l, t, (l + r) / 2, b),
                                box((l + r) / 2, t, r, b),
                            )
                        else:
                            pair = (
                                box(l, t, r, (t + b) / 2),
                                box(l, (t + b) / 2, r, b),
                            )
                        if shape.area > 1:
                            for half in pair:
                                emit(shape.intersection(half), style)
                        return
                elif shape.geom_type == "LineString" and style >= 3:
                    outline = shape
                else:
                    return
                l, t, r, b = outline.bounds
                size = max(r - l, b - t)
                if style == 6 or (style < 3 and size >= 80):
                    first = 0
                elif style == 7 or size >= 95:
                    first = 1
                elif size >= 42:
                    first = 2
                else:
                    first = 3
                stream = groups[first]
                coords = [
                    (round((u - x) * 255 / SIZE), round((v - y) * 255 / SIZE))
                    for u, v in outline.coords
                ]
                for k in range(0, len(coords) - 1, 254):
                    part = coords[k : k + 255]
                    stream.extend((style, len(part)))
                    for point in part:
                        stream.extend(point)

            for idx in sorted(tree.query(bounds)):
                shape, style = features[idx]
                emit(shape.intersection(bounds), style)
            yield (
                b"".join(len(g).to_bytes(2, "big") + g for g in groups)
                if any(groups)
                else b""
            )
