"""Index only point hits from local Garmin activities. Never bridge GPS gaps."""

import json
import math
import os
import sqlite3
from concurrent.futures import ProcessPoolExecutor

import fitdecode

N = 1 << 17


def grid(lat, lon):
    return (lon + 180) / 360 * N, (
        1 - math.asinh(math.tan(math.radians(lat))) / math.pi
    ) * N / 2


def degrees(x, y):
    return math.degrees(
        math.atan(math.sinh(math.pi * (1 - 2 * y / N)))
    ), x * 360 / N - 180


def activity(p):
    with p.open("rb") as f:
        d = f.read(256)
    if len(d) < 20 or d[8:12] != b".FIT":
        return False
    i = d[0]
    if d[i] & 64 and d[i + 3 : i + 5] == b"\0\0":
        j = i + 6 + 3 * d[i + 5]
        if j + 1 < len(d) and not d[i] & 32:
            pos = j + 1
            for k in range(i + 6, j, 3):
                if d[k] == 0 and pos < len(d):
                    return d[pos] == 4
                pos += d[k + 1]
    return True


def decode(p, *, first_fix=False, trace=None):
    try:
        if not activity(p):
            return None
        cells = set()
        last = None
        with fitdecode.FitReader(
            p, processor=None, check_crc=fitdecode.CrcCheck.DISABLED
        ) as f:
            for r in f:
                if not isinstance(r, fitdecode.FitDataMessage):
                    continue
                if (
                    r.global_mesg_num == 0
                    and r.get_value(0, fallback=None, raw_value=True) != 4
                ):
                    return None
                if r.global_mesg_num != 20:
                    continue
                lat = r.get_value(0, fallback=None, raw_value=True)
                lon = r.get_value(1, fallback=None, raw_value=True)
                if lat is None or lon is None:
                    continue
                lat *= 180 / 2**31
                lon *= 180 / 2**31
                if abs(lat) >= 85.0511 or abs(lon) >= 180 or lat == lon == 0:
                    continue
                x, y = grid(lat, lon)
                cells.add(int(x) * N + int(y))
                if trace is not None:
                    trace.extend((round(lat*1e5),round(lon*1e5)))
                t = r.get_value(253, fallback=None, raw_value=True)
                if t is not None and (not first_fix or last is None):
                    last = (t, lat, lon)
        return (last, list(cells)) if last else None
    except Exception as e:  # noqa: BLE001 - isolate unreadable FIT files
        return type(e).__name__


def index(root, state, backup=None, *, after=None, recent=None):
    db = sqlite3.connect(state / "tracks.sqlite")
    db.execute(
        "CREATE TABLE IF NOT EXISTS tracks(path TEXT PRIMARY KEY,size INTEGER,mtime INTEGER,payload TEXT)"
    )
    known = {p: (s, t) for p, s, t in db.execute("select path,size,mtime from tracks")}
    paths = list(root.glob("connect/*/unpacked/**/*.fit"))
    days = sorted(root.glob("????-??-??"))
    if backup and backup not in days:
        days.append(backup)
    unique = {}
    for day in days:
        for p in (day / "GARMIN" / "Activity").glob("*.[fF][iI][tT]"):
            st = p.stat()
            unique.setdefault((st.st_dev, st.st_ino), p)
    paths.extend(unique.values())
    pending = []
    for p in paths:
        st = p.stat()
        if known.get(str(p)) != (st.st_size, st.st_mtime_ns):
            pending.append(p)
    if pending:
        print("Indexing", len(pending), "FIT files", flush=True)
        with ProcessPoolExecutor(min(os.cpu_count() or 1, 8)) as pool:
            for i, (p, v) in enumerate(
                zip(pending, pool.map(decode, pending, chunksize=12))
            ):
                st = p.stat()
                db.execute(
                    "insert or replace into tracks values(?,?,?,?)",
                    (str(p), st.st_size, st.st_mtime_ns, json.dumps(v)),
                )
                if i % 500 == 0:
                    db.commit()
        db.commit()
    cells = set()
    last = None
    errors = 0
    for (s,) in db.execute("select payload from tracks where payload!='null'"):
        v = json.loads(s)
        if isinstance(v, str):
            errors += 1
            continue
        loc, ids = v
        if not last or loc[0] > last[0]:
            last = loc
        track = {divmod(i, N) for i in ids}
        cells.update(track)
        if after is not None and loc[0] > after:
            recent.update(track)
    db.close()
    print(
        len(cells),
        "Tileinhos,",
        len({(x // 8, y // 8) for x, y in cells}),
        "Tiles,",
        errors,
        "unreadable files",
        flush=True,
    )
    return last, cells
