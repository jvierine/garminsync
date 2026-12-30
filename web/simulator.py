"""Build an isolated recording fixture. Never distribute these PRGs."""

from pathlib import Path
import math, sys, json, base64, runpy
from shapely.geometry import LineString
from shapely.ops import linemerge
import terrain

builder = runpy.run_path(str(Path(__file__).with_name("build.py")))
import maps, tracks

state = builder["STATE"]
prod = sys.argv[1]
if prod not in ("run", "ski", "mountain"):
    raise SystemExit("Expected run, ski or mountain")
run = prod == "run"
ski = prod == "ski"
atlas = list(maps.render(state, 9049, 3703))
if run:
    # Use a public street, never personal history, for the running route.
    lines = [
        LineString(
            [
                (x - 72392, y - 29624)
                for x, y in (tracks.grid(c["lat"], c["lon"]) for c in w["geometry"])
            ]
        )
        for w in maps.streets(state, 9049, 3703)
        if w["tags"].get("name") == "Storgata" and "highway" in w["tags"]
    ]
    merged = linemerge(lines)
    street = max(getattr(merged, "geoms", [merged]), key=lambda part: part.length)
    if street.coords[0][1] < 80:
        street = street.reverse()
else:
    a = (terrain.nve if ski else terrain.dem)(72392, 29624)
x0, y0 = (46, 79) if run else (74, 69)
seed = ""
if ski:
    isolines = dict(terrain.contours(terrain.elevation(72392, 29624)))
