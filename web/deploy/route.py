"""Restore only the Tile Run prefix after a Caddyfile reload."""

import json
from urllib.request import urlopen, Request

base = "http://localhost:2019/config/apps/http/servers/"


def get(url):
    with urlopen(url, timeout=5) as r:
        return json.load(r)


paths = [
    "/tilerun",
    "/tilerun/*",
    "/skimo",
    "/skimo/",
    "/mountainrun",
    "/mountainrun/",
    "/garmin",
    "/garmin/",
]
for name, server in get(base).items():
    for i, route in enumerate(server["routes"]):
        if not any("pikos.org" in m.get("host", []) for m in route.get("match", [])):
            continue
        for j, h in enumerate(route.get("handle", [])):
            if h.get("handler") != "subroute":
                continue
            url = f"{base}{name}/routes/{i}/handle/{j}/routes/"
            routes = get(url)
            for existing in routes:
                if existing.get("@id") == "tilerun":
                    if existing["match"][0]["path"] != paths:
                        if (
                            existing["handle"][0]["upstreams"][0]["dial"]
                            != "127.0.0.1:18774"
                        ):
                            raise SystemExit("Unexpected route")
                        req = Request(
                            "http://localhost:2019/id/tilerun/match/0/path",
                            method="PATCH",
                            data=json.dumps(paths).encode(),
                            headers={"Content-Type": "application/json"},
                        )
                        with urlopen(req, timeout=15) as r:
                            assert r.status == 200
                    quit()
            if any(
                any(
                    p.startswith("/tilerun")
                    for m in r.get("match", [])
                    for p in m.get("path", [])
                )
                for r in routes
            ):
                quit()
            if routes != h["routes"]:
                raise SystemExit("Changed routes")
            rule = {
                "@id": "tilerun",
                "match": [{"path": paths}],
                "handle": [
                    {
                        "handler": "reverse_proxy",
                        "upstreams": [{"dial": "127.0.0.1:18774"}],
                    }
                ],
                "terminal": True,
            }
            req = Request(
                url + "0",
                method="PUT",
                data=json.dumps(rule).encode(),
                headers={"Content-Type": "application/json"},
            )
            with urlopen(req, timeout=15) as resp:
                assert resp.status == 200
            assert get(url)[0].get("@id") == "tilerun"
            quit()
raise SystemExit("Missing pikos.org subroute")
