import base64
import fcntl
import hashlib
import json
import os
import shutil
import sqlite3
import subprocess as sp
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
from pathlib import Path

from maps import cycle, render
from PIL import Image, ImageDraw
from tracks import grid, index

HERE = Path(__file__).resolve().parent
STATE = Path.home() / ".local/share/garminsync/tiles"


def signing_key(state):
    # Decrypt only into memory. Use an anonymous file descriptor for monkeyc.
    if os.environ.get("GARMIN_DEVELOPER_KEY"):
        return Path(os.environ["GARMIN_DEVELOPER_KEY"]).read_bytes()
    sys.path.insert(0, str(Path.home() / "src/login"))
    import uit_vault as v

    path = state / "developer4096.der.gpg"
    secret = v.keyring("lookup")
    if not path.exists():
        pem = sp.check_output(["openssl", "genrsa", "4096"], stderr=sp.DEVNULL)
        der = sp.check_output(
            ["openssl", "pkcs8", "-topk8", "-nocrypt", "-outform", "DER"], input=pem
        )
        data = v.crypt(
            secret, der, ["--quiet", "--symmetric", "--cipher-algo", "AES256"]
        )
        if v.crypt(secret, data, ["--quiet", "--decrypt"]) != der:
            raise ValueError("Signing key verification failed")
        with path.open("xb") as f:
            f.write(data)
    return v.crypt(secret, path.read_bytes(), ["--quiet", "--decrypt"])


