"""Squadrats coverage snapshots and Garmin activity deltas."""

import hashlib
import itertools
import json
import os
import tempfile
import xml.etree.ElementTree as ET
from collections import defaultdict
from datetime import UTC, datetime
from pathlib import Path

from tracks import grid

FIT_EPOCH = 631065600
MODES = ("garmin", "kml", "combined")


def polygon_cells(polygon, step):
    # Squadrats exports merged grid rectangles with holes. Pair all vertical
    # crossings on each tile-centre scanline using the even-odd rule.
    rows = defaultdict(list)
    for node in polygon.findall(".//{*}LinearRing/{*}coordinates"):
        points = []
        for item in (node.text or "").split():
            lon, lat, *_ = item.split(",")
            x, y = grid(float(lat), float(lon))
            x, y = x / step, y / step
            if abs(x - round(x)) > 0.02 or abs(y - round(y)) > 0.02:
                raise ValueError("KML vertices must align with the Squadrats grid")
            points.append((round(x), round(y)))
        if len(points) < 4 or points[0] != points[-1]:
            raise ValueError("Incomplete KML ring")
        for (x, y), (u, v) in itertools.pairwise(points):
            if x != u and y != v:
                raise ValueError("Non-grid KML edge")
            for row in range(min(y, v), max(y, v)):
                rows[row].append(x)
    for row, cols in rows.items():
        cols.sort()
        if len(cols) % 2:
            raise ValueError("Unclosed KML polygon")
        for left, right in zip(cols[::2], cols[1::2]):
            for col in range(left, right):
                yield col, row


def parents(cells):
    return {(x // 8, y // 8) for x, y in cells}


def snapshot(path):
    root = ET.parse(path)
    layers = {"squadrats": set(), "squadratinhos": set()}
    named = False
    for mark in root.findall(".//{*}Placemark"):
        name = mark.findtext("{*}name", "").strip().lower()
        if name not in layers:
            continue
        named = True
        cells = set()
        for poly in mark.findall(".//{*}Polygon"):
            cells.update(polygon_cells(poly, 8 if name == "squadrats" else 1))
        expected = mark.findtext(".//{*}Data[@name='size']/{*}value")
        if expected is not None and len(cells) != int(expected):
            raise ValueError(f"Expected {expected} {name}, decoded {len(cells)}")
        layers[name].update(cells)
    minis = layers["squadratinhos"]
    if not named:
        # Legacy individual zoom-17 polygons.
        for poly in root.findall(".//{*}Polygon"):
            points = set(polygon_cells(poly, 1))
            if len(points) != 1:
                raise ValueError("Expected individual zoom-17 tiles")
            minis.update(points)
    if not minis:
        raise ValueError("No Squadratinhos in KML")
    return minis, layers["squadrats"] or parents(minis)


def mode(config):
    source = config.get("history", "kml" if config.get("kml") else "garmin")
    if source not in MODES:
        raise ValueError("Unknown history source")
    return source


def coverage(config, garmin, recent):
    source = mode(config)
    if source == "garmin":
        return garmin, parents(garmin)
    minis, big = snapshot(config["kml"])
    if source == "combined":
        minis.update(recent)
        big.update(parents(recent))
    return minis, big


def atomic(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        f.write(data)
    os.replace(f.name, path)


def configure(state, config, args):
    if args:
        source = args[0]
        if (
            source not in MODES
            or len(args) > 2
            or (source == "garmin" and len(args) > 1)
        ):
            raise ValueError(
                "Usage: garminsync tiles history [garmin|kml|combined [FILE.kml]]"
            )
        if len(args) == 2:
            path = Path(args[1]).expanduser()
            data = path.read_bytes()
            target = state / (
                "history-" + hashlib.sha256(data).hexdigest()[:16] + ".kml"
            )
            atomic(target, data)
            config.update(kml=str(target), kml_timestamp=path.stat().st_mtime)
        config["history"] = source
    source = mode(config)
    if source != "garmin":
        if not config.get("kml"):
            raise ValueError("Supply a Squadrats KML file first")
        minis, big = snapshot(config["kml"])
        config.setdefault("kml_timestamp", Path(config["kml"]).stat().st_mtime)
        print(len(big), "Squadrats,", len(minis), "Squadratinhos in snapshot")
        print(
            "Snapshot time",
            datetime.fromtimestamp(config["kml_timestamp"], UTC),
        )
    if args:
        atomic(state / "settings.json", json.dumps(config, indent=2).encode())
    print("Tile Run history", source)
