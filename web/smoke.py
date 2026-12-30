"""Exercise a deployed instance using disposable accounts and synthetic coverage."""

import base64
import time
import secrets, requests, struct
from pathlib import Path

site = "https://pikos.org/tilerun/"
assert requests.get(site[:-1]).url == site
for prg in Path(__file__).parent.glob("downloads/*/TILERUN.PRG"):
    r = requests.get(site + "downloads/" + prg.parent.name + "/TILERUN.PRG")
    assert r.content == prg.read_bytes(), prg.parent.name
print("Watch downloads verified")


def call(s, action, data, expected=200):
    kw = {"json": data} if isinstance(data, dict) else {"data": data}
    r = s.post(site + "api/" + action, headers={"Origin": "https://pikos.org"}, **kw)
    assert r.status_code == expected, (action, r.status_code)
    return r.json()


a, b = requests.Session(), requests.Session()
try:
    challenge = call(a, "google-start", {"link": False})
    invalid = {"nonce": challenge["nonce"], "credential": "invalid", "link": False}
    assert "expired" in call(b, "google", invalid, 401)["error"]
    assert "verified" in call(a, "google", invalid, 401)["error"]
    assert "expired" in call(a, "google", invalid, 401)["error"]
    print("Google challenge isolation, invalid credential and replay rejection passed")
    for s in (a, b):
        auth = dict(name="test_" + secrets.token_hex(8), password=secrets.token_hex(20))
        call(s, "register", auth)
        call(s, "logout", {})
        call(s, "login", auth)
    call(requests, "scores", {}, 401)
    call(requests, "profile", {}, 401)
    public = dict(name="Runner " + secrets.token_hex(6), listed=True)
    assert call(a, "me", {})["profile"]["name"].startswith("Runner ")
    assert call(a, "profile", public) == public
    grant = call(requests, "device", {"op": "pair"})

    def watch(op, **kw):
        return call(requests, "device", dict(op=op, token=grant["token"], **kw))

    assert watch("check")["status"] == "pending"
    call(a, "pair", {"code": grant["code"]})
    call(b, "pair", {"code": grant["code"]}, 400)
    assert watch("check")["status"] == "linked"
    report = dict(sport="run", model="fr165", capacity=10485760, used=32000,
                  left=10322688, ram=50000, state="partial")
    assert watch("report", report=report)["status"] == "reported"
    call(requests, "watch-status", {}, 401)
    assert call(b, "watch-status", {}) == {"devices": []}
    assert call(a, "watch-status", {}) == {"devices": call(a, "me", {})["devices"]}
    device_report = call(a, "me", {})["devices"][0][2]
    assert device_report.pop("seen") > 0 and device_report == report
    assert not call(b, "me", {})["devices"]
    call(requests, "device", dict(op="report", token=grant["token"],
         report=dict(report, left=10485760)), 400)
    for _ in range(2):
        assert watch("push", keys=["p65536/65536", "65537/65537"])["status"] == "saved"
    for _ in range(2):
        assert watch("push", keys=["p65536/65536", "65537/65537"],
                     started=1700000000, offset=0, last=True, metres=42,
                     track=[-300,300,-339,300])["status"]=="saved"
    runs = call(a, "activities", {})["runs"]
    assert len(runs)==1 and runs[0]["replay"] and runs[0]["metres"]==42
    assert call(b, "activities", {})["runs"]==[]
    call(b,"replay",dict(id=runs[0]["id"]),404)
    call(a,"activity-remove",dict(id=runs[0]["id"]))
    assert call(a, "activities", {})["runs"]==[]
    print("Private watch replay history and retries verified")
    for viewer in (a, b):
        scores = call(viewer, "scores", {})
        for key in ("tiles", "minis"):
            rows = [r for r in scores[key] if r["name"] == public["name"]]
            assert len(rows) == 1 and rows[0]["points"] == 1
            assert rows[0]["me"] == (viewer is a)
            assert set(rows[0]) == {"name", "rank", "me", "points"}
    call(a, "profile", dict(public, listed=False))
    assert not call(a, "me", {})["profile"]["listed"]
    assert public["name"] not in str(call(b, "scores", {}))
    print("High scores, visibility and names verified")
    grid = watch("pull", x=65536, y=65536)
    assert grid["bigCount"] == grid["miniCount"] == 1
    def delivery():
        return call(a, "delivery", {})["watches"][0]
    assert delivery()["received"] is None and delivery()["area"] is None
    assert call(b, "delivery", {})["watches"] == []
    watch("report", report=report, receipt="stale")
    assert delivery()["received"] is None and delivery()["area"] is None
    watch("report", report=report, receipt=grid["receipt"])
    assert delivery()["received"] and delivery()["matches"]
    assert delivery()["roads"] == "partial"
    watch("report", report=dict(report, state="tiles"), receipt=grid["receipt"])
    assert delivery()["roads"] == "tiles"
    call(a, "plan", dict(sport="run",x=8,y=8))
    assert not delivery()["matches"]
    assert delivery()["area"] == dict(x=65536, y=65536)
    call(a, "plan", dict(sport="run"))
    assert grid["bits"][1][1] == "1" and grid["large"][0][0] == "1"
    assert len(call(a, "me", {})["cells"]) == 2
    assert not call(b, "me", {})["cells"]
    call(
        a,
        "gpx",
        b'<gpx><trk><trkseg><trkpt lat="51.5" lon="-0.1"/></trkseg></trk></gpx>',
    )
    assert len(call(a, "me", {})["cells"]) == 4
    kml = b"<kml><Placemark><Polygon><outerBoundaryIs><LinearRing><coordinates>0,0 0.002746582,0 0.002746582,-0.002746582 0,-0.002746582 0,0</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark></kml>"
    assert call(a, "kml", kml)["added"] == 1
    assert call(a, "kml", kml)["added"] == 0
    assert delivery()["expectedMini"] > delivery()["mini"]
    compact = watch("pull", x=65536, y=65536, packed=True)
    bits = base64.b64decode(compact["packed"])
    assert len(bits) == 1170 and bits[12] == 2 and bits[1152] == 1
    # Minimal FIT activity with file_id and one timestamped record.
    data = bytes.fromhex(
        "40 00 00 0000 01 00 01 00 00 04 41 00 00 1400 03 fd 04 86 00 04 85 01 04 85 01"
    )
    data += struct.pack("<Iii", 1000000000, 2**29, 2**28)
    activity = struct.pack("<BBHI4s", 12, 16, 100, len(data), b".FIT") + data + b"\0\0"
    assert call(a, "fit", activity)["added"] == 2
    # A new run can score the same cells even when coverage does not change.
    stamp = int(time.time()) - 1
    for _ in range(2):
        watch("push", keys=["p65536/65536", "65537/65537"], started=stamp, offset=0, last=False)
    watch("push", keys=["65537/65538","65538/65537","65538/65538"], started=stamp, offset=2, last=True)
    call(a,"profile",public)
    results = call(a,"scores",{})
    for span in ("best","week"):
        for metric, value in (("tiles",1),("minis",4),("uber",2),("ubertile",1)):
            assert [r["points"] for r in results[span][metric] if r["me"]] == [value]
    print("Single-activity records and filled squares verified")
    device = call(a, "me", {})["devices"][0][0]
    call(b, "revoke", {"id": device})
    assert watch("check")["status"] == "linked"
    call(a, "revoke", {"id": device})
    assert watch("check")["status"] == "expired"
    print("Pairing, idempotence, isolation, GPX, KML, FIT, revocation passed")
finally:
    for s in (a, b):
        if s.cookies:
            call(s, "delete", {})
