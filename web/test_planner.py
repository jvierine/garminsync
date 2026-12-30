"""Use disposable accounts and synthetic test points against the live web service."""

import secrets
import requests
from pathlib import Path

base = "https://pikos.org/tilerun/"


def call(s, action, status=200, **params):
    r = s.post(
        base + "api/" + action,
        json=params,
        headers={"Origin": "https://pikos.org"},
        timeout=25,
    )
    assert r.status_code == status, (action, r.status_code)
    return r.json()


def test():
    a, b = requests.Session(), requests.Session()
    try:
        for s in (a, b):
            call(
                s,
                "register",
                name="test_" + secrets.token_hex(10),
                password=secrets.token_hex(24),
            )
        dev = call(requests, "device", op="pair")
        call(a, "pair", code=dev["code"])

        def plan(sport, **params):
            return call(
                requests, "device", op="plan", token=dev["token"], sport=sport, **params
            )

        assert plan("run")["status"] == "gps"
        assert not plan("run", x=65536, y=65536)["pinned"]
        area = dict(x=72448, y=29600)
        px = area["x"] * 256 + 200
        py = area["y"] * 256 + 200
        t = call(a, "trip-add", title="Test", points=[[px, py], [px + 50, py + 50]])[
            "id"
        ]
        assert call(b, "trip", id=t)["points"] is None
        call(b, "plan", 400, sport="ski", trip=t, **area)
        call(a, "plan", 400, sport="ski", trip=t, x=8, y=8)
        call(a, "plan", sport="ski", trip=t, terrain=1, **area)
        p = plan("ski")
        assert (
            p["pinned"] and p["path"] == [[200, 200], [250, 250]] and p["terrain"] == 1
        )
        assert plan("mountain")["status"] == "gps"
        call(a, "plan", sport="mountain", terrain=2)
        assert plan("mountain", **area)["terrain"] == 2
        call(a, "map-size", 400, sport="run", x=1, y=7)
        size = call(a, "map-size", sport="run", **area)
        if not size.get("waiting"):
            assert size["bytes"] >= 0 and size["maxPage"] > 0 and size["pages"] > 0
            assert 0 <= size["compactBytes"] <= min(96000, size["bytes"])
        call(a, "plan", sport="run", **area)
        assert plan("run")["pinned"]
        local = plan("run", side=32)
        assert local["pinned"] and local["side"] == 32 and local["world"] is None
        assert not plan("run", x=area["x"]+16, y=area["y"], side=32)["pinned"]
        assert plan("run", **area)["pinned"]
        assert not plan("run", x=area["x"] - 48, y=area["y"])["pinned"]
        for dx, dy in [(48, 0), (-56, 0), (0, 48), (0, -56)]:
            x, y = area["x"] + dx, area["y"] + dy
            moved = plan("run", x=x, y=y)
            assert not moved["pinned"] and (moved["x"], moved["y"]) == (x, y)
        assert plan("run")["x"] == area["x"]
        call(a, "plan", sport="mountain", **area)
        for mode in ("ski", "mountain", "run"):
            assert plan(mode, **area)["pinned"]
            moved = plan(mode, x=area["x"] + 112, y=area["y"])
            assert not moved["pinned"] and moved["x"] == area["x"] + 112
            assert "path" not in moved
            assert plan(mode)["x"] == area["x"]
        assert plan("ski")["path"] == p["path"]
        call(a, "plan", sport="run")
        assert plan("run", x=8, y=8)["x"] == 8
        call(a, "trip-remove", id=t)
        assert "path" not in plan("ski")
        call(a, "plan", sport="ski", side=32, terrain=0)
        assert plan("ski")["status"] == "gps"
        guide = plan("ski", **area)
        assert guide["side"] == 32 and not guide["pinned"]
        call(requests, "device", op="report", token=dev["token"],
             report=dict(sport="ski", model="fr165", state="cached", capacity=10485760,
                         left=9400000, used=900000, ram=80000),
             cached=dict(id=guide["mapId"], roads="ready", terrain="off", contours="ready"))
        assert call(a, "ski-status")["watches"][0]["area"]["matches"]
        assert not call(b, "ski-status")["watches"]
        call(a, "plan", sport="ski", side=64, terrain=0)
        assert not call(a, "ski-status")["watches"][0]["area"]["matches"]
        assert plan("ski", **area)["side"] == 64
        for terrain in (1, 2):
            call(a, "preview", terrain=terrain, **area)
        print("GPS, pinned maps, private GPX, mode isolation and route removal passed")
    finally:
        for s in (a, b):
            if s.cookies:
                call(s, "delete")


if __name__ == "__main__":
    test()
    for path in ("garmin", "skimo", "mountainrun", "tilerun"):
        page = requests.get("https://pikos.org/" + path, timeout=10)
        assert page.status_code == 200
        assert ('value="fr645m"' in page.text) == (path != "garmin")
        for model in ("vivoactive4", "fr55", "fr170", "fr170m", "fr945", "fenix6", "fenix6s", "fenix6pro", "fenix6spro", "fenix6xpro"):
            assert (f'value="{model}"' in page.text) == (path == "tilerun")
        if path == "garmin":
            continue
        assert "<video" in page.text
        assert page.text.count("<canvas") == int(path == "tilerun")
        assert ('id="filmStill"' in page.text) == (path == "tilerun")
        assert 'id="pick"' in page.text and 'id="auto"' not in page.text
        assert "Clear area" not in page.text
        for name in ("replay.mp4", "pair.jpg", "ready.jpg", "map.jpg", "saved.jpg"):
            asset = f"assets/{path}/{name}"
            assert f"/tilerun/{asset}" in page.text
            local = Path(__file__).parent / asset
            assert requests.get(base + asset, timeout=20).content == local.read_bytes()
        part = requests.get(
            base + f"assets/{path}/replay.mp4",
            headers={"Range": "bytes=0-31"},
            timeout=10,
        )
        assert part.status_code == 206 and part.headers["Content-Type"] == "video/mp4"
        assert part.content[4:8] == b"ftyp"
    for file in Path(__file__).parent.glob("downloads/*/*.PRG"):
        assert (
            requests.get(
                base + "downloads/" + file.parent.name + "/" + file.name, timeout=10
            ).content
            == file.read_bytes()
        )
    print("Published pages and downloads verified")