def centers(state, override):
    db = sqlite3.connect(state / "tracks.sqlite")
    points = sorted(
        (
            json.loads(v)
            for (v,) in db.execute(
                "select payload from tracks where payload like '[[%'"
            )
        ),
        reverse=True,
    )
    db.close()
    if override:
        points = [((0, *override), [])]
    # Copies of a FIT activity share a GPS end time.
    latest = {}
    for (t, lat, lon), ids in points:
        latest.setdefault(t, (lat, lon, ids))
        if len(latest) == 10:
            break
    result = []
    for lat, lon, ids in latest.values():
        x, y = grid(lat, lon)
        end = (int(x / 8), int(y / 8))
        cells = {(i // 8, j // 8) for i, j in (divmod(k, 131072) for k in ids)}
        cells.add(end)

        def covered(cell):
            return any(
                a <= cell[0] < a + 12 and b <= cell[1] < b + 12 for a, b in result
            )

        if all(map(covered, cells)):
            continue
        xx, yy = zip(*cells)
        if max(xx) - min(xx) < 12 and max(yy) - min(yy) < 12:
            cx, cy = (min(xx) + max(xx) + 1) // 2, (min(yy) + max(yy) + 1) // 2
        else:
            cx, cy = end
        result.append((cx - 6, cy - 6))
    if not result:
        raise ValueError("No GPS activities. Specify center in settings.")
    return result, grid(*points[0][0][1:])


def kml(path):
    cells = set()
    for node in ET.parse(path).findall(
        ".//{*}outerBoundaryIs/{*}LinearRing/{*}coordinates"
    ):
        pts = [
            grid(float(p[1]), float(p[0]))
            for p in (v.split(",") for v in node.text.split())
        ]
        xx, yy = zip(*pts)
        if abs(max(xx) - min(xx) - 1) > 0.02 or abs(max(yy) - min(yy) - 1) > 0.02:
            raise ValueError("Expected individual zoom-17 tiles")
        cells.add((round(min(xx)), round(min(yy))))
    if not cells:
        raise ValueError("No Squadratinhos in KML")
    return cells


def generate(out, areas, center, cells, state, pack):
    res = out / "resources"
    icon = Image.new("RGB", (54, 54), "#061116")
    d = ImageDraw.Draw(icon)
    for x in (7, 29):
        for y in (7, 29):
            d.rounded_rectangle(
                (x, y, x + 17, y + 17), 3, fill="#ffb731" if x + y == 36 else "#20c7af"
            )
    icon.save(res / "icon.png")
    xml = ["<drawables>", '<bitmap id="LauncherIcon" filename="icon.png"/>']
    resources = ["<jsonDataResources>"]
    ids = []
    bits = []
    large = []
    parents = {(x // 8, y // 8) for x, y in cells}
    for a, b in areas:
        bits.append(
            [
                "".join(
                    "1" if (a * 8 + i, b * 8 + j) in cells else "0" for i in range(96)
                )
                for j in range(96)
            ]
        )
        large.append(
            [
                "".join("1" if (a + i, b + j) in parents else "0" for i in range(12))
                for j in range(12)
            ]
        )
        if not pack:
            for stream in render(state, a, b):
                name = f"M{len(ids)}"
                chunks = [
                    base64.b64encode(stream[k : k + 1200]).decode()
                    for k in range(0, len(stream), 1200)
                ]
                resources.append(
                    f'<jsonData id="{name}">{json.dumps(chunks)}</jsonData>'
                )
                ids.append("Rez.JsonData." + name)
            continue
        im = cycle(pack, a, b)
        for width in (16, 32, 64, 128, 256, 384):
            if width <= 64:
                from PIL import ImageFilter

                reduced = im.resize((width * 24, width * 24), Image.Resampling.BOX)
                reduced = reduced.filter(ImageFilter.MaxFilter(3)).resize(
                    (width * 12, width * 12), Image.Resampling.BOX
                )
                for j in range(3):
                    for i in range(3):
                        name = f"M{len(ids)}"
                        n = width * 4
                        reduced.crop((i * n, j * n, (i + 1) * n, (j + 1) * n)).quantize(
                            16, dither=Image.Dither.NONE
                        ).save(res / (name + ".png"))
                        xml.append(
                            f'<bitmap id="{name}" filename="{name}.png" compress="true" dithering="none"/>'
                        )
                        ids.append("Rez.Drawables." + name)
                continue
            for j in range(12):
                for i in range(12):
                    name = f"M{len(ids)}"
                    tile = im.crop((i * 256, j * 256, (i + 1) * 256, (j + 1) * 256))
                    if width != 256:
                        tile = tile.resize(
                            (width, width),
                            Image.Resampling.NEAREST
                            if width == 384
                            else Image.Resampling.BOX,
                        )
                    tile.quantize(16, dither=Image.Dither.NONE).save(
                        res / (name + ".png")
                    )
                    xml.append(
                        f'<bitmap id="{name}" filename="{name}.png" compress="true" dithering="none"/>'
                    )
                    ids.append("Rez.Drawables." + name)
    (res / "tiles.xml").write_text("\n".join(xml + ["</drawables>"]))
    (res / "vectors.xml").write_text("\n".join(resources + ["</jsonDataResources>"]))
    data = [
        [a * 8 for a, b in areas],
        [b * 8 for a, b in areas],
        bits,
        large,
        round(center[0] - areas[0][0] * 8, 4),
        round(center[1] - areas[0][1] * 8, 4),
    ]
    with (out / "source/Atlas.mc").open("w") as f:
        print("function makeAtlas(){return " + json.dumps(data) + ";}", file=f)
        print(
            'function credit(){return "' + ("© Thunderforest" if pack else "") + '";}',
            file=f,
        )
        print(
            "function vectorMap(){return " + ("false" if pack else "true") + ";}",
            file=f,
        )
        print("function tileId(id){switch(id/24){", file=f)
        for i in range(0, len(ids), 24):
            print(
                f"case {i // 24}: return [" + ",".join(ids[i : i + 24]) + "][id%24];",
                file=f,
            )
        print("} return Rez.Drawables.LauncherIcon;}", file=f)


def build(state, root, config):
    _, cells = index(root, state)
    if config.get("kml"):
        cells = kml(config["kml"])
    areas, center = centers(state, config.get("center"))
    pack = config.get("mbtiles")
    # Avoid rerendering and recompiling an unchanged atlas on each USB plug.
    prg = state / "TILERUN.PRG"
    stamp = state / "digest"
    h = hashlib.sha256(json.dumps([areas, center, sorted(cells), pack]).encode())
    for pattern in (
        "*.py",
        "source/*.mc",
        "resources/*",
        "manifest.xml",
        "monkey.jungle",
    ):
        for path in sorted(HERE.glob(pattern)):
            h.update(path.read_bytes())
    if pack:
        h.update(str(Path(pack).stat().st_mtime_ns).encode())

    def fingerprint():
        digest = h.copy()
        if not pack:
            for path in sorted(state.glob("osm-*.json")):
                if time.time() - path.stat().st_mtime < 30 * 86400:
                    digest.update(f"{path.name} {path.stat().st_mtime_ns}".encode())
        if prg.is_file():
            digest.update(prg.read_bytes())
        return digest.hexdigest()

    if prg.is_file() and stamp.is_file() and stamp.read_text() == fingerprint():
        return prg
    with tempfile.TemporaryDirectory(dir=state) as tmp:
        out = Path(tmp)
        for folder in ("source", "resources"):
            shutil.copytree(HERE / folder, out / folder)
        for f in ("manifest.xml", "monkey.jungle"):
            shutil.copy(HERE / f, out)
        generate(out, areas, center, cells, state, pack)
        fd = os.memfd_create("connectiq-sign")
        try:
            os.write(fd, signing_key(state))
            os.lseek(fd, 0, 0)
            env = dict(
                os.environ, PATH=str(state / "jre/bin") + ":" + os.environ["PATH"]
            )
            sp.run(
                [
                    str(state / "sdk/bin/monkeyc"),
                    "-f",
                    "monkey.jungle",
                    "-d",
                    "fr165",
                    "-r",
                    "-y",
                    f"/proc/self/fd/{fd}",
                    "-o",
                    "TILERUN.PRG",
                ],
                pass_fds=(fd,),
                cwd=out,
                env=env,
                check=True,
            )
        finally:
            os.close(fd)
        (out / "TILERUN.PRG").replace(prg)
        stamp.write_text(fingerprint())
        return prg


if __name__ == "__main__":
    os.umask(0o077)
    with (STATE / "lock").open("w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        settings = STATE / "settings.json"
        prg = build(
            STATE,
            Path("/data/garmin"),
            json.loads(settings.read_text()) if settings.exists() else {},
        )
        print("Tile Run built:", prg.stat().st_size, "bytes")