for i, blob in enumerate(atlas):
    x, y = i % 12, i // 12
    if abs(x - x0 // 8) > 1 or abs(y - y0 // 8) > 1:
        continue
    end = 0
    while end < len(blob):
        nxt = end + 2 + int.from_bytes(blob[end : end + 2], "big")
        if nxt > 4500:
            break
        end = nxt
    if end:
        seed += f'Store.setValue("v{i}",[72392,29624,"{base64.b64encode(blob[:end]).decode()}"]);\n'
    if ski and isolines[i]:
        seed += f'Store.setValue("c{i}",[screen.contourTag,"{base64.b64encode(isolines[i]).decode()}"]);\n'
    if not run:
        for q in range(4):
            ox, oy = x * 2 + q % 2, y * 2 + q // 2
            layer = terrain.pack_vectors(
                a[oy * 32 : oy * 32 + 32, ox * 32 : ox * 32 + 32]
            )
            if not layer:
                continue
            seed += f'Store.setValue("h{oy * 24 + ox}",[screen.layerTag,"{layer}"]);\n'


def path(t):
    if run:
        return street.interpolate(t, normalized=True).coords[0]
    if ski:
        return 72 + 5.4 * t, 68.3 + 1.55 * math.sin(t * 5.5)
    return 70.8 + 5 * t, 73.9 - 4.7 * t + 0.68 * math.sin(t * 10)


pts = []
route = []
for k in range(81):
    t = k / 80
    if ski:
        t = t * 2 if t <= 0.5 else (1 - t) * 2
    x, y = path(t)
    lat, lon = tracks.degrees(72392 + x, 29624 + y)
    pts.append("[%.11fd,%.11fd]" % (lat, lon))
    if k % 3 == 0 and (not ski or k <= 40):
        route.append([int(x * 256), int(y * 256)])
rows = [
    "".join("1" if i < 40 or (i < 45 and j >= 80) else "0" for i in range(96))
    for j in range(96)
]
big = ["111110000000" if j < 10 else "111111000000" for j in range(12)]
driver = """
    var clock,idx=-10,buttons;
    function onStart(state) {}
    function begin() {
        screen.code="AB12CD34";
        screen.token=null;
        buttons=new Keys(screen);
        clock=new Timer.Timer();
        clock.start(method(:advance),INTERVAL,true);
    }
    function seed() {
        screen.code=null;
        screen.terrain=TERR;
        screen.pinned=true;
        screen.planning=true;
        screen.install(72392,29624,ROWS,BIG);
        screen.roads=true;
        screen.path=PATH;
        screen.spots=SPOTS;
        SEED
        screen.terrainReady=true;screen.contourReady=screen.sport.equals("ski");
        screen.good=true;
    }
    var pts=PTS;
    function advance() as Void {
        if(idx==-6) {seed();}
        if(idx>=-6 && idx<=80){
            var k=idx<0 ? 0 : idx;
            if(idx==0) {buttons.onSelect();}
            if(idx==PAGE1 || idx==PAGE2) {buttons.onBack();}
            fake.elapsedDistance=k*STEP;
            fake.currentSpeed=SPEED;
            fake.maxSpeed=fake.maxSpeed>fake.currentSpeed ? fake.maxSpeed : fake.currentSpeed;
            fake.totalAscent=ASC;
            fake.totalDescent=DESC;
            fake.altitude=310+fake.totalAscent-fake.totalDescent;
            screen.updatePosition(pts[k],1000+STEPMS);
        }
        if(idx==81){buttons.onSelect();}
        if(idx==88){buttons.onBack();}
        if(idx==90 && screen.queue.size()>0){screen.batch=screen.queue.size();screen.token="sim";screen.handle(200,{"status"=>"saved"});}
        if(idx==98){clock.stop();System.exit();}
        Ui.requestUpdate();
        System.println("frame "+idx);
        idx++;
    }
"""
for k, v in dict(
    INTERVAL=400 if run else 250,
    TERR=0 if run else 1 if ski else 2,
    ROWS=json.dumps(rows),
    BIG=json.dumps(big),
    PATH="null" if run else json.dumps(route),
    SPOTS="null"
    if run
    else "[[18660,17560,1,false],[19400,17650,2,false],[19110,18060,3,false]]",
    PTS="[" + ",".join(pts) + "]",
    PAGE1=18 if run else 16,
    PAGE2=64 if run else 65,
    STEPMS="(k<=40 ? 15000*k : 600000+(k-40)*2000)"
    if ski
    else "5000*k"
    if run
    else "3000*k",
    STEP=14.85 if run else 11.9 if not ski else 18.0,
    SPEED="(k<41 ? 1.2+0.2*Math.sin(k*0.6) : 9.0+2.9*Math.sin(k*0.32))"
    if ski
    else "3.1+0.8*Math.sin(k*0.21)",
    ASC="(k<40 ? k*6 : 240)" if ski else "k*3",
    DESC="(k<40 ? 0 : (k-40)*6)" if ski else "k/3",
    SEED=seed,
).items():
    driver = driver.replace(k, str(v))


if ski:
    # Exercise time boundaries in the simulator without adding test data
    # to the activity or the displayed peak.
    driver = driver.replace(
        "        screen.code=null;",
        """
        var ok=screen.recentPeak(0,12.0)==12.0;
        ok=ok && screen.recentPeak(60000,7.0)==12.0;
        ok=ok && screen.recentPeak(299999,null)==12.0;
        ok=ok && screen.recentPeak(300000,3.0)==7.0;
        ok=ok && screen.recentPeak(350000,7.0)==7.0;
        ok=ok && screen.recentPeak(360000,1.0)==7.0;
        ok=ok && screen.recentPeak(660000,null)==null;
        if (!ok) {System.println("Rolling peak FAILED");System.exit();return;}
        System.println("Rolling peak passed");
        screen.code=null;""",
    )


def inject(src):
    p = src / "Cloud.mc"
    s = (
        p.read_text()
        .replace(
            "    function initialize() { TileRun.initialize(); }",
            driver + "    function initialize() { TileRun.initialize(); }",
        )
        .replace("        return [screen,", "        begin();\n        return [screen,")
        .replace("timer.start(method(:measure),75,false);", "")
        .replace('token=Store.getValue("token");', "Store.clearValues();token=null;")
    )
    s += """
class Sensors {
 var altitude=310.0,totalAscent=0,totalDescent=0,currentSpeed=0.0,maxSpeed=0.0,elapsedDistance=0.0;
}
var fake=new Sensors();
"""
    p.write_text(s)
    for p in src.glob("*.mc"):
        p.write_text(p.read_text().replace("Activity.getActivityInfo()", "fake"))


build = builder["build"]
model = sys.argv[2] if len(sys.argv) > 2 else "fr165"
build((prod, model), key=builder["signing_key"](state), simulator=inject)
